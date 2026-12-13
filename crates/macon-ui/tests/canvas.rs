//! Test của `Canvas` (U-CANVAS): painter nhận đúng đầu vào, kết quả nằm trong `ClipGroup`, bảng kích hoạt K1–K7 của
//! ADR 0017 QĐ-6.1 (painter không chạy mỗi khung), T-C1..T-C3 trên `Harness`, golden và bench 12k primitive.
//! Thuần CPU: không font, không GPU. Chữ trong golden đo giả 0,5 em/ký tự (`FixedAdvanceMeasure`).
//!
//! Phần sự kiện (toạ độ cục bộ, `Text`/IME chỉ khi có focus, `Resized` một lần, vùng IME tuyệt đối, `CaptureLost`)
//! nằm ở test đơn vị trong `src/widgets/canvas.rs` vì hàm đổi sự kiện là `pub(crate)` cho tới khi U6 nối `dispatch`.
//!
//! Golden ở `tests/golden/canvas/`; ghi lại bằng `MACON_UI_UPDATE_GOLDEN=1`.
//!
//! Bench: `cargo test -p macon-ui --release --test canvas -- --ignored --nocapture`.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use macon_ui::app::UiCx;
use macon_ui::components::{Element, TextRole};
use macon_ui::engine::display_list::{
    ClipGroup, ClipShape, DisplayList, MAX_CLIP_DEPTH, Primitive, RectPrimitive, TextPrimitive,
};
use macon_ui::engine::geometry::{Color, Point, Rect, Size};
use macon_ui::engine::input::CursorIcon;
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::WidgetId;
use macon_ui::layouts::{FixedAdvanceMeasure, Insets, LayoutInput, LayoutTree, Length, layout};
use macon_ui::paint::{PaintError, PaintInput, paint};
use macon_ui::runtime::{EventFlow, Ui, UiRuntime};
use macon_ui::testing::{Harness, assert_golden, dump_display_list};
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
            .with_window_focused(window_focused);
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

fn rect_prims(list: &DisplayList) -> Vec<RectPrimitive> {
    list.iter()
        .filter_map(|p| match p {
            Primitive::Rect(r) => Some(*r),
            _ => None,
        })
        .collect()
}

fn clip_depth(list: &DisplayList) -> usize {
    list.iter()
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

    // Khung trượt: runtime mới, painter chạy (xây 12k, giữ một bản clone, chuyển bản gốc vào ClipGroup).
    let miss = median(
        (0..RUNS)
            .map(|_| {
                let scene = Scene::new(heavy(), (1000.0, 900.0));
                let t = Instant::now();
                let list = scene.paint();
                let d = t.elapsed();
                assert_eq!(clips(&list)[0].content().len(), 12_000);
                d
            })
            .collect(),
    );

    // Khung trúng: bộ nhớ đệm khớp, chỉ clone vào danh sách đầu ra.
    let warm = Scene::new(heavy(), (1000.0, 900.0));
    warm.paint();
    let hit = median(
        (0..RUNS)
            .map(|_| {
                let t = Instant::now();
                let list = warm.paint();
                let d = t.elapsed();
                assert_eq!(clips(&list)[0].content().len(), 12_000);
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
        "    phần canvas thêm (clone vào đầu ra)   : {:?}",
        hit.saturating_sub(baseline)
    );
}
