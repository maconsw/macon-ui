//! [`Checkbox`], [`CheckState`]: mô tả của ô đánh dấu, dữ liệu của `ElementKind::Checkbox`. Đường dẫn công khai là
//! `macon_ui::widgets::checkbox::..`; phần vẽ và hợp đồng với app ở đó.

use crate::themes::Theme;

/// Experimental: The displayed state of a [`Checkbox`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum CheckState {
    /// Experimental: Unchecked.
    #[default]
    Unchecked,
    /// Experimental: Checked.
    Checked,
    /// Experimental: Partially checked (for example "select all" when only some items are selected). This is display
    /// only: a click still emits `on_toggle` and the app decides the next state; suggestion: go from `Mixed` to
    /// [`Checked`](Self::Checked) (select all).
    Mixed,
}

/// Experimental: `true` is [`CheckState::Checked`], `false` is [`CheckState::Unchecked`].
impl From<bool> for CheckState {
    fn from(checked: bool) -> Self {
        if checked {
            Self::Checked
        } else {
            Self::Unchecked
        }
    }
}

/// Experimental: Labeled checkbox; pass it to [`Element::checkbox`](crate::components::Element::checkbox).
#[derive(Debug, Clone, PartialEq)]
pub struct Checkbox<Msg> {
    pub(crate) label: String,
    pub(crate) state: CheckState,
    pub(crate) on_toggle: Msg,
}

impl<Msg> Checkbox<Msg> {
    /// Experimental: A box labeled `label` in state `state` (a `bool` works too). `on_toggle` is emitted on every
    /// toggle; it should be a "flip" message rather than carry the new value, since two clicks before `view` runs again
    /// emit the **same** `on_toggle`.
    #[must_use]
    pub fn new(label: impl Into<String>, state: impl Into<CheckState>, on_toggle: Msg) -> Self {
        Self {
            label: label.into(),
            state: state.into(),
            on_toggle,
        }
    }

    /// Experimental: Label.
    #[must_use]
    pub fn label(&self) -> &str {
        &self.label
    }

    /// Experimental: The displayed state.
    #[must_use]
    pub fn state(&self) -> CheckState {
        self.state
    }
}

/// Bề rộng dành cho ô vuông và khoảng cách trước nhãn; layout và vẽ cùng đọc.
pub(crate) fn box_slot(theme: &Theme) -> f32 {
    theme.controls.icon_size + theme.spacing.sm
}
