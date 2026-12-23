//! [`Checkbox`], [`CheckState`]: mô tả của ô đánh dấu, dữ liệu của `ElementKind::Checkbox`. Đường dẫn công khai là
//! `macon_ui::widgets::checkbox::..`; phần vẽ và hợp đồng với app ở đó.

use crate::themes::Theme;

/// Experimental: Trạng thái hiện của một [`Checkbox`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum CheckState {
    /// Experimental: Chưa chọn.
    #[default]
    Unchecked,
    /// Experimental: Đã chọn.
    Checked,
    /// Experimental: Chọn một phần (ví dụ "chọn tất cả" khi chỉ vài mục được chọn). Chỉ là cách hiện: nhấp vẫn phát
    /// `on_toggle` và app quyết trạng thái kế; gợi ý: từ `Mixed` chuyển sang [`Checked`](Self::Checked) (chọn tất cả).
    Mixed,
}

/// Experimental: `true` là [`CheckState::Checked`], `false` là [`CheckState::Unchecked`].
impl From<bool> for CheckState {
    fn from(checked: bool) -> Self {
        if checked {
            Self::Checked
        } else {
            Self::Unchecked
        }
    }
}

/// Experimental: Ô đánh dấu có nhãn; đưa vào [`Element::checkbox`](crate::components::Element::checkbox).
#[derive(Debug, Clone, PartialEq)]
pub struct Checkbox<Msg> {
    pub(crate) label: String,
    pub(crate) state: CheckState,
    pub(crate) on_toggle: Msg,
}

impl<Msg> Checkbox<Msg> {
    /// Experimental: Ô có nhãn `label` ở trạng thái `state` (`bool` cũng được). `on_toggle` phát ở mỗi lần bật/tắt; nên là
    /// thông điệp "đảo" chứ không mang giá trị mới, vì hai lần nhấp trước khi `view` chạy lại phát **cùng** một `on_toggle`.
    #[must_use]
    pub fn new(label: impl Into<String>, state: impl Into<CheckState>, on_toggle: Msg) -> Self {
        Self {
            label: label.into(),
            state: state.into(),
            on_toggle,
        }
    }

    /// Experimental: Nhãn.
    #[must_use]
    pub fn label(&self) -> &str {
        &self.label
    }

    /// Experimental: Trạng thái đang hiện.
    #[must_use]
    pub fn state(&self) -> CheckState {
        self.state
    }
}

/// Bề rộng dành cho ô vuông và khoảng cách trước nhãn; layout và vẽ cùng đọc.
pub(crate) fn box_slot(theme: &Theme) -> f32 {
    theme.controls.icon_size + theme.spacing.sm
}
