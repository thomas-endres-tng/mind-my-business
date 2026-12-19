//! Color palette and hex validation used by the color dialog.

use mindmap_model::Color;

/// Sixteen named opaque swatches used in color dialogs.
pub const SWATCHES: [(&str, Color); 16] = [
    ("Black", Color::rgb(0x00, 0x00, 0x00)),
    ("Dark gray", Color::rgb(0x42, 0x42, 0x42)),
    ("Gray", Color::rgb(0x80, 0x80, 0x80)),
    ("Light gray", Color::rgb(0xD9, 0xD9, 0xD9)),
    ("White", Color::rgb(0xFF, 0xFF, 0xFF)),
    ("Red", Color::rgb(0xE5, 0x39, 0x35)),
    ("Orange", Color::rgb(0xFB, 0x8C, 0x00)),
    ("Yellow", Color::rgb(0xFD, 0xD8, 0x35)),
    ("Green", Color::rgb(0x43, 0xA0, 0x47)),
    ("Teal", Color::rgb(0x00, 0x89, 0x7B)),
    ("Cyan", Color::rgb(0x00, 0xAC, 0xC1)),
    ("Blue", Color::rgb(0x1E, 0x88, 0xE5)),
    ("Indigo", Color::rgb(0x39, 0x49, 0xAB)),
    ("Purple", Color::rgb(0x8E, 0x24, 0xAA)),
    ("Pink", Color::rgb(0xD8, 0x1B, 0x60)),
    ("Brown", Color::rgb(0x6D, 0x4C, 0x41)),
];

/// Validates a `#rrggbb` hex color string (surrounding whitespace ignored, case-insensitive).
pub fn parse_hex_color(input: &str) -> Result<Color, String> {
    let trimmed = input.trim();
    if trimmed.len() != 7 {
        return Err("Use #rrggbb, for example #1A2B3C".to_string());
    }
    Color::parse_rgb(trimmed).ok_or_else(|| "Use #rrggbb, for example #1A2B3C".to_string())
}

pub fn color_to_hex(color: Color) -> String {
    color.hex_rgb()
}

fn linear_channel(value: u8) -> f32 {
    let v = value as f32 / 255.0;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// WCAG relative luminance of an sRGB color.
pub fn relative_luminance(color: Color) -> f32 {
    0.2126 * linear_channel(color.r)
        + 0.7152 * linear_channel(color.g)
        + 0.0722 * linear_channel(color.b)
}

/// WCAG contrast ratio between two colors.
pub fn contrast_ratio(a: Color, b: Color) -> f32 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (light, dark) = if la >= lb { (la, lb) } else { (lb, la) };
    (light + 0.05) / (dark + 0.05)
}

/// Picks black or white for text drawn on top of `background`, maximizing contrast.
pub fn readable_text_color(background: Color) -> eframe::egui::Color32 {
    const WHITE: Color = Color::rgb(255, 255, 255);
    const BLACK: Color = Color::rgb(0, 0, 0);
    if contrast_ratio(background, BLACK) >= contrast_ratio(background, WHITE) {
        eframe::egui::Color32::BLACK
    } else {
        eframe::egui::Color32::WHITE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_has_sixteen_unique_named_colors() {
        assert_eq!(SWATCHES.len(), 16);
        let mut names: Vec<&str> = SWATCHES.iter().map(|(n, _)| *n).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 16);
    }

    #[test]
    fn hex_validation_accepts_uppercase_and_lowercase() {
        assert_eq!(
            parse_hex_color("#1a2B3c").unwrap(),
            Color::rgb(0x1A, 0x2B, 0x3C)
        );
        assert_eq!(
            parse_hex_color(" #FFFFFF ").unwrap(),
            Color::rgb(255, 255, 255)
        );
        assert!(parse_hex_color("#12345").is_err());
        assert!(parse_hex_color("red").is_err());
        assert!(parse_hex_color("#GGGGGG").is_err());
        assert!(parse_hex_color("").is_err());
    }

    #[test]
    fn swatch_text_contrast_meets_wcag_for_all_swatches() {
        for (name, color) in SWATCHES {
            let bg = Color::rgb(color.r, color.g, color.b);
            let fg = if readable_text_color(bg) == eframe::egui::Color32::BLACK {
                Color::rgb(0, 0, 0)
            } else {
                Color::rgb(255, 255, 255)
            };
            let ratio = contrast_ratio(bg, fg);
            assert!(ratio >= 4.5, "{name} contrast {ratio:.2} < 4.5");
        }
    }

    #[test]
    fn color_roundtrip_hex() {
        for (_, c) in SWATCHES {
            assert_eq!(parse_hex_color(&color_to_hex(c)).unwrap(), c);
        }
    }
}
