//! Typed style API, design tokens (màu, typography, spacing, radius).
//!
//! Hiện có (experimental): hàm thuần tính độ tương phản WCAG 2.x cho màu của engine.

use crate::engine::geometry::Color;

/// [experimental] Tỉ lệ tương phản tối thiểu WCAG 2.x mức AA cho chữ thường.
pub const WCAG_AA_NORMAL_TEXT: f32 = 4.5;

/// [experimental] Màu đục từ `0xRRGGBB` (sRGB 8 bit mỗi kênh).
pub const fn hex(rgb: u32) -> Color {
    Color::rgb(
        ((rgb >> 16) & 0xFF) as f32 / 255.0,
        ((rgb >> 8) & 0xFF) as f32 / 255.0,
        (rgb & 0xFF) as f32 / 255.0,
    )
}

/// Kênh về [0, 1]; NaN coi là `fallback`, vô cực bị kẹp.
fn sanitize(channel: f32, fallback: f32) -> f64 {
    if channel.is_nan() {
        f64::from(fallback)
    } else {
        f64::from(channel.clamp(0.0, 1.0))
    }
}

/// [experimental] Hợp `fg` (có alpha) lên `bg` được coi là đục; kết quả đục (alpha = 1). Kênh ngoài [0, 1]
/// bị kẹp, NaN ở kênh màu coi là 0, NaN ở alpha coi là đục.
pub fn blend_over(fg: Color, bg: Color) -> Color {
    let a = sanitize(fg.a, 1.0);
    let mix = |f: f32, b: f32| (sanitize(f, 0.0) * a + sanitize(b, 0.0) * (1.0 - a)) as f32;
    Color::rgb(mix(fg.r, bg.r), mix(fg.g, bg.g), mix(fg.b, bg.b))
}

/// [experimental] Độ sáng tương đối WCAG 2.x của màu (bỏ qua alpha), trong [0, 1].
pub fn relative_luminance(c: Color) -> f32 {
    let lin = |ch: f32| {
        let v = sanitize(ch, 0.0);
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    (0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)) as f32
}

/// [experimental] Tỉ lệ tương phản WCAG 2.x giữa `fg` và `bg`, trong [1, 21]. `fg` có alpha được hợp
/// lên `bg` trước; `bg` được coi là đục.
pub fn contrast_ratio(fg: Color, bg: Color) -> f32 {
    let l_fg = f64::from(relative_luminance(blend_over(fg, bg)));
    let l_bg = f64::from(relative_luminance(bg));
    let (hi, lo) = if l_fg >= l_bg {
        (l_fg, l_bg)
    } else {
        (l_bg, l_fg)
    };
    ((hi + 0.05) / (lo + 0.05)) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::geometry::Color;

    fn close(a: f32, b: f32, eps: f32) -> bool {
        (a - b).abs() <= eps
    }

    #[test]
    fn hex_converts_8_bit_channels() {
        let c = hex(0xFF8000);
        assert_eq!(c.r, 1.0);
        assert!(close(c.g, 128.0 / 255.0, 1e-6));
        assert_eq!(c.b, 0.0);
        assert_eq!(c.a, 1.0);
        assert_eq!(hex(0x000000), Color::BLACK);
        assert_eq!(hex(0xFFFFFF), Color::WHITE);
    }

    #[test]
    fn luminance_of_black_and_white() {
        assert_eq!(relative_luminance(Color::BLACK), 0.0);
        assert!(close(relative_luminance(Color::WHITE), 1.0, 1e-6));
    }

    #[test]
    fn luminance_uses_wcag_coefficients() {
        assert!(close(
            relative_luminance(Color::rgb(1.0, 0.0, 0.0)),
            0.2126,
            1e-5
        ));
        assert!(close(
            relative_luminance(Color::rgb(0.0, 1.0, 0.0)),
            0.7152,
            1e-5
        ));
        assert!(close(
            relative_luminance(Color::rgb(0.0, 0.0, 1.0)),
            0.0722,
            1e-5
        ));
    }

    #[test]
    fn contrast_black_on_white_is_21() {
        assert!(close(
            contrast_ratio(Color::BLACK, Color::WHITE),
            21.0,
            1e-3
        ));
        assert!(close(
            contrast_ratio(Color::WHITE, Color::BLACK),
            21.0,
            1e-3
        ));
    }

    #[test]
    fn contrast_of_identical_colors_is_1() {
        let c = hex(0x336699);
        assert!(close(contrast_ratio(c, c), 1.0, 1e-6));
    }

    #[test]
    fn contrast_matches_published_wcag_reference() {
        // #767676 trên trắng là màu xám nhạt nhất đạt AA (4.54:1) cho chữ thường.
        let r = contrast_ratio(hex(0x767676), Color::WHITE);
        assert!(close(r, 4.54, 0.01), "r = {r}");
        assert!(contrast_ratio(hex(0x777777), Color::WHITE) < WCAG_AA_NORMAL_TEXT + 0.05);
        assert!(contrast_ratio(hex(0x959595), Color::WHITE) < WCAG_AA_NORMAL_TEXT);
    }

    #[test]
    fn translucent_foreground_is_composited_over_background() {
        let half_black = Color::new(0.0, 0.0, 0.0, 0.5);
        let blended = blend_over(half_black, Color::WHITE);
        assert!(close(blended.r, 0.5, 1e-6) && close(blended.g, 0.5, 1e-6));
        assert_eq!(blended.a, 1.0);
        assert!(close(
            contrast_ratio(half_black, Color::WHITE),
            contrast_ratio(Color::rgb(0.5, 0.5, 0.5), Color::WHITE),
            1e-6
        ));
    }

    #[test]
    fn opaque_foreground_ignores_background_in_blend() {
        assert_eq!(blend_over(hex(0x123456), Color::WHITE), hex(0x123456));
    }

    #[test]
    fn out_of_range_and_nan_channels_do_not_poison_the_result() {
        let weird = Color::new(f32::NAN, 2.0, -1.0, f32::NAN);
        let r = contrast_ratio(weird, Color::WHITE);
        assert!(r.is_finite() && r >= 1.0, "r = {r}");
        assert!(relative_luminance(Color::new(f32::INFINITY, 0.0, 0.0, 1.0)).is_finite());
    }
}
