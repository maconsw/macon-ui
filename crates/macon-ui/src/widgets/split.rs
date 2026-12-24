//! `SplitPane` (experimental, U-SPLIT): nhiều cột hay hàng, giữa hai ô kề nhau có một vạch kéo để đổi cỡ.
//!
//! [`Element::split_pane`] nhận một [`SplitPane`]: các [`Pane`] theo thứ tự và thông điệp `on_resize`. Mỗi ô có cỡ khai
//! (`Pane::fixed`: dp; `Pane::fill`: trọng số chia phần còn lại) và cỡ tối thiểu. Lồng `SplitPane` trong một ô để có cột trong
//! hàng. Bảng nhiều hàng có cột kéo được: [`crate::widgets::table`].
//!
//! ```
//! use macon_ui::components::Element;
//! use macon_ui::widgets::split::{Pane, SplitPane};
//!
//! #[derive(Debug, Clone, PartialEq)]
//! enum Msg {
//!     Cols(Vec<f32>),
//! }
//! // App giữ `cols`, khởi tạo `vec![220.0, 1.0, 280.0]`; `update`: `Msg::Cols(cols) => self.cols = cols`.
//! let cols = [220.0, 1.0, 280.0];
//! let view: Element<Msg> = Element::split_pane(SplitPane::row(
//!     vec![
//!         Pane::fixed(Element::label("Thư mục"), cols[0]).min(160.0),
//!         Pane::fill(Element::label("Tệp"), cols[1]).min(240.0),
//!         Pane::fixed(Element::label("Chi tiết"), cols[2]).min(200.0),
//!     ],
//!     Msg::Cols,
//! ));
//! assert_eq!(view.children().len(), 5, "ba ô và hai vạch");
//! ```
//!
//! # Hợp đồng về cỡ
//!
//! App giữ cỡ. `on_resize` đưa cỡ **dp hiện tại của mọi ô**, theo thứ tự; app đưa thẳng lại vào `Pane::fixed` và `Pane::fill`
//! (với `fill`, dp làm trọng số cho đúng cỡ đó). Cửa sổ nhỏ hơn tổng cỡ thì các ô co lại từ ô cuối, trước hết xuống `min`,
//! nhưng **không** phát gì, nên phóng to lại thì cỡ trở về như cũ. Không có ô `fill` nào thì ô cuối nhận phần còn lại: các ô
//! luôn phủ kín vùng chứa.
//!
//! Vì mỗi lần đổi báo cỡ **đang thấy** của mọi ô, kéo khi cửa sổ đang co thì cỡ đã co của các ô khác cũng thành cỡ app giữ: phóng
//! to lại không trả chúng về cỡ trước khi co.
//!
//! Vùng chứa cao (hay rộng) theo nội dung dọc trục của nó (`Length::Hug`, ví dụ trong `ScrollView`) thì chỉ dùng ô `fixed`: cỡ tự
//! nhiên tính ô `fill` bằng `min`, vì trọng số không phải dp, nên ô `fill` không giữ được cỡ vừa kéo và các ô nhảy lúc nhả. Ô `fill`
//! có `min` 0 mà bị kéo về 0 thì trọng số cũng thành 0, và phần dư khi phóng to về ô cuối: cho nó một `min` dương.
//!
//! # Chuột
//!
//! Kéo vạch chỉ đổi hai ô kề nó, không ô nào xuống dưới `min`. Khi đang kéo, UI giữ cỡ tạm và chỉ layout lại: `view` không chạy.
//! `on_resize` phát một lần lúc nhả nếu cỡ có đổi; với [`SplitPane::live`] thì phát ở mỗi lần cỡ đổi. App bỏ qua thông điệp
//! thì cỡ cũ hiện lại. Lần kéo bị bỏ, không phát gì, khi cửa sổ mất focus, modal mở, vùng chứa bị vô hiệu, hay số ô đổi. Nhấn
//! vạch không lấy focus của ô đang gõ. Lăn chuột cuộn `ScrollView` chứa vạch ngang khi đang kéo thì vạch vẫn theo con trỏ, tức cỡ
//! đổi thêm đúng đoạn vừa cuộn.
//!
//! # Bàn phím
//!
//! Vạch là một điểm dừng của Tab, đứng giữa hai ô của nó; app đưa focus tới bằng [`splitter_key`]. ←/→ (cột) hay ↑/↓ (hàng) dời 16
//! dp, Home/End tới hai mép; giữ phím thì dời tiếp. Mỗi lần dời phát `on_resize` ngay; ở mép thì không phát. Khi đang kéo bằng
//! chuột, phím không làm gì.
//!
//! # Vùng bấm và đệm
//!
//! Vạch dày `Theme::controls.splitter_size`, mặc định 8 dp: nhỏ hơn 24 dp của WCAG 2.5.8.
//! [`audit_targets`](crate::testing::audit_targets) chấp nhận bề dày này như một ngoại lệ của dự án; app cần đạt 2.5.8 thì nâng
//! token lên 24.
//!
//! Mỗi ô cắt nội dung của nó. Vòng focus nằm **ngoài** widget, nên widget focus được đặt sát mép ô bị cắt mất vòng: cho nội dung ô
//! một `padding` ít nhất bằng `Theme::controls.focus_ring_width`.
//!
//! # Bảng có cột kéo được
//!
//! Bảng chỉ có chữ thì dùng [`crate::widgets::table`]. Cách tự dựng dưới đây dành cho bảng nhỏ có widget trong ô.
//!
//! Tiêu đề là `split_pane`, mỗi hàng là `Element::row` dùng lại các cỡ của tiêu đề (đủ mã ở `examples/split.rs`):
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
//!         Pane::fill(Element::label("Tên"), cols[0]).min(min),
//!         Pane::fixed(Element::label("Cỡ"), cols[1]).min(min),
//!     ],
//!     |cols| cols,
//! );
//! let header: Element<Vec<f32>> = Element::split_pane(header.live(true)).height(Length::Hug);
//! let cell = |text, width| {
//!     let text = Element::label(text).wrap(false);
//!     Element::scroll_view(vec![text]).width(width).min_size(Size::new(min, 0.0))
//! };
//! let row = Element::row(vec![
//!     cell("ban-ke.txt", Length::Fill(cols[0])),
//!     cell("12 KB", Length::Fixed(cols[1])),
//! ])
//! .gap(Theme::light().controls.splitter_size)
//! .width(Length::Fill(1.0));
//! let table = Element::column(vec![header, row]).width(Length::Fill(1.0));
//! assert_eq!(table.children().len(), 2);
//! ```
//!
//! `Element::row` không cắt con: nhãn trong ô cỡ cố định dài hơn ô thì vẽ tràn sang ô bên (ô của `split_pane` và của `Table` thì
//! cắt). Vì thế mỗi ô ở trên là một `scroll_view` quanh nhãn một dòng: nó cắt chữ ở mép ô, và không có gì để cuộn dọc.
//!
//! Để hàng thẳng với tiêu đề: `Pane::fixed` đi với `Length::Fixed`, `Pane::fill` với `Length::Fill`, cùng `min`; khe của hàng bằng
//! bề dày vạch; có ít nhất một cột `fill`; tiêu đề `Hug` theo chiều cao và `live(true)` để hàng theo kịp khi đang kéo. Giới hạn:
//! vùng chứa hẹp hơn tổng các cột thì tiêu đề co còn hàng thì tràn, nên hai bên thôi thẳng.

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
    /// Experimental: Các ô ngăn bằng vạch kéo được (xem [`crate::widgets::split`]). Mặc định `Fill` cả hai trục. Con của node
    /// lần lượt là ô 0, vạch 0, ô 1...; vạch thứ `i` có khoá [`splitter_key`]`(i)`. Không hay một ô thì không có vạch.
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
