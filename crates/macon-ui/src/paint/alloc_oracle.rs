//! Oracle của U-ALLOC (`changes/U-ALLOC.md` mục 4, 5); chỉ biên dịch khi test.
//!
//! - **O1**: bản chép `paint_into` và `Painter::finish` của `main` (`48725cb`): duyệt bằng ngăn xếp giữ mọi anh em chờ, gom
//!   đoạn liền nhau cùng clip rồi dựng nhóm. Bản chép `paint_into` chạy trên **cùng** kiểu `Painter` của mã đang xét
//!   (`Painter::traced`); bản chép `finish` áp lên dãy `(clip, lệnh)` của vết, đầu ra của painter bên oracle bị bỏ. Ba
//!   lượt so với nhau, mỗi lượt vẽ đúng một lần trên cây và runtime riêng dựng từ cùng hạt (cache canvas nằm trong
//!   runtime): lần vẽ thật (`paint_frames`), đường mới có vết, và oracle. Kết quả (cả lỗi), lời gọi painter canvas và đời
//!   canvas so ở cả ba; vết so ở hai lượt sau, kể cả phần đã phát trước một lỗi duyệt.
//! - **O2**: danh sách vẽ làm phẳng một tầng (nhóm clip do painter dựng mở ra), đi song song với vết đã bỏ lệnh có clip
//!   không diện tích. Không bắt tách hay gộp nhóm cùng clip, không bắt clip ±0: chỉ O1 bắt.
//! - Mô hình ngẫu nhiên (cây không quá 200 nút, tiêm clip, tag lệch, canvas chưa reconcile) so O1 và O2, kèm bảng ô phủ: mỗi luật
//!   của 2.1 (a), (b) phải được ít nhất một hạt chạm.
//! - Bộ đếm `cfg(test)` (3.1 (1)) ở cây `Flat` N = 1.000 và ở mọi hạt của mô hình.

use std::sync::{Arc, Mutex};

use super::*;
use crate::components::Tone;
use crate::engine::display_list::{ClipGroup, ClipShape, MAX_CLIP_DEPTH, Primitive, TextPrimitive};
use crate::engine::geometry::{Point, Size};
use crate::id::Key;
use crate::layouts::{FixedAdvanceMeasure, LayoutInput, Length, layout};
use crate::painter::counts::{self, HeapMark, PaintCounts};
use crate::runtime::{elements, resolve_ids};
use crate::widgets::canvas::Canvas;
use crate::widgets::checkbox::{CheckState, Checkbox};
use crate::widgets::list::{ListItem, ListView};
use crate::widgets::modal::Modal;
use crate::widgets::progress::ProgressBar;
use crate::widgets::radio::RadioGroup;
use crate::widgets::slider::Slider;
use crate::widgets::split::{Pane, SplitPane};
use crate::widgets::switch::Switch;
use crate::widgets::tabs::{Tab, TabBar};
use crate::widgets::text_area::TextArea;
use crate::widgets::text_input::TextInput;
use crate::widgets::virtual_list::{RowHeight, VirtualList, VirtualRow};

// ---------------------------------------------------------------------------------------------
// O1: bản chép của `main` (48725cb `paint.rs:213-392`, `painter.rs:240-250`, `:323-344`)
// ---------------------------------------------------------------------------------------------

/// Bản chép `paint_into` của `main`; khác hai chỗ: nhận `&mut Painter` để vết còn đọc được khi duyệt lỗi, và đưa bản đo
/// danh nghĩa cho canvas.
fn legacy_paint_into<Msg>(
    root: &Element<Msg>,
    layout: &LayoutTree,
    runtime: &UiRuntime,
    input: &PaintInput<'_>,
    painter: &mut Painter<'_>,
) -> Result<TabFrames, PaintError> {
    let env = input.env();
    let mut frames = TabFrames::default();
    let nodes = layout.nodes();
    let Some(root_node) = nodes.first() else {
        return Ok(frames);
    };
    painter.set_owner(0, PaintPart::Body);
    if has_area(root_node.rect) {
        painter.rect(RectPrimitive::new(
            root_node.rect,
            input.theme.colors.background,
        ));
    }
    let mut ring: Option<(usize, FocusRing)> = None;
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
                    scroll::paint_scrollbar(painter, node, pressed, disabled);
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
                    let surface = panel::paint_surface(painter, &ctx, 0.0);
                    if let Some(role) = surface {
                        ctx.backdrop = painter.backdrop_over(role, ctx.backdrop);
                    }
                    label::paint(painter, &ctx, text);
                    surface
                }
                ElementKind::Button { label, .. } => {
                    button::paint(painter, &ctx, label);
                    None
                }
                ElementKind::Panel => {
                    panel::paint_surface(painter, &ctx, input.theme.radius.medium)
                }
                ElementKind::Row
                | ElementKind::Column
                | ElementKind::Stack
                | ElementKind::Table
                | ElementKind::ScrollRow
                | ElementKind::ScrollView => panel::paint_surface(painter, &ctx, 0.0),
                ElementKind::Image(spec) => image::paint(painter, &ctx, spec),
                ElementKind::Modal { scrim, .. } => {
                    let content = nodes.get(i + 1).filter(|c| c.parent == Some(i));
                    modal::paint(painter, &ctx, *scrim, input.theme.radius.large, content)
                }
                ElementKind::Popup { .. } => {
                    let content = nodes.get(i + 1).filter(|c| c.parent == Some(i));
                    modal::paint(painter, &ctx, false, input.theme.radius.medium, content)
                }
                ElementKind::Canvas { canvas: spec } => {
                    canvas::paint(painter, &ctx, spec, &env, runtime, NOMINAL_METER)?;
                    None
                }
                ElementKind::TabBar(bar) => {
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
                    tabs::paint(painter, &ctx, bar, &frame);
                    frames.push(node.id.clone(), frame);
                    None
                }
                ElementKind::TextInput(spec) => {
                    let frame = input.text_frames.and_then(|f| f.get(&node.id));
                    text_input::paint(painter, &ctx, spec, frame);
                    None
                }
                ElementKind::TextArea(spec) => {
                    let frame = input.area_frames.and_then(|f| f.get(&node.id));
                    text_area::paint(painter, &ctx, spec, frame);
                    None
                }
                ElementKind::List
                | ElementKind::VirtualList(_)
                | ElementKind::RadioGroup(_)
                | ElementKind::SplitPane(_)
                | ElementKind::Dock(_) => panel::paint_surface(painter, &ctx, 0.0),
                ElementKind::Splitter(axis) => {
                    split::paint_splitter(painter, &ctx, *axis);
                    None
                }
                ElementKind::Switch(spec) => {
                    switch::paint(painter, &ctx, spec);
                    None
                }
                ElementKind::ProgressBar(spec) => {
                    progress::paint(painter, &ctx, *spec);
                    None
                }
                ElementKind::Radio(spec) => {
                    radio::paint(painter, &ctx, spec);
                    None
                }
                ElementKind::Slider(spec) => {
                    slider::paint(painter, &ctx, spec);
                    None
                }
                ElementKind::Checkbox(spec) => {
                    checkbox::paint(painter, &ctx, spec);
                    None
                }
                ElementKind::ListEntry(entry) => {
                    list::paint_entry(painter, &ctx, entry, (input.row_texts, i));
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
                let found = match element.kind() {
                    ElementKind::List | ElementKind::VirtualList(_) => {
                        list_ring(painter, layout, node, runtime)
                    }
                    ElementKind::RadioGroup(spec) => {
                        radio_ring(painter, nodes, (i, element), spec.current())
                    }
                    _ => focus_ring(painter, &ctx, element, parent_clip(nodes, node)),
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
    runtime
        .canvas_life()
        .retain(|id| layout.get(id).is_some_and(|node| node.tag == "canvas"));
    Ok(frames)
}

/// Bản chép `Step` của `main`.
enum Step<'e, Msg> {
    Node(&'e Element<Msg>, SurfaceRole),
    Scrollbar {
        node: usize,
        pressed: bool,
        disabled: bool,
    },
}

/// Bản chép `Painter::push` (gom đoạn) và `Painter::finish` của `main`, áp lên dãy `(clip, lệnh)` của vết.
fn legacy_finish(trace: &[TracedCommand]) -> Result<DisplayList, PaintError> {
    let mut segments: Vec<(Option<Rect>, Vec<Primitive>)> = Vec::new();
    for (_, _, clip, primitive) in trace {
        match segments.last_mut() {
            Some((c, primitives)) if c == clip => primitives.push(primitive.clone()),
            _ => segments.push((*clip, vec![primitive.clone()])),
        }
    }
    let mut out = DisplayList::new();
    for (clip, primitives) in segments {
        let Some(clip) = clip else {
            for primitive in primitives {
                out.push(primitive);
            }
            continue;
        };
        if !(clip.size.width > 0.0 && clip.size.height > 0.0) {
            continue;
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

type Painted = Result<(DisplayList, TabFrames), PaintError>;

/// Kết quả của một lượt vẽ: danh sách (hay lỗi) và khung tab, lời gọi painter canvas, đời canvas ngay sau lượt đó.
struct Side {
    result: Painted,
    calls: Vec<String>,
    /// Ảnh chụp mọi trạng thái theo đời canvas.
    lives: String,
    /// Id các canvas còn mục.
    slots: Vec<WidgetId>,
}

/// Vết của một lượt duyệt, kể cả phần đã phát trước khi duyệt lỗi.
struct Walk {
    trace: Vec<TracedCommand>,
    /// Duyệt xong không lỗi.
    finished: bool,
}

type Calls = Arc<Mutex<Vec<String>>>;

/// Đồ riêng của một lượt: cây, runtime đã reconcile cây đó, nhật ký lời gọi painter canvas của cây đó.
struct Rig {
    root: Element<M>,
    runtime: UiRuntime,
    calls: Calls,
}

impl Rig {
    fn new(seed: u64) -> Self {
        let calls = Calls::default();
        let root = tree_of(seed, &calls);
        let runtime = runtime_of(&root, seed);
        Self {
            root,
            runtime,
            calls,
        }
    }

    /// Chụp tác dụng phụ của lượt vẽ vừa xong cùng `result` của nó.
    fn side(&self, result: Painted) -> Side {
        let life = self.runtime.canvas_life();
        Side {
            result,
            calls: std::mem::take(&mut *self.calls.lock().unwrap()),
            lives: life.fingerprint(),
            slots: life.ids(),
        }
    }

    /// Lần vẽ thật (`paint_frames`), đúng một lần, cùng bộ đếm của nó.
    fn real(&self, tree: &LayoutTree, input: &PaintInput<'_>) -> (Side, PaintCounts) {
        counts::take();
        let result = paint_frames(&self.root, tree, &self.runtime, input);
        let counted = counts::take();
        (self.side(result), counted)
    }

    /// Đường mới với painter có vết.
    fn traced(&self, tree: &LayoutTree, input: &PaintInput<'_>) -> (Side, Walk) {
        let (painter, trace) = Painter::traced(input.theme, input.scale_factor);
        let walked = paint_into(
            &self.root,
            tree,
            &self.runtime,
            input,
            NOMINAL_METER,
            painter,
        );
        let finished = walked.is_ok();
        let result = walked.and_then(|(p, frames)| p.finish().map(|list| (list, frames)));
        let trace = trace.take();
        (self.side(result), Walk { trace, finished })
    }

    /// Oracle: bản chép `paint_into` rồi bản chép `finish` trên vết.
    fn legacy(&self, tree: &LayoutTree, input: &PaintInput<'_>) -> (Side, Walk) {
        let (mut painter, trace) = Painter::traced(input.theme, input.scale_factor);
        let walked = legacy_paint_into(&self.root, tree, &self.runtime, input, &mut painter);
        let finished = walked.is_ok();
        let trace = trace.take();
        let result = walked.and_then(|frames| legacy_finish(&trace).map(|list| (list, frames)));
        (self.side(result), Walk { trace, finished })
    }
}

/// O1: hai lượt bằng nhau từng phần tử (`==` và `Debug`, vì `Debug` in cả `depth`, `too_deep` và dấu của số không), cùng
/// lỗi nếu lỗi, cùng tác dụng phụ.
fn compare(ctx: &str, new: &Side, old: &Side) {
    assert_eq!(new.result, old.result, "{ctx}: kết quả");
    assert_eq!(
        format!("{:?}", new.result),
        format!("{:?}", old.result),
        "{ctx}: Debug"
    );
    assert_eq!(new.calls, old.calls, "{ctx}: lời gọi painter canvas");
    assert_eq!(new.lives, old.lives, "{ctx}: đời canvas sau retain");
}

/// O1: hai lượt duyệt phát cùng một vết, dừng cùng chỗ.
fn compare_walk(ctx: &str, new: &Walk, old: &Walk) {
    assert_eq!(
        format!("{:?}", new.trace),
        format!("{:?}", old.trace),
        "{ctx}: vết"
    );
    assert_eq!(new.finished, old.finished, "{ctx}: duyệt lỗi ở một bên");
}

fn has_area_clip(clip: &Option<Rect>) -> bool {
    clip.is_none_or(|c| c.size.width > 0.0 && c.size.height > 0.0)
}

/// O2: làm phẳng `list` một tầng song song với vết; trả (số lệnh lá, số nhóm do painter dựng).
fn flatten(list: &DisplayList, trace: &[TracedCommand]) -> Result<(usize, usize), String> {
    let kept: Vec<&TracedCommand> = trace.iter().filter(|c| has_area_clip(&c.2)).collect();
    let mut flat: Vec<(Option<Rect>, &Primitive)> = Vec::new();
    let mut groups = 0;
    for item in list.iter() {
        match (kept.get(flat.len()), item) {
            (Some((_, _, Some(_), _)), Primitive::Clip(group)) => {
                let rect = match group.shape() {
                    ClipShape::Rect(rect) => *rect,
                    other => return Err(format!("hình clip {other:?}")),
                };
                groups += 1;
                flat.extend(group.content().iter().map(|p| (Some(rect), p)));
            }
            _ => flat.push((None, item)),
        }
    }
    if flat.len() != kept.len() {
        return Err(format!("{} lệnh phẳng, vết {}", flat.len(), kept.len()));
    }
    for (i, ((clip, p), (_, _, c, q))) in flat.iter().zip(&kept).enumerate() {
        if clip != c || *p != q {
            return Err(format!("lệnh {i}: {clip:?} {p:?} khác vết {c:?} {q:?}"));
        }
    }
    Ok((flat.len(), groups))
}

// ---------------------------------------------------------------------------------------------
// Mô hình ngẫu nhiên
// ---------------------------------------------------------------------------------------------

/// PRNG `SplitMix64`.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
}

#[derive(Debug, Clone)]
enum M {
    Tap,
}

const TEXTS: [&str; 4] = ["a", "bb cc", "", "dddd eeee ffff"];
const SURFACES: [SurfaceRole; 4] = [
    SurfaceRole::None,
    SurfaceRole::Surface,
    SurfaceRole::Primary,
    SurfaceRole::SurfaceVariant,
];
const TONES: [Tone; 4] = [Tone::Secondary, Tone::Primary, Tone::Danger, Tone::Ghost];
const VIEW: Size = Size::new(300.0, 240.0);

fn text_command(text: &str) -> TextPrimitive {
    let style = Theme::light().typography.style_for(Default::default());
    TextPrimitive::new(
        Point::new(0.0, 0.0),
        text,
        Color::new(0.0, 0.0, 0.0, 1.0),
        style,
    )
}

/// Danh sách `depth` nhóm clip lồng quanh một hình chữ nhật và một đoạn chữ (canvas bọc thêm một tầng).
fn nested(depth: usize, area: Rect) -> DisplayList {
    let mut list = DisplayList::new();
    list.push_rect(RectPrimitive::new(area, Color::new(0.0, 0.0, 0.0, 1.0)));
    list.push_text(text_command("canvas"));
    for _ in 0..depth {
        let group = ClipGroup::new(ClipShape::Rect(area), list).expect("clip");
        list = DisplayList::new();
        list.push_clip(group);
    }
    list
}

struct Gen {
    rng: Rng,
    /// Số nút còn được sinh.
    budget: usize,
    calls: Calls,
}

impl Gen {
    /// Một phần tử; nó cùng mọi hậu duệ không quá `budget` nút (tiền điều kiện: `budget` ≥ 1), và được trừ vào `budget`.
    fn element(&mut self, depth: usize) -> Element<M> {
        let text = TEXTS[self.rng.below(TEXTS.len())];
        let mut e = if depth < 6 && self.budget > 1 && self.rng.chance(55) {
            let kind = self.rng.below(7);
            // Hộp thoại bọc các con trong một cột: hai nút.
            self.budget -= if kind == 5 { 2 } else { 1 };
            let n = self.rng.below(5);
            let mut kids: Vec<Element<M>> = Vec::new();
            // Mỗi ô của `SplitPane` sau ô đầu kéo theo một vạch.
            let divider = |kids: &[Element<M>]| usize::from(kind == 6 && !kids.is_empty());
            while kids.len() < n && self.budget > divider(&kids) {
                self.budget -= divider(&kids);
                kids.push(self.element(depth + 1));
            }
            match kind {
                0 => Element::panel(kids),
                1 => Element::row(kids),
                2 => Element::column(kids),
                3 => Element::stack(kids),
                4 => Element::scroll_view(kids).height(Length::Fixed(40.0)),
                5 => Element::modal(Modal::new(Element::column(kids)).scrim(self.rng.chance(50))),
                _ => {
                    let panes = kids.into_iter().map(|kid| Pane::fill(kid, 1.0).min(0.0));
                    let split = SplitPane::row(panes.collect(), |_| M::Tap);
                    Element::split_pane(split).height(Length::Fixed(40.0))
                }
            }
        } else {
            let mut leaf = self.leaf(text);
            // Danh sách mang cả các hàng: không đủ chỗ thì thay bằng nhãn.
            if elements(&leaf).count() > self.budget {
                leaf = Element::label(text);
            }
            self.budget -= elements(&leaf).count();
            leaf
        };
        if self.rng.chance(25) {
            e = e.surface(SURFACES[self.rng.below(SURFACES.len())]);
        }
        if self.rng.chance(10) {
            e = e.disabled(true);
        }
        if self.rng.chance(4) {
            e = e.width(Length::Fixed(0.0));
        }
        e
    }

    fn leaf(&mut self, text: &str) -> Element<M> {
        let items = |p: &str| {
            (0..3)
                .map(|i| ListItem::new(format!("{p}{i}"), text, M::Tap))
                .collect()
        };
        match self.rng.below(15) {
            0 | 1 => Element::label(text),
            2 => Element::button(text, M::Tap).tone(TONES[self.rng.below(TONES.len())]),
            3 => Element::text_input(TextInput::new(text, |_| M::Tap)),
            4 => Element::text_area(TextArea::new(text, |_| M::Tap)),
            5 => Element::list(ListView::flat(items("i"))),
            6 => Element::virtual_list(VirtualList::new(
                3,
                RowHeight::Fixed(20.0),
                |i| Key::new(format!("v{i}")),
                |i| VirtualRow::Item {
                    item: ListItem::new(format!("v{i}"), "v", M::Tap),
                    header: None,
                },
            )),
            7 | 8 => {
                let depth = [0, 0, 1, MAX_CLIP_DEPTH - 1, MAX_CLIP_DEPTH][self.rng.below(5)];
                let calls = Arc::clone(&self.calls);
                let key = self.rng.below(3) as u64;
                let canvas = Canvas::new(move |p| {
                    calls.lock().unwrap().push(format!("{depth} {:?}", p.rect));
                    nested(depth, p.rect)
                });
                Element::canvas(canvas.paint_key(key)).height(Length::Fixed(30.0))
            }
            9 => {
                let state = [
                    CheckState::Unchecked,
                    CheckState::Checked,
                    CheckState::Mixed,
                ][self.rng.below(3)];
                Element::checkbox(Checkbox::new(text, state, M::Tap))
            }
            10 => Element::switch(Switch::new(text, self.rng.chance(50), M::Tap)),
            11 => Element::progress_bar(ProgressBar::new(self.rng.below(5) as f32 / 4.0)),
            12 => {
                let selected = [None, Some(0), Some(2)][self.rng.below(3)];
                Element::radio_group(RadioGroup::new([text; 3], selected, |_| M::Tap))
            }
            13 => {
                let value = self.rng.below(5) as f64 / 4.0;
                Element::slider(Slider::new(value, |_| M::Tap))
            }
            _ => Element::tab_bar(
                TabBar::new(
                    (0..3)
                        .map(|i| Tab::new(format!("t{i}"), text, M::Tap))
                        .collect(),
                )
                .selected("t1"),
            ),
        }
    }
}

/// Số nút tối đa của cây hạt `seed`, kể cả gốc: từ 3 tới 200.
fn node_limit(seed: u64) -> usize {
    3 + (seed % 198) as usize
}

/// Cây của hạt `seed` (cùng hạt: cùng cây), canvas ghi lời gọi vào `calls`.
fn tree_of(seed: u64, calls: &Calls) -> Element<M> {
    let mut g = Gen {
        rng: Rng(seed),
        budget: node_limit(seed) - 1,
        calls: Arc::clone(calls),
    };
    let mut kids = vec![g.element(1)];
    if g.budget > 0 {
        kids.push(g.element(1));
    }
    Element::column(kids)
}

/// Runtime đã reconcile `root`, trạng thái hover, nhấn, cuộn và hàng hoạt động theo hạt.
fn runtime_of(root: &Element<M>, seed: u64) -> UiRuntime {
    let mut runtime = UiRuntime::new();
    runtime.reconcile(root).expect("reconcile");
    let mut rng = Rng(seed ^ 0xA11C);
    for widget in resolve_ids(root).expect("id") {
        if let Some(state) = runtime.state_mut(&widget.id) {
            state.hovered = rng.chance(10);
            state.pressed = rng.chance(5);
            state.scroll_offset = [0.0, 6.0, 1000.0][rng.below(3)];
        }
        if rng.chance(50) {
            runtime.set_active_item(&widget.id, Some(Key::new("i1")));
        }
    }
    runtime
}

/// Layout tiêm lỗi: clip của nút (NaN, ∞, không diện tích, xen kẽ hai clip, ±0), tag lệch, nút cỡ 0, canvas chưa reconcile.
fn inject(tree: &LayoutTree, rng: &mut Rng) -> LayoutTree {
    let all = Rect::new(Point::new(0.0, 0.0), VIEW);
    let rect = |x: f32, w: f32| Rect::new(Point::new(x, 0.0), Size::new(w, VIEW.height));
    let clips = [
        None,
        Some(all),
        Some(Rect::new(Point::new(-0.0, -0.0), VIEW)),
        Some(rect(0.0, 150.0)),
        Some(rect(10.0, 0.0)),
        Some(rect(0.0, f32::NAN)),
        Some(rect(f32::NAN, 150.0)),
        Some(rect(0.0, f32::INFINITY)),
    ];
    let rate = [5, 20, 60][rng.below(3)];
    let mut nodes = tree.nodes().to_vec();
    for (i, node) in nodes.iter_mut().enumerate() {
        if rng.chance(rate) {
            node.clip = clips[rng.below(clips.len())];
        }
        if rng.chance(rate / 5) {
            node.tag = if node.tag == "label" {
                "button"
            } else {
                "label"
            };
        }
        if rng.chance(rate / 5) {
            node.rect.size.width = 0.0;
        }
        if node.tag == "canvas" && rng.chance(rate / 2) {
            node.id = WidgetId::root().positional_child(10_000 + i);
        }
    }
    LayoutTree::from_nodes(nodes)
}

/// Ô phủ: luật của 2.1 (a) rồi (b).
const CELLS: [&str; 21] = [
    "a1 nhóm nối lệnh cùng clip",
    "a1 clip đổi mở nhóm mới",
    "a1 A→B→A thành ba nhóm",
    "a1 ±0 gộp một nhóm",
    "a2 clip None ra cấp trên",
    "a2 clip không diện tích bỏ lệnh",
    "a3 nhóm lỗi hoãn tới finish",
    "a3 hai nhóm lỗi: lỗi đầu",
    "a4 nhóm canvas giữa nhóm mở",
    "a5 nhóm cuối đóng ở finish",
    "a5 lỗi duyệt sau lỗi hoãn",
    "a5 canvas lỗi clip khi duyệt",
    "a5 canvas chưa reconcile",
    "a5 retain chạy khi có lỗi hoãn",
    "b thanh cuộn sau hậu duệ",
    "b tag lệch vẫn duyệt con",
    "b nút không thấy vẫn duyệt con",
    "b nền khôi phục cho anh em sau",
    "b cây sâu ≥ 4",
    "b vòng focus",
    "b vòng hàng danh sách",
];

fn bits(clip: Option<Rect>) -> Option<[u32; 4]> {
    clip.map(|r| [r.origin.x, r.origin.y, r.size.width, r.size.height].map(f32::to_bits))
}

fn finite(r: Rect) -> bool {
    [r.origin.x, r.origin.y, r.size.width, r.size.height]
        .iter()
        .all(|v| v.is_finite())
}

fn is_under(nodes: &[LayoutNode], mut j: usize, s: usize) -> bool {
    while let Some(p) = nodes.get(j).and_then(|n| n.parent) {
        if p == s {
            return true;
        }
        j = p;
    }
    false
}

/// Nhóm mang `clip` lỗi khi dựng: có diện tích nhưng không hữu hạn.
fn fails(clip: &Option<Rect>) -> bool {
    has_area_clip(clip) && clip.is_some_and(|r| !finite(r))
}

/// Số nhóm lỗi đã ĐÓNG trong vết, tức đã ghi lỗi hoãn: sau nó còn một lệnh mang clip khác. Nhóm lỗi cuối còn mở không tính.
fn closed_failing(trace: &[TracedCommand]) -> usize {
    trace
        .windows(2)
        .filter(|w| fails(&w[0].2) && w[0].2 != w[1].2)
        .count()
}

/// Có canvas mất mục sau lượt vẽ: chỉ `retain` bỏ mục (vẽ chỉ thêm hay thay).
fn retired(before: &[WidgetId], after: &[WidgetId]) -> bool {
    before.iter().any(|id| !after.contains(id))
}

/// Ô mà một lượt vẽ (bên oracle) chạm.
fn touched(
    root: &Element<M>,
    tree: &LayoutTree,
    old: &Side,
    walk: &Walk,
    slots_before: &[WidgetId],
    hit: &mut [bool],
) {
    let (trace, walked) = (walk.trace.as_slice(), walk.finished);
    let area = |c: &Option<Rect>| c.is_some() && has_area_clip(c);
    let clip_of = |c: &TracedCommand| c.2;
    for w in trace.windows(2) {
        let (a, b) = (clip_of(&w[0]), clip_of(&w[1]));
        hit[0] |= area(&a) && bits(a) == bits(b);
        hit[1] |= area(&a) && area(&b) && a != b;
        hit[3] |= a.is_some() && a == b && bits(a) != bits(b);
        hit[8] |= area(&a) && b.is_none() && matches!(w[1].3, Primitive::Clip(_));
    }
    for w in trace.windows(3) {
        let c: Vec<_> = w.iter().map(clip_of).collect();
        hit[2] |= c.iter().all(area) && bits(c[0]) == bits(c[2]) && c[0] != c[1];
    }
    hit[4] |= trace
        .iter()
        .any(|c| c.2.is_none() && !matches!(c.3, Primitive::Clip(_)));
    hit[5] |= trace.iter().any(|c| !has_area_clip(&c.2));
    let mut failing = 0;
    for (k, c) in trace.iter().enumerate() {
        let opens = k == 0 || trace[k - 1].2 != c.2;
        failing += usize::from(opens && fails(&c.2));
    }
    let deferred = walked && old.result.is_err();
    hit[6] |= deferred;
    hit[7] |= deferred && failing >= 2;
    hit[9] |= trace.last().is_some_and(|c| area(&c.2));
    hit[10] |= !walked && closed_failing(trace) >= 1;
    hit[11] |= !walked && matches!(old.result, Err(PaintError::Clip(_)));
    hit[12] |= matches!(old.result, Err(PaintError::NotReconciled(_)));
    hit[13] |= deferred && retired(slots_before, &old.slots);
    let nodes = tree.nodes();
    let els: Vec<&Element<M>> = elements(root).collect();
    let body = |j: usize| trace.iter().any(|c| c.0 == j && c.1 == PaintPart::Body);
    let fed = |i: usize| (i + 1..nodes.len()).any(|j| is_under(nodes, j, i) && body(j));
    for (k, c) in trace.iter().enumerate() {
        if c.1 == PaintPart::Scrollbar {
            hit[14] |= trace[..k]
                .iter()
                .any(|d| d.1 == PaintPart::Body && is_under(nodes, d.0, c.0));
        }
        if c.1 == PaintPart::Ring {
            hit[19] = true;
            hit[20] |= nodes.get(c.0).is_some_and(|n| n.tag == "list");
        }
    }
    for (i, (node, el)) in nodes.iter().zip(&els).enumerate() {
        hit[15] |= node.tag != el.tag() && fed(i);
        hit[16] |= node.tag == el.tag() && !visible(node) && fed(i);
        let sibling = (i + 1..nodes.len()).any(|j| nodes[j].parent == node.parent && body(j));
        hit[17] |= el.style_props().surface != SurfaceRole::None && body(i) && fed(i) && sibling;
        hit[18] |= node.depth >= 4 && body(i);
    }
}

/// Một lượt vẽ của mỗi bộ đồ (thật, có vết, oracle) trên cùng `tree`.
fn pass(
    ctx: &str,
    [real, traced, legacy]: &[Rig; 3],
    tree: &LayoutTree,
    input: &PaintInput<'_>,
    hit: &mut [bool],
) {
    let before = legacy.runtime.canvas_life().ids();
    let (new, c) = real.real(tree, input);
    let (again, walk) = traced.traced(tree, input);
    let (old, old_walk) = legacy.legacy(tree, input);
    compare(&format!("{ctx}, vẽ thật"), &new, &old);
    compare(&format!("{ctx}, có vết"), &again, &old);
    compare_walk(ctx, &walk, &old_walk);
    let height = 1 + tree
        .nodes()
        .iter()
        .map(|n| usize::from(n.depth))
        .max()
        .unwrap_or(0);
    assert!(
        c.stack_max <= height + 1,
        "{ctx}: {c:?}, chiều cao {height}"
    );
    assert!(
        c.stack_growths <= ceil_log2(height + 1) + 1,
        "{ctx}: {c:?}, chiều cao {height}"
    );
    if let Ok((list, _)) = &new.result {
        let (leaves, groups) =
            flatten(list, &walk.trace).unwrap_or_else(|e| panic!("{ctx}: O2: {e}"));
        assert_eq!(
            (c.moved, c.buffers, c.heap_changed),
            (leaves, 1 + groups, 0),
            "{ctx}: {c:?}"
        );
    }
    touched(&legacy.root, tree, &old, &old_walk, &before, hit);
}

/// Một hạt: hai lượt (layout thật, rồi layout tiêm lỗi), mỗi lượt so O1, O2 và bộ đếm. Trả số nút.
fn run_seed(seed: u64, hit: &mut [bool]) -> usize {
    let rigs = [Rig::new(seed), Rig::new(seed), Rig::new(seed)];
    let mut rng = Rng(seed.wrapping_mul(31) ^ 0xC0DE);
    let theme = if rng.chance(50) {
        Theme::light()
    } else {
        Theme::dark()
    };
    let scale = [1.0, 1.25, 2.0][rng.below(3)];
    let tree = layout(
        &rigs[0].root,
        &LayoutInput::new(VIEW, scale, &theme),
        &mut FixedAdvanceMeasure::new(0.5),
        &rigs[0].runtime,
    )
    .expect("layout");
    let limit = node_limit(seed);
    assert!(
        tree.len() <= limit,
        "hạt {seed}: {} nút, giới hạn {limit}",
        tree.len()
    );
    let focus = (!rng.chance(20)).then(|| tree.nodes()[rng.below(tree.len())].id.clone());
    let input = PaintInput::new(&theme, scale)
        .with_focused(focus.as_ref())
        .with_window_focused(rng.chance(85));
    pass(&format!("hạt {seed} lượt 1"), &rigs, &tree, &input, hit);
    let injected = inject(&tree, &mut rng);
    pass(&format!("hạt {seed} lượt 2"), &rigs, &injected, &input, hit);
    tree.len()
}

const SEEDS: u64 = 600;

/// O1 và O2 trên mọi hạt; mọi ô phủ được chạm.
#[test]
fn random_trees_paint_like_the_legacy_copy() {
    let mut hit = [false; CELLS.len()];
    let largest = (0..SEEDS).map(|seed| run_seed(seed, &mut hit)).max();
    println!("cây lớn nhất: {largest:?} nút");
    let missed: Vec<&str> = CELLS
        .iter()
        .zip(hit)
        .filter(|(_, h)| !h)
        .map(|(c, _)| *c)
        .collect();
    assert!(missed.is_empty(), "ô chưa được chạm: {missed:?}");
}

// ---------------------------------------------------------------------------------------------
// Luật thứ tự lỗi và retain (2.1, "Thứ tự lỗi")
// ---------------------------------------------------------------------------------------------

/// Cột [nhãn, nhãn, canvas], đã reconcile và layout.
fn label_and_canvas() -> (Element<M>, UiRuntime, LayoutTree, Theme) {
    let root = Element::column(vec![
        Element::label("chữ"),
        Element::label("sau"),
        Element::canvas(Canvas::new(|p| nested(0, p.rect))).height(Length::Fixed(30.0)),
    ]);
    let theme = Theme::light();
    let mut runtime = UiRuntime::new();
    runtime.reconcile(&root).expect("reconcile");
    let tree = layout(
        &root,
        &LayoutInput::new(VIEW, 1.0, &theme),
        &mut FixedAdvanceMeasure::new(0.5),
        &runtime,
    )
    .expect("layout");
    (root, runtime, tree, theme)
}

/// Nhãn đầu (nút 1) mang clip rộng vô hạn: nhóm của nó lỗi khi dựng, và nhãn sau (nút 2, clip khác) đóng nó trước khi tới
/// canvas (nút 3), nên lỗi hoãn đã được ghi lúc canvas vẽ.
fn with_failing_label(tree: &LayoutTree, canvas: impl Fn(&mut LayoutNode)) -> LayoutTree {
    let mut nodes = tree.nodes().to_vec();
    nodes[1].clip = Some(Rect::new(
        Point::new(0.0, 0.0),
        Size::new(f32::INFINITY, 10.0),
    ));
    canvas(&mut nodes[3]);
    LayoutTree::from_nodes(nodes)
}

#[test]
fn a_traversal_error_beats_a_deferred_group_error() {
    let (root, runtime, tree, theme) = label_and_canvas();
    let input = PaintInput::new(&theme, 1.0);
    let deferred = with_failing_label(&tree, |_| {});
    assert!(matches!(
        paint_frames(&root, &deferred, &runtime, &input),
        Err(PaintError::Clip(_))
    ));
    let unknown = WidgetId::root().positional_child(99);
    let both = with_failing_label(&tree, |canvas| canvas.id = unknown.clone());
    let (painter, trace) = Painter::traced(&theme, 1.0);
    assert!(paint_into(&root, &both, &runtime, &input, NOMINAL_METER, painter).is_err());
    assert_eq!(
        closed_failing(&trace.borrow()),
        1,
        "nhóm lỗi đã đóng trước lỗi duyệt"
    );
    assert_eq!(
        paint_frames(&root, &both, &runtime, &input).map(|_| ()),
        Err(PaintError::NotReconciled(unknown))
    );
}

#[test]
fn a_deferred_error_still_retains_canvas_lives() {
    let (root, runtime, tree, theme) = label_and_canvas();
    let input = PaintInput::new(&theme, 1.0);
    paint_frames(&root, &tree, &runtime, &input).expect("vẽ");
    assert!(
        !runtime.canvas_life().fingerprint().starts_with("slots=[]"),
        "canvas có mục"
    );
    let gone = with_failing_label(&tree, |canvas| canvas.tag = "label");
    assert!(matches!(
        paint_frames(&root, &gone, &runtime, &input),
        Err(PaintError::Clip(_))
    ));
    assert!(
        runtime.canvas_life().fingerprint().starts_with("slots=[]"),
        "retain bỏ mục canvas"
    );
}

// ---------------------------------------------------------------------------------------------
// Bộ đếm (3.1 (1)) ở cây `Flat` N = 1.000 (`tests/bench_rebuild.rs`: `Stack` 999 lá, chẵn nhãn, lẻ nút)
// ---------------------------------------------------------------------------------------------

/// Số đếm của một lần `paint_frames` trên cây `Flat`, cùng số lệnh lá và số nhóm do painter dựng (O2) và chiều cao cây.
fn flat_counts() -> (PaintCounts, usize, usize, usize) {
    let leaves = (0..999)
        .map(|i| {
            if i % 2 == 0 {
                Element::label(format!("mục {i}"))
            } else {
                Element::button(format!("Nút {i}"), M::Tap)
            }
        })
        .collect();
    let root = Element::stack(leaves);
    let theme = Theme::light();
    let mut runtime = UiRuntime::new();
    runtime.reconcile(&root).expect("reconcile");
    let tree = layout(
        &root,
        &LayoutInput::new(Size::new(1280.0, 800.0), 1.0, &theme),
        &mut FixedAdvanceMeasure::new(0.5),
        &runtime,
    )
    .expect("layout");
    let input = PaintInput::new(&theme, 1.0);
    counts::take();
    let (list, _) = paint_frames(&root, &tree, &runtime, &input).expect("vẽ");
    let counted = counts::take();
    let (_, trace) = paint_traced(&root, &tree, &runtime, &input).expect("vẽ");
    let (leaves, groups) = flatten(&list, &trace).expect("O2");
    assert_eq!(leaves, 1 + 500 + 2 * 499, "lệnh của cây Flat");
    let height = 1 + tree
        .nodes()
        .iter()
        .map(|n| usize::from(n.depth))
        .max()
        .unwrap_or(0);
    (counted, leaves, groups, height)
}

fn ceil_log2(n: usize) -> usize {
    n.next_power_of_two().trailing_zeros() as usize
}

#[test]
fn flat_paint_moves_each_command_once() {
    let (counted, leaves, _, _) = flat_counts();
    assert_eq!(counted.moved, leaves, "{counted:?}");
}

#[test]
fn flat_paint_builds_one_buffer_per_painter_group() {
    let (counted, _, groups, _) = flat_counts();
    assert_eq!(counted.buffers, 1 + groups, "{counted:?}");
}

#[test]
fn flat_paint_keeps_every_text_in_place() {
    let (counted, ..) = flat_counts();
    assert_eq!(counted.heap_changed, 0, "{counted:?}");
}

#[test]
fn flat_paint_stack_stays_within_tree_depth() {
    let (counted, _, _, height) = flat_counts();
    assert!(
        counted.stack_max <= height + 1,
        "{counted:?}, chiều cao {height}"
    );
    assert!(
        counted.stack_growths <= ceil_log2(height + 1) + 1,
        "{counted:?}, chiều cao {height}"
    );
}

/// Bộ đếm `heap_changed` thấy một chuỗi hay nội dung nhóm bị chép (đột biến M18 không lọt), kể cả nhóm không có chữ; không
/// thấy bản chép của hình chữ nhật (giới hạn đã ghi ở `HeapMark`: không có vùng nhớ riêng).
#[test]
fn the_heap_mark_sees_copied_texts_and_groups_but_not_rects() {
    let area = Rect::new(Point::new(0.0, 0.0), VIEW);
    let rect = Primitive::Rect(RectPrimitive::new(area, Color::new(0.0, 0.0, 0.0, 1.0)));
    let mut content = DisplayList::new();
    content.push(rect.clone());
    let group = ClipGroup::new(ClipShape::Rect(area), content).expect("clip");
    let cases = [
        (Primitive::Text(text_command("chuỗi")), 1),
        (Primitive::Clip(group), 1),
        (Primitive::Text(text_command("")), 0),
        (rect, 0),
    ];
    for (primitive, copied) in cases {
        let mut received = HeapMark::default();
        received.add(&primitive);
        let mut copy = DisplayList::new();
        copy.push(primitive.clone());
        counts::take();
        counts::check_heap(received, &copy);
        assert_eq!(counts::take().heap_changed, copied, "chép {primitive:?}");
        let mut kept = DisplayList::new();
        kept.push(primitive);
        counts::check_heap(received, &kept);
        assert_eq!(counts::take().heap_changed, 0, "chuyển {kept:?}");
    }
}

/// Ô "a5 lỗi duyệt sau lỗi hoãn" chỉ tính nhóm lỗi đã đóng.
#[test]
fn only_a_closed_failing_group_counts_as_deferred() {
    let area = Rect::new(Point::new(0.0, 0.0), VIEW);
    let endless = Rect::new(area.origin, Size::new(f32::INFINITY, 10.0));
    let trace = |clips: &[Option<Rect>]| -> Vec<TracedCommand> {
        clips
            .iter()
            .map(|clip| {
                let text = Primitive::Text(text_command("a"));
                (0, PaintPart::Body, *clip, text)
            })
            .collect()
    };
    let count = |clips: &[Option<Rect>]| closed_failing(&trace(clips));
    assert_eq!(count(&[Some(endless)]), 0, "còn mở");
    assert_eq!(count(&[Some(area), Some(endless), Some(endless)]), 0);
    assert_eq!(count(&[Some(endless), Some(area)]), 1, "clip khác đóng");
    assert_eq!(count(&[Some(endless), None]), 1, "clip None đóng");
    assert_eq!(count(&[Some(area), None]), 0, "nhóm không lỗi");
}

/// Ô "a5 retain chạy khi có lỗi hoãn" đòi một canvas mất mục; một lượt vẽ chỉ thêm mục thì không tính dù đời canvas đổi.
#[test]
fn only_a_lost_canvas_counts_as_retired() {
    let (root, runtime, tree, theme) = label_and_canvas();
    let input = PaintInput::new(&theme, 1.0);
    let life = runtime.canvas_life();
    let (empty, lives) = (life.ids(), life.fingerprint());
    paint_frames(&root, &tree, &runtime, &input).expect("vẽ");
    let painted = life.ids();
    assert_ne!(life.fingerprint(), lives, "vẽ đổi đời canvas");
    assert!(!retired(&empty, &painted), "chỉ thêm mục");
    let gone = with_failing_label(&tree, |canvas| canvas.tag = "label");
    paint_frames(&root, &gone, &runtime, &input).expect_err("lỗi hoãn");
    assert!(retired(&painted, &life.ids()), "retain bỏ mục");
}
