//! The 256×144, 6-bit display pipeline shared with the existing frontend.

use crate::libretro::Frame;

pub const WIDTH: usize = 256;
pub const HEIGHT: usize = 144;
const BAYER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

#[derive(Clone, Copy)]
pub struct Settings {
    pub gamma: f32,
    pub contrast: f32,
    pub brightness: f32,
    pub sharpen: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            gamma: 0.85,
            contrast: 1.08,
            brightness: 0.025,
            sharpen: 0.35,
        }
    }
}

pub struct Pipeline {
    settings: Settings,
}

impl Pipeline {
    pub fn new(settings: Settings) -> Result<Self, String> {
        if !settings.gamma.is_finite()
            || settings.gamma <= 0.0
            || !settings.contrast.is_finite()
            || settings.contrast < 0.0
            || !settings.brightness.is_finite()
            || !settings.sharpen.is_finite()
            || settings.sharpen < 0.0
        {
            return Err("invalid display settings".into());
        }
        Ok(Self { settings })
    }

    pub fn process(&self, frame: &Frame) -> Result<Vec<u8>, String> {
        let sw = frame.width as usize;
        let sh = frame.height as usize;
        let bytes_per_pixel = match frame.format {
            0 | 2 => 2,
            1 => 4,
            _ => return Err("unsupported pixel format".into()),
        };
        if sw == 0
            || sh == 0
            || sw > 16384
            || sh > 16384
            || frame.pitch < sw * bytes_per_pixel
            || frame
                .pitch
                .checked_mul(sh)
                .is_none_or(|size| size > frame.pixels.len())
        {
            return Err("invalid video frame".into());
        }
        // Integrate source pixels over each destination pixel before tone adjustment.
        let mut scaled = vec![0.0_f32; WIDTH * HEIGHT];
        for y in 0..HEIGHT {
            let y0 = y as f64 * sh as f64 / HEIGHT as f64;
            let y1 = (y + 1) as f64 * sh as f64 / HEIGHT as f64;
            for x in 0..WIDTH {
                let x0 = x as f64 * sw as f64 / WIDTH as f64;
                let x1 = (x + 1) as f64 * sw as f64 / WIDTH as f64;
                let mut sum = 0.0_f64;
                for sy in y0 as usize..y1.ceil() as usize {
                    let wy = y1.min((sy + 1) as f64) - y0.max(sy as f64);
                    for sx in x0 as usize..x1.ceil() as usize {
                        let wx = x1.min((sx + 1) as f64) - x0.max(sx as f64);
                        let offset = sy * frame.pitch + sx * bytes_per_pixel;
                        sum += luminance(&frame.pixels[offset..], frame.format) as f64 * wx * wy;
                    }
                }
                let value = (sum / ((x1 - x0) * (y1 - y0))) as f32;
                let value = value.clamp(0.0, 1.0).powf(self.settings.gamma);
                scaled[y * WIDTH + x] =
                    ((value - 0.5) * self.settings.contrast + 0.5 + self.settings.brightness)
                        .clamp(0.0, 1.0);
            }
        }

        // Match the C++ unsharp mask and ordered 6-bit quantization.
        let mut output = vec![0; WIDTH * HEIGHT];
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let mut blur = 0.0_f32;
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let sx = (x as isize + dx).clamp(0, WIDTH as isize - 1) as usize;
                        let sy = (y as isize + dy).clamp(0, HEIGHT as isize - 1) as usize;
                        blur += scaled[sy * WIDTH + sx];
                    }
                }
                let center = scaled[y * WIDTH + x];
                let value =
                    (center + self.settings.sharpen * (center - blur / 9.0)).clamp(0.0, 1.0);
                let threshold = (BAYER[y % 4][x % 4] as f32 + 0.5) / 16.0;
                output[y * WIDTH + x] = (value * 63.0 + threshold).floor().min(63.0) as u8;
            }
        }
        Ok(output)
    }
}

fn luminance(pixel: &[u8], format: u32) -> f32 {
    let (r, g, b) = if format == 1 {
        let value = u32::from_ne_bytes(pixel[..4].try_into().unwrap());
        (
            ((value >> 16) & 255) as f32 / 255.0,
            ((value >> 8) & 255) as f32 / 255.0,
            (value & 255) as f32 / 255.0,
        )
    } else {
        let value = u16::from_ne_bytes(pixel[..2].try_into().unwrap());
        let (r, g) = if format == 2 {
            (
                ((value >> 11) & 31) as f32 / 31.0,
                ((value >> 5) & 63) as f32 / 63.0,
            )
        } else {
            (
                ((value >> 10) & 31) as f32 / 31.0,
                ((value >> 5) & 31) as f32 / 31.0,
            )
        };
        (r, g, (value & 31) as f32 / 31.0)
    };
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(pixel: u32, format: u32) -> Frame {
        let bytes = if format == 1 {
            pixel.to_ne_bytes().to_vec()
        } else {
            (pixel as u16).to_ne_bytes().to_vec()
        };
        Frame {
            pitch: bytes.len(),
            pixels: bytes,
            width: 1,
            height: 1,
            format,
        }
    }

    #[test]
    fn decodes_formats_and_preserves_black_and_white() {
        let pipeline = Pipeline::new(Settings {
            gamma: 1.0,
            contrast: 1.0,
            brightness: 0.0,
            sharpen: 0.0,
        })
        .unwrap();
        for (format, white) in [(0, 0x7fff), (1, 0xffffff), (2, 0xffff)] {
            assert!(pipeline
                .process(&frame(0, format))
                .unwrap()
                .iter()
                .all(|&p| p == 0));
            assert!(pipeline
                .process(&frame(white, format))
                .unwrap()
                .iter()
                .all(|&p| p == 63));
        }
        assert_eq!(
            pipeline.process(&frame(0x03e0, 0)).unwrap(),
            pipeline.process(&frame(0x07e0, 2)).unwrap()
        );
    }

    #[test]
    fn filters_and_dithers_fractional_frames() {
        let pipeline = Pipeline::new(Settings {
            gamma: 1.0,
            contrast: 1.0,
            brightness: 0.0,
            sharpen: 0.0,
        })
        .unwrap();
        let pixel = 0x808080_u32.to_ne_bytes();
        let mut pixels = vec![0; (320 * 4 + 8) * 240];
        for y in 0..240 {
            for x in 0..320 {
                let offset = y * (320 * 4 + 8) + x * 4;
                pixels[offset..offset + 4].copy_from_slice(&pixel);
            }
        }
        let result = pipeline
            .process(&Frame {
                pixels,
                width: 320,
                height: 240,
                pitch: 1288,
                format: 1,
            })
            .unwrap();
        assert!(result.iter().all(|&p| p == 31 || p == 32));
        assert_eq!(
            result.iter().filter(|&&p| p == 32).count(),
            WIDTH * HEIGHT * 10 / 16
        );
    }

    #[test]
    fn rejects_invalid_settings_and_frames() {
        assert!(Pipeline::new(Settings {
            gamma: 0.0,
            ..Settings::default()
        })
        .is_err());
        assert!(Pipeline::new(Settings {
            brightness: f32::NAN,
            ..Settings::default()
        })
        .is_err());
        let pipeline = Pipeline::new(Settings::default()).unwrap();
        let mut invalid = frame(0, 1);
        invalid.pitch = 3;
        assert!(pipeline.process(&invalid).is_err());
        invalid.pitch = 4;
        invalid.height = 2;
        assert!(pipeline.process(&invalid).is_err());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn matches_cpp_pipeline_for_padded_color_frames() {
        use std::{
            fs,
            path::Path,
            process::Command,
            time::{SystemTime, UNIX_EPOCH},
        };

        struct Fixture(std::path::PathBuf);
        impl Drop for Fixture {
            fn drop(&mut self) {
                if let Err(error) = fs::remove_dir_all(&self.0) {
                    eprintln!("cannot remove test fixture {}: {error}", self.0.display());
                }
            }
        }

        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let base = root.join("build/rust-libretro-tests");
        fs::create_dir_all(&base).unwrap();
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = base.join(format!("pipeline-{}-{unique}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let fixture = Fixture(dir);
        let reference = fixture.0.join("reference");
        let build = Command::new("c++")
            .arg("-std=c++20")
            .arg("-O2")
            .arg("-I")
            .arg(root.join("src"))
            .arg(root.join("tests/rust_pipeline_reference.cpp"))
            .arg(root.join("src/dsp/display_pipeline.cpp"))
            .arg("-o")
            .arg(&reference)
            .output()
            .expect("cannot start C++ compiler");
        assert!(
            build.status.success(),
            "reference build failed: {}",
            String::from_utf8_lossy(&build.stderr)
        );
        let expected = Command::new(reference)
            .output()
            .expect("cannot run reference pipeline");
        assert!(expected.status.success());
        assert_eq!(expected.stdout.len(), WIDTH * HEIGHT * 3);
        let pipeline = Pipeline::new(Settings::default()).unwrap();

        for (index, format) in [0, 1, 2].into_iter().enumerate() {
            let bpp = if format == 1 { 4 } else { 2 };
            let pitch = 320 * bpp + 8;
            let mut pixels = vec![0; pitch * 240];
            for y in 0..240 {
                for x in 0..320 {
                    let r = ((x * 7 + y * 13) & 255) as u32;
                    let g = ((x * 3 + y * 5) & 255) as u32;
                    let b = ((x * 11 + y * 17) & 255) as u32;
                    let offset = y * pitch + x * bpp;
                    if format == 1 {
                        pixels[offset..offset + 4]
                            .copy_from_slice(&((r << 16) | (g << 8) | b).to_ne_bytes());
                    } else {
                        let value = if format == 2 {
                            ((r >> 3) << 11) | ((g >> 2) << 5) | (b >> 3)
                        } else {
                            ((r >> 3) << 10) | ((g >> 3) << 5) | (b >> 3)
                        };
                        pixels[offset..offset + 2].copy_from_slice(&(value as u16).to_ne_bytes());
                    }
                }
            }
            let actual = pipeline
                .process(&Frame {
                    pixels,
                    width: 320,
                    height: 240,
                    pitch,
                    format,
                })
                .unwrap();
            let expected = &expected.stdout[index * WIDTH * HEIGHT..(index + 1) * WIDTH * HEIGHT];
            // Compiler floating-point rounding can move a value across a dither threshold.
            let differences: Vec<_> = actual
                .iter()
                .zip(expected)
                .enumerate()
                .filter(|(_, (a, b))| a != b)
                .collect();
            assert!(
                differences.len() <= actual.len() / 4096
                    && differences.iter().all(|(_, (a, b))| a.abs_diff(**b) == 1),
                "format {format}: {} differences, first: {:?}",
                differences.len(),
                differences.first()
            );
        }
    }
}
