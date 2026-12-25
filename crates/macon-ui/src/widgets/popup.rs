//! `Popup`: overlay anchored to a widget or a point (the basis of menus, pickers). U-POPUP.
//!
//! # Structure
//! Popup is an overlay layer like [`Modal`](crate::widgets::modal): the app holds the open/closed state, a popup
//! present in `view` is open. Make it the **last** child of the root `Stack`, not next to the anchor: this way it
//! paints on top and is not clipped by the anchor's parent.
//!
//! ```text
//! stack [ form (with button "file"), popup anchored to "file" while the app has it open ]
//! ```
//!
//! # Placement
//! - The allowed area is the rect of the `popup` node (fills the parent `Stack`; for the root `Stack` it is the
//!   window). The content is never larger than this area, even when it sets a `Fixed` size; put long content in a
//!   `scroll_view`.
//! - The content sits below the anchor, `spacing.xs` away (no gap when the anchor is a point), left edge aligned with
//!   the anchor's left edge. Without room below it flips above; if neither side has room it goes below and is clamped
//!   into the area, possibly covering the anchor. Horizontally it is only clamped.
//! - The position is recomputed on every layout from the anchor's **scrolled** rect. When the anchor is scrolled out of
//!   sight the popup sits against the edge of the area; with no anchor (no longer in the tree, placed after the popup,
//!   a non-finite point) the popup is in the middle of the area. A popup does not close itself: when the app drops the
//!   anchor, it drops the popup too.
//!
//! # Behavior
//! Focus scope, focus restore, hit-test and Esc are **the same code** as for `Modal` (`dispatch`), so the rules at
//! [`widgets::modal`](crate::widgets::modal) apply as they are:
//! - pressing and releasing outside the content, or an Esc that the focused widget does not keep, emits
//!   [`Popup::on_dismiss`] of the topmost layer. That click does not reach the widget underneath, so clicking the
//!   opening button again only closes the popup;
//! - Tab cycles within the popup; on open focus goes to [`Popup::initial_focus`] or the first focusable widget, on
//!   close focus returns to where it was;
//! - a popup in a modal, or a popup over a popup, is a later child in the same `Stack`; each Esc or outside click
//!   closes one layer.
//!
//! Painting: a frame around the content (`Surface` background, `Outline` border, `radius.medium` corners, changeable
//! with styles set on the `popup` element itself), no scrim. Popup adds no padding to the content.

use crate::components::{Element, ElementKind};
use crate::id::Key;

pub use crate::components::kinds::popup::Anchor;

/// Experimental: Describes an anchored overlay; build it with the builders then pass it to [`Element::popup`]. Behavior
/// is in the module documentation.
#[derive(Debug, Clone, PartialEq)]
pub struct Popup<Msg> {
    content: Box<Element<Msg>>,
    anchor: Anchor,
    on_dismiss: Option<Msg>,
    initial_focus: Option<Key>,
    match_width: bool,
}

impl<Msg> Popup<Msg> {
    /// Experimental: Popup showing `content` next to `anchor`; no `on_dismiss`, width follows content.
    pub fn new(anchor: Anchor, content: Element<Msg>) -> Self {
        Self {
            content: Box::new(content),
            anchor,
            on_dismiss: None,
            initial_focus: None,
            match_width: false,
        }
    }

    /// Experimental: Message emitted when the user clicks outside the content or presses Esc.
    #[must_use]
    pub fn on_dismiss(mut self, m: Msg) -> Self {
        self.on_dismiss = Some(m);
        self
    }

    /// Experimental: Key of the widget (in the content) that receives focus when the popup opens; same lookup rules as
    /// [`Modal::initial_focus`](crate::widgets::modal::Modal::initial_focus).
    #[must_use]
    pub fn initial_focus(mut self, key: impl Into<Key>) -> Self {
        self.initial_focus = Some(key.into());
        self
    }

    /// Experimental: The content is no narrower than the anchor (off by default). No effect when the anchor is a point.
    #[must_use]
    pub fn match_width(mut self, yes: bool) -> Self {
        self.match_width = yes;
        self
    }
}

impl<Msg> Element<Msg> {
    /// Experimental: Anchored overlay (see [`Popup`] and the documentation of module `widgets::popup`). Make it the
    /// **last** child of the root `Stack`.
    pub fn popup(p: Popup<Msg>) -> Self {
        let Popup {
            content,
            anchor,
            on_dismiss,
            initial_focus,
            match_width,
        } = p;
        Self::new(ElementKind::Popup {
            anchor,
            on_dismiss,
            initial_focus,
            match_width,
        })
        .with_child(*content)
        .fill()
    }
}
