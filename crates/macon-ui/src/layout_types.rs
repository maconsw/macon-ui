//! Kiểu thuộc tính layout ([`Length`], [`Insets`], [`Align`], [`Justify`], [`LayoutProps`]), trần kích thước
//! [`MAX_DIMENSION`], trục chia [`SplitAxis`] và phép giao hình chữ nhật [`intersect`]: module lá, mọi tầng dùng được.
//!
//! Đường dẫn công khai của các kiểu là `macon_ui::layouts::..` (`layouts` re-export; riêng [`SplitAxis`] ở
//! `widgets::split` và `widgets::dock`); thuật toán layout ở
//! [`layouts`](crate::layouts).

use crate::engine::geometry::{Point, Rect, Size};

// ---------------------------------------------------------------------------------------------
// Kiểu layout dùng chung (thuật toán thật ở U3)
// ---------------------------------------------------------------------------------------------

/// Experimental: Size of a widget along one axis.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum Length {
    /// Fits the content (intrinsic size plus padding).
    Hug,
    /// Fixed (dp).
    Fixed(f32),
    /// Takes the parent's remaining space, by weight (≥ 0; U3 treats an invalid weight as 0).
    Fill(f32),
}

/// Experimental: The axis along which the panes of a [`SplitPane`](crate::widgets::split::SplitPane) and the two panes
/// of a split in a [`DockSpec`](crate::widgets::dock::DockSpec) are arranged. Public paths: `widgets::split` and
/// `widgets::dock`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum SplitAxis {
    /// Experimental: Panes side by side (columns); vertical divider, dragged left and right.
    Row,
    /// Experimental: Panes stacked (rows); horizontal divider, dragged up and down.
    Column,
}

impl SplitAxis {
    /// Toạ độ của `p` dọc trục này.
    pub(crate) fn along(self, p: Point) -> f32 {
        match self {
            Self::Row => p.x,
            Self::Column => p.y,
        }
    }

    /// Cỡ của `s` dọc trục này.
    pub(crate) fn extent(self, s: Size) -> f32 {
        match self {
            Self::Row => s.width,
            Self::Column => s.height,
        }
    }

    /// `p` dời `by` dọc trục này.
    pub(crate) fn shifted(self, p: Point, by: f32) -> Point {
        match self {
            Self::Row => Point::new(p.x + by, p.y),
            Self::Column => Point::new(p.x, p.y + by),
        }
    }
}

/// Experimental: Four-sided padding (dp).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[non_exhaustive]
pub struct Insets {
    /// Top side.
    pub top: f32,
    /// Right side.
    pub right: f32,
    /// Bottom side.
    pub bottom: f32,
    /// Left side.
    pub left: f32,
}

impl Insets {
    /// Experimental: No padding.
    pub const ZERO: Self = Self::all(0.0);

    /// Experimental: The same value on all four sides.
    pub const fn all(v: f32) -> Self {
        Self::new(v, v, v, v)
    }

    /// Experimental: `h` for left and right, `v` for top and bottom.
    pub const fn symmetric(h: f32, v: f32) -> Self {
        Self::new(v, h, v, h)
    }

    /// Experimental: In the order top, right, bottom, left (like CSS).
    pub const fn new(top: f32, right: f32, bottom: f32, left: f32) -> Self {
        Self {
            top,
            right,
            bottom,
            left,
        }
    }

    /// Tổng bề ngang (trái + phải).
    pub(crate) fn horizontal(&self) -> f32 {
        sane(self.left) + sane(self.right)
    }

    /// Tổng bề dọc (trên + dưới).
    pub(crate) fn vertical(&self) -> f32 {
        sane(self.top) + sane(self.bottom)
    }
}

/// Experimental: Alignment of children on the cross axis (horizontal, when the main axis is vertical).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum Align {
    /// Toward the start of the axis.
    #[default]
    Start,
    /// Center.
    Center,
    /// Toward the end of the axis.
    End,
    /// Stretches to the parent's full width.
    Stretch,
}

/// Experimental: Distribution of children along the main axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum Justify {
    /// Packed at the start.
    #[default]
    Start,
    /// Packed in the middle.
    Center,
    /// Packed at the end.
    End,
    /// Free space divided evenly between the children.
    SpaceBetween,
}

/// Experimental: Layout properties of an element (held at the [`Element`](crate::components::Element) level, set with
/// builders).
///
/// Defaults: `Hug`, `Hug`, `min = 0x0`, `max = ∞x∞`, no padding, `gap = 0`, `Start`, `Start`.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct LayoutProps {
    /// Horizontal size.
    pub width: Length,
    /// Vertical size.
    pub height: Length,
    /// Minimum size (dp).
    pub min: Size,
    /// Maximum size (dp); `∞` is unlimited.
    pub max: Size,
    /// Padding between the element edge and the content area.
    pub padding: Insets,
    /// Spacing between children (dp).
    pub gap: f32,
    /// Alignment of children on the cross axis.
    pub align: Align,
    /// Distribution of children along the main axis.
    pub justify: Justify,
    /// Scroll areas only: stay at the end while the content grows (see
    /// [`Element::follow_end`](crate::components::Element::follow_end)).
    pub follow_end: bool,
    /// Cuts the children at the edge of the element (see
    /// [`Element::clip_children`](crate::components::Element::clip_children)).
    pub clip_children: bool,
}

impl Default for LayoutProps {
    fn default() -> Self {
        Self {
            width: Length::Hug,
            height: Length::Hug,
            min: Size::new(0.0, 0.0),
            max: Size::new(f32::INFINITY, f32::INFINITY),
            padding: Insets::ZERO,
            gap: 0.0,
            align: Align::Start,
            justify: Justify::Start,
            follow_end: false,
            clip_children: false,
        }
    }
}

/// Experimental: Ceiling (dp) of every length, padding, spacing and viewport that [`layout`](crate::layouts::layout)
/// uses. Larger values are clamped down to this ceiling (a larger viewport is rejected), so accumulating the
/// lengths/coordinates of the tree never overflows to infinity; `layout` never emits a non-finite rect. 10 million dp
/// is many times larger than any real screen while `f32` still has about 1 dp of precision.
pub const MAX_DIMENSION: f32 = 1.0e7;

/// Số hữu hạn trong `[0, MAX_DIMENSION]`; giá trị không hợp lệ (NaN, vô cực) thành 0, giá trị quá lớn
/// bị kẹp về `MAX_DIMENSION`.
pub(crate) fn sane(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, MAX_DIMENSION)
    } else {
        0.0
    }
}

/// **Phép giao hình chữ nhật duy nhất của crate** (hit-test, clip, vùng thấy được, tab, ô nhập, vẽ danh sách đều dùng
/// hàm này; không nơi nào tự tính giao).
///
/// Theo từng trục: có phần chung (kể cả chỉ chạm cạnh) thì kết quả là phần chung. **Rời nhau** thì kết quả có kích thước
/// 0 theo trục đó và gốc theo trục đó là điểm của `a` gần `b` nhất (cạnh của `a` quay về phía `b`), nên giao rỗng luôn
/// có toạ độ xác định và **nằm trong `a`** (không bao giờ ở ngoài cả hai hình, khác với `max` của hai gốc). Vì vậy đưa
/// hình ràng buộc làm `a` thì giao rỗng vẫn nằm trong hình ràng buộc: `intersect(cửa sổ, vùng)` luôn là hình hữu hạn
/// trong cửa sổ. Hình rỗng không chứa điểm nào (`Rect::contains` nửa mở), nên hit-test và clip không đổi.
pub(crate) fn intersect(a: Rect, b: Rect) -> Rect {
    let axis = |a0: f32, a_len: f32, b0: f32, b_len: f32| {
        let a1 = a0 + a_len;
        let lo = a0.max(b0);
        let hi = a1.min(b0 + b_len);
        if hi >= lo {
            (lo, hi - lo)
        } else {
            (lo.min(a1).max(a0), 0.0)
        }
    };
    let (x, w) = axis(a.origin.x, a.size.width, b.origin.x, b.size.width);
    let (y, h) = axis(a.origin.y, a.size.height, b.origin.y, b.size.height);
    Rect::new(Point::new(x, y), Size::new(w, h))
}

/// Mép ngang của một cột bảng (U-TABLE): dp tuyệt đối, đã snap.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ColumnSpan {
    pub left: f32,
    pub right: f32,
    /// Chữ của ô căn mép phải.
    pub end: bool,
}
