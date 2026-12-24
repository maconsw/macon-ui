//! [`Switch`]: mô tả của công tắc, dữ liệu của `ElementKind::Switch`. Đường dẫn công khai là `macon_ui::widgets::switch::..`;
//! phần vẽ và hợp đồng với app ở đó.

use crate::themes::Theme;

/// Experimental: Công tắc bật/tắt có nhãn; đưa vào [`Element::switch`](crate::components::Element::switch).
#[derive(Debug, Clone, PartialEq)]
pub struct Switch<Msg> {
    pub(crate) label: String,
    pub(crate) on: bool,
    pub(crate) on_toggle: Msg,
}

impl<Msg> Switch<Msg> {
    /// Experimental: Công tắc có nhãn `label`, đang bật khi `on`. `on_toggle` phát ở mỗi lần bật/tắt; nên là thông điệp "đảo"
    /// chứ không mang giá trị mới, vì hai lần nhấp trước khi `view` chạy lại phát **cùng** một `on_toggle`.
    #[must_use]
    pub fn new(label: impl Into<String>, on: bool, on_toggle: Msg) -> Self {
        Self {
            label: label.into(),
            on,
            on_toggle,
        }
    }

    /// Experimental: Nhãn.
    #[must_use]
    pub fn label(&self) -> &str {
        &self.label
    }

    /// Experimental: Đang bật.
    #[must_use]
    pub fn is_on(&self) -> bool {
        self.on
    }
}

/// Bề rộng của rãnh: gấp đôi chiều cao của nó (`controls.icon_size`).
pub(crate) fn track_width(theme: &Theme) -> f32 {
    2.0 * theme.controls.icon_size
}

/// Bề rộng dành cho rãnh và khoảng cách trước nhãn; layout và vẽ cùng đọc.
pub(crate) fn track_slot(theme: &Theme) -> f32 {
    track_width(theme) + theme.spacing.sm
}
