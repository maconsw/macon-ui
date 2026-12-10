//! Token kiểu chữ, khoảng cách, bo góc và kích thước (STYLE_SPEC mục 3 và 4). Đơn vị dp.

/// Kiểu chữ: cỡ, chiều cao dòng (dp) và độ đậm (CSS weight).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextStyle {
    /// Cỡ chữ (dp).
    pub size: f32,
    /// Chiều cao dòng (dp).
    pub line_height: f32,
    /// Độ đậm (400 thường, 600 đậm vừa).
    pub weight: u16,
}

/// `type.body`.
pub const BODY: TextStyle = TextStyle {
    size: 14.0,
    line_height: 20.0,
    weight: 400,
};
/// `type.body_strong`.
pub const BODY_STRONG: TextStyle = TextStyle {
    size: 14.0,
    line_height: 20.0,
    weight: 600,
};
/// `type.caption`.
pub const CAPTION: TextStyle = TextStyle {
    size: 12.0,
    line_height: 16.0,
    weight: 400,
};
/// `type.title`.
pub const TITLE: TextStyle = TextStyle {
    size: 18.0,
    line_height: 24.0,
    weight: 600,
};
/// `type.heading`.
pub const HEADING: TextStyle = TextStyle {
    size: 24.0,
    line_height: 32.0,
    weight: 600,
};

/// Mọi kiểu chữ (dùng cho kiểm tra: cỡ tối thiểu 12 dp).
pub const TEXT_STYLES: [TextStyle; 5] = [BODY, BODY_STRONG, CAPTION, TITLE, HEADING];

/// `space.1`.
pub const SPACE_1: f32 = 4.0;
/// `space.2`.
pub const SPACE_2: f32 = 8.0;
/// `space.3`.
pub const SPACE_3: f32 = 12.0;
/// `space.4`.
pub const SPACE_4: f32 = 16.0;
/// `space.6`.
pub const SPACE_6: f32 = 24.0;
/// `space.8`.
pub const SPACE_8: f32 = 32.0;
/// Thang spacing hợp lệ cho padding/gap.
pub const SPACING_SCALE: [f32; 6] = [SPACE_1, SPACE_2, SPACE_3, SPACE_4, SPACE_6, SPACE_8];

/// `radius.none`.
pub const RADIUS_NONE: f32 = 0.0;
/// `radius.sm`.
pub const RADIUS_SM: f32 = 4.0;
/// `radius.md`.
pub const RADIUS_MD: f32 = 6.0;
/// `radius.full`.
pub const RADIUS_FULL: f32 = 9999.0;
/// Tập radius hợp lệ.
pub const RADII: [f32; 4] = [RADIUS_NONE, RADIUS_SM, RADIUS_MD, RADIUS_FULL];

/// `border.width`.
pub const BORDER_WIDTH: f32 = 1.0;
/// `focus.width`.
pub const FOCUS_WIDTH: f32 = 2.0;
/// `focus.offset`.
pub const FOCUS_OFFSET: f32 = 1.0;
/// `hit.min`: vùng bấm tối thiểu mỗi chiều.
pub const HIT_MIN: f32 = 24.0;
/// `control.height`.
pub const CONTROL_HEIGHT: f32 = 32.0;
/// `icon.sm`.
pub const ICON_SM: f32 = 16.0;
/// `icon.md`.
pub const ICON_MD: f32 = 20.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_styles_not_below_12dp_and_line_fits() {
        for t in TEXT_STYLES {
            assert!(t.size >= 12.0, "{t:?}");
            assert!(t.line_height >= t.size, "{t:?}");
        }
    }

    #[test]
    fn spacing_scale_is_increasing() {
        assert!(SPACING_SCALE.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn control_meets_hit_min_and_icons_fit() {
        const {
            assert!(CONTROL_HEIGHT >= HIT_MIN);
            assert!(ICON_SM < CONTROL_HEIGHT && ICON_MD < CONTROL_HEIGHT);
            assert!(FOCUS_WIDTH > BORDER_WIDTH);
        }
    }

    #[test]
    fn spacing_matches_spec_values() {
        assert_eq!(SPACING_SCALE, [4.0, 8.0, 12.0, 16.0, 24.0, 32.0]);
        assert_eq!(RADII, [0.0, 4.0, 6.0, 9999.0]);
    }
}
