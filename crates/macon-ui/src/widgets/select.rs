//! `Select`: nút hiện giá trị đang chọn, mở một [`Menu`] để đổi. U-POPUP.
//!
//! App giữ trạng thái: giá trị (qua [`MenuItem::selected`] của mỗi lựa chọn) và đang mở hay không. Một `Select` cho hai phần
//! tử, đặt ở hai chỗ của cây vì menu phải là con **cuối** của `Stack` gốc:
//!
//! ```text
//! stack [ form (có select.button()), select.menu() khi app đang mở nó ]
//! ```
//!
//! - [`Select::button`] là một nút có khoá của select, nhãn là lựa chọn `selected` đầu tiên (không có thì
//!   [`Select::placeholder`]) và dấu ▾; nhấp, Enter, Space hay ↓ phát `on_open`.
//! - [`Select::menu`] neo vào nút đó và không hẹp hơn nó; mục đang chọn là mục hoạt động. Chọn một mục phát `on_select` của mục;
//!   app đổi giá trị **và** đóng menu trong `update`. Đóng thì focus về nút. Hành vi khác ở [`widgets::menu`](crate::widgets::menu).
//!
//! Khoá của select phải duy nhất trong cả cây: menu tìm nút theo khoá.

use crate::components::Element;
use crate::id::Key;
use crate::widgets::menu::{Menu, MenuItem};
use crate::widgets::popup::Anchor;

/// Experimental: Mô tả một ô chọn; [`Select::button`] và [`Select::menu`] dựng phần tử. Hành vi ở tài liệu module.
#[derive(Debug, Clone, PartialEq)]
pub struct Select<Msg> {
    key: Key,
    on_open: Msg,
    on_dismiss: Msg,
    options: Vec<MenuItem<Msg>>,
    placeholder: String,
    disabled: bool,
}

impl<Msg> Select<Msg> {
    /// Experimental: Ô chọn không có lựa chọn nào. `key` là khoá của nút; `on_open` phát ra khi bấm nút, `on_dismiss` khi người
    /// dùng đóng menu mà không chọn.
    pub fn new(key: impl Into<Key>, on_open: Msg, on_dismiss: Msg) -> Self {
        Self {
            key: key.into(),
            on_open,
            on_dismiss,
            options: Vec::new(),
            placeholder: String::new(),
            disabled: false,
        }
    }

    /// Experimental: Thêm một lựa chọn vào cuối.
    #[must_use]
    pub fn option(mut self, option: MenuItem<Msg>) -> Self {
        self.options.push(option);
        self
    }

    /// Experimental: Chữ của nút khi không lựa chọn nào `selected` (mặc định rỗng).
    #[must_use]
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.placeholder = text.into();
        self
    }

    /// Experimental: Vô hiệu nút (mặc định không).
    #[must_use]
    pub fn disabled(mut self, yes: bool) -> Self {
        self.disabled = yes;
        self
    }
}

impl<Msg: Clone> Select<Msg> {
    /// Experimental: Nút hiện giá trị. Bề rộng theo nhãn; đặt `width` trên phần tử trả về để nút không đổi cỡ theo giá trị.
    /// Không đổi khoá của nó: menu tìm nút theo khoá.
    pub fn button(&self) -> Element<Msg> {
        let selected = self.options.iter().find(|option| option.selected);
        let value = selected.map_or(&self.placeholder, |option| &option.label);
        Element::button(format!("{value}  ▾"), self.on_open.clone())
            .disabled(self.disabled)
            .activate_on_down()
            .with_key(self.key.clone())
    }

    /// Experimental: Menu các lựa chọn; đặt làm con **cuối** của `Stack` gốc khi ô chọn đang mở.
    pub fn menu(&self) -> Element<Msg> {
        let menu = Menu::new(Anchor::Widget(self.key.clone()), self.on_dismiss.clone());
        let menu = self.options.iter().cloned().fold(menu, Menu::item);
        Element::menu(menu.match_width(true))
    }
}
