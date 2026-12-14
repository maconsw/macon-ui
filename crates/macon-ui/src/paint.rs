//! Vẽ cây phần tử đã có layout thành [`DisplayList`] của engine (U4: Panel, Label, Button).
//!
//! # Thứ tự vẽ
//! Một hình chữ nhật nền `background` phủ gốc, rồi duyệt trước (cha trước con, cùng thứ tự với
//! [`resolve_ids`](crate::runtime::resolve_ids) và [`LayoutTree`]); vòng focus vẽ **sau cùng** để không bị
//! anh em đè lên. Hàm vẽ từng loại widget nằm ở `crate::widgets` (`panel`, `label`, `button`, `scroll`).
//!
//! Thanh cuộn của `ScrollView` (U7) vẽ ngay sau mọi hậu duệ của nó (đè lên nội dung, dưới vòng focus), theo clip
//! của chính `ScrollView`. Vị trí con của `ScrollView` đã được dời theo độ lệch cuộn ở layout; `paint` không có
//! phép đổi toạ độ nào, chỉ bỏ qua widget nằm hoàn toàn ngoài clip của nó.
//!
//! Danh sách (U-LIST): `list` chỉ vẽ nền; mỗi hàng `list_entry` tự vẽ nền chọn, vạch 2 dp, chevron và chữ (chỉ hàng giao với
//! clip mới phát lệnh vẽ). Vòng focus của danh sách không quanh cả danh sách mà nằm **bên trong hàng hoạt động**
//! (`list_ring`, cùng hàm `list::active_row`/`list::ring_box` với việc cuộn-vào-khung), vẫn vẽ sau cùng.
//!
//! # Clip phẳng
//! Engine không có transform và clip lồng nhau là giao các vùng, nên paint không dựng cây clip theo cây
//! phần tử. Mỗi phần tử mang sẵn vùng thấy được đã giao với mọi tổ tiên ([`LayoutNode::clip`]); các lệnh
//! liên tiếp có cùng vùng thành một nhóm `ClipGroup` **ở cấp trên cùng**, khi vùng đổi thì mở nhóm mới để
//! giữ nguyên thứ tự vẽ. Vì vậy các nhóm clip **do paint dựng** luôn ở cấp trên cùng (không bao giờ lồng nhau). Ngoại
//! lệ duy nhất là nội dung của một `Canvas`: nó nằm trong một `ClipGroup` riêng (cắt theo rect canvas giao với
//! clip tổ tiên, cũng ở cấp trên cùng), còn danh sách painter của app có thể mang `ClipGroup` lồng tiếp; độ sâu tổng
//! vượt giới hạn của engine là [`PaintError::Clip`].
//!
//! # Màu chữ
//! Chữ mặc định lấy màu "trên" nền (`on_background`, `on_surface`, `on_primary`) của tổ tiên gần nhất có
//! vẽ nền, nên chữ trên panel `Primary` không bị mất tương phản; `StyleProps::color` đè lên. Nhãn có nền
//! đặc riêng (`.surface(..)`) thì chữ lấy màu "trên" chính nền đó chứ không phải nền của tổ tiên.
//! Ô nhập văn bản theo cùng quy tắc (`Painter::backdrop_over`, `Painter::text_color_over`) với nền riêng của nó (mặc định
//! `surface`): chữ, con trỏ và gạch chân cũng nhận `StyleProps::color`.
//!
//! # Vô hiệu
//! `disabled` nhân alpha `state_layers.disabled` của **mọi** màu phần tử đó phát ra: nền, viền và chữ (cả
//! panel/vùng chứa/nhãn lẫn nút); nút còn bỏ lớp hover/pressed và vòng focus.

use crate::components::{BorderRole, Element, ElementKind, StyleProps, SurfaceRole};
use crate::engine::display_list::{
    ClipGroup, ClipShape, DisplayList, Primitive, RectPrimitive, TextPrimitive,
};
use crate::engine::geometry::{Color, Point, Rect, Size};
use crate::id::WidgetId;
use crate::layouts::{Insets, LayoutNode, LayoutTree, effective_padding, snap_to_pixel};
use crate::runtime::UiRuntime;
use crate::themes::{ColorRole, Theme};
use crate::widgets::tabs::{TabFrame, TabFrames};
use crate::widgets::text_area::{self, AreaFrames};
use crate::widgets::text_input::{self, TextFrames};
use crate::widgets::{button, canvas, label, list, modal, panel, scroll, tabs};
use std::fmt;

/// Experimental: Đầu vào của [`paint`].
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct PaintInput<'a> {
    /// Theme dùng để lấy màu, cỡ chữ...
    pub theme: &'a Theme,
    /// Hệ số tỉ lệ (pixel vật lý trên dp).
    pub scale_factor: f32,
    /// Widget đang giữ focus, nếu có.
    pub focused: Option<&'a WidgetId>,
    /// Cửa sổ đang có focus (khi không, vòng focus vẽ nhạt hơn hoặc ẩn).
    pub window_focused: bool,
    /// Thế hệ chữ (hàng K6 của ADR 0017 QĐ-6.1): giá trị **không trong suốt**, chỉ để so bằng/khác với giá trị của
    /// khung trước. Đổi nghĩa là font hoặc họ generic của engine đã đổi, nên kết quả đo, dàn và vẽ chữ có thể đã đổi.
    /// `UiApp` điền nó (một lần mỗi sự kiện, từ [`UiHost::text_generation`](crate::app::UiHost::text_generation));
    /// người gọi `paint` trực tiếp không đổi font thì để mặc định 0. Chỉ [`Canvas`](crate::widgets::canvas::Canvas)
    /// đưa nó vào khoá bộ nhớ đệm.
    pub text_generation: u64,
    /// Khung đã vẽ của các ô nhập văn bản (gốc chữ đã cuộn, vùng chọn, con trỏ), do `UiApp` dựng ngay trước khi vẽ bằng
    /// `CaretMetrics` của host. `None` (gọi [`paint`] trực tiếp): ô vẽ chữ từ đầu vùng nội dung, không con trỏ.
    pub(crate) text_frames: Option<&'a TextFrames>,
    /// Số đo chữ thật và hình học đã tính của các hàng danh sách thấy được (`list::RowTexts`), do `UiApp` điền ngay
    /// trước khi vẽ. Hai vai trò: bề rộng **quyết định** (giữ hay cắt chữ, mép đặt theo bề rộng chữ) là bề rộng liền chuỗi
    /// `UiHost::measure_text` của chính chuỗi sẽ vẽ; bảng vị trí con trỏ (`CaretMetrics` của host, như ô nhập) chỉ đề
    /// xuất chỗ cắt. `None` (gọi [`paint`] trực tiếp, không có host để đo): hàng đo chữ danh nghĩa.
    pub(crate) row_texts: Option<&'a list::RowTexts>,
    /// Khung đã vẽ của các ô nhiều dòng (`TextArea`), như `text_frames`. `None`: ô vẽ chữ hiển thị mỗi đoạn một dòng.
    pub(crate) area_frames: Option<&'a AreaFrames>,
}

impl<'a> PaintInput<'a> {
    /// Experimental: Đầu vào với `theme` và `scale_factor`; chưa có widget focus, cửa sổ coi là đang có focus.
    pub fn new(theme: &'a Theme, scale_factor: f32) -> Self {
        Self {
            theme,
            scale_factor,
            focused: None,
            window_focused: true,
            text_generation: 0,
            text_frames: None,
            row_texts: None,
            area_frames: None,
        }
    }

    /// Khung đã vẽ của các ô nhập văn bản (`UiApp`).
    #[must_use]
    pub(crate) fn with_text_frames(mut self, frames: &'a TextFrames) -> Self {
        self.text_frames = Some(frames);
        self
    }

    /// Số đo chữ của các hàng danh sách (`UiApp`).
    #[must_use]
    pub(crate) fn with_row_texts(mut self, texts: &'a list::RowTexts) -> Self {
        self.row_texts = Some(texts);
        self
    }

    /// Khung đã vẽ của các ô nhiều dòng (`UiApp`).
    #[must_use]
    pub(crate) fn with_area_frames(mut self, frames: &'a AreaFrames) -> Self {
        self.area_frames = Some(frames);
        self
    }

    /// Experimental: Đặt widget đang focus.
    #[must_use]
    pub fn with_focused(mut self, focused: Option<&'a WidgetId>) -> Self {
        self.focused = focused;
        self
    }

    /// Experimental: Đặt trạng thái focus của cửa sổ.
    #[must_use]
    pub fn with_window_focused(mut self, window_focused: bool) -> Self {
        self.window_focused = window_focused;
        self
    }

    /// Experimental: Đặt thế hệ chữ (giá trị không trong suốt, chỉ so bằng/khác; xem [`PaintInput::text_generation`]).
    #[must_use]
    pub fn with_text_generation(mut self, text_generation: u64) -> Self {
        self.text_generation = text_generation;
        self
    }
}

/// Experimental: Lỗi của [`paint`].
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum PaintError {
    /// Không dựng được nhóm clip (hình hỏng hoặc lồng quá `MAX_CLIP_DEPTH`).
    Clip(String),
    /// Một `Canvas` trong cây chưa có đời trong `runtime`: người gọi chưa [`UiRuntime::reconcile`] cây này (hoặc
    /// reconcile cây khác). Không có đời thì không có chỗ giữ bộ nhớ đệm, và painter sẽ chạy ở mỗi lần `paint`, trái
    /// hợp đồng của `Canvas` (xem [`crate::widgets::canvas`]), nên `paint` từ chối thay vì vẽ.
    NotReconciled(WidgetId),
}

impl fmt::Display for PaintError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Clip(why) => write!(f, "nhóm clip không hợp lệ: {why}"),
            Self::NotReconciled(id) => {
                write!(
                    f,
                    "canvas {id} chưa có trong runtime: cần reconcile cây trước khi vẽ"
                )
            }
        }
    }
}

impl std::error::Error for PaintError {}

/// Experimental: Dựng `DisplayList` cho cây `root` với `layout` đã tính (xem phần đầu module về thứ tự vẽ,
/// clip phẳng và màu chữ).
///
/// - `layout` phải được tính từ chính `root` (cùng thứ tự duyệt trước); phần tử mà nút layout tương ứng
///   không có hoặc khác loại thì bị bỏ qua (không panic).
/// - Widget có rect rỗng (rộng hoặc cao ≤ 0, không hữu hạn) hoặc nằm hoàn toàn ngoài vùng clip của nó
///   không phát primitive nào.
/// - Trạng thái hover/pressed lấy từ `runtime` (theo `WidgetId` của layout).
/// - Layout rỗng trả danh sách rỗng.
///
/// Tiền điều kiện: nếu cây có [`Canvas`](crate::widgets::canvas::Canvas) thì `runtime` phải đã
/// [`reconcile`](UiRuntime::reconcile) chính cây này (canvas giữ bộ nhớ đệm lệnh vẽ theo đời do `reconcile` cấp).
///
/// Lỗi:
/// - [`PaintError::Clip`] nếu một vùng clip không hữu hạn, hoặc danh sách do painter của một `Canvas` trả mang clip
///   lồng đã đủ sâu để nhóm clip của canvas bọc ngoài vượt giới hạn độ sâu của engine.
/// - [`PaintError::NotReconciled`] nếu một canvas hiển thị chưa có đời trong `runtime` (chưa `reconcile`). Painter của
///   canvas đó không được gọi.
pub fn paint<Msg>(
    root: &Element<Msg>,
    layout: &LayoutTree,
    runtime: &UiRuntime,
    input: &PaintInput<'_>,
) -> Result<DisplayList, PaintError> {
    paint_frames(root, layout, runtime, input).map(|(list, _)| list)
}

/// Như [`paint`], kèm khung đã vẽ (`TabFrame`) của mọi thanh tab vừa được vẽ: `UiApp` giữ chúng làm nguồn duy nhất
/// cho hit-test của thanh tab tới lần vẽ sau. Thanh không được vẽ (vùng rỗng, bị cắt hết) không có khung.
pub(crate) fn paint_frames<Msg>(
    root: &Element<Msg>,
    layout: &LayoutTree,
    runtime: &UiRuntime,
    input: &PaintInput<'_>,
) -> Result<(DisplayList, TabFrames), PaintError> {
    let painter = Painter::new(input.theme, input.scale_factor);
    let (painter, frames) = paint_into(root, layout, runtime, input, painter)?;
    painter.finish().map(|list| (list, frames))
}

/// Phần của một nút mà một lệnh vẽ thuộc về (vết vẽ của test, `paint_traced`, chỉ có khi `cfg(test)`): thứ tự phát
/// của các phần là hợp đồng mà oracle của bit invalidation mô hình lại (`invalidation_model`): thân của nút theo thứ tự
/// duyệt trước, thanh cuộn sau mọi hậu duệ của nó, vòng focus sau cùng.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PaintPart {
    /// Lệnh của chính nút, phát khi nút được thăm (nền gốc thuộc thân của nút 0).
    Body,
    /// Thanh cuộn của `ScrollView`, phát sau mọi hậu duệ.
    Scrollbar,
    /// Vòng focus của nút đang focus, phát sau cùng.
    Ring,
}

/// Một lệnh của vết vẽ: (chỉ số nút layout theo thứ tự duyệt trước, phần của nút, clip của lệnh, lệnh).
#[cfg(test)]
pub(crate) type TracedCommand = (usize, PaintPart, Option<Rect>, Primitive);

/// Như [`paint_frames`], kèm **chủ** của từng lệnh vẽ (test; oracle của bit invalidation): mỗi phần tử là
/// [`TracedCommand`] theo đúng thứ tự phát. Nền gốc thuộc thân của nút 0, thanh cuộn thuộc `ScrollView` của nó, vòng
/// focus thuộc nút đang focus. Danh sách vẽ trả về là đúng danh sách của [`paint_frames`].
#[cfg(test)]
pub(crate) fn paint_traced<Msg>(
    root: &Element<Msg>,
    layout: &LayoutTree,
    runtime: &UiRuntime,
    input: &PaintInput<'_>,
) -> Result<(DisplayList, Vec<TracedCommand>), PaintError> {
    let painter = Painter::traced(input.theme, input.scale_factor);
    let (mut painter, _) = paint_into(root, layout, runtime, input, painter)?;
    let trace = painter.trace.take().unwrap_or_default();
    painter.finish().map(|list| (list, trace))
}

#[cfg(test)]
thread_local! {
    /// Test: số lệnh đã ghi vào vết vẽ trên luồng này (chỉ painter của [`paint_traced`] ghi).
    static TRACED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Thân của [`paint_frames`]: phát lệnh vẽ của cả cây vào `painter` (chưa gom clip) và trả lại nó.
fn paint_into<'p, Msg>(
    root: &Element<Msg>,
    layout: &LayoutTree,
    runtime: &UiRuntime,
    input: &PaintInput<'_>,
    mut painter: Painter<'p>,
) -> Result<(Painter<'p>, TabFrames), PaintError> {
    let mut frames = TabFrames::default();
    let nodes = layout.nodes();
    let Some(root_node) = nodes.first() else {
        return Ok((painter, frames));
    };
    painter.set_owner(0, PaintPart::Body);
    if has_area(root_node.rect) {
        painter.rect(RectPrimitive::new(
            root_node.rect,
            input.theme.colors.background,
        ));
    }

    // Vòng focus và nút sở hữu nó (chủ của lệnh vẽ, chỉ test đọc).
    let mut ring: Option<(usize, FocusRing)> = None;
    // Duyệt trước bằng ngăn xếp tường minh, mang theo nền gần nhất có vẽ. Thanh cuộn của một `ScrollView` là
    // bước riêng đẩy vào ngăn xếp TRƯỚC các con của nó, nên được lấy ra sau mọi hậu duệ (vẽ đè lên nội dung).
    let mut stack: Vec<Step<'_, Msg>> = vec![Step::Node(root, SurfaceRole::Background)];
    let mut index = 0usize;
    while let Some(step) = stack.pop() {
        let (element, backdrop) = match step {
            Step::Node(element, backdrop) => (element, backdrop),
            Step::Scrollbar {
                node,
                pressed,
                disabled,
            } => {
                painter.set_owner(node, PaintPart::Scrollbar);
                if let Some(node) = nodes.get(node) {
                    painter.set_clip(node.clip);
                    scroll::paint_scrollbar(&mut painter, node, pressed, disabled);
                }
                continue;
            }
        };
        let i = index;
        index += 1;
        let mut child_backdrop = backdrop;
        let mut scrollbar: Option<Step<'_, Msg>> = None;
        if let Some(node) = nodes.get(i)
            && node.tag == element.tag()
            && visible(node)
        {
            let state = runtime.state(&node.id);
            let mut ctx = NodeCtx {
                node,
                style: element.style_props(),
                padding: effective_padding(element, input.theme),
                hovered: state.is_some_and(|s| s.hovered),
                pressed: state.is_some_and(|s| s.pressed),
                backdrop,
            };
            painter.set_owner(i, PaintPart::Body);
            painter.set_clip(node.clip);
            let painted = match element.kind() {
                ElementKind::Label { text } => {
                    let surface = panel::paint_surface(&mut painter, &ctx, 0.0);
                    // Chữ nằm trên nền của chính nhãn nếu nền đó đặc; nền trong suốt thì chữ vẫn nằm
                    // trên nền của tổ tiên.
                    if let Some(role) = surface {
                        ctx.backdrop = painter.backdrop_over(role, ctx.backdrop);
                    }
                    label::paint(&mut painter, &ctx, text);
                    surface
                }
                ElementKind::Button { label, .. } => {
                    button::paint(&mut painter, &ctx, label);
                    None
                }
                ElementKind::Panel => {
                    panel::paint_surface(&mut painter, &ctx, input.theme.radius.medium)
                }
                ElementKind::Row
                | ElementKind::Column
                | ElementKind::Stack
                | ElementKind::ScrollView => panel::paint_surface(&mut painter, &ctx, 0.0),
                ElementKind::Modal { scrim, .. } => {
                    // Nội dung là con đầu (ngay sau nút trong thứ tự duyệt trước).
                    let content = nodes.get(i + 1).filter(|c| c.parent == Some(i));
                    modal::paint(&mut painter, &ctx, *scrim, content)
                }
                ElementKind::Canvas { canvas: spec } => {
                    canvas::paint(&mut painter, &ctx, spec, input, runtime)?;
                    None
                }
                ElementKind::TabBar(bar) => {
                    // Khung đã vẽ của thanh: dựng một lần từ node (rect, clip), `scroll_offset` và tab hover
                    // (`hover_part`, `UiApp` ghi ngay trước khi vẽ); vẽ theo nó và trả nó cho `UiApp` (hit-test).
                    let scroll = state.map_or(0.0, |s| s.scroll_offset);
                    let frame = TabFrame::compute(
                        bar,
                        node.rect,
                        node.clip,
                        scroll,
                        tabs::painted_hover(state),
                        input.theme,
                        input.scale_factor,
                    );
                    tabs::paint(&mut painter, &ctx, bar, &frame);
                    frames.push(node.id.clone(), frame);
                    None
                }
                ElementKind::TextInput(spec) => {
                    let frame = input.text_frames.and_then(|f| f.get(&node.id));
                    text_input::paint(&mut painter, &ctx, spec, frame);
                    None
                }
                ElementKind::TextArea(spec) => {
                    let frame = input.area_frames.and_then(|f| f.get(&node.id));
                    text_area::paint(&mut painter, &ctx, spec, frame);
                    None
                }
                ElementKind::List => panel::paint_surface(&mut painter, &ctx, 0.0),
                ElementKind::ListEntry(entry) => {
                    list::paint_entry(&mut painter, &ctx, entry, (input.row_texts, i));
                    None
                }
            };
            if let Some(surface) = painted {
                child_backdrop = surface;
            }
            if node.scroll.is_some_and(|scroll| scroll.thumb.is_some()) {
                scrollbar = Some(Step::Scrollbar {
                    node: i,
                    pressed: ctx.pressed,
                    disabled: ctx.style.disabled,
                });
            }
            if input.window_focused && input.focused == Some(&node.id) && !ctx.style.disabled {
                // Danh sách: vòng focus quanh **hàng hoạt động** (`list::active_row`), không quanh cả danh sách.
                let found = match element.kind() {
                    ElementKind::List => list_ring(
                        &painter,
                        layout,
                        node,
                        state.and_then(|s| s.active_item.as_ref()),
                    ),
                    _ => focus_ring(&painter, &ctx, element, parent_clip(nodes, node)),
                };
                if let Some(found) = found {
                    ring = Some((i, found));
                }
            }
        }
        stack.extend(scrollbar);
        for child in element.children().iter().rev() {
            stack.push(Step::Node(child, child_backdrop));
        }
    }

    if let Some((owner, ring)) = ring {
        painter.set_owner(owner, PaintPart::Ring);
        painter.set_clip(ring.clip);
        painter.rect(ring.rect);
    }
    // Bộ nhớ đệm của canvas không còn trong cây (biến mất hoặc đổi loại: K1) thì bỏ.
    runtime
        .canvas_life()
        .retain(|id| layout.get(id).is_some_and(|node| node.tag == "canvas"));
    Ok((painter, frames))
}

/// Một bước của duyệt trước trong [`paint`].
enum Step<'e, Msg> {
    /// Vẽ một phần tử (và đẩy con của nó) trên nền gần nhất `SurfaceRole`.
    Node(&'e Element<Msg>, SurfaceRole),
    /// Vẽ thanh cuộn của nút layout `node`, sau mọi hậu duệ của nó.
    Scrollbar {
        node: usize,
        pressed: bool,
        disabled: bool,
    },
}

/// Widget này có thể phát primitive: rect có diện tích và không bị clip hết (cũng là điều kiện để `UiApp` đo chữ của một
/// hàng danh sách trước khi vẽ, `list::measure_rows`).
pub(crate) fn visible(node: &LayoutNode) -> bool {
    has_area(node.rect) && node.clip.is_none_or(|clip| overlaps(node.rect, clip))
}

/// Vòng focus đã dựng, chờ vẽ sau cùng.
struct FocusRing {
    rect: RectPrimitive,
    clip: Option<Rect>,
}

/// Vùng clip của cha (không tính vùng của chính nút): vòng focus của một `ScrollView` nằm ngoài rect của
/// nó nên không được cắt theo clip của chính nó.
fn parent_clip(nodes: &[LayoutNode], node: &LayoutNode) -> Option<Rect> {
    node.parent
        .and_then(|p| nodes.get(p))
        .and_then(|parent| parent.clip)
}

/// Vòng focus của widget: viền `focus_ring_width` màu `focus_ring` nằm ngoài rect (nới đúng bằng độ dày),
/// bo góc cộng thêm độ dày, cắt theo `clip` (vùng clip của tổ tiên). `None` nếu vòng nằm hoàn toàn ngoài
/// `clip`.
fn focus_ring<Msg>(
    painter: &Painter<'_>,
    ctx: &NodeCtx<'_>,
    element: &Element<Msg>,
    clip: Option<Rect>,
) -> Option<FocusRing> {
    let theme = painter.theme;
    let width = focus_ring_width(theme);
    let rect = focus_ring_box(ctx.node.rect, theme, painter.scale);
    if !has_area(rect) || clip.is_some_and(|clip| !overlaps(rect, clip)) {
        return None;
    }
    let default_radius = match element.kind() {
        ElementKind::Panel => theme.radius.medium,
        ElementKind::Button { .. } | ElementKind::TextInput(_) | ElementKind::TextArea(_) => {
            theme.radius.small
        }
        ElementKind::Label { .. }
        | ElementKind::Canvas { .. }
        | ElementKind::Row
        | ElementKind::Column
        | ElementKind::Stack
        | ElementKind::Modal { .. }
        | ElementKind::ScrollView
        | ElementKind::List
        | ElementKind::ListEntry(_)
        | ElementKind::TabBar(_) => 0.0,
    };
    let radius = corner_radius(ctx.style, default_radius) + width;
    Some(FocusRing {
        rect: RectPrimitive::new(rect, Color::new(0.0, 0.0, 0.0, 0.0))
            .rounded(radius)
            .bordered(width, theme.colors.focus_ring),
        clip,
    })
}

/// Vòng focus của danh sách: viền `focus_ring_width` màu `focus_ring` **bên trong** hàng hoạt động (`active` là
/// `WidgetState::active_item` đã chốt; hộp là `list::ring_box`, cũng là hộp mà cuộn-vào-khung đưa vào khung), cắt theo clip
/// của chính hàng. `None` nếu không có hàng hoạt động hoặc vòng nằm ngoài clip.
fn list_ring(
    painter: &Painter<'_>,
    layout: &LayoutTree,
    list_node: &LayoutNode,
    active: Option<&crate::id::Key>,
) -> Option<FocusRing> {
    let theme = painter.theme;
    let row = list::active_row(layout, list_node, active)?;
    let rect = list::ring_box(row.rect);
    if !has_area(rect) || row.clip.is_some_and(|clip| !overlaps(rect, clip)) {
        return None;
    }
    Some(FocusRing {
        rect: RectPrimitive::new(rect, Color::new(0.0, 0.0, 0.0, 0.0))
            .bordered(focus_ring_width(theme), theme.colors.focus_ring),
        clip: row.clip,
    })
}

/// Độ dày vòng focus (`controls.focus_ring_width`; không hợp lệ thì 2 dp).
fn focus_ring_width(theme: &Theme) -> f32 {
    match theme.controls.focus_ring_width {
        w if w.is_finite() && w > 0.0 => w,
        _ => 2.0,
    }
}

/// Hộp mà vòng focus của widget có `rect` chiếm khi vẽ: `rect` nới ra mỗi phía đúng độ dày vòng, hai cạnh snap vào pixel
/// vật lý. Định nghĩa duy nhất, dùng cho cả vẽ ([`paint`]) và cuộn widget đang focus vào tầm nhìn
/// (`widgets::scroll::apply_request`), để cuộn đưa **cả vòng** vào trong clip chứ không chỉ `rect` (Codex u7-r4 #3).
pub(crate) fn focus_ring_box(rect: Rect, theme: &Theme, scale: f32) -> Rect {
    let width = focus_ring_width(theme);
    let x1 = snap_to_pixel(rect.origin.x - width, scale);
    let y1 = snap_to_pixel(rect.origin.y - width, scale);
    let x2 = snap_to_pixel(rect.origin.x + rect.size.width + width, scale);
    let y2 = snap_to_pixel(rect.origin.y + rect.size.height + width, scale);
    Rect::new(
        Point::new(x1, y1),
        Size::new((x2 - x1).max(0.0), (y2 - y1).max(0.0)),
    )
}

/// Hình chữ nhật có diện tích dương và hữu hạn.
pub(crate) fn has_area(rect: Rect) -> bool {
    let finite = [
        rect.origin.x,
        rect.origin.y,
        rect.size.width,
        rect.size.height,
    ]
    .iter()
    .all(|v| v.is_finite());
    finite && rect.size.width > 0.0 && rect.size.height > 0.0
}

/// Hai hình chữ nhật có phần chung có diện tích dương.
fn overlaps(a: Rect, b: Rect) -> bool {
    a.origin.x < b.origin.x + b.size.width
        && b.origin.x < a.origin.x + a.size.width
        && a.origin.y < b.origin.y + b.size.height
        && b.origin.y < a.origin.y + a.size.height
}

/// Khoảng đệm không âm, hữu hạn (giá trị xấu thành 0).
pub(crate) fn non_negative(v: f32) -> f32 {
    if v.is_finite() { v.max(0.0) } else { 0.0 }
}

/// Bán kính bo góc: `style.radius` nếu hợp lệ, ngược lại `default`.
pub(crate) fn corner_radius(style: &StyleProps, default: f32) -> f32 {
    style
        .radius
        .filter(|r| r.is_finite() && *r >= 0.0)
        .unwrap_or(default)
}

/// Nhân alpha của `color` với `factor` (kẹp vào [0, 1]).
pub(crate) fn scale_alpha(color: Color, factor: f32) -> Color {
    Color::new(
        color.r,
        color.g,
        color.b,
        (color.a * factor).clamp(0.0, 1.0),
    )
}

/// Ngữ cảnh vẽ của một nút layout.
pub(crate) struct NodeCtx<'a> {
    pub(crate) node: &'a LayoutNode,
    pub(crate) style: &'a StyleProps,
    pub(crate) padding: Insets,
    pub(crate) hovered: bool,
    pub(crate) pressed: bool,
    /// Nền gần nhất có vẽ ở các tổ tiên (quyết định màu chữ mặc định).
    pub(crate) backdrop: SurfaceRole,
}

/// Bộ gom lệnh vẽ, chia thành đoạn theo vùng clip (xem phần "Clip phẳng" ở đầu module).
pub(crate) struct Painter<'a> {
    pub(crate) theme: &'a Theme,
    pub(crate) scale: f32,
    clip: Option<Rect>,
    segments: Vec<(Option<Rect>, Vec<Primitive>)>,
    /// Test: nút đang phát lệnh (chỉ số layout) cùng phần của nó.
    #[cfg(test)]
    owner: (usize, PaintPart),
    /// Test: mọi lệnh đã phát kèm chủ và clip, chỉ khi painter dựng bằng [`Painter::traced`] ([`paint_traced`]).
    /// `None` ở mọi painter khác (`paint_frames`, kể cả trong test): không ghi, không clone lệnh nào.
    #[cfg(test)]
    trace: Option<Vec<TracedCommand>>,
}

impl<'a> Painter<'a> {
    pub(crate) fn new(theme: &'a Theme, scale: f32) -> Self {
        Self {
            theme,
            scale,
            clip: None,
            segments: Vec::new(),
            #[cfg(test)]
            owner: (0, PaintPart::Body),
            #[cfg(test)]
            trace: None,
        }
    }

    /// Test: như [`Painter::new`], kèm ghi vết vẽ ([`paint_traced`]).
    #[cfg(test)]
    fn traced(theme: &'a Theme, scale: f32) -> Self {
        Self {
            trace: Some(Vec::new()),
            ..Self::new(theme, scale)
        }
    }

    /// Nút (chỉ số layout) và phần của nó sở hữu các lệnh phát sau đây: chỉ test ghi lại (`paint_traced`); ngoài test
    /// không làm gì.
    #[cfg(test)]
    fn set_owner(&mut self, owner: usize, part: PaintPart) {
        self.owner = (owner, part);
    }

    #[cfg(not(test))]
    fn set_owner(&mut self, _owner: usize, _part: PaintPart) {}

    /// Đặt vùng clip cho các lệnh sau.
    pub(crate) fn set_clip(&mut self, clip: Option<Rect>) {
        self.clip = clip;
    }

    /// Làm tròn vào pixel vật lý.
    pub(crate) fn snap(&self, v: f32) -> f32 {
        snap_to_pixel(v, self.scale)
    }

    /// Thêm hình chữ nhật.
    pub(crate) fn rect(&mut self, rect: RectPrimitive) {
        self.push(Primitive::Rect(rect));
    }

    /// Thêm đoạn chữ.
    pub(crate) fn text(&mut self, text: TextPrimitive) {
        self.push(Primitive::Text(text));
    }

    /// Thêm một nhóm clip dựng sẵn (canvas): nhóm đã mang vùng clip của riêng nó nên được đặt ở cấp trên
    /// cùng, không bọc thêm clip của nút. Nội dung được chuyển vào, không clone.
    pub(crate) fn clip_group(&mut self, group: ClipGroup) {
        self.set_clip(None);
        self.push(Primitive::Clip(group));
    }

    fn push(&mut self, primitive: Primitive) {
        #[cfg(test)]
        if let Some(trace) = &mut self.trace {
            trace.push((self.owner.0, self.owner.1, self.clip, primitive.clone()));
            TRACED.with(|n| n.set(n.get() + 1));
        }
        match self.segments.last_mut() {
            Some((clip, primitives)) if *clip == self.clip => primitives.push(primitive),
            _ => self.segments.push((self.clip, vec![primitive])),
        }
    }

    /// Màu của một vai trò nền; `None` với `SurfaceRole::None`.
    pub(crate) fn surface_color(&self, role: SurfaceRole) -> Option<Color> {
        let colors = &self.theme.colors;
        match role {
            SurfaceRole::None => None,
            SurfaceRole::Background => Some(colors.background),
            SurfaceRole::Surface => Some(colors.surface),
            SurfaceRole::SurfaceVariant => Some(colors.surface_variant),
            SurfaceRole::Primary => Some(colors.primary),
            SurfaceRole::Selection => Some(colors.selection),
        }
    }

    /// Vai trò nền có màu đặc (alpha 1) trong theme hiện tại.
    pub(crate) fn is_opaque(&self, role: SurfaceRole) -> bool {
        self.surface_color(role).is_some_and(|c| c.a >= 1.0)
    }

    /// Độ dày và màu của một vai trò viền; `None` với `BorderRole::None`.
    pub(crate) fn border_of(&self, role: BorderRole) -> Option<(f32, Color)> {
        let width = self.theme.controls.outline_width;
        match role {
            BorderRole::None => None,
            BorderRole::Decorative => Some((width, self.theme.colors.border)),
            BorderRole::Outline => Some((width, self.theme.colors.outline)),
        }
    }

    /// Màu chữ của nút: màu tường minh, hoặc màu "trên" nền gần nhất; mờ đi khi vô hiệu.
    pub(crate) fn text_color(&self, ctx: &NodeCtx<'_>) -> Color {
        self.text_color_over(ctx.backdrop, ctx.style)
    }

    /// Nền mà chữ của một phần tử thật sự nằm trên: nền riêng `own` nếu đặc, không thì nền `inherited` của tổ tiên.
    /// Nguồn duy nhất của quy tắc này (nhãn và ô nhập đều dùng).
    pub(crate) fn backdrop_over(&self, own: SurfaceRole, inherited: SurfaceRole) -> SurfaceRole {
        if self.is_opaque(own) { own } else { inherited }
    }

    /// Màu chữ trên nền `backdrop`: màu tường minh của `style`, hoặc màu "trên" nền đó ([`Painter::on_color_over`]); mờ
    /// đi khi vô hiệu. Nguồn duy nhất của quy tắc "chữ theo nền" (nhãn, nút và ô nhập).
    pub(crate) fn text_color_over(&self, backdrop: SurfaceRole, style: &StyleProps) -> Color {
        let color = style.color.map_or_else(
            || self.on_color_over(backdrop),
            |role| self.theme.colors.role(role),
        );
        self.fade(color, style.disabled)
    }

    /// Màu "trên" nền `backdrop` (chưa mờ): `on_primary` trên `Primary`, `on_surface` trên các nền bề mặt và vùng
    /// chọn, `on_background` còn lại.
    pub(crate) fn on_color_over(&self, backdrop: SurfaceRole) -> Color {
        let role = match backdrop {
            SurfaceRole::Primary => ColorRole::OnPrimary,
            SurfaceRole::Surface | SurfaceRole::SurfaceVariant | SurfaceRole::Selection => {
                ColorRole::OnSurface
            }
            SurfaceRole::Background | SurfaceRole::None => ColorRole::OnBackground,
        };
        self.theme.colors.role(role)
    }

    /// Mờ `color` theo alpha vô hiệu của theme nếu `disabled`.
    pub(crate) fn fade(&self, color: Color, disabled: bool) -> Color {
        if disabled {
            scale_alpha(color, self.theme.colors.state_layers.disabled)
        } else {
            color
        }
    }

    pub(crate) fn finish(self) -> Result<DisplayList, PaintError> {
        let mut out = DisplayList::new();
        for (clip, primitives) in self.segments {
            let Some(clip) = clip else {
                for primitive in primitives {
                    out.push(primitive);
                }
                continue;
            };
            if !(clip.size.width > 0.0 && clip.size.height > 0.0) {
                continue; // vùng clip rỗng: mọi thứ trong đó vô hình
            }
            let mut content = DisplayList::new();
            for primitive in primitives {
                content.push(primitive);
            }
            let group = ClipGroup::new(ClipShape::Rect(clip), content)
                .map_err(|e| PaintError::Clip(e.to_string()))?;
            out.push_clip(group);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layouts::{FixedAdvanceMeasure, LayoutInput, layout};

    /// Vết vẽ chỉ được ghi khi gọi [`paint_traced`] (Codex u-r2-r5 #6): [`paint_frames`] (đường vẽ thật, cả trong test)
    /// không ghi, không clone lệnh nào vào vết; hai đường trả cùng một danh sách vẽ.
    #[test]
    fn only_paint_traced_records_a_trace() {
        let root: Element<()> = Element::panel(vec![Element::column(vec![
            Element::label("chữ"),
            Element::button("nút", ()),
        ])]);
        let theme = Theme::light();
        let mut runtime = UiRuntime::new();
        runtime.reconcile(&root).expect("reconcile");
        let tree = layout(
            &root,
            &LayoutInput::new(Size::new(200.0, 120.0), 1.0, &theme),
            &mut FixedAdvanceMeasure::new(0.5),
            &runtime,
        )
        .expect("layout");
        let input = PaintInput::new(&theme, 1.0);
        let traced = || TRACED.with(std::cell::Cell::get);

        let before = traced();
        let (list, _) = paint_frames(&root, &tree, &runtime, &input).expect("vẽ");
        assert!(!list.is_empty(), "cây có lệnh vẽ");
        assert_eq!(traced(), before, "paint_frames ghi vết");

        let (traced_list, trace) = paint_traced(&root, &tree, &runtime, &input).expect("vẽ");
        assert_eq!(traced_list, list, "cùng danh sách vẽ");
        assert!(!trace.is_empty(), "paint_traced có vết");
        assert_eq!(
            traced() - before,
            trace.len(),
            "mỗi lệnh của vết ghi một lần"
        );
    }
}
