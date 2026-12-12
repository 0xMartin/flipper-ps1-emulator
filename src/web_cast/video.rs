//! Full-color libretro decoding and aspect-preserving remote scaling.

use crate::emulation::libretro::Frame;

/// Converts `frame` to RGB24, limiting width to `target` without upscaling.
pub fn rgb(frame: &Frame, target: u32) -> Result<(Vec<u8>, u32, u32), String> {
    let bpp = match frame.format {
        0 | 2 => 2,
        1 => 4,
        _ => return Err("Unsupported cast pixel format".into()),
    };
    if frame.width == 0
        || frame.height == 0
        || frame.width > 4096
        || frame.height > 4096
        || frame.pitch < frame.width as usize * bpp
        || frame
            .pitch
            .checked_mul(frame.height as usize)
            .is_none_or(|size| size > frame.pixels.len())
    {
        return Err("Invalid cast video frame".into());
    }
    let width = frame.width.min(target).max(2) & !1;
    let height = ((frame.height as u64 * width as u64 / frame.width as u64) as u32).max(2) & !1;
    let mut pixels = vec![0; width as usize * height as usize * 3];
    for y in 0..height {
        for x in 0..width {
            let offset = (y as u64 * frame.height as u64 / height as u64) as usize * frame.pitch
                + (x as u64 * frame.width as u64 / width as u64) as usize * bpp;
            let color = if frame.format == 1 {
                let value =
                    u32::from_ne_bytes(frame.pixels[offset..offset + 4].try_into().unwrap());
                [(value >> 16) as u8, (value >> 8) as u8, value as u8]
            } else {
                let value =
                    u16::from_ne_bytes(frame.pixels[offset..offset + 2].try_into().unwrap());
                let (r, g) = if frame.format == 2 {
                    ((value >> 11) & 31, (value >> 5) & 63)
                } else {
                    ((value >> 10) & 31, (value >> 5) & 31)
                };
                [
                    (r * 255 / 31) as u8,
                    (g * 255 / if frame.format == 2 { 63 } else { 31 }) as u8,
                    ((value & 31) * 255 / 31) as u8,
                ]
            };
            let destination = (y as usize * width as usize + x as usize) * 3;
            pixels[destination..destination + 3].copy_from_slice(&color);
        }
    }
    Ok((pixels, width, height))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_color_and_scales_padded_frames() {
        let frame = Frame {
            pixels: [0xff0000_u32.to_ne_bytes(), [0; 4]].concat(),
            width: 1,
            height: 1,
            pitch: 8,
            format: 1,
        };
        let (pixels, w, h) = rgb(&frame, 640).unwrap();
        assert_eq!((w, h), (2, 2));
        assert!(pixels.chunks_exact(3).all(|pixel| pixel == [255, 0, 0]));
        let invalid = Frame {
            pixels: vec![],
            width: 320,
            height: 240,
            pitch: 1280,
            format: 1,
        };
        assert!(rgb(&invalid, 640).is_err());
    }
}
