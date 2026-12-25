//! `Select`: a button showing the chosen value, opening a [`Menu`] to change it. U-POPUP.
//!
//! The app keeps the state: the value (via each option's [`MenuItem::selected`]) and whether it is open. One `Select`
//! gives two elements, placed in two places of the tree because the menu must be the **last** child of the root
//! `Stack`:
//!
//! ```text
//! stack [ form (containing select.button()), select.menu() when the app has it open ]
//! ```
//!
//! - [`Select::button`] is a button with the select's key, labeled with the first `selected` option (else
//!   [`Select::placeholder`]) and a ▾ mark; click, Enter, Space or ↓ emit `on_open`.
//! - [`Select::menu`] anchors to that button and is no narrower than it; the selected item is the active item. Choosing
//!   an item emits its `on_select`; the app changes the value **and** closes the menu in `update`. On close focus
//!   returns to the button. Other behavior is in [`widgets::menu`](crate::widgets::menu).
//!
//! A select's key must be unique in the whole tree: the menu finds the button by key.

use crate::components::Element;
use crate::id::Key;
use crate::widgets::menu::{Menu, MenuItem};
use crate::widgets::popup::Anchor;

/// Experimental: Describes a select box; [`Select::button`] and [`Select::menu`] build the elements. Behavior is in the
/// module documentation.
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
    /// Experimental: A select box with no options. `key` is the button's key; `on_open` is emitted when the button is
    /// pressed, `on_dismiss` when the user closes the menu without choosing.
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

    /// Experimental: Appends an option at the end.
    #[must_use]
    pub fn option(mut self, option: MenuItem<Msg>) -> Self {
        self.options.push(option);
        self
    }

    /// Experimental: The button's text when no option is `selected` (empty by default).
    #[must_use]
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.placeholder = text.into();
        self
    }

    /// Experimental: Disables the button (not by default).
    #[must_use]
    pub fn disabled(mut self, yes: bool) -> Self {
        self.disabled = yes;
        self
    }
}

impl<Msg: Clone> Select<Msg> {
    /// Experimental: The button showing the value. Width follows the label; set `width` on the returned element so the
    /// button does not resize with the value. Do not change its key: the menu finds the button by key.
    pub fn button(&self) -> Element<Msg> {
        let selected = self.options.iter().find(|option| option.selected);
        let value = selected.map_or(&self.placeholder, |option| &option.label);
        Element::button(format!("{value}  ▾"), self.on_open.clone())
            .disabled(self.disabled)
            .activate_on_down()
            .with_key(self.key.clone())
    }

    /// Experimental: The menu of options; place it as the **last** child of the root `Stack` while the select is open.
    pub fn menu(&self) -> Element<Msg> {
        let menu = Menu::new(Anchor::Widget(self.key.clone()), self.on_dismiss.clone());
        let menu = self.options.iter().cloned().fold(menu, Menu::item);
        Element::menu(menu.match_width(true))
    }
}
