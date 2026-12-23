//! [`SplitPane`], [`Pane`], [`SplitSpec`], [`SplitAxis`]: mô tả của `ElementKind::SplitPane` và `ElementKind::Splitter`. Đường
//! dẫn công khai là `macon_ui::widgets::split::..`, nơi có hợp đồng về cỡ, kéo và phím.

use crate::callback::Callback;
use crate::components::Element;
use crate::id::Key;

/// Tên loại của vùng chứa (`ElementKind::tag`).
pub(crate) const SPLIT_TAG: &str = "split_pane";
/// Tên loại của vạch (`ElementKind::tag`).
pub(crate) const SPLITTER_TAG: &str = "splitter";
/// Cỡ tối thiểu mặc định của một ô (dp).
pub(crate) const DEFAULT_MIN: f32 = 48.0;

/// Experimental: Trục mà các ô của [`SplitPane`] xếp theo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum SplitAxis {
    /// Experimental: Ô xếp ngang (các cột); vạch dọc, kéo trái phải.
    Row,
    /// Experimental: Ô xếp dọc (các hàng); vạch ngang, kéo lên xuống.
    Column,
}

/// Cỡ khai của một ô dọc trục.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum PaneSize {
    /// Cỡ theo dp.
    Fixed(f32),
    /// Trọng số chia phần còn lại.
    Fill(f32),
}

impl PaneSize {
    /// Số khai, bất kể loại.
    pub(crate) fn number(self) -> f32 {
        match self {
            Self::Fixed(v) | Self::Fill(v) => v,
        }
    }
}

/// Phần của một ô mà layout và dispatch cần (không có nội dung).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PaneFact {
    pub(crate) size: PaneSize,
    pub(crate) min: f32,
}

/// Experimental: Một ô của [`SplitPane`]: nội dung, cỡ dọc trục và cỡ tối thiểu.
///
/// Nội dung luôn đầy ô: `width`, `height`, `min_size`, `max_size` của nó không có tác dụng, và phần tràn bị cắt theo ô.
/// Vòng focus của một widget nằm sát mép ô cũng bị cắt ở mép đó, nên chừa padding ít nhất `controls.focus_ring_width`
/// (2 dp) quanh nội dung focus được. App thêm hay bớt ô thì đặt [`Element::with_key`] cho nội dung để nó giữ state.
#[derive(Debug, Clone, PartialEq)]
pub struct Pane<Msg> {
    pub(crate) content: Element<Msg>,
    pub(crate) fact: PaneFact,
}

impl<Msg> Pane<Msg> {
    /// Experimental: Ô rộng (hay cao) `size` dp, giữ cỡ khi cửa sổ đổi cỡ.
    #[must_use]
    pub fn fixed(content: Element<Msg>, size: f32) -> Self {
        Self::sized(content, PaneSize::Fixed(size))
    }

    /// Experimental: Ô chia phần còn lại với các ô `fill` khác theo trọng số `weight`.
    #[must_use]
    pub fn fill(content: Element<Msg>, weight: f32) -> Self {
        Self::sized(content, PaneSize::Fill(weight))
    }

    fn sized(content: Element<Msg>, size: PaneSize) -> Self {
        Self {
            content,
            fact: PaneFact {
                size,
                min: DEFAULT_MIN,
            },
        }
    }

    /// Experimental: Cỡ tối thiểu (dp) của ô, mặc định 48. Chỉ khi vùng chứa không đủ chỗ cho mọi `min` thì ô mới nhỏ hơn.
    #[must_use]
    pub fn min(mut self, dp: f32) -> Self {
        self.fact.min = dp;
        self
    }
}

/// Experimental: Các ô xếp theo một trục, giữa hai ô kề nhau có một vạch kéo được (xem [`crate::widgets::split`]).
#[derive(Debug, Clone, PartialEq)]
pub struct SplitPane<Msg> {
    pub(crate) axis: SplitAxis,
    pub(crate) panes: Vec<Pane<Msg>>,
    pub(crate) on_resize: Callback<Vec<f32>, Msg>,
    pub(crate) live: bool,
}

impl<Msg> SplitPane<Msg> {
    /// Experimental: Các ô xếp ngang (cột). `on_resize` nhận cỡ dp hiện tại của **mọi** ô, theo thứ tự.
    #[must_use]
    pub fn row(
        panes: Vec<Pane<Msg>>,
        on_resize: impl Fn(Vec<f32>) -> Msg + Send + Sync + 'static,
    ) -> Self {
        Self::along(SplitAxis::Row, panes, Callback::new(on_resize))
    }

    /// Experimental: Các ô xếp dọc (hàng). `on_resize` như ở [`SplitPane::row`].
    #[must_use]
    pub fn column(
        panes: Vec<Pane<Msg>>,
        on_resize: impl Fn(Vec<f32>) -> Msg + Send + Sync + 'static,
    ) -> Self {
        Self::along(SplitAxis::Column, panes, Callback::new(on_resize))
    }

    fn along(axis: SplitAxis, panes: Vec<Pane<Msg>>, on_resize: Callback<Vec<f32>, Msg>) -> Self {
        Self {
            axis,
            panes,
            on_resize,
            live: false,
        }
    }

    /// Experimental: `true`: phát `on_resize` ở mỗi lần cỡ đổi khi đang kéo (mỗi lần một `view`), cho bảng mà các hàng phải
    /// đi theo tiêu đề. Mặc định `false`: phát một lần khi nhả; trong lúc kéo chỉ layout lại.
    #[must_use]
    pub fn live(mut self, yes: bool) -> Self {
        self.live = yes;
        self
    }
}

/// Experimental: Dữ liệu của [`ElementKind::SplitPane`](crate::components::ElementKind::SplitPane), dựng bởi
/// [`Element::split_pane`]; app không đọc hay dựng trực tiếp.
#[derive(Debug, Clone, PartialEq)]
pub struct SplitSpec<Msg> {
    pub(crate) axis: SplitAxis,
    pub(crate) panes: Vec<PaneFact>,
    pub(crate) on_resize: Callback<Vec<f32>, Msg>,
    pub(crate) live: bool,
}

/// Experimental: Khoá của vạch thứ `divider` (vạch 0 nằm giữa ô 0 và ô 1) trong node `split_pane` chứa nó, để app focus nó
/// bằng [`UiCx::focus`](crate::app::UiCx::focus).
#[must_use]
pub fn splitter_key(divider: usize) -> Key {
    Key::new(format!("macon.splitter.{divider}"))
}
