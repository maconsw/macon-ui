//! Đo chữ trong painter của `Canvas` (`CanvasPaint::text_size`): cùng số đo với nhãn (bản đo của host), số đo sai được làm
//! sạch như nhãn, không đo khi painter không chạy, đo lại khi thế hệ chữ đổi, và bản đo danh nghĩa khi gọi `paint` trực
//! tiếp (không có host), kể cả trên runtime của một `UiApp` đang chạy: hai nguồn đo không dùng chung lệnh vẽ.

use std::sync::{Arc, Mutex};

use macon_ui::app::UiApp;
use macon_ui::components::{Element, TextRole};
use macon_ui::engine::display_list::DisplayList;
use macon_ui::engine::geometry::Size;
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::engine::text::TextStyle;
use macon_ui::layouts::{
    FixedAdvanceMeasure, LayoutInput, LayoutNode, Length, TextMeasure, layout,
};
use macon_ui::paint::{PaintInput, paint};
use macon_ui::runtime::{Ui, UiRuntime};
use macon_ui::testing::{FakeHost, Harness};
use macon_ui::themes::Theme;
use macon_ui::widgets::canvas::{Canvas, CanvasPaint};
use macon_ui::widgets::text_input::CaretMetrics;

const LABEL: &str = "Tổng cộng";
const PAINTED: &str = "chỉ painter đo";

/// Kết quả các lần đo của painter: (đoạn của nhãn, đoạn của nhãn có `max_width`).
type Seen = Arc<Mutex<Vec<(Size, Size)>>>;

fn window() -> Size {
    Size::new(300.0, 200.0)
}

/// Cột gồm nhãn `LABEL` và một canvas mà painter đo `LABEL` (cùng kiểu chữ với nhãn) và `PAINTED`.
fn tree(key: u64, seen: &Seen) -> Element<u64> {
    let seen = Arc::clone(seen);
    let painter = move |p: &CanvasPaint<'_>| {
        let style = p.theme.typography.style_for(TextRole::Body);
        p.text_size(PAINTED, &style);
        seen.lock().unwrap().push((
            p.text_size(LABEL, &style),
            p.text_size(LABEL, &style.with_max_width(20.0)),
        ));
        DisplayList::new()
    };
    Element::column(vec![
        Element::label(LABEL),
        Element::canvas(Canvas::new(painter).paint_key(key)).height(Length::Fixed(40.0)),
    ])
}

struct Doc {
    key: u64,
    seen: Seen,
}

impl Ui for Doc {
    type Msg = u64;

    fn update(&mut self, key: u64) {
        self.key = key;
    }

    fn view(&self) -> Element<u64> {
        tree(self.key, &self.seen)
    }
}

/// Bản đo khác hẳn bản danh nghĩa; ghi mọi chuỗi được đo.
struct Odd {
    size: Size,
    asked: Arc<Mutex<Vec<String>>>,
}

impl TextMeasure for Odd {
    fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
        self.asked.lock().unwrap().push(text.to_owned());
        match style.max_width {
            Some(width) => Size::new(width, self.size.height * 3.0),
            None => self.size,
        }
    }
}

fn start(size: Size) -> (Harness<Doc>, Seen, Arc<Mutex<Vec<String>>>) {
    let seen = Seen::default();
    let asked = Arc::<Mutex<Vec<String>>>::default();
    let doc = Doc {
        key: 0,
        seen: Arc::clone(&seen),
    };
    let odd = Odd {
        size,
        asked: Arc::clone(&asked),
    };
    let h = Harness::builder(doc, window()).measure(odd).start();
    (h, seen, asked)
}

fn label(nodes: &[LayoutNode]) -> &LayoutNode {
    nodes.iter().find(|n| n.tag == "label").expect("nhãn")
}

#[test]
fn the_painter_measures_text_like_a_label() {
    let (h, seen, _) = start(Size::new(37.25, 11.5));
    let (plain, wrapped) = seen.lock().unwrap()[0];
    assert_eq!(plain, Size::new(37.25, 11.5));
    assert_eq!(plain, label(h.layout().nodes()).measured);
    assert_eq!(wrapped, Size::new(20.0, 34.5), "`max_width` tới host");
}

#[test]
fn an_invalid_measurement_is_cleaned_like_the_one_of_a_label() {
    for (bad, want) in [
        (Size::new(f32::NAN, -4.0), Some(Size::new(0.0, 0.0))),
        (Size::new(-1.0, f32::INFINITY), Some(Size::new(0.0, 0.0))),
        (
            Size::new(12.0, f32::NEG_INFINITY),
            Some(Size::new(12.0, 0.0)),
        ),
        // Quá lớn: bị kẹp, cùng mức với nhãn.
        (Size::new(f32::MAX, 10.0), None),
    ] {
        let (h, seen, _) = start(bad);
        let (got, _) = seen.lock().unwrap()[0];
        assert_eq!(got, label(h.layout().nodes()).measured, "{bad:?}");
        assert!(got.width < f32::MAX, "{bad:?}: {got:?}");
        if let Some(want) = want {
            assert_eq!(got, want, "{bad:?}");
        }
    }
}

#[test]
fn nothing_is_measured_for_the_painter_while_it_does_not_run() {
    let (mut h, seen, asked) = start(Size::new(30.0, 10.0));
    let count = || {
        asked
            .lock()
            .unwrap()
            .iter()
            .filter(|t| *t == PAINTED)
            .count()
    };
    assert_eq!((seen.lock().unwrap().len(), count()), (1, 1));
    // Khung dựng lại (`view` mới, painter mới) mà khoá không đổi: painter không chạy, nên không đo.
    let draws = h.draw_count();
    h.send(PlatformEvent::Resized {
        size: window(),
        scale_factor: 1.0,
    });
    h.post([0]);
    assert!(h.draw_count() > draws, "có khung mới");
    assert_eq!((seen.lock().unwrap().len(), count()), (1, 1));
    h.post([1]);
    assert_eq!((seen.lock().unwrap().len(), count()), (2, 2));
}

#[test]
fn paint_without_a_host_measures_nominally() {
    let theme = Theme::light();
    let seen = Seen::default();
    let root = tree(0, &seen);
    let mut runtime = UiRuntime::new();
    runtime.reconcile(&root).expect("reconcile");
    let laid_out = layout(
        &root,
        &LayoutInput::new(window(), 1.0, &theme),
        &mut FixedAdvanceMeasure::default(),
        &runtime,
    )
    .expect("layout");
    paint(&root, &laid_out, &runtime, &PaintInput::new(&theme, 1.0)).expect("paint");
    let style = theme.typography.style_for(TextRole::Body);
    let nominal = FixedAdvanceMeasure::default().measure(LABEL, &style);
    assert!(nominal.width > 0.0);
    assert_eq!(seen.lock().unwrap()[0].0, nominal);
}

/// `paint` gọi trực tiếp trên layout và runtime của một `UiApp` đang chạy (app xem trước khung) dùng chung bộ nhớ đệm
/// của canvas với `UiApp`: lệnh vẽ theo số đo danh nghĩa không được tới khung thật, và ngược lại.
#[test]
fn a_nominal_paint_and_a_host_paint_never_share_a_cached_list() {
    let host_size = Size::new(37.25, 11.5);
    let (mut h, seen, _) = start(host_size);
    let theme = Theme::light();
    let nominal =
        FixedAdvanceMeasure::default().measure(LABEL, &theme.typography.style_for(TextRole::Body));
    assert_ne!(nominal, host_size);
    let preview = |h: &Harness<Doc>| {
        let view = h.app().view();
        let ui = h.ui_app();
        let input = PaintInput::new(&theme, 1.0);
        paint(&view, ui.layout(), ui.runtime(), &input).expect("paint");
    };
    let sizes = || -> Vec<Size> { seen.lock().unwrap().iter().map(|s| s.0).collect() };

    h.app_mut().key = 1;
    preview(&h);
    assert_eq!(sizes(), [host_size, nominal]);
    h.render();
    assert_eq!(
        sizes(),
        [host_size, nominal, host_size],
        "khung thật đo bằng host, không dùng lại lệnh vẽ danh nghĩa"
    );
    // Chiều ngược lại, khoá không đổi: lượt vẽ danh nghĩa không dùng lại lệnh vẽ của host.
    preview(&h);
    assert_eq!(sizes(), [host_size, nominal, host_size, nominal]);
}

/// Bản đo đổi được cỡ giữa chừng (như font đổi).
struct Swap(Arc<Mutex<Size>>);

impl TextMeasure for Swap {
    fn measure(&mut self, _: &str, _: &TextStyle) -> Size {
        *self.0.lock().unwrap()
    }
}

/// Chỉ để `FakeHost::set_caret_metrics` tăng thế hệ chữ (cây không có ô nhập nên không ai hỏi vị trí con trỏ).
struct NoCaret;

impl CaretMetrics for NoCaret {
    fn caret_positions(&mut self, _: &str, _: &TextStyle, stops: &[usize]) -> Vec<f32> {
        vec![0.0; stops.len()]
    }
}

#[test]
fn a_new_text_generation_gives_the_painter_the_new_measurement() {
    let (before, after) = (Size::new(30.0, 10.0), Size::new(44.5, 13.0));
    let size = Arc::new(Mutex::new(before));
    let seen = Seen::default();
    let mut app = UiApp::new(Doc {
        key: 0,
        seen: Arc::clone(&seen),
    });
    let mut host = FakeHost::with_measure(Swap(Arc::clone(&size)));
    // Mỗi lượt là một `Resized` cùng cỡ rồi mọi khung nó xin: khung dựng lại, `paint_key` không đổi.
    let mut turn = |host: &mut FakeHost| {
        app.handle(
            PlatformEvent::Resized {
                size: window(),
                scale_factor: 1.0,
            },
            host,
        );
        for _ in 0..16 {
            if !host.take_redraw_request() {
                break;
            }
            app.handle(PlatformEvent::RedrawRequested, host);
        }
        label(app.layout().nodes()).measured
    };
    let sizes = || -> Vec<Size> { seen.lock().unwrap().iter().map(|s| s.0).collect() };

    turn(&mut host);
    turn(&mut host);
    assert_eq!(
        sizes(),
        [before],
        "thế hệ chữ đứng yên: painter chạy một lần"
    );

    *size.lock().unwrap() = after;
    host.set_caret_metrics(NoCaret);
    let measured = turn(&mut host);
    assert_eq!(sizes(), [before, after], "đo lại đúng một lần, số mới");
    assert_eq!(measured, after, "cùng số đo với nhãn");
}
