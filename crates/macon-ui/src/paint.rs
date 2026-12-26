//! Paints a laid-out element tree into the engine's [`DisplayList`] (U4: Panel, Label, Button).
//!
//! # Paint order
//! A `background` rectangle covers the root, then a pre-order traversal (parent before child, in the same order as
//! [`resolve_ids`](crate::runtime::resolve_ids) and [`LayoutTree`]); the focus ring is painted **last** so siblings
//! do not paint over it. The ring lies just outside the widget; at an edge of a scroll area or pane that leaves no room
//! for it, that side is drawn inside the edge instead, clear of the scrollbar, without any change of layout. A side of the
//! widget that is itself scrolled out of view stays open. The paint function of each widget kind is in `crate::widgets` (`panel`, `label`, `button`,
//! `scroll`); the paint command collector and shared helpers are in `crate::painter`.
//!
//! The `ScrollView` scrollbar (U7) is painted right after all its descendants (over the content, under the focus
//! ring), under the `ScrollView`'s own clip. The positions of the `ScrollView`'s children are already shifted by the
//! scroll offset in layout; `paint` applies no coordinate transform, it only skips widgets lying entirely outside
//! their clip.
//!
//! Lists (U-LIST): `list` paints only the background; each `list_entry` row paints its own selection background, 2 dp
//! bar, chevron and text (only rows intersecting the clip emit paint commands). The list's focus ring does not go
//! around the whole list but sits **inside the active row** (`list_ring`, the same `list::active_row`/`list::ring_box`
//! functions as scroll-into-view), still painted last.
//!
//! # Flat clips
//! The engine has no transforms and nested clips are intersections of regions, so paint does not build a clip tree
//! following the element tree. Each element already carries its visible region intersected with every ancestor
//! ([`LayoutNode::clip`]); consecutive commands with the same region form one `ClipGroup` **at the top level**, and
//! when the region changes a new group is opened to keep the paint order. So the clip groups **built by paint** are
//! always at the top level (never nested). One exception is the content of a `Canvas`: it lives in its own
//! `ClipGroup` (clipped to the canvas rect intersected with the ancestor clips, also at the top level), and the app's
//! painter list may carry further nested `ClipGroup`s; a total depth beyond the engine's limit is [`PaintError::Clip`].
//!
//! Rounded corners ([`Element::clip_children`], and an image with a radius) are the other exception: the group of a run
//! then lies inside one rounded `ClipGroup` for each rounded ancestor, up to the engine's limit
//! (`MAX_ROUNDED_CLIP_DEPTH`). The focus ring and the tooltip are never cut by a rounded corner.
//!
//! # Text color
//! Text by default takes the "on" color (`on_background`, `on_surface`, `on_primary`) of the background of the
//! nearest ancestor that paints one, so text on a `Primary` panel does not lose contrast; `StyleProps::color`
//! overrides it. For a label with its own solid background (`.surface(..)`), the text takes the "on" color of that
//! background, not of the ancestor's.
//! Text inputs follow the same rule (`Painter::backdrop_over`, `Painter::text_color_over`) with their own background
//! (default `surface`): text, caret and underline also take `StyleProps::color`.
//!
//! # Elevation
//! A raised element ([`Element::elevation`]) emits one rectangle that carries its shadows, background and border. The
//! shadow is cut by the clip of its ancestors only, so a raised scroll area shows it too; an element that lies entirely
//! outside its clip paints nothing, not even the part of its shadow that would reach inside.
//!
//! # Disabled
//! `disabled` multiplies the alpha of **every** color that element emits by `state_layers.disabled`: background,
//! border, shadow, text and image (panels/containers/labels as well as buttons); a button also drops the hover/pressed layer
//! and the focus ring.

use std::cell::RefCell;

use crate::components::kinds::split::SplitAxis;
use crate::components::{Element, ElementKind, SurfaceRole, Tone};
use crate::engine::display_list::{DisplayList, RectPrimitive};
use crate::engine::geometry::{Color, Point, Rect, Size};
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
    button, canvas, checkbox, dock, image, label, list, modal, panel, progress, radio, rich_text,
    scroll, slider, split, switch, tabs,
};

pub use crate::painter::PaintError;

/// Experimental: Input to [`paint`].
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct PaintInput<'a> {
    /// Theme used for colors, text sizes...
    pub theme: &'a Theme,
    /// Scale factor (physical pixels per dp).
    pub scale_factor: f32,
    /// The widget holding focus, if any.
    pub focused: Option<&'a WidgetId>,
    /// Whether the window has focus (when not, the focus ring is painted fainter or hidden).
    pub window_focused: bool,
    /// Whether the focused widget shows its focus ring (default `true`). `UiApp` sets it to `false` when the focus came
    /// from a mouse or a touch; text inputs and
    /// [`ControlTokens::focus_ring_always`](crate::themes::ControlTokens::focus_ring_always) ignore it.
    pub focus_visible: bool,
    /// Text generation (row K6 of ADR 0017 QĐ-6.1): an **opaque** value, only to be compared equal/different with
    /// the previous frame's. A change means the engine's fonts or generic families changed, so text measurement,
    /// layout and painting results may have changed. `UiApp` fills it in (once per event, from
    /// [`UiHost::text_generation`](crate::app::UiHost::text_generation)); direct callers of `paint` that do not change
    /// fonts leave it at the default 0. Only [`Canvas`](crate::widgets::canvas::Canvas) puts it into a cache key.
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
    /// Experimental: Input with `theme` and `scale_factor`; no focused widget yet, the window is treated as focused.
    pub fn new(theme: &'a Theme, scale_factor: f32) -> Self {
        Self {
            theme,
            scale_factor,
            focused: None,
            window_focused: true,
            focus_visible: true,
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

    /// Experimental: Set the focused widget.
    #[must_use]
    pub fn with_focused(mut self, focused: Option<&'a WidgetId>) -> Self {
        self.focused = focused;
        self
    }

    /// Experimental: Set the window's focus state.
    #[must_use]
    pub fn with_window_focused(mut self, window_focused: bool) -> Self {
        self.window_focused = window_focused;
        self
    }

    /// Experimental: Set whether the focused widget shows its focus ring (see [`PaintInput::focus_visible`]).
    #[must_use]
    pub fn with_focus_visible(mut self, focus_visible: bool) -> Self {
        self.focus_visible = focus_visible;
        self
    }

    /// Experimental: Set the text generation (an opaque value, only compared equal/different; see
    /// [`PaintInput::text_generation`]).
    #[must_use]
    pub fn with_text_generation(mut self, text_generation: u64) -> Self {
        self.text_generation = text_generation;
        self
    }
}

/// Experimental: Build the `DisplayList` for the tree `root` with the computed `layout` (see the top of the module
/// for paint order, flat clips and text color).
///
/// - `layout` must be computed from `root` itself (same pre-order); elements whose corresponding layout node is
///   missing or of a different kind are skipped (no panic).
/// - A widget with an empty rect (width or height ≤ 0, not finite) or lying entirely outside its clip region emits
///   no primitive.
/// - Hover/pressed state is taken from `runtime` (by the layout's `WidgetId`).
/// - An empty layout returns an empty list.
/// - There is no host, so canvas painters measure text
///   ([`CanvasPaint::text_size`](crate::widgets::canvas::CanvasPaint::text_size)) with the nominal measurer.
///
/// Precondition: if the tree has a [`Canvas`](crate::widgets::canvas::Canvas), `runtime` must already have
/// [`reconcile`](UiRuntime::reconcile)d this very tree (canvases keep their paint command cache per the lifetime that
/// `reconcile` assigns).
///
/// Errors:
/// - [`PaintError::Clip`] if a clip region is not finite, or the list returned by a `Canvas` painter carries clips
///   nested deep enough that the canvas's wrapping clip group exceeds the engine's depth limit.
/// - [`PaintError::NotReconciled`] if a visible canvas has no lifetime in `runtime` yet (not `reconcile`d). That
///   canvas's painter is not called.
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
        round: None,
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
        painter.set_round(level.round);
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
        let mut child_round = painter.round();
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
                outer_clip: parent_clip(nodes, node),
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
                ElementKind::RichText(spec) => rich_text::paint(&mut painter, &ctx, spec, state),
                ElementKind::Checkbox(spec) => {
                    checkbox::paint(&mut painter, &ctx, spec);
                    None
                }
            };
            if let Some(surface) = painted {
                child_backdrop = surface;
            }
            if element.layout_props().clip_children && node.clips && !element.children().is_empty()
            {
                let default = default_radius(element.kind(), input.theme);
                child_round = painter.add_round(&ctx, corner_radius(ctx.style, default));
            }
            preview = state.and_then(|s| s.drop_preview).map(|rect| (i, rect));
            if node.scroll.is_some_and(|scroll| scroll.thumb.is_some()) {
                scrollbar = Some(Scrollbar {
                    node: i,
                    pressed: ctx.pressed,
                    disabled: ctx.style.disabled,
                });
            }
            if let Some(found) = ring_of(&painter, layout, runtime, input, &ctx, (i, element)) {
                ring = Some((i, found));
            }
        }
        if !element.children().is_empty() || scrollbar.is_some() {
            stack.push(Level {
                children: element.children().iter(),
                backdrop: child_backdrop,
                round: child_round,
                scrollbar,
                preview,
            });
            #[cfg(test)]
            crate::painter::counts::stack(&stack, &mut cap);
        }
    }

    // Vòng focus và chú thích không bị góc bo nào cắt.
    painter.set_round(None);
    if let Some((owner, ring)) = ring {
        painter.set_owner(owner, PaintPart::Ring);
        ring.paint(&mut painter);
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
    /// Vùng cắt bo góc trong cùng của các con và của thanh cuộn (`Painter::round`).
    round: Option<usize>,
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
    /// Vạch tương phản sát mép trong của vòng, khi vòng lùi vào trên nền cùng màu với nó.
    contrast: Option<RectPrimitive>,
    clip: Option<Rect>,
}

impl FocusRing {
    fn paint(self, painter: &mut Painter<'_>) {
        painter.set_clip(self.clip);
        painter.rect(self.rect);
        if let Some(line) = self.contrast {
            painter.rect(line);
        }
    }
}

/// Vòng focus của nút thứ `at` (`ctx`, phần tử `element`) trong khung này, `None` nếu nó không vẽ vòng: chỗ **duy nhất** quyết
/// định có vòng hay không. Vòng chỉ có ở widget đang focus, không vô hiệu, trong cửa sổ đang focus, khi theme không tắt nó (độ dày
/// 0), khi app không tắt nó cho phần tử này (`Element::focus_ring`), và khi focus đến từ bàn phím (`PaintInput::focus_visible`) hay theme bảo luôn vẽ. Ô nhập văn bản luôn vẽ: con trỏ nhấp
/// nháy và viền ô không đổi khi focus, nên không có vòng thì có lúc không biết chữ sẽ vào ô nào.
fn ring_of<Msg>(
    painter: &Painter<'_>,
    layout: &LayoutTree,
    runtime: &UiRuntime,
    input: &PaintInput<'_>,
    ctx: &NodeCtx<'_>,
    (at, element): (usize, &Element<Msg>),
) -> Option<FocusRing> {
    let node = ctx.node;
    if !input.window_focused || input.focused != Some(&node.id) || ctx.style.disabled {
        return None;
    }
    if element.interaction_props().focus_ring_hidden {
        return None;
    }
    let shown = input.focus_visible
        || input.theme.controls.focus_ring_always
        || matches!(
            element.kind(),
            ElementKind::TextInput(_) | ElementKind::TextArea(_)
        );
    if !shown || focus_ring_width(input.theme) <= 0.0 {
        return None;
    }
    let nodes = layout.nodes();
    match element.kind() {
        // Danh sách: vòng focus quanh **hàng hoạt động** (`list::active_row`), không quanh cả danh sách.
        ElementKind::List | ElementKind::VirtualList(_) => {
            list_ring(painter, layout, node, runtime)
        }
        ElementKind::RadioGroup(spec) => radio_ring(painter, nodes, (at, element), spec.current()),
        _ => focus_ring(painter, ctx, element, Room::of(nodes, node)),
    }
}

/// Chỗ mà vòng focus của một nút được phép chiếm.
struct Room {
    /// Vùng clip của tổ tiên.
    clip: Option<Rect>,
    /// Mép trái của dải thanh cuộn dọc, mép trên của dải thanh cuộn ngang, của những tổ tiên có con trượt (nhỏ nhất nếu nhiều).
    bars: (Option<f32>, Option<f32>),
    /// Như `bars`, của chính nút.
    own_bars: (Option<f32>, Option<f32>),
}

impl Room {
    fn of(nodes: &[LayoutNode], node: &LayoutNode) -> Self {
        let mut bars = (None, None);
        let ancestors = std::iter::successors(node.parent, |&at| nodes.get(at)?.parent);
        for ancestor in ancestors.filter_map(|at| nodes.get(at)) {
            let (right, bottom) = scrollbar_edges(ancestor);
            bars = (least(bars.0, right), least(bars.1, bottom));
        }
        Self {
            clip: parent_clip(nodes, node),
            bars,
            own_bars: scrollbar_edges(node),
        }
    }

    /// Hộp vòng `ring` của nút có rect `own`, sau khi lùi vào ở những cạnh thiếu chỗ (#151); `true` nếu có cạnh nào lùi.
    ///
    /// Một cạnh lùi về mép clip khi vòng vượt mép đó mà cạnh của chính nút thì chưa (sát mép vẫn là chưa): vòng luôn trọn
    /// vẹn quanh phần thấy được. Cạnh của nút đã cuộn khuất thì để nguyên và bị clip cắt: chỗ hở cho biết nút còn phần nữa.
    /// Vòng cũng dừng trước dải thanh cuộn của tổ tiên, và trước dải của chính nút khi cạnh đó đã phải lùi. Ở cạnh đã cuộn khuất
    /// thì dải của tổ tiên thu hẹp vùng clip trả về thay vì khép vòng: cạnh vẫn hở mà vòng không đè lên thanh.
    fn fit(&self, own: Rect, ring: Rect, scale: f32) -> (Rect, Option<Rect>, bool) {
        let tolerance = 0.5 / scale;
        let [left, top, right, bottom] = edges(ring);
        let mut fitted = [left, top, right, bottom];
        let own = edges(own);
        let mut clip = self.clip;
        if let Some(clip) = clip.map(edges) {
            for side in 0..2 {
                if fitted[side] < clip[side] && own[side] >= clip[side] - tolerance {
                    fitted[side] = clip[side];
                }
            }
            for (side, bar) in [(2, self.own_bars.0), (3, self.own_bars.1)] {
                if fitted[side] > clip[side] && own[side] <= clip[side] + tolerance {
                    fitted[side] = bar.unwrap_or(clip[side]).min(clip[side]);
                }
            }
        }
        for (side, bar) in [(2, self.bars.0), (3, self.bars.1)] {
            let Some(bar) = bar else {
                continue;
            };
            match clip.map(edges) {
                Some(mut cut) if own[side] > cut[side] + tolerance => {
                    if bar < cut[side] {
                        cut[side] = bar;
                        clip = Some(from_edges(cut));
                    }
                }
                _ => fitted[side] = fitted[side].min(bar),
            }
        }
        (
            from_edges(fitted),
            clip,
            fitted != [left, top, right, bottom],
        )
    }
}

/// Rect có bốn mép trái, trên, phải, dưới; mép ngược thứ tự thì cỡ 0.
fn from_edges([x1, y1, x2, y2]: [f32; 4]) -> Rect {
    let size = Size::new((x2 - x1).max(0.0), (y2 - y1).max(0.0));
    Rect::new(Point::new(x1, y1), size)
}

/// Bốn mép của `r`: trái, trên, phải, dưới.
fn edges(r: Rect) -> [f32; 4] {
    let (x, y) = (r.origin.x, r.origin.y);
    [x, y, x + r.size.width, y + r.size.height]
}

fn least(a: Option<f32>, b: Option<f32>) -> Option<f32> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// Mép trong của dải thanh cuộn mà `node` đang vẽ: (dải dọc bên phải, dải ngang bên dưới).
fn scrollbar_edges(node: &LayoutNode) -> (Option<f32>, Option<f32>) {
    match node.scroll {
        Some(scroll) if scroll.thumb.is_some() => match scroll.axis {
            SplitAxis::Column => (Some(scroll.track.origin.x), None),
            SplitAxis::Row => (None, Some(scroll.track.origin.y)),
        },
        _ => (None, None),
    }
}

/// Vùng clip của cha (không tính vùng của chính nút): vòng focus của một `ScrollView` nằm ngoài rect của
/// nó nên không được cắt theo clip của chính nó.
fn parent_clip(nodes: &[LayoutNode], node: &LayoutNode) -> Option<Rect> {
    node.parent
        .and_then(|p| nodes.get(p))
        .and_then(|parent| parent.clip)
}

/// Vòng focus của widget: viền `focus_ring_width` màu `focus_ring` nằm ngoài rect (nới đúng bằng độ dày), bo góc cộng thêm
/// độ dày, cắt theo vùng clip của tổ tiên. Cạnh thiếu chỗ thì lùi vào ([`Room::fit`]); khi đó góc bo theo chính widget, và trên
/// nền `primary` (cùng màu với vòng trong theme có sẵn) có thêm vạch tương phản. `None` nếu widget không có phần nào thấy được.
fn focus_ring<Msg>(
    painter: &Painter<'_>,
    ctx: &NodeCtx<'_>,
    element: &Element<Msg>,
    room: Room,
) -> Option<FocusRing> {
    let theme = painter.theme;
    let own = ctx.node.rect;
    if !has_area(own) || room.clip.is_some_and(|clip| !overlaps(own, clip)) {
        return None;
    }
    let width = focus_ring_width(theme);
    let whole = focus_ring_box(own, theme, painter.scale);
    let (rect, clip, pulled) = room.fit(own, whole, painter.scale);
    if !has_area(rect) || clip.is_some_and(|clip| !overlaps(rect, clip)) {
        return None;
    }
    let own_radius = corner_radius(ctx.style, default_radius(element.kind(), theme));
    let radius = if pulled {
        own_radius
    } else {
        own_radius + width
    };
    let clear = Color::new(0.0, 0.0, 0.0, 0.0);
    let on_primary = painter.surface_of(ctx.style) == SurfaceRole::Primary
        || matches!(element.kind(), ElementKind::Button { .. }) && ctx.style.tone == Tone::Primary;
    let inside = Rect::new(
        Point::new(rect.origin.x + width, rect.origin.y + width),
        Size::new(
            rect.size.width - 2.0 * width,
            rect.size.height - 2.0 * width,
        ),
    );
    let contrast = (pulled && on_primary && has_area(inside)).then(|| {
        RectPrimitive::new(inside, clear)
            .rounded((radius - width).max(0.0))
            .bordered(theme.controls.outline_width, theme.colors.on_primary)
    });
    Some(FocusRing {
        rect: RectPrimitive::new(rect, clear)
            .rounded(radius)
            .bordered(width, theme.colors.focus_ring),
        contrast,
        clip,
    })
}

/// Bán kính góc của một loại phần tử khi nó không đặt [`Element::radius`].
fn default_radius<Msg>(kind: &ElementKind<Msg>, theme: &Theme) -> f32 {
    match kind {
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
        | ElementKind::RichText(_)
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
    }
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
        outer_clip: None,
    };
    focus_ring(painter, &ctx, option, Room::of(nodes, node))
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
        contrast: None,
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
