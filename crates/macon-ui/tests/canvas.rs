//! Test của `Canvas` (U-CANVAS): painter nhận đúng đầu vào, kết quả nằm trong `ClipGroup`, bảng kích hoạt K1–K7 của
//! ADR 0017 QĐ-6.1 (painter không chạy mỗi khung), T-C1..T-C3 trên `Harness`, golden và bench 12k primitive.
//! Thuần CPU: không font, không GPU. Chữ trong golden đo giả 0,5 em/ký tự (`FixedAdvanceMeasure`).
//!
//! Phần sự kiện chạy qua `dispatch` thật của U6 (`UiApp` trên `Harness`/`FakeHost`): Tab tới canvas giữ mọi phím,
//! phím/`Text`/IME chỉ khi có focus, toạ độ cục bộ và capture khi kéo ra ngoài, `CaptureLost` khi mất focus cửa sổ
//! hay canvas bị gỡ, `Resized` một lần mỗi lần đổi, vùng IME tuyệt đối không báo lại khi không đổi. Hàm đổi sự kiện
//! (`translate`, `window_focus_events`...) còn có test đơn vị trong `src/widgets/canvas.rs`.
//!
//! Golden ở `tests/golden/canvas/`; ghi lại bằng `MACON_UI_UPDATE_GOLDEN=1`.
//!
//! Bench: `cargo test -p macon-ui --release --test canvas -- --ignored --nocapture`.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use macon_ui::app::{UiApp, UiCx, UiHost};
use macon_ui::components::{Element, KeyCapture, TextRole};
use macon_ui::engine::display_list::{
    ClipGroup, ClipShape, DisplayList, MAX_CLIP_DEPTH, Primitive, RectPrimitive, SegmentKey,
    TextPrimitive,
};
use macon_ui::engine::geometry::{Color, Point, Rect, Size};
use macon_ui::engine::input::{
    ButtonState, CursorIcon, Key, Modifiers, NamedKey, PointerButton, ScrollDelta,
};
use macon_ui::engine::platform::{PlatformEvent, RedrawMode};
use macon_ui::engine::scheduler::{Proxy, TimerId};
use macon_ui::engine::text::TextStyle;
use macon_ui::id::WidgetId;
use macon_ui::layouts::{FixedAdvanceMeasure, Insets, LayoutInput, LayoutTree, Length, layout};
use macon_ui::paint::{PaintError, PaintInput, paint};
use macon_ui::runtime::{EventFlow, KeyPress, Ui, UiRuntime};
use macon_ui::styles::audit_text_contrast;
use macon_ui::testing::{FakeHost, Harness, assert_golden, audit_text_sizes, dump_display_list};
use macon_ui::themes::Theme;
use macon_ui::widgets::canvas::{Canvas, CanvasEvent, CanvasPaint};

type El = Element<()>;

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::new(Point::new(x, y), Size::new(w, h))
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

// ---------------------------------------------------------------------------------------------
// Hạ tầng
// ---------------------------------------------------------------------------------------------

/// Những gì painter thấy ở lần gọi gần nhất.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Seen {
    rect: Rect,
    scale_factor: f32,
    focused: bool,
    hovered: bool,
    window_focused: bool,
    primary: Color,
}

/// Painter đếm số lần gọi và ghi lại đầu vào; kết quả là một hình chữ nhật phủ `rect`.
#[derive(Clone, Default)]
struct Probe {
    calls: Arc<AtomicUsize>,
    seen: Arc<Mutex<Option<Seen>>>,
}

impl Probe {
    fn canvas(&self) -> Canvas<()> {
        let calls = Arc::clone(&self.calls);
        let seen = Arc::clone(&self.seen);
        Canvas::new(move |p: &CanvasPaint<'_>| {
            calls.fetch_add(1, Ordering::SeqCst);
            *seen.lock().unwrap() = Some(Seen {
                rect: p.rect,
                scale_factor: p.scale_factor,
                focused: p.focused,
                hovered: p.hovered,
                window_focused: p.window_focused,
                primary: p.theme.colors.primary,
            });
            let mut list = DisplayList::new();
            list.push_rect(RectPrimitive::new(p.rect, p.theme.colors.primary));
            list
        })
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    fn seen(&self) -> Seen {
        self.seen.lock().unwrap().expect("painter chưa được gọi")
    }
}

/// Cột có padding `pad` chứa một canvas 40×20 (đặt tại `(pad, pad)` của cửa sổ).
fn root(probe: &Probe, key: u64, pad: f32) -> El {
    El::column(vec![
        El::canvas(probe.canvas().paint_key(key))
            .width(Length::Fixed(40.0))
            .height(Length::Fixed(20.0)),
    ])
    .padding(Insets::all(pad))
}

fn canvas_id() -> WidgetId {
    WidgetId::root().positional_child(0)
}

/// Một cảnh: cây, layout thật của U3 (đo giả 0,5 em/ký tự), runtime sống qua các lần vẽ.
struct Scene {
    root: El,
    tree: LayoutTree,
    runtime: UiRuntime,
    theme: Theme,
    scale: f32,
    /// Thế hệ chữ đưa vào `PaintInput` (K6): giá trị không trong suốt, chỉ so bằng/khác.
    text_generation: u64,
    viewport: Size,
}

impl Scene {
    fn new(root: El, viewport: (f32, f32)) -> Self {
        Self::with(root, viewport, 1.0, Theme::light())
    }

    fn with(root: El, viewport: (f32, f32), scale: f32, theme: Theme) -> Self {
        let mut scene = Self {
            tree: LayoutTree::default(),
            root,
            runtime: UiRuntime::new(),
            theme,
            scale,
            text_generation: 0,
            viewport: Size::new(viewport.0, viewport.1),
        };
        scene.set_root_keep(None);
        scene
    }

    /// Thay cây (reconcile trên runtime cũ rồi layout lại), như một lần `view` mới.
    fn set_root(&mut self, root: El) {
        self.set_root_keep(Some(root));
    }

    fn set_root_keep(&mut self, root: Option<El>) {
        if let Some(root) = root {
            self.root = root;
        }
        self.runtime.reconcile(&self.root).expect("reconcile");
        self.relayout();
    }

    fn relayout(&mut self) {
        self.tree = layout(
            &self.root,
            &LayoutInput::new(self.viewport, self.scale, &self.theme),
            &mut FixedAdvanceMeasure::new(0.5),
            &self.runtime,
        )
        .expect("layout");
    }

    fn paint_with(
        &self,
        focused: Option<&WidgetId>,
        window_focused: bool,
    ) -> Result<DisplayList, PaintError> {
        let input = PaintInput::new(&self.theme, self.scale)
            .with_focused(focused)
            .with_window_focused(window_focused)
            .with_text_generation(self.text_generation);
        paint(&self.root, &self.tree, &self.runtime, &input)
    }

    fn paint(&self) -> DisplayList {
        self.paint_with(None, true).expect("paint")
    }

    fn rect_of(&self, id: &WidgetId) -> Rect {
        self.tree.get(id).expect("có trong layout").rect
    }
}

/// Các nhóm clip cấp trên cùng.
fn clips(list: &DisplayList) -> Vec<&ClipGroup> {
    list.iter()
        .filter_map(|p| match p {
            Primitive::Clip(group) => Some(group),
            _ => None,
        })
        .collect()
}

fn clip_rect(group: &ClipGroup) -> Rect {
    let ClipShape::Rect(r) = *group.shape() else {
        panic!("hình clip lạ");
    };
    r
}

/// Kể cả hình trong segment của canvas.
fn rect_prims(list: &DisplayList) -> Vec<RectPrimitive> {
    list.iter_flat()
        .filter_map(|p| match p {
            Primitive::Rect(r) => Some(r.clone()),
            _ => None,
        })
        .collect()
}

/// Khoá và danh sách lệnh của mỗi canvas trong khung: segment duy nhất trong nhóm clip của nó.
fn shared_lists(list: &DisplayList) -> Vec<(SegmentKey, Arc<DisplayList>)> {
    clips(list)
        .into_iter()
        .filter_map(|group| match group.content().iter().next() {
            Some(Primitive::Segment(segment)) => {
                Some((segment.key(), Arc::clone(segment.content())))
            }
            _ => None,
        })
        .collect()
}

fn clip_depth(list: &DisplayList) -> usize {
    list.iter_flat()
        .map(|p| match p {
            Primitive::Clip(group) => 1 + clip_depth(group.content()),
            _ => 0,
        })
        .max()
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------------------------
// Vẽ
// ---------------------------------------------------------------------------------------------

#[test]
fn painter_receives_the_absolute_rect_scale_and_theme() {
    let probe = Probe::default();
    let scene = Scene::new(root(&probe, 0, 10.0), (200.0, 100.0));
    scene.paint();
    assert_eq!(probe.calls(), 1);
    let seen = probe.seen();
    assert_eq!(seen.rect, scene.rect_of(&canvas_id()));
    assert_eq!(seen.rect, rect(10.0, 10.0, 40.0, 20.0), "toạ độ tuyệt đối");
    assert_eq!(seen.scale_factor, 1.0);
    assert_eq!(seen.primary, Theme::light().colors.primary);
    assert!(!seen.focused && !seen.hovered && seen.window_focused);
}

#[test]
fn painter_rect_is_snapped_to_physical_pixels() {
    let probe = Probe::default();
    let scene = Scene::with(root(&probe, 0, 10.3), (200.0, 100.0), 1.5, Theme::light());
    scene.paint();
    let seen = probe.seen();
    assert_eq!(seen.scale_factor, 1.5);
    assert_eq!(seen.rect, scene.rect_of(&canvas_id()));
    for v in [
        seen.rect.origin.x,
        seen.rect.origin.y,
        seen.rect.size.width,
        seen.rect.size.height,
    ] {
        let px = v * 1.5;
        assert!(
            (px - px.round()).abs() < 1e-3,
            "{v} dp không nằm trên pixel"
        );
    }
}

#[test]
fn painter_sees_focus_hover_and_window_focus() {
    let probe = Probe::default();
    let mut scene = Scene::new(root(&probe, 0, 10.0), (200.0, 100.0));
    scene.runtime.state_mut(&canvas_id()).unwrap().hovered = true;
    let id = canvas_id();
    scene.paint_with(Some(&id), false).expect("paint");
    let seen = probe.seen();
    assert!(seen.focused && seen.hovered && !seen.window_focused);
}

#[test]
fn result_is_wrapped_in_a_clip_group_of_the_canvas_rect() {
    let probe = Probe::default();
    let scene = Scene::new(root(&probe, 0, 10.0), (200.0, 100.0));
    let list = scene.paint();
    let groups = clips(&list);
    assert_eq!(groups.len(), 1, "đúng một nhóm clip: {list:?}");
    assert_eq!(clip_rect(groups[0]), scene.rect_of(&canvas_id()));
    let inner = rect_prims(groups[0].content());
    assert_eq!(inner.len(), 1, "nội dung của painter");
    assert_eq!(inner[0].rect, rect(10.0, 10.0, 40.0, 20.0));
}

/// Địa chỉ vùng nhớ của các chữ trong khung: lệnh bị chép thì chữ nằm ở địa chỉ khác (khung kia còn sống).
fn text_addresses(list: &DisplayList) -> Vec<usize> {
    list.iter_flat()
        .flat_map(|p| match p {
            Primitive::Text(t) => vec![t.text.as_ptr().addr()],
            Primitive::Clip(group) => text_addresses(group.content()),
            _ => Vec::new(),
        })
        .collect()
}

/// Lệnh painter trả ra tới danh sách vẽ mà không bị chép: ở khung painter chạy, và ở khung dùng lại bộ nhớ đệm.
#[test]
fn the_painted_commands_are_never_copied() {
    let made = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&made);
    let canvas = Canvas::new(move |p: &CanvasPaint<'_>| {
        let mut list = DisplayList::new();
        list.push_text(TextPrimitive::new(
            p.rect.origin,
            "chữ của canvas",
            Color::BLACK,
            TextStyle::new(14.0),
        ));
        log.lock().unwrap().push(text_addresses(&list));
        list
    });
    let scene = Scene::new(El::canvas(canvas), (200.0, 100.0));
    let (miss, hit) = (scene.paint(), scene.paint());
    let made = made.lock().unwrap();
    assert_eq!(made.len(), 1, "khung sau dùng lại bộ nhớ đệm");
    assert_eq!(made[0].len(), 1);
    assert_eq!(text_addresses(&miss), made[0], "khung painter chạy");
    assert_eq!(text_addresses(&hit), made[0], "khung dùng lại");
}

/// Các công cụ của `testing` thấy lệnh của canvas như thể chúng nằm thẳng trong nhóm clip.
#[test]
fn the_audits_and_the_dump_see_what_the_painter_drew() {
    let canvas = Canvas::new(|p: &CanvasPaint<'_>| {
        let mut list = DisplayList::new();
        let style = TextStyle::new(5.0);
        let color = p.theme.colors.background;
        list.push_text(TextPrimitive::new(p.rect.origin, "mờ", color, style));
        list
    });
    let scene = Scene::new(El::canvas(canvas), (200.0, 100.0));
    let list = scene.paint();
    assert_eq!(audit_text_sizes(&list, 11.0).len(), 1);
    let clear = scene.theme.colors.background;
    assert_eq!(audit_text_contrast(&list, clear).len(), 1);
    let dump = dump_display_list(&list);
    assert!(dump.contains("\n  text 0.00,0.00 \"mờ\""), "{dump}");
    assert!(!dump.contains("other"), "{dump}");
}

/// Khoá segment khác nhau giữa các canvas và giữ nguyên qua các khung, kể cả khi painter chạy lại: engine ghép theo khoá, và
/// khoá trùng làm mọi khung bị tính là đổi toàn bộ.
#[test]
fn every_canvas_has_its_own_stable_segment_key() {
    let (a, b) = (Probe::default(), Probe::default());
    let root = |key| {
        El::column(vec![
            El::canvas(a.canvas().paint_key(key)),
            El::canvas(b.canvas()),
        ])
    };
    let mut scene = Scene::new(root(0), (200.0, 100.0));
    let first = shared_lists(&scene.paint());
    assert_eq!(first.len(), 2);
    assert_ne!(first[0].0, first[1].0);
    scene.root = root(1);
    let second = shared_lists(&scene.paint());
    assert_eq!((a.calls(), b.calls()), (2, 1));
    assert_eq!([second[0].0, second[1].0], [first[0].0, first[1].0]);
    assert!(!Arc::ptr_eq(&second[0].1, &first[0].1), "painter chạy lại");
    assert!(Arc::ptr_eq(&second[1].1, &first[1].1), "không đổi");
}

#[test]
fn clip_group_is_cut_by_the_ancestor_clip_while_painter_gets_the_full_rect() {
    let probe = Probe::default();
    // Gốc luôn được cấp cả cửa sổ, nên vùng cuộn 30×30 nằm trong một cột.
    let root = El::column(vec![
        El::scroll_view(vec![
            El::canvas(probe.canvas())
                .width(Length::Fixed(100.0))
                .height(Length::Fixed(100.0)),
        ])
        .width(Length::Fixed(30.0))
        .height(Length::Fixed(30.0)),
    ]);
    let scene = Scene::new(root, (200.0, 100.0));
    let list = scene.paint();
    assert_eq!(probe.seen().rect, rect(0.0, 0.0, 100.0, 100.0));
    let groups = clips(&list);
    let canvas_group = groups
        .iter()
        .find(|g| !rect_prims(g.content()).is_empty())
        .expect("nhóm của canvas");
    assert_eq!(clip_rect(canvas_group), rect(0.0, 0.0, 30.0, 30.0));
}

#[test]
fn empty_rect_does_not_call_the_painter() {
    let probe = Probe::default();
    let root = El::column(vec![
        El::canvas(probe.canvas())
            .width(Length::Fixed(0.0))
            .height(Length::Fixed(20.0)),
    ]);
    let scene = Scene::new(root, (200.0, 100.0));
    let list = scene.paint();
    assert_eq!(probe.calls(), 0);
    assert!(clips(&list).is_empty());
}

#[test]
fn canvas_clipped_away_entirely_does_not_call_the_painter() {
    let probe = Probe::default();
    let root = El::column(vec![
        El::scroll_view(vec![
            El::panel(vec![])
                .width(Length::Fixed(30.0))
                .height(Length::Fixed(50.0)),
            El::canvas(probe.canvas())
                .width(Length::Fixed(30.0))
                .height(Length::Fixed(10.0)),
        ])
        .width(Length::Fixed(30.0))
        .height(Length::Fixed(30.0)),
    ]);
    let scene = Scene::new(root, (200.0, 100.0));
    scene.paint();
    assert_eq!(probe.calls(), 0);
}

#[test]
fn default_layout_fills_the_available_space() {
    let probe = Probe::default();
    let element = El::canvas(probe.canvas());
    assert_eq!(element.tag(), "canvas");
    assert_eq!(element.layout_props().width, Length::Fill(1.0));
    assert_eq!(element.layout_props().height, Length::Fill(1.0));
    let scene = Scene::new(element, (200.0, 100.0));
    scene.paint();
    assert_eq!(probe.seen().rect, rect(0.0, 0.0, 200.0, 100.0));
}

fn nested(depth: usize, area: Rect) -> DisplayList {
    let mut list = DisplayList::new();
    list.push_rect(RectPrimitive::new(area, Color::new(0.0, 0.0, 0.0, 1.0)));
    for _ in 0..depth {
        let group = ClipGroup::new(ClipShape::Rect(area), list).expect("clip");
        list = DisplayList::new();
        list.push_clip(group);
    }
    list
}

#[test]
fn clip_groups_inside_the_painter_result_are_kept_and_too_deep_ones_are_an_error() {
    let ok = Scene::new(
        El::canvas(Canvas::new(|p| nested(MAX_CLIP_DEPTH - 1, p.rect))),
        (50.0, 50.0),
    );
    let list = ok.paint();
    assert_eq!(
        clip_depth(&list),
        MAX_CLIP_DEPTH,
        "độ sâu cộng thêm 1 của nhóm canvas"
    );

    let too_deep = Scene::new(
        El::canvas(Canvas::new(|p| nested(MAX_CLIP_DEPTH, p.rect))),
        (50.0, 50.0),
    );
    assert!(matches!(
        too_deep.paint_with(None, true),
        Err(PaintError::Clip(_))
    ));
}

/// Hợp đồng "painter không chạy mỗi khung" cần đời do `reconcile` cấp: `paint` trên runtime chưa reconcile cây này
/// từ chối (không panic) và không gọi painter, thay vì chạy painter ở mỗi lần vẽ.
#[test]
fn paint_on_an_unreconciled_runtime_is_an_error_and_never_calls_the_painter() {
    let probe = Probe::default();
    let scene = Scene::new(root(&probe, 0, 10.0), (200.0, 100.0));
    let unreconciled = UiRuntime::new();
    let input = PaintInput::new(&scene.theme, scene.scale);
    for _ in 0..3 {
        assert_eq!(
            paint(&scene.root, &scene.tree, &unreconciled, &input),
            Err(PaintError::NotReconciled(canvas_id()))
        );
    }
    assert_eq!(probe.calls(), 0, "painter không chạy khi chưa reconcile");
    // Runtime đã reconcile: vẽ được, và dùng lại bộ nhớ đệm.
    scene.paint();
    scene.paint();
    assert_eq!(probe.calls(), 1);
}

#[test]
fn a_focused_canvas_gets_the_focus_ring_after_its_content() {
    let probe = Probe::default();
    let scene = Scene::new(root(&probe, 0, 10.0), (200.0, 100.0));
    let id = canvas_id();
    let list = scene.paint_with(Some(&id), true).expect("paint");
    let last = rect_prims(&list)
        .pop()
        .expect("vòng focus là rect cuối cấp trên cùng");
    assert_eq!(last.fill.a, 0.0, "vòng focus không có nền");
    assert!(last.rect.size.width > 40.0, "nới ra ngoài canvas: {last:?}");
}

// ---------------------------------------------------------------------------------------------
// Golden
// ---------------------------------------------------------------------------------------------

/// Lưới 4×3 ô: nền xen kẽ và một chữ cái mỗi ô, theo toạ độ tuyệt đối.
fn grid_painter(p: &CanvasPaint<'_>) -> DisplayList {
    let (cols, rows) = (4u8, 3u8);
    let cell_w = p.rect.size.width / f32::from(cols);
    let cell_h = p.rect.size.height / f32::from(rows);
    let style = p.theme.typography.style_for(TextRole::Mono);
    let mut list = DisplayList::new();
    for row in 0..rows {
        for col in 0..cols {
            let origin = Point::new(
                p.rect.origin.x + f32::from(col) * cell_w,
                p.rect.origin.y + f32::from(row) * cell_h,
            );
            let fill = if (row + col) % 2 == 0 {
                p.theme.colors.surface_variant
            } else {
                p.theme.colors.surface
            };
            list.push_rect(RectPrimitive::new(
                Rect::new(origin, Size::new(cell_w, cell_h)),
                fill,
            ));
            let letter = char::from(b'A' + row * cols + col);
            list.push_text(TextPrimitive::new(
                Point::new(origin.x + 2.0, origin.y + 1.0),
                letter.to_string(),
                p.theme.colors.on_surface,
                style,
            ));
        }
    }
    list
}

#[test]
fn golden_grid_4x3() {
    let root = El::column(vec![
        El::canvas(Canvas::new(grid_painter))
            .width(Length::Fixed(40.0))
            .height(Length::Fixed(30.0)),
    ])
    .padding(Insets::all(10.0));
    let scene = Scene::new(root, (100.0, 60.0));
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/canvas/grid_4x3.txt");
    assert_golden(path, &dump_display_list(&scene.paint()));
}

// ---------------------------------------------------------------------------------------------
// Bảng kích hoạt K1–K7 (T-C4): mỗi hàng làm painter chạy đúng một lần nữa
// ---------------------------------------------------------------------------------------------

/// Cảnh đã vẽ một lần (painter đã chạy 1 lần).
fn warmed() -> (Probe, Scene) {
    let probe = Probe::default();
    let scene = Scene::new(root(&probe, 0, 10.0), (200.0, 100.0));
    scene.paint();
    assert_eq!(probe.calls(), 1);
    (probe, scene)
}

#[test]
fn unchanged_inputs_never_call_the_painter_again_and_reuse_the_same_output() {
    let (probe, scene) = warmed();
    let first = scene.paint();
    for _ in 0..10 {
        assert_eq!(scene.paint(), first, "dùng lại nguyên, bằng đường tính mới");
    }
    assert_eq!(probe.calls(), 1);
    // Đường toàn bộ (K8): runtime mới không có bộ nhớ đệm cho cùng kết quả.
    let fresh = Scene::new(root(&Probe::default(), 0, 10.0), (200.0, 100.0));
    assert_eq!(fresh.paint(), first);
}

#[test]
fn k1_canvas_that_reappears_after_being_removed_runs_the_painter_again() {
    let (probe, mut scene) = warmed();
    scene.set_root(El::column(vec![El::label("không còn canvas")]));
    scene.paint();
    scene.set_root(root(&probe, 0, 10.0));
    scene.paint();
    assert_eq!(probe.calls(), 2);
}

#[test]
fn k1_canvas_reset_by_a_kind_change_at_the_same_id_runs_the_painter_again() {
    let (probe, mut scene) = warmed();
    // Cùng id (`root/0`) nhưng là nhãn, rồi trở lại canvas: reset (quy tắc 5).
    scene.set_root(El::column(vec![El::label("x")]).padding(Insets::all(10.0)));
    scene.paint();
    scene.set_root(root(&probe, 0, 10.0));
    scene.paint();
    assert_eq!(probe.calls(), 2);
}

#[test]
fn k1_canvas_under_an_ancestor_that_changes_kind_runs_the_painter_again() {
    let (probe, mut scene) = warmed();
    let before = scene.rect_of(&canvas_id());
    // Cha đổi từ cột sang panel, cùng padding nên canvas giữ id, loại, hình học và `paint_key`: state của nó
    // vẫn bị đặt lại (cha đổi loại), nên bộ nhớ đệm cũ không được dùng.
    scene.set_root(
        El::panel(vec![
            El::canvas(probe.canvas().paint_key(0))
                .width(Length::Fixed(40.0))
                .height(Length::Fixed(20.0)),
        ])
        .padding(Insets::all(10.0)),
    );
    assert_eq!(
        scene.rect_of(&canvas_id()),
        before,
        "tiền đề: cùng hình học"
    );
    scene.paint();
    assert_eq!(probe.calls(), 2);
}

/// Canvas 40×20 tô một màu, dưới một cột (hoặc panel) padding 10: đổi `panel` giữ id, loại, hình học và `paint_key`.
fn solid(color: Color, panel: bool) -> El {
    let child = El::canvas(Canvas::new(move |p: &CanvasPaint<'_>| {
        let mut list = DisplayList::new();
        list.push_rect(RectPrimitive::new(p.rect, color));
        list
    }))
    .width(Length::Fixed(40.0))
    .height(Length::Fixed(20.0));
    let root = if panel {
        El::panel(vec![child])
    } else {
        El::column(vec![child])
    };
    root.padding(Insets::all(10.0))
}

/// L6: mỗi bản runtime sở hữu bộ nhớ canvas của nó. Bản clone B đặt lại canvas (cha đổi loại) và vẽ bằng painter
/// khác với cùng khoá; A vẽ lại vẫn ra danh sách của A, không phải của B (Codex canvas-r2).
#[test]
fn a_cloned_runtime_keeps_its_own_canvas_cache() {
    let red = Color::new(1.0, 0.0, 0.0, 1.0);
    let blue = Color::new(0.0, 0.0, 1.0, 1.0);
    let a = Scene::new(solid(red, false), (200.0, 100.0));
    let a_list = a.paint();
    let mut b = Scene {
        root: a.root.clone(),
        tree: LayoutTree::default(),
        runtime: a.runtime.clone(),
        theme: a.theme,
        scale: a.scale,
        text_generation: a.text_generation,
        viewport: a.viewport,
    };
    b.set_root(solid(blue, true));
    assert_eq!(
        b.rect_of(&canvas_id()),
        a.rect_of(&canvas_id()),
        "tiền đề: cùng hình học"
    );
    let b_list = b.paint();
    assert_ne!(b_list, a_list, "tiền đề: hai painter vẽ khác nhau");
    assert_eq!(a.paint(), a_list, "A không lấy danh sách vẽ của B");
    assert_eq!(b.paint(), b_list);
    assert_eq!(a.paint(), a_list, "xen kẽ A, B, A");
    // Đường toàn bộ (K8).
    assert_eq!(
        Scene::new(solid(red, false), (200.0, 100.0)).paint(),
        a_list
    );
    assert_eq!(
        Scene::new(solid(blue, true), (200.0, 100.0)).paint(),
        b_list
    );
}

#[test]
fn k2_a_different_paint_key_runs_the_painter_again() {
    let (probe, mut scene) = warmed();
    scene.set_root(root(&probe, 1, 10.0));
    scene.paint();
    assert_eq!(probe.calls(), 2);
    scene.paint();
    assert_eq!(probe.calls(), 2, "khoá mới đã được giữ");
}

#[test]
fn k3_a_different_rect_runs_the_painter_again() {
    let (probe, mut scene) = warmed();
    scene.set_root(root(&probe, 0, 20.0));
    scene.paint();
    assert_eq!(probe.calls(), 2);
    assert_eq!(probe.seen().rect, rect(20.0, 20.0, 40.0, 20.0));
}

#[test]
fn k4_a_different_scale_runs_the_painter_again() {
    let (probe, mut scene) = warmed();
    scene.scale = 2.0;
    scene.relayout();
    scene.paint();
    assert_eq!(probe.calls(), 2);
    assert_eq!(probe.seen().scale_factor, 2.0);
}

#[test]
fn k5_a_different_theme_runs_the_painter_again() {
    let (probe, mut scene) = warmed();
    scene.theme = Theme::dark();
    scene.paint();
    assert_eq!(probe.calls(), 2);
    assert_eq!(probe.seen().primary, Theme::dark().colors.primary);
}

/// K6: thế hệ chữ khác ⇒ painter chạy lại; cùng giá trị ⇒ không. Giá trị không trong suốt: nhỏ hơn cũng là "khác", và
/// quay lại giá trị cũ (đã bị khoá mới thay) cũng chạy lại (bộ nhớ đệm chỉ giữ lần chạy gần nhất).
#[test]
fn k6_a_different_text_generation_runs_the_painter_again() {
    let (probe, mut scene) = warmed();
    scene.text_generation = 1;
    scene.paint();
    assert_eq!(probe.calls(), 2);
    scene.paint();
    assert_eq!(probe.calls(), 2, "thế hệ mới đã được giữ");
    scene.text_generation = 0;
    scene.paint();
    assert_eq!(
        probe.calls(),
        3,
        "khác lần chạy gần nhất, dù là giá trị đã thấy"
    );
    scene.text_generation = u64::MAX;
    scene.paint();
    assert_eq!(probe.calls(), 4);
}

/// K6 không làm đổi các hàng khác: cùng thế hệ, mọi thứ khác không đổi ⇒ không chạy.
#[test]
fn an_unchanged_text_generation_never_runs_the_painter() {
    let probe = Probe::default();
    let mut scene = Scene::new(root(&probe, 0, 10.0), (200.0, 100.0));
    scene.text_generation = 41;
    scene.paint();
    for _ in 0..5 {
        scene.paint();
    }
    assert_eq!(probe.calls(), 1);
}

/// Mô hình tham chiếu ngẫu nhiên của bảng kích hoạt (K2–K6): mỗi bước đổi một vài đầu vào rồi vẽ; painter phải chạy
/// đúng khi bộ đầu vào khác bộ của lần chạy gần nhất, và không chạy khi bằng. Tính K6 vào bộ đó: bỏ thế hệ chữ khỏi
/// khoá thì mô hình đỏ (đột biến, xem `changes/U-TEXTGEN.md`).
#[test]
fn random_input_changes_call_the_painter_exactly_when_the_input_tuple_changes() {
    /// splitmix64: không cần crate ngoài, xác định theo hạt.
    fn next(state: &mut u64) -> u64 {
        *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = *state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    type Inputs = (u64, u32, u32, bool, u64);
    let generations = [0, 1, 2, 7, u64::MAX];
    let mut text_changes = 0;
    for seed in 1..=8u64 {
        let mut rng = seed;
        let probe = Probe::default();
        let mut scene = Scene::new(root(&probe, 0, 10.0), (200.0, 100.0));
        // (paint_key, pad, scale, dark, text_generation) của lần painter chạy gần nhất.
        let mut inputs: Inputs = (0, 10, 1, false, 0);
        let mut last_run: Option<Inputs> = None;
        let mut expected = 0;
        for step in 0..300 {
            let before = inputs;
            // Đổi 0 tới 2 đầu vào.
            for _ in 0..next(&mut rng) % 3 {
                match next(&mut rng) % 5 {
                    0 => inputs.0 = next(&mut rng) % 3,
                    1 => inputs.1 = 10 + 10 * (next(&mut rng) % 2) as u32,
                    2 => inputs.2 = 1 + (next(&mut rng) % 2) as u32,
                    3 => inputs.3 = !inputs.3,
                    _ => {
                        inputs.4 =
                            generations[(next(&mut rng) % generations.len() as u64) as usize];
                    }
                }
            }
            if inputs.4 != before.4 {
                text_changes += 1;
            }
            scene.set_root(root(&probe, inputs.0, inputs.1 as f32));
            scene.scale = inputs.2 as f32;
            scene.theme = if inputs.3 {
                Theme::dark()
            } else {
                Theme::light()
            };
            scene.text_generation = inputs.4;
            scene.relayout();
            scene.paint();
            if last_run != Some(inputs) {
                expected += 1;
                last_run = Some(inputs);
            }
            assert_eq!(
                probe.calls(),
                expected,
                "hạt {seed} bước {step}: đầu vào {before:?} -> {inputs:?}"
            );
        }
    }
    assert!(
        text_changes > 100,
        "mô hình phải thật sự đổi thế hệ chữ: {text_changes}"
    );
}

#[test]
fn k7_focus_hover_and_press_each_run_the_painter_again() {
    let (probe, mut scene) = warmed();
    let id = canvas_id();

    scene.paint_with(Some(&id), true).expect("paint");
    assert_eq!(probe.calls(), 2, "focused");
    scene.paint_with(Some(&id), true).expect("paint");
    assert_eq!(probe.calls(), 2, "cùng focus thì dùng lại");

    scene.runtime.state_mut(&id).unwrap().hovered = true;
    scene.paint_with(Some(&id), true).expect("paint");
    assert_eq!(probe.calls(), 3, "hovered");
    assert!(probe.seen().hovered);

    scene.runtime.state_mut(&id).unwrap().pressed = true;
    scene.paint_with(Some(&id), true).expect("paint");
    assert_eq!(probe.calls(), 4, "pressed");
}

#[test]
fn a_change_of_window_focus_runs_the_painter_again_because_the_painter_reads_it() {
    let (probe, scene) = warmed();
    scene.paint_with(None, false).expect("paint");
    assert_eq!(probe.calls(), 2);
    assert!(!probe.seen().window_focused);
}

#[test]
fn a_new_painter_closure_with_the_same_paint_key_does_not_run() {
    let (probe, mut scene) = warmed();
    // `view` dựng closure mới mỗi lần; khác địa chỉ nhưng cùng khoá thì không vẽ lại (QĐ-6.1: Callback mới
    // không kích hoạt).
    let other = Probe::default();
    scene.set_root(root(&other, 0, 10.0));
    scene.paint();
    assert_eq!((probe.calls(), other.calls()), (1, 0));
}

#[test]
fn canvases_have_independent_caches() {
    let (a, b) = (Probe::default(), Probe::default());
    let build = |ka: u64, kb: u64| {
        El::column(vec![
            El::canvas(a.canvas().paint_key(ka))
                .with_key("a")
                .width(Length::Fixed(40.0))
                .height(Length::Fixed(20.0)),
            El::canvas(b.canvas().paint_key(kb))
                .with_key("b")
                .width(Length::Fixed(40.0))
                .height(Length::Fixed(20.0)),
        ])
    };
    let mut scene = Scene::new(build(0, 0), (200.0, 100.0));
    scene.paint();
    assert_eq!((a.calls(), b.calls()), (1, 1));
    scene.set_root(build(1, 0));
    scene.paint();
    assert_eq!(
        (a.calls(), b.calls()),
        (2, 1),
        "chỉ canvas có khoá đổi chạy lại"
    );
}

// ---------------------------------------------------------------------------------------------
// T-C1..T-C3 trên `Harness` (đường ống `UiApp` thật, thời gian ảo)
// ---------------------------------------------------------------------------------------------

/// App terminal giả: con trỏ nhấp nháy theo hẹn giờ, `paint_key` theo trạng thái nhấp nháy.
struct Term {
    cursor_on: bool,
    calls: Arc<AtomicUsize>,
    armed: bool,
}

impl Ui for Term {
    type Msg = ();

    fn update(&mut self, _: ()) {}

    fn view(&self) -> Element<()> {
        let calls = Arc::clone(&self.calls);
        let on = self.cursor_on;
        Element::canvas(
            Canvas::new(move |p| {
                calls.fetch_add(1, Ordering::SeqCst);
                let shade = if on { 1.0 } else { 0.0 };
                let mut list = DisplayList::new();
                list.push_rect(RectPrimitive::new(
                    p.rect,
                    Color::new(shade, shade, shade, 1.0),
                ));
                list
            })
            .cursor(CursorIcon::Text)
            .paint_key(u64::from(on)),
        )
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
        match event {
            PlatformEvent::Resized { .. } if !self.armed => {
                self.armed = true;
                cx.set_timer_after(ms(500)).expect("hẹn giờ");
            }
            PlatformEvent::Timer(_) => {
                self.cursor_on = !self.cursor_on;
                cx.request_redraw();
                cx.set_timer_after(ms(500)).expect("hẹn giờ");
            }
            PlatformEvent::Woken => cx.request_redraw(),
            _ => {}
        }
        EventFlow::Continue
    }
}

fn term() -> (Harness<Term>, Arc<AtomicUsize>) {
    let calls = Arc::new(AtomicUsize::new(0));
    let app = Term {
        cursor_on: false,
        calls: Arc::clone(&calls),
        armed: false,
    };
    (Harness::new(app, Size::new(200.0, 100.0)), calls)
}

#[test]
fn t_c1_idle_frames_do_not_call_the_painter() {
    let (mut h, calls) = term();
    assert_eq!(calls.load(Ordering::SeqCst), 1, "khung đầu");
    let first = h.presented().cloned().expect("khung đầu");
    for _ in 0..10 {
        let list = h.render().clone();
        assert_eq!(list, first);
    }
    assert_eq!(calls.load(Ordering::SeqCst), 1, "10 khung đứng yên");
}

#[test]
fn t_c2_a_blink_timer_calls_the_painter_exactly_once() {
    let (mut h, calls) = term();
    let (views, redraws) = (h.view_count(), h.redraw_count());
    h.advance(ms(500));
    assert_eq!(
        calls.load(Ordering::SeqCst),
        2,
        "một lần cho một nhịp nhấp nháy"
    );
    assert_eq!(h.view_count(), views + 1);
    assert_eq!(h.redraw_count(), redraws + 1);
    h.advance(ms(500));
    assert_eq!(calls.load(Ordering::SeqCst), 3, "mỗi nhịp đúng một lần");
}

#[test]
fn t_c3_request_redraw_alone_does_not_run_the_painter() {
    let (mut h, calls) = term();
    let views = h.view_count();
    for _ in 0..5 {
        h.send(PlatformEvent::Woken);
    }
    assert_eq!(
        h.view_count(),
        views + 5,
        "view chạy lại mỗi lần (Callback mới mỗi lần)"
    );
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "nhưng `paint_key` giữ nguyên nên painter không chạy thêm"
    );
}

// ---------------------------------------------------------------------------------------------
// API
// ---------------------------------------------------------------------------------------------

#[test]
fn element_with_a_canvas_is_clone_eq_debug_send_and_sync() {
    fn assert_traits<T: Clone + PartialEq + std::fmt::Debug + Send + Sync>() {}
    assert_traits::<Element<()>>();
    assert_traits::<Canvas<()>>();
    assert_traits::<CanvasEvent>();

    let canvas = Canvas::<()>::new(|_| DisplayList::new()).on_event(|_| None);
    assert_eq!(
        canvas.clone(),
        canvas,
        "bản sao dùng chung closure nên bằng nhau"
    );
    let other = Canvas::<()>::new(|_| DisplayList::new()).on_event(|_| None);
    assert_ne!(
        canvas, other,
        "closure tạo riêng luôn khác nhau (so địa chỉ)"
    );
    let element = El::canvas(canvas);
    assert_eq!(element.clone(), element);
    assert!(format!("{element:?}").contains("Canvas"));
}

// ---------------------------------------------------------------------------------------------
// Bench (release): `cargo test -p macon-ui --release --test canvas -- --ignored --nocapture`
// ---------------------------------------------------------------------------------------------

fn median(mut samples: Vec<Duration>) -> Duration {
    samples.sort();
    samples[samples.len() / 2]
}

/// 12.000 primitive: 1.500 hàng... mỗi ô một rect và một đoạn chữ ngắn, như lưới terminal 80×24 (1.920 ô)
/// nhân thêm lớp nền/chọn; ở đây 6.000 ô × (rect + chữ) = 12.000 primitive.
fn heavy_list(area: Rect) -> DisplayList {
    let style = Theme::light().typography.style_for(TextRole::Mono);
    let mut list = DisplayList::new();
    for i in 0..6_000u32 {
        let x = (i % 120) as f32 * 8.0;
        let y = (i / 120) as f32 * 16.0;
        let origin = Point::new(area.origin.x + x, area.origin.y + y);
        list.push_rect(RectPrimitive::new(
            Rect::new(origin, Size::new(8.0, 16.0)),
            Color::new(0.1, 0.1, 0.1, 1.0),
        ));
        list.push_text(TextPrimitive::new(
            origin,
            "a",
            Color::new(0.9, 0.9, 0.9, 1.0),
            style,
        ));
    }
    list
}

#[test]
#[ignore = "bench: chạy với --release --ignored --nocapture"]
fn canvas_12k_primitives() {
    const RUNS: usize = 101;
    let area = rect(0.0, 0.0, 960.0, 800.0);
    let heavy = || {
        El::canvas(Canvas::new(|p| heavy_list(p.rect)))
            .width(Length::Fixed(960.0))
            .height(Length::Fixed(800.0))
    };

    // Painter một mình (xây danh sách).
    let painter_only = median(
        (0..RUNS)
            .map(|_| {
                let t = Instant::now();
                let list = heavy_list(area);
                let d = t.elapsed();
                assert_eq!(list.len(), 12_000);
                d
            })
            .collect(),
    );

    // Cây không có canvas (nền gốc), để trừ phần cố định của `paint`.
    let empty = Scene::new(El::column(vec![]), (1000.0, 900.0));
    let baseline = median(
        (0..RUNS)
            .map(|_| {
                let t = Instant::now();
                let list = empty.paint();
                let d = t.elapsed();
                assert!(list.len() <= 1);
                d
            })
            .collect(),
    );

    // Khung trượt: runtime mới, painter chạy (xây 12k, đầu ra và bộ nhớ đệm dùng chung một bản).
    let miss = median(
        (0..RUNS)
            .map(|_| {
                let scene = Scene::new(heavy(), (1000.0, 900.0));
                let t = Instant::now();
                let list = scene.paint();
                let d = t.elapsed();
                assert_eq!(shared_lists(&list)[0].1.len(), 12_000);
                d
            })
            .collect(),
    );

    // Khung trúng: bộ nhớ đệm khớp, đầu ra dùng chung danh sách đã giữ.
    let warm = Scene::new(heavy(), (1000.0, 900.0));
    warm.paint();
    let hit = median(
        (0..RUNS)
            .map(|_| {
                let t = Instant::now();
                let list = warm.paint();
                let d = t.elapsed();
                assert_eq!(shared_lists(&list)[0].1.len(), 12_000);
                d
            })
            .collect(),
    );

    println!("canvas_12k_primitives (p50 của {RUNS} lần, release):");
    println!("  painter một mình (xây 12k primitive)   : {painter_only:?}");
    println!("  paint() cây rỗng (nền gốc)              : {baseline:?}");
    println!("  paint() khung trượt (painter chạy)      : {miss:?}");
    println!(
        "    phần canvas thêm ngoài painter        : {:?}",
        miss.saturating_sub(painter_only).saturating_sub(baseline)
    );
    println!("  paint() khung trúng (dùng lại bộ nhớ đệm): {hit:?}");
    println!(
        "    phần canvas thêm ngoài nền gốc         : {:?}",
        hit.saturating_sub(baseline)
    );
}

// ---------------------------------------------------------------------------------------------
// Sự kiện qua `dispatch` của U6 (các điểm ghép của U-CANVAS)
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum PadMsg {
    Canvas(CanvasEvent),
    Button,
}

/// Một cột: nút `/@b` rồi canvas `/@c` (`width × 50`) có bộ nhận ghi mọi `CanvasEvent` theo thứ tự.
struct Pad {
    log: Vec<CanvasEvent>,
    /// Sự kiện tới `on_platform_event` (phần UI không giữ).
    forwarded: Vec<PlatformEvent>,
    capture: KeyCapture,
    ime: Option<Rect>,
    show: bool,
    width: f32,
    /// Bấm nút thì app chuyển focus sang canvas bằng `UiCx::focus`.
    button_focuses_canvas: bool,
    /// `Woken` tới thì app báo vùng này cho IME bằng `UiCx::set_ime_cursor_area`.
    ime_request: Option<Rect>,
    /// `Ui::on_key` chuyển focus sang canvas bằng `UiCx::focus` rồi trả `Continue`.
    on_key_focuses_canvas: bool,
    /// Canvas lấp phần còn lại của cửa sổ thay cho `width × 50`.
    fill: bool,
}

impl Pad {
    fn new() -> Self {
        Self {
            log: Vec::new(),
            forwarded: Vec::new(),
            capture: KeyCapture::NONE,
            ime: None,
            show: true,
            width: 100.0,
            button_focuses_canvas: false,
            ime_request: None,
            on_key_focuses_canvas: false,
            fill: false,
        }
    }
}

impl Ui for Pad {
    type Msg = PadMsg;

    fn update(&mut self, msg: PadMsg) {
        if let PadMsg::Canvas(event) = msg {
            self.log.push(event);
        }
    }

    fn view(&self) -> Element<PadMsg> {
        let mut canvas = Canvas::new(|_| DisplayList::new())
            .on_event(|event| Some(PadMsg::Canvas(event)))
            .key_capture(self.capture)
            .cursor(CursorIcon::Text);
        if let Some(area) = self.ime {
            canvas = canvas.ime_cursor_area(area);
        }
        let mut children = vec![Element::button("b", PadMsg::Button).with_key("b")];
        if self.show {
            let (width, height) = if self.fill {
                (Length::Fill(1.0), Length::Fill(1.0))
            } else {
                (Length::Fixed(self.width), Length::Fixed(50.0))
            };
            children.push(
                Element::canvas(canvas)
                    .with_key("c")
                    .width(width)
                    .height(height),
            );
        }
        Element::column(children)
            .padding(Insets::all(10.0))
            .gap(10.0)
    }

    fn on_message(&mut self, msg: PadMsg, cx: &mut UiCx<'_>) {
        if msg == PadMsg::Button && self.button_focuses_canvas {
            cx.focus(&cid());
        }
        self.update(msg);
    }

    fn on_key(&mut self, _: &KeyPress, cx: &mut UiCx<'_>) -> EventFlow {
        if self.on_key_focuses_canvas {
            cx.focus(&cid());
        }
        EventFlow::Continue
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
        if *event == PlatformEvent::Woken
            && let Some(area) = self.ime_request.take()
        {
            cx.set_ime_cursor_area(area).expect("vùng hợp lệ");
        }
        self.forwarded.push(event.clone());
        EventFlow::Continue
    }
}

fn cid() -> WidgetId {
    WidgetId::from_keys(["c"])
}

fn bid() -> WidgetId {
    WidgetId::from_keys(["b"])
}

fn pad(app: Pad) -> Harness<Pad> {
    Harness::new(app, Size::new(300.0, 200.0))
}

/// Sự kiện canvas nhận được kể từ lần lấy trước.
fn drain(h: &mut Harness<Pad>) -> Vec<CanvasEvent> {
    std::mem::take(&mut h.app_mut().log)
}

/// Điểm cách góc trên-trái của canvas `(dx, dy)`.
fn at(h: &Harness<Pad>, dx: f32, dy: f32) -> Point {
    let r = h.rect_of(&cid()).expect("canvas có trong layout");
    Point::new(r.origin.x + dx, r.origin.y + dy)
}

fn button_event(button: PointerButton, state: ButtonState, position: Point) -> PlatformEvent {
    PlatformEvent::PointerButton {
        button,
        state,
        position,
    }
}

fn pointer(
    button: PointerButton,
    state: ButtonState,
    x: f32,
    y: f32,
    click_count: u8,
    modifiers: Modifiers,
) -> CanvasEvent {
    CanvasEvent::PointerButton {
        button,
        state,
        position: Point::new(x, y),
        click_count,
        modifiers,
    }
}

fn moved(x: f32, y: f32, modifiers: Modifiers) -> CanvasEvent {
    CanvasEvent::PointerMoved {
        position: Point::new(x, y),
        modifiers,
    }
}

/// `(phím, nhấn/nhả)` của các `CanvasEvent::Key`; `None` nếu có sự kiện khác.
fn keys(events: &[CanvasEvent]) -> Option<Vec<(Key, ButtonState)>> {
    events
        .iter()
        .map(|e| match e {
            CanvasEvent::Key { key, state, .. } => Some((key.clone(), *state)),
            _ => None,
        })
        .collect()
}

fn none() -> Modifiers {
    Modifiers::default()
}

#[test]
fn tab_reaches_a_canvas_that_holds_every_key_and_the_escape_chord_leaves_it() {
    let mut h = pad(Pad {
        capture: KeyCapture::ALL,
        ..Pad::new()
    });
    drain(&mut h);
    h.key(NamedKey::Tab);
    assert_eq!(h.focused(), Some(bid()));
    assert!(drain(&mut h).is_empty());
    h.key(NamedKey::Tab);
    assert_eq!(h.focused(), Some(cid()), "Tab tới canvas");
    assert_eq!(drain(&mut h), [CanvasEvent::FocusGained]);
    // Canvas giữ mọi phím điều hướng: chúng tới canvas (nhấn và nhả), focus không đổi.
    for named in [
        NamedKey::Tab,
        NamedKey::Escape,
        NamedKey::ArrowLeft,
        NamedKey::Enter,
        NamedKey::PageDown,
        NamedKey::Home,
    ] {
        h.key(named);
        assert_eq!(h.focused(), Some(cid()), "{named:?}");
        assert_eq!(
            keys(&drain(&mut h)),
            Some(vec![
                (Key::Named(named), ButtonState::Pressed),
                (Key::Named(named), ButtonState::Released),
            ]),
            "{named:?}"
        );
    }
    h.press("Ctrl+Shift+F6");
    assert_eq!(
        h.focused(),
        Some(bid()),
        "hợp phím thoát focus vẫn chạy trước canvas"
    );
    assert_eq!(drain(&mut h), [CanvasEvent::FocusLost]);
}

#[test]
fn without_key_capture_tab_leaves_the_canvas() {
    let mut h = pad(Pad::new());
    h.key(NamedKey::Tab).key(NamedKey::Tab);
    assert_eq!(h.focused(), Some(cid()));
    drain(&mut h);
    h.key(NamedKey::Tab);
    assert_eq!(h.focused(), Some(bid()), "Tab quay vòng về nút");
    assert_eq!(drain(&mut h), [CanvasEvent::FocusLost]);
}

#[test]
fn keys_text_and_ime_reach_the_canvas_only_while_it_has_focus() {
    let mut h = pad(Pad::new());
    drain(&mut h);
    h.press("a").type_text("x").ime_preedit("à", Some((0, 2)));
    assert!(
        drain(&mut h).is_empty(),
        "chưa có focus: không gì tới canvas"
    );

    h.click(&cid());
    let got = drain(&mut h);
    assert_eq!(got.len(), 4, "{got:?}");
    assert!(matches!(got[0], CanvasEvent::PointerMoved { .. }));
    assert_eq!(got[1], CanvasEvent::FocusGained, "focus trước lần nhấn");
    assert!(matches!(
        got[2],
        CanvasEvent::PointerButton {
            state: ButtonState::Pressed,
            ..
        }
    ));
    assert!(matches!(
        got[3],
        CanvasEvent::PointerButton {
            state: ButtonState::Released,
            ..
        }
    ));

    h.press("a").type_text("x").ime_preedit("à", Some((0, 2)));
    let got = drain(&mut h);
    assert_eq!(
        keys(&got[..2]),
        Some(vec![
            (Key::Character("a".into()), ButtonState::Pressed),
            (Key::Character("a".into()), ButtonState::Released),
        ])
    );
    assert_eq!(
        got[2..],
        [
            CanvasEvent::Text("x".into()),
            CanvasEvent::ImePreedit {
                text: "à".into(),
                cursor: Some((0, 2)),
            },
        ]
    );
    assert!(
        !h.app().forwarded.iter().any(|e| matches!(
            e,
            PlatformEvent::Key { .. }
                | PlatformEvent::TextInput(_)
                | PlatformEvent::ImePreedit { .. }
        )),
        "phần của canvas không tới on_platform_event"
    );

    h.click(&bid());
    assert_eq!(
        drain(&mut h),
        [CanvasEvent::PointerLeft, CanvasEvent::FocusLost],
        "con trỏ rời canvas sang nút, rồi nút nhận focus"
    );
    h.press("a").type_text("x");
    assert!(drain(&mut h).is_empty(), "mất focus: không gì tới canvas");
}

#[test]
#[allow(clippy::field_reassign_with_default)] // không dựng `Modifiers` bằng literal
fn pointer_events_are_local_and_follow_the_capture_outside_the_canvas() {
    let mut h = pad(Pad::new());
    drain(&mut h);
    let mut shift = Modifiers::default();
    shift.shift = true;
    h.send(PlatformEvent::ModifiersChanged(shift));
    assert!(
        h.app()
            .forwarded
            .contains(&PlatformEvent::ModifiersChanged(shift)),
        "ModifiersChanged vẫn tới app"
    );
    h.hover(at(&h, 5.0, 6.0));
    assert_eq!(drain(&mut h), [moved(5.0, 6.0, shift)]);
    assert_eq!(h.host().cursor(), CursorIcon::Text, "Canvas::cursor");
    h.send(PlatformEvent::ModifiersChanged(none()));

    h.send(button_event(
        PointerButton::Primary,
        ButtonState::Pressed,
        at(&h, 5.0, 6.0),
    ));
    assert_eq!(
        drain(&mut h),
        [
            CanvasEvent::FocusGained,
            pointer(
                PointerButton::Primary,
                ButtonState::Pressed,
                5.0,
                6.0,
                1,
                none()
            ),
        ]
    );
    // Kéo ra ngoài (trái, trên): hover rời canvas nhưng capture giữ, toạ độ cục bộ âm.
    h.hover(at(&h, -8.0, -4.0));
    assert_eq!(
        drain(&mut h),
        [CanvasEvent::PointerLeft, moved(-8.0, -4.0, none())]
    );
    h.send(button_event(
        PointerButton::Primary,
        ButtonState::Released,
        at(&h, -8.0, -4.0),
    ));
    assert_eq!(
        drain(&mut h),
        [pointer(
            PointerButton::Primary,
            ButtonState::Released,
            -8.0,
            -4.0,
            1,
            none()
        )],
        "người dùng tự nhả ngoài canvas: không có CaptureLost"
    );

    // Nhấp lần nữa trong 500 ms trên cùng canvas: lần nhấp thứ hai.
    h.click_at(at(&h, 1.0, 2.0));
    assert_eq!(
        drain(&mut h),
        [
            moved(1.0, 2.0, none()),
            pointer(
                PointerButton::Primary,
                ButtonState::Pressed,
                1.0,
                2.0,
                2,
                none()
            ),
            pointer(
                PointerButton::Primary,
                ButtonState::Released,
                1.0,
                2.0,
                2,
                none()
            ),
        ]
    );
}

#[test]
fn secondary_buttons_and_scroll_go_to_the_canvas_under_the_pointer() {
    let mut h = pad(Pad::new());
    drain(&mut h);
    h.scroll_at(at(&h, 3.0, 4.0), 2.0);
    assert_eq!(
        drain(&mut h),
        [CanvasEvent::Scroll {
            delta: ScrollDelta::Lines { x: 0.0, y: 2.0 },
            position: Point::new(3.0, 4.0),
            modifiers: none(),
        }]
    );
    h.send(button_event(
        PointerButton::Secondary,
        ButtonState::Pressed,
        at(&h, 3.0, 4.0),
    ));
    assert_eq!(
        drain(&mut h),
        [pointer(
            PointerButton::Secondary,
            ButtonState::Pressed,
            3.0,
            4.0,
            1,
            none()
        )]
    );
    assert_eq!(h.focused(), None, "nút phụ không đổi focus");
    let canvas_side = |e: &PlatformEvent| {
        matches!(
            e,
            PlatformEvent::Scroll { .. } | PlatformEvent::PointerButton { .. }
        )
    };
    assert!(!h.app().forwarded.iter().any(canvas_side));

    // Ngoài canvas: chuyển tiếp cho app như trước. Sự kiện có toạ độ dời vị trí con trỏ đã lưu (U7) và đồng bộ hover như
    // một lần rê: con lăn ở trên đã làm canvas thành hover, nên con lăn ra ngoài là `PointerLeft` (chuyển trạng thái, ghép
    // U7), không phải `Scroll` hay nút cho canvas.
    let outside = at(&h, 150.0, 10.0);
    h.scroll_at(outside, 1.0);
    h.send(button_event(
        PointerButton::Secondary,
        ButtonState::Pressed,
        outside,
    ));
    assert_eq!(drain(&mut h), [CanvasEvent::PointerLeft]);
    assert_eq!(
        h.app().forwarded.iter().filter(|e| canvas_side(e)).count(),
        2
    );
}

#[test]
fn losing_window_focus_while_dragging_sends_capture_lost_then_window_focus() {
    let mut h = pad(Pad::new());
    h.send(button_event(
        PointerButton::Primary,
        ButtonState::Pressed,
        at(&h, 5.0, 5.0),
    ));
    assert_eq!(h.focused(), Some(cid()));
    drain(&mut h);
    h.window_focus(false);
    assert_eq!(
        drain(&mut h),
        [CanvasEvent::CaptureLost, CanvasEvent::WindowFocus(false)]
    );
    h.window_focus(true);
    assert_eq!(drain(&mut h), [CanvasEvent::WindowFocus(true)]);
    // Lần nhả lạc sau đó: capture đã mất, không tới canvas.
    h.send(button_event(
        PointerButton::Primary,
        ButtonState::Released,
        at(&h, 5.0, 5.0),
    ));
    assert!(drain(&mut h).is_empty());
    // Có focus mà không giữ capture: chỉ `WindowFocus`.
    h.window_focus(false);
    assert_eq!(drain(&mut h), [CanvasEvent::WindowFocus(false)]);
}

#[test]
fn removing_a_focused_canvas_that_holds_the_capture_tells_it_what_it_lost() {
    let mut h = pad(Pad::new());
    h.send(button_event(
        PointerButton::Primary,
        ButtonState::Pressed,
        at(&h, 5.0, 5.0),
    ));
    drain(&mut h);
    h.app_mut().show = false;
    h.render();
    assert_eq!(
        drain(&mut h),
        [
            CanvasEvent::CaptureLost,
            CanvasEvent::PointerLeft,
            CanvasEvent::FocusLost,
        ],
        "canvas bị gỡ nhận qua bộ nhận của khung trước"
    );
    assert_eq!(h.focused(), None);
    h.app_mut().show = true;
    h.render();
    drain(&mut h);
    h.send(button_event(
        PointerButton::Primary,
        ButtonState::Released,
        at(&h, 5.0, 5.0),
    ));
    assert!(drain(&mut h).is_empty(), "lần nhả của capture cũ bị bỏ");
}

#[test]
fn resized_is_sent_at_the_first_frame_and_once_per_change() {
    let mut h = pad(Pad::new());
    assert_eq!(
        drain(&mut h),
        [CanvasEvent::Resized {
            size: Size::new(100.0, 50.0),
            scale_factor: 1.0,
        }]
    );
    h.render();
    h.render();
    assert!(drain(&mut h).is_empty(), "cỡ không đổi");
    h.app_mut().width = 120.0;
    h.render();
    assert_eq!(
        drain(&mut h),
        [CanvasEvent::Resized {
            size: Size::new(120.0, 50.0),
            scale_factor: 1.0,
        }]
    );
    h.send(PlatformEvent::Resized {
        size: Size::new(400.0, 300.0),
        scale_factor: 1.0,
    });
    assert!(
        drain(&mut h).is_empty(),
        "cửa sổ đổi nhưng canvas cỡ cố định"
    );
    h.send(PlatformEvent::Resized {
        size: Size::new(400.0, 300.0),
        scale_factor: 2.0,
    });
    assert_eq!(
        drain(&mut h),
        [CanvasEvent::Resized {
            size: Size::new(120.0, 50.0),
            scale_factor: 2.0,
        }]
    );
}

/// Issue #65: canvas lấp cửa sổ (terminal) từng nhận `Resized` 0x0 rồi `FocusLost` khi cửa sổ thu nhỏ.
#[test]
fn minimizing_the_window_tells_a_focused_canvas_nothing() {
    let mut h = pad(Pad {
        fill: true,
        ..Pad::new()
    });
    let p = at(&h, 5.0, 5.0);
    h.click_at(p);
    assert_eq!(h.focused(), Some(cid()));
    drain(&mut h);
    for size in [Size::new(0.0, 0.0), Size::new(300.0, 200.0)] {
        h.send(PlatformEvent::Resized {
            size,
            scale_factor: 1.0,
        });
        assert_eq!(drain(&mut h), [], "{size:?}");
        assert_eq!(h.focused(), Some(cid()), "{size:?}");
    }
    // Mở lại ở cỡ khác: canvas nhận đúng một `Resized` của cỡ mới.
    h.send(PlatformEvent::Resized {
        size: Size::new(0.0, 0.0),
        scale_factor: 1.0,
    });
    h.send(PlatformEvent::Resized {
        size: Size::new(400.0, 300.0),
        scale_factor: 1.0,
    });
    let size = h.rect_of(&cid()).expect("có trong layout").size;
    assert_eq!(
        drain(&mut h),
        [CanvasEvent::Resized {
            size,
            scale_factor: 1.0,
        }]
    );
}

#[test]
fn a_focus_set_by_the_app_reaches_the_canvas_exactly_once() {
    let mut h = pad(Pad {
        button_focuses_canvas: true,
        ..Pad::new()
    });
    drain(&mut h);
    h.click(&bid());
    assert_eq!(h.focused(), Some(cid()), "UiCx::focus trong on_message");
    let got = drain(&mut h);
    assert_eq!(
        got.iter()
            .filter(|e| **e == CanvasEvent::FocusGained)
            .count(),
        1,
        "{got:?}"
    );
    h.render();
    assert!(drain(&mut h).is_empty(), "chốt khung không báo lại");
}

/// Host đếm lời gọi `set_ime_cursor_area`, phần còn lại uỷ cho `FakeHost`.
struct ImeHost {
    inner: FakeHost,
    areas: Vec<Rect>,
}

impl UiHost for ImeHost {
    fn measure_text(&mut self, text: &str, style: &TextStyle) -> Size {
        self.inner.measure_text(text, style)
    }
    fn request_redraw(&mut self) {
        self.inner.request_redraw();
    }
    fn request_redraw_after(
        &mut self,
        delay: Duration,
    ) -> Result<TimerId, macon_ui::engine::Error> {
        self.inner.request_redraw_after(delay)
    }
    fn set_timer_after(&mut self, delay: Duration) -> Result<TimerId, macon_ui::engine::Error> {
        self.inner.set_timer_after(delay)
    }
    fn cancel_timer(&mut self, id: TimerId) -> bool {
        self.inner.cancel_timer(id)
    }
    fn set_redraw_mode(&mut self, mode: RedrawMode) {
        self.inner.set_redraw_mode(mode);
    }
    fn draw(&mut self, list: DisplayList) {
        self.inner.draw(list);
    }
    fn set_cursor(&mut self, icon: CursorIcon) {
        self.inner.set_cursor(icon);
    }
    fn set_ime_cursor_area(&mut self, area: Rect) -> Result<(), macon_ui::engine::Error> {
        self.areas.push(area);
        self.inner.set_ime_cursor_area(area)
    }
    fn proxy(&self) -> Option<Proxy> {
        self.inner.proxy()
    }
    fn exit(&mut self) {
        self.inner.exit();
    }
}

/// Đưa `event` vào app rồi phát các khung nó xin (như `Harness`).
fn pump(app: &mut UiApp<Pad>, host: &mut ImeHost, event: PlatformEvent) {
    app.handle(event, host);
    for _ in 0..16 {
        if !host.inner.take_redraw_request() {
            return;
        }
        app.handle(PlatformEvent::RedrawRequested, host);
    }
    panic!("app xin khung mãi");
}

fn click_on(app: &mut UiApp<Pad>, host: &mut ImeHost, id: &WidgetId) {
    let r = app.layout().get(id).expect("có trong layout").rect;
    let p = Point::new(r.origin.x + 2.0, r.origin.y + 2.0);
    for state in [ButtonState::Pressed, ButtonState::Released] {
        pump(app, host, button_event(PointerButton::Primary, state, p));
    }
}

#[test]
fn the_ime_area_is_absolute_while_focused_and_reported_only_when_it_changes() {
    let local = rect(4.0, 6.0, 8.0, 16.0);
    let mut app = UiApp::new(Pad {
        ime: Some(local),
        ..Pad::new()
    });
    let mut host = ImeHost {
        inner: FakeHost::new(),
        areas: Vec::new(),
    };
    pump(
        &mut app,
        &mut host,
        PlatformEvent::Resized {
            size: Size::new(300.0, 200.0),
            scale_factor: 1.0,
        },
    );
    assert!(host.areas.is_empty(), "chưa có focus: không báo");
    let r = app.layout().get(&cid()).expect("canvas").rect;
    let absolute = |l: Rect| {
        Rect::new(
            Point::new(r.origin.x + l.origin.x, r.origin.y + l.origin.y),
            l.size,
        )
    };

    click_on(&mut app, &mut host, &cid());
    assert_eq!(host.areas, [absolute(local)], "focus: báo vùng tuyệt đối");
    // Khung mới, vùng không đổi: không gọi lại.
    for _ in 0..3 {
        app.app_mut();
        pump(&mut app, &mut host, PlatformEvent::RedrawRequested);
    }
    assert_eq!(host.areas.len(), 1);

    let moved_area = rect(12.0, 6.0, 8.0, 16.0);
    app.app_mut().ime = Some(moved_area);
    pump(&mut app, &mut host, PlatformEvent::RedrawRequested);
    assert_eq!(host.areas, [absolute(local), absolute(moved_area)]);

    // Mất focus: không báo; focus lại cùng vùng: không báo lại vì host vẫn giữ vùng đó (vùng cuối cùng thực sự gửi
    // là một trạng thái chung với `UiCx`, không bị quên khi mất focus).
    click_on(&mut app, &mut host, &bid());
    assert_eq!(host.areas.len(), 2);
    click_on(&mut app, &mut host, &cid());
    assert_eq!(host.areas, [absolute(local), absolute(moved_area)]);
    assert_eq!(host.inner.ime_area(), Some(absolute(moved_area)));
}

#[test]
fn a_new_press_that_recaptures_the_same_canvas_reports_the_lost_drag_first() {
    let mut h = pad(Pad::new());
    drain(&mut h);
    let p = at(&h, 5.0, 6.0);
    h.send(button_event(
        PointerButton::Primary,
        ButtonState::Pressed,
        p,
    ));
    drain(&mut h);
    // Lần nhả bị mất (nhả ngoài cửa sổ): lần nhấn kế tiếp bắt lại cùng canvas.
    h.send(button_event(
        PointerButton::Primary,
        ButtonState::Pressed,
        p,
    ));
    assert_eq!(
        drain(&mut h),
        [
            CanvasEvent::CaptureLost,
            pointer(
                PointerButton::Primary,
                ButtonState::Pressed,
                5.0,
                6.0,
                2,
                none()
            ),
        ],
        "lần kéo trước mất trước khi lần kéo mới bắt đầu"
    );
    h.send(button_event(
        PointerButton::Primary,
        ButtonState::Released,
        p,
    ));
    assert_eq!(
        drain(&mut h),
        [pointer(
            PointerButton::Primary,
            ButtonState::Released,
            5.0,
            6.0,
            2,
            none()
        )],
        "lần nhả thật không thêm CaptureLost"
    );
}

#[test]
fn a_key_release_follows_its_press_to_the_canvas_after_the_focus_moved() {
    let mut h = pad(Pad::new());
    h.click(&cid());
    drain(&mut h);
    let a = Key::Character("a".into());
    h.send(PlatformEvent::key(
        a.clone(),
        ButtonState::Pressed,
        false,
        none(),
    ));
    h.click(&bid());
    assert_eq!(h.focused(), Some(bid()));
    let before = drain(&mut h);
    assert_eq!(
        keys(&before[..1]),
        Some(vec![(a.clone(), ButtonState::Pressed)]),
        "{before:?}"
    );
    h.send(PlatformEvent::key(
        a.clone(),
        ButtonState::Released,
        false,
        none(),
    ));
    assert_eq!(
        keys(&drain(&mut h)),
        Some(vec![(a, ButtonState::Released)]),
        "lần nhả đi theo đích của lần nhấn dù focus đã sang nút"
    );
}

#[test]
fn a_non_finite_or_non_positive_scale_factor_is_ignored_and_does_not_loop() {
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -1.0] {
        let mut h = pad(Pad::new());
        drain(&mut h);
        h.send(PlatformEvent::Resized {
            size: Size::new(300.0, 200.0),
            scale_factor: bad,
        });
        assert!(
            drain(&mut h).is_empty(),
            "scale {bad}: giữ tỉ lệ cũ nên canvas không có gì mới"
        );
        assert!(h.ui_app().last_error().is_none(), "scale {bad}");
        h.send(PlatformEvent::Resized {
            size: Size::new(300.0, 200.0),
            scale_factor: 2.0,
        });
        assert_eq!(
            drain(&mut h),
            [CanvasEvent::Resized {
                size: Size::new(100.0, 50.0),
                scale_factor: 2.0,
            }],
            "scale {bad}: tỉ lệ hợp lệ sau đó vẫn dùng được"
        );
    }
}

#[test]
fn the_ime_area_the_host_really_holds_is_one_state_shared_by_the_app_and_the_canvas() {
    let local = rect(4.0, 6.0, 8.0, 16.0);
    let mut app = UiApp::new(Pad {
        ime: Some(local),
        ..Pad::new()
    });
    let mut host = ImeHost {
        inner: FakeHost::new(),
        areas: Vec::new(),
    };
    pump(
        &mut app,
        &mut host,
        PlatformEvent::Resized {
            size: Size::new(300.0, 200.0),
            scale_factor: 1.0,
        },
    );
    let r = app.layout().get(&cid()).expect("canvas").rect;
    let canvas_area = Rect::new(
        Point::new(r.origin.x + local.origin.x, r.origin.y + local.origin.y),
        local.size,
    );
    let app_area = rect(1.0, 2.0, 3.0, 4.0);

    app.app_mut().ime_request = Some(app_area);
    pump(&mut app, &mut host, PlatformEvent::Woken);
    assert_eq!(host.inner.ime_area(), Some(app_area), "A: app báo");
    click_on(&mut app, &mut host, &cid());
    assert_eq!(host.inner.ime_area(), Some(canvas_area), "B: canvas báo");
    // App báo lại A: host đang giữ B nên phải nhận A.
    app.app_mut().ime_request = Some(app_area);
    pump(&mut app, &mut host, PlatformEvent::Woken);
    assert_eq!(host.areas, [app_area, canvas_area, app_area]);
    assert_eq!(host.inner.ime_area(), Some(app_area), "A lần hai tới host");
    // Không đổi gì: không gọi thêm.
    app.app_mut().ime_request = Some(app_area);
    pump(&mut app, &mut host, PlatformEvent::Woken);
    assert_eq!(host.areas.len(), 3);
}

/// L8: canvas đang focus báo vùng A, bỏ `ime_cursor_area` một khung, app báo B, canvas khai báo lại A: host phải nhận
/// lại A (vùng canvas đã muốn báo bị quên khi nó bỏ vùng; Codex canvas-r2).
#[test]
fn a_canvas_that_drops_its_ime_area_claims_it_again_after_the_app_moved_it() {
    let local = rect(4.0, 6.0, 8.0, 16.0);
    let mut app = UiApp::new(Pad {
        ime: Some(local),
        ..Pad::new()
    });
    let mut host = ImeHost {
        inner: FakeHost::new(),
        areas: Vec::new(),
    };
    pump(
        &mut app,
        &mut host,
        PlatformEvent::Resized {
            size: Size::new(300.0, 200.0),
            scale_factor: 1.0,
        },
    );
    let r = app.layout().get(&cid()).expect("canvas").rect;
    let canvas_area = Rect::new(
        Point::new(r.origin.x + local.origin.x, r.origin.y + local.origin.y),
        local.size,
    );
    let app_area = rect(1.0, 2.0, 3.0, 4.0);

    click_on(&mut app, &mut host, &cid());
    assert_eq!(host.inner.ime_area(), Some(canvas_area), "A: canvas báo");
    app.app_mut().ime = None;
    pump(&mut app, &mut host, PlatformEvent::RedrawRequested);
    assert_eq!(app.runtime().focused(), Some(&cid()), "focus giữ nguyên");
    app.app_mut().ime_request = Some(app_area);
    pump(&mut app, &mut host, PlatformEvent::Woken);
    assert_eq!(host.inner.ime_area(), Some(app_area), "B: app báo");
    app.app_mut().ime = Some(local);
    pump(&mut app, &mut host, PlatformEvent::RedrawRequested);
    assert_eq!(host.areas, [canvas_area, app_area, canvas_area]);
    assert_eq!(
        host.inner.ime_area(),
        Some(canvas_area),
        "canvas khai báo lại A: host nhận A"
    );
}

/// L7: `Ui::on_key` chuyển focus sang canvas rồi trả `Continue`: canvas nhận `FocusGained` trước phím đó (Codex canvas-r2).
#[test]
fn a_canvas_focused_by_on_key_hears_focus_gained_before_the_key() {
    let mut h = pad(Pad {
        on_key_focuses_canvas: true,
        ..Pad::new()
    });
    drain(&mut h);
    assert_eq!(h.focused(), None);
    let a = Key::Character("a".into());
    h.send(PlatformEvent::key(
        a.clone(),
        ButtonState::Pressed,
        false,
        none(),
    ));
    assert_eq!(h.focused(), Some(cid()));
    let got = drain(&mut h);
    assert_eq!(got.first(), Some(&CanvasEvent::FocusGained), "{got:?}");
    assert_eq!(
        keys(&got[1..]),
        Some(vec![(a, ButtonState::Pressed)]),
        "{got:?}"
    );
}

/// Canvas có bộ nhận là đích tương tác dù không focus được (đếm nhấp, `interactive_ids` nên có trong `audit_targets`);
/// canvas chỉ có hình con trỏ thì không, như nhãn chỉ có `cursor_icon` (Codex canvas-r2).
struct Targets;

impl Ui for Targets {
    type Msg = ();

    fn update(&mut self, _: ()) {}

    fn view(&self) -> El {
        El::column(vec![
            El::canvas(
                Canvas::new(|_| DisplayList::new())
                    .on_event(|_| None)
                    .focusable(false),
            )
            .with_key("listen")
            .width(Length::Fixed(40.0))
            .height(Length::Fixed(20.0)),
            El::canvas(Canvas::new(|_| DisplayList::new()).cursor(CursorIcon::Text))
                .with_key("cursor")
                .width(Length::Fixed(40.0))
                .height(Length::Fixed(20.0)),
        ])
    }
}

#[test]
fn a_canvas_with_a_receiver_is_an_interactive_target_and_a_cursor_only_canvas_is_not() {
    let listen = WidgetId::from_keys(["listen"]);
    let cursor = WidgetId::from_keys(["cursor"]);
    let mut h = Harness::new(Targets, Size::new(300.0, 200.0));
    assert_eq!(h.interactive_ids(), std::slice::from_ref(&listen));
    h.click(&cursor).click(&cursor);
    assert_eq!(
        h.click_count(),
        0,
        "canvas chỉ có hình con trỏ không đếm nhấp"
    );
    h.click(&listen).click(&listen);
    assert_eq!(h.click_count(), 2, "canvas có bộ nhận đếm nhấp");
    assert_eq!(h.focused(), None, "focusable(false)");
}

/// Canvas `/@c` dưới một gốc có thể đổi từ `Column` sang `Panel` (cùng padding, cùng hình học); `label` thay chính
/// canvas bằng một nhãn cùng khoá. Mỗi sự kiện ghi kèm thế hệ của bộ nhận (`panel` lúc `view` dựng nó), để biết bộ
/// nhận của khung nào nhận sự kiện.
struct Reparent {
    panel: bool,
    label: bool,
    log: Vec<(bool, CanvasEvent)>,
}

impl Ui for Reparent {
    type Msg = (bool, CanvasEvent);

    fn update(&mut self, msg: (bool, CanvasEvent)) {
        self.log.push(msg);
    }

    fn view(&self) -> Element<(bool, CanvasEvent)> {
        let generation = self.panel;
        let child = if self.label {
            Element::label("x")
        } else {
            Element::canvas(
                Canvas::new(|_| DisplayList::new()).on_event(move |e| Some((generation, e))),
            )
        }
        .with_key("c")
        .width(Length::Fixed(40.0))
        .height(Length::Fixed(20.0));
        let root = if self.panel {
            Element::panel(vec![child])
        } else {
            Element::column(vec![child])
        };
        root.padding(Insets::all(10.0))
    }
}

fn reparent() -> Harness<Reparent> {
    Harness::new(
        Reparent {
            panel: false,
            label: false,
            log: Vec::new(),
        },
        Size::new(300.0, 200.0),
    )
}

/// Nhấn vào canvas (focus, capture, hover) và để con trỏ nằm yên trên nó.
fn grab(h: &mut Harness<Reparent>) {
    let r = h.rect_of(&cid()).expect("canvas");
    h.send(button_event(
        PointerButton::Primary,
        ButtonState::Pressed,
        Point::new(r.origin.x + 5.0, r.origin.y + 5.0),
    ));
    assert_eq!(h.focused(), Some(cid()));
    h.app_mut().log.clear();
}

/// Sự kiện mà bộ nhận của thế hệ `generation` nhận được.
fn heard(log: &[(bool, CanvasEvent)], generation: bool) -> Vec<CanvasEvent> {
    log.iter()
        .filter(|(g, _)| *g == generation)
        .map(|(_, e)| e.clone())
        .collect()
}

#[test]
fn a_canvas_reset_by_an_ancestor_kind_change_hears_its_size_again() {
    let mut h = reparent();
    let size = CanvasEvent::Resized {
        size: Size::new(40.0, 20.0),
        scale_factor: 1.0,
    };
    assert_eq!(
        std::mem::take(&mut h.app_mut().log),
        [(false, size.clone())]
    );
    let before = h.rect_of(&cid());
    h.app_mut().panel = true;
    h.render();
    assert_eq!(h.rect_of(&cid()), before, "tiền đề: cùng hình học");
    assert_eq!(
        std::mem::take(&mut h.app_mut().log),
        [(true, size)],
        "canvas bị đặt lại (cha đổi loại) nên được báo cỡ như canvas mới"
    );
}

/// L4: cha đổi loại khi canvas đang focus, giữ capture và con trỏ vẫn nằm trên nó. Canvas cũ mất cả ba qua bộ nhận
/// của khung trước; canvas mới cùng id không nhận sự kiện mất trạng thái nào (Codex canvas-r2).
#[test]
fn a_canvas_reset_by_an_ancestor_kind_change_loses_its_state_through_its_old_receiver() {
    let mut h = reparent();
    grab(&mut h);
    let before = h.rect_of(&cid());
    h.app_mut().panel = true;
    h.render();
    assert_eq!(
        h.rect_of(&cid()),
        before,
        "tiền đề: con trỏ vẫn trên canvas"
    );
    let log = std::mem::take(&mut h.app_mut().log);
    assert_eq!(
        heard(&log, false),
        [
            CanvasEvent::CaptureLost,
            CanvasEvent::PointerLeft,
            CanvasEvent::FocusLost,
        ],
        "{log:?}"
    );
    assert_eq!(
        heard(&log, true),
        [CanvasEvent::Resized {
            size: Size::new(40.0, 20.0),
            scale_factor: 1.0,
        }],
        "canvas mới chỉ nghe cỡ của nó: {log:?}"
    );
    assert_eq!(h.focused(), None);
    // Canvas mới đang được hover (lặng lẽ): con trỏ rời đi thì chính nó nhận `PointerLeft`, một lần.
    h.send(PlatformEvent::PointerLeft);
    assert_eq!(
        std::mem::take(&mut h.app_mut().log),
        [(true, CanvasEvent::PointerLeft)]
    );
}

/// L3: chính canvas thành nhãn cùng id khi đang focus và giữ capture: mất trạng thái qua bộ nhận của khung trước.
#[test]
fn a_canvas_replaced_at_the_same_id_loses_its_state_through_its_old_receiver() {
    let mut h = reparent();
    grab(&mut h);
    h.app_mut().label = true;
    h.render();
    assert_eq!(
        std::mem::take(&mut h.app_mut().log),
        [
            (false, CanvasEvent::CaptureLost),
            (false, CanvasEvent::PointerLeft),
            (false, CanvasEvent::FocusLost),
        ]
    );
    assert_eq!(h.focused(), None);
}
