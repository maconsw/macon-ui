//! Theme Light/Dark (experimental): bộ token màu, bo góc, khoảng cách, chữ, chuyển động.
//!
//! Mọi kích thước theo dp (đơn vị logic của engine); thời gian theo `Duration`. Màu dùng
//! `macon_ui::engine::geometry::Color` (sRGB, đục). Cặp chữ/nền đạt WCAG AA (≥ 4.5) và được test.

use crate::engine::geometry::Color;
use crate::engine::text::{FontFamily, TextStyle};
use crate::styles::hex;
use std::time::Duration;

/// Experimental: Chế độ sáng/tối của theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ThemeMode {
    /// Nền sáng, chữ tối.
    Light,
    /// Nền tối, chữ sáng.
    Dark,
}

/// Experimental: Độ đục (alpha) của lớp trạng thái phủ lên widget.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct StateLayers {
    /// Khi con trỏ ở trên widget.
    pub hover: f32,
    /// Khi đang nhấn.
    pub pressed: f32,
    /// Khi vô hiệu (áp cho cả widget).
    pub disabled: f32,
}

impl StateLayers {
    /// Experimental: Dựng từ ba alpha (hover, pressed, disabled).
    pub const fn new(hover: f32, pressed: f32, disabled: f32) -> Self {
        Self {
            hover,
            pressed,
            disabled,
        }
    }
}

/// Experimental: Token màu (đều đục).
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct ColorTokens {
    /// Nền cửa sổ.
    pub background: Color,
    /// Nền panel/thẻ.
    pub surface: Color,
    /// Chữ trên `background`.
    pub on_background: Color,
    /// Chữ trên `surface`.
    pub on_surface: Color,
    /// Chữ phụ (chú thích, placeholder) trên `background`/`surface`.
    pub text_secondary: Color,
    /// Màu nhấn (nút chính, liên kết).
    pub primary: Color,
    /// Chữ trên `primary`.
    pub on_primary: Color,
    /// Màu lỗi.
    pub error: Color,
    /// Chữ trên `error`.
    pub on_error: Color,
    /// Viền/đường kẻ.
    pub border: Color,
    /// Vòng focus bàn phím.
    pub focus_ring: Color,
    /// Alpha lớp trạng thái.
    pub state_layers: StateLayers,
}

impl ColorTokens {
    /// Experimental: Các cặp (tên, chữ, nền) phải đạt tương phản chữ WCAG AA.
    pub fn text_pairs(&self) -> [(&'static str, Color, Color); 7] {
        [
            (
                "on_background/background",
                self.on_background,
                self.background,
            ),
            ("on_surface/surface", self.on_surface, self.surface),
            ("text_secondary/surface", self.text_secondary, self.surface),
            (
                "text_secondary/background",
                self.text_secondary,
                self.background,
            ),
            ("on_primary/primary", self.on_primary, self.primary),
            ("primary/surface", self.primary, self.surface),
            ("on_error/error", self.on_error, self.error),
        ]
    }

    /// Experimental: Mọi token màu kèm tên (không gồm `state_layers`).
    pub fn all(&self) -> [(&'static str, Color); 11] {
        [
            ("background", self.background),
            ("surface", self.surface),
            ("on_background", self.on_background),
            ("on_surface", self.on_surface),
            ("text_secondary", self.text_secondary),
            ("primary", self.primary),
            ("on_primary", self.on_primary),
            ("error", self.error),
            ("on_error", self.on_error),
            ("border", self.border),
            ("focus_ring", self.focus_ring),
        ]
    }
}

/// Experimental: Bán kính bo góc (dp).
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct RadiusTokens {
    /// Không bo.
    pub none: f32,
    /// Nhỏ (ô nhập, nút).
    pub small: f32,
    /// Vừa (thẻ, panel).
    pub medium: f32,
    /// Lớn (hộp thoại).
    pub large: f32,
}

impl RadiusTokens {
    /// Experimental: Dựng từ bốn bán kính (dp): không bo, nhỏ, vừa, lớn.
    pub const fn new(none: f32, small: f32, medium: f32, large: f32) -> Self {
        Self {
            none,
            small,
            medium,
            large,
        }
    }
}

/// Experimental: Thang khoảng cách (dp).
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct SpacingTokens {
    /// Rất nhỏ.
    pub xs: f32,
    /// Nhỏ.
    pub sm: f32,
    /// Vừa.
    pub md: f32,
    /// Lớn.
    pub lg: f32,
    /// Rất lớn.
    pub xl: f32,
}

impl SpacingTokens {
    /// Experimental: Dựng từ năm mức (dp): xs, sm, md, lg, xl.
    ///
    /// Bên ngoài crate, struct literal không còn dựng được (`#[non_exhaustive]`), phải dùng hàm này:
    ///
    /// ```
    /// use macon_ui::themes::SpacingTokens;
    /// let s = SpacingTokens::new(1.0, 2.0, 3.0, 4.0, 5.0);
    /// assert_eq!(s.md, 3.0);
    /// ```
    ///
    /// ```compile_fail,E0639
    /// use macon_ui::themes::SpacingTokens;
    /// let _ = SpacingTokens { xs: 1.0, sm: 2.0, md: 3.0, lg: 4.0, xl: 5.0 };
    /// ```
    pub const fn new(xs: f32, sm: f32, md: f32, lg: f32, xl: f32) -> Self {
        Self { xs, sm, md, lg, xl }
    }
}

/// Experimental: Chữ: họ font, thang cỡ (dp) và độ cao một "dòng" khi cuộn.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct Typography {
    /// Họ font mặc định. Engine chưa có độ đậm (bold), nên token chưa có weight.
    pub family: FontFamily,
    /// Chú thích.
    pub caption: f32,
    /// Nội dung.
    pub body: f32,
    /// Tiêu đề phần.
    pub title: f32,
    /// Tiêu đề lớn.
    pub headline: f32,
    /// Số dp một "dòng" khi đổi `ScrollDelta::Lines` sang dp.
    pub scroll_line_height: f32,
}

impl Typography {
    fn style(&self, size: f32) -> TextStyle {
        TextStyle::new(size).family(self.family)
    }

    /// Experimental: Kiểu chữ chú thích.
    pub fn caption_style(&self) -> TextStyle {
        self.style(self.caption)
    }

    /// Experimental: Kiểu chữ nội dung.
    pub fn body_style(&self) -> TextStyle {
        self.style(self.body)
    }

    /// Experimental: Kiểu chữ tiêu đề phần.
    pub fn title_style(&self) -> TextStyle {
        self.style(self.title)
    }

    /// Experimental: Kiểu chữ tiêu đề lớn.
    pub fn headline_style(&self) -> TextStyle {
        self.style(self.headline)
    }
}

/// Experimental: Thời lượng chuyển động.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct MotionTokens {
    /// Nhanh (hover, nhấn).
    pub fast: Duration,
    /// Vừa.
    pub normal: Duration,
    /// Chậm (xuất hiện/biến mất).
    pub slow: Duration,
    /// Chu kỳ nhấp nháy con trỏ nhập liệu.
    pub caret_blink: Duration,
}

impl MotionTokens {
    /// Experimental: Dựng từ bốn thời lượng: nhanh, vừa, chậm, chu kỳ nhấp nháy con trỏ.
    pub const fn new(
        fast: Duration,
        normal: Duration,
        slow: Duration,
        caret_blink: Duration,
    ) -> Self {
        Self {
            fast,
            normal,
            slow,
            caret_blink,
        }
    }
}

/// Experimental: Bộ token giao diện. Các struct token là `#[non_exhaustive]`: bên ngoài crate hãy bắt đầu từ
/// `Theme::light()`/`dark()` rồi gán từng trường, không dựng bằng struct literal. Kích thước dp và chuyển động giống nhau ở hai chế độ; chỉ màu khác.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct Theme {
    /// Sáng hay tối.
    pub mode: ThemeMode,
    /// Màu.
    pub colors: ColorTokens,
    /// Bo góc.
    pub radius: RadiusTokens,
    /// Khoảng cách.
    pub spacing: SpacingTokens,
    /// Chữ.
    pub typography: Typography,
    /// Chuyển động.
    pub motion: MotionTokens,
}

impl Theme {
    /// Experimental: Theme sáng.
    pub fn light() -> Self {
        Self::with_colors(
            ThemeMode::Light,
            ColorTokens {
                background: hex(0xFAFAFA),
                surface: hex(0xFFFFFF),
                on_background: hex(0x1C1C1C),
                on_surface: hex(0x1C1C1C),
                text_secondary: hex(0x595959),
                primary: hex(0x1A56DB),
                on_primary: hex(0xFFFFFF),
                error: hex(0xB3261E),
                on_error: hex(0xFFFFFF),
                border: hex(0xC8C8C8),
                focus_ring: hex(0x1A56DB),
                state_layers: StateLayers {
                    hover: 0.08,
                    pressed: 0.12,
                    disabled: 0.38,
                },
            },
        )
    }

    /// Experimental: Theme tối.
    pub fn dark() -> Self {
        Self::with_colors(
            ThemeMode::Dark,
            ColorTokens {
                background: hex(0x121212),
                surface: hex(0x1E1E1E),
                on_background: hex(0xE8E8E8),
                on_surface: hex(0xE8E8E8),
                text_secondary: hex(0xA8A8A8),
                primary: hex(0x8AB4F8),
                on_primary: hex(0x0B1F3F),
                error: hex(0xF2B8B5),
                on_error: hex(0x601410),
                border: hex(0x444444),
                focus_ring: hex(0x8AB4F8),
                state_layers: StateLayers {
                    hover: 0.08,
                    pressed: 0.12,
                    disabled: 0.38,
                },
            },
        )
    }

    fn with_colors(mode: ThemeMode, colors: ColorTokens) -> Self {
        Self {
            mode,
            colors,
            radius: RadiusTokens {
                none: 0.0,
                small: 4.0,
                medium: 8.0,
                large: 16.0,
            },
            spacing: SpacingTokens {
                xs: 4.0,
                sm: 8.0,
                md: 12.0,
                lg: 16.0,
                xl: 24.0,
            },
            typography: Typography {
                family: FontFamily::SansSerif,
                caption: 12.0,
                body: 14.0,
                title: 18.0,
                headline: 24.0,
                scroll_line_height: 20.0,
            },
            motion: MotionTokens {
                fast: Duration::from_millis(100),
                normal: Duration::from_millis(200),
                slow: Duration::from_millis(300),
                caret_blink: Duration::from_millis(530),
            },
        }
    }
}

impl Default for Theme {
    /// Theme sáng.
    fn default() -> Self {
        Self::light()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::styles::{WCAG_AA_NORMAL_TEXT, contrast_ratio, relative_luminance};
    use std::time::Duration;

    const NON_TEXT_MIN: f32 = 3.0;

    fn both() -> [(&'static str, Theme); 2] {
        [("light", Theme::light()), ("dark", Theme::dark())]
    }

    #[test]
    fn modes_are_reported() {
        assert_eq!(Theme::light().mode, ThemeMode::Light);
        assert_eq!(Theme::dark().mode, ThemeMode::Dark);
        assert_eq!(Theme::default(), Theme::light());
    }

    #[test]
    fn light_and_dark_differ_and_dark_background_is_darker() {
        let (l, d) = (Theme::light(), Theme::dark());
        assert_ne!(l, d);
        assert!(relative_luminance(d.colors.background) < relative_luminance(l.colors.background));
        assert!(
            relative_luminance(d.colors.on_background) > relative_luminance(d.colors.background)
        );
        assert!(
            relative_luminance(l.colors.on_background) < relative_luminance(l.colors.background)
        );
    }

    #[test]
    fn text_pairs_meet_wcag_aa_in_both_themes() {
        for (name, theme) in both() {
            for (pair, fg, bg) in theme.colors.text_pairs() {
                let r = contrast_ratio(fg, bg);
                assert!(
                    r >= WCAG_AA_NORMAL_TEXT,
                    "{name}/{pair}: tương phản {r:.2} < {WCAG_AA_NORMAL_TEXT}"
                );
            }
        }
    }

    #[test]
    fn text_pairs_cover_every_text_role() {
        let names: Vec<_> = Theme::light()
            .colors
            .text_pairs()
            .iter()
            .map(|p| p.0)
            .collect();
        for expected in [
            "on_background/background",
            "on_surface/surface",
            "text_secondary/surface",
            "text_secondary/background",
            "on_primary/primary",
            "primary/surface",
            "on_error/error",
        ] {
            assert!(names.contains(&expected), "thiếu cặp {expected}");
        }
    }

    #[test]
    fn focus_ring_is_visible_on_background_and_surface() {
        for (name, t) in both() {
            for bg in [t.colors.background, t.colors.surface] {
                let r = contrast_ratio(t.colors.focus_ring, bg);
                assert!(
                    r >= NON_TEXT_MIN,
                    "{name}: focus ring {r:.2} < {NON_TEXT_MIN}"
                );
            }
        }
    }

    #[test]
    fn all_colors_are_opaque_and_in_range() {
        for (name, t) in both() {
            for (token, c) in t.colors.all() {
                assert!(
                    [c.r, c.g, c.b].iter().all(|v| (0.0..=1.0).contains(v)),
                    "{name}/{token}: kênh ngoài [0,1]"
                );
                assert_eq!(c.a, 1.0, "{name}/{token}: phải đục");
            }
        }
    }

    #[test]
    fn state_layer_alphas_are_valid_and_ordered() {
        for (name, t) in both() {
            let s = t.colors.state_layers;
            for (what, v) in [
                ("hover", s.hover),
                ("pressed", s.pressed),
                ("disabled", s.disabled),
            ] {
                assert!(v > 0.0 && v < 1.0, "{name}/{what}: {v}");
            }
            assert!(s.hover < s.pressed, "{name}: nhấn phải đậm hơn hover");
        }
    }

    #[test]
    fn dimension_tokens_are_finite_non_negative_and_increasing() {
        for (name, t) in both() {
            let r = t.radius;
            let radii = [r.none, r.small, r.medium, r.large];
            let s = t.spacing;
            let spaces = [s.xs, s.sm, s.md, s.lg, s.xl];
            let y = &t.typography;
            let sizes = [y.caption, y.body, y.title, y.headline];
            for (what, scale) in [
                ("radius", &radii[..]),
                ("spacing", &spaces[..]),
                ("type", &sizes[..]),
            ] {
                assert!(
                    scale.iter().all(|v| v.is_finite() && *v >= 0.0),
                    "{name}/{what}"
                );
                assert!(
                    scale.windows(2).all(|w| w[0] < w[1]),
                    "{name}/{what} phải tăng dần"
                );
            }
            assert_eq!(r.none, 0.0);
            assert!(
                y.scroll_line_height > y.body,
                "{name}: dòng cuộn phải cao hơn chữ body"
            );
        }
    }

    #[test]
    fn dimension_tokens_are_the_same_in_both_themes() {
        let (l, d) = (Theme::light(), Theme::dark());
        assert_eq!(l.radius, d.radius);
        assert_eq!(l.spacing, d.spacing);
        assert_eq!(l.typography, d.typography);
        assert_eq!(l.motion, d.motion);
    }

    #[test]
    fn motion_durations_are_ordered_and_bounded() {
        let m = Theme::light().motion;
        assert!(Duration::ZERO < m.fast && m.fast < m.normal && m.normal < m.slow);
        assert!(m.slow <= Duration::from_millis(500));
        assert!(m.caret_blink >= Duration::from_millis(400));
    }

    #[test]
    fn text_style_helpers_use_theme_sizes() {
        let t = Theme::light();
        assert_eq!(t.typography.body_style().size, t.typography.body);
        assert_eq!(t.typography.caption_style().size, t.typography.caption);
        assert_eq!(t.typography.title_style().size, t.typography.title);
        assert_eq!(t.typography.headline_style().size, t.typography.headline);
        assert_eq!(t.typography.body_style().max_width, None);
    }
}
