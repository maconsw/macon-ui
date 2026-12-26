//! [`VirtualList`], [`VirtualRow`], [`RowHeight`]: mô tả của danh sách ảo (dữ liệu của `ElementKind::VirtualList`), và phép
//! hình học theo chỉ số hàng ([`RowGrid`]). Đường dẫn công khai của ba kiểu đầu là `macon_ui::widgets::virtual_list::..`.

use std::ops::Range;
use std::sync::Arc;

use crate::callback::Callback;
use crate::components::Element;
use crate::components::kinds::list::{ListEntry, ListHeader, ListItem};
use crate::components::kinds::table::TableRow;
use crate::id::Key;
use crate::layout_types::MAX_DIMENSION;

/// Tên loại của node `virtual_list` (`ElementKind::tag`).
pub(crate) const VIRTUAL_TAG: &str = "virtual_list";
/// Số hàng dựng thêm mỗi phía khi app không đặt.
const DEFAULT_OVERSCAN: usize = 4;
/// Số hàng dựng thêm tối đa mỗi phía.
const MAX_OVERSCAN: usize = 64;
/// Chiều cao hàng tối thiểu khi token `min_target` của theme không hợp lệ (dp, WCAG 2.5.8).
const FALLBACK_MIN_TARGET: f32 = 24.0;
/// Sàn chiều cao hàng thấp nhất được hỗ trợ (dp), dù `min_target` của theme nhỏ hơn: chặn số hàng có node theo chiều cao vùng
/// nhìn (bất biến I2: nhiều nhất `⌈H / h⌉ + 3 + 2 × overscan` hàng, `h ≥ 1`), thay vì theo số hàng của danh sách.
const MIN_ROW_FLOOR: f32 = 1.0;

/// Experimental: Row height of a [`VirtualList`].
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum RowHeight {
    /// Every row is exactly this many dp tall, clamped to the theme's `[controls.min_target, MAX_DIMENSION]`; a
    /// non-finite value becomes `controls.min_target`. The `controls.min_target` floor is no lower than 1 dp (if the
    /// theme sets it smaller the floor is 1 dp), and is 24 dp when that token is non-finite or not positive.
    Fixed(f32),
    /// Every row is as tall as its content at the width of the list, and at least 1 dp. The value is the height assumed
    /// for the rows that were never built (clamped like [`Fixed`](Self::Fixed)): it only affects the scroll bar, so a
    /// rough average is enough. See "Rows of different heights" in [`crate::widgets::virtual_list`].
    Estimated(f32),
}

/// Experimental: A row built by the `row` closure of a [`VirtualList`].
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum VirtualRow<Msg> {
    /// Group header row.
    Header(ListHeader<Msg>),
    /// Item.
    Item {
        /// Item.
        item: ListItem<Msg>,
        /// Header row index of the group containing the item (indented; ← jumps there, then collapses the group);
        /// `None` when the group has no header.
        header: Option<usize>,
    },
    /// Multi-cell row (U-TABLE), not part of a group.
    Cells(TableRow<Msg>),
    /// An element, for example a chat message; see [`VirtualRow::content`].
    Content {
        /// Key of the row.
        key: Key,
        /// The element, the only child of the row.
        content: Box<Element<Msg>>,
    },
}

impl<Msg> VirtualRow<Msg> {
    /// Experimental: A row that shows `content`, as wide as the list. With [`RowHeight::Estimated`] the row is as tall as
    /// `content`; with [`RowHeight::Fixed`] the part that does not fit is cut off.
    ///
    /// The row draws nothing itself, not even when it is hovered, and sends no message; the widgets in `content` work as
    /// usual. The arrow keys still move the active row and its focus ring.
    ///
    /// Exception: a virtual list or a `Table` inside `content` shows no rows, and
    /// [`UiApp::last_error`](crate::app::UiApp::last_error) reports it.
    pub fn content(key: impl Into<Key>, content: Element<Msg>) -> Self {
        Self::Content {
            key: key.into(),
            content: Box::new(content),
        }
    }

    /// Experimental: Key of the row.
    pub fn key(&self) -> &Key {
        match self {
            Self::Header(header) => &header.key,
            Self::Item { item, .. } => &item.key,
            Self::Cells(row) => &row.key,
            Self::Content { key, .. } => key,
        }
    }

    /// Mục đang chọn (tiêu đề nhóm không bao giờ "đang chọn").
    pub(crate) fn is_selected(&self) -> bool {
        match self {
            Self::Header(_) | Self::Content { .. } => false,
            Self::Item { item, .. } => item.selected,
            Self::Cells(row) => row.selected,
        }
    }

    /// Hàng `list_entry` mà nó được dựng thành; nội dung của `Content` bị bỏ (nơi dựng hàng lấy nó ra trước).
    pub(crate) fn into_entry(self) -> ListEntry<Msg> {
        match self {
            Self::Header(header) => ListEntry::Header(header),
            Self::Item { item, header } => ListEntry::Item {
                item,
                grouped: header.is_some(),
            },
            Self::Cells(row) => ListEntry::Cells(row),
            Self::Content { key, .. } => ListEntry::Content(key),
        }
    }
}

/// Experimental: Describes a virtual list: row count, row height, and two closures for the key and content of a row by
/// index (see [`Element::virtual_list`](crate::components::Element::virtual_list)).
#[derive(Debug, Clone, PartialEq)]
pub struct VirtualList<Msg> {
    pub(crate) total: usize,
    pub(crate) row_height: RowHeight,
    pub(crate) key_of: Callback<usize, Key>,
    pub(crate) row: Callback<usize, VirtualRow<Msg>>,
    pub(crate) overscan: usize,
    pub(crate) first_selected: Option<usize>,
    pub(crate) index_of: Option<Callback<Key, Option<usize>>>,
}

impl<Msg> VirtualList<Msg> {
    /// Experimental: A list of `total` rows. `key_of(i)` is the key of row `i`, `row(i)` is its content; `key_of(i)`
    /// must equal the key of `row(i)`. Both must be pure functions: they are also called outside `view` (when
    /// scrolling, on key presses).
    pub fn new(
        total: usize,
        row_height: RowHeight,
        key_of: impl Fn(usize) -> Key + Send + Sync + 'static,
        row: impl Fn(usize) -> VirtualRow<Msg> + Send + Sync + 'static,
    ) -> Self {
        Self {
            total,
            row_height,
            key_of: Callback::new(key_of),
            row: Callback::new(row),
            overscan: DEFAULT_OVERSCAN,
            first_selected: None,
            index_of: None,
        }
    }

    /// Experimental: Number of extra rows built on each side of the viewport (default 4, clamped to `[1, 64]`).
    #[must_use]
    pub fn overscan(mut self, rows: usize) -> Self {
        self.overscan = rows;
        self
    }

    /// Experimental: Index of the first selected item: where the active item starts, and where it returns when its row
    /// is removed. `None`, or an index outside the list, means nothing is selected.
    #[must_use]
    pub fn first_selected(mut self, index: Option<usize>) -> Self {
        self.first_selected = index;
        self
    }

    /// Experimental: How to find the index of a key. Without it, when a data change moves the active item, the list
    /// scans `key_of` to find it (at most `total` calls in one frame). Recommended when the list has over 50,000 rows
    /// or the data changes often. The result is verified with `key_of`; if wrong the list still scans.
    #[must_use]
    pub fn index_of(mut self, f: impl Fn(&Key) -> Option<usize> + Send + Sync + 'static) -> Self {
        self.index_of = Some(Callback::new(move |key: Key| f(&key)));
        self
    }

    /// Hàng cao theo nội dung của nó ([`RowHeight::Estimated`]).
    pub(crate) fn measures(&self) -> bool {
        matches!(self.row_height, RowHeight::Estimated(_))
    }

    /// Số hàng dựng thêm mỗi phía, đã kẹp.
    pub(crate) fn effective_overscan(&self) -> usize {
        self.overscan.clamp(1, MAX_OVERSCAN)
    }
}

/// Chiều cao của `row_height` với sàn `min_target` của theme, kẹp vào `[MIN_ROW_FLOOR, MAX_DIMENSION]`.
fn effective_height(row_height: RowHeight, min_target: f32) -> f32 {
    let floor = if min_target.is_finite() && min_target > 0.0 {
        min_target.clamp(MIN_ROW_FLOOR, MAX_DIMENSION)
    } else {
        FALLBACK_MIN_TARGET
    };
    let (RowHeight::Fixed(height) | RowHeight::Estimated(height)) = row_height;
    if height.is_finite() {
        height.clamp(floor, MAX_DIMENSION)
    } else {
        floor
    }
}

/// Chiều cao một hàng từ chiều cao `natural` của nội dung: lên tròn pixel vật lý, nên đỉnh của mọi hàng nằm trên lưới pixel và neo
/// của chỗ đang đọc không phải làm tròn; không thấp hơn `MIN_ROW_FLOOR`.
pub(crate) fn measured_height(natural: f32, scale: f32) -> f32 {
    // Chiều cao đã tròn mà lệch vì `f32` thì không được lên thêm một pixel.
    const SLACK: f32 = 0.01;
    ((natural * scale - SLACK).ceil() / scale).clamp(MIN_ROW_FLOOR, MAX_DIMENSION)
}

/// Row grid of a virtual list: the **effective** (clamped) row heights and row count. Every conversion between row index
/// and coordinate goes through here; computed in `f64`, clamped before converting to `usize`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RowGrid {
    /// Chiều cao mọi hàng (`table` là `None`), hay chiều cao ước lượng của hàng chưa dựng lần nào (dp), hữu hạn và dương.
    pub height: f32,
    /// Số hàng tới được. Hàng cao bằng nhau: `height × total ≤ MAX_DIMENSION`.
    pub total: usize,
    /// Chiều cao từng hàng của [`RowHeight::Estimated`], dài đúng `total`. Dùng chung giữa state, layout và dải cần dựng, chỉ
    /// chép khi có hàng đổi chiều cao.
    pub table: Option<Arc<RowTable>>,
}

impl RowGrid {
    /// Lưới của `list` với sàn chiều cao `min_target` của theme, kẹp vào `[MIN_ROW_FLOOR, MAX_DIMENSION]`. Danh sách đo chiều cao
    /// lấy bảng của `known` (lưới đã biết của cùng dữ liệu) khi nó có đúng số hàng, không thì mọi hàng cao bằng ước lượng.
    pub(crate) fn of<Msg>(list: &VirtualList<Msg>, min_target: f32, known: Option<&Self>) -> Self {
        let height = effective_height(list.row_height, min_target);
        let total = Self::reachable(list, min_target);
        if !list.measures() {
            return Self {
                height,
                total,
                table: None,
            };
        }
        let known = known.filter(|known| known.total == total);
        let table = known.and_then(|known| known.table.clone());
        Self {
            height,
            total,
            table: Some(table.unwrap_or_else(|| Arc::new(RowTable::new(vec![height; total])))),
        }
    }

    /// Số hàng tới được của `list` ([`RowGrid::total`]).
    pub(crate) fn reachable<Msg>(list: &VirtualList<Msg>, min_target: f32) -> usize {
        let least = if list.measures() {
            MIN_ROW_FLOOR
        } else {
            effective_height(list.row_height, min_target)
        };
        let fits = (f64::from(MAX_DIMENSION) / f64::from(least)).floor() as usize;
        list.total.min(fits)
    }

    /// Lưới của `next`, dữ liệu mới của danh sách đang có lưới `self`: hàng `i` cũ nay là hàng `i + shift`. Hàng thêm vào đầu hay
    /// cuối cao bằng ước lượng. Hàng chèn giữa chừng làm lệch chiều cao của vài hàng ở xa: đó chỉ là ước lượng cho thanh cuộn, vì
    /// mọi hàng có node đều được đo lại ở mỗi lượt layout.
    pub(crate) fn moved<Msg>(
        &self,
        next: &VirtualList<Msg>,
        min_target: f32,
        shift: isize,
    ) -> Self {
        let Some(old) = self.table.as_ref().filter(|_| next.measures()) else {
            return Self::of(next, min_target, None);
        };
        let height = effective_height(next.row_height, min_target);
        let total = Self::reachable(next, min_target);
        let mut table = Arc::clone(old);
        if shift != 0 {
            let added = shift.max(0).unsigned_abs().min(total);
            let gone = shift.min(0).unsigned_abs().min(old.heights.len());
            let mut heights = Vec::with_capacity(total.max(added + old.heights.len() - gone));
            heights.resize(added, height);
            heights.extend_from_slice(&old.heights[gone..]);
            heights.resize(total, height);
            table = Arc::new(RowTable::new(heights));
        } else if old.heights.len() != total {
            Arc::make_mut(&mut table).resize(total, height);
        }
        Self {
            height,
            total,
            table: Some(table),
        }
    }

    /// Ghi chiều cao vừa đo của các hàng từ `start`.
    pub(crate) fn measured(&mut self, start: usize, heights: impl Iterator<Item = f32>) {
        let Some(table) = &mut self.table else {
            return;
        };
        for (at, height) in (start..self.total).zip(heights) {
            if table.heights[at] != height {
                Arc::make_mut(table).set(at, height);
            }
        }
    }

    /// Chiều cao của cả danh sách (dp).
    pub(crate) fn extent(&self) -> f32 {
        self.top(self.total).min(f64::from(MAX_DIMENSION)) as f32
    }

    /// Chiều cao của hàng `at < total` (dp).
    pub(crate) fn height_of(&self, at: usize) -> f32 {
        let table = self.table.as_ref();
        table.map_or(self.height, |table| table.heights[at])
    }

    /// Toạ độ đỉnh của hàng `at ≤ total` so với đỉnh danh sách (dp).
    pub(crate) fn top(&self, at: usize) -> f64 {
        match &self.table {
            Some(table) => table.top(at),
            None => at as f64 * f64::from(self.height),
        }
    }

    /// Các hàng giao khoảng dọc `[top, bottom)` (dp, so với đỉnh danh sách).
    pub(crate) fn rows_between(&self, top: f64, bottom: f64) -> Range<usize> {
        if top.is_nan() || bottom.is_nan() {
            return 0..0;
        }
        let (top, bottom) = (top.max(0.0), bottom.min(self.top(self.total)));
        if top >= bottom {
            return 0..0;
        }
        let (start, end) = match &self.table {
            Some(table) => {
                let last = table.rows_above(bottom);
                (
                    table.rows_above(top),
                    last + usize::from(table.top(last) < bottom),
                )
            }
            None => {
                let height = f64::from(self.height);
                (
                    (top / height).floor() as usize,
                    (bottom / height).ceil() as usize,
                )
            }
        };
        start..end.min(self.total)
    }

    /// `rows` nới thêm `overscan` hàng mỗi phía, trong `[0, total)`; rỗng thì vẫn rỗng.
    pub(crate) fn widen(&self, rows: Range<usize>, overscan: usize) -> Range<usize> {
        if rows.is_empty() {
            return 0..0;
        }
        rows.start.saturating_sub(overscan)..rows.end.saturating_add(overscan).min(self.total)
    }
}

/// Chiều cao các hàng và tổng của chúng (cây Fenwick, 12 byte mỗi hàng): đọc đỉnh một hàng, tìm hàng theo toạ độ, đổi một hàng và
/// thêm bớt ở cuối đều O(log n); dựng lại cả bảng O(n).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RowTable {
    heights: Vec<f32>,
    /// `sums[i - 1]` là tổng của `lowbit(i)` hàng kết thúc ở hàng `i - 1`.
    sums: Vec<f64>,
}

/// Bit thấp nhất của `i > 0`.
fn lowbit(i: usize) -> usize {
    i.isolate_lowest_one()
}

impl RowTable {
    fn new(heights: Vec<f32>) -> Self {
        let mut sums: Vec<f64> = heights.iter().copied().map(f64::from).collect();
        for i in 1..=sums.len() {
            let up = i + lowbit(i);
            if up <= sums.len() {
                sums[up - 1] += sums[i - 1];
            }
        }
        Self { heights, sums }
    }

    /// Tổng chiều cao của `at` hàng đầu.
    fn top(&self, at: usize) -> f64 {
        let mut i = at.min(self.sums.len());
        let mut sum = 0.0;
        while i > 0 {
            sum += self.sums[i - 1];
            i -= lowbit(i);
        }
        sum
    }

    /// Số hàng nằm trọn phía trên toạ độ `y`: `i` lớn nhất mà `top(i) ≤ y`.
    fn rows_above(&self, y: f64) -> usize {
        let mut at = 0;
        let mut left = y;
        let mut step = self.sums.len().checked_ilog2().map_or(0, |bits| 1 << bits);
        while step > 0 {
            if let Some(&sum) = self.sums.get(at + step - 1)
                && sum <= left
            {
                at += step;
                left -= sum;
            }
            step /= 2;
        }
        at
    }

    fn set(&mut self, at: usize, height: f32) {
        let by = f64::from(height) - f64::from(self.heights[at]);
        self.heights[at] = height;
        let mut i = at + 1;
        while i <= self.sums.len() {
            self.sums[i - 1] += by;
            i += lowbit(i);
        }
    }

    /// Còn `total` hàng: bỏ bớt ở cuối hay thêm hàng cao `height`.
    fn resize(&mut self, total: usize, height: f32) {
        self.heights.truncate(total);
        self.sums.truncate(total);
        while self.heights.len() < total {
            let i = self.heights.len() + 1;
            let inside = self.top(i - 1) - self.top(i - lowbit(i));
            self.heights.push(height);
            self.sums.push(inside + f64::from(height));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(total: usize, height: f32) -> VirtualList<()> {
        VirtualList::new(
            total,
            RowHeight::Fixed(height),
            |i| Key::new(format!("k{i}")),
            |i| VirtualRow::Item {
                item: ListItem::new(format!("k{i}"), "x", ()),
                header: None,
            },
        )
    }

    fn grid(total: usize, height: f32) -> RowGrid {
        RowGrid::of(&list(total, height), 24.0, None)
    }

    #[test]
    fn heights_are_clamped_to_the_target_size_and_the_layout_limit() {
        for bad in [
            0.0,
            -5.0,
            10.0,
            23.999,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            assert_eq!(grid(10, bad).height, 24.0, "Fixed({bad})");
        }
        assert_eq!(grid(10, 24.0).height, 24.0);
        assert_eq!(grid(10, 40.5).height, 40.5);
        let huge = grid(10, 1.0e9);
        assert_eq!((huge.height, huge.total), (MAX_DIMENSION, 1));
        // Theme hỏng không tạo hàng cao 0.
        for target in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert_eq!(
                RowGrid::of(&list(10, 1.0), target, None).height,
                24.0,
                "{target}"
            );
        }
    }

    #[test]
    fn a_theme_floor_below_one_dp_is_raised_to_one_dp() {
        for target in [f32::MIN_POSITIVE, 1.0e-30, 0.5, 0.999] {
            for height in [f32::MIN_POSITIVE, 0.25, 0.0, -1.0, f32::NAN, f32::INFINITY] {
                let g = RowGrid::of(&list(100_000, height), target, None);
                assert_eq!(g.height, 1.0, "min_target {target}, Fixed({height})");
            }
        }
        // Ca của Codex uvlist-r1 #5: trước đây mọi 100.000 hàng giao vùng nhìn 280 dp.
        let g = RowGrid::of(&list(100_000, f32::MIN_POSITIVE), f32::MIN_POSITIVE, None);
        assert_eq!(g.rows_between(0.0, 280.0), 0..280);
        // Sàn của theme từ 1 dp trở lên được giữ, kể cả dưới 24.
        assert_eq!(RowGrid::of(&list(10, 0.5), 12.0, None).height, 12.0);
        assert_eq!(RowGrid::of(&list(10, 1.5), 1.0, None).height, 1.5);
        assert_eq!(RowGrid::of(&list(10, 0.5), 1.0, None).height, 1.0);
    }

    #[test]
    fn totals_are_clamped_so_the_list_fits_the_layout_limit() {
        assert_eq!(grid(usize::MAX, 28.0).total, 357_142);
        assert_eq!(grid(usize::MAX, 24.0).total, 416_666);
        assert_eq!(grid(10_000, 28.0).total, 10_000);
        assert_eq!(grid(0, 28.0).total, 0);
        assert!(grid(usize::MAX, 28.0).extent() <= MAX_DIMENSION);
        assert_eq!(grid(10_000, 28.0).extent(), 280_000.0);
        assert_eq!(grid(10_000, 28.0).top(9_000), 252_000.0);
    }

    #[test]
    fn range_math_saturates_at_zero_and_at_total() {
        let g = grid(100, 28.0);
        assert_eq!(g.rows_between(0.0, 280.0), 0..10);
        assert_eq!(g.rows_between(27.9, 28.1), 0..2);
        assert_eq!(g.rows_between(28.0, 56.0), 1..2);
        assert_eq!(g.rows_between(-500.0, 28.0), 0..1);
        assert_eq!(g.rows_between(2_780.0, 9_999.0), 99..100);
        for (top, bottom) in [
            (-100.0, -1.0),
            (2_800.0, 9_999.0),
            (50.0, 50.0),
            (60.0, 10.0),
            (f64::NAN, f64::NAN),
        ] {
            assert!(g.rows_between(top, bottom).is_empty(), "{top}..{bottom}");
        }
        assert_eq!(g.rows_between(f64::NEG_INFINITY, f64::INFINITY), 0..100);
        assert!(grid(0, 28.0).rows_between(0.0, 280.0).is_empty());
        assert_eq!(g.widen(0..10, 64), 0..74);
        assert_eq!(g.widen(90..100, 64), 26..100);
        assert_eq!(g.widen(50..51, usize::MAX), 0..100);
        assert!(g.widen(50..50, 64).is_empty(), "rỗng thì không nới");
    }

    #[test]
    fn overscan_is_clamped_between_one_and_sixty_four() {
        let l = list(10, 28.0);
        assert_eq!(l.effective_overscan(), 4);
        assert_eq!(l.clone().overscan(0).effective_overscan(), 1);
        assert_eq!(l.clone().overscan(7).effective_overscan(), 7);
        assert_eq!(l.overscan(usize::MAX).effective_overscan(), 64);
    }

    /// Danh sách đo chiều cao, mỗi hàng ước lượng cao 40.
    fn estimated(total: usize) -> VirtualList<()> {
        VirtualList {
            row_height: RowHeight::Estimated(40.0),
            ..list(total, 40.0)
        }
    }

    /// So `grid` với phép cộng thẳng trên `heights`: đỉnh từng hàng, và dải hàng của các khoảng quanh mọi mép hàng.
    fn same_as(grid: &RowGrid, heights: &[f32]) {
        assert_eq!(grid.total, heights.len());
        let mut tops = vec![0.0];
        for (at, &height) in heights.iter().enumerate() {
            assert_eq!(grid.height_of(at), height, "hàng {at}");
            tops.push(tops[at] + f64::from(height));
        }
        for (at, &top) in tops.iter().enumerate() {
            assert_eq!(grid.top(at), top, "đỉnh {at}");
        }
        for &edge in &tops {
            for (top, bottom) in [
                (edge, edge + 1.0),
                (edge - 0.5, edge + 0.5),
                (edge - 300.0, edge),
                (edge, f64::INFINITY),
            ] {
                let hit = |at: &usize| tops[*at] < bottom && tops[*at + 1] > top;
                let want: Vec<usize> = (0..heights.len()).filter(hit).collect();
                let got: Vec<usize> = grid.rows_between(top, bottom).collect();
                assert_eq!(got, want, "[{top}, {bottom})");
            }
        }
    }

    #[test]
    fn a_table_of_heights_agrees_with_plain_sums() {
        for total in [0, 1, 2, 3, 7, 8, 9, 31, 64, 100] {
            let mut grid = RowGrid::of(&estimated(total), 24.0, None);
            let mut heights = vec![40.0; total];
            same_as(&grid, &heights);
            // Đổi từng nhóm hàng, kể cả hàng cuối; phần đo tràn quá cuối bị bỏ.
            for (start, height) in [
                (0, 1.0),
                (total / 2, 130.5),
                (total.saturating_sub(2), 72.25),
            ] {
                grid.measured(start, [height; 3].into_iter());
                heights
                    .iter_mut()
                    .skip(start)
                    .take(3)
                    .for_each(|h| *h = height);
                same_as(&grid, &heights);
            }
            // Thêm bớt ở cuối rồi ở đầu.
            for (next, shift) in [
                (total + 5, 0),
                (total.saturating_sub(3), 0),
                (total + 4, 7),
                (total, -4),
                (total + 1, 1),
            ] {
                grid = grid.moved(&estimated(next), 24.0, shift);
                let gone = shift.min(0).unsigned_abs().min(heights.len());
                heights.drain(..gone);
                heights.splice(0..0, vec![40.0; shift.max(0).unsigned_abs()]);
                heights.resize(next, 40.0);
                same_as(&grid, &heights);
            }
        }
    }

    #[test]
    fn a_measured_grid_is_kept_only_for_the_same_number_of_rows() {
        let mut known = RowGrid::of(&estimated(10), 24.0, None);
        known.measured(2, [100.0].into_iter());
        let same = RowGrid::of(&estimated(10), 24.0, Some(&known));
        assert_eq!(same.height_of(2), 100.0);
        let other = RowGrid::of(&estimated(11), 24.0, Some(&known));
        assert_eq!(other.height_of(2), 40.0);
        // Đổi sang hàng cao bằng nhau: không còn bảng.
        assert_eq!(known.moved(&list(10, 28.0), 24.0, 0), grid(10, 28.0));
        // Ngược lại: chưa đo hàng nào.
        let fresh = grid(10, 28.0).moved(&estimated(10), 24.0, 3);
        assert_eq!(fresh.top(10), 400.0);
    }

    #[test]
    fn measured_heights_are_whole_pixels_and_never_zero() {
        assert_eq!(measured_height(20.0, 1.0), 20.0);
        assert_eq!(measured_height(20.2, 1.0), 21.0);
        assert_eq!(measured_height(20.2, 2.0), 20.5);
        assert_eq!(measured_height(20.004, 1.0), 20.0, "lệch vì f32");
        assert_eq!(measured_height(0.0, 1.0), MIN_ROW_FLOOR);
        assert_eq!(measured_height(f32::INFINITY, 1.0), MAX_DIMENSION);
    }
}
