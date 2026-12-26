//! `Menu`: a list of commands in an anchored overlay. U-POPUP.
//!
//! # Structure
//! [`Element::menu`] builds a [`Popup`] whose content is existing widgets, so the app places it like a popup (the
//! **last** child of the root `Stack`, present in `view` means open) and there is no state to keep beyond whether it is
//! open:
//!
//! ```text
//! popup
//! └─ scroll_view @macon.menu.scroll    a menu taller than the window scrolls
//!    └─ list @macon.menu.items         one Tab stop, holds the active item
//!       ├─ list_entry @<item key>             controls.list_row_height tall
//!       └─ list_entry @macon.menu.separator.<n>   separator line (n counts from 0)
//! ```
//!
//! Item keys must be unique within a menu: a duplicate key is a `reconcile` error as among any siblings. Keys starting
//! with `macon.` belong to macon-ui.
//!
//! # Keyboard and mouse
//! Handled by `list` (`widgets::list`):
//! - ↑/↓ move the active item, Home/End go to the first/last item; they **skip** disabled items and separators, without
//!   wrapping;
//! - typing a character moves to the next choosable item whose label starts with it, wrapping, case-insensitive. Only
//!   one character at a time (characters typed in a row do not combine into a word), and diacritics must match (`d`
//!   does not reach "Đóng");
//! - Enter, Space or click emit the item's [`MenuItem::on_select`]. The menu does not close itself nor emit a close
//!   message with it: the app closes it in that message's `update`;
//! - Esc or a click outside emits `on_dismiss`; clicking a disabled item or separator does nothing.
//!
//! On opening, the menu takes focus; the active item is the first choosable `selected` item, else the first choosable
//! item, and is scrolled into the frame. When the menu was opened with the mouse, that item has no focus ring, so the first ↓
//! only shows the ring on it, unless it is `selected` or the pointer has moved over an item; the next ↓ moves on.
//!
//! # Painting
//! A `selected` item has a `selection` background and a 2 dp left bar like a list; disabled items are drawn dimmed. A
//! single-line label; if the menu is narrower than the label (only when the window is narrower than the label) the
//! label is clipped at the row edge.

use crate::components::kinds::list::ListEntry;
use crate::components::{Element, ElementKind};
use crate::engine::display_list::{RectPrimitive, TextPrimitive};
use crate::engine::geometry::{Point, Rect, Size};
use crate::id::Key;
use crate::layouts::{Insets, Length};
use crate::painter::{NodeCtx, Painter, has_area};
use crate::widgets::list;
use crate::widgets::popup::{Anchor, Popup};

pub use crate::components::kinds::menu::MenuItem;

/// Experimental: Describes a menu; built with the builder then passed to [`Element::menu`]. Behavior is in the module
/// documentation.
#[derive(Debug, Clone, PartialEq)]
pub struct Menu<Msg> {
    anchor: Anchor,
    on_dismiss: Msg,
    entries: Vec<ListEntry<Msg>>,
    separators: usize,
    match_width: bool,
}

impl<Msg> Menu<Msg> {
    /// Experimental: An empty menu next to `anchor`; `on_dismiss` is emitted when the user clicks outside or presses
    /// Esc.
    pub fn new(anchor: Anchor, on_dismiss: Msg) -> Self {
        Self {
            anchor,
            on_dismiss,
            entries: Vec::new(),
            separators: 0,
            match_width: false,
        }
    }

    /// Experimental: Appends an item at the end.
    #[must_use]
    pub fn item(mut self, item: MenuItem<Msg>) -> Self {
        self.entries.push(ListEntry::Menu(item));
        self
    }

    /// Experimental: Appends a separator at the end.
    #[must_use]
    pub fn separator(mut self) -> Self {
        let key = Key::new(format!("macon.menu.separator.{}", self.separators));
        self.separators += 1;
        self.entries.push(ListEntry::Separator(key));
        self
    }

    /// Experimental: The menu is no narrower than the anchor (off by default; see [`Popup::match_width`]).
    #[must_use]
    pub fn match_width(mut self, yes: bool) -> Self {
        self.match_width = yes;
        self
    }
}

impl<Msg> Element<Msg> {
    /// Experimental: An anchored menu (see [`Menu`] and the `widgets::menu` module documentation). Place it as the
    /// **last** child of the root `Stack`.
    pub fn menu(menu: Menu<Msg>) -> Self {
        let Menu {
            anchor,
            on_dismiss,
            entries,
            separators: _,
            match_width,
        } = menu;
        let mut items = Self::new(ElementKind::List).width(Length::Fill(1.0));
        for entry in entries {
            let enabled = matches!(&entry, ListEntry::Menu(item) if item.enabled);
            items = items.with_child(list::entry(entry).disabled(!enabled));
        }
        let content = Self::scroll_view(vec![items.with_key("macon.menu.items")])
            .padding(Insets::all(PADDING))
            .with_key("macon.menu.scroll");
        Self::popup(
            Popup::new(anchor, content)
                .on_dismiss(on_dismiss)
                .match_width(match_width),
        )
    }
}

/// Đệm quanh các mục (dp): giữ nền của mục đầu và cuối trong góc bo của khung.
const PADDING: f32 = 4.0;

/// Vẽ một mục: nền như hàng danh sách, rồi nhãn sát trái vùng nội dung.
pub(crate) fn paint_item<Msg>(painter: &mut Painter<'_>, ctx: &NodeCtx<'_>, item: &MenuItem<Msg>) {
    let rect = ctx.node.rect;
    if !has_area(rect) {
        return;
    }
    painter.set_clip(ctx.node.clip);
    list::paint_row_surface(painter, ctx, item.selected.then(|| list::bar_rect(rect)));
    let theme = painter.theme;
    let content = ctx.node.content;
    // Hộp chữ = `measured` trừ padding, như nút.
    let height = ctx.node.measured.height - ctx.padding.top - ctx.padding.bottom;
    let origin = Point::new(
        painter.snap(content.origin.x),
        painter.snap(content.origin.y + ((content.size.height - height) / 2.0).max(0.0)),
    );
    let color = painter.fade(theme.colors.on_surface, ctx.style.disabled);
    let style = theme.typography.style_for(ctx.style.text);
    let text = TextPrimitive::new(origin, &item.label, color, style);
    list::text_run(painter, ctx.node.clip, rect, rect, text);
}

/// Vẽ đường ngăn giữa hàng. Là trang trí nên không mờ theo cờ vô hiệu mà mọi đường ngăn đều mang.
pub(crate) fn paint_separator(painter: &mut Painter<'_>, ctx: &NodeCtx<'_>) {
    let rect = ctx.node.rect;
    let width = painter.theme.controls.outline_width;
    let y = painter.snap(rect.origin.y + (rect.size.height - width) / 2.0);
    let line = Rect::new(
        Point::new(rect.origin.x, y),
        Size::new(rect.size.width, width),
    );
    if has_area(line) {
        painter.set_clip(ctx.node.clip);
        painter.rect(RectPrimitive::new(line, painter.theme.colors.border));
    }
}
