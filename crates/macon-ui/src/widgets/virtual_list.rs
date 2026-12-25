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
//! # Limitations
//!
//! - All rows have equal height, exactly `h` of [`RowHeight::Fixed`] (not following `controls.list_row_height`), no
//!   lower than `controls.min_target` (24 dp), and no lower than 1 dp even if the theme sets `min_target` smaller. The
//!   number of rows with nodes is therefore at most `⌈H / h⌉ + 3 + 2 × overscan` where `H` is the viewport height (not
//!   more than the window height): 21 at a 280 dp viewport with 28 dp rows and overscan 4, 811 at an 800 dp viewport if
//!   the theme lowers the floor to 1 dp.
//! - The whole list is at most [`MAX_DIMENSION`](crate::layouts::MAX_DIMENSION) tall: 357,142 rows of 28 dp. Rows after
//!   that are unreachable (End stops at the last reachable row).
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
//! redoes layout. Scrolling never calls `view`. The error contract is at `changes/U-VIRTUAL-LIST-design.md`, section
//! 5.1.

use std::borrow::Cow;
use std::cell::Cell;
use std::fmt;
use std::ops::Range;

use crate::components::kinds::split::SplitAxis;
use crate::components::kinds::virtual_list::{RowGrid, VIRTUAL_TAG};
use crate::components::{Element, ElementKind};
use crate::id::{Key, WidgetId};
use crate::layouts::{LayoutInput, LayoutNode, LayoutTree, Length, effective_offset};
use crate::runtime::{ResolvedTree, UiRuntime, elements};
use crate::widget_state::virtual_list::{VirtualCalls, VirtualState};
use crate::widgets::list::{self, EntryFacts, FactKind, Group, ListEntry, RowSource};

pub use crate::components::kinds::virtual_list::{RowHeight, VirtualList, VirtualRow};

impl<Msg> Element<Msg> {
    /// Experimental: Virtual list (see [`crate::widgets::virtual_list`]). Width `Fill(1.0)`, height
    /// `row count × row height`: put it in a `ScrollView` with a constrained height to scroll. Focusable (one Tab stop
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
}

impl fmt::Display for VirtualListError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::KeyMismatch { index } => {
                write!(f, "key_of({index}) differs from the key of row({index})")
            }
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
}

/// Dải hàng cho **mọi** danh sách ảo của `tree` (cây `view` vừa trả, chưa áp): dự đoán từ `layout` của khung trước.
pub(crate) fn predict<Msg>(
    tree: &ResolvedTree<'_, Msg>,
    layout: &LayoutTree,
    runtime: &UiRuntime,
    input: &LayoutInput<'_>,
) -> Vec<Window> {
    windows(tree, layout, runtime, input, |_, _| true)
}

/// Dải hàng cho các danh sách ảo của `tree` (cây đã áp) mà hàng thấy được theo `layout` và độ lệch cuộn hiện tại chưa có
/// node đủ. Rỗng: không phải dựng gì.
pub(crate) fn missing<Msg>(
    tree: &ResolvedTree<'_, Msg>,
    layout: &LayoutTree,
    runtime: &UiRuntime,
    input: &LayoutInput<'_>,
) -> Vec<Window> {
    windows(tree, layout, runtime, input, |built, seen| {
        !(seen.is_empty()
            || built.is_some_and(|b| b.rows.start <= seen.start && seen.end <= b.rows.end))
    })
}

/// Danh sách ảo nào của `tree` mà `wanted(hàng đang có, hàng thấy được)` thì kèm dải cần dựng: hàng thấy được nới
/// `overscan`. Cây không có danh sách ảo chỉ tốn một lượt so tên loại.
fn windows<Msg>(
    tree: &ResolvedTree<'_, Msg>,
    layout: &LayoutTree,
    runtime: &UiRuntime,
    input: &LayoutInput<'_>,
    wanted: impl Fn(Option<&VirtualState>, &Range<usize>) -> bool,
) -> Vec<Window> {
    let widgets = tree.widgets();
    if !widgets.iter().any(|widget| widget.tag == VIRTUAL_TAG) {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut nth = 0;
    // Danh sách ảo trong hàng của một danh sách ảo (widget trong ô) không có hàng nào: `fill` không đi vào các hàng nó dựng, nên
    // cũng không đếm ở đây.
    let mut outer: Option<&WidgetId> = None;
    for (widget, element) in widgets.iter().zip(elements(tree.root())) {
        let ElementKind::VirtualList(list) = element.kind() else {
            continue;
        };
        if outer.is_some_and(|outer| widget.id.is_descendant_of(outer)) {
            continue;
        }
        outer = Some(&widget.id);
        let grid = RowGrid::of(list, input.theme.controls.min_target);
        let seen = visible(layout, &widget.id, grid, runtime, input);
        if wanted(runtime.virtual_state(&widget.id), &seen) {
            out.push(Window {
                nth,
                id: widget.id.clone(),
                grid,
                rows: grid.widen(seen, list.effective_overscan()),
            });
        }
        nth += 1;
    }
    out
}

/// Các hàng của danh sách `id` sẽ thấy được nếu `layout` được tính lại với độ lệch cuộn **hiện có** trong `runtime` (nới một
/// pixel vật lý mỗi phía cho phép snap). Chính xác khi từ `layout` tới lượt tính lại chỉ có độ lệch cuộn và các hàng của danh
/// sách ảo đổi; ngoài ra là dự đoán. `layout` chưa có danh sách thì lấy các hàng đầu cao bằng cửa sổ.
///
/// Tổ tiên cuộn `A` dời mọi hậu duệ của nó, kể cả vùng nhìn của tổ tiên cuộn ở trong, lên phần độ lệch đổi của nó; vùng nhìn
/// của chính `A` chỉ dời theo các tổ tiên ngoài nó.
fn visible(
    layout: &LayoutTree,
    id: &WidgetId,
    grid: RowGrid,
    runtime: &UiRuntime,
    input: &LayoutInput<'_>,
) -> Range<usize> {
    let window = f64::from(input.viewport.height);
    let Some(list) = layout.get(id).filter(|node| node.tag == VIRTUAL_TAG) else {
        return grid.rows_between(0.0, window);
    };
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
    let (mut top, mut bottom) = (0.0, window);
    let mut moved = 0.0;
    for (view, delta) in views.into_iter().rev() {
        let y = f64::from(view.rect.origin.y) - moved;
        top = y.max(top);
        bottom = (y + f64::from(view.rect.size.height)).min(bottom);
        moved += delta;
    }
    if top >= bottom {
        return 0..0;
    }
    let origin = f64::from(list.content.origin.y) - moved;
    let pixel = 1.0 / f64::from(scale);
    grid.rows_between(top - origin - pixel, bottom - origin + pixel)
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

/// Thay con của các danh sách ảo trong `windows` (theo thứ tự cây) bằng các hàng của dải; danh sách khác giữ con. Vô hiệu của
/// danh sách được chép xuống hàng (hàng không thừa hưởng, xem `Element::disabled`). Lỗi thì `tree` dở dang: nơi gọi bỏ nó.
pub(crate) fn fill<Msg>(
    tree: &mut Element<Msg>,
    windows: &[Window],
    calls: &mut VirtualCalls,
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
                *element.children_mut() = rows;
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
        let row = list::entry(row.into_entry());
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
            VirtualRow::Header(_) | VirtualRow::Cells(_) => None,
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
