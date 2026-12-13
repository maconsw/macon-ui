//! `UiApp::observe_text_generation` (U-TEXTGEN) tách khỏi nhánh `Resized`: một host giả có thế hệ chữ chỉnh được, và sự
//! kiện kế tiếp là một sự kiện KHÔNG tự đánh dấu dựng lại hay xin khung (`PointerMoved` ra ngoài mọi widget, hover không đổi).
//! Vì vậy chỉ riêng việc `UiApp` thấy thế hệ đổi mới có thể (a) xin khung, (b) dựng lại `view` và layout, (c) làm
//! painter của canvas chạy lại. Thuần CPU: `FakeHost`, không font, không GPU (khác `tests/canvas_textgen.rs`, chạy trên
//! engine thật nhưng dùng `Resized` làm nhịp nên không phân biệt được (a) và (b) với nhánh `Resized`).
//!
//! Đột biến (xem `changes/U-TEXTGEN.md`): bỏ `self.dirty = true` ⇒ `a_changed_generation_rebuilds_view_and_layout` đỏ;
//! bỏ `host.request_redraw()` ⇒ `a_changed_generation_asks_for_a_frame` đỏ; bỏ `self.text_generation += 1` ⇒
//! `a_changed_generation_runs_the_painter_again` đỏ. Mỗi đột biến chỉ làm đỏ đúng test của nó.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use macon_ui::app::{UiApp, UiHost};
use macon_ui::components::Element;
use macon_ui::engine::Error;
use macon_ui::engine::display_list::{DisplayList, RectPrimitive};
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::input::CursorIcon;
use macon_ui::engine::platform::{PlatformEvent, RedrawMode};
use macon_ui::engine::scheduler::{Proxy, TimerId};
use macon_ui::engine::text::TextStyle;
use macon_ui::layouts::Length;
use macon_ui::runtime::Ui;
use macon_ui::testing::FakeHost;
use macon_ui::widgets::canvas::{Canvas, CanvasPaint};

const VIEWPORT: Size = Size {
    width: 200.0,
    height: 100.0,
};

/// Một nhãn (layout phải đo chữ qua host) và một canvas cỡ cố định; painter đếm số lần gọi.
struct Doc {
    calls: Arc<AtomicUsize>,
}

impl Ui for Doc {
    type Msg = ();

    fn update(&mut self, _: ()) {}

    fn view(&self) -> Element<()> {
        let calls = Arc::clone(&self.calls);
        Element::column(vec![
            Element::label("hello"),
            Element::canvas(Canvas::new(move |p: &CanvasPaint<'_>| {
                calls.fetch_add(1, Ordering::SeqCst);
                let mut list = DisplayList::new();
                list.push_rect(RectPrimitive::new(p.rect, p.theme.colors.primary));
                list
            }))
            .width(Length::Fixed(40.0))
            .height(Length::Fixed(20.0)),
        ])
    }
}

/// `FakeHost` có thế hệ chữ chỉnh được và đếm số lần layout đo chữ.
#[derive(Default)]
struct GenHost {
    inner: FakeHost,
    generation: u64,
    measures: usize,
}

impl UiHost for GenHost {
    fn measure_text(&mut self, text: &str, style: &TextStyle) -> Size {
        self.measures += 1;
        self.inner.measure_text(text, style)
    }
    fn request_redraw(&mut self) {
        self.inner.request_redraw();
    }
    fn request_redraw_after(&mut self, delay: Duration) -> Result<TimerId, Error> {
        self.inner.request_redraw_after(delay)
    }
    fn set_timer_after(&mut self, delay: Duration) -> Result<TimerId, Error> {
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
    fn set_ime_cursor_area(&mut self, area: Rect) -> Result<(), Error> {
        self.inner.set_ime_cursor_area(area)
    }
    fn proxy(&self) -> Option<Proxy> {
        None
    }
    fn exit(&mut self) {
        self.inner.exit();
    }
    fn text_generation(&self) -> u64 {
        self.generation
    }
}

/// Cảnh ổn định: khung đầu đã dựng và vẽ, mọi yêu cầu khung đã lấy hết, thế hệ của host chưa đổi.
struct Settled {
    app: UiApp<Doc>,
    host: GenHost,
    calls: Arc<AtomicUsize>,
}

fn settled() -> Settled {
    let calls = Arc::new(AtomicUsize::new(0));
    let mut app = UiApp::new(Doc {
        calls: Arc::clone(&calls),
    });
    let mut host = GenHost::default();
    app.handle(
        PlatformEvent::Resized {
            size: VIEWPORT,
            scale_factor: 1.0,
        },
        &mut host,
    );
    app.handle(PlatformEvent::RedrawRequested, &mut host);
    host.inner.take_redraw_request();
    assert_eq!(app.view_count(), 1, "khung đầu dựng view một lần");
    assert_eq!(calls.load(Ordering::SeqCst), 1, "khung đầu chạy painter");
    assert!(host.measures > 0, "layout của khung đầu phải đo nhãn");
    Settled { app, host, calls }
}
/// Sự kiện không đổi trạng thái nào: con trỏ di chuyển ra ngoài mọi widget (góc dưới phải, dưới nhãn và canvas), hover
/// không đổi nên không xin khung (`sync_and_redraw`); UI tự xử lý, không chuyển cho app nên không đặt cờ dựng lại.
/// (Không dùng `FocusChanged`/`Timer`/phím: chúng đi qua `UiApp::forward`, vốn luôn đặt cờ dựng lại.)
fn quiet_event() -> PlatformEvent {
    PlatformEvent::PointerMoved {
        position: Point::new(190.0, 90.0),
    }
}

/// Đối chứng: thế hệ không đổi ⇒ sự kiện yên lặng không xin khung, không dựng lại, không đo chữ, không chạy painter. Nếu
/// đối chứng này đỏ thì ba test dưới không còn chứng minh gì về `observe_text_generation`.
#[test]
fn an_unchanged_generation_with_a_quiet_event_does_nothing() {
    let mut s = settled();
    let measures = s.host.measures;
    s.app.handle(quiet_event(), &mut s.host);
    assert!(
        !s.host.inner.take_redraw_request(),
        "sự kiện yên lặng không được xin khung"
    );
    s.app.handle(PlatformEvent::RedrawRequested, &mut s.host);
    assert_eq!(s.app.view_count(), 1);
    assert_eq!(s.host.measures, measures, "layout không dựng lại");
    assert_eq!(s.calls.load(Ordering::SeqCst), 1);
}

/// Thế hệ đổi rồi tới một sự kiện yên lặng ⇒ `UiApp` tự xin khung (`host.request_redraw()` của `observe_text_generation`).
#[test]
fn a_changed_generation_asks_for_a_frame() {
    let mut s = settled();
    s.host.generation += 1;
    s.app.handle(quiet_event(), &mut s.host);
    assert!(
        s.host.inner.take_redraw_request(),
        "thế hệ chữ đổi mà UiApp không xin khung"
    );
}

/// Thế hệ đổi ⇒ khung kế dựng lại `view` và layout (đo chữ lại): cờ `dirty` của `observe_text_generation`.
#[test]
fn a_changed_generation_rebuilds_view_and_layout() {
    let mut s = settled();
    let measures = s.host.measures;
    s.host.generation += 1;
    s.app.handle(quiet_event(), &mut s.host);
    s.app.handle(PlatformEvent::RedrawRequested, &mut s.host);
    assert_eq!(s.app.view_count(), 2, "view phải dựng lại ở khung kế");
    assert!(
        s.host.measures > measures,
        "layout phải đo chữ lại ở khung kế (đo trước {measures}, sau {})",
        s.host.measures
    );
    assert!(s.app.last_error().is_none(), "{:?}", s.app.last_error());
}

/// Thế hệ đổi ⇒ painter của canvas chạy lại đúng một lần (K6), và khung sau đó (thế hệ đứng yên) không chạy thêm.
#[test]
fn a_changed_generation_runs_the_painter_again() {
    let mut s = settled();
    s.host.generation += 1;
    s.app.handle(quiet_event(), &mut s.host);
    s.app.handle(PlatformEvent::RedrawRequested, &mut s.host);
    assert_eq!(s.calls.load(Ordering::SeqCst), 2, "painter phải chạy lại");
    s.app.handle(quiet_event(), &mut s.host);
    s.app.handle(PlatformEvent::RedrawRequested, &mut s.host);
    assert_eq!(
        s.calls.load(Ordering::SeqCst),
        2,
        "thế hệ đứng yên thì không chạy thêm"
    );
}
