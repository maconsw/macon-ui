//! Theme Light/Dark: token màu theo tên ngữ nghĩa (STYLE_SPEC mục 2).
//!
//! Hai theme dùng cùng một struct [`ColorTokens`], nên thiếu token ở một theme là lỗi biên dịch.

use crate::engine::geometry::Color;

/// Tập màu ngữ nghĩa của một theme.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorTokens {
    /// `color.bg`.
    pub bg: Color,
    /// `color.surface`.
    pub surface: Color,
    /// `color.text`.
    pub text: Color,
    /// `color.text_secondary`.
    pub text_secondary: Color,
    /// `color.text_disabled`.
    pub text_disabled: Color,
    /// `color.border` (trang trí).
    pub border: Color,
    /// `color.border_strong` (viền control tương tác).
    pub border_strong: Color,
    /// `color.primary`.
    pub primary: Color,
    /// `color.primary_hover`.
    pub primary_hover: Color,
    /// `color.primary_active`.
    pub primary_active: Color,
    /// `color.text_on_primary`.
    pub text_on_primary: Color,
    /// `color.danger`.
    pub danger: Color,
    /// `color.text_on_danger`.
    pub text_on_danger: Color,
    /// `color.focus_ring`.
    pub focus_ring: Color,
    /// `color.selection` (có alpha).
    pub selection: Color,
    /// `color.disabled_bg`.
    pub disabled_bg: Color,
}

/// Theme của ứng dụng.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Theme {
    /// Nền sáng.
    Light,
    /// Nền tối.
    Dark,
}

impl Theme {
    /// Bảng màu của theme.
    pub const fn colors(self) -> &'static ColorTokens {
        match self {
            Self::Light => &LIGHT,
            Self::Dark => &DARK,
        }
    }
}

/// `0xRRGGBB` (sRGB) sang [`Color`] đục.
const fn hex(rgb: u32) -> Color {
    hex_a(rgb, 1.0)
}

/// `0xRRGGBB` với alpha.
const fn hex_a(rgb: u32, a: f32) -> Color {
    Color::new(
        ((rgb >> 16) & 0xFF) as f32 / 255.0,
        ((rgb >> 8) & 0xFF) as f32 / 255.0,
        (rgb & 0xFF) as f32 / 255.0,
        a,
    )
}

/// Bảng màu Light.
pub const LIGHT: ColorTokens = ColorTokens {
    bg: hex(0xFFFFFF),
    surface: hex(0xF6F8FA),
    text: hex(0x1F2328),
    text_secondary: hex(0x57606A),
    text_disabled: hex(0x6E7781),
    border: hex(0xD0D7DE),
    border_strong: hex(0x6E7781),
    primary: hex(0x0969DA),
    primary_hover: hex(0x0860CA),
    primary_active: hex(0x0550AE),
    text_on_primary: hex(0xFFFFFF),
    danger: hex(0xCF222E),
    text_on_danger: hex(0xFFFFFF),
    focus_ring: hex(0x0969DA),
    selection: hex_a(0x0969DA, 0.25),
    disabled_bg: hex(0xEAEEF2),
};

/// Bảng màu Dark.
pub const DARK: ColorTokens = ColorTokens {
    bg: hex(0x0D1117),
    surface: hex(0x161B22),
    text: hex(0xE6EDF3),
    text_secondary: hex(0x9DA7B3),
    text_disabled: hex(0x7D8590),
    border: hex(0x30363D),
    border_strong: hex(0x7D8590),
    primary: hex(0x1F6FEB),
    primary_hover: hex(0x1A62D0),
    primary_active: hex(0x1558C0),
    text_on_primary: hex(0xFFFFFF),
    danger: hex(0xDA3633),
    text_on_danger: hex(0xFFFFFF),
    focus_ring: hex(0x4493F8),
    selection: hex_a(0x4493F8, 0.30),
    disabled_bg: hex(0x21262D),
};

#[cfg(test)]
mod tests {
    use super::*;

    fn lin(c: f32) -> f64 {
        let c = f64::from(c);
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }

    fn luminance(c: Color) -> f64 {
        0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
    }

    /// Tỷ lệ tương phản WCAG 2.x giữa hai màu đục.
    fn contrast(a: Color, b: Color) -> f64 {
        let (x, y) = (luminance(a), luminance(b));
        let (hi, lo) = if x > y { (x, y) } else { (y, x) };
        (hi + 0.05) / (lo + 0.05)
    }

    type Pick = fn(&ColorTokens) -> Color;

    /// Bảng cặp duy nhất (S-8): (tên, chữ/trước, nền, tối thiểu).
    fn pairs() -> Vec<(&'static str, Pick, Pick, f64)> {
        vec![
            ("text/bg", |t| t.text, |t| t.bg, 4.5),
            ("text/surface", |t| t.text, |t| t.surface, 4.5),
            ("text_secondary/bg", |t| t.text_secondary, |t| t.bg, 4.5),
            (
                "text_secondary/surface",
                |t| t.text_secondary,
                |t| t.surface,
                4.5,
            ),
            (
                "text_on_primary/primary",
                |t| t.text_on_primary,
                |t| t.primary,
                4.5,
            ),
            (
                "text_on_primary/primary_hover",
                |t| t.text_on_primary,
                |t| t.primary_hover,
                4.5,
            ),
            (
                "text_on_primary/primary_active",
                |t| t.text_on_primary,
                |t| t.primary_active,
                4.5,
            ),
            (
                "text_on_danger/danger",
                |t| t.text_on_danger,
                |t| t.danger,
                4.5,
            ),
            ("border_strong/bg", |t| t.border_strong, |t| t.bg, 3.0),
            ("focus_ring/bg", |t| t.focus_ring, |t| t.bg, 3.0),
            ("primary/bg", |t| t.primary, |t| t.bg, 3.0),
            ("danger/bg", |t| t.danger, |t| t.bg, 3.0),
            ("text_disabled/bg", |t| t.text_disabled, |t| t.bg, 3.0),
            (
                "text_disabled/disabled_bg",
                |t| t.text_disabled,
                |t| t.disabled_bg,
                3.0,
            ),
        ]
    }

    #[test]
    fn wcag_contrast_light_and_dark() {
        for theme in [Theme::Light, Theme::Dark] {
            let t = theme.colors();
            for (name, fg, bg, min) in pairs() {
                let r = contrast(fg(t), bg(t));
                assert!(r >= min, "{theme:?} {name}: {r:.2} < {min}");
            }
        }
    }

    #[test]
    fn contrast_function_known_values() {
        let bw = contrast(Color::BLACK, Color::WHITE);
        assert!((bw - 21.0).abs() < 1e-6, "{bw}");
        assert!((contrast(Color::WHITE, Color::WHITE) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn hex_conversion_roundtrip() {
        let c = hex(0x0969DA);
        assert_eq!(
            [
                (c.r * 255.0).round() as u8,
                (c.g * 255.0).round() as u8,
                (c.b * 255.0).round() as u8
            ],
            [0x09, 0x69, 0xDA]
        );
        assert_eq!(c.a, 1.0);
        assert_eq!(hex(0xFFFFFF), Color::WHITE);
    }

    #[test]
    fn theme_maps_to_its_table() {
        assert_eq!(Theme::Light.colors(), &LIGHT);
        assert_eq!(Theme::Dark.colors(), &DARK);
        assert_ne!(LIGHT.bg, DARK.bg);
    }

    #[test]
    fn selection_translucent_and_border_is_decorative() {
        for t in [&LIGHT, &DARK] {
            assert!(t.selection.a > 0.0 && t.selection.a < 1.0);
            // viền trang trí (border) không phải viền control: thấp hơn border_strong
            assert!(contrast(t.border, t.bg) < contrast(t.border_strong, t.bg));
        }
    }

    #[test]
    fn hover_and_active_keep_text_readable_and_distinct() {
        for t in [&LIGHT, &DARK] {
            assert_ne!(t.primary, t.primary_hover);
            assert_ne!(t.primary_hover, t.primary_active);
        }
    }
}
