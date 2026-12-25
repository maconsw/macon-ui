//! [`Switch`]: mô tả của công tắc, dữ liệu của `ElementKind::Switch`. Đường dẫn công khai là `macon_ui::widgets::switch::..`;
//! phần vẽ và hợp đồng với app ở đó.

use crate::themes::Theme;

/// Experimental: An on/off switch with a label; pass it to [`Element::switch`](crate::components::Element::switch).
#[derive(Debug, Clone, PartialEq)]
pub struct Switch<Msg> {
    pub(crate) label: String,
    pub(crate) on: bool,
    pub(crate) on_toggle: Msg,
}

impl<Msg> Switch<Msg> {
    /// Experimental: A switch labelled `label`, on when `on`. `on_toggle` is emitted on every toggle; it should be a
    /// "flip" message rather than carry the new value, because two clicks before `view` runs again emit the **same**
    /// `on_toggle`.
    #[must_use]
    pub fn new(label: impl Into<String>, on: bool, on_toggle: Msg) -> Self {
        Self {
            label: label.into(),
            on,
            on_toggle,
        }
    }

    /// Experimental: Label.
    #[must_use]
    pub fn label(&self) -> &str {
        &self.label
    }

    /// Experimental: Whether it is on.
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
