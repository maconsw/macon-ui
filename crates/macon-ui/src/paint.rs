//! Vẽ cây phần tử đã có layout thành [`DisplayList`] của engine (U4: Panel, Label, Button).
//!
//! # Thứ tự vẽ
//! Một hình chữ nhật nền `background` phủ gốc, rồi duyệt trước (cha trước con, cùng thứ tự với
//! [`resolve_ids`](crate::runtime::resolve_ids) và [`LayoutTree`]); vòng focus vẽ **sau cùng** để không bị
//! anh em đè lên. Hàm vẽ từng loại widget nằm ở `crate::widgets` (`panel`, `label`, `button`, `scroll`);
//! bộ gom lệnh vẽ và các hàm tiện ích dùng chung ở `crate::painter`.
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
//! `disabled` nhân alpha `state_layers.disabled` của **mọi** màu phần tử đó phát ra: nền, viền, chữ và ảnh (cả
//! panel/vùng chứa/nhãn lẫn nút); nút còn bỏ lớp hover/pressed và vòng focus.

use std::cell::RefCell;

use crate::components::{Element, ElementKind, SurfaceRole};
use crate::engine::display_list::{DisplayList, RectPrimitive};
use crate::engine::geometry::{Color, Rect};
use crate::engine::text::TextStyle;
use crate::id::WidgetId;
use crate::layouts::{LayoutNode, LayoutTree, TextMeasure, effective_padding};
#[cfg(test)]
use crate::painter::TracedCommand;
use crate::painter::{
    NodeCtx, PaintEnv, PaintPart, Painter, corner_radius, focus_ring_box, focus_ring_width,
    has_area, overlaps, visible,
};
use crate::runtime::UiRuntime;
use crate::themes::Theme;
use crate::widgets::canvas::{NOMINAL_METER, TextMeter};
use crate::widgets::tabs::{TabFrame, TabFrames};
use crate::widgets::text_area::{self, AreaFrames};
use crate::widgets::text_input::{self, TextFrames};
use crate::widgets::tooltip::{self, TooltipFrame};
use crate::widgets::{
    button, canvas, checkbox, dock, image, label, list, modal, panel, progress, radio, scroll,
    slider, split, switch, tabs,
};

pub use crate::painter::PaintError;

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
    /// Chú thích đang hiện, đã đặt chỗ (`UiApp`): vẽ sau mọi thứ khác.
    pub(crate) tooltip: Option<&'a TooltipFrame>,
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
            tooltip: None,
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

    /// Chú thích đang hiện (`UiApp`).
    #[must_use]
    pub(crate) fn with_tooltip(mut self, tooltip: Option<&'a TooltipFrame>) -> Self {
        self.tooltip = tooltip;
        self
    }

    /// Phần mà hàm vẽ canvas đọc ([`PaintEnv`]).
    fn env(&self) -> PaintEnv<'a> {
        PaintEnv {
            theme: self.theme,
            scale_factor: self.scale_factor,
            focused: self.focused,
            window_focused: self.window_focused,
            text_generation: self.text_generation,
        }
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

/// Experimental: Dựng `DisplayList` cho cây `root` với `layout` đã tính (xem phần đầu module về thứ tự vẽ,
/// clip phẳng và màu chữ).
///
/// - `layout` phải được tính từ chính `root` (cùng thứ tự duyệt trước); phần tử mà nút layout tương ứng
///   không có hoặc khác loại thì bị bỏ qua (không panic).
/// - Widget có rect rỗng (rộng hoặc cao ≤ 0, không hữu hạn) hoặc nằm hoàn toàn ngoài vùng clip của nó
///   không phát primitive nào.
/// - Trạng thái hover/pressed lấy từ `runtime` (theo `WidgetId` của layout).
/// - Layout rỗng trả danh sách rỗng.
/// - Không có host nên painter của canvas đo chữ
///   ([`CanvasPaint::text_size`](crate::widgets::canvas::CanvasPaint::text_size)) bằng bản đo danh nghĩa.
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
    paint_metered(root, layout, runtime, input, NOMINAL_METER)
}

/// Như [`paint_frames`], painter của canvas đo chữ bằng `measure` (đường vẽ thật của `UiApp`: bản đo của host).
pub(crate) fn paint_measured<Msg>(
    root: &Element<Msg>,
    layout: &LayoutTree,
    runtime: &UiRuntime,
    input: &PaintInput<'_>,
    measure: &mut dyn TextMeasure,
) -> Result<(DisplayList, TabFrames), PaintError> {
    let measure = RefCell::new(measure);
    let meter = |text: &str, style: &TextStyle| measure.borrow_mut().measure(text, style);
    paint_metered(
        root,
        layout,
        runtime,
        input,
        TextMeter {
            measure: &meter,
            nominal: false,
        },
    )
}

/// Phần chung của [`paint_frames`] và [`paint_measured`].
fn paint_metered<Msg>(
    root: &Element<Msg>,
    layout: &LayoutTree,
    runtime: &UiRuntime,
    input: &PaintInput<'_>,
    meter: TextMeter<'_>,
) -> Result<(DisplayList, TabFrames), PaintError> {
    let painter = Painter::new(input.theme, input.scale_factor);
    let (painter, frames) = paint_into(root, layout, runtime, input, meter, painter)?;
    painter.finish().map(|list| (list, frames))
}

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
    let (painter, trace) = Painter::traced(input.theme, input.scale_factor);
    let (painter, _) = paint_into(root, layout, runtime, input, NOMINAL_METER, painter)?;
    painter.finish().map(|list| (list, trace.take()))
}

/// Thân của [`paint_frames`]: phát lệnh vẽ của cả cây vào `painter` và trả lại nó (nhóm clip cuối có
/// thể còn mở: [`Painter::finish`] đóng).
fn paint_into<'p, Msg>(
    root: &Element<Msg>,
    layout: &LayoutTree,
    runtime: &UiRuntime,
    input: &PaintInput<'_>,
    meter: TextMeter<'_>,
    mut painter: Painter<'p>,
) -> Result<(Painter<'p>, TabFrames), PaintError> {
    let env = input.env();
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
    // Duyệt trước theo độ sâu bằng ngăn xếp tầng (dài bằng độ sâu cây): mỗi tầng giữ các con còn chờ của một nút, nền gần
    // nhất có vẽ của chúng và thanh cuộn của nút đó. Thanh cuộn của một `ScrollView` vẽ khi tầng của nó hết con, tức sau
    // mọi hậu duệ (vẽ đè lên nội dung).
    let mut stack: Vec<Level<'_, Msg>> = Vec::new();
    stack.push(Level {
        children: std::slice::from_ref(root).iter(),
        backdrop: SurfaceRole::Background,
        scrollbar: None,
        preview: None,
    });
    #[cfg(test)]
    let mut cap = 0;
    #[cfg(test)]
    crate::painter::counts::stack(&stack, &mut cap);
    let mut index = 0usize;
    while let Some(level) = stack.last_mut() {
        let backdrop = level.backdrop;
        let Some(element) = level.children.next() else {
            let done = stack.pop();
            if let Some((node, preview)) = done.as_ref().and_then(|level| level.preview) {
                painter.set_owner(node, PaintPart::Scrollbar);
                painter.set_clip(nodes.get(node).and_then(|node| node.clip));
                dock::paint_preview(&mut painter, preview);
            }
            if let Some(Scrollbar {
                node,
                pressed,
                disabled,
            }) = done.and_then(|level| level.scrollbar)
            {
                painter.set_owner(node, PaintPart::Scrollbar);
                if let Some(node) = nodes.get(node) {
                    painter.set_clip(node.clip);
                    scroll::paint_scrollbar(&mut painter, node, pressed, disabled);
                }
            }
            continue;
        };
        let i = index;
        index += 1;
        let mut child_backdrop = backdrop;
        let mut scrollbar: Option<Scrollbar> = None;
        let mut preview: Option<(usize, Rect)> = None;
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
                | ElementKind::Table
                | ElementKind::ScrollView
                | ElementKind::ScrollRow => panel::paint_surface(&mut painter, &ctx, 0.0),
                ElementKind::Image(spec) => image::paint(&mut painter, &ctx, spec),
                ElementKind::Modal { scrim, .. } => {
                    // Nội dung là con đầu (ngay sau nút trong thứ tự duyệt trước).
                    let content = nodes.get(i + 1).filter(|c| c.parent == Some(i));
                    modal::paint(
                        &mut painter,
                        &ctx,
                        *scrim,
                        input.theme.radius.large,
                        content,
                    )
                }
                ElementKind::Popup { .. } => {
                    let content = nodes.get(i + 1).filter(|c| c.parent == Some(i));
                    modal::paint(
                        &mut painter,
                        &ctx,
                        false,
                        input.theme.radius.medium,
                        content,
                    )
                }
                ElementKind::Canvas { canvas: spec } => {
                    canvas::paint(&mut painter, &ctx, spec, &env, runtime, meter)?;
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
                ElementKind::List
                | ElementKind::VirtualList(_)
                | ElementKind::RadioGroup(_)
                | ElementKind::SplitPane(_)
                | ElementKind::Dock(_) => panel::paint_surface(&mut painter, &ctx, 0.0),
                ElementKind::Splitter(axis) => {
                    split::paint_splitter(&mut painter, &ctx, *axis);
                    None
                }
                ElementKind::ListEntry(entry) => {
                    list::paint_entry(&mut painter, &ctx, entry, (input.row_texts, i));
                    None
                }
                ElementKind::Switch(spec) => {
                    switch::paint(&mut painter, &ctx, spec);
                    None
                }
                ElementKind::ProgressBar(spec) => {
                    progress::paint(&mut painter, &ctx, *spec);
                    None
                }
                ElementKind::Radio(spec) => {
                    radio::paint(&mut painter, &ctx, spec);
                    None
                }
                ElementKind::Slider(spec) => {
                    slider::paint(&mut painter, &ctx, spec);
                    None
                }
                ElementKind::Checkbox(spec) => {
                    checkbox::paint(&mut painter, &ctx, spec);
                    None
                }
            };
            if let Some(surface) = painted {
                child_backdrop = surface;
            }
            preview = state.and_then(|s| s.drop_preview).map(|rect| (i, rect));
            if node.scroll.is_some_and(|scroll| scroll.thumb.is_some()) {
                scrollbar = Some(Scrollbar {
                    node: i,
                    pressed: ctx.pressed,
                    disabled: ctx.style.disabled,
                });
            }
            if input.window_focused && input.focused == Some(&node.id) && !ctx.style.disabled {
                // Danh sách: vòng focus quanh **hàng hoạt động** (`list::active_row`), không quanh cả danh sách.
                let found = match element.kind() {
                    ElementKind::List | ElementKind::VirtualList(_) => {
                        list_ring(&painter, layout, node, runtime)
                    }
                    ElementKind::RadioGroup(spec) => {
                        radio_ring(&painter, nodes, (i, element), spec.current())
                    }
                    _ => focus_ring(&painter, &ctx, element, parent_clip(nodes, node)),
                };
                if let Some(found) = found {
                    ring = Some((i, found));
                }
            }
        }
        if !element.children().is_empty() || scrollbar.is_some() {
            stack.push(Level {
                children: element.children().iter(),
                backdrop: child_backdrop,
                scrollbar,
                preview,
            });
            #[cfg(test)]
            crate::painter::counts::stack(&stack, &mut cap);
        }
    }

    if let Some((owner, ring)) = ring {
        painter.set_owner(owner, PaintPart::Ring);
        painter.set_clip(ring.clip);
        painter.rect(ring.rect);
    }
    if let Some(tip) = input.tooltip
        && let Some(owner) = nodes.iter().position(|node| node.id == tip.owner)
    {
        painter.set_owner(owner, PaintPart::Tooltip);
        tooltip::paint(&mut painter, tip);
    }
    // Bộ nhớ đệm của canvas không còn trong cây (biến mất hoặc đổi loại: K1) thì bỏ.
    runtime
        .canvas_life()
        .retain(|id| layout.get(id).is_some_and(|node| node.tag == "canvas"));
    Ok((painter, frames))
}

/// Một tầng của duyệt trong [`paint`]: các con còn chờ của một nút, vẽ trên nền gần nhất `backdrop`, rồi thanh cuộn của nút
/// đó (nếu có) khi tầng hết con.
struct Level<'e, Msg> {
    children: std::slice::Iter<'e, Element<Msg>>,
    backdrop: SurfaceRole,
    scrollbar: Option<Scrollbar>,
    /// Hình xem trước của lần kéo tab, khi nút là `dock` (chỉ số nút, vùng): cũng vẽ khi tầng hết con.
    preview: Option<(usize, Rect)>,
}

/// Thanh cuộn của nút layout `node`, vẽ sau mọi hậu duệ của nó.
struct Scrollbar {
    node: usize,
    pressed: bool,
    disabled: bool,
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
        ElementKind::Button { .. }
        | ElementKind::TextInput(_)
        | ElementKind::TextArea(_)
        | ElementKind::Checkbox(_)
        | ElementKind::Switch(_)
        | ElementKind::RadioGroup(_)
        | ElementKind::Radio(_)
        | ElementKind::Slider(_) => theme.radius.small,
        ElementKind::Label { .. }
        | ElementKind::Canvas { .. }
        | ElementKind::Row
        | ElementKind::Column
        | ElementKind::Stack
        | ElementKind::Modal { .. }
        | ElementKind::Popup { .. }
        | ElementKind::ScrollView
        | ElementKind::ScrollRow
        | ElementKind::List
        | ElementKind::VirtualList(_)
        | ElementKind::ListEntry(_)
        | ElementKind::SplitPane(_)
        | ElementKind::Dock(_)
        | ElementKind::Splitter(_)
        | ElementKind::Table
        | ElementKind::TabBar(_)
        | ElementKind::ProgressBar(_)
        | ElementKind::Image(_) => 0.0,
    };
    let radius = corner_radius(ctx.style, default_radius) + width;
    Some(FocusRing {
        rect: RectPrimitive::new(rect, Color::new(0.0, 0.0, 0.0, 0.0))
            .rounded(radius)
            .bordered(width, theme.colors.focus_ring),
        clip,
    })
}

/// Vòng focus của nhóm chọn một `group` (chỉ số node và phần tử): vòng thường, quanh mục thứ `current`.
fn radio_ring<Msg>(
    painter: &Painter<'_>,
    nodes: &[LayoutNode],
    group: (usize, &Element<Msg>),
    current: usize,
) -> Option<FocusRing> {
    let (at, element) = group;
    let option = element.children().get(current)?;
    // Các mục là lá, nên chúng nằm liền nhau ngay sau nhóm trong thứ tự duyệt trước.
    let node = nodes
        .get(at + 1 + current)
        .filter(|node| node.parent == Some(at))?;
    let ctx = NodeCtx {
        node,
        style: option.style_props(),
        padding: effective_padding(option, painter.theme),
        hovered: false,
        pressed: false,
        backdrop: SurfaceRole::None,
    };
    focus_ring(painter, &ctx, option, parent_clip(nodes, node))
}

/// Vòng focus của danh sách: viền `focus_ring_width` màu `focus_ring` **bên trong** hàng hoạt động
/// (`WidgetState::active_item` đã chốt; hộp là `list::ring_box`, cũng là hộp mà cuộn-vào-khung đưa vào khung), cắt theo clip
/// của danh sách (cũng là clip của hàng). `None` nếu không có hàng hoạt động hoặc vòng nằm ngoài clip.
fn list_ring(
    painter: &Painter<'_>,
    layout: &LayoutTree,
    list_node: &LayoutNode,
    runtime: &UiRuntime,
) -> Option<FocusRing> {
    let theme = painter.theme;
    let rect = list::ring_box(list::active_row(layout, list_node, runtime, painter.scale)?);
    let clip = list_node.clip;
    if !has_area(rect) || clip.is_some_and(|clip| !overlaps(rect, clip)) {
        return None;
    }
    Some(FocusRing {
        rect: RectPrimitive::new(rect, Color::new(0.0, 0.0, 0.0, 0.0))
            .bordered(focus_ring_width(theme), theme.colors.focus_ring),
        clip,
    })
}

#[cfg(test)]
mod alloc_oracle;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::geometry::Size;
    use crate::layouts::{FixedAdvanceMeasure, LayoutInput, layout};
    use crate::painter::TRACED;

    /// Môi trường đưa cho canvas mang đúng năm giá trị của [`PaintInput`] (mọi trường khác giá trị mặc định của `new`).
    #[test]
    fn the_paint_env_carries_the_five_input_fields() {
        let dark = Theme::dark();
        let id = WidgetId::root().positional_child(3);
        let input = PaintInput::new(&dark, 1.25)
            .with_focused(Some(&id))
            .with_window_focused(false)
            .with_text_generation(7);
        let PaintEnv {
            theme,
            scale_factor,
            focused,
            window_focused,
            text_generation,
        } = input.env();
        assert!(std::ptr::eq(theme, &dark));
        assert_eq!(scale_factor, 1.25);
        assert_eq!(focused, Some(&id));
        assert!(!window_focused);
        assert_eq!(text_generation, 7);
    }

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
