//! `VirtualList`: a list that only builds rows around the viewport, for lists from a few hundred to hundreds of
//! thousands of rows (U-VIRTUAL-LIST). For short lists use [`crate::widgets::list`]: same rows, same keys, same mouse.
//!
//! # Usage
//!
//! The app does not build each row in `view`; it supplies the row count, row height and two closures by index. The data
//! should be in an `Arc` so `view` only clones a pointer:
//!
//! ```
//! use std::sync::Arc;
//! use macon_ui::components::Element;
//! use macon_ui::id::Key;
//! use macon_ui::layouts::Length;
//! use macon_ui::widgets::list::ListItem;
//! use macon_ui::widgets::virtual_list::{RowHeight, VirtualList, VirtualRow};
//!
//! # #[derive(Clone)]
//! enum Msg { Open(usize) }
//!
//! fn log_lines(lines: &Arc<Vec<String>>, selected: Option<usize>) -> Element<Msg> {
//!     let rows = Arc::clone(lines);
//!     let list = VirtualList::new(
//!         lines.len(),
//!         RowHeight::Fixed(28.0),
//!         |i| Key::new(format!("line-{i}")),
//!         move |i| VirtualRow::Item {
//!             item: ListItem::new(format!("line-{i}"), rows[i].as_str(), Msg::Open(i))
//!                 .selected(selected == Some(i)),
//!             header: None,
//!         },
//!     )
//!     .first_selected(selected);
//!     Element::scroll_view(vec![Element::virtual_list(list).with_key("lines")])
//!         .height(Length::Fill(1.0))
//! }
//! # log_lines(&Arc::new(vec!["a".to_owned()]), None);
//! ```
//!
//! The list must be inside a `ScrollView` with a constrained height (or itself clipped by the window): only rows
//! intersecting the viewport, plus [`VirtualList::overscan`] rows on each side, have nodes.
//!
//! # Closure contract
//!
//! - `key_of(i)` is the key of `row(i)`, and is the row's **identity**: active item, hover, press follow the key when
//!   data changes. If they differ for a built row the frame errors ([`VirtualListError::KeyMismatch`] in
//!   [`UiApp::last_error`](crate::app::UiApp::last_error)).
//! - Both are pure functions (no I/O, no reading the clock or shared mutable state): `UiApp` calls them outside `view`,
//!   when scrolling and handling keys. The index is always less than the row count.
//! - `row` is only called for rows being built, and for the active row when Enter, Space, ←, → is pressed (← on an item
//!   also its header row). It is never called to find a key.
//! - Keys must differ across the whole list. Duplicate keys are only detected among built rows (`ListView` detects them
//!   across the whole list): then the list keeps the last good frame, does not scroll into the area with duplicate
//!   keys, and the error is in `last_error`.
//! - [`VirtualList::first_selected`] must be the first row for which `row` returns `selected(true)`. If it disagrees
//!   with the built rows, a debug build panics; a release build does not check, the active item starts at the given
//!   index.
//!
//! # Active item when data changes
//!
//! As in `ListView`: by key; if the key is gone, to [`VirtualList::first_selected`], else the first row. To find a key,
//! the list asks at the old index (one `key_of` call), then [`VirtualList::index_of`] if present, then scans `key_of`
//! from the old index outward both ways: at most `row count` calls in one frame, only in a frame where a data change
//! moved or removed that row, never when scrolling. **Provide `index_of` when the list has over 50,000 rows or the data
//! changes often.**
//!
//! # Rows of different heights (#158)
//!
//! With [`RowHeight::Estimated`] every row is as tall as its content; [`VirtualRow::content`] puts an element in a row (not
//! another virtual list or a table, see "Limitations"). A chat:
//!
//! ```
//! use std::sync::Arc;
//! use macon_ui::components::Element;
//! use macon_ui::id::Key;
//! use macon_ui::layouts::Length;
//! use macon_ui::widgets::virtual_list::{RowHeight, VirtualList, VirtualRow};
//!
//! struct Message { id: u64, text: String }
//!
//! fn chat(messages: &Arc<Vec<Message>>) -> Element<()> {
//!     let (keys, rows) = (Arc::clone(messages), Arc::clone(messages));
//!     let list = VirtualList::new(
//!         messages.len(),
//!         RowHeight::Estimated(60.0),
//!         move |i| Key::new(format!("m{}", keys[i].id)),
//!         move |i| {
//!             let text = Element::label(rows[i].text.as_str()).wrap(true);
//!             VirtualRow::content(format!("m{}", rows[i].id), text)
//!         },
//!     );
//!     Element::scroll_view(vec![Element::virtual_list(list).with_key("messages")])
//!         .with_key("chat")
//!         .height(Length::Fill(1.0))
//!         .follow_end(true)
//! }
//! # chat(&Arc::new(vec![Message { id: 1, text: "Hello".to_owned() }]));
//! ```
//!
//! - A row is measured when it is built, in the same layout pass that places it, so no frame shows a wrong height. Built
//!   rows are measured again in every pass: a new width or a longer text needs no call from the app.
//! - Rows that were never built count with the estimate. Only the scroll bar shows it: the thumb changes size and place a
//!   little as rows are measured. While the thumb is dragged through such rows it can drift from the pointer.
//! - **What the user is reading does not move** when rows above are added, removed, measured or change height: the first
//!   visible row keeps its place, found again by its key, so keys must stay with the data and not be the index. The
//!   details are in [`crate::widgets::scroll`], "Keeping the reading position".
//! - Rows can be added at the start, at the end or in between. Without [`VirtualList::index_of`], finding the row again
//!   can take a scan of `key_of` (at most `row count` calls in one frame) when rows change at several places at once or the
//!   row itself was removed. Rows added only at the start or only at the end need no scan.
//! - Building, layout and drawing cost time for the visible rows only. The heights take 12 bytes per row; a frame that
//!   measures a new height copies them, and rows added at the start rebuild them.
//!
//! # Limitations
//!
//! - With [`RowHeight::Fixed`] all rows have equal height, exactly its `h` (not following `controls.list_row_height`), no
//!   lower than `controls.min_target` (24 dp), and no lower than 1 dp even if the theme sets `min_target` smaller. The
//!   number of rows with nodes is therefore at most `⌈H / h⌉ + 3 + 2 × overscan` where `H` is the viewport height (not
//!   more than the window height): 21 at a 280 dp viewport with 28 dp rows and overscan 4, 811 at an 800 dp viewport if
//!   the theme lowers the floor to 1 dp.
//! - The whole list is at most [`MAX_DIMENSION`](crate::layouts::MAX_DIMENSION) tall: 357,142 rows of 28 dp. Rows after
//!   that are unreachable (End stops at the last reachable row). With [`RowHeight::Estimated`] what counts is the sum of the
//!   heights, and the content after the limit cannot be scrolled to.
//! - The rows of a `Table` have equal height.
//! - **No virtual list or `Table` inside a row**, neither in [`VirtualRow::content`] nor in a table cell, at any depth: it
//!   shows no rows (a table shows only its header). The frame is still drawn, and
//!   [`UiApp::last_error`](crate::app::UiApp::last_error) says which list it is ([`VirtualListError::Nested`]). Use
//!   [`ListView`](crate::widgets::list::ListView) or a column for a short list inside a row.
//! - `UiCx::scroll_into_view` cannot show a row that is not built: it has no node.
//! - A row that leaves the built range and comes back is a **new** row: click a row, scroll it far away, back, and
//!   click again within 500 ms and the second is a single click, not a double-click (`ListView` counts a double-click).
//!   Similarly, if a pressed row leaves the built range, the release is not a click.
//! - PageUp/PageDown are swallowed as in `ListView`.
//! - The element's `gap`, `align`, `justify` and children added with `with_child` have no effect.
//!
//! # Mechanism
//!
//! `view` returns a `virtual_list` node with no children. Before each tree apply, `UiApp` predicts the visible row
//! range from the current layout and scroll offset (`visible`), builds the rows of that range (widened by `overscan`)
//! as `list_entry` children (`fill`, the same `list::entry` as `ListView`), then applies. After layout and the
//! scroll-into-view step, the visible range is recomputed; any missing rows are built and applied, with a second
//! layout. There is no third: the visible range depends only on geometry outside the rows (the list's size does not
//! read children) and on the scroll offset, both already fixed. A scroll that the existing range still covers only
//! redoes layout. Scrolling never calls `view`.
//!
//! [`RowHeight::Estimated`] changes two things. The row range moves with the row being read, which `predict` finds again by
//! key. And a layout can change heights, so the visible range can still have a gap after the second layout, when rows are
//! much shorter than the estimate: missing rows are built again, twice as many each time, until there is no gap. A frame
//! without new rows still takes one layout.
//!
//! The error contract is at `changes/U-VIRTUAL-LIST-design.md`, section
//! 5.1.

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::HashMap;
use std::fmt;
use std::ops::Range;

use crate::components::kinds::split::SplitAxis;
use crate::components::kinds::virtual_list::{RowGrid, VIRTUAL_TAG};
use crate::components::{Element, ElementKind};
use crate::id::{Key, Segment, WidgetId};
use crate::layouts::{
    LayoutInput, LayoutNode, LayoutTree, Length, effective_offset, virtual_row_rect,
};
use crate::runtime::{OldRows, ResolvedTree, UiRuntime, elements};
use crate::widget_state::scroll::Hold;
use crate::widget_state::virtual_list::{VirtualCalls, VirtualState};
use crate::widgets::list::{self, EntryFacts, FactKind, Group, ListEntry, RowSource};
use crate::widgets::scroll;

pub use crate::components::kinds::virtual_list::{RowHeight, VirtualList, VirtualRow};

impl<Msg> Element<Msg> {
    /// Experimental: Virtual list (see [`crate::widgets::virtual_list`]). Width `Fill(1.0)`, height
    /// the sum of the row heights: put it in a `ScrollView` with a constrained height to scroll. Focusable (one Tab stop
    /// for the whole list). Children added with `with_child` are dropped: `UiApp` builds the rows itself.
    #[must_use]
    pub fn virtual_list(list: VirtualList<Msg>) -> Self {
        Self::new(ElementKind::VirtualList(list)).width(Length::Fill(1.0))
    }
}

/// Experimental: A virtual list described its rows wrongly (see [`crate::app::UiError::VirtualList`]).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum VirtualListError {
    /// `key_of(index)` differs from the key of `row(index)`.
    KeyMismatch {
        /// Index of the row.
        index: usize,
    },
    /// The list `id` (also the rows of a `Table`) is inside a row of another virtual list, where it cannot show its rows.
    /// The frame is shown, with that list empty.
    Nested {
        /// Id of the inner list.
        id: WidgetId,
    },
}

impl fmt::Display for VirtualListError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::KeyMismatch { index } => {
                write!(f, "key_of({index}) differs from the key of row({index})")
            }
            Self::Nested { id } => write!(
                f,
                "the virtual list or table rows {id} are inside a row of another virtual list and stay empty"
            ),
        }
    }
}

impl std::error::Error for VirtualListError {}

// ---------------------------------------------------------------------------------------------
// Dải hàng cần có node
// ---------------------------------------------------------------------------------------------

/// Các hàng phải dựng cho một danh sách ảo của cây.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Window {
    /// Danh sách thứ mấy trong các danh sách ảo của cây (thứ tự duyệt trước).
    nth: usize,
    /// Id của danh sách.
    pub id: WidgetId,
    pub grid: RowGrid,
    pub rows: Range<usize>,
    /// Hàng `i` của khung trước nay là hàng `i + shift`.
    pub shift: isize,
}

/// Những gì [`predict`] tính cho một cây mới.
#[derive(Debug, Default)]
pub(crate) struct Plan {
    /// Dải hàng của mọi danh sách ảo.
    pub windows: Vec<Window>,
    /// Chỗ đang đọc của các vùng cuộn chứa chúng, cho các lượt layout của khung.
    pub holds: Vec<(WidgetId, Hold)>,
    /// Như `holds`, của các danh sách đã khuất hẳn phía trên: chỉ dùng khi không danh sách nào trong vùng còn thấy được, nên
    /// [`predict`] nối vào sau `holds`.
    past: Vec<(WidgetId, Hold)>,
    /// Số lời gọi closure đã làm để tìm lại hàng đang đọc.
    pub calls: VirtualCalls,
}

/// Dải hàng cho **mọi** danh sách ảo của `tree` (cây `view` vừa trả, chưa áp): dự đoán từ `layout` của khung trước. Danh sách đo chiều
/// cao hàng, hay nằm trong một vùng của `areas` (`scroll::reading_areas`), thì hàng đang đọc được tìm lại bằng khoá: dải dời theo
/// nó, và chỗ của nó được giữ.
pub(crate) fn predict<Msg>(
    tree: &ResolvedTree<'_, Msg>,
    areas: &[WidgetId],
    layout: &LayoutTree,
    runtime: &UiRuntime,
    input: &LayoutInput<'_>,
) -> Plan {
    let mut plan = Plan::default();
    let min_target = input.theme.controls.min_target;
    each_list(tree, |nth, id, list| {
        let old = runtime.virtual_state(id).zip(place(layout, id));
        let kept = |place: &Place<'_>| {
            let area = place.area.map(|area| &area.id);
            list.measures() || area.is_some_and(|area| areas.contains(area))
        };
        let (grid, seen, shift) = match old.filter(|(_, place)| kept(place)) {
            Some((state, place)) => follow_rows(list, state, &place, runtime, input, &mut plan),
            None => {
                let grid = RowGrid::of(list, min_target, None);
                let seen = visible(layout, id, &grid, runtime, input);
                (grid, seen, 0)
            }
        };
        plan.windows.push(Window {
            nth,
            id: id.clone(),
            rows: grid.widen(seen, list.effective_overscan()),
            grid,
            shift,
        });
    });
    plan.holds.append(&mut plan.past);
    plan
}

/// Dải hàng cho các danh sách ảo của `tree` (cây đã áp) mà hàng thấy được theo `layout` và độ lệch cuộn hiện tại chưa có
/// node đủ. Rỗng: không phải dựng gì. `round`: khung đã dựng thêm hàng bao nhiêu lần; mỗi lần sau nới gấp đôi, nên hàng thấp hơn ước
/// lượng nhiều lần vẫn phủ kín vùng nhìn sau vài lượt.
pub(crate) fn missing<Msg>(
    tree: &ResolvedTree<'_, Msg>,
    layout: &LayoutTree,
    runtime: &UiRuntime,
    input: &LayoutInput<'_>,
    round: u32,
) -> Vec<Window> {
    let mut out = Vec::new();
    each_list(tree, |nth, id, list| {
        let state = runtime.virtual_state(id);
        let known = state.map(|state| &state.grid);
        let grid = RowGrid::of(list, input.theme.controls.min_target, known);
        let seen = visible(layout, id, &grid, runtime, input);
        let covers =
            |built: &VirtualState| built.rows.start <= seen.start && seen.end <= built.rows.end;
        if seen.is_empty() || state.is_some_and(covers) {
            return;
        }
        let overscan = list.effective_overscan() << round.min(16);
        out.push(Window {
            nth,
            id: id.clone(),
            rows: grid.widen(seen, overscan),
            grid,
            shift: 0,
        });
    });
    out
}

/// Gọi `f` với thứ tự, id và mô tả của mỗi danh sách ảo được dựng hàng của `tree`.
fn each_list<Msg>(
    tree: &ResolvedTree<'_, Msg>,
    mut f: impl FnMut(usize, &WidgetId, &VirtualList<Msg>),
) {
    let mut nth = 0;
    each_virtual(tree, |id, list, nested| {
        if !nested {
            f(nth, id, list);
            nth += 1;
        }
    });
}

/// Danh sách ảo đầu tiên của `tree` có hàng mà không hiện được hàng nào, vì nó nằm trong hàng của một danh sách ảo khác.
pub(crate) fn nested<Msg>(tree: &ResolvedTree<'_, Msg>) -> Option<VirtualListError> {
    let mut found = None;
    each_virtual(tree, |id, list, nested| {
        if nested && list.total > 0 && found.is_none() {
            found = Some(VirtualListError::Nested { id: id.clone() });
        }
    });
    found
}

/// Gọi `f` với id, mô tả của mỗi danh sách ảo của `tree` và việc nó có nằm trong hàng của danh sách ảo khác không. Cây không có
/// danh sách ảo chỉ tốn một lượt so tên loại.
fn each_virtual<'t, Msg>(
    tree: &'t ResolvedTree<'_, Msg>,
    mut f: impl FnMut(&'t WidgetId, &'t VirtualList<Msg>, bool),
) {
    let widgets = tree.widgets();
    if !widgets.iter().any(|widget| widget.tag == VIRTUAL_TAG) {
        return;
    }
    // Danh sách ảo trong hàng của một danh sách ảo (widget trong ô) không có hàng nào: `fill` không đi vào các hàng nó dựng, nên
    // `each_list` cũng không đếm nó.
    let mut outer: Option<&WidgetId> = None;
    for (widget, element) in widgets.iter().zip(elements(tree.root())) {
        let ElementKind::VirtualList(list) = element.kind() else {
            continue;
        };
        let nested = outer.is_some_and(|outer| widget.id.is_descendant_of(outer));
        if !nested {
            outer = Some(&widget.id);
        }
        f(&widget.id, list, nested);
    }
}

/// Các hàng của danh sách `id` sẽ thấy được nếu `layout` được tính lại với độ lệch cuộn **hiện có** trong `runtime`
/// ([`span`]). `layout` chưa có danh sách thì lấy các hàng đầu cao bằng cửa sổ.
fn visible(
    layout: &LayoutTree,
    id: &WidgetId,
    grid: &RowGrid,
    runtime: &UiRuntime,
    input: &LayoutInput<'_>,
) -> Range<usize> {
    match place(layout, id) {
        None => grid.rows_between(0.0, f64::from(input.viewport.height)),
        Some(place) => span(layout, place.list, runtime, input)
            .map_or(0..0, |(top, bottom)| grid.rows_between(top, bottom)),
    }
}

/// Khoảng dọc (so với đỉnh danh sách) mà vùng nhìn sẽ phủ nếu `layout` được tính lại với độ lệch cuộn **hiện có** trong `runtime`
/// (nới một pixel vật lý mỗi phía cho phép snap); `None` khi không thấy gì. Chính xác khi từ `layout` tới lượt tính lại chỉ có độ
/// lệch cuộn và các hàng của danh sách ảo đổi; ngoài ra là dự đoán.
///
/// Tổ tiên cuộn `A` dời mọi hậu duệ của nó, kể cả vùng nhìn của tổ tiên cuộn ở trong, lên phần độ lệch đổi của nó; vùng nhìn
/// của chính `A` chỉ dời theo các tổ tiên ngoài nó.
fn span(
    layout: &LayoutTree,
    list: &LayoutNode,
    runtime: &UiRuntime,
    input: &LayoutInput<'_>,
) -> Option<(f64, f64)> {
    let scale = input.scale_factor;
    let nodes = layout.nodes();
    let mut views: Vec<(&LayoutNode, f64)> = Vec::new();
    let mut up = list.parent;
    while let Some(node) = up.map(|at| &nodes[at]) {
        if let Some(scroll) = node.scroll {
            let stored = runtime.scroll_offset(&node.id).unwrap_or(0.0);
            let next = effective_offset(stored, scroll.max_offset, scale);
            // Vùng cuộn ngang vẫn cắt các hàng theo chiều cao của nó, nhưng không dời chúng theo chiều dọc.
            let delta = match scroll.axis {
                SplitAxis::Row => 0.0,
                SplitAxis::Column => f64::from(next) - f64::from(scroll.offset),
            };
            views.push((node, delta));
        }
        up = node.parent;
    }
    let (mut top, mut bottom) = (0.0, f64::from(input.viewport.height));
    let mut moved = 0.0;
    for (view, delta) in views.into_iter().rev() {
        let y = f64::from(view.rect.origin.y) - moved;
        top = y.max(top);
        bottom = (y + f64::from(view.rect.size.height)).min(bottom);
        moved += delta;
    }
    let origin = f64::from(list.content.origin.y) - moved;
    let pixel = 1.0 / f64::from(scale);
    (top < bottom).then_some((top - origin - pixel, bottom - origin + pixel))
}

// ---------------------------------------------------------------------------------------------
// Hàng đang đọc
// ---------------------------------------------------------------------------------------------

/// Chỗ của một danh sách ảo trong layout của khung trước.
#[derive(Clone, Copy)]
struct Place<'a> {
    list: &'a LayoutNode,
    /// `ScrollView` gần nhất chứa nó: vùng giữ chỗ đang đọc.
    area: Option<&'a LayoutNode>,
    layout: &'a LayoutTree,
    at: usize,
}

fn place<'a>(layout: &'a LayoutTree, id: &WidgetId) -> Option<Place<'a>> {
    let nodes = layout.nodes();
    let at = layout
        .position(id)
        .filter(|&at| nodes[at].tag == VIRTUAL_TAG)?;
    let mut up = std::iter::successors(nodes[at].parent, |&at| nodes[at].parent);
    let scrolls = |at: &usize| {
        nodes[*at]
            .scroll
            .is_some_and(|scroll| scroll.axis == SplitAxis::Column)
    };
    Some(Place {
        list: &nodes[at],
        area: up.find(scrolls).map(|at| &nodes[at]),
        layout,
        at,
    })
}

impl Place<'_> {
    /// Khoá của các hàng có node, từ hàng `first`.
    fn keys(&self, first: usize) -> Vec<(usize, &Key)> {
        let below = self.layout.nodes()[self.at + 1..].iter();
        let rows = below
            .take_while(|node| node.depth > self.list.depth)
            .filter(|node| node.parent == Some(self.at));
        let keys = rows.filter_map(|node| match node.id.path().last() {
            Some(Segment::Keyed(key)) => Some(key),
            _ => None,
        });
        keys.enumerate().map(|(k, key)| (first + k, key)).collect()
    }

    /// Giữ đỉnh hàng `row` của danh sách ở chỗ mà nó sẽ có với độ lệch hiện tại; ở dữ liệu mới nó là hàng `now`. `None` khi không
    /// có vùng cuộn, hay vùng đứng ở đầu mà phía trên hàng không thêm bớt hàng nào (vẫn ở đầu).
    fn hold(
        &self,
        VirtualState {
            grid, rows: built, ..
        }: &VirtualState,
        (row, now): (usize, usize),
        runtime: &UiRuntime,
        scale: f32,
    ) -> Option<(WidgetId, Hold)> {
        let area = self.area?;
        if row == now && runtime.scroll_offset(&area.id) == Some(0.0) {
            return None;
        }
        let top = virtual_row_rect(self.list.content, grid, row, scale)
            .origin
            .y;
        let y = f64::from(top) - f64::from(area.content.origin.y);
        let hold = Hold::At {
            target: self.list.id.clone(),
            row: Some(now),
            y: y + scroll::pending_shift(runtime, area, scale),
            tail: built.contains(&row),
        };
        Some((area.id.clone(), hold))
    }
}

/// Hàng đang đọc của danh sách có lưới `grid` và các hàng có node `built`, khi vùng nhìn phủ `seen` ([`span`]): hàng thấy được đầu tiên đã có
/// node (chiều cao đã đo), không thì hàng thấy được đầu tiên; danh sách nằm trọn phía trên vùng nhìn thì là cuối danh sách (số hàng).
/// `None` khi nó nằm phía dưới hay rỗng.
///
/// `seen` đã nới một pixel mỗi phía: thu lại, nếu không hàng vừa khuất hẳn ở mép trên được coi là đang đọc. Mép hàng nằm trên lưới pixel nên
/// thu thêm một phần tư pixel không bỏ sót hàng nào, mà nuốt được sai số làm tròn.
fn reading_row(
    grid: &RowGrid,
    built: &Range<usize>,
    seen: (f64, f64),
    scale: f32,
) -> Option<usize> {
    let margin = 1.25 / f64::from(scale);
    let (top, bottom) = (seen.0 + margin, seen.1 - margin);
    if grid.total > 0 && top >= grid.top(grid.total) {
        return Some(grid.total);
    }
    let seen = grid.rows_between(top, bottom);
    let shown = seen.start.max(built.start)..seen.end.min(built.end);
    let first = if shown.is_empty() { &seen } else { &shown };
    (!first.is_empty()).then_some(first.start)
}

/// Dữ liệu của danh sách ở `place` có thể đã đổi thành `list`: lưới mới, dải hàng sẽ thấy được, và hàng dời bao nhiêu chỉ số. Chỗ đang
/// đọc được ghi vào `plan`.
fn follow_rows<Msg>(
    list: &VirtualList<Msg>,
    state: &VirtualState,
    place: &Place<'_>,
    runtime: &UiRuntime,
    input: &LayoutInput<'_>,
    plan: &mut Plan,
) -> (RowGrid, Range<usize>, isize) {
    let min_target = input.theme.controls.min_target;
    let old = &state.grid;
    let span = span(place.layout, place.list, runtime, input);
    let reading = span.and_then(|span| reading_row(old, &state.rows, span, input.scale_factor));
    // Hàng đang đọc trước, rồi các hàng dưới nó, rồi các hàng trên nó: hàng đang đọc bị xoá thì hàng kế tiếp thay nó.
    let mut keys = place.keys(state.rows.start);
    let first = reading.unwrap_or(0);
    let above = keys.iter().take_while(|&&(at, _)| at < first).count();
    keys.rotate_left(above);
    let total = RowGrid::reachable(list, min_target);
    let Some((from, to)) = locate(list, total, old.total, &keys, &mut plan.calls) else {
        // Không còn hàng nào: dữ liệu khác hẳn.
        let grid = RowGrid::of(list, min_target, None);
        let seen = span.map_or(0..0, |(top, bottom)| grid.rows_between(top, bottom));
        return (grid, seen, 0);
    };
    let shift = to.wrapping_sub(from).cast_signed();
    let grid = old.moved(list, min_target, shift);
    let Some(((top, bottom), reading)) = span.zip(reading) else {
        return (grid, 0..0, shift);
    };
    let at_end = place.area.is_some_and(|area| {
        let follows = area.scroll.is_some_and(|scroll| scroll.follows);
        (follows && !runtime.end(&area.id).away)
            || runtime.scroll_offset(&area.id) == Some(f32::INFINITY)
    });
    // Hàng đang đọc của khung trước và chỉ số mới của nó.
    let held = if reading == old.total {
        (reading, grid.total)
    } else if from >= reading && state.rows.contains(&reading) {
        (from, to)
    } else {
        let now = reading.saturating_add_signed(shift);
        (reading, now.min(grid.total.saturating_sub(1)))
    };
    let by = if at_end {
        if let Some(area) = place.area {
            plan.holds.push((area.id.clone(), Hold::End));
        }
        grid.top(grid.total) - old.top(old.total)
    } else {
        let hold = place.hold(state, held, runtime, input.scale_factor);
        if reading == old.total {
            plan.past.extend(hold);
        } else {
            plan.holds.extend(hold);
        }
        grid.top(held.1) - old.top(held.0)
    };
    let seen = grid.rows_between(top + by, bottom + by);
    (grid, seen, shift)
}

/// Tìm lại một trong các hàng `rows` (chỉ số cũ, khoá; hàng cần nhất trước) trong dữ liệu mới có `total` hàng, `before` là số hàng cũ:
/// (chỉ số cũ, chỉ số mới). Thử chỗ cũ và chỗ cũ dời theo số hàng thêm bớt (nạp thêm ở đầu), rồi `index_of`, rồi mới quét `key_of` từ
/// chỗ cũ ra hai phía.
///
/// Hàng sau chỉ được nhận khi biết chắc các hàng trước nó đã mất (`index_of` trả `None`, hay đã quét hết): khi một khung đổi ở nhiều
/// chỗ, hàng sau có thể tình cờ đứng yên chỉ số trong khi hàng đang đọc đã dời.
fn locate<Msg>(
    list: &VirtualList<Msg>,
    total: usize,
    before: usize,
    rows: &[(usize, &Key)],
    calls: &mut VirtualCalls,
) -> Option<(usize, usize)> {
    let mut is_at = |key: &Key, at: usize| {
        at < total && {
            calls.key_of += 1;
            list.key_of.call(at) == *key
        }
    };
    let grown = total.wrapping_sub(before).cast_signed();
    let mut gone = 0;
    for &(old, key) in rows {
        if is_at(key, old) {
            return Some((old, old));
        }
        let moved = old.checked_add_signed(grown).filter(|_| grown != 0);
        if let Some(moved) = moved.filter(|&at| is_at(key, at)) {
            return Some((old, moved));
        }
        match list.index_of.as_ref().map(|find| find.call(key.clone())) {
            Some(Some(at)) if is_at(key, at) => return Some((old, at)),
            // Hàng này đã mất: tới hàng kế.
            Some(None) => gone += 1,
            // Không có `index_of`, hay nó trả sai chỗ.
            _ => break,
        }
    }
    if gone == rows.len() {
        return None;
    }
    let last = total.checked_sub(1)?;
    let from = rows.first()?.0.min(last);
    calls.scans += 1;
    let wanted: HashMap<&Key, usize> = rows.iter().enumerate().map(|(k, row)| (row.1, k)).collect();
    let mut best: Option<(usize, usize)> = None;
    for step in 0..=from.max(last - from) {
        let after = from.checked_add(step).filter(|&at| at <= last);
        let ahead = from.checked_sub(step).filter(|_| step > 0);
        for at in after.into_iter().chain(ahead) {
            calls.key_of += 1;
            let found = wanted.get(&list.key_of.call(at)).copied();
            if let Some(rank) = found.filter(|&rank| best.is_none_or(|(least, _)| rank < least)) {
                best = Some((rank, at));
            }
        }
        if best.is_some_and(|(rank, _)| rank == 0) {
            break;
        }
    }
    best.map(|(rank, at)| (rows[rank].0, at))
}

/// Chỗ phải giữ yên khi `layout` được tính lại trên **cùng dữ liệu** với độ lệch hiện có trong `runtime`, cho mỗi danh sách ảo đo chiều
/// cao hàng: hàng hoạt động nếu danh sách là `shown` (đích vừa được cuộn vào tầm nhìn) và đang giữ focus, cuối nội dung nếu vùng cuộn
/// vừa tới đó, không thì hàng đang đọc. Nhiều danh sách trong một vùng: theo thứ tự đó, danh sách đã khuất hẳn phía trên đứng cuối.
pub(crate) fn holds(
    layout: &LayoutTree,
    runtime: &UiRuntime,
    input: &LayoutInput<'_>,
    shown: Option<&WidgetId>,
) -> Vec<(WidgetId, Hold)> {
    let lists = layout.row_grids().iter().filter_map(|(id, _)| {
        let (state, place) = runtime.virtual_state(id).zip(place(layout, id))?;
        let grid = &state.grid;
        let active = state
            .active
            .filter(|&at| at < grid.total && shown == Some(id) && runtime.focused() == Some(id));
        let area = place.area?;
        let scroll = area.scroll?;
        let stored = runtime.scroll_offset(&area.id)?;
        if active.is_none() && scroll.max_offset > 0.0 && stored >= scroll.max_offset {
            return Some((0, (area.id.clone(), Hold::End)));
        }
        let row = active.or_else(|| {
            let span = span(layout, place.list, runtime, input)?;
            reading_row(grid, &state.rows, span, input.scale_factor)
        })?;
        let rank = match active {
            Some(_) => 0,
            None if row < grid.total => 1,
            None => 2,
        };
        let hold = place.hold(state, (row, row), runtime, input.scale_factor)?;
        Some((rank, hold))
    });
    let mut holds: Vec<(u8, (WidgetId, Hold))> = lists.collect();
    holds.sort_by_key(|&(rank, _)| rank);
    holds.into_iter().map(|(_, hold)| hold).collect()
}

// ---------------------------------------------------------------------------------------------
// Dựng hàng
// ---------------------------------------------------------------------------------------------

/// `element` với chính nó và mọi hậu duệ bị vô hiệu (hàng và widget trong ô của nó).
fn disabled_tree<Msg>(mut element: Element<Msg>) -> Element<Msg> {
    let children = std::mem::take(element.children_mut());
    *element.children_mut() = children.into_iter().map(disabled_tree).collect();
    element.disabled(true)
}

/// Thay con của các danh sách ảo trong `windows` (theo thứ tự cây) bằng các hàng của dải, ngay trên `tree`; danh sách khác giữ con. Trả
/// các con cũ. Vô hiệu của danh sách được chép xuống hàng (hàng không thừa hưởng, xem `Element::disabled`). Lỗi thì `tree` như cũ.
pub(crate) fn fill<Msg>(
    tree: &mut Element<Msg>,
    windows: &[Window],
    calls: &mut VirtualCalls,
) -> Result<OldRows<Msg>, VirtualListError> {
    let mut old = OldRows::new();
    match fill_into(tree, windows, calls, &mut old) {
        Ok(()) => Ok(old),
        Err(e) => {
            old.restore(tree);
            Err(e)
        }
    }
}

fn fill_into<Msg>(
    tree: &mut Element<Msg>,
    windows: &[Window],
    calls: &mut VirtualCalls,
    old: &mut OldRows<Msg>,
) -> Result<(), VirtualListError> {
    let mut left = windows.iter().peekable();
    let mut nth = 0;
    let mut stack = vec![tree];
    while let Some(element) = stack.pop() {
        if left.peek().is_none() {
            break;
        }
        if let ElementKind::VirtualList(list) = element.kind() {
            if let Some(window) = left.next_if(|window| window.nth == nth) {
                let rows = build_rows(list, window, element.style_props().disabled, calls)?;
                old.replace(element, rows);
            }
            nth += 1;
            continue;
        }
        stack.extend(element.children_mut().iter_mut().rev());
    }
    Ok(())
}

fn build_rows<Msg>(
    list: &VirtualList<Msg>,
    window: &Window,
    disabled: bool,
    calls: &mut VirtualCalls,
) -> Result<Vec<Element<Msg>>, VirtualListError> {
    let mut selected = None;
    let mut rows = Vec::with_capacity(window.rows.len());
    for index in window.rows.clone() {
        debug_assert!(index < window.grid.total);
        let row = list.row.call(index);
        let key = list.key_of.call(index);
        calls.row += 1;
        calls.key_of += 1;
        if key != *row.key() {
            return Err(VirtualListError::KeyMismatch { index });
        }
        if row.is_selected() {
            selected = selected.or(Some(index));
        }
        let row = match row {
            VirtualRow::Content { key, content } => {
                list::entry(ListEntry::Content(key)).with_child(*content)
            }
            row => list::entry(row.into_entry()),
        };
        rows.push(if disabled { disabled_tree(row) } else { row });
    }
    debug_assert!(
        first_selected_fits(list, window, selected),
        "first_selected({:?}) không khớp các hàng {:?}: mục đang chọn đầu tiên trong chúng là {selected:?}",
        list.first_selected,
        window.rows,
    );
    Ok(rows)
}

/// `first_selected` khớp các hàng của `window`, trong đó hàng đang chọn đầu tiên là `selected`.
fn first_selected_fits<Msg>(
    list: &VirtualList<Msg>,
    window: &Window,
    selected: Option<usize>,
) -> bool {
    match list.first_selected.filter(|&at| at < window.grid.total) {
        None => selected.is_none(),
        Some(first) if window.rows.contains(&first) => selected == Some(first),
        Some(first) => selected.is_none_or(|at| first < at),
    }
}

// ---------------------------------------------------------------------------------------------
// Nguồn hàng cho bàn phím và mục hoạt động
// ---------------------------------------------------------------------------------------------

/// Các hàng của một danh sách ảo cho [`list::resolve_active`] và [`list::respond`]: đọc qua closure, không cần node.
pub(crate) struct VirtualRows<'a, Msg> {
    list: &'a VirtualList<Msg>,
    total: usize,
    /// Chỉ số của hàng hoạt động ở lần chốt gần nhất: nơi bắt đầu tìm khoá.
    hint: Option<usize>,
    calls: Cell<VirtualCalls>,
}

impl<'a, Msg> VirtualRows<'a, Msg> {
    /// Nguồn của `list` với trạng thái của đời node hiện tại; `None` (danh sách chưa được dựng hàng): không hàng nào.
    pub(crate) fn new(list: &'a VirtualList<Msg>, state: Option<&VirtualState>) -> Self {
        Self {
            list,
            total: state.map_or(0, |state| state.grid.total),
            hint: state.and_then(|state| state.active),
            calls: Cell::default(),
        }
    }

    /// Số lời gọi closure đã làm.
    pub(crate) fn calls(&self) -> VirtualCalls {
        self.calls.get()
    }

    fn count(&self, add: impl FnOnce(&mut VirtualCalls)) {
        let mut calls = self.calls.get();
        add(&mut calls);
        self.calls.set(calls);
    }

    /// `at` trong danh sách và có khoá `key`.
    fn is_at(&self, key: &Key, at: usize) -> bool {
        self.key_at(at).is_some_and(|found| found == *key)
    }

    fn key_at(&self, at: usize) -> Option<Key> {
        (at < self.total).then(|| {
            self.count(|calls| calls.key_of += 1);
            self.list.key_of.call(at)
        })
    }
}

impl<Msg: Clone> RowSource<Msg> for VirtualRows<'_, Msg> {
    fn len(&self) -> usize {
        self.total
    }

    fn key(&self, at: usize) -> Option<Key> {
        self.key_at(at)
    }

    fn facts(&self, at: usize) -> Option<Cow<'_, EntryFacts<Msg>>> {
        if at >= self.total {
            return None;
        }
        self.count(|calls| calls.row += 1);
        let row = self.list.row.call(at);
        let header = match &row {
            VirtualRow::Item { header, .. } => *header,
            VirtualRow::Header(_) | VirtualRow::Cells(_) | VirtualRow::Content { .. } => None,
        };
        let entry: ListEntry<Msg> = row.into_entry();
        let mut facts = EntryFacts::from(&entry);
        if let FactKind::Item { group, .. } = &mut facts.kind {
            *group = header.map_or(Group::None, Group::At);
        }
        Some(Cow::Owned(facts))
    }

    /// Chỉ số cũ, rồi `index_of` (kiểm lại bằng khoá), rồi quét từ chỉ số cũ ra hai phía.
    fn position(&self, key: &Key) -> Option<usize> {
        if let Some(hint) = self.hint.filter(|&hint| self.is_at(key, hint)) {
            return Some(hint);
        }
        if let Some(index_of) = &self.list.index_of
            && let Some(at) = index_of.call(key.clone())
            && self.is_at(key, at)
        {
            return Some(at);
        }
        let last = self.total.checked_sub(1)?;
        self.count(|calls| calls.scans += 1);
        let from = self.hint.unwrap_or(0).min(last);
        (0..=from.max(last - from)).find_map(|step| {
            let after = from.checked_add(step).filter(|&at| self.is_at(key, at));
            after.or_else(|| {
                let before = from.checked_sub(step).filter(|_| step > 0)?;
                self.is_at(key, before).then_some(before)
            })
        })
    }

    fn first_selected(&self) -> Option<usize> {
        self.list.first_selected.filter(|&at| at < self.total)
    }
}
