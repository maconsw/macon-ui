//! [`SplitPane`], [`Pane`], [`SplitSpec`], [`SplitAxis`]: mô tả của `ElementKind::SplitPane` và `ElementKind::Splitter`. Đường
//! dẫn công khai là `macon_ui::widgets::split::..`, nơi có hợp đồng về cỡ, kéo và phím.

use crate::callback::Callback;
use crate::components::Element;
use crate::id::Key;
pub use crate::layout_types::SplitAxis;

/// Tên loại của vùng chứa (`ElementKind::tag`).
pub(crate) const SPLIT_TAG: &str = "split_pane";
/// Tên loại của vạch (`ElementKind::tag`).
pub(crate) const SPLITTER_TAG: &str = "splitter";
/// Cỡ tối thiểu mặc định của một ô (dp).
pub(crate) const DEFAULT_MIN: f32 = 48.0;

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

/// Experimental: One pane of a [`SplitPane`]: content, size along the axis and minimum size.
///
/// The content always fills the pane: its `width`, `height`, `min_size`, `max_size` have no effect, and overflow is
/// clipped to the pane. The focus ring of a widget flush with the pane edge is drawn inside that edge, over the widget;
/// a padding of at least `controls.focus_ring_width` (2 dp) keeps it off the widget. If the app adds or removes panes,
/// set [`Element::with_key`] on the content so it keeps its state.
#[derive(Debug, Clone, PartialEq)]
pub struct Pane<Msg> {
    pub(crate) content: Element<Msg>,
    pub(crate) fact: PaneFact,
}

impl<Msg> Pane<Msg> {
    /// Experimental: A pane `size` dp wide (or tall), keeps its size when the window is resized.
    #[must_use]
    pub fn fixed(content: Element<Msg>, size: f32) -> Self {
        Self::sized(content, PaneSize::Fixed(size))
    }

    /// Experimental: A pane that shares the remainder with other `fill` panes by `weight`.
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

    /// Experimental: Minimum size (dp) of the pane, default 48. A pane gets smaller only when the container lacks room
    /// for every `min`.
    #[must_use]
    pub fn min(mut self, dp: f32) -> Self {
        self.fact.min = dp;
        self
    }
}

/// Experimental: Panes arranged along one axis, with a draggable divider between adjacent panes (see
/// [`crate::widgets::split`]).
#[derive(Debug, Clone, PartialEq)]
pub struct SplitPane<Msg> {
    pub(crate) axis: SplitAxis,
    pub(crate) panes: Vec<Pane<Msg>>,
    pub(crate) on_resize: Callback<Vec<f32>, Msg>,
    pub(crate) live: bool,
}

impl<Msg> SplitPane<Msg> {
    /// Experimental: Panes side by side (columns). `on_resize` receives the current dp size of **every** pane, in
    /// order.
    #[must_use]
    pub fn row(
        panes: Vec<Pane<Msg>>,
        on_resize: impl Fn(Vec<f32>) -> Msg + Send + Sync + 'static,
    ) -> Self {
        Self::along(SplitAxis::Row, panes, Callback::new(on_resize))
    }

    /// Experimental: Panes stacked vertically (rows). `on_resize` as in [`SplitPane::row`].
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

    /// Experimental: `true`: emits `on_resize` on every size change while dragging (one `view` each), for tables whose
    /// rows must follow the header. Default `false`: emits once on release; during the drag only layout is redone.
    #[must_use]
    pub fn live(mut self, yes: bool) -> Self {
        self.live = yes;
        self
    }
}

/// Experimental: Data of [`ElementKind::SplitPane`](crate::components::ElementKind::SplitPane), built by
/// [`Element::split_pane`]; the app does not read or build it directly.
#[derive(Debug, Clone, PartialEq)]
pub struct SplitSpec<Msg> {
    pub(crate) axis: SplitAxis,
    pub(crate) panes: Vec<PaneFact>,
    pub(crate) on_resize: Callback<Vec<f32>, Msg>,
    pub(crate) live: bool,
}

/// Experimental: Key of divider number `divider` (divider 0 is between pane 0 and pane 1) in the `split_pane` node
/// containing it, so the app can focus it with [`UiCx::focus`](crate::app::UiCx::focus).
#[must_use]
pub fn splitter_key(divider: usize) -> Key {
    Key::new(format!("macon.splitter.{divider}"))
}
