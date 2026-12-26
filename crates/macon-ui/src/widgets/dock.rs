//! `Dock` (experimental, U-DOCK): composable panel frame. A container of nested splits, each pane a group of tabs.
//!
//! The app holds the layout in a [`DockTree`]. [`Element::dock`] draws it and emits [`DockAction`] when the user picks
//! a tab, closes a tab or drags a divider; the app calls [`DockTree::apply`] with the received action, or ignores it to
//! refuse (for example an unsaved file).
//!
//! ```
//! use macon_ui::components::Element;
//! use macon_ui::id::Key;
//! use macon_ui::widgets::dock::{Dock, DockAction, DockSide, DockTab, DockTarget, DockTree};
//!
//! #[derive(Debug, Clone, PartialEq)]
//! enum Msg {
//!     Dock(DockAction),
//! }
//! // The app holds `tree`; `update`: `Msg::Dock(action) => { self.tree.apply(action).ok(); }`.
//! let mut tree = DockTree::new(["main.rs", "lib.rs"].map(Key::new))?;
//! tree.insert(Key::new("log"), DockTarget::Edge(DockSide::Bottom))?;
//! let view: Element<Msg> = Element::dock(Dock::new(
//!     &tree,
//!     |key| DockTab::new(key.as_str()).closable(true),
//!     |key| Element::label(format!("Content of {}", key.as_str())),
//!     Msg::Dock,
//! ));
//! assert_eq!(view.children().len(), 5, "two tab bars, two contents, one divider");
//! # Ok::<(), macon_ui::widgets::dock::DockError>(())
//! ```
//!
//! # Rearranging
//!
//! Dragging a tab more than 6 dp and dropping emits one [`DockAction::Move`]. During the drag, the dock highlights
//! where the tab will land and does not call `view`:
//!
//! - over a tab bar: [`DockTarget::Group`], inserted at the pointer position (including in its own bar);
//! - the middle of a group's content: to the end of that group; near an edge of the content (a quarter):
//!   [`DockTarget::Beside`], splits the group in two;
//! - against the outer edge of the dock: [`DockTarget::Edge`], adds a pane at that edge.
//!
//! Esc, pressing another mouse button, or the window losing focus abandons the drag. Dropping at the original place or
//! outside the dock emits nothing. Holding a tab at the end of an overflowing tab bar makes the bar scroll toward that
//! side by itself.
//!
//! If a focused tab bar loses its last panel, focus follows that panel to the new bar, if the app applies the action
//! immediately.
//!
//! Keyboard, while a tab bar is focused, for the selected tab: Ctrl+Shift+←/→ moves it one place, past the end it goes
//! to the previous or next group and focus follows; Alt+Shift+arrow splits it off to that side of the group;
//! Ctrl+Alt+Shift+arrow sends it to that edge of the dock. `Ui::on_key` sees these keys first, so the app can change
//! them. The app can also call `apply` with [`DockAction::Move`] itself (button, command). WCAG 2.5.7 requires a way to
//! move with a pointer without dragging: the app provides it. [`DockTree::to_spec`] gives plain data for the app to
//! save, [`DockTree::from_spec`] rebuilds it.
//!
//! # Panel state
//!
//! The content of each panel is a direct child of the `dock` node with key [`dock_panel_key`] (replacing any key the
//! content element already had), so splitting, merging or moving between groups does not change its id: scroll
//! position, text being composed, canvas and focus are preserved. Panels in **unselected** tabs are not in the tree, so
//! they lose that state when switching tabs: the app keeps its own data.
//!
//! # Size
//!
//! Each split keeps the ratio of its first pane, in `[0.05, 0.95]`. No group is smaller than [`Dock::min_group`]; when
//! the dock is too small for every group, the two panes of a split take shares in proportion to their minimum sizes,
//! and content is clipped. A small window does not change the ratios the app holds. By default the dock is `Fill` on
//! both axes.
//!
//! # Mouse and keyboard
//!
//! Dividers use exactly the rules of [`crate::widgets::split`]: dragging does not call `view`, one
//! [`DockAction::Resize`] on release if the divider moved, and the drag is abandoned when the window loses focus, a
//! modal opens, the dock is disabled or that split disappears. On a focused divider, arrows move 16 dp, Home/End go to
//! the two edges, each emitted immediately. Tab follows tree order: tab bar, content, divider. Tab bar keys are at
//! [`crate::widgets::tabs`]; the app moves focus to a tab bar with [`dock_tabs_key`].
//!
//! Like a `split` pane, each content is clipped to the pane: the focus ring of a widget flush with the edge is drawn
//! inside that edge, over the widget. A `padding` of at least `Theme::controls.focus_ring_width` keeps it off the widget.

use crate::components::kinds::dock::{DockPart, dock_splitter_key};
use crate::components::{Element, ElementKind};
use crate::engine::display_list::RectPrimitive;
use crate::engine::geometry::Rect;
use crate::painter::{Painter, scale_alpha};

pub use crate::components::kinds::dock::{Dock, DockParts, DockTab, dock_panel_key, dock_tabs_key};
pub use crate::dock_model::{
    DockAction, DockError, DockSide, DockSpec, DockTarget, DockTree, GroupId, SplitId,
};
pub use crate::layout_types::SplitAxis;

/// Độ đậm của nền hình xem trước.
const PREVIEW_ALPHA: f32 = 0.18;
/// Bề dày (dp) của viền hình xem trước.
const PREVIEW_BORDER: f32 = 2.0;

/// Vẽ chỗ tab đang kéo sẽ rơi vào (`WidgetState::drop_preview`): nền `primary` trong suốt với viền `primary`. Vùng hẹp hơn hai lần
/// viền (vạch chỉ chỗ chèn) thì đặc.
pub(crate) fn paint_preview(painter: &mut Painter<'_>, rect: Rect) {
    let primary = painter.theme.colors.primary;
    let narrow = rect.size.width.min(rect.size.height) <= 2.0 * PREVIEW_BORDER;
    painter.rect(if narrow {
        RectPrimitive::new(rect, primary)
    } else {
        let fill = scale_alpha(primary, PREVIEW_ALPHA);
        RectPrimitive::new(rect, fill).bordered(PREVIEW_BORDER, primary)
    });
}

impl<Msg> Element<Msg> {
    /// Experimental: Composable panel frame (see [`crate::widgets::dock`]). `Fill` on both axes by default. Node
    /// children in tree order: first pane, divider, second pane; each group is a tab bar ([`dock_tabs_key`]) then
    /// content ([`dock_panel_key`]).
    #[must_use]
    pub fn dock(dock: Dock<Msg>) -> Self {
        let Dock {
            parts,
            children,
            empty,
        } = dock;
        let placeholder = empty.filter(|_| children.is_empty());
        let node = Self::new(ElementKind::Dock(parts)).fill();
        let node = children.into_iter().fold(node, |node, part| {
            node.with_child(match part {
                DockPart::Tabs(group, bar) => Self::tab_bar(bar).with_key(dock_tabs_key(group)),
                DockPart::Panel(panel, content) => content.with_key(dock_panel_key(&panel)),
                DockPart::Splitter(split, axis) => {
                    Self::new(ElementKind::Splitter(axis)).with_key(dock_splitter_key(split))
                }
            })
        });
        match placeholder {
            Some(element) => node.with_child(*element),
            None => node,
        }
    }
}
