//! [`VirtualList`], [`VirtualRow`], [`RowHeight`]: mô tả của danh sách ảo (dữ liệu của `ElementKind::VirtualList`), và phép
//! hình học theo chỉ số hàng ([`RowGrid`]). Đường dẫn công khai của ba kiểu đầu là `macon_ui::widgets::virtual_list::..`.

use std::ops::Range;

use crate::callback::Callback;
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
}

impl<Msg> VirtualRow<Msg> {
    /// Experimental: Key of the row.
    pub fn key(&self) -> &Key {
        match self {
            Self::Header(header) => &header.key,
            Self::Item { item, .. } => &item.key,
            Self::Cells(row) => &row.key,
        }
    }

    /// Mục đang chọn (tiêu đề nhóm không bao giờ "đang chọn").
    pub(crate) fn is_selected(&self) -> bool {
        match self {
            Self::Header(_) => false,
            Self::Item { item, .. } => item.selected,
            Self::Cells(row) => row.selected,
        }
    }

    /// Hàng `list_entry` mà nó được dựng thành.
    pub(crate) fn into_entry(self) -> ListEntry<Msg> {
        match self {
            Self::Header(header) => ListEntry::Header(header),
            Self::Item { item, header } => ListEntry::Item {
                item,
                grouped: header.is_some(),
            },
            Self::Cells(row) => ListEntry::Cells(row),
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

    /// Số hàng dựng thêm mỗi phía, đã kẹp.
    pub(crate) fn effective_overscan(&self) -> usize {
        self.overscan.clamp(1, MAX_OVERSCAN)
    }
}

/// Row grid of a virtual list: the **effective** (clamped) row height and row count. Every conversion between row index
/// and coordinate goes through here; computed in `f64`, clamped before converting to `usize`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct RowGrid {
    /// Chiều cao một hàng (dp), hữu hạn và dương.
    pub height: f32,
    /// Số hàng tới được: `height × total ≤ MAX_DIMENSION`.
    pub total: usize,
}

impl RowGrid {
    /// Lưới của `list` với sàn chiều cao `min_target` của theme, kẹp vào `[MIN_ROW_FLOOR, MAX_DIMENSION]`.
    pub(crate) fn of<Msg>(list: &VirtualList<Msg>, min_target: f32) -> Self {
        let floor = if min_target.is_finite() && min_target > 0.0 {
            min_target.clamp(MIN_ROW_FLOOR, MAX_DIMENSION)
        } else {
            FALLBACK_MIN_TARGET
        };
        let RowHeight::Fixed(height) = list.row_height;
        let height = if height.is_finite() {
            height.clamp(floor, MAX_DIMENSION)
        } else {
            floor
        };
        let fits = (f64::from(MAX_DIMENSION) / f64::from(height)).floor() as usize;
        Self {
            height,
            total: list.total.min(fits),
        }
    }

    /// Chiều cao của cả danh sách (dp).
    pub(crate) fn extent(&self) -> f32 {
        self.top(self.total) as f32
    }

    /// Toạ độ đỉnh của hàng `at` so với đỉnh danh sách (dp).
    pub(crate) fn top(&self, at: usize) -> f64 {
        at as f64 * f64::from(self.height)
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
        let height = f64::from(self.height);
        let start = (top / height).floor() as usize;
        let end = (bottom / height).ceil() as usize;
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
        RowGrid::of(&list(total, height), 24.0)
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
            assert_eq!(RowGrid::of(&list(10, 1.0), target).height, 24.0, "{target}");
        }
    }

    #[test]
    fn a_theme_floor_below_one_dp_is_raised_to_one_dp() {
        for target in [f32::MIN_POSITIVE, 1.0e-30, 0.5, 0.999] {
            for height in [f32::MIN_POSITIVE, 0.25, 0.0, -1.0, f32::NAN, f32::INFINITY] {
                let g = RowGrid::of(&list(100_000, height), target);
                assert_eq!(g.height, 1.0, "min_target {target}, Fixed({height})");
            }
        }
        // Ca của Codex uvlist-r1 #5: trước đây mọi 100.000 hàng giao vùng nhìn 280 dp.
        let g = RowGrid::of(&list(100_000, f32::MIN_POSITIVE), f32::MIN_POSITIVE);
        assert_eq!(g.rows_between(0.0, 280.0), 0..280);
        // Sàn của theme từ 1 dp trở lên được giữ, kể cả dưới 24.
        assert_eq!(RowGrid::of(&list(10, 0.5), 12.0).height, 12.0);
        assert_eq!(RowGrid::of(&list(10, 1.5), 1.0).height, 1.5);
        assert_eq!(RowGrid::of(&list(10, 0.5), 1.0).height, 1.0);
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
}
