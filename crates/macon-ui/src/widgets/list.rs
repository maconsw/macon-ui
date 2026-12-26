//! `ListView`: a grouped list with selection (U-LIST), used for the sidebar (spec 7.2) and the command palette.
//!
//! # Model
//!
//! [`Element::list`] builds **one `list` node whose rows are keyed children**, not a leaf that paints the whole list
//! itself:
//!
//! ```text
//! list                       focusable (one Tab stop), holds the `active_item` state
//! ├─ list_entry @<group key>   group header (if the group has a `title`): ▾/▸ and group name
//! ├─ list_entry @<item key>    item
//! └─ ...                       every row is `controls.list_row_height` tall, as wide as the list
//! ```
//!
//! Rows are real widgets (with a `WidgetId` by key, ADR 0017 H6), so **everything about the pointer** (hit-test, hover,
//! press, capture, double-click counting, modal scope, the empty area when scrolled out of the frame, hit area checks)
//! goes through exactly one area definition of the `InputIndex`; the list computes no area of its own. Group keys and
//! item keys **share one space** within a list (they are siblings under the same parent): a duplicate key is a
//! `reconcile` error like any duplicate key among siblings.
//!
//! # State: `active_item`
//!
//! The **active** item is the one the keyboard is pointing at (the focus ring is drawn around that row when the list
//! has focus). It is the `WidgetState::active_item` of the `list` node (the row key; may be a group header row),
//! separate from the **selected** item (`ListItem::selected`, held by the app and passed in through `view`). There are
//! **three write paths**, in two groups of sources, all through the setter `UiRuntime::set_active_item` (H5): user
//! actions (`dispatch`: pressing a row in `press`, navigation keys in `list_navigate`) and the frame settle step
//! `dispatch::settle_active`, which makes the stored value **always point to an existing row** (`resolve_active`).
//! Painting the focus ring and scroll-into-view only **read** the settled value.
//!
//! `resolve_active` is the **only definition** of the "active row": the stored key if that row still exists; otherwise
//! the first selected item; otherwise the first row; an empty list has none.
//!
//! # Keyboard
//!
//! When the `list` has focus (`respond`, a pure function; every key goes through it, repeats included):
//!
//! | Key | Action |
//! |---|---|
//! | ↑ / ↓ | move the active item one row (no wrap-around; stops at the start/end); repeats while held |
//! | Home / End | go to the first / last row; repeats do nothing more |
//! | Enter | item: `on_activate`, without it `on_select`; group header: `on_toggle` |
//! | Space | item: `on_select`; group header: `on_toggle` |
//! | ← | expanded header: `on_toggle` (collapse). Item in a group with an expanded header: active jumps to the header then `on_toggle` (so the active item does not vanish when the group collapses). Group without `on_toggle`: nothing |
//! | → | collapsed header: `on_toggle` (expand). Otherwise: nothing |
//!
//! Keys with Ctrl/Alt/Logo, PageUp/PageDown and all other keys are not used by the list; because the list has its own
//! behavior they are swallowed as on a button (they do not reach the app). Tab/Shift+Tab leaves the list (one Tab stop
//! for the whole list). `on_toggle` is a message that **carries no value**: the app flips `collapsed` itself, so ← only
//! emits when the group is expanded and → only when it is collapsed (otherwise repeated key presses would close and
//! then reopen it).
//!
//! # Mouse
//!
//! Pressing a row: the list takes focus, that row becomes the active item (at press time, as a button takes focus at
//! press) and it does **not** scroll (scrolling between press and release would move the row out from under the
//! pointer). Releasing on that same row is a click (`click`): **odd** clicks of a sequence (500 ms, same row) select
//! (`on_select`) or, for a group header, `on_toggle`; **even** ones (double-click) activate (`on_activate`, without it
//! `on_select`; group header: nothing, so a double-click does not close and reopen the group).
//!
//! # Scrolling
//!
//! Moving the active item with keys reports `ScrollIntent::KeyboardFocus(list)` (the same path as Tabbing into a
//! widget): the U7 arbiter decides, and `active_row` is the box brought into view (the active row, not the whole list
//! thousands of dp tall). The list **never scrolls itself** anywhere.
//!
//! # Painting
//!
//! - Item row: `selection` background and a 2 dp `primary` left bar if selected; `on_surface` hover/pressed layer;
//!   badge (icon + short text) at the start; primary text (`on_surface`), secondary text right after it (same text run,
//!   as a `caption`-sized **span**), trailing text (`trailing`) at the right edge. Items in a group with a header are
//!   indented by the chevron width.
//! - Header row: chevron ▾ (expanded) / ▸ (collapsed) and group name (`text_secondary`, `caption`).
//! - The focus ring of the active row (when the list has focus and the window has focus) lies **inside** the row
//!   (`controls.focus_ring_width`): the ring occupies exactly the row's `rect`, so when the row is entirely in view
//!   (after scroll-into-view by keyboard, test `random_reference_model_agrees_with_the_widget`) the two sides are not
//!   cut by the `ScrollView` clip.
//! - Text positions and cut points use **real** measurements (U-LIST-MEASURE): right before painting, `UiApp` computes
//!   the geometry of the visible rows (an edge model on the pixel grid, the text origin is the clip's left edge),
//!   measures every string it needs and remembers results by (text, type style, scale, text generation) in `RowTexts`;
//!   unchanged rows cost no measurement, and painting uses the geometry just computed. **The only rule**: the width of
//!   what will be drawn is the **contiguous** measurement of the primitive's own string (span run)
//!   (`UiHost::measure_text`); the cursor position table (same measure as the text input, U8b) only proposes where to
//!   cut. Each text run keeps a prefix **cut at a grapheme boundary** whose contiguous (measured) width fits its area:
//!   the longest fitting prefix when the host's prefix width is monotonic, a local maximum for any host (no "…"; if no
//!   prefix is confirmed to fit, nothing is drawn), and it is still clipped to the area. Primary + secondary text are
//!   always contiguous (one run; the secondary text is cut first). Calling [`crate::paint::paint`] directly (no host)
//!   measures a nominal 0.5 em per character.
//! - The list is **not virtualized** (every row is a node; only rows intersecting the clip are painted): the cost of
//!   each frame build is O(number of rows); measurements are in `changes/U-LIST.md`. For long lists (from a few hundred
//!   rows) use [`crate::widgets::virtual_list`].
//!
//! # Disabled
//!
//! `Element::disabled(true)` on the `list` node sets disabled on **every row** (see `Element::disabled`): no focus, no
//! hover, no press, painted dimmed.

use std::borrow::Cow;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

use crate::components::kinds::list::{ENTRY_TAG, LIST_TAG};
use crate::components::kinds::virtual_list::VIRTUAL_TAG;
use crate::components::{Element, ElementKind, TextRole};
use crate::engine::display_list::{RectPrimitive, TextPrimitive};
use crate::engine::geometry::{Point, Rect, Size};
use crate::engine::input::{Key as InputKey, Modifiers, NamedKey};
use crate::engine::text::{MAX_FONT_DP, Span, TextStyle};
use crate::engine::text_index;
use crate::icons::Icon;
use crate::id::Key;
use crate::layout_types::{Align, ColumnSpan, intersect};
use crate::layouts::{
    FixedAdvanceMeasure, LINE_HEIGHT_FACTOR, LayoutNode, LayoutTree, Length, TextMeasure,
    virtual_row_rect,
};
use crate::painter::{NodeCtx, Painter, has_area, scale_alpha, visible};
use crate::runtime::UiRuntime;
use crate::themes::Theme;
use crate::widgets::menu;
use crate::widgets::tabs::paint_icon;
use crate::widgets::text_input::{CaretStops, MeasureCaret, grapheme_boundaries, single_line};
use std::sync::Arc;

pub use crate::components::kinds::list::{ListEntry, ListHeader, ListItem};

/// Hai khoảng trắng giữa chữ chính và chữ phụ.
const SECONDARY_GAP: &str = "  ";
/// Bề dày vạch trái của hàng được chọn (dp).
const BAR_DP: f32 = 2.0;
/// Phần tối đa của bề rộng hàng mà chữ `trailing` được chiếm.
const TRAILING_SHARE: f32 = 0.4;

/// Experimental: A group of items. A group with a `title` has a header row (▾/▸) and indents its items; a group without
/// a `title` has no header row and is **always expanded** (`collapsed` and `on_toggle` are ignored: there is no place
/// to reopen it).
///
/// Build it with [`ListSection::new`] and `title`, `collapsed`, `on_toggle` (the struct is `#[non_exhaustive]`).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ListSection<Msg> {
    /// Key of the group, unique within the whole list (shared with item keys).
    pub key: Key,
    /// Title; `None` means there is no header row.
    pub title: Option<String>,
    /// The group is collapsed: the items are not in the tree (only when there is a `title`).
    pub collapsed: bool,
    /// Emitted when the user collapses/expands the group (click on the header, Enter/Space on the header, ←/→). The
    /// message carries no value: the app flips `collapsed` itself. `None`: the user cannot collapse/expand the group.
    pub on_toggle: Option<Msg>,
    /// The items.
    pub items: Vec<ListItem<Msg>>,
}

impl<Msg> ListSection<Msg> {
    /// Experimental: Group `key` with `items`, no title yet.
    pub fn new(key: impl Into<Key>, items: Vec<ListItem<Msg>>) -> Self {
        Self {
            key: key.into(),
            title: None,
            collapsed: false,
            on_toggle: None,
            items,
        }
    }

    /// Experimental: Sets the title (the group has a header row).
    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Experimental: Sets whether the group is collapsed.
    #[must_use]
    pub fn collapsed(mut self, yes: bool) -> Self {
        self.collapsed = yes;
        self
    }

    /// Experimental: Sets the group collapse/expand message.
    #[must_use]
    pub fn on_toggle(mut self, msg: Msg) -> Self {
        self.on_toggle = Some(msg);
        self
    }
}

/// Experimental: Describes a list: the groups (see [`Element::list`]).
#[derive(Debug, Clone, PartialEq)]
pub struct ListView<Msg> {
    sections: Vec<ListSection<Msg>>,
}

impl<Msg> ListView<Msg> {
    /// Experimental: A list of `sections`, in order.
    pub fn new(sections: Vec<ListSection<Msg>>) -> Self {
        Self { sections }
    }

    /// Experimental: A flat list: one untitled group containing `items`.
    pub fn flat(items: Vec<ListItem<Msg>>) -> Self {
        Self::new(vec![ListSection::new("", items)])
    }

    /// Experimental: The groups.
    pub fn sections(&self) -> &[ListSection<Msg>] {
        &self.sections
    }
}

impl<Msg> Element<Msg> {
    /// Experimental: A grouped list with selection (see [`crate::widgets::list`]). Width `Fill(1.0)`, height
    /// `row count × controls.list_row_height`: put it in a `ScrollView` with a constrained height to scroll. Focusable
    /// (one Tab stop for the whole list).
    #[must_use]
    pub fn list(view: ListView<Msg>) -> Self {
        let mut children = Vec::new();
        for section in view.sections {
            let ListSection {
                key,
                title,
                collapsed,
                on_toggle,
                items,
            } = section;
            let grouped = title.is_some();
            if let Some(title) = title {
                children.push(entry(ListEntry::Header(ListHeader {
                    key,
                    title,
                    collapsed,
                    on_toggle,
                })));
            }
            if !(grouped && collapsed) {
                children.extend(
                    items
                        .into_iter()
                        .map(|item| entry(ListEntry::Item { item, grouped })),
                );
            }
        }
        let mut list = Self::new(ElementKind::List).width(Length::Fill(1.0));
        for child in children {
            list = list.with_child(child);
        }
        list
    }
}

/// Phần tử của một hàng: khoá của hàng, rộng bằng danh sách. Dùng chung với danh sách ảo
/// ([`crate::widgets::virtual_list`]).
///
/// Mỗi widget trong ô (`TableRow::widget`) thành con của hàng, trong một `row` khoá theo cột: layout cho `row` đó hộp của ô.
pub(crate) fn entry<Msg>(mut entry: ListEntry<Msg>) -> Element<Msg> {
    let key = entry.key().clone();
    let mut cells = Vec::new();
    if let ListEntry::Cells(row) = &mut entry {
        let widgets = std::mem::take(&mut row.widgets);
        cells.extend(row.slots.iter().zip(widgets).map(|(column, widget)| {
            Element::row(vec![widget])
                .align(Align::Center)
                .with_key(column.to_string())
        }));
    }
    let menu = match &mut entry {
        ListEntry::Item { item, .. } => item.on_context_menu.take(),
        ListEntry::Cells(row) => row.on_context_menu.take(),
        ListEntry::Header(_)
        | ListEntry::Menu(_)
        | ListEntry::Separator(_)
        | ListEntry::Content(_) => None,
    };
    let mut element = Element::new(ElementKind::ListEntry(entry)).with_context_menu(menu);
    *element.children_mut() = cells;
    element.with_key(key).width(Length::Fill(1.0))
}

// ---------------------------------------------------------------------------------------------
// Dữ kiện của hàng cho input
// ---------------------------------------------------------------------------------------------

/// What input needs to know about a row (no display text: the input index is rebuilt every frame, so keep it small).
#[derive(Debug, Clone)]
pub(crate) struct EntryFacts<Msg> {
    pub key: Key,
    /// Chữ đầu của nhãn, đã đưa về chữ thường: gõ chữ để nhảy tới mục ([`next_with_initial`]). Chỉ mục của `Menu` có.
    pub initial: Option<char>,
    pub kind: FactKind<Msg>,
}

/// Loại hàng và các thông điệp của nó.
#[derive(Debug, Clone)]
pub(crate) enum FactKind<Msg> {
    Header {
        collapsed: bool,
        on_toggle: Option<Msg>,
    },
    Item {
        selected: bool,
        on_select: Msg,
        on_activate: Option<Msg>,
        group: Group,
    },
    /// Hàng nội dung (`VirtualRow::Content`): không phát gì, không vẽ gì.
    Content,
}

/// Nhóm của một mục, đủ để tìm hàng tiêu đề của nó.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Group {
    /// Nhóm không có tiêu đề.
    None,
    /// Tiêu đề là hàng tiêu đề gần nhất phía trên (`ListView`: mọi hàng của nhóm đứng ngay sau tiêu đề).
    Above,
    /// Tiêu đề ở chỉ số này (danh sách ảo: nguồn hàng không quét ngược).
    At(usize),
}

impl<Msg: Clone> From<&ListEntry<Msg>> for EntryFacts<Msg> {
    fn from(entry: &ListEntry<Msg>) -> Self {
        match entry {
            ListEntry::Header(header) => Self {
                key: header.key.clone(),
                initial: None,
                kind: FactKind::Header {
                    collapsed: header.collapsed,
                    on_toggle: header.on_toggle.clone(),
                },
            },
            ListEntry::Cells(row) => Self {
                key: row.key.clone(),
                initial: None,
                kind: FactKind::Item {
                    selected: row.selected,
                    on_select: row.on_select.clone(),
                    on_activate: row.on_activate.clone(),
                    group: Group::None,
                },
            },
            ListEntry::Menu(item) => Self {
                key: item.key.clone(),
                initial: item.label.chars().next().map(fold),
                kind: FactKind::Item {
                    selected: item.selected,
                    on_select: item.on_select.clone(),
                    on_activate: None,
                    group: Group::None,
                },
            },
            // Luôn vô hiệu, nên không bao giờ là hàng hoạt động hay đích nhấp.
            ListEntry::Separator(key) => Self {
                key: key.clone(),
                initial: None,
                kind: FactKind::Header {
                    collapsed: false,
                    on_toggle: None,
                },
            },
            ListEntry::Content(key) => Self {
                key: key.clone(),
                initial: None,
                kind: FactKind::Content,
            },
            ListEntry::Item { item, grouped } => Self {
                key: item.key.clone(),
                initial: None,
                kind: FactKind::Item {
                    selected: item.selected,
                    on_select: item.on_select.clone(),
                    on_activate: item.on_activate.clone(),
                    group: if *grouped { Group::Above } else { Group::None },
                },
            },
        }
    }
}

impl<Msg> EntryFacts<Msg> {
    /// Hàng đang chọn (tiêu đề nhóm không bao giờ "đang chọn").
    pub(crate) fn is_selected(&self) -> bool {
        matches!(self.kind, FactKind::Item { selected: true, .. })
    }

    pub(crate) fn is_content(&self) -> bool {
        matches!(self.kind, FactKind::Content)
    }

    fn is_header(&self) -> bool {
        matches!(self.kind, FactKind::Header { .. })
    }
}

/// Nguồn hàng của một danh sách cho [`resolve_active`] và [`respond`]: hàng theo chỉ số, và cách tìm hàng mà không buộc
/// nguồn phải có sẵn mọi hàng.
pub(crate) trait RowSource<Msg: Clone> {
    /// Số hàng.
    fn len(&self) -> usize;
    /// Khoá của hàng `at`; `None` khi `at` ngoài khoảng. Không dựng hàng.
    fn key(&self, at: usize) -> Option<Key>;
    /// Hàng `at`; `None` khi `at` ngoài khoảng. Nguồn có thể phải dựng hàng: chỉ gọi khi cần thông điệp của nó.
    fn facts(&self, at: usize) -> Option<Cow<'_, EntryFacts<Msg>>>;
    /// Chỉ số của hàng có khoá `key`.
    fn position(&self, key: &Key) -> Option<usize>;
    /// Chỉ số của mục đang chọn đầu tiên.
    fn first_selected(&self) -> Option<usize>;
}

/// Các hàng của `ListView`: mọi hàng đều là node của chỉ mục input.
impl<Msg: Clone> RowSource<Msg> for Vec<&EntryFacts<Msg>> {
    fn len(&self) -> usize {
        Vec::len(self)
    }

    fn key(&self, at: usize) -> Option<Key> {
        self.get(at).map(|facts| facts.key.clone())
    }

    fn facts(&self, at: usize) -> Option<Cow<'_, EntryFacts<Msg>>> {
        self.get(at).map(|facts| Cow::Borrowed(*facts))
    }

    fn position(&self, key: &Key) -> Option<usize> {
        self.iter().position(|facts| facts.key == *key)
    }

    fn first_selected(&self) -> Option<usize> {
        self.iter().position(|facts| facts.is_selected())
    }
}

/// **Định nghĩa duy nhất của hàng hoạt động** (xem mục "Trạng thái" ở đầu module): chỉ số của hàng có khoá `stored` nếu
/// còn; không thì mục đang chọn đầu tiên; không thì hàng đầu tiên; danh sách rỗng thì `None`. Là toàn phần và không
/// phụ thuộc hình học.
pub(crate) fn resolve_active<Msg: Clone>(
    rows: &impl RowSource<Msg>,
    stored: Option<&Key>,
) -> Option<usize> {
    stored
        .and_then(|key| rows.position(key))
        .or_else(|| rows.first_selected())
        .or((rows.len() > 0).then_some(0))
}

// ---------------------------------------------------------------------------------------------
// Bàn phím và nhấp: hàm thuần
// ---------------------------------------------------------------------------------------------

/// Phím điều hướng của danh sách.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ListKey {
    Up,
    Down,
    Home,
    End,
    Enter,
    Space,
    Left,
    Right,
}

impl ListKey {
    /// Phím dời mục hoạt động: những phím mà lần lặp (giữ phím) được làm tiếp.
    pub(crate) fn moves(self) -> bool {
        matches!(self, Self::Up | Self::Down | Self::Home | Self::End)
    }
}

/// Phím của danh sách: không kèm Ctrl/Alt/Logo (Shift được phép, như `ScrollView`); mọi phím khác không phải của nó.
pub(crate) fn list_key(key: &InputKey, modifiers: &Modifiers) -> Option<ListKey> {
    if modifiers.ctrl || modifiers.alt || modifiers.logo {
        return None;
    }
    let InputKey::Named(named) = key else {
        return None;
    };
    match named {
        NamedKey::ArrowUp => Some(ListKey::Up),
        NamedKey::ArrowDown => Some(ListKey::Down),
        NamedKey::Home => Some(ListKey::Home),
        NamedKey::End => Some(ListKey::End),
        NamedKey::Enter => Some(ListKey::Enter),
        NamedKey::Space => Some(ListKey::Space),
        NamedKey::ArrowLeft => Some(ListKey::Left),
        NamedKey::ArrowRight => Some(ListKey::Right),
        _ => None,
    }
}

/// Chữ thường của `c` (ký tự đầu, khi dạng thường có nhiều ký tự).
fn fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// Chữ gõ để nhảy tới mục của menu: đúng một ký tự nhìn thấy được, không kèm Ctrl/Alt/Logo; đã đưa về chữ thường.
pub(crate) fn typed_letter(key: &InputKey, modifiers: &Modifiers) -> Option<char> {
    let InputKey::Character(text) = key else {
        return None;
    };
    let mut chars = text.chars();
    let letter = chars.next().filter(|c| !c.is_whitespace())?;
    (chars.next().is_none() && !(modifiers.ctrl || modifiers.alt || modifiers.logo))
        .then(|| fold(letter))
}

/// Hàng kế tiếp sau `active` (quay vòng, cuối cùng là chính nó) có nhãn bắt đầu bằng `letter`. Hàm thuần.
pub(crate) fn next_with_initial<Msg>(
    rows: &[&EntryFacts<Msg>],
    active: usize,
    letter: char,
) -> Option<usize> {
    (1..=rows.len())
        .map(|step| (active + step) % rows.len())
        .find(|&at| rows[at].initial == Some(letter))
}

/// Result of one key: the new active row (index) and the message emitted.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Outcome<Msg> {
    pub active: usize,
    pub messages: Vec<Msg>,
}

/// Một phím trên danh sách `rows` đang có hàng hoạt động `active` (chỉ số đã qua `resolve_active`). Hàm thuần.
pub(crate) fn respond<Msg: Clone>(
    rows: &impl RowSource<Msg>,
    active: usize,
    key: ListKey,
) -> Outcome<Msg> {
    let last = rows.len().saturating_sub(1);
    let active = active.min(last);
    let stay = |messages: Vec<Msg>| Outcome { active, messages };
    // Dời hàng hoạt động không đọc hàng nào: nguồn hàng không phải dựng hàng chỉ để dời.
    let moved = |active: usize| Outcome {
        active,
        messages: Vec::new(),
    };
    match key {
        ListKey::Up => moved(active.saturating_sub(1)),
        ListKey::Down => moved((active + 1).min(last)),
        ListKey::Home => moved(0),
        ListKey::End => moved(last),
        ListKey::Enter => match rows.facts(active).as_deref().map(|row| &row.kind) {
            Some(FactKind::Item {
                on_select,
                on_activate,
                ..
            }) => stay(vec![on_activate.as_ref().unwrap_or(on_select).clone()]),
            Some(FactKind::Header { on_toggle, .. }) => stay(on_toggle.iter().cloned().collect()),
            Some(FactKind::Content) | None => stay(Vec::new()),
        },
        ListKey::Space => match rows.facts(active).as_deref().map(|row| &row.kind) {
            Some(FactKind::Item { on_select, .. }) => stay(vec![on_select.clone()]),
            Some(FactKind::Header { on_toggle, .. }) => stay(on_toggle.iter().cloned().collect()),
            Some(FactKind::Content) | None => stay(Vec::new()),
        },
        ListKey::Left => match rows.facts(active).as_deref().map(|row| &row.kind) {
            Some(FactKind::Header {
                collapsed: false,
                on_toggle: Some(msg),
            }) => stay(vec![msg.clone()]),
            Some(FactKind::Item { group, .. }) => {
                let header = match *group {
                    Group::None => None,
                    Group::Above => (0..active)
                        .rev()
                        .find(|&at| rows.facts(at).is_some_and(|row| row.is_header())),
                    Group::At(at) => Some(at),
                };
                let facts = header.and_then(|at| Some((at, rows.facts(at)?)));
                match facts.as_ref().map(|(at, row)| (*at, &row.kind)) {
                    Some((
                        at,
                        FactKind::Header {
                            collapsed: false,
                            on_toggle: Some(msg),
                        },
                    )) => Outcome {
                        active: at,
                        messages: vec![msg.clone()],
                    },
                    _ => stay(Vec::new()),
                }
            }
            Some(FactKind::Header { .. } | FactKind::Content) | None => stay(Vec::new()),
        },
        ListKey::Right => match rows.facts(active).as_deref().map(|row| &row.kind) {
            Some(FactKind::Header {
                collapsed: true,
                on_toggle: Some(msg),
            }) => stay(vec![msg.clone()]),
            Some(FactKind::Header { .. } | FactKind::Item { .. } | FactKind::Content) | None => {
                stay(Vec::new())
            }
        },
    }
}

/// Thông điệp của một cú nhấp (nhả trên chính hàng đã nhấn) là lần nhấp thứ `count` của chuỗi (≥ 1) trên hàng đó:
/// lẻ chọn (tiêu đề: thu/mở), chẵn kích hoạt (tiêu đề: không làm gì).
pub(crate) fn click<Msg: Clone>(facts: &EntryFacts<Msg>, count: u32) -> Vec<Msg> {
    let double = count.max(1).is_multiple_of(2);
    match &facts.kind {
        FactKind::Item {
            on_select,
            on_activate,
            ..
        } => {
            let msg = if double {
                on_activate.as_ref().unwrap_or(on_select)
            } else {
                on_select
            };
            vec![msg.clone()]
        }
        FactKind::Header { on_toggle, .. } if !double => on_toggle.iter().cloned().collect(),
        FactKind::Header { .. } | FactKind::Content => Vec::new(),
    }
}

// ---------------------------------------------------------------------------------------------
// Hộp của hàng hoạt động
// ---------------------------------------------------------------------------------------------

/// Hộp của hàng hoạt động (`WidgetState::active_item` đã chốt) của danh sách `list`. **Một** định nghĩa cho vòng focus
/// ([`crate::paint`]) và cuộn-vào-khung ([`crate::widgets::scroll`]): hai bên cùng dùng hộp này. Hàng bị cắt theo đúng
/// `clip` của `list` (danh sách không cắt con).
///
/// `ListView`: `rect` của node hàng. Danh sách ảo: hàng hoạt động có thể không có node, nên hộp tính từ chỉ số của nó bằng
/// đúng hàm mà layout đặt hàng ([`virtual_row_rect`]).
pub(crate) fn active_row(
    layout: &LayoutTree,
    list: &LayoutNode,
    runtime: &UiRuntime,
    scale: f32,
) -> Option<Rect> {
    if list.tag == VIRTUAL_TAG {
        let state = runtime.virtual_state(&list.id)?;
        let at = state.active.filter(|&at| at < state.grid.total)?;
        return Some(virtual_row_rect(list.content, &state.grid, at, scale));
    }
    if list.tag != LIST_TAG {
        return None;
    }
    let active = runtime.state(&list.id)?.active_item.clone()?;
    let row = layout.get(&list.id.keyed_child(active))?;
    (row.tag == ENTRY_TAG).then_some(row.rect)
}

/// Hộp mà vòng focus của hàng hoạt động chiếm: chính `rect` của hàng (vòng vẽ **bên trong** hàng nên clip của `ScrollView`
/// không cắt hai cạnh bên). Định nghĩa duy nhất, dùng cho vẽ (`paint`) và cuộn-vào-khung (`widgets::scroll`).
pub(crate) fn ring_box(row: Rect) -> Rect {
    row
}

// ---------------------------------------------------------------------------------------------
// Số đo chữ của hàng
// ---------------------------------------------------------------------------------------------

/// Số chuỗi (theo kiểu chữ) đã đo được giữ mà không cần dọn; vượt thì chỉ giữ chuỗi của các hàng vừa chuẩn bị
/// ([`RowTexts::finish`]).
const ROW_TEXT_CACHE_MAX: usize = 4096;

/// Nguồn số đo của host cho hàng danh sách. Hai phép đo, hai vai trò; **quy tắc duy nhất** (Codex list-measure-r3):
///
/// - [`RowHost::text_width`] là bề rộng **liền chuỗi** của một chuỗi một kiểu chữ dàn một mình (`UiHost::measure_text`
///   của chính chuỗi đó). Mọi quyết định giữ/cắt chữ và mọi mép đặt theo bề rộng chữ dùng số này, đo trên **chính chuỗi
///   sẽ vẽ** (primitive có span: từng đoạn một kiểu chữ của nó, [`main_keep`]);
/// - [`RowHost::caret_stops`] là bảng vị trí con trỏ (`CaretMetrics` của host, không có thì bản đo theo đoạn của ô nhập),
///   **chỉ để đề xuất** chỗ cắt khởi đầu ([`cut`]), không bao giờ là số quyết định: bảng của cả chuỗi (kerning với
///   grapheme sau, r2 #1, r3 #1) hay bảng theo đoạn (cộng các đoạn cắt ở khoảng trắng, r3 #2) có thể khác bề rộng liền
///   chuỗi của phần vẽ.
pub(crate) trait RowHost {
    /// Bảng vị trí con trỏ của `text` (không rỗng) theo `style`.
    fn caret_stops(&mut self, text: &str, style: &TextStyle) -> CaretStops;
    /// Bề rộng liền chuỗi của `text` (không rỗng) dàn một mình, một dòng, theo `style`.
    fn text_width(&mut self, text: &str, style: &TextStyle) -> f32;
}

/// Chỗ mà hình học của một hàng đã được tính cho: `rect`, clip của tổ tiên, và các cột của bảng (kéo cột không đổi `rect`).
type RowPlace = (Rect, Option<Rect>, Option<Arc<[ColumnSpan]>>);

/// Số đo chữ **thật** và hình học của các hàng danh sách thấy được.
///
/// Số đo (nguồn [`RowHost`]): bề rộng liền chuỗi của mỗi chuỗi mà hình học hỏi, và bảng vị trí con trỏ ([`CaretStops`])
/// chỉ của chuỗi phải cắt (ứng viên). Khoá: (văn bản, kiểu chữ: cỡ, họ phông; đoạn span có kiểu chữ riêng, [`span_style`]),
/// trong một lần chuẩn bị có (scale, thế hệ chữ). Scale hay thế hệ chữ khác lần chuẩn bị trước thì bỏ hết (bản đo có thể
/// đã đổi); cùng khoá thì cùng số (một chuỗi chỉ được đo một lần mỗi loại chừng nào khoá còn và chuỗi chưa bị dọn, xem
/// [`RowTexts::finish`]).
///
/// Hình học: `UiApp` tính [`RowGeometry`] của mỗi hàng thấy được **một lần**, ngay trước khi vẽ ([`measure_rows`]), với
/// nguồn số đo có host ([`Measuring`]): mọi chuỗi mà hình học cần (kể cả **tiền tố sẽ vẽ**) được đo ở đây. Vẽ chỉ đọc
/// hình học đã tính ([`RowTexts::row`]), nên hàng được vẽ đúng như đã cắt và hàng không đổi không tốn lần đo nào.
#[derive(Debug, Default)]
pub(crate) struct RowTexts {
    /// Thế hệ chữ của UI ở lần chuẩn bị gần nhất.
    generation: u64,
    /// `f32::to_bits` của scale ở lần chuẩn bị gần nhất.
    scale_bits: u32,
    /// Số thứ tự của lần chuẩn bị hiện tại: chuỗi được dùng ở lần này mang số này (để dọn khi quá giới hạn).
    pass: u64,
    /// Theo kiểu chữ (vài kiểu mỗi theme, tìm tuyến tính như `SegmentWidths`), rồi theo văn bản.
    styles: Vec<(TextStyle, TextMap)>,
    /// Hình học của các hàng của lần chuẩn bị hiện tại: (chỉ số node trong layout, `rect` và clip của tổ tiên của hàng,
    /// hình học), chỉ số tăng dần (thứ tự duyệt trước của cây, như `paint`).
    rows: Vec<(usize, RowPlace, RowGeometry)>,
    /// Số bảng vị trí con trỏ đã phải dựng (không có sẵn) từ lúc tạo: đếm tất định.
    tables: u64,
    /// Số bề rộng liền chuỗi đã phải đo (không có sẵn) từ lúc tạo: đếm tất định.
    widths: u64,
}

/// Số đo đã có của một chuỗi (theo một kiểu chữ) và lần chuẩn bị gần nhất dùng nó.
#[derive(Debug)]
struct TextEntry {
    /// Bề rộng liền chuỗi, đã qua bước kiểm hợp lệ ([`Measured::of`]).
    width: Option<Measured>,
    /// Bảng vị trí con trỏ (chỉ chuỗi phải cắt cần).
    stops: Option<CaretStops>,
    /// Bề rộng liền chuỗi của **đầu** `chuỗi + SECONDARY_GAP` khi chuỗi là chữ chính có chữ phụ ([`RowMeasure::head_width`]):
    /// nhớ trên mục của chính chữ chính, nên tra nó không phải dựng chuỗi đầu (Codex list-measure-r7: giữ ngân sách hình học).
    head: Option<Measured>,
    pass: u64,
}

/// Số đo theo văn bản của một kiểu chữ. Tra bảng này là phần lớn việc của một khung có hàng không đổi (vài lần mỗi đoạn
/// chữ), nên băm bằng [`TextHasher`] thay cho SipHash mặc định.
type TextMap = HashMap<String, TextEntry, BuildHasherDefault<TextHasher>>;

/// Hàm băm nhanh (kiểu Fx: xoay, XOR, nhân; 8 byte mỗi bước) cho khoá là chữ của các hàng. Không chống va chạm cố ý
/// (HashDoS): khoá là chữ của chính UI, và va chạm chỉ làm chậm, không làm sai.
#[derive(Debug, Default)]
struct TextHasher(u64);

impl TextHasher {
    const SEED: u64 = 0x517c_c1b7_2722_0a95;

    fn add(&mut self, word: u64) {
        self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(Self::SEED);
    }
}

impl Hasher for TextHasher {
    fn write(&mut self, bytes: &[u8]) {
        let (chunks, rest) = bytes.as_chunks::<8>();
        for chunk in chunks {
            self.add(u64::from_le_bytes(*chunk));
        }
        if !rest.is_empty() {
            let mut word = [0u8; 8];
            word[..rest.len()].copy_from_slice(rest);
            self.add(u64::from_le_bytes(word));
        }
    }

    fn write_u8(&mut self, byte: u8) {
        self.add(u64::from(byte));
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

/// Bảng của `style` trong `styles` (chưa có thì thêm).
fn style_map<'a>(styles: &'a mut Vec<(TextStyle, TextMap)>, style: &TextStyle) -> &'a mut TextMap {
    let slot = match styles.iter().position(|(s, _)| s == style) {
        Some(i) => i,
        None => {
            styles.push((*style, TextMap::default()));
            styles.len() - 1
        }
    };
    &mut styles[slot].1
}

/// Bề rộng liền chuỗi của **một** chuỗi sau bước kiểm hợp lệ **duy nhất** ([`Measured::of`]): số host trả chỉ đi vào
/// hình học qua đây (cả nguồn có host lẫn nguồn chỉ đọc), nên không nhánh nào đọc số đo thô.
///
/// Các đoạn được xét qua số đo của chính chúng trong phạm vi các số đo đã lấy. `Bad` đã thấy thì đoạn bị bỏ,
/// không chiếm chỗ hay khoảng hở; các mép sau dùng bề rộng đã giữ hữu hạn. Ngoại lệ PM xác nhận: đầu `Good`
/// và chữ phụ còn vừa thì không đo chữ chính riêng, nên không phát hiện chữ chính riêng `Bad`; vẫn giữ cả đầu.
/// Bảng trạng thái và giới hạn: `changes/U-LIST-MEASURE.md`, mục "Bảng trạng thái".
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Measured {
    /// Số hữu hạn, không âm (`-0.0` hợp lệ).
    Good(f32),
    /// NaN, ±vô cực hay âm (kể cả âm rất nhỏ như `-1e-7`).
    Bad,
}

impl Measured {
    /// Bước kiểm hợp lệ: số host trả → [`Measured`].
    pub(crate) fn of(raw: f32) -> Self {
        if raw.is_finite() && raw >= 0.0 {
            Self::Good(raw)
        } else {
            Self::Bad
        }
    }

    /// Bề rộng nếu `Good` và vừa `avail` (`avail` NaN: không vừa); `Bad` không bao giờ vừa.
    fn within(self, avail: f32) -> Option<f32> {
        match self {
            Self::Good(w) if w <= avail => Some(w),
            _ => None,
        }
    }
}

impl RowTexts {
    /// Bắt đầu một lần chuẩn bị với thế hệ chữ `generation` và `scale`: khác lần trước thì bỏ mọi số đo.
    pub(crate) fn begin(&mut self, generation: u64, scale: f32) {
        let scale_bits = scale.to_bits();
        if self.generation != generation || self.scale_bits != scale_bits {
            self.styles.clear();
            self.generation = generation;
            self.scale_bits = scale_bits;
        }
        self.pass = self.pass.wrapping_add(1);
        self.rows.clear();
    }

    /// Gọi `f` với bảng của `text` theo `style`; chưa có thì dựng (một lời gọi [`RowHost::caret_stops`]) và nhớ.
    fn with_stops<R>(
        &mut self,
        host: &mut dyn RowHost,
        text: &str,
        style: &TextStyle,
        f: impl FnOnce(&CaretStops) -> R,
    ) -> R {
        let pass = self.pass;
        let map = style_map(&mut self.styles, style);
        if let Some(found) = map.get_mut(text) {
            found.pass = pass;
            let tables = &mut self.tables;
            let stops = found.stops.get_or_insert_with(|| {
                *tables += 1;
                host.caret_stops(text, style)
            });
            return f(stops);
        }
        let stops = host.caret_stops(text, style);
        self.tables += 1;
        let out = f(&stops);
        let entry = TextEntry {
            width: None,
            stops: Some(stops),
            head: None,
            pass,
        };
        map.insert(text.to_owned(), entry);
        out
    }

    /// Bề rộng liền chuỗi của `text` theo `style` ([`Measured`]); chưa có thì đo (một lời gọi [`RowHost::text_width`]) và
    /// nhớ.
    fn width(&mut self, host: &mut dyn RowHost, text: &str, style: &TextStyle) -> Measured {
        let pass = self.pass;
        let map = style_map(&mut self.styles, style);
        if let Some(found) = map.get_mut(text) {
            found.pass = pass;
            if let Some(w) = found.width {
                return w;
            }
            let w = Measured::of(host.text_width(text, style));
            self.widths += 1;
            found.width = Some(w);
            return w;
        }
        let w = Measured::of(host.text_width(text, style));
        self.widths += 1;
        let entry = TextEntry {
            width: Some(w),
            stops: None,
            head: None,
            pass,
        };
        map.insert(text.to_owned(), entry);
        w
    }

    /// Bề rộng liền chuỗi ([`Measured`]) của đầu `primary + SECONDARY_GAP` theo `style`, nhớ trên mục của `primary`; chưa
    /// có thì dựng chuỗi đầu, đo (một lời gọi [`RowHost::text_width`]) và nhớ.
    fn head(&mut self, host: &mut dyn RowHost, primary: &str, style: &TextStyle) -> Measured {
        let pass = self.pass;
        let map = style_map(&mut self.styles, style);
        let measure =
            |host: &mut dyn RowHost| Measured::of(host.text_width(&head_text(primary), style));
        if let Some(found) = map.get_mut(primary) {
            found.pass = pass;
            if let Some(w) = found.head {
                return w;
            }
            let w = measure(host);
            self.widths += 1;
            found.head = Some(w);
            return w;
        }
        let w = measure(host);
        self.widths += 1;
        let entry = TextEntry {
            width: None,
            stops: None,
            head: Some(w),
            pass,
        };
        map.insert(primary.to_owned(), entry);
        w
    }

    /// Tính (và giữ cho lần vẽ này) hình học của hàng là node thứ `index` của layout, `rect`, clip của tổ tiên `clip`,
    /// đo mọi chuỗi nó cần bằng `host`.
    pub(crate) fn prepare_row<Msg>(
        &mut self,
        (index, rect, clip, columns): (usize, Rect, Option<Rect>, Option<&Arc<[ColumnSpan]>>),
        entry: &ListEntry<Msg>,
        (theme, scale): (&Theme, f32),
        host: &mut dyn RowHost,
    ) {
        let geometry = RowGeometry::compute(
            rect,
            clip,
            columns.map(|c| &**c),
            entry,
            theme,
            scale,
            &mut Measuring { texts: self, host },
        );
        debug_assert!(self.rows.last().is_none_or(|r| r.0 < index));
        self.rows
            .push((index, (rect, clip, columns.cloned()), geometry));
    }

    /// Hình học đã tính ở lần chuẩn bị này cho node thứ `index` của layout, nếu hàng đó vẫn ở `rect` dưới clip `clip` với
    /// các cột `columns`.
    pub(crate) fn row(
        &self,
        index: usize,
        rect: Rect,
        clip: Option<Rect>,
        columns: Option<&Arc<[ColumnSpan]>>,
    ) -> Option<&RowGeometry> {
        let i = self.rows.binary_search_by_key(&index, |r| r.0).ok()?;
        let (_, at, geometry) = &self.rows[i];
        (at.0 == rect && at.1 == clip && at.2.as_ref() == columns).then_some(geometry)
    }

    /// Kết thúc lần chuẩn bị: quá [`ROW_TEXT_CACHE_MAX`] **chuỗi** (số mục, không phải số byte) thì chỉ giữ chuỗi của
    /// lần này. Đây là giới hạn số mục **sau khi dọn** (≤ max(giới hạn, số chuỗi của các hàng thấy được)), không phải
    /// giới hạn bộ nhớ: mỗi mục giữ một bản sao chuỗi, một bề rộng và (chuỗi phải cắt) hai bảng theo số grapheme, nên chuỗi
    /// dài tốn nhiều hơn. Chuỗi bị dọn (hàng đã ra khỏi khung) được đo lại nếu hàng của nó thấy được lại.
    pub(crate) fn finish(&mut self) {
        let total: usize = self.styles.iter().map(|(_, m)| m.len()).sum();
        if total > ROW_TEXT_CACHE_MAX {
            let pass = self.pass;
            for (_, map) in &mut self.styles {
                map.retain(|_, m| m.pass == pass);
            }
            self.styles.retain(|(_, m)| !m.is_empty());
        }
    }

    /// Số đo đã có của `text` theo `style`.
    fn get(&self, text: &str, style: &TextStyle) -> Option<&TextEntry> {
        self.styles
            .iter()
            .find(|(s, _)| s == style)
            .and_then(|(_, map)| map.get(text))
    }

    /// Bảng của `text` theo `style`, nếu đã dựng.
    pub(crate) fn stops(&self, text: &str, style: &TextStyle) -> Option<&CaretStops> {
        self.get(text, style).and_then(|m| m.stops.as_ref())
    }

    /// Bề rộng liền chuỗi của `text` theo `style`, nếu đã đo.
    pub(crate) fn text_width(&self, text: &str, style: &TextStyle) -> Option<Measured> {
        self.get(text, style).and_then(|m| m.width)
    }

    /// Bề rộng liền chuỗi của đầu `primary + SECONDARY_GAP` theo `style`, nếu đã đo.
    pub(crate) fn head_width(&self, primary: &str, style: &TextStyle) -> Option<Measured> {
        self.get(primary, style).and_then(|m| m.head)
    }

    /// Số lần đo (bảng + bề rộng) đã phải làm từ lúc tạo (test: hàng không đổi thì số này không đổi).
    #[cfg(test)]
    pub(crate) fn measured(&self) -> u64 {
        self.tables + self.widths
    }

    /// Số bảng vị trí con trỏ đã phải dựng từ lúc tạo (test).
    #[cfg(test)]
    pub(crate) fn measured_tables(&self) -> u64 {
        self.tables
    }

    /// Số chuỗi (theo kiểu chữ) đang giữ (test).
    #[cfg(test)]
    pub(crate) fn entries(&self) -> usize {
        self.styles.iter().map(|(_, m)| m.len()).sum()
    }
}

/// The **visible** list rows of one frame, by node index (preorder, like `layout` and `paint`): recorded during the
/// existing input index build pass (`InputIndex::build`, same layout), so that each frame does not have to walk the
/// tree looking for rows (Codex list-measure-r5 #3).
pub(crate) struct RowIndex<'a, F> {
    /// Chỉ số node của các `ListEntry` thấy được ([`visible`]), tăng dần.
    pub rows: &'a [usize],
    /// `up(i)`: (cha, thứ tự trong các con của cha) của node `i`; gốc: `None`. Cho đường từ gốc tới một hàng.
    pub up: F,
}

/// Tính hình học (và đo mọi chuỗi nó cần) cho mọi hàng **thấy được** của cây (`root` và `layout` của cùng một khung,
/// cùng thứ tự duyệt trước và cùng chỉ số node như `paint`): hàng vẽ ra thì đã có hình học, hàng ngoài khung không tốn
/// lần đo nào. Gọi giữa [`RowTexts::begin`] và [`RowTexts::finish`], với `scale` của lần vẽ.
///
/// Không duyệt cây (Codex list-measure-r5 #3): mỗi hàng của `index` được lấy thẳng theo đường từ gốc (thứ tự con ở mỗi
/// tầng), nên chi phí là O(số hàng thấy được × độ sâu), không phụ thuộc số node khác của cây hay số hàng ngoài khung.
/// Đường không dẫn tới một `ListEntry` thấy được có đúng chỉ số đó (chỉ mục không khớp cây): bỏ qua hàng đó.
pub(crate) fn measure_rows<Msg>(
    root: &Element<Msg>,
    layout: &LayoutTree,
    index: RowIndex<'_, impl Fn(usize) -> Option<(usize, usize)>>,
    (theme, scale): (&Theme, f32),
    texts: &mut RowTexts,
    host: &mut dyn RowHost,
) {
    let RowIndex { rows, up } = index;
    let nodes = layout.nodes();
    let mut path = Vec::new();
    for &i in rows {
        // Đường từ hàng lên gốc (cha luôn đứng trước con trong thứ tự duyệt trước, nên vòng này dừng).
        path.clear();
        let mut at = i;
        while let Some((parent, ordinal)) = up(at).filter(|&(parent, _)| parent < at) {
            path.push(ordinal);
            at = parent;
        }
        if at != 0 {
            continue;
        }
        let Some(element) = path
            .iter()
            .rev()
            .try_fold(root, |element, &k| element.children().get(k))
        else {
            continue;
        };
        if let ElementKind::ListEntry(entry) = element.kind()
            && !matches!(
                entry,
                ListEntry::Menu(_) | ListEntry::Separator(_) | ListEntry::Content(_)
            )
            && let Some(node) = nodes.get(i)
            && node.tag == ENTRY_TAG
            && visible(node)
        {
            texts.prepare_row(
                (i, node.rect, node.text_clip(), node.columns.as_ref()),
                entry,
                (theme, scale),
                host,
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Nguồn số đo của hình học hàng
// ---------------------------------------------------------------------------------------------

/// Nguồn số đo của hình học hàng ([`RowGeometry::compute`]): **mọi** bề rộng chữ của hàng đi qua đây.
pub(crate) trait RowMeasure {
    /// Gọi `f` với bảng vị trí con trỏ của `text` (không rỗng) theo `style`: **chỉ để đề xuất** chỗ cắt ([`cut`]).
    fn with_stops<R>(
        &mut self,
        text: &str,
        style: &TextStyle,
        f: impl FnOnce(&CaretStops) -> R,
    ) -> R;

    /// Bề rộng **liền chuỗi** của `text` (không rỗng) theo `style`, đã qua bước kiểm hợp lệ ([`Measured::of`]): số đo
    /// **quyết định** ([`RowHost`]).
    fn run_width(&mut self, text: &str, style: &TextStyle) -> Measured;

    /// Như [`RowMeasure::run_width`] cho đầu `primary + SECONDARY_GAP` ([`head_text`]), tra theo `primary`: cùng số đo
    /// liền chuỗi của chuỗi đầu, không dựng chuỗi đó khi đã nhớ.
    fn head_width(&mut self, primary: &str, style: &TextStyle) -> Measured;
}

/// Nguồn có host: chuỗi chưa có trong `texts` thì đo bằng `host` (một lần mỗi loại số đo) và nhớ. Dùng khi chuẩn bị khung
/// ([`measure_rows`]).
pub(crate) struct Measuring<'a> {
    pub(crate) texts: &'a mut RowTexts,
    pub(crate) host: &'a mut dyn RowHost,
}

impl RowMeasure for Measuring<'_> {
    fn with_stops<R>(
        &mut self,
        text: &str,
        style: &TextStyle,
        f: impl FnOnce(&CaretStops) -> R,
    ) -> R {
        self.texts.with_stops(self.host, text, style, f)
    }

    fn run_width(&mut self, text: &str, style: &TextStyle) -> Measured {
        self.texts.width(self.host, text, style)
    }

    fn head_width(&mut self, primary: &str, style: &TextStyle) -> Measured {
        self.texts.head(self.host, primary, style)
    }
}

/// Nguồn chỉ đọc: số đo trong `RowTexts` nếu có; không thì đo danh nghĩa (0,5 em mỗi ký tự, `FixedAdvanceMeasure`: bề rộng
/// liền chuỗi, và bảng qua `MeasureCaret`). Chỉ dành cho người gọi [`crate::paint::paint`] trực tiếp (không có host để
/// đo, `None`); `UiApp` luôn tính sẵn hình học của mọi hàng nó vẽ.
pub(crate) struct Reading<'a>(pub(crate) Option<&'a RowTexts>);

impl RowMeasure for Reading<'_> {
    fn with_stops<R>(
        &mut self,
        text: &str,
        style: &TextStyle,
        f: impl FnOnce(&CaretStops) -> R,
    ) -> R {
        match self.0.and_then(|t| t.stops(text, style)) {
            Some(stops) => f(stops),
            None => f(&CaretStops::measure(
                &mut MeasureCaret(FixedAdvanceMeasure::default()),
                text,
                style,
            )),
        }
    }

    fn run_width(&mut self, text: &str, style: &TextStyle) -> Measured {
        self.0
            .and_then(|t| t.text_width(text, style))
            .unwrap_or_else(|| nominal_width(text, style))
    }

    fn head_width(&mut self, primary: &str, style: &TextStyle) -> Measured {
        self.0
            .and_then(|t| t.head_width(primary, style))
            .unwrap_or_else(|| nominal_width(&head_text(primary), style))
    }
}

/// Số đo danh nghĩa (0,5 em mỗi ký tự) liền chuỗi của `text`, qua bước kiểm hợp lệ: nguồn chỉ đọc ([`Reading`]).
fn nominal_width(text: &str, style: &TextStyle) -> Measured {
    Measured::of(
        FixedAdvanceMeasure::default()
            .measure(text, &single_line(style))
            .width,
    )
}

/// Bề rộng liền chuỗi của `text` dàn **một mình** theo `style` (`Good(0)` với chuỗi rỗng).
fn width(m: &mut impl RowMeasure, text: &str, style: &TextStyle) -> Measured {
    if text.is_empty() {
        Measured::Good(0.0)
    } else {
        m.run_width(text, style)
    }
}

/// Số lần đo liền chuỗi tối đa của **pha cục bộ** khi chốt chỗ cắt của một đoạn chữ ([`cut`]). Ứng viên đến từ bảng vị
/// trí con trỏ, thường chỉ lệch khỏi chỗ cắt đúng do tương tác **cục bộ** (kerning của một cặp; chỗ nối hai đoạn của bản
/// đo theo đoạn), một grapheme: một lần đo xác nhận ứng viên và một lần thấy grapheme kế không vừa. Bảng có thể lệch xa
/// hơn (sai lệch **tích luỹ** theo độ dài chuỗi, Codex list-measure-r4 #1: `Spacey`, `" A"` × 100 trong 420 dp lệch 10
/// byte); khi đó pha cục bộ hết lượt và [`cut`] chuyển sang tìm nhị phân ([`cut_bisect`]), nên giới hạn này chỉ chặn chi
/// phí của pha cục bộ, không bao giờ làm bỏ trắng chữ.
const CUT_MEASURES: usize = 8;

/// Chốt phần giữ `text[..keep]` (một kiểu chữ `style`, một primitive không span hay đoạn đầu của primitive có span) trong
/// `avail` dp, từ ứng viên `candidate` (ranh giới grapheme của `text`, `≤ limit`, do bảng con trỏ đề xuất). Mọi quyết định
/// theo bề rộng **liền chuỗi của chính tiền tố sẽ vẽ** ([`RowHost::text_width`]); bảng chỉ đề xuất. Trả (byte giữ, bề
/// rộng phần vẽ); `avail` NaN/âm: (0, 0). `over`: ranh giới đã biết là không vừa (cả chuỗi).
///
/// Hai pha:
///
/// 1. **cục bộ** (tối đa [`CUT_MEASURES`] lần đo): ứng viên vượt thì lùi từng grapheme tới khi vừa; rồi tiến từng grapheme
///    (ranh giới `≤ limit`) chừng nào tiền tố dài hơn còn vừa. Kết thúc ở phần giữ **khác rỗng** mà grapheme kế đã đo là
///    vượt (hay hết chuỗi): xong;
/// 2. **dự phòng** (pha 1 hết lượt, hay chỉ còn phần rỗng): tìm nhị phân trên **mọi** ranh giới `≤ limit`, từ phần đã xác
///    nhận vừa tới hết chuỗi ([`cut_bisect`]): tối đa `⌈log2(n + 1)⌉` lần đo với `n` grapheme `≤ limit`.
///
/// **Bảo đảm** (quyết định của PM, `changes/U-LIST-MEASURE.md`), với mọi host:
///
/// - phần giữ là ranh giới grapheme `≤ limit` mà bề rộng liền chuỗi **đã đo** của nó vừa `avail` (không bao giờ vượt clip);
/// - phần giữ là **cực đại cục bộ**: hết chuỗi (`limit`), hay tiền tố dài hơn một grapheme **đã được đo** và vượt;
/// - phần giữ là tiền tố **dài nhất trong các tiền tố đã đo** mà vừa: không bỏ trắng nhãn khi có tiền tố vừa trong giới
///   hạn tìm kiếm (các tiền tố hai pha đã đo);
/// - số lần đo bề rộng mỗi đoạn chữ ≤ [`CUT_MEASURES`] + `⌈log2(n + 1)⌉` (cộng một lần đo cả chuỗi ở [`fit_run`]).
///
/// Với host có bề rộng tiền tố **đơn điệu** (thêm grapheme không làm hẹp đi; phông thật và các host giả của test, trừ
/// `Wobbly`), cực đại cục bộ là tiền tố **dài nhất** vừa. Host không đơn điệu (bề rộng tiền tố dao động) chỉ có ba bảo
/// đảm đầu: một tiền tố vừa nằm ngoài các điểm tìm nhị phân đo có thể không được tìm thấy.
fn cut(
    m: &mut impl RowMeasure,
    (text, style): (&str, &TextStyle),
    avail: f32,
    (candidate, limit): (usize, usize),
    mut over: Option<usize>,
) -> (usize, f32) {
    if avail.is_nan() || avail < 0.0 {
        return (0, 0.0);
    }
    debug_assert!(candidate <= limit);
    let mut budget = CUT_MEASURES;
    let (mut keep, mut drawn) = (candidate, 0.0);
    while keep > 0 {
        if budget == 0 {
            // Hết lượt khi đang lùi: chưa có tiền tố khác rỗng nào được xác nhận.
            return cut_bisect(m, (text, style), avail, limit, (0, 0.0));
        }
        budget -= 1;
        if let Some(w) = width(m, &text[..keep], style).within(avail) {
            drawn = w;
            break;
        }
        over = Some(keep);
        keep = prev_boundary(text, keep);
    }
    let mut settled = false;
    while budget > 0 {
        let Some(next) = next_boundary(text, keep).filter(|&n| n <= limit) else {
            settled = true;
            break;
        };
        if Some(next) == over {
            settled = true;
            break;
        }
        budget -= 1;
        let Some(w) = width(m, &text[..next], style).within(avail) else {
            settled = true;
            break;
        };
        (keep, drawn) = (next, w);
    }
    if settled && keep > 0 {
        return (keep, drawn);
    }
    cut_bisect(m, (text, style), avail, limit, (keep, drawn))
}

/// Pha dự phòng của [`cut`]: tìm nhị phân trên các ranh giới grapheme `≤ limit` của `text`, giữa phần đã xác nhận vừa
/// `found` = (byte, bề rộng) và một mốc ngay sau ranh giới cuối. Bất biến: `lo` vừa (đã đo, hay là `found`); `hi` là mốc
/// hay một ranh giới đã đo và vượt. Mỗi lần đo thu hẹp khoảng một nửa, nên tối đa `⌈log2(n + 1)⌉` lần đo (`n` grapheme
/// `≤ limit`); khi dừng, `hi = lo + 1`: phần giữ là cực đại cục bộ với mọi host, và là tiền tố dài nhất vừa với host đơn
/// điệu. Chỉ chạy khi pha cục bộ không chốt được (hiếm: bảng lệch xa, hay không grapheme nào vừa), nên tách ranh giới cả
/// chuỗi ở đây không tốn gì cho hàng thường.
fn cut_bisect(
    m: &mut impl RowMeasure,
    (text, style): (&str, &TextStyle),
    avail: f32,
    limit: usize,
    (found, mut drawn): (usize, f32),
) -> (usize, f32) {
    let mut bounds = grapheme_boundaries(text);
    bounds.retain(|&b| b <= limit);
    let Ok(mut lo) = bounds.binary_search(&found) else {
        debug_assert!(false, "phần đã xác nhận {found} không là ranh giới");
        return (found, drawn);
    };
    let mut hi = bounds.len();
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        match width(m, &text[..bounds[mid]], style).within(avail) {
            Some(w) => (lo, drawn) = (mid, w),
            None => hi = mid,
        }
    }
    (bounds[lo], drawn)
}

/// Ranh giới grapheme liền trước `at > 0` của `text` (`at` là một ranh giới). Ranh giới của `text[..at]` nhỏ hơn `at`
/// là ranh giới của `text` (UAX #29: ngữ cảnh phía trước và một ký tự phía sau).
fn prev_boundary(text: &str, at: usize) -> usize {
    text_index::prev_grapheme(&text[..at], at)
        .ok()
        .flatten()
        .unwrap_or(0)
}

/// Ranh giới grapheme liền sau `at` của `text` (`at` là một ranh giới); `at` ở cuối: `None`. Tách từ `at` như
/// [`grapheme_boundaries`](crate::widgets::text_input::grapheme_boundaries) (một bước cục bộ).
fn next_boundary(text: &str, at: usize) -> Option<usize> {
    let rest = text.get(at..).filter(|r| !r.is_empty())?;
    let step = text_index::next_grapheme(rest, 0)
        .ok()
        .flatten()
        .filter(|&n| n > 0)
        .unwrap_or(rest.len());
    Some(at + step)
}

/// Phần giữ của `text` (một kiểu chữ: một `TextPrimitive` không span) trong `avail` dp: (byte giữ, bề rộng phần vẽ);
/// số đo của cả chuỗi `Bad`: (0, 0) ([`fit_run`]).
fn fit_plain(m: &mut impl RowMeasure, text: &str, style: &TextStyle, avail: f32) -> (usize, f32) {
    fit_run(m, text, style, |_| avail).map_or((0, 0.0), |run| (run.keep, run.drawn))
}

/// `slot` thu về sát mép phải của nó, vừa phần vẽ của `text`: mép trái làm tròn **xuống** (vùng không hẹp hơn phần vẽ), không
/// ra ngoài `slot`. `None` khi không vẽ được gì (chữ rỗng, số đo `Bad`, vùng rộng 0).
fn flush_right(
    m: &mut impl RowMeasure,
    grid: Grid,
    (text, style): (&str, &TextStyle),
    mut slot: TextSlot,
) -> Option<TextSlot> {
    let avail = slot.avail();
    // `NaN` (cột rộng 0): không đo.
    if text.is_empty() || avail.is_nan() {
        return None;
    }
    let run = fit_run(m, text, style, |full| full.min(avail))?;
    let left = slot.zone.origin.x;
    let right = left + slot.zone.size.width;
    let start = grid.down(right - run.drawn).max(left);
    slot.zone.origin.x = start;
    slot.zone.size.width = (right - start).max(0.0);
    slot.keep = if run.drawn <= slot.avail() {
        run.keep
    } else {
        fit_plain(m, &text[..run.keep], style, slot.avail()).0
    };
    (slot.keep > 0).then_some(slot)
}

/// Một đoạn chữ một kiểu chữ đã xếp ([`fit_run`]).
#[derive(Debug, Clone, Copy)]
struct Run {
    /// Bề rộng liền chuỗi của cả chuỗi (số đo của chính đoạn, `Good`).
    whole: f32,
    /// Byte giữ (0: không vẽ).
    keep: usize,
    /// Bề rộng liền chuỗi của phần giữ (`Good`).
    drawn: f32,
}

/// Xếp **một** đoạn chữ một kiểu chữ theo bảng trạng thái, với chỗ tính từ số đo của chính nó (`room(bề rộng)`):
///
/// - số đo của cả chuỗi (số đo **của đoạn**) `Bad`: `None`: đoạn bị bỏ, không chiếm chỗ (`room` không được gọi);
/// - `Good` vừa: giữ cả chuỗi (một lần đo, không bảng);
/// - `Good` quá rộng: cắt ([`cut`]: ứng viên từ bảng của cả chuỗi, chốt bằng bề rộng liền chuỗi `Good` của tiền tố;
///   tiền tố đo `Bad` là không vừa); không còn tiền tố nào vừa: giữ 0.
fn fit_run(
    m: &mut impl RowMeasure,
    text: &str,
    style: &TextStyle,
    room: impl FnOnce(f32) -> f32,
) -> Option<Run> {
    let Measured::Good(whole) = width(m, text, style) else {
        return None;
    };
    Some(fit_good(m, (text, style), whole, room(whole)))
}

/// Phần `Good` của [`fit_run`]: `text` có số đo cả chuỗi `whole` (đã đo, `Good`), chỗ `avail`.
fn fit_good(
    m: &mut impl RowMeasure,
    (text, style): (&str, &TextStyle),
    whole: f32,
    avail: f32,
) -> Run {
    if whole <= avail {
        return Run {
            whole,
            keep: text.len(),
            drawn: whole,
        };
    }
    if avail.is_nan() || avail < 0.0 {
        return Run {
            whole,
            keep: 0,
            drawn: 0.0,
        };
    }
    let candidate = m.with_stops(text, style, |s| s.fit(avail).0);
    let (keep, drawn) = cut(
        m,
        (text, style),
        avail,
        (candidate, text.len()),
        Some(text.len()),
    );
    Run { whole, keep, drawn }
}

/// Chiều cao một dòng của `style` (như engine: 1,25 lần cỡ chữ đã kẹp; cỡ không hợp lệ: 0). Chỉ để căn giữa theo chiều dọc.
fn line_height(style: &TextStyle) -> f32 {
    if style.size.is_finite() && style.size > 0.0 {
        style.size.min(MAX_FONT_DP) * LINE_HEIGHT_FACTOR
    } else {
        0.0
    }
}

// ---------------------------------------------------------------------------------------------
// Vẽ
// ---------------------------------------------------------------------------------------------

/// A placed text run: clip area (two edges on the pixel grid), text origin y, and the number of leading bytes of the
/// text drawn. The text origin **is** the left edge of the area ([`TextSlot::origin`]): origin and clip cannot diverge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TextSlot {
    /// Vùng cắt: mép trái và mép phải trên lưới pixel của hàng ([`Grid`]); cao bằng hàng.
    pub zone: Rect,
    /// Tung độ của gốc chữ (đã snap).
    pub top: f32,
    /// Chữ được vẽ là `chuỗi[skip..keep]`: `keep` là chỗ cắt ở một ranh giới grapheme mà bề rộng **của chính phần vẽ**
    /// (đo như sẽ vẽ) vừa vùng (bằng độ dài chuỗi khi chữ vừa; `keep ≤ skip`: không đủ chỗ, không vẽ).
    pub keep: usize,
    /// Byte đầu của phần vẽ: 0, trừ chữ chính + phụ khi đoạn chữ chính bị bỏ (rỗng hay số đo `Bad`, [`main_keep`]): khi
    /// đó phần vẽ là chữ phụ đứng một mình (bỏ chữ chính và khoảng hở).
    pub skip: usize,
}

impl TextSlot {
    /// Vùng `[left, right]` của hàng `row` (rộng `max(right − left, 0)`), gốc chữ ở tung độ `top`; chưa giữ chữ nào.
    fn new(row: Rect, left: f32, right: f32, top: f32) -> Self {
        Self {
            zone: Rect::new(
                Point::new(left, row.origin.y),
                Size::new((right - left).max(0.0), row.size.height),
            ),
            top,
            keep: 0,
            skip: 0,
        }
    }

    /// Gốc chữ: mép trái vùng, tung độ `top`.
    pub(crate) fn origin(&self) -> Point {
        Point::new(self.zone.origin.x, self.top)
    }

    /// Mép phải của vùng (test).
    #[cfg(test)]
    fn right(&self) -> f32 {
        self.zone.origin.x + self.zone.size.width
    }

    /// Chỗ cho chữ: từ gốc (mép trái vùng) tới mép phải vùng. Vùng rộng 0 (hàng hết chỗ): NaN, nên không giữ grapheme
    /// nào, kể cả grapheme rộng 0.
    fn avail(&self) -> f32 {
        if self.zone.size.width > 0.0 {
            self.zone.size.width
        } else {
            f32::NAN
        }
    }

    /// Chỗ cho chữ trong clip **hiệu lực** của vùng (Codex list-measure-r5 #2): từ gốc chữ tới mép phải của vùng ∩ clip
    /// ngang `clip` của tổ tiên (`None`: không bị cắt), đúng phần mà [`text_run`] để lộ. Clip bắt đầu sau gốc chữ
    /// (grapheme đầu sẽ bị cắt) hay không còn chỗ: NaN, nên không giữ grapheme nào.
    fn avail_within(&self, clip: Option<Rect>) -> f32 {
        let Some(clip) = clip else {
            return self.avail();
        };
        let left = self.zone.origin.x;
        if clip.origin.x > left {
            return f32::NAN;
        }
        let room = (left + self.zone.size.width).min(clip.origin.x + clip.size.width) - left;
        if room > 0.0 { room } else { f32::NAN }
    }

    /// Chốt lại phần giữ `keep` của `text` (một kiểu chữ) trong clip hiệu lực ([`TextSlot::avail_within`]): clip hẹp
    /// hơn vùng thì cắt tiếp tiền tố đã giữ ([`fit_plain`]: tiền tố dài hơn đã không vừa vùng nên càng không vừa clip);
    /// không thì giữ nguyên, không đo thêm.
    fn keep_within(
        &mut self,
        m: &mut impl RowMeasure,
        (text, style): (&str, &TextStyle),
        clip: Option<Rect>,
    ) {
        let within = self.avail_within(clip);
        if self.keep > 0 && (within.is_nan() || within < self.avail()) {
            self.keep = fit_plain(m, &text[..self.keep], style, within).0;
        }
    }
}

/// Lưới pixel vật lý ở `scale` (dp mỗi pixel `1 / scale`): mọi mép của vùng chữ (cũng là gốc chữ) nằm trên lưới này.
/// Scale không hợp lệ: không làm tròn.
#[derive(Debug, Clone, Copy)]
struct Grid(f32);

impl Grid {
    /// Điểm lưới gần nhất (`snap_to_pixel`).
    fn round(self, v: f32) -> f32 {
        crate::layouts::snap_to_pixel(v, self.0)
    }

    /// Điểm lưới lớn nhất không quá `v`.
    fn down(self, v: f32) -> f32 {
        let s = self.round(v);
        if s > v {
            ((v * self.0).floor() / self.0).min(v)
        } else {
            s
        }
    }

    /// Điểm lưới nhỏ nhất không dưới `v`.
    fn up(self, v: f32) -> f32 {
        let s = self.round(v);
        if s < v {
            ((v * self.0).ceil() / self.0).max(v)
        } else {
            s
        }
    }
}

/// Geometry of one row (dp, snapped): the slots, computed from the row's `rect`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RowGeometry {
    /// Ô icon (huy hiệu của mục, chevron của tiêu đề).
    pub icon: Option<Rect>,
    /// Chữ ngắn của huy hiệu.
    pub badge_text: Option<TextSlot>,
    /// Chữ chính (và phụ): `skip`, `keep` là byte của chuỗi ghép `chính + SECONDARY_GAP + phụ` ([`main_text`]); khi chữ
    /// phụ bị bỏ, `keep ≤` hết chữ chính và chỗ cắt là ranh giới của chính chữ chính ([`main_keep`]).
    pub main: Option<TextSlot>,
    /// Chữ cuối hàng.
    pub trailing: Option<TextSlot>,
    /// Ô của hàng nhiều ô, theo chỉ số ô; ô không vẽ gì có `keep = 0`. Rỗng với mọi hàng khác.
    pub cells: Vec<TextSlot>,
    /// Vạch trái 2 dp.
    pub bar: Rect,
}

fn positive_or(v: f32, fallback: f32) -> f32 {
    if v.is_finite() && v > 0.0 {
        v
    } else {
        fallback
    }
}

/// Kiểu chữ chính và kiểu chữ phụ của danh sách.
fn styles(theme: &Theme) -> (TextStyle, TextStyle) {
    (
        theme.typography.style_for(TextRole::Body),
        theme.typography.style_for(TextRole::Caption),
    )
}

/// Chuỗi ghép của chữ chính và phụ (một đoạn chữ): `chính`, rồi `SECONDARY_GAP + phụ` nếu có chữ phụ. Trả cả byte bắt đầu
/// của chữ phụ (span cỡ `caption`).
pub(crate) fn main_text(primary: &str, secondary: Option<&str>) -> (String, Option<usize>) {
    let mut text = primary.to_owned();
    match secondary.filter(|s| !s.is_empty()) {
        Some(secondary) => {
            text.push_str(SECONDARY_GAP);
            let start = text.len();
            text.push_str(secondary);
            (text, Some(start))
        }
        None => (text, None),
    }
}

/// Đầu `primary + SECONDARY_GAP` của chuỗi ghép ([`main_text`]): đoạn `body` của primitive khi có chữ phụ.
fn head_text(primary: &str) -> String {
    let mut head = String::with_capacity(primary.len() + SECONDARY_GAP.len());
    head.push_str(primary);
    head.push_str(SECONDARY_GAP);
    head
}

/// Kiểu chữ của đoạn chữ phụ khi vẽ: chữ chính + phụ là **một** `TextPrimitive` kiểu `body` có span chỉ đổi cỡ (thành
/// cỡ `caption`), nên đoạn chữ phụ được dàn bằng `body` với cỡ đó (với theme hiện có: bằng đúng `caption`).
fn span_style(body: &TextStyle, caption: &TextStyle) -> TextStyle {
    let mut style = *body;
    style.size = caption.size;
    style
}

/// Phần vẽ `(skip, keep)` của chuỗi ghép ([`main_text`]) trong `avail` dp: vẽ `chuỗi ghép[skip..keep]` ([`TextSlot`]).
/// Chuỗi ghép được vẽ thành một `TextPrimitive` có hai đoạn một kiểu chữ: **đầu** `chính + SECONDARY_GAP` (`body`) và
/// chữ phụ (span cỡ chú thích, [`span_style`]). Host chỉ đo được một kiểu chữ mỗi lần (`UiHost::measure_text`, không có
/// bố cục có span), và engine dàn hai đoạn khác cỡ thành hai lượt shaping nối tiếp, nên bề rộng của primitive là tổng bề
/// rộng **liền chuỗi** của từng đoạn của **chính phần vẽ**: đầu và tiền tố chữ phụ đã giữ.
///
/// Bảng trạng thái (`changes/U-LIST-MEASURE.md`). Bất biến (Codex list-measure-r7 #1): phần vẽ của hàng có một đoạn
/// `Bad` bằng phần vẽ của hàng không có đoạn đó trong phạm vi các số đo đã lấy. Đầu `Good` và chữ phụ còn vừa
/// không đo chữ chính riêng, nên có thể giữ chữ chính riêng `Bad` và khoảng hở (ngoại lệ PM); xem bảng trạng thái:
///
/// - khi chữ phụ bị bỏ và chữ chính đo một mình `Bad`: bỏ chữ chính, xếp lại chữ phụ như khi không có chữ chính;
/// - chữ phụ (không rỗng) có số đo của chính nó (cả chuỗi, quyết định **trước** chữ chính); `Bad`: như không có chữ phụ;
/// - không có chữ phụ (hay chữ phụ `Bad`): chữ chính là đoạn một mình ([`fit_plain`] trên **chính chuỗi chữ chính**);
/// - có chữ phụ `Good`: số đo của đoạn chữ chính là của đầu; chữ chính rỗng hay đầu `Bad` (Codex list-measure-r6 #1):
///   chữ chính bị bỏ **cùng khoảng hở**, như không có chữ chính; chữ phụ là đoạn một mình từ mép trái vùng
///   ([`fit_plain`] trên chính nó trong cả `avail`);
/// - đầu `Good` vừa: chữ phụ bị cắt trước: giữ tiền tố của chữ phụ vừa phần còn lại (bảo đảm của [`cut`]; [`fit_plain`]
///   trên chính chuỗi chữ phụ);
/// - **thứ tự ưu tiên** (Codex list-measure-r8 #1, khi số đo chữ chính một mình `Good`): chữ phụ bị bỏ vì **bất kỳ** lý do nào (`Bad`, không giữ được
///   grapheme nào, kể cả khi đứng một mình vì đầu `Bad`, hay đầu không vừa) thì chữ phụ và khoảng hở bị bỏ và chữ chính
///   được đo lại **một mình** (số đo của đoạn chữ chính lúc đó là cả chữ chính, không phải đầu): đúng như hàng không có
///   chữ phụ.
///
/// Đoạn bị bỏ không bao giờ góp vào chuỗi được đo hay cắt (Codex list-measure-r7 #1): chữ chính đứng một mình được cắt ở
/// ranh giới grapheme **của chính nó** (là chuỗi được vẽ: phần vẽ `chuỗi ghép[..keep]` với `keep ≤` hết chữ chính, không
/// span), không phải của chuỗi ghép, nên ký tự Prepend hay ZWJ cuối chữ chính không bị cắt theo dấu cách của khoảng hở
/// không được vẽ. Khi chữ phụ được vẽ, chỗ cắt `hết đầu + k` (`k > 0`, ranh giới của chữ phụ) là ranh giới của chuỗi ghép,
/// vì trước nó trong chuỗi ghép chỉ thêm khoảng hở (dấu cách: cắt mọi chuỗi regional indicator, emoji ZWJ, phụ âm ghép
/// Ấn) như đầu chuỗi.
fn main_keep(
    m: &mut impl RowMeasure,
    primary: &str,
    secondary: Option<&str>,
    (body, span): (&TextStyle, &TextStyle),
    avail: f32,
) -> (usize, usize) {
    // Số đo của chính chữ phụ, một lần (dùng lại khi xếp nó).
    let secondary = secondary
        .filter(|s| !s.is_empty())
        .and_then(|s| match width(m, s, span) {
            Measured::Good(w) => Some((s, w)),
            Measured::Bad => None,
        });
    let Some((secondary, whole)) = secondary else {
        return (0, fit_plain(m, primary, body, avail).0);
    };
    let start = primary.len() + SECONDARY_GAP.len();
    let head_width = if primary.is_empty() {
        None
    } else {
        match m.head_width(primary, body) {
            Measured::Good(w) => Some(w),
            Measured::Bad => None,
        }
    };
    let mut secondary_alone = None;
    match head_width {
        // Đoạn chữ chính rỗng hay `Bad`: bề rộng đã giữ 0, không khoảng hở; chữ phụ đứng một mình.
        None => {
            let k = fit_good(m, (secondary, span), whole, avail).keep;
            secondary_alone = Some(k);
            if k > 0 {
                return (start, start + k);
            }
        }
        Some(head_width) if head_width <= avail => {
            let k = fit_good(m, (secondary, span), whole, avail - head_width).keep;
            if k > 0 {
                return (0, start + k);
            }
        }
        Some(_) => {}
    }
    // Chữ phụ bị bỏ (không giữ được grapheme nào, hay đầu không vừa), **dù** đầu `Bad` (Codex list-measure-r8 #1): chữ
    // chính được đo lại một mình, như hàng không có chữ phụ.
    match fit_run(m, primary, body, |_| avail) {
        Some(run) => (0, run.keep),
        None => {
            let k = secondary_alone
                .unwrap_or_else(|| fit_good(m, (secondary, span), whole, avail).keep);
            (start, start + k)
        }
    }
}

impl RowGeometry {
    /// Bố cục **một lần** của hàng: nguồn duy nhất của các vùng icon, chữ huy hiệu, chữ chính (và phụ), chữ cuối hàng
    /// và của mọi lần đo chữ của hàng. `UiApp` tính nó lúc chuẩn bị khung với nguồn có host ([`Measuring`]) rồi vẽ đúng
    /// nó ([`paint_entry`]); test hình học gọi thẳng.
    ///
    /// `clip`: clip của tổ tiên của hàng (`LayoutNode::clip`, đúng clip mà [`paint_entry`] dùng).
    ///
    /// **Mô hình mép** (một định nghĩa, Codex list-measure-r2 #2): mọi mép trái và mép phải của vùng chữ nằm trên lưới
    /// pixel của `scale` ([`Grid`]), và gốc chữ **là** mép trái vùng ([`TextSlot::origin`]), nên chỗ cho chữ là đúng bề
    /// rộng vùng ([`TextSlot::avail`]) và clip ([`text_run`]: vùng ∩ hàng ∩ clip tổ tiên) bắt đầu đúng ở gốc chữ. Vị trí
    /// các vùng chỉ phụ thuộc hàng và số đo, **không** phụ thuộc `clip`:
    ///
    /// - `right` = mép phải hàng − `pad`, làm tròn **xuống**: mép phải của chữ cuối hàng (hay của chữ chính/tiêu đề khi
    ///   không có chữ cuối hàng);
    /// - `content_start`: sau mép phải **thật** của icon (đã snap) và khoảng hở, hay sau phần thụt vào khi không có huy
    ///   hiệu, làm tròn **lên** (Codex list-measure-r1 #2): mép trái của chữ huy hiệu, hay của chữ chính khi không có chữ
    ///   huy hiệu; chữ cuối hàng không bắt đầu trước nó;
    /// - chữ cuối hàng: `[xuống(right − bề rộng vẽ), right]`, kẹp `≥ content_start`; `content_right` = mép trái của nó −
    ///   khoảng hở, làm tròn xuống (không có: `right`);
    /// - chữ huy hiệu: `[content_start, min(main_left, content_right)]`, với `main_left` = `content_start` + bề rộng chữ
    ///   huy hiệu + khoảng hở, làm tròn lên (vùng lấy luôn khoảng hở, không kéo tới mép phải hàng). Huy hiệu **không giữ**
    ///   grapheme nào (số đo của nó `Bad`, hay không đủ chỗ): không dành chỗ, `main_left` = `content_start` (vùng huy hiệu
    ///   rộng 0);
    /// - chữ chính (và phụ): `[main_left, content_right]`; tiêu đề nhóm: `[sau icon, right]`.
    ///
    /// **Số đo hỏng** (Codex list-measure-r5 #1, r6 #1, r7 #1; [`Measured`]): mỗi đoạn có một số đo của chính nó; `Bad`
    /// thì đoạn bị bỏ (bề rộng đã giữ 0, không khoảng hở, không góp vào chuỗi được đo hay cắt), và các mép trên chỉ đọc bề
    /// rộng đã giữ của các đoạn đứng trước theo thứ tự `chữ cuối hàng → huy hiệu → chữ chính → chữ phụ`, nên các đoạn khác
    /// đặt và cắt đúng như khi không có đoạn đó: hình học (và display list) của hàng bằng hình học của hàng bỏ hẳn đoạn đó
    /// trong phạm vi bảng trạng thái ở `changes/U-LIST-MEASURE.md`.
    ///
    /// **Hàng nhiều ô** (U-TABLE): ô thứ `i` có vùng là cột `columns[i]` (đã snap), chữ `Body`, cắt như mọi đoạn khác; thiếu
    /// ô thì cột trống, thừa ô thì bỏ; `columns` `None` (ngoài bảng): ô đầu chiếm cả hàng. `columns` không dùng cho hàng
    /// khác.
    ///
    /// Các vùng cắt chữ **không giao nhau** và nằm trong hàng, từ trái sang phải: `icon | chữ huy hiệu | chữ chính | chữ
    /// cuối hàng`. Hàng hẹp: chữ cuối hàng giữ độ rộng của nó (tối đa [`TRAILING_SHARE`] hàng và không đè lên icon), phần
    /// còn lại cắt chữ chính trước, rồi mới chữ huy hiệu.
    ///
    /// Bề rộng chữ là số đo **thật** của `m`, theo **một quy tắc** ([`RowHost`]): bề rộng của thứ sẽ vẽ là số đo liền
    /// chuỗi của chính chuỗi (đoạn span) của primitive, cho mọi nhánh: giữ nguyên chuỗi, cắt, chữ phụ, chữ huy hiệu, chữ
    /// cuối hàng; mép phải vùng chữ huy hiệu (`main_left`) và mép trái chữ cuối hàng cũng đặt theo số đó, kể cả khi giữ
    /// nguyên chuỗi. Mỗi đoạn chữ giữ một tiền tố cắt ở ranh giới grapheme mà bề rộng ấy (đã đo) vừa chỗ của nó
    /// ([`TextSlot::keep`]; bảng vị trí con trỏ chỉ đề xuất ứng viên, [`cut`] chốt): tiền tố **dài nhất** vừa với host có
    /// bề rộng tiền tố đơn điệu, cực đại cục bộ với mọi host (bảo đảm ở [`cut`]); chữ cuối hàng bị cắt thì vùng của nó co
    /// lại theo phần vẽ, vẫn sát mép phải.
    ///
    /// **Clip của tổ tiên** (Codex list-measure-r5 #2, hợp đồng PM chọn): "chỗ" của mỗi đoạn là phần của vùng còn lộ sau
    /// clip **hiệu lực** (hàng ∩ vùng ∩ clip ngang của tổ tiên, [`TextSlot::avail_within`]), nên clip của tổ tiên không bao
    /// giờ cắt giữa một grapheme đã giữ; clip hiệu lực rỗng, hẹp hơn mọi tiền tố, hay bắt đầu sau gốc chữ (grapheme đầu sẽ
    /// bị cắt) thì đoạn đó không được vẽ. Chiều dọc: clip của tổ tiên vẫn cắt glyph theo chiều dọc (hàng cuộn dở ra khỏi
    /// `ScrollView`), như mọi widget. Hàng trong một `ScrollRow` nhận `clip` đã bỏ giới hạn trái
    /// ([`LayoutNode::text_clip`](crate::layouts::LayoutNode::text_clip)).
    pub(crate) fn compute<Msg>(
        rect: Rect,
        clip: Option<Rect>,
        columns: Option<&[ColumnSpan]>,
        entry: &ListEntry<Msg>,
        theme: &Theme,
        scale: f32,
        m: &mut impl RowMeasure,
    ) -> Self {
        let grid = Grid(scale);
        let pad = positive_or(theme.spacing.sm, 8.0);
        let gap = positive_or(theme.spacing.xs, 4.0);
        let icon = positive_or(theme.controls.icon_size, 16.0);
        let (body, caption) = styles(theme);
        let top = |height: f32| grid.round(rect.origin.y + (rect.size.height - height) / 2.0);
        let right = grid.down(rect.origin.x + rect.size.width - pad);
        let bar = bar_rect(rect);
        let icon_rect =
            |x: f32| Rect::new(Point::new(grid.round(x), top(icon)), Size::new(icon, icon));
        let after_icon = |x: f32| grid.up((grid.round(x) + icon).max(x + icon) + gap);
        let slot = |left: f32, zone_right: f32, style: &TextStyle| {
            TextSlot::new(rect, left, zone_right, top(line_height(style)))
        };
        let mut geometry = Self {
            icon: None,
            badge_text: None,
            main: None,
            trailing: None,
            cells: Vec::new(),
            bar,
        };
        match entry {
            // Vẽ theo rect của node (`widgets::menu`) hay không vẽ gì, không theo hình học này.
            ListEntry::Menu(_) | ListEntry::Separator(_) | ListEntry::Content(_) => {}
            ListEntry::Cells(row) => {
                // Số ô sẽ đẩy vào đã biết trước: cấp phát đúng một lần.
                let shown = columns.map_or(1, <[_]>::len);
                geometry.cells = Vec::with_capacity(row.cells.len().min(shown));
                let mut cell = |text: &str, left: f32, right: f32, end: bool| {
                    let mut slot = slot(left, right, &body);
                    if end && let Some(flush) = flush_right(m, grid, (text, &body), slot) {
                        slot = flush;
                        slot.keep_within(m, (text, &body), clip);
                        geometry.cells.push(slot);
                        return;
                    }
                    let avail = slot.avail_within(clip);
                    // `NaN` (cột rộng 0, bị clip hết): không giữ gì, không đo.
                    if !text.is_empty() && avail > 0.0 {
                        slot.keep = fit_plain(m, text, &body, avail).0;
                    }
                    geometry.cells.push(slot);
                };
                match columns {
                    Some(columns) => {
                        for (text, column) in row.cells.iter().zip(columns) {
                            cell(&text.text, column.left, column.right, column.end);
                        }
                    }
                    None => {
                        if let Some(first) = row.cells.first() {
                            cell(&first.text, grid.up(rect.origin.x + pad), right, false);
                        }
                    }
                }
            }
            ListEntry::Header(header) => {
                let x = rect.origin.x + pad;
                geometry.icon = Some(icon_rect(x));
                if !header.title.is_empty() {
                    let mut slot = slot(after_icon(x), right, &caption);
                    slot.keep = fit_plain(m, &header.title, &caption, slot.avail_within(clip)).0;
                    geometry.main = Some(slot);
                }
            }
            ListEntry::Item { item, grouped } => {
                let indent = rect.origin.x + pad + if *grouped { icon + gap } else { 0.0 };
                let content_start = if item.leading.is_some() {
                    after_icon(indent)
                } else {
                    grid.up(indent)
                };
                // Chữ cuối hàng trước: nó giữ độ rộng, phần còn lại của hàng chia cho huy hiệu và chữ chính. Số đo của nó
                // `Bad`: bỏ, `content_right` giữ `right`.
                let mut content_right = right;
                if let Some(text) = item.trailing.as_ref().filter(|t| !t.is_empty())
                    && let Some(Run { keep, drawn, .. }) = fit_run(m, text, &caption, |full| {
                        full.min(rect.size.width * TRAILING_SHARE)
                            .min((right - content_start).max(0.0))
                    })
                    && keep > 0
                    && drawn > 0.0
                {
                    // Mép trái làm tròn **xuống**: vùng không hẹp hơn phần vẽ (có thể rộng hơn dưới một pixel vật lý);
                    // kẹp `≥ content_start` chỉ cho sai số làm tròn (`drawn ≤ cap ≤ right − content_start`), và khi đó
                    // phần vẽ được chốt lại trên chính vùng.
                    let mut slot =
                        slot(grid.down(right - drawn).max(content_start), right, &caption);
                    slot.keep = if drawn <= slot.avail() {
                        keep
                    } else {
                        fit_plain(m, &text[..keep], &caption, slot.avail()).0
                    };
                    if slot.keep > 0 {
                        content_right = grid.down(slot.zone.origin.x - gap);
                        slot.keep_within(m, (text, &caption), clip);
                        geometry.trailing = Some(slot);
                    }
                }
                let mut main_left = content_start;
                if let Some(badge) = &item.leading {
                    geometry.icon = Some(icon_rect(indent));
                    if let Some(text) = &badge.text {
                        // Chỗ dành cho huy hiệu: tới hết cả chuỗi (số đo `Good` của nó) + khoảng hở.
                        let run = fit_run(m, text, &caption, |full| {
                            let end = grid.up(content_start + full + gap);
                            slot(content_start, end.min(content_right), &caption).avail()
                        });
                        // Huy hiệu `Bad` hay không giữ gì: không dành chỗ, chữ chính bắt đầu ngay sau icon.
                        let keep = match run {
                            Some(Run { whole, keep, .. }) if keep > 0 => {
                                main_left = grid.up(content_start + whole + gap);
                                keep
                            }
                            _ => 0,
                        };
                        let mut slot = slot(content_start, main_left.min(content_right), &caption);
                        slot.keep = keep;
                        slot.keep_within(m, (text, &caption), clip);
                        geometry.badge_text = Some(slot);
                    }
                }
                if !item.primary.is_empty() || item.secondary.is_some() {
                    let mut slot = slot(main_left, content_right, &body);
                    (slot.skip, slot.keep) = main_keep(
                        m,
                        &item.primary,
                        item.secondary.as_deref(),
                        (&body, &span_style(&body, &caption)),
                        slot.avail_within(clip),
                    );
                    geometry.main = Some(slot);
                }
            }
        }
        geometry
    }
}

fn clip_to(node_clip: Option<Rect>, region: Rect) -> Rect {
    node_clip.map_or(region, |c| intersect(c, region))
}

/// Nền của một hàng: màu chọn và vạch trái `bar` (`Some`: hàng đang chọn), rồi lớp hover/pressed. Dùng chung với mục của
/// menu.
pub(crate) fn paint_row_surface(painter: &mut Painter<'_>, ctx: &NodeCtx<'_>, bar: Option<Rect>) {
    let theme = painter.theme;
    let colors = &theme.colors;
    let rect = ctx.node.rect;
    let disabled = ctx.style.disabled;
    if let Some(bar) = bar {
        let fill = painter.fade(colors.selection, disabled);
        painter.rect(RectPrimitive::new(rect, fill));
        let color = painter.fade(colors.primary, disabled);
        painter.rect(RectPrimitive::new(bar, color));
    }
    if !disabled {
        let alpha = if ctx.pressed {
            colors.state_layers.pressed
        } else if ctx.hovered {
            colors.state_layers.hover
        } else {
            0.0
        };
        if alpha > 0.0 {
            painter.rect(RectPrimitive::new(
                rect,
                scale_alpha(colors.on_surface, alpha),
            ));
        }
    }
}

/// Vạch trái của hàng được chọn.
pub(crate) fn bar_rect(row: Rect) -> Rect {
    Rect::new(
        row.origin,
        Size::new(BAR_DP.min(row.size.width), row.size.height),
    )
}

/// Vẽ một hàng của danh sách (node thứ `index` của layout): nền, vạch, icon, chữ, theo hình học `UiApp` đã tính cho
/// nó lúc chuẩn bị khung (`texts`, [`RowTexts::row`]). Không có (gọi `paint` trực tiếp): tính ở đây với nguồn chỉ đọc
/// ([`Reading`]).
pub(crate) fn paint_entry<Msg>(
    painter: &mut Painter<'_>,
    ctx: &NodeCtx<'_>,
    entry: &ListEntry<Msg>,
    (texts, index): (Option<&RowTexts>, usize),
) {
    let rect = ctx.node.rect;
    if !has_area(rect) {
        return;
    }
    let theme = painter.theme;
    let colors = &theme.colors;
    let disabled = ctx.style.disabled;
    let selected = match entry {
        ListEntry::Menu(item) => return menu::paint_item(painter, ctx, item),
        ListEntry::Separator(_) => return menu::paint_separator(painter, ctx),
        ListEntry::Content(_) => return,
        ListEntry::Header(_) => false,
        ListEntry::Item { item, .. } => item.selected,
        ListEntry::Cells(row) => row.selected,
    };
    let node_clip = ctx.node.clip;
    let text_clip = ctx.node.text_clip();
    let columns = ctx.node.columns.as_ref();
    let computed;
    let geometry = match texts.and_then(|t| t.row(index, rect, text_clip, columns)) {
        Some(geometry) => geometry,
        None => {
            computed = RowGeometry::compute(
                rect,
                text_clip,
                columns.map(|c| &**c),
                entry,
                theme,
                painter.scale,
                &mut Reading(texts),
            );
            &computed
        }
    };
    painter.set_clip(node_clip);
    paint_row_surface(painter, ctx, selected.then_some(geometry.bar));

    let (body, caption) = styles(theme);
    let secondary_color = if selected {
        colors.on_surface
    } else {
        colors.text_secondary
    };
    match entry {
        ListEntry::Menu(_) | ListEntry::Separator(_) | ListEntry::Content(_) => {}
        ListEntry::Cells(row) => {
            let color = painter.fade(colors.on_surface, disabled);
            for (cell, &slot) in row.cells.iter().zip(&geometry.cells) {
                if let Some(text) = kept(&cell.text, slot) {
                    text_run(
                        painter,
                        node_clip,
                        rect,
                        slot.zone,
                        TextPrimitive::new(slot.origin(), text, color, body),
                    );
                }
            }
        }
        ListEntry::Header(header) => {
            let color = painter.fade(colors.text_secondary, disabled);
            if let Some(icon_rect) = geometry.icon {
                let region = clip_to(node_clip, intersect(rect, icon_rect));
                if has_area(region) {
                    painter.set_clip(Some(region));
                    let icon = if header.collapsed {
                        Icon::ChevronRight
                    } else {
                        Icon::ChevronDown
                    };
                    paint_icon(painter, icon, icon_rect, color);
                }
            }
            if let Some(slot) = geometry.main
                && let Some(text) = kept(&header.title, slot)
            {
                text_run(
                    painter,
                    node_clip,
                    rect,
                    slot.zone,
                    TextPrimitive::new(slot.origin(), text, color, caption),
                );
            }
        }
        ListEntry::Item { item, .. } => {
            if let (Some(badge), Some(icon_rect)) = (&item.leading, geometry.icon) {
                // Trên nền `selection` màu trạng thái không đạt 4,5:1 (success trên `selection` sáng: 3,59), nên hàng đang chọn
                // vẽ huy hiệu bằng `on_surface`; trạng thái vẫn có icon riêng và nhãn chữ, không chỉ màu (WCAG 1.4.1).
                let base = if selected {
                    colors.on_surface
                } else {
                    colors.role(badge.color)
                };
                let color = painter.fade(base, disabled);
                let region = clip_to(node_clip, intersect(rect, icon_rect));
                if has_area(region) {
                    painter.set_clip(Some(region));
                    paint_icon(painter, badge.icon, icon_rect, color);
                }
                if let (Some(text), Some(slot)) = (&badge.text, geometry.badge_text)
                    && let Some(text) = kept(text, slot)
                {
                    text_run(
                        painter,
                        node_clip,
                        rect,
                        slot.zone,
                        TextPrimitive::new(slot.origin(), text, color, caption),
                    );
                }
            }
            if let Some(slot) = geometry.main {
                let primary = painter.fade(colors.on_surface, disabled);
                let (text, secondary_start) = main_text(&item.primary, item.secondary.as_deref());
                if let Some(text) = kept(&text, slot) {
                    let mut primitive = TextPrimitive::new(slot.origin(), text, primary, body);
                    // Chữ phụ trong phần vẽ `[skip, keep)`: từ `start − skip` (0 khi chữ chính bị bỏ) tới hết.
                    if let Some(start) = secondary_start.filter(|&s| s < slot.keep) {
                        let span = Span::new(start.saturating_sub(slot.skip)..text.len())
                            .with_size(caption.size)
                            .with_color(painter.fade(secondary_color, disabled));
                        if let Ok(with) = primitive.clone().with_spans(vec![span]) {
                            primitive = with;
                        }
                    }
                    text_run(painter, node_clip, rect, slot.zone, primitive);
                }
            }
            if let (Some(text), Some(slot)) = (&item.trailing, geometry.trailing)
                && let Some(text) = kept(text, slot)
            {
                let color = painter.fade(secondary_color, disabled);
                text_run(
                    painter,
                    node_clip,
                    rect,
                    slot.zone,
                    TextPrimitive::new(slot.origin(), text, color, caption),
                );
            }
        }
    }
    painter.set_clip(node_clip);
}

/// Phần được vẽ của `text` theo `slot` (`text[skip..keep]`); rỗng (không đủ chỗ) hay không ở ranh giới ký tự: `None`.
fn kept(text: &str, slot: TextSlot) -> Option<&str> {
    text.get(slot.skip..slot.keep).filter(|s| !s.is_empty())
}

/// Một đoạn chữ cắt theo `zone` ∩ hàng ∩ clip của tổ tiên (clip hiệu lực; phần giữ đã chọn để vừa nó:
/// [`TextSlot::avail_within`]); vùng rỗng thì không vẽ.
pub(crate) fn text_run(
    painter: &mut Painter<'_>,
    node_clip: Option<Rect>,
    row: Rect,
    zone: Rect,
    text: TextPrimitive,
) {
    let region = clip_to(node_clip, intersect(row, zone));
    if has_area(region) {
        painter.set_clip(Some(region));
        painter.text(text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::kinds::table::TableRow;
    use crate::engine::text::TextSystem;
    use crate::layouts::TextMeasure;
    use crate::widgets::tabs::StatusBadge;
    use crate::widgets::text_input::{CachedMeasureCaret, CaretMetrics, SegmentWidths};

    #[derive(Debug, Clone, PartialEq)]
    enum Msg {
        Select(&'static str),
        Activate(&'static str),
        Toggle(&'static str),
    }

    fn item(key: &'static str, grouped: bool, activate: bool) -> EntryFacts<Msg> {
        EntryFacts {
            initial: None,
            key: Key::new(key),
            kind: FactKind::Item {
                selected: false,
                on_select: Msg::Select(key),
                on_activate: activate.then_some(Msg::Activate(key)),
                group: if grouped { Group::Above } else { Group::None },
            },
        }
    }

    fn header(key: &'static str, collapsed: bool, toggle: bool) -> EntryFacts<Msg> {
        EntryFacts {
            initial: None,
            key: Key::new(key),
            kind: FactKind::Header {
                collapsed,
                on_toggle: toggle.then_some(Msg::Toggle(key)),
            },
        }
    }

    fn refs(rows: &[EntryFacts<Msg>]) -> Vec<&EntryFacts<Msg>> {
        rows.iter().collect()
    }

    fn rows() -> Vec<EntryFacts<Msg>> {
        vec![
            header("h", false, true),
            item("a", true, true),
            item("b", true, false),
        ]
    }

    #[test]
    fn resolve_prefers_stored_then_selected_then_first() {
        let (a, c) = (Key::new("a"), Key::new("c"));
        let row = |key: &'static str, yes: bool| {
            let mut row = item(key, false, false);
            if let FactKind::Item { selected, .. } = &mut row.kind {
                *selected = yes;
            }
            row
        };
        let list = [row("a", false), row("b", true), row("c", true)];
        assert_eq!(resolve_active(&refs(&list), Some(&c)), Some(2));
        assert_eq!(resolve_active(&refs(&list), Some(&Key::new("zz"))), Some(1));
        assert_eq!(resolve_active(&refs(&list), None), Some(1));
        let none_selected = [row("a", false), row("b", false)];
        assert_eq!(resolve_active(&refs(&none_selected), None), Some(0));
        assert_eq!(
            resolve_active(&Vec::<&EntryFacts<Msg>>::new(), Some(&a)),
            None
        );
    }

    #[test]
    fn up_down_clamp_at_the_ends_and_home_end_jump() {
        let rows = rows();
        assert_eq!(respond(&refs(&rows), 0, ListKey::Up).active, 0);
        assert_eq!(respond(&refs(&rows), 2, ListKey::Down).active, 2);
        assert_eq!(respond(&refs(&rows), 1, ListKey::Up).active, 0);
        assert_eq!(respond(&refs(&rows), 1, ListKey::Down).active, 2);
        assert_eq!(respond(&refs(&rows), 1, ListKey::Home).active, 0);
        assert_eq!(respond(&refs(&rows), 0, ListKey::End).active, 2);
    }

    #[test]
    fn enter_activates_or_selects_and_space_selects() {
        let rows = rows();
        assert_eq!(
            respond(&refs(&rows), 1, ListKey::Enter).messages,
            vec![Msg::Activate("a")]
        );
        assert_eq!(
            respond(&refs(&rows), 2, ListKey::Enter).messages,
            vec![Msg::Select("b")]
        );
        assert_eq!(
            respond(&refs(&rows), 1, ListKey::Space).messages,
            vec![Msg::Select("a")]
        );
        assert_eq!(
            respond(&refs(&rows), 0, ListKey::Enter).messages,
            vec![Msg::Toggle("h")]
        );
        assert_eq!(
            respond(&refs(&rows), 0, ListKey::Space).messages,
            vec![Msg::Toggle("h")]
        );
    }

    #[test]
    fn left_collapses_and_right_expands_only_when_it_changes_something() {
        let open = rows();
        assert_eq!(
            respond(&refs(&open), 0, ListKey::Left).messages,
            vec![Msg::Toggle("h")]
        );
        assert!(respond(&refs(&open), 0, ListKey::Right).messages.is_empty());
        let from_item = respond(&refs(&open), 2, ListKey::Left);
        assert_eq!(from_item.active, 0, "mục nhảy lên tiêu đề nhóm của nó");
        assert_eq!(from_item.messages, vec![Msg::Toggle("h")]);
        let shut = vec![header("h", true, true)];
        assert_eq!(
            respond(&refs(&shut), 0, ListKey::Right).messages,
            vec![Msg::Toggle("h")]
        );
        assert!(respond(&refs(&shut), 0, ListKey::Left).messages.is_empty());
        let fixed = vec![header("h", false, false), item("a", true, false)];
        assert!(respond(&refs(&fixed), 1, ListKey::Left).messages.is_empty());
        assert_eq!(respond(&refs(&fixed), 1, ListKey::Left).active, 1);
    }

    #[test]
    fn left_on_an_ungrouped_item_never_touches_an_earlier_section() {
        let rows = vec![
            header("h", false, true),
            item("a", true, false),
            item("loose", false, false),
        ];
        let out = respond(&refs(&rows), 2, ListKey::Left);
        assert_eq!(out.active, 2);
        assert!(out.messages.is_empty());
    }

    #[test]
    fn clicks_select_on_odd_counts_and_activate_on_even_counts() {
        let rows = rows();
        assert_eq!(click(&rows[1], 1), vec![Msg::Select("a")]);
        assert_eq!(click(&rows[1], 2), vec![Msg::Activate("a")]);
        assert_eq!(click(&rows[1], 3), vec![Msg::Select("a")]);
        assert_eq!(click(&rows[2], 2), vec![Msg::Select("b")]);
        assert_eq!(click(&rows[0], 1), vec![Msg::Toggle("h")]);
        assert!(click(&rows[0], 2).is_empty());
        assert_eq!(click(&rows[1], 0), vec![Msg::Select("a")]);
    }

    #[test]
    #[allow(clippy::field_reassign_with_default)]
    fn list_key_requires_plain_modifiers() {
        let none = Modifiers::default();
        let mut ctrl = Modifiers::default();
        ctrl.ctrl = true;
        let mut shift = Modifiers::default();
        shift.shift = true;
        let down = InputKey::Named(NamedKey::ArrowDown);
        assert_eq!(list_key(&down, &none), Some(ListKey::Down));
        assert_eq!(list_key(&down, &shift), Some(ListKey::Down));
        assert_eq!(list_key(&down, &ctrl), None);
        assert_eq!(list_key(&InputKey::Named(NamedKey::PageDown), &none), None);
        assert_eq!(list_key(&InputKey::Named(NamedKey::Tab), &none), None);
    }

    // -----------------------------------------------------------------------------------------
    // Hình học hàng (Codex list-r2 #2): các vùng không giao nhau và nằm trong hàng
    // -----------------------------------------------------------------------------------------

    /// PRNG xorshift64* tự viết (hạt cố định).
    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
        }

        fn below(&mut self, n: u64) -> u64 {
            self.next() % n
        }

        /// Chuỗi `n` ký tự `x`.
        fn text(&mut self, max: u64) -> String {
            "x".repeat(usize::try_from(self.below(max + 1)).unwrap_or(0))
        }
    }

    fn badge(text: Option<&str>) -> StatusBadge {
        let badge = StatusBadge::new(
            crate::icons::Icon::StatusWorking,
            crate::themes::ColorRole::Success,
            "đang chạy",
        );
        match text {
            Some(text) => badge.text(text),
            None => badge,
        }
    }

    fn entry(
        badge_text: Option<&str>,
        primary: &str,
        secondary: Option<&str>,
        trailing: Option<&str>,
        grouped: bool,
    ) -> ListEntry<Msg> {
        let mut item = ListItem::new("k", primary, Msg::Select("k")).leading(badge(badge_text));
        if let Some(secondary) = secondary {
            item = item.secondary(secondary);
        }
        if let Some(trailing) = trailing {
            item = item.trailing(trailing);
        }
        ListEntry::Item { item, grouped }
    }

    /// Các vùng của một hàng, theo tên (kể cả vùng rộng 0).
    fn all_regions(g: &RowGeometry) -> Vec<(&'static str, Rect)> {
        let mut out = Vec::new();
        out.extend(g.icon.map(|r| ("icon", r)));
        out.extend(g.badge_text.map(|s| ("badge", s.zone)));
        out.extend(g.main.map(|s| ("main", s.zone)));
        out.extend(g.trailing.map(|s| ("trailing", s.zone)));
        out
    }

    /// Các vùng có diện tích của một hàng, theo tên.
    fn regions(g: &RowGeometry) -> Vec<(&'static str, Rect)> {
        let mut out = all_regions(g);
        out.retain(|(_, r)| r.size.width > 0.0 && r.size.height > 0.0);
        out
    }

    fn assert_regions_are_disjoint_and_inside(row: Rect, g: &RowGeometry, what: &str) {
        const EPS: f32 = 1e-3;
        for (name, r) in all_regions(g) {
            assert!(
                r.size.width >= 0.0 && r.size.height >= 0.0,
                "{what}: vùng {name} {r:?} có kích thước âm"
            );
        }
        let zones = regions(g);
        for (name, r) in &zones {
            assert!(
                r.origin.x >= row.origin.x - EPS
                    && r.origin.x + r.size.width <= row.origin.x + row.size.width + EPS,
                "{what}: vùng {name} {r:?} ra ngoài hàng {row:?}"
            );
        }
        assert_regions_are_disjoint(g, what);
    }

    /// Các vùng có diện tích (kể cả ô icon) không giao nhau (dp, sai số 1e-3).
    fn assert_regions_are_disjoint(g: &RowGeometry, what: &str) {
        const EPS: f32 = 1e-3;
        let zones = regions(g);
        for (i, (a_name, a)) in zones.iter().enumerate() {
            for (b_name, b) in &zones[i + 1..] {
                let overlap = a.origin.x < b.origin.x + b.size.width - EPS
                    && b.origin.x < a.origin.x + a.size.width - EPS;
                assert!(
                    !overlap,
                    "{what}: vùng {a_name} {a:?} giao vùng {b_name} {b:?}"
                );
            }
        }
    }

    /// Bản đo mượn (`CachedMeasureCaret` lấy bản đo theo giá trị).
    struct ByRef<'a, M>(&'a mut M);

    impl<M: TextMeasure> TextMeasure for ByRef<'_, M> {
        fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
            self.0.measure(text, style)
        }
    }

    /// Host của test chỉ có bản đo chữ `M` (như `Context` của engine được ghim): bề rộng liền chuỗi từ chính `M`, bảng vị
    /// trí con trỏ theo đoạn (`CachedMeasureCaret` trên `M`, thế hệ 0), như `UiApp` với host không có `caret_metrics`.
    struct MeasureHost<M> {
        measure: M,
        cache: SegmentWidths,
    }

    impl<M: TextMeasure> RowHost for MeasureHost<M> {
        fn caret_stops(&mut self, text: &str, style: &TextStyle) -> CaretStops {
            let mut metrics = CachedMeasureCaret {
                measure: ByRef(&mut self.measure),
                cache: &mut self.cache,
                generation: 0,
            };
            CaretStops::measure(&mut metrics, text, style)
        }

        fn text_width(&mut self, text: &str, style: &TextStyle) -> f32 {
            self.measure.measure(text, &single_line(style)).width
        }
    }

    /// Đường đo của `UiApp` cho test: `RowTexts` + host `H`, giữ qua nhiều hàng.
    struct Meter<H> {
        texts: RowTexts,
        host: H,
    }

    impl<M: TextMeasure> Meter<MeasureHost<M>> {
        /// Host chỉ có bản đo chữ `measure` ([`MeasureHost`]).
        fn new(measure: M) -> Self {
            Self::with_host(MeasureHost {
                measure,
                cache: SegmentWidths::default(),
            })
        }
    }

    impl<H: RowHost> Meter<H> {
        fn with_host(host: H) -> Self {
            Self {
                texts: RowTexts::default(),
                host,
            }
        }

        /// Hình học của `entry` trong `row` ở `scale`, như `UiApp` chuẩn bị một khung chỉ có hàng này (đo mọi chuỗi
        /// hình học cần).
        fn geometry(
            &mut self,
            row: Rect,
            entry: &ListEntry<Msg>,
            theme: &Theme,
            scale: f32,
        ) -> RowGeometry {
            self.geometry_in((row, None), entry, theme, scale)
        }

        /// Như [`Meter::geometry`], hàng dưới clip của tổ tiên `clip`.
        fn geometry_in(
            &mut self,
            (row, clip): (Rect, Option<Rect>),
            entry: &ListEntry<Msg>,
            theme: &Theme,
            scale: f32,
        ) -> RowGeometry {
            self.texts.begin(0, scale);
            let geometry = RowGeometry::compute(
                row,
                clip,
                None,
                entry,
                theme,
                scale,
                &mut Measuring {
                    texts: &mut self.texts,
                    host: &mut self.host,
                },
            );
            self.texts.finish();
            geometry
        }
    }

    // -----------------------------------------------------------------------------------------
    // Hàng nhiều ô (U-TABLE bước 1): cột cho sẵn
    // -----------------------------------------------------------------------------------------

    fn span(left: f32, right: f32) -> ColumnSpan {
        ColumnSpan {
            left,
            right,
            end: false,
        }
    }

    fn three_columns() -> [ColumnSpan; 3] {
        [span(8.0, 60.0), span(68.0, 120.0), span(128.0, 192.0)]
    }

    fn cells(texts: &[&str]) -> ListEntry<Msg> {
        ListEntry::Cells(TableRow::new("k", texts.iter().copied(), Msg::Select("k")))
    }

    fn table_row() -> Rect {
        Rect::new(Point::new(0.0, 28.0), Size::new(200.0, 28.0))
    }

    fn cells_geometry(
        meter: &mut Meter<impl RowHost>,
        columns: Option<&[ColumnSpan]>,
        clip: Option<Rect>,
        texts: &[&str],
    ) -> RowGeometry {
        meter.texts.begin(0, 1.0);
        let geometry = RowGeometry::compute(
            table_row(),
            clip,
            columns,
            &cells(texts),
            &Theme::light(),
            1.0,
            &mut Measuring {
                texts: &mut meter.texts,
                host: &mut meter.host,
            },
        );
        meter.texts.finish();
        geometry
    }

    fn nominal_meter() -> Meter<MeasureHost<FixedAdvanceMeasure>> {
        Meter::new(FixedAdvanceMeasure::default())
    }

    fn zone_x(slot: TextSlot) -> (f32, f32) {
        (
            slot.zone.origin.x,
            slot.zone.origin.x + slot.zone.size.width,
        )
    }

    #[test]
    fn cells_sit_inside_their_columns_and_do_not_overlap() {
        let columns = three_columns();
        let g = cells_geometry(
            &mut nominal_meter(),
            Some(&columns),
            None,
            &["ab", "cd", "ef"],
        );
        assert_eq!(g.cells.len(), 3);
        for (slot, column) in g.cells.iter().zip(&columns) {
            assert_eq!(zone_x(*slot), (column.left, column.right));
            assert_eq!(slot.zone.origin.y, table_row().origin.y);
            assert_eq!(slot.zone.size.height, table_row().size.height);
            assert_eq!(slot.keep, 2);
        }
        assert!(g.icon.is_none() && g.main.is_none() && g.trailing.is_none());
    }

    #[test]
    fn an_end_aligned_cell_ends_at_its_column_edge_whether_it_fits_or_is_cut() {
        let columns = [ColumnSpan {
            end: true,
            ..span(8.0, 61.0)
        }];
        let body = Theme::light().typography.style_for(TextRole::Body);
        for (text, whole) in [("12", true), (&"e\u{301}".repeat(20)[..], false)] {
            let g = cells_geometry(&mut nominal_meter(), Some(&columns), None, &[text]);
            let slot = g.cells[0];
            assert_eq!(slot.keep == text.len(), whole, "{slot:?}");
            assert!(slot.keep > 0);
            assert!(text.is_char_boundary(slot.keep));
            let drawn = nominal_width(&text[..slot.keep], &body);
            let (left, right) = zone_x(slot);
            assert_eq!(right, 61.0);
            assert!(left >= 8.0 && left + drawn <= right && right - (left + drawn) < 1.0);
        }
        // Clip của tổ tiên bắt đầu sau gốc chữ: không vẽ, như ô căn trái.
        let clip = Rect::new(Point::new(58.0, 0.0), Size::new(100.0, 100.0));
        let g = cells_geometry(&mut nominal_meter(), Some(&columns), Some(clip), &["12"]);
        assert_eq!(g.cells[0].keep, 0);
    }

    #[test]
    fn a_cell_is_cut_at_a_grapheme_boundary_inside_its_column() {
        // "é" tách rời: `e` + U+0301, 3 byte mỗi grapheme.
        let long = "e\u{301}".repeat(20);
        let columns = [span(8.0, 52.0), span(60.0, 192.0)];
        let g = cells_geometry(&mut nominal_meter(), Some(&columns), None, &[&long, "x"]);
        let slot = g.cells[0];
        assert!(slot.keep > 0 && slot.keep < long.len(), "{slot:?}");
        assert_eq!(slot.keep % 3, 0, "{slot:?}");
        let body = Theme::light().typography.style_for(TextRole::Body);
        assert!(nominal_width(&long[..slot.keep], &body) <= slot.zone.size.width);
        assert!(nominal_width(&long[..slot.keep + 3], &body) > slot.zone.size.width);
        assert_eq!(g.cells[1].keep, 1);
    }

    #[test]
    fn missing_cells_leave_columns_empty_and_extra_cells_are_dropped() {
        let columns = three_columns();
        let g = cells_geometry(&mut nominal_meter(), Some(&columns), None, &["a"]);
        assert_eq!(g.cells.len(), 1);
        let texts = ["a", "b", "c", "d", "e"];
        let g = cells_geometry(&mut nominal_meter(), Some(&columns), None, &texts);
        assert_eq!(g.cells.len(), 3);
        let g = cells_geometry(&mut nominal_meter(), Some(&[]), None, &texts);
        assert!(g.cells.is_empty());
    }

    #[test]
    fn empty_cells_and_empty_columns_are_not_measured() {
        let columns = three_columns();
        let mut meter = nominal_meter();
        let g = cells_geometry(&mut meter, Some(&columns), None, &["", "", ""]);
        assert_eq!(g.cells.len(), 3);
        assert!(g.cells.iter().all(|s| s.keep == 0));
        assert_eq!(meter.texts.measured(), 0);
        let narrow = [span(8.0, 8.0), span(16.0, 16.0)];
        let g = cells_geometry(&mut meter, Some(&narrow), None, &["abc", "def"]);
        assert_eq!(g.cells.len(), 2);
        assert!(g.cells.iter().all(|s| s.keep == 0), "{g:?}");
    }

    #[test]
    fn a_bad_measurement_drops_only_that_cell() {
        struct NanFor(&'static str);
        impl RowHost for NanFor {
            fn caret_stops(&mut self, text: &str, style: &TextStyle) -> CaretStops {
                CaretStops::measure(
                    &mut MeasureCaret(FixedAdvanceMeasure::default()),
                    text,
                    style,
                )
            }

            fn text_width(&mut self, text: &str, style: &TextStyle) -> f32 {
                if text == self.0 {
                    f32::NAN
                } else {
                    nominal_width(text, style)
                }
            }
        }
        let columns = three_columns();
        let texts = ["ab", "cd", "ef"];
        let good = cells_geometry(&mut nominal_meter(), Some(&columns), None, &texts);
        let mut meter = Meter::with_host(NanFor("cd"));
        let g = cells_geometry(&mut meter, Some(&columns), None, &texts);
        assert_eq!(g.cells[0], good.cells[0]);
        assert_eq!(g.cells[1].keep, 0);
        assert_eq!(g.cells[2], good.cells[2]);
    }

    #[test]
    fn an_ancestor_clip_limits_what_each_cell_keeps() {
        let columns = three_columns();
        let clip = Rect::new(Point::new(0.0, 0.0), Size::new(30.0, 200.0));
        let long = "x".repeat(20);
        let texts = [long.as_str(), long.as_str(), long.as_str()];
        let g = cells_geometry(&mut nominal_meter(), Some(&columns), Some(clip), &texts);
        let body = Theme::light().typography.style_for(TextRole::Body);
        assert!(g.cells[0].keep > 0);
        assert!(8.0 + nominal_width(&long[..g.cells[0].keep], &body) <= 30.0);
        assert_eq!(g.cells[1].keep, 0);
        assert_eq!(g.cells[2].keep, 0);
    }

    #[test]
    fn without_columns_the_first_cell_spans_the_row() {
        let pad = Theme::light().spacing.sm;
        let g = cells_geometry(&mut nominal_meter(), None, None, &["ab", "cd"]);
        assert_eq!(g.cells.len(), 1);
        assert_eq!(zone_x(g.cells[0]), (pad, 200.0 - pad));
        assert_eq!(g.cells[0].keep, 2);
        let g = cells_geometry(&mut nominal_meter(), None, None, &[]);
        assert!(g.cells.is_empty());
    }

    /// Kéo cột không đổi `rect` của hàng: khoá của hình học đã tính phải gồm các cột.
    #[test]
    fn row_geometry_is_keyed_on_the_columns() {
        let narrow: Arc<[ColumnSpan]> = Arc::from([span(8.0, 60.0)]);
        let wide: Arc<[ColumnSpan]> = Arc::from([span(8.0, 120.0)]);
        let mut texts = RowTexts::default();
        let mut meter = nominal_meter();
        texts.begin(0, 1.0);
        texts.prepare_row(
            (0, table_row(), None, Some(&narrow)),
            &cells(&["ab"]),
            (&Theme::light(), 1.0),
            &mut meter.host,
        );
        texts.finish();
        let found = |columns: Option<&Arc<[ColumnSpan]>>| {
            texts.row(0, table_row(), None, columns).is_some()
        };
        let same: Arc<[ColumnSpan]> = Arc::from([span(8.0, 60.0)]);
        assert!(found(Some(&narrow)));
        assert!(found(Some(&same)));
        assert!(!found(Some(&wide)));
        assert!(!found(None));
    }

    /// Vẽ qua `paint` với layout đã gắn cột: mỗi ô một đoạn chữ, clip trong cột của nó.
    #[test]
    fn paint_draws_each_cell_inside_its_column() {
        let columns: Arc<[ColumnSpan]> = Arc::from(three_columns());
        let tree = super::entry(ListEntry::Cells(
            TableRow::new("k", ["ab", "cd", "ef"], Msg::Select("k")).selected(true),
        ));
        let mut node =
            crate::layouts::LayoutNode::new(crate::id::WidgetId::root(), ENTRY_TAG, table_row());
        node.columns = Some(Arc::clone(&columns));
        let layout = LayoutTree::from_nodes(vec![node]);
        let theme = Theme::light();
        let list = crate::paint::paint(
            &tree,
            &layout,
            &crate::runtime::UiRuntime::default(),
            &crate::paint::PaintInput::new(&theme, 1.0),
        )
        .expect("display list hợp lệ");
        let drawn = texts_with_clips(&list);
        assert_eq!(drawn.len(), 3);
        for ((clip, text), (column, want)) in
            drawn.iter().zip(columns.iter().zip(["ab", "cd", "ef"]))
        {
            assert_eq!(text.text, want);
            assert_eq!(text.origin.x, column.left);
            assert_eq!(clip.origin.x, column.left);
            assert_eq!(clip.origin.x + clip.size.width, column.right);
        }
        let primitives = format!("{list:?}");
        assert!(
            primitives.contains(&format!("{:?}", theme.colors.selection)),
            "hàng đang chọn có nền chọn: {primitives}"
        );
    }

    /// Hình học của `entry` trong `row` với số đo danh nghĩa (0,5 em mỗi ký tự) qua đường của `UiApp`.
    fn nominal_geometry(row: Rect, entry: &ListEntry<Msg>, theme: &Theme) -> RowGeometry {
        Meter::new(FixedAdvanceMeasure::default()).geometry(row, entry, theme, 1.0)
    }

    /// Bề rộng danh nghĩa (0,5 em mỗi ký tự).
    fn nominal_width(text: &str, style: &TextStyle) -> f32 {
        FixedAdvanceMeasure::default().measure(text, style).width
    }

    /// Phông thật đi kèm repo (Be Vietnam Pro, của `examples/gallery_render`): đo tất định, không cần phông hệ thống.
    const REAL_FONT: &[u8] =
        include_bytes!("../../examples/gallery_render/fonts/BeVietnamPro-Regular.ttf");

    fn real_font() -> TextSystem {
        TextSystem::with_font_data(REAL_FONT.to_vec()).expect("nạp được Be Vietnam Pro")
    }

    #[test]
    fn a_long_badge_text_and_a_trailing_text_do_not_overlap() {
        let theme = Theme::light();
        let row = Rect::new(Point::new(0.0, 0.0), Size::new(200.0, 28.0));
        let long = "x".repeat(40);
        let entry = entry(Some(&long), "Mục", None, Some("(12)"), true);
        let g = nominal_geometry(row, &entry, &theme);
        let badge = g.badge_text.expect("chữ huy hiệu").zone;
        let trailing = g.trailing.expect("chữ cuối hàng").zone;
        assert!(
            badge.origin.x + badge.size.width <= trailing.origin.x,
            "huy hiệu {badge:?} không được vươn vào chữ cuối hàng {trailing:?}"
        );
        assert_regions_are_disjoint_and_inside(row, &g, "badge dài + trailing");
    }

    #[test]
    fn narrow_rows_cut_the_main_text_before_the_badge_and_keep_the_trailing_text() {
        let theme = Theme::light();
        let caption = theme.typography.style_for(TextRole::Caption);
        let badge_width = nominal_width("abcdef", &caption);
        let trailing_width = nominal_width("(12)", &caption);
        let entry = entry(Some("abcdef"), "Mục rất rất dài", None, Some("(12)"), true);
        let geometry = |width: f32| {
            let row = Rect::new(Point::new(0.0, 0.0), Size::new(width, 28.0));
            nominal_geometry(row, &entry, &theme)
        };
        let main_width = |g: &RowGeometry| g.main.map_or(0.0, |s| s.zone.size.width);
        // Thu hẹp dần: chữ chính hết chỗ trước, và đúng lúc đó huy hiệu còn nguyên.
        let width = (100..=300)
            .rev()
            .map(|w| w as f32)
            .find(|w| main_width(&geometry(*w)) <= 0.0)
            .expect("hàng đủ hẹp để cắt hết chữ chính");
        assert!(width > 100.0, "chữ chính phải còn chỗ ở hàng đủ rộng");
        let g = geometry(width);
        let badge = g.badge_text.expect("chữ huy hiệu");
        assert!(
            badge.zone.size.width >= badge_width && badge.keep == "abcdef".len(),
            "huy hiệu chưa bị cắt: {badge:?}"
        );
        // Hàng hẹp hơn nữa: huy hiệu bị cắt (ở ranh giới ký tự), chữ cuối hàng vẫn nguyên.
        let g = geometry(width - 12.0);
        let badge = g.badge_text.expect("chữ huy hiệu");
        assert!(
            badge.zone.size.width < badge_width && badge.keep < "abcdef".len(),
            "huy hiệu bị cắt: {badge:?}"
        );
        let trailing = g.trailing.expect("chữ cuối hàng");
        assert!(
            (trailing.zone.size.width - trailing_width).abs() < 1e-3
                && trailing.keep == "(12)".len(),
            "chữ cuối hàng giữ nguyên"
        );
    }

    /// Mô hình ngẫu nhiên: độ rộng hàng, chữ huy hiệu dài hay ngắn, chữ cuối hàng dài/ngắn/không có, chữ chính/phụ, thụt vào.
    #[test]
    fn random_rows_have_disjoint_regions_inside_the_row() {
        let mut rng = Rng(0xD1B5_4A32_D192_ED03);
        for theme in [Theme::light(), Theme::dark()] {
            let caption = theme.typography.style_for(TextRole::Caption);
            let per = caption.size * 0.5;
            for case in 0..3000 {
                let width = 64.0 + rng.below(337) as f32;
                let row = Rect::new(
                    Point::new(rng.below(30) as f32, 10.0),
                    Size::new(width, 28.0),
                );
                let badge_text = match rng.below(3) {
                    0 => None,
                    1 => Some(rng.text(3)),
                    _ => Some(rng.text(60)),
                };
                let trailing = match rng.below(3) {
                    0 => None,
                    1 => Some(rng.text(4)),
                    _ => Some(rng.text(40)),
                };
                let primary = rng.text(30);
                let secondary = (rng.below(2) == 0).then(|| rng.text(20));
                let grouped = rng.below(2) == 0;
                let entry = entry(
                    badge_text.as_deref(),
                    &primary,
                    secondary.as_deref(),
                    trailing.as_deref(),
                    grouped,
                );
                let g = nominal_geometry(row, &entry, &theme);
                let what = format!(
                    "ca {case}: rộng {width}, badge {badge_text:?}, trailing {trailing:?}, chính {primary:?}"
                );
                assert_regions_are_disjoint_and_inside(row, &g, &what);
                // Hàng hẹp: huy hiệu chỉ bị cắt khi chữ chính đã hết chỗ; huy hiệu không giữ gì thì không dành chỗ
                // (chữ chính bắt đầu ở mép trái vùng huy hiệu, Codex list-measure-r5 #1).
                if let (Some(text), Some(slot)) = (&badge_text, g.badge_text) {
                    let full = nominal_width(text, &caption);
                    if slot.keep == 0 {
                        assert_eq!(slot.zone.size.width, 0.0, "{what}: huy hiệu rỗng có vùng");
                        if let Some(main) = g.main {
                            assert_eq!(
                                main.zone.origin.x, slot.zone.origin.x,
                                "{what}: huy hiệu rỗng vẫn dành chỗ"
                            );
                        }
                    } else if slot.zone.size.width + 1e-3 < full {
                        let main_width = g.main.map_or(0.0, |s| s.zone.size.width);
                        assert!(
                            main_width <= 1e-3,
                            "{what}: huy hiệu bị cắt khi chữ chính còn chỗ"
                        );
                    }
                }
                // Chữ cuối hàng giữ độ rộng của nó khi hàng đủ rộng (không bị cắt bởi vùng icon); bị giới hạn bởi
                // `TRAILING_SHARE` thì cắt ở ranh giới ký tự gần nhất.
                if let (Some(text), Some(slot)) = (&trailing, g.trailing)
                    && width >= 160.0
                {
                    let cap = nominal_width(text, &caption).min(width * TRAILING_SHARE);
                    let want = (cap / per).floor() * per;
                    assert!(
                        (slot.zone.size.width - want).abs() < 1e-3,
                        "{what}: chữ cuối hàng {slot:?}, muốn rộng {want}"
                    );
                }
            }
        }
    }

    #[test]
    fn fit_cuts_only_at_grapheme_boundaries() {
        let style = TextStyle::new(12.0);
        // Một grapheme NFD (e + dấu mũ + dấu sắc: 3 ký tự, 18 dp danh nghĩa) rồi `x`.
        let text = "e\u{302}\u{301}x";
        let stops = CaretStops::measure(
            &mut MeasureCaret(FixedAdvanceMeasure::default()),
            text,
            &style,
        );
        assert_eq!(stops.fit(17.9), (0, 0.0), "không chia đôi grapheme");
        assert_eq!(stops.fit(18.0), (5, 18.0));
        assert_eq!(stops.fit(23.9), (5, 18.0));
        assert_eq!(stops.fit(24.0), (6, 24.0));
        assert_eq!(stops.fit(1e9), (6, 24.0));
        assert_eq!(stops.fit(-1.0), (0, 0.0), "bề rộng âm: không đủ chỗ");
        assert_eq!(stops.fit(f32::NAN), (0, 0.0));
    }

    /// Codex list-measure-r1 #1, r7 #1: chữ chính kết thúc bằng U+0600 (Prepend) kết cụm với dấu cách đầu của khoảng hở
    /// trong chuỗi ghép `"a\u{600}  b"`, nên biên của chữ chính (byte 3) không phải ranh giới grapheme của chuỗi ghép. Ở mọi
    /// bề rộng, chỗ cắt là ranh giới grapheme **của chuỗi được vẽ**: chuỗi ghép khi chữ phụ còn được vẽ (không bao giờ ở byte
    /// 3); chữ chính đứng một mình khi chữ phụ bị bỏ, và khi đó hàng giữ đúng phần giữ của hàng không có chữ phụ (r7: đủ chỗ
    /// cho chữ chính thì giữ cả `"a\u{600}"`, không lùi về `a` theo khoảng hở không được vẽ).
    #[test]
    fn a_prepend_ending_the_primary_text_is_cut_on_the_drawn_string() {
        let theme = Theme::light();
        let primary = "a\u{600}";
        let (full, _) = main_text(primary, Some("b"));
        assert_eq!(
            crate::engine::text_index::is_grapheme_boundary(&full, primary.len()),
            Ok(false),
            "tiền đề: U+0600 kết cụm với dấu cách sau nó"
        );
        let e = entry(None, primary, Some("b"), None, false);
        let alone = entry(None, primary, None, None, false);
        let mut meter = Meter::new(FixedAdvanceMeasure::default());
        let mut whole_primary = false;
        for width in 0..=200 {
            let row = Rect::new(Point::new(0.0, 0.0), Size::new(width as f32, 28.0));
            let slot = meter
                .geometry(row, &e, &theme, 1.0)
                .main
                .expect("có chữ chính");
            let what = format!("rộng {width}: cắt {full:?} tại byte {}", slot.keep);
            if slot.keep > primary.len() {
                assert_eq!(
                    crate::engine::text_index::is_grapheme_boundary(&full, slot.keep),
                    Ok(true),
                    "{what}"
                );
            } else {
                assert_eq!(
                    Some(slot),
                    meter.geometry(row, &alone, &theme, 1.0).main,
                    "{what}: chữ phụ bị bỏ, như hàng không có chữ phụ"
                );
            }
            whole_primary |= slot.keep == primary.len();
        }
        assert!(whole_primary, "có bề rộng chỉ đủ cho chữ chính");
    }

    /// Vùng chữ rộng 0 (hàng hết chỗ; vùng có thể nằm ngoài hàng) không giữ grapheme nào, kể cả grapheme rộng 0 (ZWJ đứng
    /// riêng, phông thật): gốc snap xuống có thể nằm trước mép trái vùng, nên "chỗ" từ gốc tới mép phải vùng dương dù vùng
    /// rộng 0. Có và không có huy hiệu, gốc hàng lẻ, bốn scale.
    #[test]
    fn a_zero_width_zone_keeps_no_text_even_a_zero_width_grapheme() {
        let theme = Theme::light();
        let with_badge = entry(Some("abc"), "\u{200D}", None, None, false);
        let mut without_badge = with_badge.clone();
        if let ListEntry::Item { item, .. } = &mut without_badge {
            item.leading = None;
        }
        let mut meter = Meter::new(real_font());
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for tenths in 0..40 {
                for width in [0.0, 5.0, 20.0, 30.0] {
                    let row = Rect::new(
                        Point::new(tenths as f32 / 10.0, 0.0),
                        Size::new(width, 28.0),
                    );
                    for e in [&with_badge, &without_badge] {
                        let g = meter.geometry(row, e, &theme, scale);
                        for (name, slot) in [("huy hiệu", g.badge_text), ("chữ chính", g.main)]
                        {
                            if let Some(slot) = slot
                                && slot.zone.size.width <= 0.0
                            {
                                assert_eq!(
                                    slot.keep, 0,
                                    "scale {scale}, hàng {row:?}: {name} giữ chữ trong vùng rộng 0 {slot:?}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    /// Các vùng (kể cả ô icon) không giao nhau theo **pixel đã snap** ở `scale`: mỗi mép làm tròn về pixel vật lý gần nhất;
    /// hai vùng có diện tích theo pixel không chung pixel nào.
    fn assert_disjoint_in_pixels(g: &RowGeometry, scale: f32, what: &str) {
        let px = |v: f32| (v * scale).round();
        let zones: Vec<_> = all_regions(g)
            .into_iter()
            .map(|(name, r)| (name, px(r.origin.x), px(r.origin.x + r.size.width)))
            .filter(|(_, left, right)| right > left)
            .collect();
        for (i, (a, al, ar)) in zones.iter().enumerate() {
            for (b, bl, br) in &zones[i + 1..] {
                assert!(
                    !(al < br && bl < ar),
                    "{what}: vùng {a} [{al}, {ar}) giao vùng {b} [{bl}, {br}) (pixel, scale {scale}): {g:?}"
                );
            }
        }
    }

    /// Codex list-measure-r1 #2: pad 8,6, gap 0,1, icon 16 dp, scale 1: icon snap lên `[9, 25)`. Chỗ dành cho chữ cuối hàng
    /// và mép trái các vùng chữ sau icon phải tính từ mép phải **thật** của icon sau snap, không từ `8,6 + 16 + 0,1 = 24,7`
    /// (ví dụ của Codex: hàng 43,4 dp, chữ cuối hàng 10 dp bắt đầu ở 24 và giao icon 1 dp). Quét bề rộng hàng, có và không
    /// có chữ phụ; cả hàng tiêu đề nhóm.
    #[test]
    fn odd_padding_never_lets_text_zones_overlap_the_snapped_icon() {
        let mut theme = Theme::light();
        theme.spacing.sm = 8.6;
        theme.spacing.xs = 0.1;
        theme.controls.icon_size = 16.0;
        let e = entry(Some("ab"), "xyz", None, Some("ab"), false);
        let header = ListEntry::<Msg>::Header(ListHeader {
            key: Key::new("h"),
            title: "Nhóm".to_owned(),
            collapsed: false,
            on_toggle: None,
        });
        let mut meter = Meter::new(FixedAdvanceMeasure::default());
        for tenths in 300..=800 {
            let width = tenths as f32 / 10.0;
            let row = Rect::new(Point::new(0.0, 0.0), Size::new(width, 28.0));
            for entry in [&e, &header] {
                let g = meter.geometry(row, entry, &theme, 1.0);
                let icon = g.icon.expect("ô icon");
                assert_eq!(icon.origin.x, 9.0, "icon snap lên pixel 9");
                let what = format!("rộng {width}");
                for (name, zone) in regions(&g) {
                    if name != "icon" {
                        assert!(
                            zone.origin.x >= icon.origin.x + icon.size.width,
                            "{what}: vùng {name} {zone:?} bắt đầu trong icon {icon:?}"
                        );
                    }
                }
                assert_regions_are_disjoint_and_inside(row, &g, &what);
                assert_disjoint_in_pixels(&g, 1.0, &what);
            }
        }
    }

    /// Tiếng Việt NFC và NFD đo bằng phông thật: cùng bề rộng (shaper ghép dấu), đúng số đo cả chuỗi của engine (bề rộng
    /// liền chuỗi), và chỗ cắt luôn ở ranh giới grapheme.
    #[test]
    fn vietnamese_nfc_and_nfd_measure_the_same_with_a_real_font() {
        let theme = Theme::light();
        let body = theme.typography.style_for(TextRole::Body);
        let nfc = "Tiếng Việt có dấu: Nguyễn, đường, ở";
        let nfd = "Tie\u{302}\u{301}ng Vie\u{323}\u{302}t co\u{301} da\u{302}\u{301}u: Nguye\u{302}\u{303}n, đu\u{31B}o\u{31B}\u{300}ng, o\u{31B}\u{309}";
        let a = entry(None, nfc, None, None, false);
        let b = entry(None, nfd, None, None, false);
        let mut meter = Meter::new(real_font());
        let wide = Rect::new(Point::new(0.0, 0.0), Size::new(1000.0, 28.0));
        for e in [&a, &b] {
            assert_eq!(
                meter.geometry(wide, e, &theme, 1.0).main.map(|s| s.keep),
                Some(if std::ptr::eq(e, &a) {
                    nfc.len()
                } else {
                    nfd.len()
                }),
                "hàng rộng: chữ nguyên vẹn"
            );
        }
        let good = |w: Option<Measured>| match w {
            Some(Measured::Good(w)) => w,
            other => panic!("đã đo, hợp lệ: {other:?}"),
        };
        let wa = good(meter.texts.text_width(nfc, &body));
        let wb = good(meter.texts.text_width(nfd, &body));
        let whole = real_font().measure(nfc, &body).width;
        assert!(wa > 100.0, "bề rộng thật {wa}");
        assert!((wa - wb).abs() < 0.5, "NFC {wa} ≠ NFD {wb}");
        assert_eq!(wa, whole, "bề rộng liền chuỗi là số đo cả chuỗi của engine");
        assert!(
            meter.texts.stops(nfc, &body).is_none(),
            "chữ vừa: không dựng bảng vị trí con trỏ"
        );
        for width in (40..=400).step_by(7) {
            let row = Rect::new(Point::new(0.0, 0.0), Size::new(width as f32, 28.0));
            for (text, e) in [(nfc, &a), (nfd, &b)] {
                let g = meter.geometry(row, e, &theme, 1.0);
                let keep = g.main.expect("có chữ chính").keep;
                assert_eq!(
                    crate::engine::text_index::is_grapheme_boundary(text, keep),
                    Ok(true),
                    "rộng {width}: cắt {text:?} tại {keep}"
                );
            }
        }
    }

    // -----------------------------------------------------------------------------------------
    // Mô hình tham chiếu ngẫu nhiên với phông thật (U-LIST-MEASURE)
    // -----------------------------------------------------------------------------------------

    /// Mảnh chữ: Latin (cả cặp có kerning `fi`, `AV` và cặp `" A"` của `Spacey`), số, tiếng Việt NFC và NFD, emoji ghép
    /// (ZWJ, màu da, cờ), chữ rộng (CJK, toàn khổ), dấu cách.
    const PIECES: &[&str] = &[
        "abc",
        "fi",
        " A",
        "x A",
        "AV",
        "Hello",
        "WWW",
        "il1",
        " ",
        " ",
        "0123",
        "(12)",
        "42",
        "Tiếng",
        "Việt",
        "đường",
        "Nguyễn",
        "ở",
        "Vie\u{323}\u{302}t",
        "e\u{302}\u{301}",
        "a\u{306}\u{300}",
        "o\u{31B}\u{303}",
        "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}",
        "\u{1F44D}\u{1F3FD}",
        "\u{1F1FB}\u{1F1F3}",
        "漢字",
        "ｗｉｄｅ",
    ];

    /// Ký tự ghép với ký tự kề nó (Codex list-measure-r1 #1), đặt ở cuối chữ chính và đầu chữ phụ, nơi chuỗi ghép nối
    /// chúng qua khoảng hở: Prepend (U+0600..0605, U+06DD, U+070F: kết cụm với ký tự **sau** nó), ZWJ, một regional
    /// indicator lẻ (cờ VN tách đôi), dấu tổ hợp; chuỗi rỗng: không thêm gì.
    const JOINERS: &[&str] = &[
        "",
        "",
        "\u{600}",
        "\u{601}",
        "\u{602}",
        "\u{603}",
        "\u{604}",
        "\u{605}",
        "\u{6DD}",
        "\u{70F}",
        "\u{200D}",
        "\u{1F1FB}",
        "\u{1F1F3}",
        "\u{301}",
    ];

    impl Rng {
        /// Tối đa `max` mảnh ngẫu nhiên nối nhau.
        fn mixed(&mut self, max: u64) -> String {
            let n = self.below(max + 1);
            (0..n)
                .map(|_| PIECES[self.below(PIECES.len() as u64) as usize])
                .collect()
        }

        /// Một phần tử ngẫu nhiên của [`JOINERS`].
        fn joiner(&mut self) -> &'static str {
            JOINERS[self.below(JOINERS.len() as u64) as usize]
        }
    }

    /// Bề rộng **liền chuỗi** của `text` dàn một mình, đo **mới** (không qua `RowTexts` hay bộ nhớ đoạn của hàng) bằng
    /// bản đo `m` của host.
    fn fresh_width(m: &mut impl TextMeasure, text: &str, style: &TextStyle) -> f32 {
        if text.is_empty() {
            0.0
        } else {
            m.measure(text, &single_line(style)).width
        }
    }

    // Host giả cho mô hình tham chiếu (cùng mô hình với `tests/list_text_clip.rs`).

    /// Host giả có kerning theo cặp ký tự kề nhau: bảng vị trí con trỏ đọc từ bố cục **cả chuỗi** (bút sau một ký tự cộng
    /// kerning với ký tự sau nó), bề rộng liền chuỗi của chính chuỗi. `fi`: bảng `[0, 7.5, 14.5]` ở cỡ 14, `f` riêng 7.
    struct KerningHost;

    fn kerning_pens(text: &str, size: f32) -> Vec<(usize, f32)> {
        let advance = |c: char| match c {
            'A' | 'V' => 8.0,
            'W' => 10.0,
            _ => size * 0.5,
        };
        let kern = |a: char, b: char| match (a, b) {
            ('A', 'V') | ('V', 'A') => -2.0,
            ('W', 'A') | ('A', 'W') => -1.5,
            ('T', 'o') => -1.25,
            ('f', 'i') => 0.5,
            _ => 0.0,
        };
        let chars: Vec<(usize, char)> = text.char_indices().collect();
        let mut out = Vec::with_capacity(chars.len() + 1);
        let mut x = 0.0_f32;
        for (i, &(byte, c)) in chars.iter().enumerate() {
            out.push((byte, x));
            x += advance(c) + chars.get(i + 1).map_or(0.0, |&(_, next)| kern(c, next));
        }
        out.push((text.len(), x));
        out
    }

    impl TextMeasure for KerningHost {
        fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
            let w = kerning_pens(text, style.size).last().map_or(0.0, |p| p.1);
            Size::new(w, style.size * 1.25)
        }
    }

    impl CaretMetrics for KerningHost {
        fn caret_positions(&mut self, text: &str, style: &TextStyle, stops: &[usize]) -> Vec<f32> {
            let pens = kerning_pens(text, style.size);
            stops
                .iter()
                .map(|&s| pens.iter().find(|p| p.0 == s).map_or(0.0, |p| p.1))
                .collect()
        }
    }

    impl RowHost for KerningHost {
        fn caret_stops(&mut self, text: &str, style: &TextStyle) -> CaretStops {
            CaretStops::measure(self, text, style)
        }

        fn text_width(&mut self, text: &str, style: &TextStyle) -> f32 {
            self.measure(text, style).width
        }
    }

    /// Host giả chỉ có bản đo chữ: mọi ký tự 6 dp, mỗi cặp `" A"` thêm 2 dp. Bảng theo đoạn của `UiApp` cắt sau khoảng
    /// trắng nên cho `" A"` rộng 12, chuỗi liền rộng 14 (Codex list-measure-r3 #2).
    struct Spacey;

    impl TextMeasure for Spacey {
        fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
            let w = 6.0 * text.chars().count() as f32 + 2.0 * text.matches(" A").count() as f32;
            Size::new(w, style.size * 1.25)
        }
    }

    /// Kiểm một đoạn chữ của chuỗi vẽ `full`: chỗ cắt là ranh giới grapheme của `full`; phần vẽ (`drawn(k)`: bề rộng khi
    /// giữ `k` byte, đo mới) vừa `avail` và không tràn khỏi vùng và hàng; và phần giữ **dài nhất**: **mọi** ứng viên dài
    /// hơn (`longer`: mọi ranh giới được phép sau phần giữ, Codex list-measure-r4 #2; các host của mô hình này đều đơn
    /// điệu) không vừa. Gốc chữ là mép trái vùng.
    #[allow(clippy::too_many_arguments)]
    fn check_cut(
        what: &str,
        name: &str,
        row: Rect,
        full: &str,
        slot: TextSlot,
        avail: f32,
        mut drawn: impl FnMut(usize) -> f32,
        longer: Vec<usize>,
    ) {
        const EPS: f32 = 1e-3;
        assert_eq!(
            slot.origin().x,
            slot.zone.origin.x,
            "{what}: {name}: gốc chữ là mép trái vùng"
        );
        assert_eq!(
            crate::engine::text_index::is_grapheme_boundary(full, slot.keep),
            Ok(true),
            "{what}: {name} cắt {full:?} giữa một grapheme (byte {})",
            slot.keep
        );
        if slot.keep > 0 {
            let w = drawn(slot.keep);
            assert!(w <= avail + EPS, "{what}: {name} rộng {w} > chỗ {avail}");
            let end = slot.origin().x + w;
            assert!(
                end <= slot.right() + EPS,
                "{what}: {name} tràn khỏi vùng {:?} (tới {end})",
                slot.zone
            );
            assert!(
                end <= row.origin.x + row.size.width + EPS,
                "{what}: {name} tràn khỏi hàng {row:?} (tới {end})"
            );
        }
        for next in longer {
            let w = drawn(next);
            assert!(
                w > avail || w.is_nan() || avail.is_nan(),
                "{what}: {name} giữ {} byte nhưng {next} byte (rộng {w}) cũng vừa {avail}",
                slot.keep
            );
        }
    }

    /// [`check_cut`] của chữ chính + phụ trên **chuỗi được vẽ** (Codex list-measure-r7 #1), bề rộng đo mới bằng `font`
    /// (đoạn `body` và đoạn span đo riêng): chữ phụ đứng một mình khi `skip > 0` (chữ chính rỗng hay `Bad`); chữ chính
    /// đứng một mình khi `keep ≤` hết chữ chính (chữ phụ bị bỏ); chuỗi ghép khi không. Ứng viên dài hơn: ranh giới của
    /// chuỗi đứng một mình, và ranh giới của chuỗi ghép sau đầu (phần chỉ có khoảng hở không là ứng viên).
    fn check_main<R: TextMeasure>(
        (what, row): (&str, Rect),
        (primary, secondary): (&str, Option<&str>),
        (slot, avail): (TextSlot, f32),
        font: &mut R,
        (body, span): (&TextStyle, &TextStyle),
    ) {
        let (full, start) = main_text(primary, secondary);
        if slot.skip > 0 {
            let alone = &full[slot.skip..];
            let slot = TextSlot {
                keep: slot.keep - slot.skip,
                skip: 0,
                ..slot
            };
            check_cut(
                what,
                "chữ phụ đứng một mình",
                row,
                alone,
                slot,
                avail,
                |k| fresh_width(&mut *font, &alone[..k], span),
                boundaries_after(alone, slot.keep, |_| true),
            );
            return;
        }
        let drawn = |font: &mut R, k: usize| match start {
            Some(s) if k > s => {
                fresh_width(font, &full[..s], body) + fresh_width(font, &full[s..k], span)
            }
            _ => fresh_width(font, &full[..k], body),
        };
        let alone = slot.keep <= primary.len();
        let mut longer = if alone {
            boundaries_after(primary, slot.keep, |_| true)
        } else {
            Vec::new()
        };
        longer.extend(boundaries_after(&full, slot.keep, |b| {
            start.is_some_and(|s| b > s)
        }));
        check_cut(
            what,
            "chữ chính",
            row,
            if alone { primary } else { &full },
            slot,
            avail,
            |k| drawn(&mut *font, k),
            longer,
        );
    }

    /// Mọi ranh giới grapheme sau `at` của `text` mà `ok` nhận (theo `text_index` của engine, quét cả chuỗi).
    fn boundaries_after(text: &str, at: usize, ok: impl Fn(usize) -> bool) -> Vec<usize> {
        (at + 1..=text.len())
            .filter(|&b| {
                crate::engine::text_index::is_grapheme_boundary(text, b) == Ok(true) && ok(b)
            })
            .collect()
    }

    /// Mô hình tham chiếu với phông thật (và, ở hai test sau, hai host giả `KerningHost`, `Spacey`): chuỗi ngẫu nhiên
    /// (Latin, số, tiếng Việt NFC/NFD, emoji ghép, chữ rộng; ký tự ghép — Prepend, ZWJ, regional indicator lẻ, dấu tổ hợp —
    /// ở cuối chữ chính và đầu chữ phụ), bề rộng hàng và gốc hàng ngẫu nhiên (kể cả rất hẹp, kể cả lẻ), pad/gap lẻ, năm
    /// scale (1; 1,25; 1,5; 2; 3), có và không có huy hiệu. Bất biến: vùng không âm, không giao nhau (cả ô icon, cả theo pixel
    /// đã snap), nằm trong hàng; gốc chữ là mép trái vùng; mép trái và phải của vùng chữ nằm trên lưới pixel; chữ giữ lại (đo
    /// **mới**, liền chuỗi, trên chính chuỗi và kiểu chữ của phần vẽ) vừa chỗ, không tràn khỏi vùng và hàng; chỗ cắt là ranh
    /// giới grapheme **của chuỗi được vẽ** (chuỗi ghép với chữ chính) và dài nhất (ứng viên kế tiếp không vừa); chữ cuối hàng
    /// sát mép phải, không trước icon đã snap và khoảng hở, không quá `TRAILING_SHARE`, không bị chữ chính đè và nguyên vẹn
    /// khi đủ chỗ; đo lại (host mới, bộ nhớ đệm mới) cho đúng hình học cũ. Mô hình độc lập trên chính display list đã vẽ (ba
    /// host) ở `tests/list_text_clip.rs`.
    #[test]
    fn random_real_font_rows_agree_with_the_reference_model() {
        reference_model(
            0x5EED_0F11_CE5A_A5A5,
            || MeasureHost {
                measure: real_font(),
                cache: SegmentWidths::default(),
            },
            real_font(),
        );
    }

    /// Như trên với host giả `KerningHost` (bảng của cả chuỗi khác bề rộng của tiền tố đứng riêng: Codex r2 #1, r3 #1).
    #[test]
    fn random_kerning_rows_agree_with_the_reference_model() {
        reference_model(0x5EED_0F11_CE5A_B6B6, || KerningHost, KerningHost);
    }

    /// Như trên với host giả `Spacey` chỉ có bản đo chữ (bảng theo đoạn khác bề rộng liền chuỗi: Codex r3 #2).
    #[test]
    fn random_spacey_rows_agree_with_the_reference_model() {
        reference_model(
            0x5EED_0F11_CE5A_C7C7,
            || MeasureHost {
                measure: Spacey,
                cache: SegmentWidths::default(),
            },
            Spacey,
        );
    }

    /// Mô hình tham chiếu trên host `host()`; `reference`: bản đo liền chuỗi **mới** của cùng host (không qua `RowTexts`).
    fn reference_model<H: RowHost, R: TextMeasure>(
        seed: u64,
        host: impl Fn() -> H,
        mut reference: R,
    ) {
        const EPS: f32 = 1e-3;
        // Theme mặc định và các theme có pad/gap lẻ (Codex list-measure-r1 #2, r2 #2: mép sau snap khác mép chưa snap). Pad
        // 0,1 (ô icon snap có thể lệch khỏi gốc hàng lẻ dưới nửa pixel; trong app gốc hàng nằm trên lưới) được kiểm trên
        // display list ở `tests/list_text_clip.rs`.
        let themes: Vec<Theme> = [
            (8.0, 4.0),
            (8.6, 0.1),
            (7.3, 0.7),
            (5.5, 1.3),
            (9.4, 2.45),
            (8.25, 4.0),
        ]
        .into_iter()
        .map(|(pad, gap)| {
            let mut theme = Theme::light();
            theme.spacing.sm = pad;
            theme.spacing.xs = gap;
            theme
        })
        .collect();
        let (body, caption) = styles(&themes[0]);
        let span = span_style(&body, &caption);
        let mut rng = Rng(seed);
        let mut cases = Vec::new();
        for _ in 0..600 {
            let width = match rng.below(4) {
                0 => rng.below(60) as f32,
                _ => 40.0 + rng.below(400) as f32 + rng.below(10) as f32 / 10.0,
            };
            let scale = [1.0, 1.25, 1.5, 2.0, 3.0][rng.below(5) as usize];
            let theme = rng.below(themes.len() as u64) as usize;
            let row = Rect::new(
                Point::new(rng.below(20) as f32 + rng.below(4) as f32 * 0.3, 0.0),
                Size::new(width, 28.0),
            );
            let badge_text = (rng.below(3) != 0).then(|| rng.mixed(4));
            let trailing = (rng.below(4) != 0).then(|| rng.mixed(3));
            // Ký tự ghép ở cuối chữ chính và đầu chữ phụ (Codex list-measure-r1 #1).
            let primary = format!("{}{}", rng.mixed(6), rng.joiner());
            let secondary =
                (rng.below(2) == 0).then(|| format!("{}{}", rng.joiner(), rng.mixed(3)));
            let mut e = entry(
                badge_text.as_deref(),
                &primary,
                secondary.as_deref(),
                trailing.as_deref(),
                rng.below(2) == 0,
            );
            // Một phần các mục không có huy hiệu (chữ bắt đầu ngay sau phần thụt vào).
            if rng.below(4) == 0
                && let ListEntry::Item { item, .. } = &mut e
            {
                item.leading = None;
            }
            cases.push((row, scale, theme, e));
        }
        let mut meter = Meter::with_host(host());
        let font = &mut reference;
        let mut geometries = Vec::new();
        for (case, (row, scale, theme, e)) in cases.iter().enumerate() {
            let (scale, theme) = (*scale, &themes[*theme]);
            let pad = positive_or(theme.spacing.sm, 8.0);
            let gap = positive_or(theme.spacing.xs, 4.0);
            let icon = positive_or(theme.controls.icon_size, 16.0);
            let g = meter.geometry(*row, e, theme, scale);
            assert_eq!(
                g,
                meter.geometry(*row, e, theme, scale),
                "ca {case}: cùng số đo phải cho cùng hình học"
            );
            let ListEntry::Item { item, grouped } = e else {
                unreachable!("ca nào cũng là mục");
            };
            let what = format!(
                "ca {case}: hàng {row:?}, scale {scale}, pad {pad}, gap {gap}, mục {item:?}"
            );
            // Ô icon có cỡ cố định và luôn đặt ở đầu hàng (từ U-LIST; vẽ cắt theo hàng), nên chỉ kiểm nó nằm trong hàng khi
            // hàng đủ rộng như test danh nghĩa (≥ 64 dp); vùng chữ được kiểm ở mọi bề rộng. Không giao nhau (cả ô icon,
            // theo pixel đã snap): mọi bề rộng.
            let mut zones = g.clone();
            if row.size.width < 64.0 {
                zones.icon = None;
            }
            assert_regions_are_disjoint_and_inside(*row, &zones, &what);
            assert_regions_are_disjoint(&g, &what);
            assert_disjoint_in_pixels(&g, scale, &what);
            // Mép của vùng chữ nằm trên lưới pixel (Codex list-measure-r2 #2).
            let on_grid = |v: f32| ((v * scale) - (v * scale).round()).abs() < 1e-3;
            for slot in [g.badge_text, g.main, g.trailing].into_iter().flatten() {
                assert!(
                    on_grid(slot.zone.origin.x) && on_grid(slot.right()),
                    "{what}: mép vùng {:?} không nằm trên lưới pixel",
                    slot.zone
                );
            }
            let grid = Grid(scale);
            let right = grid.down(row.origin.x + row.size.width - pad);
            // Mép trái nhỏ nhất của chữ cuối hàng: sau mép phải **thật** của icon (đã snap, không nhỏ hơn mép chưa snap) và
            // khoảng hở, làm tròn lên lưới pixel; không có huy hiệu: phần thụt vào làm tròn lên.
            let indent = row.origin.x + pad + if *grouped { icon + gap } else { 0.0 };
            let content_start = if item.leading.is_some() {
                let icon_left = crate::layouts::snap_to_pixel(indent, scale);
                grid.up((icon_left + icon).max(indent + icon) + gap)
            } else {
                grid.up(indent)
            };
            // Chỗ cho chữ của một đoạn: bề rộng vùng; vùng rộng 0: không chỗ nào (kể cả cho grapheme rộng 0).
            let room = |slot: TextSlot| {
                if slot.zone.size.width > 0.0 {
                    slot.zone.size.width
                } else {
                    f32::NAN
                }
            };
            if let (Some(text), Some(slot)) = (
                item.leading.as_ref().and_then(|b| b.text.as_ref()),
                g.badge_text,
            ) {
                // Chỗ dành cho huy hiệu theo mô hình mép (độc lập với vùng đã lưu): tới hết cả chuỗi + khoảng hở, kẹp
                // ở mép trái chữ cuối hàng − khoảng hở. Không giữ gì: vùng rộng 0 và chữ chính bắt đầu ở `content_start`
                // (Codex list-measure-r5 #1); giữ: chữ chính bắt đầu sau cả chuỗi + khoảng hở.
                let full = fresh_width(&mut *font, text, &caption);
                let content_right = g
                    .trailing
                    .map_or(right, |t| grid.down(t.zone.origin.x - gap));
                let end = grid.up(content_start + full + gap);
                let fitted = TextSlot::new(*row, content_start, end.min(content_right), 0.0);
                let main_left = if slot.keep == 0 {
                    assert_eq!(slot.zone.size.width, 0.0, "{what}: huy hiệu rỗng có vùng");
                    content_start
                } else {
                    assert_eq!(slot.zone, fitted.zone, "{what}: vùng huy hiệu");
                    end
                };
                if let Some(main) = g.main {
                    assert_eq!(main.zone.origin.x, main_left, "{what}: mép trái chữ chính");
                }
                check_cut(
                    &what,
                    "huy hiệu",
                    *row,
                    text,
                    slot,
                    room(fitted),
                    |k| fresh_width(&mut *font, &text[..k], &caption),
                    boundaries_after(text, slot.keep, |_| true),
                );
            }
            if let Some(slot) = g.main {
                // Chuỗi được vẽ (Codex list-measure-r7 #1): [`check_main`].
                check_main(
                    (&what, *row),
                    (&item.primary, item.secondary.as_deref()),
                    (slot, room(slot)),
                    &mut *font,
                    (&body, &span),
                );
            }
            match (
                item.trailing.as_deref().filter(|t| !t.is_empty()),
                g.trailing,
            ) {
                (Some(text), Some(slot)) => {
                    let full = fresh_width(&mut *font, text, &caption);
                    let cap = full
                        .min(row.size.width * TRAILING_SHARE)
                        .min((right - content_start).max(0.0));
                    check_cut(
                        &what,
                        "chữ cuối hàng",
                        *row,
                        text,
                        slot,
                        cap,
                        |k| fresh_width(&mut *font, &text[..k], &caption),
                        boundaries_after(text, slot.keep, |_| true),
                    );
                    assert!(
                        (slot.right() - right).abs() < EPS,
                        "{what}: chữ cuối hàng không sát mép phải {right}: {slot:?}"
                    );
                    assert!(
                        slot.zone.origin.x >= content_start - EPS,
                        "{what}: chữ cuối hàng bắt đầu trước {content_start} (icon và khoảng hở): {slot:?}"
                    );
                    // Mép trái làm tròn xuống lưới pixel: vùng rộng hơn phần chữ dưới một pixel vật lý.
                    assert!(
                        slot.zone.size.width <= row.size.width * TRAILING_SHARE + 1.0 / scale + EPS,
                        "{what}: chữ cuối hàng quá {TRAILING_SHARE} hàng: {slot:?}"
                    );
                    if full <= row.size.width * TRAILING_SHARE && full <= right - content_start {
                        assert_eq!(
                            slot.keep,
                            text.len(),
                            "{what}: đủ chỗ mà chữ cuối hàng bị cắt"
                        );
                    }
                    for (name, other) in [("chữ chính", g.main), ("huy hiệu", g.badge_text)] {
                        if let Some(other) = other
                            && other.keep > 0
                        {
                            assert!(
                                other.right() <= slot.zone.origin.x + EPS,
                                "{what}: {name} {other:?} đè chữ cuối hàng {slot:?}"
                            );
                        }
                    }
                }
                (Some(text), None) => {
                    // Không đủ chỗ: không tiền tố nào (mọi ranh giới) của chữ cuối hàng vừa phần dành cho nó.
                    let full = fresh_width(&mut *font, text, &caption);
                    let cap = full
                        .min(row.size.width * TRAILING_SHARE)
                        .min((right - content_start).max(0.0));
                    for b in boundaries_after(text, 0, |_| true) {
                        let w = fresh_width(&mut *font, &text[..b], &caption);
                        assert!(
                            w > cap || w <= 0.0,
                            "{what}: chữ cuối hàng vừa {cap} dp mà không được vẽ ({b} byte rộng {w})"
                        );
                    }
                }
                (None, slot) => assert!(slot.is_none(), "{what}: chữ cuối hàng thừa"),
            }
            geometries.push(g);
        }
        // Đo lại từ đầu (phông mới, bộ nhớ đệm mới): cùng phông + cỡ + scale cho cùng số, nên cùng hình học.
        for (case, ((row, scale, theme, e), before)) in cases.iter().zip(&geometries).enumerate() {
            let theme = &themes[*theme];
            assert_eq!(
                &Meter::with_host(host()).geometry(*row, e, theme, *scale),
                before,
                "ca {case}: đo lại cho hình học khác"
            );
        }
    }

    /// Codex list-measure-r5 #2 (hợp đồng PM, phương án A) trên hình học, host `KerningHost` (đơn điệu): hàng ngẫu nhiên
    /// dưới clip ngẫu nhiên của tổ tiên (cắt bên phải bất kỳ đâu, kể cả trước gốc chữ; mép trái đôi khi sau gốc chữ).
    /// Vị trí các vùng **không** phụ thuộc clip; mỗi đoạn giữ đúng tiền tố dài nhất (ranh giới grapheme) vừa clip hiệu lực
    /// (vùng ∩ clip, đo mới, [`check_cut`]), nên clip không cắt giữa grapheme nào; clip bắt đầu sau gốc chữ hay hẹp hơn
    /// mọi tiền tố: đoạn đó không giữ gì.
    #[test]
    fn random_ancestor_clips_never_cut_a_kept_grapheme() {
        let theme = Theme::light();
        let (body, caption) = styles(&theme);
        let span = span_style(&body, &caption);
        let mut rng = Rng(0xC11B_5EED_0000_0005);
        let mut meter = Meter::with_host(KerningHost);
        let mut font = KerningHost;
        let (mut narrowed, mut dropped_left) = (0, 0);
        for case in 0..1500 {
            let width = 60.0 + rng.below(340) as f32;
            let row = Rect::new(
                Point::new(rng.below(20) as f32, 0.0),
                Size::new(width, 28.0),
            );
            let left = row.origin.x - 4.0 + rng.below(48) as f32;
            let right = row.origin.x + rng.below(width as u64 + 20) as f32;
            let clip = Rect::new(
                Point::new(left, -50.0),
                Size::new((right - left).max(0.0), 200.0),
            );
            let (badge_text, primary, secondary, trailing) =
                (rng.mixed(3), rng.mixed(6), rng.mixed(3), rng.mixed(2));
            let e = entry(
                Some(badge_text.as_str()),
                &primary,
                Some(secondary.as_str()),
                Some(trailing.as_str()),
                rng.below(2) == 0,
            );
            let free = meter.geometry(row, &e, &theme, 1.0);
            let g = meter.geometry_in((row, Some(clip)), &e, &theme, 1.0);
            let what = format!("ca {case}: hàng {row:?}, clip {clip:?}: {g:?}");
            let zones = |g: &RowGeometry| {
                [g.badge_text, g.main, g.trailing].map(|s| s.map(|s| (s.zone, s.top)))
            };
            assert_eq!(
                zones(&g),
                zones(&free),
                "{what}: vị trí không phụ thuộc clip"
            );
            assert_eq!(g.icon, free.icon, "{what}: icon");
            // Chỗ trong clip hiệu lực: từ gốc chữ tới mép phải vùng ∩ clip; clip bắt đầu sau gốc chữ: không chỗ nào.
            let room = |slot: TextSlot| {
                let l = slot.zone.origin.x;
                let r = slot.right().min(clip.origin.x + clip.size.width);
                if clip.origin.x <= l && r - l > 0.0 {
                    r - l
                } else {
                    f32::NAN
                }
            };
            // Huy hiệu, chữ cuối hàng: tiền tố dài nhất của phần giữ khi không có clip (ứng viên dài hơn nó đã không vừa
            // vùng, nên không vừa clip hiệu lực hẹp hơn).
            for (name, slot, free_slot, text) in [
                ("huy hiệu", g.badge_text, free.badge_text, &badge_text),
                ("chữ cuối hàng", g.trailing, free.trailing, &trailing),
            ] {
                let (Some(slot), Some(free_slot)) = (slot, free_slot) else {
                    continue;
                };
                narrowed += usize::from(slot.keep < free_slot.keep);
                dropped_left +=
                    usize::from(clip.origin.x > slot.zone.origin.x && free_slot.keep > 0);
                check_cut(
                    &what,
                    name,
                    row,
                    text,
                    slot,
                    room(slot),
                    |k| fresh_width(&mut font, &text[..k], &caption),
                    boundaries_after(text, slot.keep, |b| b <= free_slot.keep),
                );
            }
            if let (Some(slot), Some(free_slot)) = (g.main, free.main) {
                narrowed += usize::from(slot.keep < free_slot.keep);
                check_main(
                    (&what, row),
                    (&primary, Some(&secondary)),
                    (slot, room(slot)),
                    &mut font,
                    (&body, &span),
                );
            }
        }
        assert!(
            narrowed > 300 && dropped_left > 30,
            "đủ ca: clip cắt bớt {narrowed}, clip bắt đầu sau gốc chữ {dropped_left}"
        );
    }

    /// Host `H` mà bề rộng liền chuỗi của mọi chuỗi có `§` là `bad` (bảng vị trí con trỏ: của `H`, chỉ đề xuất).
    struct Poisoned<H> {
        host: H,
        bad: f32,
    }

    impl<H: RowHost> RowHost for Poisoned<H> {
        fn caret_stops(&mut self, text: &str, style: &TextStyle) -> CaretStops {
            self.host.caret_stops(text, style)
        }

        fn text_width(&mut self, text: &str, style: &TextStyle) -> f32 {
            if text.contains('§') {
                self.bad
            } else {
                self.host.text_width(text, style)
            }
        }
    }

    /// Cả chuỗi huy hiệu `"XY"` đo hỏng (NaN) nhưng tiền tố `"X"` đo được (đo giả 0,5 em). Bảng trạng thái (Codex
    /// list-measure-r6 #1): số đo **của đoạn** huy hiệu là số đo cả chuỗi, `Bad`, nên huy hiệu bị bỏ (không dùng tiền tố
    /// đo được: không nhánh nào "cắt" một đoạn `Bad`) và không dành chỗ: chữ chính bắt đầu ở `content_start` như hàng
    /// không có chữ huy hiệu. Hàng 140 dp, icon `[8, 24]`, `content_start` 28. (Trước r6: huy hiệu giữ `"X"` và chữ chính
    /// bắt đầu ở 38.)
    #[test]
    fn a_badge_whose_whole_width_is_bad_is_dropped_even_when_a_prefix_measures() {
        struct WholeBad;

        impl RowHost for WholeBad {
            fn caret_stops(&mut self, text: &str, style: &TextStyle) -> CaretStops {
                CaretStops::measure(
                    &mut MeasureCaret(FixedAdvanceMeasure::default()),
                    text,
                    style,
                )
            }

            fn text_width(&mut self, text: &str, style: &TextStyle) -> f32 {
                if text == "XY" {
                    f32::NAN
                } else {
                    nominal_width(text, &single_line(style))
                }
            }
        }

        let theme = Theme::light();
        let e = entry(Some("XY"), "a", None, None, false);
        let row = Rect::new(Point::new(0.0, 0.0), Size::new(140.0, 28.0));
        let g = Meter::with_host(WholeBad).geometry(row, &e, &theme, 1.0);
        let badge = g.badge_text.expect("chữ huy hiệu");
        let main = g.main.expect("chữ chính");
        assert_eq!(badge.keep, 0, "huy hiệu bị bỏ: {badge:?}");
        assert_eq!(
            (badge.zone.origin.x, badge.right()),
            (28.0, 28.0),
            "không dành chỗ: {badge:?}"
        );
        // `entry(None, …)`: huy hiệu chỉ có icon.
        let icon_only = entry(None, "a", None, None, false);
        let want = Meter::with_host(WholeBad).geometry(row, &icon_only, &theme, 1.0);
        assert_eq!(
            (main.zone.origin.x, main.keep),
            (28.0, 1),
            "chữ chính ngay sau icon: {main:?}"
        );
        assert_eq!(Some(main), want.main, "như hàng chỉ có icon");
    }

    /// Codex list-measure-r5 #1, mô hình ngẫu nhiên của bất biến PM: số đo không hợp lệ (NaN, ±vô cực, âm) của **một**
    /// đoạn chữ (huy hiệu, chữ chính + phụ, riêng chữ phụ, chữ cuối hàng; mọi tiền tố của nó cũng hỏng: bắt đầu bằng
    /// `§`) chỉ làm đoạn đó bị bỏ: các vùng và phần giữ khác **đúng bằng** hình học của cùng mục bỏ hẳn đoạn đó. Hai host
    /// (`KerningHost`, phông thật), bề rộng hàng (kể cả rất hẹp) và scale ngẫu nhiên.
    #[test]
    fn random_rows_with_one_bad_run_keep_every_other_run_in_place() {
        const BAD: [f32; 5] = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0, -1e9];
        fn run<H: RowHost>(seed: u64, host: impl Fn(f32) -> H) {
            let theme = Theme::light();
            let mut rng = Rng(seed);
            for case in 0..400 {
                let width = match rng.below(4) {
                    0 => rng.below(80) as f32,
                    _ => 60.0 + rng.below(340) as f32 + rng.below(10) as f32 / 10.0,
                };
                let scale = [1.0, 1.25, 1.5, 2.0, 3.0][rng.below(5) as usize];
                let row = Rect::new(
                    Point::new(rng.below(20) as f32, 0.0),
                    Size::new(width, 28.0),
                );
                let bad = BAD[rng.below(BAD.len() as u64) as usize];
                let part = rng.below(4);
                let badge_text = format!("x{}", rng.mixed(3));
                let primary = format!("a{}", rng.mixed(5));
                let secondary = format!("b{}", rng.mixed(3));
                let trailing = format!("({})", rng.mixed(2));
                let grouped = rng.below(2) == 0;
                let poison = |s: &str, yes: bool| if yes { format!("§{s}") } else { s.to_owned() };
                let poisoned = entry(
                    Some(poison(&badge_text, part == 0).as_str()),
                    &poison(&primary, part == 1),
                    Some(poison(&secondary, (1..=2).contains(&part)).as_str()),
                    Some(poison(&trailing, part == 3).as_str()),
                    grouped,
                );
                let without = match part {
                    0 => entry(None, &primary, Some(&secondary), Some(&trailing), grouped),
                    1 => entry(Some(&badge_text), "", None, Some(&trailing), grouped),
                    2 => entry(Some(&badge_text), &primary, None, Some(&trailing), grouped),
                    _ => entry(Some(&badge_text), &primary, Some(&secondary), None, grouped),
                };
                let mut meter = Meter::with_host(host(bad));
                let g = meter.geometry(row, &poisoned, &theme, scale);
                let want = meter.geometry(row, &without, &theme, scale);
                let what = format!(
                    "ca {case}: phần {part} đo {bad}, hàng {row:?}, scale {scale}: {g:?} / {want:?}"
                );
                assert_eq!(g.icon, want.icon, "{what}: icon");
                match part {
                    0 => {
                        assert_eq!(
                            g.badge_text.map(|s| s.keep),
                            Some(0),
                            "{what}: huy hiệu bị bỏ"
                        );
                        assert_eq!((g.main, g.trailing), (want.main, want.trailing), "{what}");
                    }
                    1 => {
                        assert_eq!(g.main.map(|s| s.keep), Some(0), "{what}: chữ chính bị bỏ");
                        assert_eq!(
                            (g.badge_text, g.trailing),
                            (want.badge_text, want.trailing),
                            "{what}"
                        );
                    }
                    2 => assert_eq!(
                        (g.badge_text, g.main, g.trailing),
                        (want.badge_text, want.main, want.trailing),
                        "{what}: chữ phụ bị bỏ, chữ chính như khi không có chữ phụ"
                    ),
                    _ => {
                        assert_eq!(g.trailing, None, "{what}: chữ cuối hàng bị bỏ");
                        assert_eq!(
                            (g.badge_text, g.main),
                            (want.badge_text, want.main),
                            "{what}"
                        );
                    }
                }
            }
        }
        run(0xBAD0_5EED_0000_0001, |bad| Poisoned {
            host: KerningHost,
            bad,
        });
        run(0xBAD0_5EED_0000_0002, |bad| Poisoned {
            host: MeasureHost {
                measure: real_font(),
                cache: SegmentWidths::default(),
            },
            bad,
        });
    }

    // -----------------------------------------------------------------------------------------
    // Mô hình tiêm lỗi (Codex list-measure-r6 #1): bảng trạng thái của `changes/U-LIST-MEASURE.md`
    // -----------------------------------------------------------------------------------------

    /// Bảng chữ của từng đoạn, rời nhau: mỗi chuỗi mà hình học đo thuộc đúng một đoạn (theo ký tự đầu của nó).
    const FAULT_BADGE: &str = "KLMNO";
    const FAULT_PRIMARY: &str = "abcde";
    const FAULT_SECONDARY: &str = "pqrst";
    const FAULT_TRAILING: &str = "56789";
    const FAULT_TITLE: &str = "UVWXY";

    /// Bề rộng (em) của một ký tự trong phông giả của mô hình (dấu cách 0,29 em; chữ 0,37–0,77 em).
    fn fault_em(c: char) -> f32 {
        if c == ' ' {
            0.29
        } else {
            0.37 + (u32::from(c) * 37 % 41) as f32 / 100.0
        }
    }

    /// Bề rộng của `text` theo phông giả ở cỡ `size`: cộng từng ký tự, nên bề rộng tiền tố đơn điệu.
    fn fault_width(text: &str, size: f32) -> f32 {
        text.chars().map(|c| fault_em(c) * size).sum()
    }

    /// Các chuỗi đo hỏng của một hàng: mọi chuỗi trong `whole`, và một tập con ngẫu nhiên (băm với `salt`, cố định) của
    /// mọi chuỗi khác thuộc các bảng chữ trong `alphas` (theo ký tự ASCII đầu tiên của chuỗi: ký tự nối, Prepend, dấu tổ
    /// hợp, emoji ở đầu chuỗi không thuộc bảng chữ nào; chuỗi không có ký tự ASCII nào chỉ hỏng nếu nằm trong `whole`).
    /// Host trả `value` (NaN, ±vô cực, âm) cho chúng.
    #[derive(Debug, Default, Clone)]
    struct Faults {
        whole: Vec<String>,
        alphas: Vec<&'static str>,
        salt: u64,
        value: f32,
    }

    impl Faults {
        fn is_bad(&self, text: &str) -> bool {
            if self.whole.iter().any(|w| w == text) {
                return true;
            }
            let Some(first) = text.chars().find(char::is_ascii_alphanumeric) else {
                return false;
            };
            // FNV-1a của chuỗi, trộn `salt`: chọn tập con tất định.
            let hash = text
                .bytes()
                .fold(0xCBF2_9CE4_8422_2325 ^ self.salt, |h, b| {
                    (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01B3)
                });
            self.alphas.iter().any(|a| a.contains(first)) && (hash >> 7) & 1 == 1
        }
    }

    /// Bản đo của phông giả (bảng vị trí con trỏ: chỉ đề xuất).
    struct FaultFont;

    impl TextMeasure for FaultFont {
        fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
            Size::new(fault_width(text, style.size), style.size * 1.25)
        }
    }

    /// Host của mô hình: phông giả, trừ các chuỗi `faults` đo hỏng.
    struct FaultHost(Faults);

    impl RowHost for FaultHost {
        fn caret_stops(&mut self, text: &str, style: &TextStyle) -> CaretStops {
            CaretStops::measure(&mut MeasureCaret(FaultFont), text, style)
        }

        fn text_width(&mut self, text: &str, style: &TextStyle) -> f32 {
            if self.0.is_bad(text) {
                self.0.value
            } else {
                fault_width(text, style.size)
            }
        }
    }

    /// Một đoạn đã vẽ: mép trái vùng, bề rộng vùng, tung độ gốc chữ, chuỗi vẽ.
    type Drawn = (f32, f32, f32, String);

    /// Oracle **độc lập** (không gọi mã hình học của crate; ranh giới grapheme theo `text_index` của engine): bảng trạng
    /// thái của `changes/U-LIST-MEASURE.md`, mục "Bảng trạng thái", viết lại trực tiếp cho phông giả (bề rộng tiền tố đơn
    /// điệu, nên "cắt" là tiền tố dài nhất vừa trong các ranh giới grapheme của **chuỗi được vẽ**). Mỗi đoạn có **một** số
    /// đo của chính nó (Bad: đoạn bị bỏ, không chiếm chỗ, không khoảng hở); các mép chỉ đọc bề rộng đã giữ của các đoạn
    /// đứng trước theo thứ tự quyết định `chữ cuối hàng → huy hiệu → chữ chính → chữ phụ`.
    struct Oracle<'a> {
        scale: f32,
        pad: f32,
        gap: f32,
        icon: f32,
        body: f32,
        caption: f32,
        faults: &'a Faults,
    }

    impl Oracle<'_> {
        fn round(&self, v: f32) -> f32 {
            let r = (v * self.scale).round() / self.scale;
            if r.is_finite() { r } else { v }
        }

        fn down(&self, v: f32) -> f32 {
            let r = self.round(v);
            if r > v {
                ((v * self.scale).floor() / self.scale).min(v)
            } else {
                r
            }
        }

        fn up(&self, v: f32) -> f32 {
            let r = self.round(v);
            if r < v {
                ((v * self.scale).ceil() / self.scale).max(v)
            } else {
                r
            }
        }

        /// Tung độ gốc chữ cỡ `size` (căn giữa một dòng) trong `row`.
        fn top(&self, row: Rect, size: f32) -> f32 {
            let line = size.min(MAX_FONT_DP) * LINE_HEIGHT_FACTOR;
            self.round(row.origin.y + (row.size.height - line) / 2.0)
        }

        /// Chỗ cho chữ của vùng rộng `width` bắt đầu ở `left`, trong clip `clip` của tổ tiên: NaN nếu không còn chỗ hay
        /// clip bắt đầu sau gốc chữ.
        fn room(left: f32, width: f32, clip: Option<Rect>) -> f32 {
            let room = match clip {
                None => width,
                Some(c) if c.origin.x > left => f32::NAN,
                Some(c) => (left + width).min(c.origin.x + c.size.width) - left,
            };
            if room > 0.0 { room } else { f32::NAN }
        }

        /// Tiền tố dài nhất của `text`, cắt ở một ranh giới grapheme của chính `text`, vừa `avail` và bề rộng của nó;
        /// `avail` NaN: (0, 0).
        fn longest(text: &str, size: f32, avail: f32) -> (usize, f32) {
            (1..=text.len())
                .filter(|&k| crate::engine::text_index::is_grapheme_boundary(text, k) == Ok(true))
                .map(|k| (k, fault_width(&text[..k], size)))
                .rfind(|&(_, w)| w <= avail)
                .unwrap_or((0, 0.0))
        }

        /// Một đoạn đứng một mình: Bad (hay rỗng): 0; vừa: cả chuỗi; quá rộng: tiền tố dài nhất vừa.
        fn fit(&self, text: &str, size: f32, avail: f32) -> usize {
            if text.is_empty() || self.faults.is_bad(text) {
                0
            } else if fault_width(text, size) <= avail {
                text.len()
            } else {
                Self::longest(text, size, avail).0
            }
        }

        fn drawn(left: f32, width: f32, top: f32, text: &str) -> Option<Drawn> {
            (!text.is_empty()).then(|| (left, width, top, text.to_owned()))
        }

        /// (icon, huy hiệu hay tiêu đề, chữ chính, chữ cuối hàng) đã vẽ của `entry` trong `row` dưới clip `clip`.
        fn row(
            &self,
            row: Rect,
            clip: Option<Rect>,
            entry: &ListEntry<Msg>,
        ) -> (Option<Rect>, [Option<Drawn>; 3]) {
            let icon_at = |x: f32| {
                Rect::new(
                    Point::new(self.round(x), self.top_icon(row)),
                    Size::new(self.icon, self.icon),
                )
            };
            let after_icon =
                |x: f32| self.up((self.round(x) + self.icon).max(x + self.icon) + self.gap);
            let right = self.down(row.origin.x + row.size.width - self.pad);
            match entry {
                ListEntry::Cells(_)
                | ListEntry::Menu(_)
                | ListEntry::Separator(_)
                | ListEntry::Content(_) => {
                    unreachable!("mô hình chỉ sinh hàng danh sách")
                }
                ListEntry::Header(header) => {
                    let x = row.origin.x + self.pad;
                    let left = after_icon(x);
                    let width = (right - left).max(0.0);
                    let title = &header.title;
                    let keep = self.fit(title, self.caption, Self::room(left, width, clip));
                    let top = self.top(row, self.caption);
                    (
                        Some(icon_at(x)),
                        [None, Self::drawn(left, width, top, &title[..keep]), None],
                    )
                }
                ListEntry::Item { item, grouped } => {
                    let indent =
                        row.origin.x + self.pad + if *grouped { self.icon + self.gap } else { 0.0 };
                    let start = if item.leading.is_some() {
                        after_icon(indent)
                    } else {
                        self.up(indent)
                    };
                    let caption_top = self.top(row, self.caption);
                    // 1. Chữ cuối hàng: chỗ của nó chỉ phụ thuộc hàng.
                    let mut content_right = right;
                    let mut trailing = None;
                    if let Some(t) = item
                        .trailing
                        .as_deref()
                        .filter(|t| !t.is_empty() && !self.faults.is_bad(t))
                    {
                        let full = fault_width(t, self.caption);
                        let cap = full
                            .min(row.size.width * TRAILING_SHARE)
                            .min((right - start).max(0.0));
                        let (keep, drawn) = if full <= cap {
                            (t.len(), full)
                        } else {
                            Self::longest(t, self.caption, cap)
                        };
                        if keep > 0 && drawn > 0.0 {
                            let left = self.down(right - drawn).max(start);
                            let width = (right - left).max(0.0);
                            let avail = if width > 0.0 { width } else { f32::NAN };
                            let keep = if drawn <= avail {
                                keep
                            } else {
                                self.fit(&t[..keep], self.caption, avail)
                            };
                            if keep > 0 {
                                content_right = self.down(left - self.gap);
                                let within = Self::room(left, width, clip);
                                let keep = if within.is_nan() || within < avail {
                                    self.fit(&t[..keep], self.caption, within)
                                } else {
                                    keep
                                };
                                trailing = Self::drawn(left, width, caption_top, &t[..keep]);
                            }
                        }
                    }
                    // 2. Huy hiệu: chỉ đọc mép phải do chữ cuối hàng để lại.
                    let mut main_left = start;
                    let mut badge = None;
                    let mut icon = None;
                    if let Some(b) = &item.leading {
                        icon = Some(icon_at(indent));
                        if let Some(text) = b
                            .text
                            .as_deref()
                            .filter(|t| !t.is_empty() && !self.faults.is_bad(t))
                        {
                            let full = fault_width(text, self.caption);
                            let end = self.up(start + full + self.gap).min(content_right);
                            let width = (end - start).max(0.0);
                            let avail = if width > 0.0 { width } else { f32::NAN };
                            let keep = if full <= avail {
                                text.len()
                            } else {
                                Self::longest(text, self.caption, avail).0
                            };
                            if keep > 0 {
                                main_left = self.up(start + full + self.gap);
                                let width = (main_left.min(content_right) - start).max(0.0);
                                let avail = if width > 0.0 { width } else { f32::NAN };
                                let within = Self::room(start, width, clip);
                                let keep = if within.is_nan() || within < avail {
                                    self.fit(&text[..keep], self.caption, within)
                                } else {
                                    keep
                                };
                                badge = Self::drawn(start, width, caption_top, &text[..keep]);
                            }
                        }
                    }
                    // 3. Chữ chính, rồi chữ phụ: chỉ đọc `main_left` (huy hiệu) và `content_right` (chữ cuối hàng).
                    let mut main = None;
                    if !item.primary.is_empty() || item.secondary.is_some() {
                        let width = (content_right - main_left).max(0.0);
                        let avail = Self::room(main_left, width, clip);
                        let primary = item.primary.as_str();
                        // Chữ chính đứng một mình (không chữ phụ, hay chữ phụ bị bỏ): cắt trên chính nó.
                        let alone = || primary[..self.fit(primary, self.body, avail)].to_owned();
                        // Chữ phụ Bad: như không có chữ phụ (số đo của chính nó, xét trước chữ chính).
                        let text = match item
                            .secondary
                            .as_deref()
                            .filter(|s| !s.is_empty() && !self.faults.is_bad(s))
                        {
                            None => alone(),
                            Some(secondary) => {
                                let head = format!("{primary}{SECONDARY_GAP}");
                                if self.faults.is_bad(primary) && !primary.is_empty() {
                                    let k = self.fit(secondary, self.caption, avail);
                                    secondary[..k].to_owned()
                                } else if primary.is_empty() || self.faults.is_bad(&head) {
                                    // Chữ chính rỗng hay Bad: bỏ nó và khoảng hở; chữ phụ đứng một mình từ mép trái.
                                    // Chữ phụ không giữ gì: bị bỏ, chữ chính đứng một mình (thứ tự ưu tiên, r8 #1).
                                    let k = self.fit(secondary, self.caption, avail);
                                    if k > 0 {
                                        secondary[..k].to_owned()
                                    } else {
                                        alone()
                                    }
                                } else {
                                    let h = fault_width(&head, self.body);
                                    let k = if h <= avail {
                                        self.fit(secondary, self.caption, avail - h)
                                    } else {
                                        0
                                    };
                                    if k > 0 {
                                        format!("{head}{}", &secondary[..k])
                                    } else {
                                        // Chữ phụ không vừa: chữ chính đứng một mình, không khoảng hở.
                                        alone()
                                    }
                                }
                            }
                        };
                        main = Self::drawn(main_left, width, self.top(row, self.body), &text);
                    }
                    (icon, [badge, main, trailing])
                }
            }
        }

        fn top_icon(&self, row: Rect) -> f32 {
            self.round(row.origin.y + (row.size.height - self.icon) / 2.0)
        }
    }

    /// Các đoạn đã vẽ theo hình học `g` của `entry` (chuỗi lấy qua [`kept`], đúng như `paint_entry`).
    fn drawn_runs(g: &RowGeometry, entry: &ListEntry<Msg>) -> [Option<Drawn>; 3] {
        let run = |slot: Option<TextSlot>, text: &str| {
            let slot = slot?;
            kept(text, slot).map(|s| {
                (
                    slot.zone.origin.x,
                    slot.zone.size.width,
                    slot.top,
                    s.to_owned(),
                )
            })
        };
        match entry {
            ListEntry::Cells(_)
            | ListEntry::Menu(_)
            | ListEntry::Separator(_)
            | ListEntry::Content(_) => {
                unreachable!("mô hình chỉ sinh hàng danh sách")
            }
            ListEntry::Header(header) => [None, run(g.main, &header.title), None],
            ListEntry::Item { item, .. } => {
                let (full, _) = main_text(&item.primary, item.secondary.as_deref());
                let badge = item
                    .leading
                    .as_ref()
                    .and_then(|b| b.text.as_deref())
                    .unwrap_or("");
                [
                    run(g.badge_text, badge),
                    run(g.main, &full),
                    run(g.trailing, item.trailing.as_deref().unwrap_or("")),
                ]
            }
        }
    }

    /// Một đoạn chữ của hàng mà mô hình tiêm lỗi có thể làm hỏng.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    enum Part {
        Title,
        Badge,
        Primary,
        Secondary,
        Trailing,
    }

    /// `entry` bỏ hẳn đoạn `part`: tiêu đề và chữ chính rỗng; chữ huy hiệu, chữ phụ, chữ cuối hàng `None`.
    fn without(entry: &ListEntry<Msg>, part: Part) -> ListEntry<Msg> {
        let mut entry = entry.clone();
        match (&mut entry, part) {
            (ListEntry::Header(header), Part::Title) => header.title.clear(),
            (ListEntry::Item { item, .. }, Part::Badge) => {
                if let Some(badge) = &mut item.leading {
                    badge.text = None;
                }
            }
            (ListEntry::Item { item, .. }, Part::Primary) => item.primary.clear(),
            (ListEntry::Item { item, .. }, Part::Secondary) => item.secondary = None,
            (ListEntry::Item { item, .. }, Part::Trailing) => item.trailing = None,
            (_, part) => unreachable!("{part:?} không thuộc hàng này"),
        }
        entry
    }

    /// Các đoạn **Bad** của `entry` với `faults`, mỗi đoạn theo số đo của chính nó (bảng trạng thái): tiêu đề, huy hiệu,
    /// chữ phụ, chữ cuối hàng: cả chuỗi; chữ chính (không rỗng): đầu `chính + khoảng hở` khi chữ phụ không rỗng, Good và
    /// được vẽ, cả chữ chính khi không (r8 #1: chữ phụ bị bỏ thì chữ chính được đo lại một mình). Đầu Bad thì chữ phụ
    /// được vẽ đúng khi nó đứng một mình giữ được grapheme nào đó: `secondary_alone()` (hàng bỏ chữ chính, theo
    /// [`Oracle`], có vẽ chữ phụ). Trong mô hình này chữ chính Bad luôn kèm đầu Bad.
    fn bad_parts(
        entry: &ListEntry<Msg>,
        faults: &Faults,
        secondary_alone: impl FnOnce() -> bool,
    ) -> Vec<Part> {
        let bad = |t: Option<&str>| t.is_some_and(|t| !t.is_empty() && faults.is_bad(t));
        match entry {
            ListEntry::Cells(_)
            | ListEntry::Menu(_)
            | ListEntry::Separator(_)
            | ListEntry::Content(_) => {
                unreachable!("mô hình chỉ sinh hàng danh sách")
            }
            ListEntry::Header(header) => [(Part::Title, bad(Some(&header.title)))].to_vec(),
            ListEntry::Item { item, .. } => {
                let secondary = item.secondary.as_deref().filter(|s| !s.is_empty());
                let primary = bad(Some(&item.primary))
                    || match secondary {
                        Some(s) if !faults.is_bad(s) => {
                            !item.primary.is_empty()
                                && faults.is_bad(&format!("{}{SECONDARY_GAP}", item.primary))
                                && (faults.is_bad(&item.primary) || secondary_alone())
                        }
                        _ => bad(Some(&item.primary)),
                    };
                [
                    (
                        Part::Badge,
                        bad(item.leading.as_ref().and_then(|b| b.text.as_deref())),
                    ),
                    (Part::Primary, primary),
                    (Part::Secondary, bad(secondary)),
                    (Part::Trailing, bad(item.trailing.as_deref())),
                ]
                .to_vec()
            }
        }
        .into_iter()
        .filter_map(|(part, yes)| yes.then_some(part))
        .collect()
    }

    /// Display list của **một** hàng như `UiApp` vẽ nó: hình học tính với `host` (nguồn có host, như [`measure_rows`]),
    /// rồi [`paint_entry`] vẽ đúng hình học đó, hàng dưới clip `clip` của tổ tiên.
    fn paint_row(
        host: &mut dyn RowHost,
        (row, clip): (Rect, Option<Rect>),
        entry: &ListEntry<Msg>,
        theme: &Theme,
        scale: f32,
    ) -> crate::engine::display_list::DisplayList {
        let mut texts = RowTexts::default();
        texts.begin(0, scale);
        texts.prepare_row((0, row, clip, None), entry, (theme, scale), host);
        texts.finish();
        let mut node = crate::layouts::LayoutNode::new(crate::id::WidgetId::root(), ENTRY_TAG, row);
        node.clip = clip;
        let style = crate::components::StyleProps::default();
        let ctx = NodeCtx {
            node: &node,
            style: &style,
            padding: crate::layouts::Insets::ZERO,
            hovered: false,
            pressed: false,
            backdrop: crate::components::SurfaceRole::Surface,
            outer_clip: None,
        };
        let mut painter = Painter::new(theme, scale);
        paint_entry(&mut painter, &ctx, entry, (Some(&texts), 0));
        painter.finish().expect("display list hợp lệ")
    }

    /// Codex list-measure-r7 #1 (ca của Codex): chữ chính kết thúc bằng U+0600 (Prepend: kết cụm với dấu cách đầu của
    /// khoảng hở trong chuỗi ghép), chữ phụ `"b"` đo hỏng (NaN, ±vô cực, âm), hàng đủ rộng. Display list (nội dung, vị trí,
    /// clip) đúng bằng display list của hàng **bỏ hẳn** chữ phụ, nơi chữ chính `"a\u{600}"` được vẽ nguyên (trước r7: cắt trên
    /// chuỗi ghép, chỉ còn `"a"`).
    #[test]
    fn a_bad_secondary_draws_the_row_exactly_as_without_it() {
        struct OnlyB(f32);
        impl RowHost for OnlyB {
            fn caret_stops(&mut self, text: &str, style: &TextStyle) -> CaretStops {
                CaretStops::measure(
                    &mut MeasureCaret(FixedAdvanceMeasure::default()),
                    text,
                    style,
                )
            }

            fn text_width(&mut self, text: &str, style: &TextStyle) -> f32 {
                if text == "b" {
                    self.0
                } else {
                    nominal_width(text, &single_line(style))
                }
            }
        }
        let theme = Theme::light();
        let primary = "a\u{600}";
        let with = entry(Some("x"), primary, Some("b"), Some("(1)"), false);
        let alone = entry(Some("x"), primary, None, Some("(1)"), false);
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0, -1e-7] {
            for width in [120.0, 200.0, 400.0] {
                let row = Rect::new(Point::new(0.0, 0.0), Size::new(width, 28.0));
                let want = paint_row(&mut OnlyB(bad), (row, None), &alone, &theme, 1.0);
                assert!(
                    texts_with_clips(&want)
                        .iter()
                        .any(|(_, t)| t.text == primary),
                    "tiền đề: hàng không chữ phụ rộng {width} vẽ nguyên chữ chính: {want:?}"
                );
                assert_eq!(
                    paint_row(&mut OnlyB(bad), (row, None), &with, &theme, 1.0),
                    want,
                    "chữ phụ đo {bad}, hàng rộng {width}"
                );
            }
        }
    }

    /// Codex list-measure-r8 #1 (ca của Codex): còn 7 dp cho chữ chính, `"a"` rộng 6 dp, đầu `"a" + khoảng hở` đo NaN,
    /// chữ phụ `"b"` rộng 10 dp. Đầu `Bad` nên chữ phụ đứng một mình, không giữ được grapheme nào (10 > 7) nên bị bỏ; theo
    /// thứ tự ưu tiên của bảng trạng thái, chữ chính được đo lại một mình (6 ≤ 7) và vẽ nguyên: display list (nội dung, vị
    /// trí, clip) đúng bằng display list của hàng không có chữ phụ. (Trước r8: cả hai đoạn biến mất.)
    #[test]
    fn a_bad_head_with_a_secondary_that_keeps_nothing_draws_the_primary_alone() {
        struct Codex;
        impl RowHost for Codex {
            fn caret_stops(&mut self, text: &str, style: &TextStyle) -> CaretStops {
                CaretStops::measure(
                    &mut MeasureCaret(FixedAdvanceMeasure::default()),
                    text,
                    style,
                )
            }

            fn text_width(&mut self, text: &str, style: &TextStyle) -> f32 {
                match text {
                    "a" => 6.0,
                    "b" => 10.0,
                    _ if text.strip_prefix('a') == Some(SECONDARY_GAP) => f32::NAN,
                    _ => nominal_width(text, &single_line(style)),
                }
            }
        }
        let theme = Theme::light();
        // Huy hiệu chỉ có icon: chữ chính từ `content_start` 28; hàng 43 dp: `right` 35, còn đúng 7 dp.
        let with = entry(None, "a", Some("b"), None, false);
        let alone = entry(None, "a", None, None, false);
        let row = Rect::new(Point::new(0.0, 0.0), Size::new(43.0, 28.0));
        let main = Meter::with_host(Codex)
            .geometry(row, &with, &theme, 1.0)
            .main
            .expect("vùng chữ chính");
        assert_eq!(
            (main.zone.origin.x, main.avail()),
            (28.0, 7.0),
            "tiền đề: còn 7 dp: {main:?}"
        );
        assert_eq!(
            (main.skip, main.keep),
            (0, 1),
            "chữ chính `a` đứng một mình: {main:?}"
        );
        let want = paint_row(&mut Codex, (row, None), &alone, &theme, 1.0);
        assert!(
            texts_with_clips(&want).iter().any(|(_, t)| t.text == "a"),
            "tiền đề: hàng không chữ phụ vẽ `a`: {want:?}"
        );
        assert_eq!(
            paint_row(&mut Codex, (row, None), &with, &theme, 1.0),
            want,
            "đầu NaN, chữ phụ không vừa: như hàng không có chữ phụ"
        );
    }

    /// Hai số đo chính Bad và chữ phụ quá rộng chỉ xếp chữ phụ một lần.
    #[test]
    fn bad_head_and_primary_cut_secondary_once() {
        struct Counting {
            cuts: usize,
        }
        impl RowMeasure for Counting {
            fn with_stops<R>(
                &mut self,
                text: &str,
                style: &TextStyle,
                f: impl FnOnce(&CaretStops) -> R,
            ) -> R {
                self.cuts += 1;
                Reading(None).with_stops(text, style, f)
            }
            fn run_width(&mut self, text: &str, style: &TextStyle) -> Measured {
                if text == "a" {
                    Measured::Bad
                } else {
                    Measured::Good(nominal_width(text, style))
                }
            }
            fn head_width(&mut self, _: &str, _: &TextStyle) -> Measured {
                Measured::Bad
            }
        }
        let theme = Theme::light();
        let (body, caption) = styles(&theme);
        let mut m = Counting { cuts: 0 };
        let start = 1 + SECONDARY_GAP.len();
        assert_eq!(
            main_keep(&mut m, "a", Some("xyz"), (&body, &caption), 0.0),
            (start, start)
        );
        assert_eq!(m.cuts, 1, "chữ phụ chỉ được xếp và cắt một lần");
    }

    /// Chữ phụ bị bỏ sau đầu Good: chữ chính đo một mình Bad thì xếp lại chữ phụ một mình.
    #[test]
    fn a_good_head_with_a_bad_primary_draws_like_no_primary() {
        let theme = Theme::light();
        let (body, caption) = styles(&theme);
        let primary = "a";
        let secondary = "p";
        let head = format!("{primary}{SECONDARY_GAP}");
        let faults = Faults {
            whole: vec![primary.to_owned()],
            value: f32::NAN,
            ..Faults::default()
        };
        let head_width = fault_width(&head, body.size);
        let secondary_width = fault_width(secondary, caption.size);
        assert!(faults.is_bad(primary) && !faults.is_bad(&head));
        assert!(!faults.is_bad(secondary));
        let with = entry(None, primary, Some(secondary), None, false);
        let alone = without(&with, Part::Primary);
        // Bất biến chỉ áp dụng ở các mức chỗ khiến chữ phụ bị bỏ sau khi xét đầu.
        // PM xác nhận room = head + secondary là ngoại lệ có chủ ý: đầu Good và chữ phụ
        // còn vừa thì không đo chữ chính riêng, để giữ ngân sách đo; không so sánh trường hợp đó.
        let rooms = [head_width.ceil(), secondary_width.ceil()];
        assert!(rooms[0] >= head_width && rooms[0] - head_width < secondary_width);
        assert!(rooms[1] < head_width && rooms[1] >= secondary_width);
        let oracle = Oracle {
            scale: 1.0,
            pad: theme.spacing.sm,
            gap: theme.spacing.xs,
            icon: theme.controls.icon_size,
            body: body.size,
            caption: caption.size,
            faults: &faults,
        };
        for (i, room) in rooms.into_iter().enumerate() {
            let row = Rect::new(Point::new(0.0, 0.0), Size::new(36.0 + room, 28.0));
            let geometry =
                Meter::with_host(FaultHost(faults.clone())).geometry(row, &with, &theme, 1.0);
            assert_eq!(geometry.main.expect("vùng chữ chính").avail(), room);
            let want = paint_row(
                &mut FaultHost(faults.clone()),
                (row, None),
                &alone,
                &theme,
                1.0,
            );
            assert!(
                texts_with_clips(&want)
                    .iter()
                    .any(|(_, t)| t.text == secondary),
                "tiền đề chữ phụ đứng một mình, ca {i}"
            );
            assert_eq!(drawn_runs(&geometry, &with), oracle.row(row, None, &with).1);
            assert_eq!(
                paint_row(
                    &mut FaultHost(faults.clone()),
                    (row, None),
                    &with,
                    &theme,
                    1.0
                ),
                want,
                "cả chữ chính Bad, đầu Good, ca {i}"
            );
        }
    }

    /// Codex list-measure-r6 #1, r7 #1, bất biến PM **bằng mô hình**: host giả trả số đo hỏng (NaN, ±vô cực, âm) cho một
    /// tập con ngẫu nhiên các chuỗi (theo chuỗi): mỗi đoạn (huy hiệu, chữ chính, chữ phụ, chữ cuối hàng, tiêu đề nhóm) có
    /// thể Bad (chuỗi cả đoạn và một tập con ngẫu nhiên các tiền tố của nó), và riêng chữ chính có ca **chỉ** đầu `chính +
    /// khoảng hở` Bad (phản ví dụ của Codex r6). Bề rộng hàng (kể cả rất hẹp), gốc hàng, scale, clip của tổ tiên ngẫu nhiên;
    /// từ r7, chữ chính và chữ phụ có ký tự nối ở **đầu và cuối** (Prepend, ZWJ, dấu tổ hợp, emoji ghép, regional indicator
    /// lẻ) và chữ chính có thể rỗng. Hai bất biến, ở **mọi** hàng (6.000 hàng, hạt cố định):
    ///
    /// - mọi đoạn **vẽ ra** (vùng, gốc, chuỗi) đúng bằng [`Oracle`] (viết lại từ bảng trạng thái; r8: chữ phụ bị bỏ vì
    ///   bất kỳ lý do nào, kể cả không giữ gì khi đứng một mình sau đầu Bad, thì chữ chính Good được đo lại một mình);
    /// - (r7) display list của hàng (qua [`paint_entry`]: nội dung, vị trí, clip, span) đúng bằng display list của cùng hàng
    ///   **bỏ hẳn** từng đoạn Bad ([`without`]), và của hàng bỏ mọi đoạn Bad.
    #[test]
    fn random_faulty_hosts_draw_every_good_run_as_if_the_bad_runs_were_absent() {
        const BAD: [f32; 6] = [
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            -1.0,
            -1e-7,
            -1e9,
        ];
        /// Ký tự gắn ở đầu, cuối chữ chính và chữ phụ (Codex list-measure-r7 #1): bốn ký tự Prepend (kết cụm với ký tự
        /// **sau** nó, kể cả dấu cách của khoảng hở), ZWJ, dấu tổ hợp, emoji ghép (ZWJ, cờ), regional indicator lẻ.
        const JOINS: [&str; 9] = [
            "\u{600}",
            "\u{6DD}",
            "\u{70F}",
            "\u{110BD}",
            "\u{200D}",
            "\u{301}",
            "\u{1F469}\u{200D}\u{1F4BB}",
            "\u{1F1FB}\u{1F1F3}",
            "\u{1F1FB}",
        ];
        fn word(rng: &mut Rng, alpha: &str, max: u64) -> String {
            let chars: Vec<char> = alpha.chars().collect();
            (0..rng.below(max + 1))
                .map(|_| chars[rng.below(chars.len() as u64) as usize])
                .collect()
        }
        /// Từ của bảng chữ `alpha`, mỗi đầu có ký tự của [`JOINS`] với xác suất 1/2 (chỉ khi từ không rỗng: mọi chuỗi đo
        /// hỏng có một ký tự của bảng chữ của đoạn mình, nên không là chuỗi mà đoạn khác đo).
        fn decorated(rng: &mut Rng, alpha: &str, max: u64) -> String {
            let join = |rng: &mut Rng| {
                if rng.below(2) == 0 {
                    JOINS[rng.below(JOINS.len() as u64) as usize]
                } else {
                    ""
                }
            };
            let front = join(rng);
            let core = word(rng, alpha, max);
            let back = join(rng);
            if core.is_empty() {
                core
            } else {
                format!("{front}{core}{back}")
            }
        }
        /// Đoạn `text` (bảng chữ `alpha`) Bad với xác suất 1/3: cả chuỗi và một tập con ngẫu nhiên các tiền tố.
        fn bad_run(rng: &mut Rng, faults: &mut Faults, text: &str, alpha: &'static str) -> bool {
            let bad = rng.below(3) == 0;
            if bad {
                faults.whole.push(text.to_owned());
                faults.alphas.push(alpha);
            }
            bad
        }
        let theme = Theme::light();
        let (body, caption) = styles(&theme);
        let mut rng = Rng(0xFA17_5EED_0000_0007);
        // Số ca theo tình huống (đủ để mỗi nhánh của bảng được chạy).
        let mut seen = std::collections::BTreeMap::<String, usize>::new();
        let mut count =
            |name: &str, yes: bool| *seen.entry(name.to_owned()).or_default() += usize::from(yes);
        for case in 0..6000 {
            let scale = [1.0, 1.25, 1.5, 2.0, 3.0][rng.below(5) as usize];
            let width = match rng.below(4) {
                0 => rng.below(90) as f32,
                _ => 60.0 + rng.below(340) as f32 + rng.below(10) as f32 / 10.0,
            };
            let row = Rect::new(
                Point::new(rng.below(20) as f32, rng.below(4) as f32 * 28.0),
                Size::new(width, 28.0),
            );
            let clip = (rng.below(3) == 0).then(|| {
                let left = row.origin.x - 4.0 + rng.below(40) as f32;
                let right = row.origin.x + rng.below(width as u64 + 20) as f32;
                Rect::new(
                    Point::new(left, -50.0),
                    Size::new((right - left).max(0.0), 400.0),
                )
            });
            let mut faults = Faults {
                salt: rng.next(),
                value: BAD[rng.below(BAD.len() as u64) as usize],
                ..Faults::default()
            };
            let entry = if rng.below(8) == 0 {
                let title = word(&mut rng, FAULT_TITLE, 8);
                count(
                    "tiêu đề Bad",
                    bad_run(&mut rng, &mut faults, &title, FAULT_TITLE),
                );
                ListEntry::Header(ListHeader {
                    key: Key::from("s"),
                    title,
                    collapsed: rng.below(2) == 0,
                    on_toggle: None,
                })
            } else {
                let primary = decorated(&mut rng, FAULT_PRIMARY, 8);
                let mut item = ListItem::new("k", primary.clone(), Msg::Select("k"));
                match rng.below(3) {
                    0 => {}
                    1 => item = item.leading(badge(None)),
                    _ => {
                        let text = word(&mut rng, FAULT_BADGE, 4);
                        count(
                            "huy hiệu Bad",
                            bad_run(&mut rng, &mut faults, &text, FAULT_BADGE),
                        );
                        item = item.leading(badge(Some(&text)));
                    }
                }
                let secondary =
                    (rng.below(3) != 0).then(|| decorated(&mut rng, FAULT_SECONDARY, 6));
                if let Some(s) = &secondary {
                    count(
                        "chữ phụ Bad",
                        bad_run(&mut rng, &mut faults, s, FAULT_SECONDARY),
                    );
                    item = item.secondary(s.as_str());
                }
                let head = format!("{primary}{SECONDARY_GAP}");
                match rng.below(6) {
                    0 | 1 => {
                        faults.whole.extend([primary.clone(), head]);
                        faults.alphas.push(FAULT_PRIMARY);
                        count("chữ chính Bad", true);
                    }
                    2 | 3 => {
                        faults.whole.push(head);
                        count("chỉ đầu chữ chính Bad", true);
                    }
                    _ => {}
                }
                if rng.below(3) != 0 {
                    let t = word(&mut rng, FAULT_TRAILING, 4);
                    count(
                        "chữ cuối hàng Bad",
                        bad_run(&mut rng, &mut faults, &t, FAULT_TRAILING),
                    );
                    item = item.trailing(t);
                }
                ListEntry::Item {
                    item,
                    grouped: rng.below(2) == 0,
                }
            };
            let oracle = Oracle {
                scale,
                pad: theme.spacing.sm,
                gap: theme.spacing.xs,
                icon: theme.controls.icon_size,
                body: body.size,
                caption: caption.size,
                faults: &faults,
            };
            let (want_icon, want) = oracle.row(row, clip, &entry);
            let parts = bad_parts(&entry, &faults, || {
                oracle.row(row, clip, &without(&entry, Part::Primary)).1[1].is_some()
            });
            // Đếm các tình huống mà một đoạn Good vẫn được vẽ cạnh một đoạn Bad.
            if let ListEntry::Item { item, .. } = &entry {
                let primary = item.primary.as_str();
                let has = |part| parts.contains(&part);
                let secondary = item.secondary.as_deref().filter(|s| !s.is_empty());
                let prepend_end = primary.ends_with(['\u{600}', '\u{6DD}', '\u{70F}', '\u{110BD}']);
                for (name, yes) in [
                    (
                        "chữ phụ vẽ khi chữ chính Bad",
                        has(Part::Primary) && secondary.is_some() && want[1].is_some(),
                    ),
                    (
                        "chữ chính vẽ khi huy hiệu Bad",
                        has(Part::Badge) && want[1].is_some(),
                    ),
                    (
                        "chữ chính vẽ khi chữ cuối hàng Bad",
                        has(Part::Trailing) && want[1].is_some(),
                    ),
                    (
                        "chữ chính vẽ khi chữ phụ Bad",
                        has(Part::Secondary) && want[1].is_some(),
                    ),
                    (
                        "huy hiệu vẽ khi chữ chính Bad",
                        has(Part::Primary) && want[0].is_some(),
                    ),
                    (
                        "chữ cuối hàng vẽ khi đoạn khác Bad",
                        (has(Part::Badge) || has(Part::Secondary)) && want[2].is_some(),
                    ),
                    (
                        "chữ chính kết thúc bằng Prepend vẽ nguyên khi chữ phụ Bad",
                        prepend_end
                            && has(Part::Secondary)
                            && want[1].as_ref().is_some_and(|d| d.3 == primary),
                    ),
                    (
                        "chữ chính vẽ khi chỉ đầu Bad và chữ phụ Bad",
                        has(Part::Secondary)
                            && faults.is_bad(&format!("{primary}{SECONDARY_GAP}"))
                            && want[1].is_some(),
                    ),
                    (
                        "chữ chính vẽ một mình khi đầu Bad và chữ phụ không giữ gì",
                        !primary.is_empty()
                            && secondary.is_some_and(|s| !faults.is_bad(s))
                            && faults.is_bad(&format!("{primary}{SECONDARY_GAP}"))
                            && !has(Part::Primary)
                            && want[1].is_some(),
                    ),
                    (
                        "chữ phụ vẽ khi chữ chính rỗng",
                        primary.is_empty() && want[1].is_some(),
                    ),
                    (
                        "chữ phụ bắt đầu bằng ký tự nối được vẽ",
                        secondary
                            .is_some_and(|s| !s.starts_with(|c: char| c.is_ascii_alphanumeric()))
                            && want[1]
                                .as_ref()
                                .is_some_and(|d| d.3.len() > primary.len() + SECONDARY_GAP.len()),
                    ),
                ] {
                    count(name, yes);
                }
            }
            let g = Meter::with_host(FaultHost(faults.clone())).geometry_in(
                (row, clip),
                &entry,
                &theme,
                scale,
            );
            let got = drawn_runs(&g, &entry);
            assert_eq!(
                (g.icon, &got),
                (want_icon, &want),
                "ca {case}: hàng {row:?}, clip {clip:?}, scale {scale}, {entry:?}: {g:?}"
            );
            // Bất biến r7: display list của hàng = display list của hàng bỏ hẳn từng đoạn Bad, và mọi đoạn Bad.
            let paint = |e: &ListEntry<Msg>| {
                paint_row(
                    &mut FaultHost(faults.clone()),
                    (row, clip),
                    e,
                    &theme,
                    scale,
                )
            };
            let drawn = paint(&entry);
            let mut all = entry.clone();
            for &part in &parts {
                assert_eq!(
                    drawn,
                    paint(&without(&entry, part)),
                    "ca {case}: đoạn {part:?} Bad (mọi đoạn Bad: {parts:?}), hàng {row:?}, clip {clip:?}, scale {scale}, \
                     {entry:?}"
                );
                count(&format!("display list như khi bỏ {part:?}"), true);
                all = without(&all, part);
            }
            assert_eq!(
                drawn,
                paint(&all),
                "ca {case}: bỏ mọi đoạn Bad {parts:?}, hàng {row:?}, clip {clip:?}, scale {scale}, {entry:?}"
            );
        }
        // Tình huống hiếm: ca hồi quy r7 (cần cả bốn điều kiện cùng lúc) ít nhất 30 ca; ca r8 (chỗ hẹp, như clip của tổ
        // tiên, mà grapheme đầu của chữ phụ không vừa còn của chữ chính vừa; 6 ca với hạt này, ca xác định
        // `a_bad_head_with_a_secondary_that_keeps_nothing_draws_the_primary_alone` giữ nhánh này) ít nhất 1 ca; các tình
        // huống khác: hơn 100.
        for (name, n) in &seen {
            let min = match name.as_str() {
                "chữ chính kết thúc bằng Prepend vẽ nguyên khi chữ phụ Bad" => 30,
                "chữ chính vẽ một mình khi đầu Bad và chữ phụ không giữ gì" => {
                    1
                }
                _ => 101,
            };
            assert!(*n >= min, "đủ ca \"{name}\": {n} < {min} ({seen:?})");
        }
    }

    // -----------------------------------------------------------------------------------------
    // `cut`: bảng lệch xa và host không đơn điệu (Codex list-measure-r4 #1, #2)
    // -----------------------------------------------------------------------------------------

    /// Phần giữ của `text` trong `avail` dp qua đường của `UiApp` (`fit_plain`, nguồn có host, bộ nhớ mới), và số bề rộng
    /// liền chuỗi đã phải đo.
    fn fit_on(host: &mut dyn RowHost, text: &str, avail: f32) -> ((usize, f32), u64) {
        let mut texts = RowTexts::default();
        texts.begin(0, 1.0);
        let style = TextStyle::new(12.0);
        let out = fit_plain(
            &mut Measuring {
                texts: &mut texts,
                host,
            },
            text,
            &style,
            avail,
        );
        (out, texts.widths)
    }

    /// Ngân sách số lần đo bề rộng của một đoạn chữ `n` grapheme mà [`cut`] phải cắt, tính độc lập: một lần đo cả chuỗi,
    /// [`CUT_MEASURES`] lần ở pha cục bộ, `⌈log2(n + 1)⌉` lần tìm nhị phân.
    fn cut_budget(n: usize) -> u64 {
        (1 + CUT_MEASURES) as u64 + ((n + 1) as f64).log2().ceil() as u64
    }

    /// Chi phí của ca thường ([`CUT_MEASURES`]): bảng đúng (đo giả 0,5 em, cỡ 12: 6 dp mỗi ký tự), nên pha cục bộ chốt
    /// ngay: một lần đo cả chuỗi, một lần xác nhận ứng viên, một lần thấy grapheme kế không vừa: **đúng 3** bề rộng, không
    /// rơi sang tìm nhị phân (pha cục bộ không tiến thì vẫn ra đúng chỗ cắt nhờ tìm nhị phân, nhưng tốn hơn: đột biến M14).
    #[test]
    fn a_cut_confirmed_by_an_exact_table_costs_three_widths() {
        for (text, avail, keep) in [
            ("abcdefghijklmnop", 26.0, 4),
            ("abcdefghijklmnop", 61.0, 10),
            ("đường dài", 13.0, 2),
        ] {
            let mut host = MeasureHost {
                measure: FixedAdvanceMeasure::default(),
                cache: SegmentWidths::default(),
            };
            let ((got, _), widths) = fit_on(&mut host, text, avail);
            let want = text.char_indices().nth(keep).map_or(text.len(), |(i, _)| i);
            assert_eq!((got, widths), (want, 3), "{text:?} trong {avail} dp");
        }
    }

    /// Codex list-measure-r4 #1, đúng phản ví dụ: host `Spacey` (bảng theo đoạn 6 dp/ký tự, chuỗi liền thêm 2 dp mỗi cặp
    /// `" A"`), `" A"` × 100 trong 420 dp. Bảng đề xuất byte 70; byte 60 (30 cặp) rộng đúng 420; tám ứng viên 70..63 đều
    /// vượt, nên pha cục bộ hết lượt khi đang lùi. Phải giữ byte 60, không bỏ trắng. Cùng vậy với 1.000 cặp (420 dp, và
    /// 4.200 dp: bảng đề xuất byte 700, đúng là 600), trong ngân sách số lần đo.
    #[test]
    fn a_long_text_whose_table_drifts_far_keeps_the_longest_prefix_that_fits() {
        let style = TextStyle::new(12.0);
        for (pairs, avail, want) in [(100, 420.0, 60), (1000, 420.0, 60), (1000, 4200.0, 600)] {
            let text = " A".repeat(pairs);
            let mut host = MeasureHost {
                measure: Spacey,
                cache: SegmentWidths::default(),
            };
            let candidate = host.caret_stops(&text, &style).fit(avail).0;
            assert!(
                candidate >= want + CUT_MEASURES,
                "{pairs} cặp, {avail} dp: bảng đề xuất byte {candidate}, cách chỗ đúng {want} quá ngân sách cục bộ"
            );
            let ((keep, drawn), measured) = fit_on(&mut host, &text, avail);
            assert_eq!(
                (keep, drawn),
                (want, avail),
                "{pairs} cặp trong {avail} dp: giữ {want} byte"
            );
            assert!(
                measured <= cut_budget(2 * pairs),
                "{pairs} cặp: {measured} lần đo > ngân sách {}",
                cut_budget(2 * pairs)
            );
        }
    }

    /// Host giả có kịch bản cho chuỗi ASCII (mỗi byte một grapheme): bề rộng liền chuỗi của tiền tố dài `k` byte là
    /// `widths[k]`, bảng vị trí con trỏ là `table` (theo byte). Ghi độ dài mọi tiền tố được đo bề rộng.
    struct ScriptHost {
        widths: Vec<f32>,
        table: Vec<f32>,
        measured: Vec<usize>,
    }

    impl CaretMetrics for ScriptHost {
        fn caret_positions(&mut self, _: &str, _: &TextStyle, stops: &[usize]) -> Vec<f32> {
            stops.iter().map(|&s| self.table[s]).collect()
        }
    }

    impl RowHost for ScriptHost {
        fn caret_stops(&mut self, text: &str, style: &TextStyle) -> CaretStops {
            CaretStops::measure(self, text, style)
        }

        fn text_width(&mut self, text: &str, _: &TextStyle) -> f32 {
            self.measured.push(text.len());
            self.widths[text.len()]
        }
    }

    /// Codex list-measure-r4 #2, đúng phản ví dụ: bảng `[0, 6, 8, 16]` cho `ABC`, vùng 7 dp, bề rộng đo riêng `A`, `AB`,
    /// `ABC` là 8, 6, 16 (không đơn điệu). Bảng đề xuất `A`, `A` vượt; `AB` vừa và phải được giữ (không dừng ở tiền tố kế
    /// tiếp của phần rỗng).
    #[test]
    fn a_prefix_that_fits_after_a_wider_one_is_still_found() {
        let mut host = ScriptHost {
            widths: vec![0.0, 8.0, 6.0, 16.0],
            table: vec![0.0, 6.0, 8.0, 16.0],
            measured: Vec::new(),
        };
        let (got, _) = fit_on(&mut host, "ABC", 7.0);
        assert_eq!(got, (2, 6.0), "giữ `AB`; đã đo {:?}", host.measured);
    }

    /// Mô hình của bảo đảm của [`cut`] (qua `fit_plain`) trên host có kịch bản ngẫu nhiên, chuỗi 1..1.600 grapheme, bảng
    /// lệch (nhân 0,5..2 và nhiễu) so với bề rộng liền chuỗi:
    ///
    /// - mọi host: phần giữ vừa (bề rộng trả về là số đo của nó); là cực đại cục bộ (hết chuỗi, hay tiền tố dài hơn một
    ///   grapheme **đã được đo** và vượt); dài nhất trong các tiền tố đã đo mà vừa (không bỏ trắng khi có tiền tố đã đo
    ///   vừa); số lần đo không quá ngân sách ([`cut_budget`]);
    /// - host đơn điệu (bề rộng tiền tố không giảm): phần giữ là tiền tố **dài nhất** vừa, duyệt hết mọi ranh giới.
    #[test]
    fn cut_keeps_a_confirmed_prefix_within_its_budget_on_scripted_hosts() {
        let mut rng = Rng(0x0C07_5C21_9700_0004);
        let (mut monotone_cases, mut wobbly_cases, mut fallback) = (0, 0, 0);
        for case in 0..3000 {
            let len = match rng.below(4) {
                0 => 1 + rng.below(4) as usize,
                1 | 2 => 1 + rng.below(40) as usize,
                _ => 100 + rng.below(1500) as usize,
            };
            let text: String = (0..len)
                .map(|_| char::from(b'a' + rng.below(26) as u8))
                .collect();
            let monotone = rng.below(2) == 0;
            let mut widths = vec![0.0_f32];
            for _ in 0..len {
                let last = widths[widths.len() - 1];
                let step = if monotone {
                    rng.below(13) as f32
                } else {
                    rng.below(21) as f32 - 8.0
                };
                widths.push((last + step).max(0.0));
            }
            let factor = [0.5, 0.8, 1.0, 1.25, 2.0][rng.below(5) as usize];
            let table: Vec<f32> = widths
                .iter()
                .map(|w| w * factor + rng.below(9) as f32 - 4.0)
                .collect();
            let avail = rng.below((widths[len] * 1.2) as u64 + 2) as f32;
            let mut host = ScriptHost {
                widths: widths.clone(),
                table,
                measured: Vec::new(),
            };
            let ((keep, drawn), measured) = fit_on(&mut host, &text, avail);
            let what = format!("ca {case}: {len} grapheme, đơn điệu {monotone}, {avail} dp");
            let fits = |k: usize| widths[k] <= avail;
            assert!(keep <= len && fits(keep), "{what}: giữ {keep} không vừa");
            assert_eq!(drawn, widths[keep], "{what}: bề rộng phần vẽ");
            assert!(
                keep == len || (host.measured.contains(&(keep + 1)) && !fits(keep + 1)),
                "{what}: giữ {keep} nhưng tiền tố {} chưa đo hay vừa",
                keep + 1
            );
            let best = host.measured.iter().copied().filter(|&k| fits(k)).max();
            assert_eq!(
                keep,
                best.unwrap_or(0),
                "{what}: không phải tiền tố dài nhất đã đo mà vừa"
            );
            assert!(
                measured <= cut_budget(len),
                "{what}: {measured} lần đo > ngân sách {}",
                cut_budget(len)
            );
            if monotone {
                let longest = (0..=len).rev().find(|&k| fits(k)).unwrap_or(0);
                assert_eq!(keep, longest, "{what}: không phải tiền tố dài nhất vừa");
                monotone_cases += 1;
            } else {
                wobbly_cases += 1;
            }
            fallback += usize::from(measured > (1 + CUT_MEASURES) as u64);
        }
        assert!(
            monotone_cases > 1000 && wobbly_cases > 1000 && fallback > 50,
            "đủ ca: đơn điệu {monotone_cases}, không đơn điệu {wobbly_cases}, quá pha cục bộ {fallback}"
        );
    }

    // -----------------------------------------------------------------------------------------
    // Bộ nhớ đệm số đo trong `UiApp`: hàng không đổi không được đo lại
    // -----------------------------------------------------------------------------------------

    #[derive(Debug, Clone, PartialEq)]
    enum RowMsg {
        Pick,
        Set(usize, String),
    }

    /// 1.000 hàng trong một `ScrollView` cao 200 dp (chỉ vài hàng thấy được).
    struct Rows {
        trailing: Vec<String>,
    }

    impl crate::runtime::Ui for Rows {
        type Msg = RowMsg;

        fn update(&mut self, msg: RowMsg) {
            if let RowMsg::Set(i, text) = msg {
                self.trailing[i] = text;
            }
        }

        fn view(&self) -> Element<RowMsg> {
            let items = self
                .trailing
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    ListItem::new(
                        format!("r{i}"),
                        format!("phiên {i}: Tiếng Việt"),
                        RowMsg::Pick,
                    )
                    .secondary("phụ")
                    .trailing(t.as_str())
                })
                .collect();
            Element::scroll_view(vec![Element::list(ListView::flat(items)).with_key("list")])
                .with_key("sv")
                .width(Length::Fixed(240.0))
                .height(Length::Fixed(200.0))
        }
    }

    fn measured(h: &crate::testing::Harness<Rows>) -> u64 {
        h.ui_app().row_texts().measured()
    }

    /// Đếm tất định (`RowTexts::measured`): khung đầu đo đúng chuỗi của các hàng thấy được; khung vẽ lại, di chuột, dựng
    /// lại cây mà hàng không đổi: 0 lần đo mới; đổi chữ của một hàng: đúng một lần; thế hệ chữ đổi: đo lại.
    #[test]
    fn unchanged_rows_are_never_measured_again() {
        let rows = Rows {
            trailing: (0..1000).map(|i| format!("({i})")).collect(),
        };
        let mut h = crate::testing::Harness::builder(rows, Size::new(300.0, 240.0))
            .measure(real_font())
            .start();
        h.render();
        let first = measured(&h);
        // Chỉ hàng thấy được (vài hàng của 1.000). Mỗi hàng (chữ vừa, không cắt) đo 3 chuỗi: đầu `chính + khoảng hở`
        // (một đoạn `body` của primitive), chữ phụ, chữ cuối hàng; chữ phụ chung mọi hàng.
        let shown = h
            .layout()
            .nodes()
            .iter()
            .filter(|n| n.tag == ENTRY_TAG && visible(n))
            .count() as u64;
        assert!((5..=12).contains(&shown), "hàng thấy được: {shown}");
        assert_eq!(first, 2 * shown + 1, "chỉ đo chuỗi của hàng thấy được");
        for _ in 0..5 {
            h.render();
        }
        h.hover(Point::new(50.0, 40.0));
        h.render();
        assert_eq!(measured(&h), first, "hàng không đổi: không đo lại");
        // Dựng lại cây (thông điệp tới app) với một hàng ngoài khung đổi chữ: vẫn không đo.
        h.post([RowMsg::Set(900, "(khác)".to_owned())]);
        h.render();
        assert_eq!(measured(&h), first, "hàng ngoài khung không được đo");
        // Một hàng thấy được đổi chữ cuối hàng: đúng một lần đo mới.
        h.post([RowMsg::Set(1, "(mới)".to_owned())]);
        h.render();
        assert_eq!(measured(&h), first + 1, "chỉ chuỗi mới được đo");
        h.render();
        assert_eq!(measured(&h), first + 1);
    }

    /// Codex list-measure-r5 #3: lượt đo không duyệt cây mà lấy thẳng các hàng thấy được do chỉ mục ghi (dựng lại cùng
    /// layout ở mỗi lần cuộn hay dựng lại). Sau mỗi lần cuộn (và một lần dựng lại), **mọi** hàng mà `paint` vẽ
    /// (`visible`) đều có hình học đã tính cho đúng `rect` và clip của nó (không rơi về số đo danh nghĩa), và chỉ chúng.
    #[test]
    fn every_painted_row_has_prepared_geometry_after_scrolling() {
        let rows = Rows {
            trailing: (0..1000).map(|i| format!("({i})")).collect(),
        };
        let mut h = crate::testing::Harness::builder(rows, Size::new(300.0, 240.0))
            .measure(real_font())
            .start();
        let mut firsts = Vec::new();
        for step in 0..12 {
            h.render();
            let texts = h.ui_app().row_texts();
            let mut painted = Vec::new();
            for (i, n) in h.layout().nodes().iter().enumerate() {
                if n.tag == ENTRY_TAG {
                    assert_eq!(
                        texts.row(i, n.rect, n.clip, None).is_some(),
                        visible(n),
                        "lần {step}: hàng {i} {:?} (clip {:?})",
                        n.rect,
                        n.clip
                    );
                    if visible(n) {
                        painted.push(i);
                    }
                }
            }
            assert!((5..=12).contains(&painted.len()), "lần {step}: {painted:?}");
            firsts.push(painted[0]);
            h.scroll_at(Point::new(50.0, 100.0), -7.0);
            if step == 6 {
                h.post([RowMsg::Set(400, "(đổi)".to_owned())]);
            }
        }
        firsts.dedup();
        assert!(firsts.len() > 5, "đã cuộn: hàng đầu thấy được {firsts:?}");
    }

    /// Bản đo "rộng": 1 em mỗi ký tự, gấp đôi số đo danh nghĩa (0,5 em), nên hình học tính với host khác rõ rệt hình học
    /// của nhánh dự phòng (`Reading(None)`, số đo danh nghĩa).
    struct WideMeasure;

    impl TextMeasure for WideMeasure {
        fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
            Size::new(
                text.chars().count() as f32 * style.size,
                style.size * LINE_HEIGHT_FACTOR,
            )
        }
    }

    /// Các chữ đã vẽ của `list`, mỗi chữ với clip **hiệu lực** của nó (giao các clip lồng nhau).
    fn texts_with_clips(
        list: &crate::engine::display_list::DisplayList,
    ) -> Vec<(Rect, TextPrimitive)> {
        use crate::engine::display_list::{ClipShape, DisplayList, Primitive};
        fn walk(list: &DisplayList, clip: Rect, out: &mut Vec<(Rect, TextPrimitive)>) {
            for p in list.iter() {
                match p {
                    Primitive::Text(t) => out.push((clip, t.clone())),
                    Primitive::Clip(group) => {
                        let ClipShape::Rect(shape) = *group.shape() else {
                            panic!("hình clip lạ");
                        };
                        walk(group.content(), intersect(clip, shape), out);
                    }
                    _ => {}
                }
            }
        }
        let mut out = Vec::new();
        let everything = Rect::new(Point::new(-1e9, -1e9), Size::new(2e9, 2e9));
        walk(list, everything, &mut out);
        out
    }

    /// Codex list-measure-r6 #3: sau mỗi lần cuộn (và một lần dựng lại cây), mọi hàng **vẽ ra** (kể cả hàng vừa xuất
    /// hiện) có chữ chính và chữ cuối hàng **đúng** chuỗi, gốc và clip của hình học tính bằng số đo của host (host
    /// `WideMeasure`, khác rõ rệt số đo danh nghĩa: tiền đề kiểm ở mỗi hàng), không phải của nhánh dự phòng. Bắt cả lỗi
    /// `paint_entry` không nhận `row_texts` (vẽ theo số đo danh nghĩa) mà kiểm "có hình học" không thấy.
    #[test]
    fn rows_that_appear_after_scrolling_are_drawn_with_the_host_widths() {
        let rows = Rows {
            trailing: (0..1000).map(|i| format!("({i})")).collect(),
        };
        let mut h = crate::testing::Harness::builder(rows, Size::new(300.0, 240.0))
            .measure(WideMeasure)
            .start();
        let theme = Theme::light();
        let (mut shown_before, mut fresh) = (Vec::new(), 0);
        for step in 0..12 {
            let drawn = texts_with_clips(h.render());
            let nodes = h.layout().nodes();
            let entries: Vec<usize> = (0..nodes.len())
                .filter(|&i| nodes[i].tag == ENTRY_TAG)
                .collect();
            let mut shown = Vec::new();
            for (k, &i) in entries.iter().enumerate() {
                let n = &nodes[i];
                if !visible(n) {
                    continue;
                }
                shown.push(k);
                fresh += usize::from(step > 0 && !shown_before.contains(&k));
                // Hàng thứ `k` của danh sách, dựng như `Rows::view`.
                let trailing = h.app().trailing[k].clone();
                let entry = ListEntry::Item {
                    item: ListItem::new(
                        format!("r{k}"),
                        format!("phiên {k}: Tiếng Việt"),
                        Msg::Select("r"),
                    )
                    .secondary("phụ")
                    .trailing(trailing.as_str()),
                    grouped: false,
                };
                let mut meter = Meter::new(WideMeasure);
                let want = meter.geometry_in((n.rect, n.clip), &entry, &theme, 1.0);
                let nominal = RowGeometry::compute(
                    n.rect,
                    n.clip,
                    None,
                    &entry,
                    &theme,
                    1.0,
                    &mut Reading(None),
                );
                let ListEntry::Item { item, .. } = &entry else {
                    unreachable!()
                };
                let (full, _) = main_text(&item.primary, item.secondary.as_deref());
                for (name, slot, nominal_slot, text) in [
                    ("chữ chính", want.main, nominal.main, full.as_str()),
                    (
                        "chữ cuối hàng",
                        want.trailing,
                        nominal.trailing,
                        trailing.as_str(),
                    ),
                ] {
                    let what = format!(
                        "lần {step}: hàng {k} {name}, rect {:?} clip {:?}",
                        n.rect, n.clip
                    );
                    let slot = slot.expect("có vùng");
                    let expect = kept(text, slot).expect("có chữ").to_owned();
                    let region = clip_to(n.clip, intersect(n.rect, slot.zone));
                    // Tiền đề: số đo danh nghĩa cho chuỗi hay vùng khác.
                    assert_ne!(
                        nominal_slot.map(|s| (kept(text, s).map(str::to_owned), s.zone)),
                        Some((Some(expect.clone()), slot.zone)),
                        "{what}: tiền đề"
                    );
                    let found = drawn.iter().any(|(clip, t)| {
                        t.text == expect
                            && t.origin == slot.origin()
                            && (clip.origin.x - region.origin.x).abs() < 1e-3
                            && (clip.size.width - region.size.width).abs() < 1e-3
                            && (clip.origin.y - region.origin.y).abs() < 1e-3
                            && (clip.size.height - region.size.height).abs() < 1e-3
                    });
                    assert!(
                        found,
                        "{what}: không thấy {expect:?} ở {:?} trong clip {region:?}; đã vẽ: {:?}",
                        slot.origin(),
                        drawn
                            .iter()
                            .filter(|(c, _)| (c.origin.y - region.origin.y).abs() < 1.0)
                            .collect::<Vec<_>>()
                    );
                }
            }
            assert!(!shown.is_empty(), "lần {step}: có hàng thấy được");
            shown_before = shown;
            h.scroll_at(Point::new(50.0, 100.0), -7.0);
            if step == 6 {
                h.post([RowMsg::Set(shown_before[0] + 12, "(đổi)".to_owned())]);
            }
        }
        assert!(fresh > 20, "đủ hàng vừa xuất hiện sau cuộn: {fresh}");
    }

    /// Khoá của số đo gồm thế hệ chữ và scale: đổi một trong hai thì mọi chuỗi thấy được đo lại (đúng một lần).
    #[test]
    fn a_new_text_generation_or_scale_measures_the_rows_again() {
        use crate::engine::platform::PlatformEvent;
        let rows = Rows {
            trailing: (0..3).map(|i| format!("({i})")).collect(),
        };
        let mut host = crate::testing::FakeHost::with_measure(real_font());
        let mut app = crate::app::UiApp::new(rows).with_draw(false);
        let resized = |scale_factor: f32| PlatformEvent::Resized {
            size: Size::new(300.0, 240.0),
            scale_factor,
        };
        app.handle(resized(1.0), &mut host);
        app.handle(PlatformEvent::RedrawRequested, &mut host);
        let first = app.row_texts().measured();
        assert!(first > 0);
        app.handle(PlatformEvent::RedrawRequested, &mut host);
        assert_eq!(app.row_texts().measured(), first);
        host.set_measure(real_font());
        app.handle(PlatformEvent::RedrawRequested, &mut host);
        assert_eq!(
            app.row_texts().measured(),
            2 * first,
            "thế hệ chữ đổi: mọi chuỗi đo lại"
        );
        app.handle(resized(2.0), &mut host);
        app.handle(PlatformEvent::RedrawRequested, &mut host);
        assert_eq!(
            app.row_texts().measured(),
            3 * first,
            "scale đổi: mọi chuỗi đo lại"
        );
        app.handle(PlatformEvent::RedrawRequested, &mut host);
        assert_eq!(app.row_texts().measured(), 3 * first);
    }

    // -----------------------------------------------------------------------------------------
    // Đo hiệu năng (U-LIST-MEASURE): hình học của 1.000 hàng không đổi
    // -----------------------------------------------------------------------------------------

    /// 1.000 hàng có huy hiệu, chữ chính tiếng Việt, chữ phụ và chữ cuối hàng; bề rộng 120..400 dp.
    fn bench_rows() -> Vec<(Rect, ListEntry<Msg>)> {
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
        (0..1000)
            .map(|i| {
                let width = 120.0 + rng.below(281) as f32;
                let row = Rect::new(Point::new(0.0, i as f32 * 28.0), Size::new(width, 28.0));
                let primary = format!("phiên {i}: Tiếng Việt có dấu");
                let trailing = format!("({i})");
                let e = entry(
                    Some("chờ"),
                    &primary,
                    Some("đang chạy"),
                    Some(&trailing),
                    i % 2 == 0,
                );
                (row, e)
            })
            .collect()
    }

    /// Cây lớn **không có** `ListEntry`: 10.000 nhãn trong một cột (10.001 widget), trong `ScrollView` hay không.
    struct Labels {
        scrolled: bool,
    }

    impl crate::runtime::Ui for Labels {
        type Msg = RowMsg;

        fn update(&mut self, _: RowMsg) {}

        fn view(&self) -> Element<RowMsg> {
            let column = Element::column(
                (0..10_000)
                    .map(|i| Element::label(format!("nhãn {i}")).with_key(format!("n{i}")))
                    .collect(),
            );
            if self.scrolled {
                Element::scroll_view(vec![column])
                    .with_key("sv")
                    .width(Length::Fixed(240.0))
                    .height(Length::Fixed(200.0))
            } else {
                column
            }
        }
    }

    /// Danh sách hiện/ẩn theo thông điệp (`Pick` đảo).
    struct Toggle {
        show: bool,
    }

    impl crate::runtime::Ui for Toggle {
        type Msg = RowMsg;

        fn update(&mut self, msg: RowMsg) {
            if msg == RowMsg::Pick {
                self.show = !self.show;
            }
        }

        fn view(&self) -> Element<RowMsg> {
            let mut children = vec![Element::label("nhãn")];
            if self.show {
                let items = vec![ListItem::new("r", "hàng", RowMsg::Pick).trailing("(1)")];
                children.push(Element::list(ListView::flat(items)).with_key("list"));
            }
            Element::column(children)
        }
    }

    /// Cờ "cây có hàng danh sách" (Codex list-measure-r3 #3) theo đúng cây của mỗi lần dựng lại: danh sách xuất hiện sau
    /// một lần dựng lại thì hàng của nó được đo và vẽ; mất đi rồi xuất hiện lại cũng vậy.
    #[test]
    fn a_list_that_appears_after_a_rebuild_is_measured_and_drawn() {
        let mut h =
            crate::testing::Harness::builder(Toggle { show: false }, Size::new(300.0, 240.0))
                .measure(real_font())
                .start();
        let drawn = |list: &crate::engine::display_list::DisplayList| {
            format!("{list:?}").contains("\"hàng\"")
        };
        assert!(!drawn(h.render()));
        assert_eq!(h.ui_app().row_texts().measured(), 0);
        for round in 0..2 {
            h.post([RowMsg::Pick]);
            assert!(drawn(h.render()), "lần {round}: hàng được vẽ");
            assert!(
                h.ui_app().row_texts().measured() > 0,
                "lần {round}: hàng được đo"
            );
            h.post([RowMsg::Pick]);
            assert!(!drawn(h.render()), "lần {round}: danh sách đã ẩn");
        }
    }

    /// 1.100 hàng cùng thấy được (cửa sổ cao), mỗi hàng bốn chuỗi riêng: chữ huy hiệu, đầu `chính + khoảng hở`, chữ phụ,
    /// chữ cuối hàng. `Pick` gỡ/hiện danh sách.
    struct Many {
        show: bool,
    }

    impl crate::runtime::Ui for Many {
        type Msg = RowMsg;

        fn update(&mut self, msg: RowMsg) {
            if msg == RowMsg::Pick {
                self.show = !self.show;
            }
        }

        fn view(&self) -> Element<RowMsg> {
            let mut children = vec![Element::label("nhãn")];
            if self.show {
                let items = (0..1100)
                    .map(|i| {
                        ListItem::new(format!("r{i}"), format!("p{i}"), RowMsg::Pick)
                            .secondary(format!("s{i}"))
                            .trailing(format!("t{i}"))
                            .leading(badge(Some(&format!("b{i}"))))
                    })
                    .collect();
                children.push(Element::list(ListView::flat(items)).with_key("list"));
            }
            Element::column(children)
        }
    }

    /// Codex list-measure-r4 #3: khung trước giữ quá [`ROW_TEXT_CACHE_MAX`] chuỗi, rồi danh sách bị gỡ ở **cùng** scale và
    /// thế hệ chữ (`begin` không xoá số đo). Lần chuẩn bị rỗng vẫn phải kết thúc (`finish`), nên các chuỗi cũ được dọn
    /// ngay, không nằm lại qua mọi khung không có danh sách.
    #[test]
    fn removing_every_list_trims_an_oversized_row_text_cache() {
        let mut h =
            crate::testing::Harness::builder(Many { show: true }, Size::new(400.0, 31_200.0))
                .start();
        h.render();
        let full = h.ui_app().row_texts().entries();
        assert!(
            full > ROW_TEXT_CACHE_MAX,
            "khung đầu giữ {full} chuỗi, cần quá {ROW_TEXT_CACHE_MAX}"
        );
        h.post([RowMsg::Pick]);
        h.render();
        assert_eq!(
            h.ui_app().row_texts().entries(),
            0,
            "không còn hàng nào: chuỗi cũ được dọn"
        );
        h.render();
        assert_eq!(h.ui_app().row_texts().entries(), 0);
    }

    /// Codex list-measure-r3 #3: `UiApp::redraw` gọi `measure_list_rows` mỗi khung. Đo, xen kẽ trong cùng một tiến trình,
    /// với cây 10.001 widget không có `ListEntry` (trong `ScrollView` hay không): một khung vẽ lại cây không đổi
    /// (`Harness::render`) và riêng lượt đo hàng của khung đó (`UiApp::measure_list_rows`, đúng hàm `redraw` gọi). Cây
    /// không có hàng nào thì lượt đó không đi vào cây (chỉ `begin` + `finish`); số của lượt duyệt cả cây trước đó (r3)
    /// ở `changes/U-LIST-MEASURE.md`. Chỉ in số. Chạy:
    /// `cargo test --release -p macon-ui --lib -- --ignored --nocapture bench_redraw_of_a_large_tree`.
    #[test]
    #[ignore = "bench: chạy với --release --ignored --nocapture"]
    fn bench_redraw_of_a_large_tree_without_lists() {
        for scrolled in [false, true] {
            let mut h =
                crate::testing::Harness::builder(Labels { scrolled }, Size::new(300.0, 240.0))
                    .start();
            h.render();
            let (mut redraw, mut walk) = (Vec::new(), Vec::new());
            for _ in 0..200 {
                let t = std::time::Instant::now();
                std::hint::black_box(h.render());
                redraw.push(t.elapsed());
                let t = std::time::Instant::now();
                h.measure_list_rows();
                walk.push(t.elapsed());
            }
            assert_eq!(
                h.ui_app().row_texts().measured(),
                0,
                "không có hàng nào để đo"
            );
            redraw.sort();
            walk.sort();
            println!(
                "redraw of 10001 widgets without ListEntry (scroll view: {scrolled}): redraw p50 {:?} p95 {:?}; \
                 list-row pass alone (measure_list_rows) p50 {:?} p95 {:?} ({:.2}% of redraw p50)",
                redraw[100],
                redraw[190],
                walk[100],
                walk[190],
                100.0 * walk[100].as_secs_f64() / redraw[100].as_secs_f64()
            );
        }
    }

    /// Cây lớn có (hay không có) danh sách dài: một `ScrollView` 240 × 200 dp chứa 1.000 hàng (`list`: huy hiệu, chữ
    /// chính, chữ phụ, chữ cuối hàng; vài hàng thấy được) hay, cùng chỗ, 1.000 nhãn (cùng số node, **không** `ListEntry`);
    /// sau nó 5.000 nhãn, trong một `ScrollView` cao 40 dp (`scrolled`) hay không.
    struct Big {
        list: bool,
        scrolled: bool,
    }

    impl crate::runtime::Ui for Big {
        type Msg = RowMsg;

        fn update(&mut self, _: RowMsg) {}

        fn view(&self) -> Element<RowMsg> {
            let inner = if self.list {
                let items = (0..1000)
                    .map(|i| {
                        ListItem::new(
                            format!("r{i}"),
                            format!("phiên {i}: Tiếng Việt"),
                            RowMsg::Pick,
                        )
                        .secondary("phụ")
                        .trailing(format!("({i})"))
                        .leading(badge(Some("chờ")))
                    })
                    .collect();
                Element::list(ListView::flat(items))
            } else {
                Element::column(
                    (0..1000)
                        .map(|i| Element::label(format!("phiên {i}")).with_key(format!("r{i}")))
                        .collect(),
                )
            };
            let labels = Element::column(
                (0..5000)
                    .map(|i| Element::label(format!("nhãn {i}")).with_key(format!("n{i}")))
                    .collect(),
            );
            let labels = if self.scrolled {
                Element::scroll_view(vec![labels]).height(Length::Fixed(40.0))
            } else {
                labels
            };
            Element::column(vec![
                Element::scroll_view(vec![inner.with_key("list")])
                    .with_key("sv")
                    .width(Length::Fixed(240.0))
                    .height(Length::Fixed(200.0)),
                labels.with_key("labels"),
            ])
        }
    }

    /// Codex list-measure-r5 #3: khung vẽ lại **không đổi** (`Harness::render`, đường `UiApp::redraw` thật) của cây lớn
    /// (≥ 5.000 node ngoài danh sách) có danh sách 1.000 hàng trong `ScrollView` nhỏ, so với cùng cây không có
    /// `ListEntry`; và riêng lượt đo hàng danh sách của khung đó (`UiApp::measure_list_rows`, đúng hàm `redraw` gọi; mọi
    /// hàng thấy được đã đo: 0 lần đo mới). Ngân sách (PM): lượt đó ≤ 10 % khung vẽ lại của cây không có danh sách
    /// (p50). Xen kẽ ba phép đo trong cùng vòng. Chỉ in số. Chạy:
    /// `cargo test --release -p macon-ui --lib -- --ignored --nocapture bench_redraw_of_a_large_tree_with_a_long_list`.
    #[test]
    #[ignore = "bench: chạy với --release --ignored --nocapture"]
    fn bench_redraw_of_a_large_tree_with_a_long_list() {
        const ROUNDS: usize = 400;
        let pct = |v: &[std::time::Duration], p: usize| v[(v.len() * p / 100).min(v.len() - 1)];
        for scrolled in [false, true] {
            let start = |list| {
                crate::testing::Harness::builder(Big { list, scrolled }, Size::new(300.0, 400.0))
                    .measure(real_font())
                    .start()
            };
            let (mut with, mut without) = (start(true), start(false));
            let nodes = with.layout().nodes().len();
            let shown = with
                .layout()
                .nodes()
                .iter()
                .filter(|n| n.tag == ENTRY_TAG && visible(n))
                .count();
            assert!(
                nodes > 6000 && (5..=12).contains(&shown),
                "{nodes} node, {shown} hàng thấy được"
            );
            assert_eq!(without.layout().nodes().len(), nodes, "cùng số node");
            for _ in 0..20 {
                with.render();
                without.render();
                with.measure_list_rows();
            }
            let measured = with.ui_app().row_texts().measured();
            assert!(measured > 0, "hàng thấy được đã đo");
            let (mut a, mut b, mut walk) = (Vec::new(), Vec::new(), Vec::new());
            for _ in 0..ROUNDS {
                let t = std::time::Instant::now();
                std::hint::black_box(with.render());
                a.push(t.elapsed());
                let t = std::time::Instant::now();
                std::hint::black_box(without.render());
                b.push(t.elapsed());
                let t = std::time::Instant::now();
                with.measure_list_rows();
                walk.push(t.elapsed());
            }
            assert_eq!(
                with.ui_app().row_texts().measured(),
                measured,
                "hàng không đổi: 0 lần đo mới"
            );
            for v in [&mut a, &mut b, &mut walk] {
                v.sort();
            }
            println!(
                "unchanged redraw, {nodes} nodes, {shown} visible of 1000 list rows, 5000 labels (scroll view: {scrolled}): \
                 with list p50 {:?} p95 {:?} p99 {:?}; same tree without ListEntry p50 {:?} p95 {:?} p99 {:?}; \
                 list-row pass alone (measure_list_rows) p50 {:?} p95 {:?} p99 {:?} = {:.2}% of the no-list redraw p50 \
                 (budget 10%); with/without redraw p50 {:+.2}%",
                pct(&a, 50),
                pct(&a, 95),
                pct(&a, 99),
                pct(&b, 50),
                pct(&b, 95),
                pct(&b, 99),
                pct(&walk, 50),
                pct(&walk, 95),
                pct(&walk, 99),
                100.0 * pct(&walk, 50).as_secs_f64() / pct(&b, 50).as_secs_f64(),
                100.0 * (pct(&a, 50).as_secs_f64() / pct(&b, 50).as_secs_f64() - 1.0),
            );
        }
    }

    /// Chỉ in số (máy dùng chung), không assert thời gian. Chạy:
    /// `cargo test --release -p macon-ui --lib -- --ignored --nocapture bench_row_geometry`.
    ///
    /// Đo, với phông thật: lần đầu chuẩn bị 1.000 hàng (lạnh: đo mọi chuỗi); rồi mỗi vòng là việc của một khung khi 1.000
    /// hàng đã đo và không đổi: chuẩn bị (hình học của mọi hàng với nguồn có host, mọi chuỗi đã nhớ: 0 lần đo) + phần của
    /// vẽ (tra hình học đã tính của từng hàng). Thêm: hình học riêng (nguồn chỉ đọc, như phép "hình học" trước r2) để đối
    /// chiếu. Đối chiếu: số trước ở `changes/U-LIST-MEASURE.md`.
    #[test]
    #[ignore = "bench: chạy với --release --ignored --nocapture"]
    fn bench_row_geometry_of_1000_unchanged_rows() {
        let theme = Theme::light();
        let rows = bench_rows();
        let mut texts = RowTexts::default();
        let mut host = MeasureHost {
            measure: real_font(),
            cache: SegmentWidths::default(),
        };
        let prepare = |texts: &mut RowTexts, host: &mut dyn RowHost| {
            texts.begin(0, 1.0);
            for (i, (rect, entry)) in rows.iter().enumerate() {
                texts.prepare_row((i, *rect, None, None), entry, (&theme, 1.0), host);
            }
            texts.finish();
        };
        let t = std::time::Instant::now();
        prepare(&mut texts, &mut host);
        let cold = t.elapsed();
        let after_cold = texts.measured();
        let cold_tables = texts.measured_tables();
        let (mut total, mut prepared, mut lookup, mut geometry) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for _ in 0..300 {
            let t = std::time::Instant::now();
            prepare(&mut texts, &mut host);
            let p = t.elapsed();
            for (i, (rect, _)) in rows.iter().enumerate() {
                std::hint::black_box(texts.row(i, *rect, None, None).cloned());
            }
            let all = t.elapsed();
            total.push(all);
            prepared.push(p);
            lookup.push(all - p);
            let t = std::time::Instant::now();
            for (rect, entry) in &rows {
                std::hint::black_box(RowGeometry::compute(
                    *rect,
                    None,
                    None,
                    entry,
                    &theme,
                    1.0,
                    &mut Reading(Some(&texts)),
                ));
            }
            geometry.push(t.elapsed());
        }
        for samples in [&mut total, &mut prepared, &mut lookup, &mut geometry] {
            samples.sort();
        }
        assert_eq!(texts.measured(), after_cold, "hàng không đổi: 0 lần đo mới");
        println!(
            "list row geometry, 1000 rows, real font: cold prepare {cold:?} ({after_cold} measurements: \
             {} run widths, {cold_tables} caret tables for cut texts); \
             cached, per frame: prepare + paint lookup p50 {:?} p95 {:?} (prepare = geometry with host source p50 {:?}, \
             paint lookup p50 {:?}); geometry alone (read-only source) p50 {:?}; new measurements while unchanged: {}",
            after_cold - cold_tables,
            total[150],
            total[285],
            prepared[150],
            lookup[150],
            geometry[150],
            texts.measured() - after_cold
        );
    }
}
