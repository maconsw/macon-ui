//! [`MenuItem`]: mục của `Menu` và của `Select`, dữ liệu của `ListEntry::Menu`. Đường dẫn công khai là `widgets::menu`.

use crate::id::Key;

/// Experimental: Một mục của [`Menu`](crate::widgets::menu::Menu) hay [`Select`](crate::widgets::select::Select).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct MenuItem<Msg> {
    /// Khoá của mục, duy nhất trong menu.
    pub key: Key,
    /// Nhãn một dòng.
    pub label: String,
    /// Thông điệp khi chọn mục.
    pub on_select: Msg,
    /// Chọn được. Mục không chọn được vẽ mờ, và phím mũi tên bỏ qua nó.
    pub enabled: bool,
    /// Mục là giá trị hiện tại (nền `selection`, và là mục hoạt động khi menu mở).
    pub selected: bool,
}

impl<Msg> MenuItem<Msg> {
    /// Experimental: Mục `key` có nhãn `label`, phát `on_select` khi được chọn; chọn được, không phải giá trị hiện tại.
    pub fn new(key: impl Into<Key>, label: impl Into<String>, on_select: Msg) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            on_select,
            enabled: true,
            selected: false,
        }
    }

    /// Experimental: Cho phép (mặc định) hay không cho phép chọn mục.
    #[must_use]
    pub fn enabled(mut self, yes: bool) -> Self {
        self.enabled = yes;
        self
    }

    /// Experimental: Mục là giá trị hiện tại (mặc định không).
    #[must_use]
    pub fn selected(mut self, yes: bool) -> Self {
        self.selected = yes;
        self
    }
}
