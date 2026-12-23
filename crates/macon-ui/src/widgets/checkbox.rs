//! `Checkbox` (experimental, U-CHECKBOX): ô đánh dấu có nhãn.
//!
//! App giữ trạng thái: widget hiện [`Checkbox::state`] và phát `on_toggle`; app đổi trạng thái trong `update`.
//!
//! ```
//! use macon_ui::components::Element;
//! use macon_ui::widgets::checkbox::Checkbox;
//!
//! #[derive(Debug, Clone, PartialEq)]
//! enum Msg {
//!     ToggleAutosave,
//! }
//!
//! let autosave = true;
//! let view: Element<Msg> =
//!     Element::checkbox(Checkbox::new("Tự lưu", autosave, Msg::ToggleAutosave)).with_key("autosave");
//! ```
//!
//! Nhãn một dòng, không xuống dòng; bề rộng `Fixed` hẹp hơn nhãn thì nhãn tràn ra phải, như nút.

use crate::components::{Element, ElementKind};

pub use crate::components::kinds::checkbox::{CheckState, Checkbox};

impl<Msg> Element<Msg> {
    /// Experimental: Ô đánh dấu có nhãn (xem [`crate::widgets::checkbox`]).
    #[must_use]
    pub fn checkbox(c: Checkbox<Msg>) -> Self {
        Self::new(ElementKind::Checkbox(c))
    }
}
