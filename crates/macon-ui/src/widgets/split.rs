//! `SplitPane` (experimental, U-SPLIT): several columns or rows, with a draggable divider between adjacent panes to
//! resize them.
//!
//! [`Element::split_pane`] takes a [`SplitPane`]: the [`Pane`]s in order and an `on_resize` message. Each pane has a
//! declared size (`Pane::fixed`: dp; `Pane::fill`: a weight sharing the remainder) and a minimum size. Nest a
//! `SplitPane` inside a pane to have columns within rows. A multi-row table with draggable columns:
//! [`crate::widgets::table`].
//!
//! ```
//! use macon_ui::components::Element;
//! use macon_ui::widgets::split::{Pane, SplitPane};
//!
//! #[derive(Debug, Clone, PartialEq)]
//! enum Msg {
//!     Cols(Vec<f32>),
//! }
//! // The app keeps `cols`, initialized to `vec![220.0, 1.0, 280.0]`; `update`: `Msg::Cols(cols) => self.cols = cols`.
//! let cols = [220.0, 1.0, 280.0];
//! let view: Element<Msg> = Element::split_pane(SplitPane::row(
//!     vec![
//!         Pane::fixed(Element::label("Folders"), cols[0]).min(160.0),
//!         Pane::fill(Element::label("Files"), cols[1]).min(240.0),
//!         Pane::fixed(Element::label("Details"), cols[2]).min(200.0),
//!     ],
//!     Msg::Cols,
//! ));
//! assert_eq!(view.children().len(), 5, "three panes and two dividers");
//! ```
//!
//! # Size contract
//!
//! The app keeps the sizes. `on_resize` delivers the **current dp size of every pane**, in order; the app passes them
//! straight back into `Pane::fixed` and `Pane::fill` (with `fill`, dp used as weights gives exactly that size). When
//! the window is smaller than the total size the panes shrink from the last one, first down to `min`, but **nothing**
//! is emitted, so enlarging again restores the previous sizes. With no `fill` pane the last pane takes the remainder:
//! the panes always cover the container.
//!
//! Because every change reports the **currently visible** size of every pane, dragging while the window is shrunk
//! makes the shrunk sizes of the other panes the sizes the app keeps: enlarging again does not return them to their
//! pre-shrink sizes.
//!
//! A container that is as tall (or wide) as its content along its axis (`Length::Hug`, for example inside a
//! `ScrollView`) should only use `fixed` panes: the natural size counts a `fill` pane as `min`, because a weight is
//! not dp, so a `fill` pane cannot keep the size just dragged and the panes jump on release. A `fill` pane with `min`
//! 0 that is dragged to 0 gets weight 0 too, and the surplus on enlarging goes to the last pane: give it a positive
//! `min`.
//!
//! # Mouse
//!
//! Dragging a divider only changes the two adjacent panes, and no pane goes below `min`. While dragging, the UI keeps
//! temporary sizes and only relayouts: `view` does not run. `on_resize` fires once on release if the sizes changed;
//! with [`SplitPane::live`] it fires on every size change. If the app ignores the message, the old sizes reappear. A
//! drag is abandoned, emitting nothing, when the window loses focus, a modal opens, the container is disabled, or the
//! pane count changes. Pressing a divider does not take focus from the input being typed in. If the wheel scrolls a
//! `ScrollView` containing a horizontal divider while dragging, the divider still follows the pointer, so the size
//! changes further by exactly the amount just scrolled.
//!
//! # Keyboard
//!
//! A divider is a Tab stop, between its two panes; the app moves focus to it with [`splitter_key`]. ←/→ (columns) or
//! ↑/↓ (rows) move 16 dp, Home/End go to the two limits; holding a key keeps moving. Each move fires `on_resize`
//! immediately; at a limit nothing fires. While dragging with the mouse, keys do nothing.
//!
//! # Hit area and padding
//!
//! A divider is `Theme::controls.splitter_size` thick, 8 dp by default: smaller than the 24 dp of WCAG 2.5.8.
//! [`audit_targets`](crate::testing::audit_targets) accepts this thickness as a project exception; an app that must
//! meet 2.5.8 raises the token to 24.
//!
//! Each pane clips its content. The focus ring lies **outside** the widget; for a widget flush with the pane edge it is
//! drawn inside that edge, over the widget. To keep it off the widget, give the pane content a `padding` of at least
//! `Theme::controls.focus_ring_width`.
//!
//! # A table with draggable columns
//!
//! For a text-only table use [`crate::widgets::table`]. The hand-built way below is for small tables with widgets in
//! cells.
//!
//! The header is a `split_pane`, each row is an `Element::row` reusing the header's sizes (full code in
//! `examples/split.rs`):
//!
//! ```
//! use macon_ui::components::Element;
//! use macon_ui::engine::geometry::Size;
//! use macon_ui::layouts::Length;
//! use macon_ui::themes::Theme;
//! use macon_ui::widgets::split::{Pane, SplitPane};
//!
//! let (cols, min) = ([1.0, 120.0], 64.0);
//! let header = SplitPane::row(
//!     vec![
//!         Pane::fill(Element::label("Name"), cols[0]).min(min),
//!         Pane::fixed(Element::label("Size"), cols[1]).min(min),
//!     ],
//!     |cols| cols,
//! );
//! let header: Element<Vec<f32>> = Element::split_pane(header.live(true)).height(Length::Hug);
//! let cell = |text, width| {
//!     let text = Element::label(text).wrap(false);
//!     Element::scroll_view(vec![text]).width(width).min_size(Size::new(min, 0.0))
//! };
//! let row = Element::row(vec![
//!     cell("report.txt", Length::Fill(cols[0])),
//!     cell("12 KB", Length::Fixed(cols[1])),
//! ])
//! .gap(Theme::light().controls.splitter_size)
//! .width(Length::Fill(1.0));
//! let table = Element::column(vec![header, row]).width(Length::Fill(1.0));
//! assert_eq!(table.children().len(), 2);
//! ```
//!
//! `Element::row` does not clip its children: a label longer than a fixed-size cell paints over into the next cell
//! (cells of `split_pane` and of `Table` do clip). So each cell above is a `scroll_view` around a single-line label:
//! it clips the text at the cell edge, and has nothing to scroll vertically.
//!
//! For rows to line up with the header: `Pane::fixed` goes with `Length::Fixed`, `Pane::fill` with `Length::Fill`,
//! same `min`; the row gap equals the divider thickness; there is at least one `fill` column; the header is `Hug` in
//! height and `live(true)` so rows keep up while dragging. Limitation: when the container is narrower than the sum of
//! the columns the header shrinks while the rows overflow, so the two stop lining up.

use crate::components::{Element, ElementKind, SurfaceRole};
use crate::engine::display_list::RectPrimitive;
use crate::engine::geometry::{Point, Rect, Size};
use crate::painter::{NodeCtx, Painter, non_negative, scale_alpha};

pub use crate::components::kinds::split::{Pane, SplitAxis, SplitPane, SplitSpec, splitter_key};

/// Độ dày đường giữa của vạch đang hover hoặc đang kéo, dp.
const ACTIVE_LINE: f32 = 2.0;

/// Vẽ một vạch chia: đường giữa màu `outline`; hover hoặc đang kéo thì thêm lớp trạng thái phủ vạch và đường giữa dày hơn, màu
/// `primary`. Trên nền `Primary` và `Selection` đường giữa lấy màu "trên nền" để giữ tương phản 3:1. Vô hiệu thì mờ đi và không
/// có lớp trạng thái.
pub(crate) fn paint_splitter(painter: &mut Painter<'_>, ctx: &NodeCtx<'_>, axis: SplitAxis) {
    let colors = &painter.theme.colors;
    let disabled = ctx.style.disabled;
    let active = !disabled && (ctx.pressed || ctx.hovered);
    let on_color = painter.on_color_over(ctx.backdrop);
    let (width, tint) = if active {
        (ACTIVE_LINE, colors.primary)
    } else {
        (painter.theme.controls.outline_width, colors.outline)
    };
    let line = match ctx.backdrop {
        SurfaceRole::Primary | SurfaceRole::Selection => on_color,
        SurfaceRole::None
        | SurfaceRole::Background
        | SurfaceRole::Surface
        | SurfaceRole::SurfaceVariant => tint,
    };
    if active {
        let layers = colors.state_layers;
        let alpha = if ctx.pressed {
            layers.pressed
        } else {
            layers.hover
        };
        painter.rect(RectPrimitive::new(
            ctx.node.rect,
            scale_alpha(on_color, alpha),
        ));
    }
    let rect = middle_line(painter, ctx.node.rect, axis, width);
    painter.rect(RectPrimitive::new(rect, painter.fade(line, disabled)));
}

/// Đường dày `width` ở giữa bề dày của vạch `rect`, dài hết vạch: ít nhất một pixel vật lý, nằm trên lưới pixel, không ra
/// ngoài vạch.
fn middle_line(painter: &Painter<'_>, rect: Rect, axis: SplitAxis, width: f32) -> Rect {
    let (
        Point { x, y },
        Size {
            width: w,
            height: h,
        },
    ) = (rect.origin, rect.size);
    let (start, extent) = match axis {
        SplitAxis::Row => (x, w),
        SplitAxis::Column => (y, h),
    };
    let width = painter.snap(non_negative(width));
    let width = width.max(1.0 / painter.scale).min(extent);
    let at = painter.snap(start + (extent - width) / 2.0);
    let at = at.min(start + extent - width).max(start);
    match axis {
        SplitAxis::Row => Rect::new(Point::new(at, y), Size::new(width, h)),
        SplitAxis::Column => Rect::new(Point::new(x, at), Size::new(w, width)),
    }
}

impl<Msg> Element<Msg> {
    /// Experimental: Panes separated by draggable dividers (see [`crate::widgets::split`]). `Fill` on both axes by
    /// default. The node's children are pane 0, divider 0, pane 1... in turn; the `i`th divider has the key
    /// [`splitter_key`]`(i)`. With zero or one pane there is no divider.
    #[must_use]
    pub fn split_pane(split: SplitPane<Msg>) -> Self {
        let SplitPane {
            axis,
            panes,
            on_resize,
            live,
        } = split;
        let facts = panes.iter().map(|pane| pane.fact).collect();
        let mut node = Self::new(ElementKind::SplitPane(SplitSpec {
            axis,
            panes: facts,
            on_resize,
            live,
        }))
        .fill();
        for (i, pane) in panes.into_iter().enumerate() {
            if i > 0 {
                let divider = Self::new(ElementKind::Splitter(axis));
                node = node.with_child(divider.with_key(splitter_key(i - 1)));
            }
            node = node.with_child(pane.content);
        }
        node
    }
}
