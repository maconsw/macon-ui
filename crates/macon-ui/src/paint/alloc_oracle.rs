//! Oracle của U-ALLOC (`changes/U-ALLOC.md` mục 4, 5); chỉ biên dịch khi test.
//!
//! - **O1**: bản chép `paint_into` và `Painter::finish` của `main` (`48725cb`): duyệt bằng ngăn xếp giữ mọi anh em chờ, gom
//!   đoạn liền nhau cùng clip rồi dựng nhóm. Bản chép `paint_into` chạy trên **cùng** kiểu `Painter` của mã đang xét
//!   (`Painter::traced`); bản chép `finish` áp lên dãy `(clip, lệnh)` của vết, đầu ra của painter bên oracle bị bỏ. Hai bên
//!   chạy trên hai runtime riêng dựng từ cùng hạt (cache canvas nằm trong runtime).
//! - **O2**: danh sách vẽ làm phẳng một tầng (nhóm clip do painter dựng mở ra), đi song song với vết đã bỏ lệnh có clip
//!   không diện tích. Không bắt tách hay gộp nhóm cùng clip, không bắt clip ±0: chỉ O1 bắt.
//! - Mô hình ngẫu nhiên (cây tới 200 nút, tiêm clip, tag lệch, canvas chưa reconcile) so O1 và O2, kèm bảng ô phủ: mỗi luật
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
use crate::widgets::list::{ListItem, ListView};
use crate::widgets::modal::Modal;
use crate::widgets::tabs::{Tab, TabBar};
use crate::widgets::text_area::TextArea;
use crate::widgets::text_input::TextInput;
use crate::widgets::virtual_list::{RowHeight, VirtualList, VirtualRow};

// ---------------------------------------------------------------------------------------------
// O1: bản chép của `main` (48725cb `paint.rs:213-392`, `painter.rs:240-250`, `:323-344`)
// ---------------------------------------------------------------------------------------------

/// Bản chép `paint_into` của `main`; khác duy nhất: nhận `&mut Painter` để vết còn đọc được khi duyệt lỗi.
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
                | ElementKind::ScrollView => panel::paint_surface(painter, &ctx, 0.0),
                ElementKind::Modal { scrim, .. } => {
                    let content = nodes.get(i + 1).filter(|c| c.parent == Some(i));
                    modal::paint(painter, &ctx, *scrim, content)
                }
                ElementKind::Canvas { canvas: spec } => {
                    canvas::paint(painter, &ctx, spec, &env, runtime)?;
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
                ElementKind::List | ElementKind::VirtualList(_) => {
                    panel::paint_surface(painter, &ctx, 0.0)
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

/// Kết quả của một bên: danh sách (hay lỗi) và khung tab, vết (`None`: duyệt lỗi ở bên mới), lời gọi painter canvas, ảnh
/// chụp đời canvas sau lần vẽ.
struct Side {
    result: Painted,
    trace: Option<Vec<TracedCommand>>,
    calls: Vec<String>,
    lives: String,
    /// Bộ đếm của lần vẽ thật (bên mới; bên oracle: 0).
    counted: PaintCounts,
}

type Calls = Arc<Mutex<Vec<String>>>;

fn take_calls(calls: &Calls) -> Vec<String> {
    std::mem::take(&mut *calls.lock().unwrap())
}

/// Bên mới: đường thật (`paint_frames`), rồi cùng đường với `Painter::traced` để lấy vết (cache canvas đã đầy nên không
/// gọi painter thêm); hai lần phải cùng kết quả.
fn current<Msg>(
    root: &Element<Msg>,
    tree: &LayoutTree,
    rt: &UiRuntime,
    input: &PaintInput<'_>,
    calls: &Calls,
) -> Side {
    counts::take();
    let result = paint_frames(root, tree, rt, input);
    let counted = counts::take();
    let painter = Painter::traced(input.theme, input.scale_factor);
    let trace = paint_into(root, tree, rt, input, painter)
        .ok()
        .map(|(mut p, frames)| {
            let trace = p.trace.take().unwrap_or_default();
            let again = p.finish().map(|list| (list, frames));
            assert_eq!(
                format!("{again:?}"),
                format!("{result:?}"),
                "painter có vết khác painter thường"
            );
            trace
        });
    let calls = take_calls(calls);
    Side {
        result,
        trace,
        calls,
        lives: rt.canvas_life().fingerprint(),
        counted,
    }
}

/// Bên oracle: bản chép `paint_into` rồi bản chép `finish` trên vết. Trả kèm: duyệt xong không lỗi.
fn legacy<Msg>(
    root: &Element<Msg>,
    tree: &LayoutTree,
    rt: &UiRuntime,
    input: &PaintInput<'_>,
    calls: &Calls,
) -> (Side, bool) {
    let mut painter = Painter::traced(input.theme, input.scale_factor);
    let walked = legacy_paint_into(root, tree, rt, input, &mut painter);
    let trace = painter.trace.take().unwrap_or_default();
    let ok = walked.is_ok();
    let result = walked.and_then(|frames| legacy_finish(&trace).map(|list| (list, frames)));
    let calls = take_calls(calls);
    (
        Side {
            result,
            trace: Some(trace),
            calls,
            lives: rt.canvas_life().fingerprint(),
            counted: PaintCounts::default(),
        },
        ok,
    )
}

/// O1: hai bên bằng nhau từng phần tử (`==` và `Debug`, vì `Debug` in cả `depth`, `too_deep` và dấu của số không).
fn compare(ctx: &str, new: &Side, old: &Side, walked: bool) {
    assert_eq!(new.result, old.result, "{ctx}: kết quả");
    assert_eq!(
        format!("{:?}", new.result),
        format!("{:?}", old.result),
        "{ctx}: Debug"
    );
    assert_eq!(new.trace.is_some(), walked, "{ctx}: duyệt lỗi ở một bên");
    if let (Some(a), Some(b)) = (&new.trace, &old.trace) {
        assert_eq!(format!("{a:?}"), format!("{b:?}"), "{ctx}: vết");
    }
    assert_eq!(new.calls, old.calls, "{ctx}: lời gọi painter canvas");
    assert_eq!(new.lives, old.lives, "{ctx}: đời canvas sau retain");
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
    budget: usize,
    calls: Calls,
}

impl Gen {
    fn element(&mut self, depth: usize) -> Element<M> {
        self.budget = self.budget.saturating_sub(1);
        let text = TEXTS[self.rng.below(TEXTS.len())];
        let mut e = if depth < 6 && self.budget > 0 && self.rng.chance(55) {
            let n = self.rng.below(5).min(self.budget);
            let kids: Vec<Element<M>> = (0..n).map(|_| self.element(depth + 1)).collect();
            match self.rng.below(6) {
                0 => Element::panel(kids),
                1 => Element::row(kids),
                2 => Element::column(kids),
                3 => Element::stack(kids),
                4 => Element::scroll_view(kids).height(Length::Fixed(40.0)),
                _ => Element::modal(Modal::new(Element::column(kids)).scrim(self.rng.chance(50))),
            }
        } else {
            self.leaf(text)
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
        match self.rng.below(10) {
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

/// Cây của hạt `seed` (cùng hạt: cùng cây), canvas ghi lời gọi vào `calls`.
fn tree_of(seed: u64, calls: &Calls) -> Element<M> {
    let mut g = Gen {
        rng: Rng(seed),
        budget: 1 + (seed % 200) as usize,
        calls: Arc::clone(calls),
    };
    Element::column(vec![g.element(1), g.element(1)])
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

/// Ô mà một lượt vẽ (bên oracle) chạm.
fn touched(
    root: &Element<M>,
    tree: &LayoutTree,
    old: &Side,
    walked: bool,
    lives_before: &str,
    hit: &mut [bool],
) {
    let trace = old.trace.as_deref().unwrap_or_default();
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
        failing += usize::from(opens && area(&c.2) && c.2.is_some_and(|r| !finite(r)));
    }
    let deferred = walked && old.result.is_err();
    hit[6] |= deferred;
    hit[7] |= deferred && failing >= 2;
    hit[9] |= trace.last().is_some_and(|c| area(&c.2));
    hit[10] |= !walked && failing >= 1;
    hit[11] |= !walked && matches!(old.result, Err(PaintError::Clip(_)));
    hit[12] |= matches!(old.result, Err(PaintError::NotReconciled(_)));
    hit[13] |= deferred && old.lives != lives_before;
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

/// Một lượt vẽ trên cả hai bên; trả bên oracle và cờ duyệt xong.
fn pass(
    ctx: &str,
    roots: (&Element<M>, &Element<M>),
    tree: &LayoutTree,
    runtimes: (&UiRuntime, &UiRuntime),
    input: &PaintInput<'_>,
    calls: (&Calls, &Calls),
    hit: &mut [bool],
) -> Side {
    let before = runtimes.1.canvas_life().fingerprint();
    let new = current(roots.0, tree, runtimes.0, input, calls.0);
    let (old, walked) = legacy(roots.1, tree, runtimes.1, input, calls.1);
    compare(ctx, &new, &old, walked);
    let height = 1 + tree
        .nodes()
        .iter()
        .map(|n| usize::from(n.depth))
        .max()
        .unwrap_or(0);
    let c = new.counted;
    assert!(
        c.stack_max <= height + 1,
        "{ctx}: {c:?}, chiều cao {height}"
    );
    assert!(
        c.stack_growths <= ceil_log2(height + 1) + 1,
        "{ctx}: {c:?}, chiều cao {height}"
    );
    if let (Ok((list, _)), Some(trace)) = (&new.result, &new.trace) {
        let (leaves, groups) = flatten(list, trace).unwrap_or_else(|e| panic!("{ctx}: O2: {e}"));
        assert_eq!(
            (c.moved, c.buffers, c.heap_changed),
            (leaves, 1 + groups, 0),
            "{ctx}: {c:?}"
        );
    }
    touched(roots.1, tree, &old, walked, &before, hit);
    old
}

/// Một hạt: hai lượt (layout thật, rồi layout tiêm lỗi), mỗi lượt so O1, O2 và bộ đếm.
fn run_seed(seed: u64, hit: &mut [bool]) {
    let calls = (Calls::default(), Calls::default());
    let roots = (tree_of(seed, &calls.0), tree_of(seed, &calls.1));
    let runtimes = (runtime_of(&roots.0, seed), runtime_of(&roots.1, seed));
    let mut rng = Rng(seed.wrapping_mul(31) ^ 0xC0DE);
    let theme = if rng.chance(50) {
        Theme::light()
    } else {
        Theme::dark()
    };
    let scale = [1.0, 1.25, 2.0][rng.below(3)];
    let tree = layout(
        &roots.0,
        &LayoutInput::new(VIEW, scale, &theme),
        &mut FixedAdvanceMeasure::new(0.5),
        &runtimes.0,
    )
    .expect("layout");
    let focus = (!rng.chance(20)).then(|| tree.nodes()[rng.below(tree.len())].id.clone());
    let input = PaintInput::new(&theme, scale)
        .with_focused(focus.as_ref())
        .with_window_focused(rng.chance(85));
    let refs = (&runtimes.0, &runtimes.1);
    let both = (&roots.0, &roots.1);
    pass(
        &format!("hạt {seed} lượt 1"),
        both,
        &tree,
        refs,
        &input,
        (&calls.0, &calls.1),
        hit,
    );
    let injected = inject(&tree, &mut rng);
    pass(
        &format!("hạt {seed} lượt 2"),
        both,
        &injected,
        refs,
        &input,
        (&calls.0, &calls.1),
        hit,
    );
}

const SEEDS: u64 = 600;

/// O1 và O2 trên mọi hạt; mọi ô phủ được chạm.
#[test]
fn random_trees_paint_like_the_legacy_copy() {
    let mut hit = [false; CELLS.len()];
    for seed in 0..SEEDS {
        run_seed(seed, &mut hit);
    }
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

/// Cột [nhãn, canvas], đã reconcile và layout.
fn label_and_canvas() -> (Element<M>, UiRuntime, LayoutTree, Theme) {
    let root = Element::column(vec![
        Element::label("chữ"),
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

/// Nhãn (nút 1) mang clip rộng vô hạn: nhóm của nó lỗi khi dựng (lỗi hoãn).
fn with_failing_label(tree: &LayoutTree, canvas: impl Fn(&mut LayoutNode)) -> LayoutTree {
    let mut nodes = tree.nodes().to_vec();
    nodes[1].clip = Some(Rect::new(
        Point::new(0.0, 0.0),
        Size::new(f32::INFINITY, 10.0),
    ));
    canvas(&mut nodes[2]);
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
