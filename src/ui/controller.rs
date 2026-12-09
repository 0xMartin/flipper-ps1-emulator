//! Controller illustration for testing a game's input layout.

use slint::Image;

const CONTROLLER: &str = include_str!("assets/playstation-controller.svg");

/// Produces the controller illustration with the held libretro buttons highlighted.
pub fn render(buttons: u16) -> Result<Image, String> {
    let svg = highlighted_svg(buttons)?;
    Image::load_from_svg_data(svg.as_bytes())
        .map_err(|error| format!("cannot render controller illustration: {error}"))
}

/// Applies the current button state to the supplied controller illustration.
fn highlighted_svg(buttons: u16) -> Result<String, String> {
    let mut svg = CONTROLLER
        .replace(
            "width=\"100%\" height=\"100%\"",
            "width=\"2667\" height=\"1500\"",
        )
        .replace("stroke-width:4.29px", "stroke-width:14px")
        .replace("stroke-width:4.08px", "stroke-width:14px");
    for (mask, id) in [
        (1 << 0, "path3246"),
        (1 << 1, "rect3307"),
        (1 << 2, "rect3236"),
        (1 << 3, "rect3238"),
        (1 << 4, "path3334"),
        (1 << 5, "path3332"),
        (1 << 6, "path3324"),
        (1 << 7, "path3322"),
        (1 << 8, "path3311"),
        (1 << 9, "path3244"),
        ((1 << 10) | (1 << 12), "path3234"),
        ((1 << 11) | (1 << 13), "path32341"),
        (1 << 14, "path3210"),
        (1 << 15, "path3293"),
    ] {
        if buttons & mask == 0 {
            continue;
        }
        let marker = format!("id=\"{id}\"");
        let start = svg
            .find(&marker)
            .ok_or_else(|| format!("controller illustration is missing {id}"))?;
        let end = svg[start..]
            .find("/>")
            .map(|end| start + end)
            .ok_or_else(|| format!("controller illustration has invalid {id}"))?;
        let style = svg[start..end]
            .find("fill:none")
            .map(|style| start + style)
            .ok_or_else(|| format!("controller illustration has no fill for {id}"))?;
        svg.replace_range(style..style + "fill:none".len(), "fill:#888");
    }
    Ok(svg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlights_each_control_including_shared_shoulder_shapes() {
        for (button, id) in [
            (0, "path3246"),
            (1, "rect3307"),
            (2, "rect3236"),
            (3, "rect3238"),
            (4, "path3334"),
            (5, "path3332"),
            (6, "path3324"),
            (7, "path3322"),
            (8, "path3311"),
            (9, "path3244"),
            (10, "path3234"),
            (11, "path32341"),
            (12, "path3234"),
            (13, "path32341"),
            (14, "path3210"),
            (15, "path3293"),
        ] {
            let svg = highlighted_svg(1 << button).unwrap();
            let start = svg.find(&format!("id=\"{id}\"")).unwrap();
            let end = start + svg[start..].find("/>").unwrap();
            assert!(svg[start..end].contains("fill:#888"), "{id}");
        }
        let svg = highlighted_svg((1 << 1) | (1 << 12) | (1 << 11)).unwrap();
        assert_eq!(svg.matches("fill:#888").count(), 3);
        let start = svg.find("id=\"path3244\"").unwrap();
        let end = start + svg[start..].find("/>").unwrap();
        assert!(svg[start..end].contains("fill:none"));
        assert!(render(0).is_ok());
        assert!(render(u16::MAX).is_ok());
    }
}
