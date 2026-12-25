//! [`MenuItem`]: mục của `Menu` và của `Select`, dữ liệu của `ListEntry::Menu`. Đường dẫn công khai là `widgets::menu`.

use crate::id::Key;

/// Experimental: An item of a [`Menu`](crate::widgets::menu::Menu) or [`Select`](crate::widgets::select::Select).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct MenuItem<Msg> {
    /// The item's key, unique within the menu.
    pub key: Key,
    /// A one-line label.
    pub label: String,
    /// The message when the item is chosen.
    pub on_select: Msg,
    /// Choosable. A non-choosable item is drawn dimmed, and arrow keys skip it.
    pub enabled: bool,
    /// The item is the current value (`selection` background, and is the active item when the menu opens).
    pub selected: bool,
}

impl<Msg> MenuItem<Msg> {
    /// Experimental: Item `key` labeled `label`, emitting `on_select` when chosen; choosable, not the current value.
    pub fn new(key: impl Into<Key>, label: impl Into<String>, on_select: Msg) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            on_select,
            enabled: true,
            selected: false,
        }
    }

    /// Experimental: Allows (default) or disallows choosing the item.
    #[must_use]
    pub fn enabled(mut self, yes: bool) -> Self {
        self.enabled = yes;
        self
    }

    /// Experimental: The item is the current value (not by default).
    #[must_use]
    pub fn selected(mut self, yes: bool) -> Self {
        self.selected = yes;
        self
    }
}
