//! [`ListEntry`], [`ListItem`], [`ListHeader`]: hàng của danh sách, dữ liệu của `ElementKind::ListEntry`, cùng tên loại của
//! node `list` và của hàng. Đường dẫn công khai là `macon_ui::widgets::list::..`; nhóm (`ListSection`, `ListView`) ở đó.

use crate::callback::Callback;
use crate::components::kinds::menu::MenuItem;
use crate::components::kinds::table::TableRow;
use crate::components::kinds::tabs::StatusBadge;
use crate::engine::geometry::Point;
use crate::id::Key;

/// Kind name of a `list` node (`ElementKind::tag`).
pub(crate) const LIST_TAG: &str = "list";
/// Kind name of a row (`ElementKind::tag`).
pub(crate) const ENTRY_TAG: &str = "list_entry";

/// Experimental: One item of a list.
///
/// Build it with [`ListItem::new`] and the `secondary`, `leading`, `trailing`, `selected`, `on_activate` functions (the
/// struct is `#[non_exhaustive]`: code outside the crate cannot build it with a literal).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ListItem<Msg> {
    /// Key of the item, unique within the whole list (shared with group keys).
    pub key: Key,
    /// Primary text.
    pub primary: String,
    /// Secondary text, right after the primary text (`caption` size).
    pub secondary: Option<String>,
    /// Status badge at the start of the row (icon, optional short text; status is never color alone).
    pub leading: Option<StatusBadge>,
    /// Text at the right edge of the row.
    pub trailing: Option<String>,
    /// The item is selected (held by the app).
    pub selected: bool,
    /// Emitted when the user selects the item (click, Space; Enter if there is no `on_activate`).
    pub on_select: Msg,
    /// Emitted when the user activates the item (double-click, Enter). Without it `on_select` is used.
    pub on_activate: Option<Msg>,
    /// Message for a context menu request on the row; empty once the row is in the tree (`widgets::list::entry` moves
    /// it to the element).
    pub on_context_menu: Option<Callback<Point, Msg>>,
}

impl<Msg> ListItem<Msg> {
    /// Experimental: Item `key` with primary text `primary`, emits `on_select` when selected.
    pub fn new(key: impl Into<Key>, primary: impl Into<String>, on_select: Msg) -> Self {
        Self {
            key: key.into(),
            primary: primary.into(),
            secondary: None,
            leading: None,
            trailing: None,
            selected: false,
            on_select,
            on_activate: None,
            on_context_menu: None,
        }
    }

    /// Experimental: Sets the secondary text.
    #[must_use]
    pub fn secondary(mut self, text: impl Into<String>) -> Self {
        self.secondary = Some(text.into());
        self
    }

    /// Experimental: Sets the status badge at the start of the row.
    #[must_use]
    pub fn leading(mut self, badge: StatusBadge) -> Self {
        self.leading = Some(badge);
        self
    }

    /// Experimental: Sets the text at the right edge.
    #[must_use]
    pub fn trailing(mut self, text: impl Into<String>) -> Self {
        self.trailing = Some(text.into());
        self
    }

    /// Experimental: Sets whether the item is selected.
    #[must_use]
    pub fn selected(mut self, yes: bool) -> Self {
        self.selected = yes;
        self
    }

    /// Experimental: Sets the activation message (double-click, Enter).
    #[must_use]
    pub fn on_activate(mut self, msg: Msg) -> Self {
        self.on_activate = Some(msg);
        self
    }

    /// Experimental: Sets the message for a context menu request on the row (secondary button, ContextMenu key,
    /// Shift+F10); the rules are at [`Element::on_context_menu`](crate::components::Element::on_context_menu). The row
    /// is not selected along with it: the app selects it itself if it wants to.
    #[must_use]
    pub fn on_context_menu(mut self, f: impl Fn(Point) -> Msg + Send + Sync + 'static) -> Self {
        self.on_context_menu = Some(Callback::new(f));
        self
    }
}

/// Experimental: Header row of a group (internal to
/// [`ElementKind::ListEntry`](crate::components::ElementKind::ListEntry); built with
/// [`Element::list`](crate::components::Element::list)).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ListHeader<Msg> {
    /// Key of the group (also the key of the row).
    pub key: Key,
    /// Group name.
    pub title: String,
    /// The group is collapsed (chevron ▸).
    pub collapsed: bool,
    /// Emitted when collapsing/expanding.
    pub on_toggle: Option<Msg>,
}

impl<Msg> ListHeader<Msg> {
    /// Experimental: Header `title` of group `key`, expanded and not collapsible by the user. For
    /// [`VirtualRow::Header`](crate::widgets::virtual_list::VirtualRow::Header); `Element::list` builds headers from
    /// `ListSection` itself.
    pub fn new(key: impl Into<Key>, title: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            title: title.into(),
            collapsed: false,
            on_toggle: None,
        }
    }

    /// Experimental: Sets whether the group is collapsed.
    #[must_use]
    pub fn collapsed(mut self, yes: bool) -> Self {
        self.collapsed = yes;
        self
    }

    /// Experimental: Sets the collapse/expand message (carries no value: the app flips `collapsed` itself).
    #[must_use]
    pub fn on_toggle(mut self, msg: Msg) -> Self {
        self.on_toggle = Some(msg);
        self
    }
}

/// Experimental: One row of a `list` node (built with [`Element::list`](crate::components::Element::list); outside a
/// list it still paints and takes clicks, but has no active item and no keyboard).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum ListEntry<Msg> {
    /// Group header.
    Header(ListHeader<Msg>),
    /// Item.
    Item {
        /// Item.
        item: ListItem<Msg>,
        /// The item belongs to a group with a header (indented; ← collapses its group).
        grouped: bool,
    },
    /// Multi-cell row (U-TABLE).
    Cells(TableRow<Msg>),
    /// Experimental: Menu item (U-POPUP); built with [`Element::menu`](crate::components::Element::menu). Has a natural
    /// width that follows its label, unlike the rows above.
    Menu(MenuItem<Msg>),
    /// Experimental: Menu separator (U-POPUP), has only a key: not selectable, lower than other rows.
    Separator(Key),
    /// Experimental: A row whose only child is an element chosen by the application, built by
    /// [`VirtualRow::content`](crate::widgets::virtual_list::VirtualRow::content). It draws nothing itself and has no
    /// message.
    Content(Key),
}

impl<Msg> ListEntry<Msg> {
    /// Experimental: Key of the row.
    pub fn key(&self) -> &Key {
        match self {
            Self::Header(header) => &header.key,
            Self::Item { item, .. } => &item.key,
            Self::Cells(row) => &row.key,
            Self::Menu(item) => &item.key,
            Self::Separator(key) | Self::Content(key) => key,
        }
    }
}
