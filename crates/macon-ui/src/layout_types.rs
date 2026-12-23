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

/// Experimental: Kích thước của một widget theo một trục.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum Length {
    /// Vừa nội dung (kích thước nội tại cộng padding).
    Hug,
    /// Cố định (dp).
    Fixed(f32),
    /// Chiếm phần còn lại của cha, theo trọng số (≥ 0; trọng số không hợp lệ được U3 coi là 0).
    Fill(f32),
}

/// Experimental: Trục mà các ô của [`SplitPane`](crate::widgets::split::SplitPane) và hai ô của một chia trong
/// [`DockSpec`](crate::widgets::dock::DockSpec) xếp theo. Đường dẫn công khai: `widgets::split` và `widgets::dock`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum SplitAxis {
    /// Experimental: Ô xếp ngang (các cột); vạch dọc, kéo trái phải.
    Row,
    /// Experimental: Ô xếp dọc (các hàng); vạch ngang, kéo lên xuống.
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

/// Experimental: Khoảng đệm bốn cạnh (dp).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[non_exhaustive]
pub struct Insets {
    /// Cạnh trên.
    pub top: f32,
    /// Cạnh phải.
    pub right: f32,
    /// Cạnh dưới.
    pub bottom: f32,
    /// Cạnh trái.
    pub left: f32,
}

impl Insets {
    /// Experimental: Không đệm.
    pub const ZERO: Self = Self::all(0.0);

    /// Experimental: Cùng một giá trị cả bốn cạnh.
    pub const fn all(v: f32) -> Self {
        Self::new(v, v, v, v)
    }

    /// Experimental: `h` cho trái và phải, `v` cho trên và dưới.
    pub const fn symmetric(h: f32, v: f32) -> Self {
        Self::new(v, h, v, h)
    }

    /// Experimental: Theo thứ tự trên, phải, dưới, trái (như CSS).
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

/// Experimental: Căn con theo trục phụ (ngang, khi trục chính là dọc).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum Align {
    /// Về đầu trục.
    #[default]
    Start,
    /// Giữa.
    Center,
    /// Về cuối trục.
    End,
    /// Giãn hết bề rộng của cha.
    Stretch,
}

/// Experimental: Phân bố con theo trục chính.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum Justify {
    /// Dồn về đầu.
    #[default]
    Start,
    /// Dồn về giữa.
    Center,
    /// Dồn về cuối.
    End,
    /// Chia đều khoảng trống giữa các con.
    SpaceBetween,
}

/// Experimental: Thuộc tính layout của một phần tử (nằm ở cấp [`Element`](crate::components::Element), đặt bằng builder).
///
/// Mặc định: `Hug`, `Hug`, `min = 0x0`, `max = ∞x∞`, không padding, `gap = 0`, `Start`, `Start`.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct LayoutProps {
    /// Kích thước theo chiều ngang.
    pub width: Length,
    /// Kích thước theo chiều dọc.
    pub height: Length,
    /// Kích thước tối thiểu (dp).
    pub min: Size,
    /// Kích thước tối đa (dp); `∞` là không giới hạn.
    pub max: Size,
    /// Khoảng đệm giữa mép phần tử và vùng nội dung.
    pub padding: Insets,
    /// Khoảng cách giữa các con (dp).
    pub gap: f32,
    /// Căn con theo trục phụ.
    pub align: Align,
    /// Phân bố con theo trục chính.
    pub justify: Justify,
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
        }
    }
}

/// Experimental: Trần (dp) của mọi chiều dài, khoảng đệm, khoảng cách và viewport mà [`layout`](crate::layouts::layout) dùng.
/// Giá trị lớn hơn bị kẹp xuống trần này (viewport lớn hơn bị từ chối), nên cộng dồn độ dài/toạ độ của
/// cây không bao giờ tràn thành vô cực; `layout` không bao giờ phát ra rect không hữu hạn. 10 triệu dp
/// lớn hơn mọi màn hình thật nhiều lần mà `f32` vẫn còn độ chính xác cỡ 1 dp.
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
