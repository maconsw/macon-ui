//! Test của `UiApp` và `Harness` (U5): vòng lặp sự kiện, gộp khung, hẹn giờ, thoát, vẽ. Thuần CPU: dùng
//! `FakeHost` và `FixedAdvanceMeasure`, thời gian ảo, không font, không GPU.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use macon_ui::app::{UiApp, UiCx, UiError, UiHost};
use macon_ui::components::Element;
use macon_ui::engine::Error;
use macon_ui::engine::FrameOutcome;
use macon_ui::engine::display_list::DisplayList;
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::input::CursorIcon;
use macon_ui::engine::platform::{PlatformEvent, RedrawMode};
use macon_ui::engine::scheduler::{Proxy, TimerId};
use macon_ui::engine::text::TextStyle;
use macon_ui::id::WidgetId;
use macon_ui::layouts::{FixedAdvanceMeasure, Length, TextMeasure};
use macon_ui::runtime::{EventFlow, Ui};
use macon_ui::testing::{FakeHost, Harness};
use macon_ui::themes::Theme;

const VIEWPORT: Size = Size {
    width: 200.0,
    height: 100.0,
};

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn label_id() -> WidgetId {
    WidgetId::root().positional_child(0)
}

/// App đếm: nhật ký mọi sự kiện nền tảng app nhìn thấy, nhãn hiển thị `n`.
#[derive(Default)]
struct Counter {
    n: u32,
    log: Vec<String>,
    /// Hẹn giờ gộp khung đang chờ (kiểu app gộp `Woken`).
    coalesce: Option<TimerId>,
    /// Trả `Handled` cho `CloseRequested`.
    swallow_close: bool,
    /// Gọi `cx.exit()` khi nhận thông điệp.
    exit_on_message: bool,
    /// Số lần `on_message` đã chạy.
    messages: u32,
    duplicate_keys: bool,
}

impl Ui for Counter {
    type Msg = u32;

    fn update(&mut self, msg: u32) {
        self.n += msg;
    }

    fn view(&self) -> Element<u32> {
        if self.duplicate_keys {
            return Element::column(vec![
                Element::label("a").with_key("dup"),
                Element::label("b").with_key("dup"),
            ]);
        }
        Element::column(vec![Element::label(format!("n = {}", self.n))])
    }

    fn theme(&self) -> Theme {
        Theme::dark()
    }

    fn on_message(&mut self, msg: u32, cx: &mut UiCx<'_>) {
        self.messages += 1;
        self.update(msg);
        if self.exit_on_message {
            cx.exit();
        }
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
        self.log.push(format!("{event:?}"));
        match event {
            PlatformEvent::Woken => {
                self.n += 1;
                if self.coalesce.is_none() {
                    self.coalesce = Some(cx.set_timer_after(ms(16)).unwrap());
                }
            }
            PlatformEvent::Timer(id) if Some(*id) == self.coalesce => {
                self.coalesce = None;
                cx.request_redraw();
            }
            PlatformEvent::CloseRequested if self.swallow_close => return EventFlow::Handled,
            _ => {}
        }
        EventFlow::Continue
    }
}

fn harness() -> Harness<Counter> {
    Harness::new(Counter::default(), VIEWPORT)
}

#[test]
fn first_frame_is_drawn_and_idle_costs_nothing() {
    let mut h = harness();
    assert_eq!(h.draw_count(), 0, "bộ đếm tính từ sau khung đầu");
    assert!(h.presented().is_some(), "khung đầu đã present");
    assert_eq!(h.layout().len(), 2);
    h.advance(Duration::from_secs(1));
    assert_eq!(h.redraw_count(), 0, "đứng yên 1 s: không khung nào");
    assert_eq!(h.view_count(), 0);
    assert_eq!(h.draw_count(), 0);
}

#[test]
fn resized_requests_exactly_one_redraw_and_layout_uses_the_new_scale() {
    let mut h = harness();
    // Rộng 101.3 dp: ở tỉ lệ 1 snap thành 101, ở tỉ lệ 2 thành 101.5.
    h.send(PlatformEvent::Resized {
        size: Size::new(101.3, 50.0),
        scale_factor: 1.0,
    });
    assert_eq!(h.redraw_count(), 1);
    assert_eq!(h.rect_of(&WidgetId::root()).unwrap().size.width, 101.0);
    h.send(PlatformEvent::Resized {
        size: Size::new(101.3, 50.0),
        scale_factor: 2.0,
    });
    assert_eq!(h.redraw_count(), 2);
    assert_eq!(h.rect_of(&WidgetId::root()).unwrap().size.width, 101.5);
}

#[test]
fn ten_messages_in_one_event_make_one_redraw_and_one_view() {
    let mut h = harness();
    h.post(vec![1; 10]);
    assert_eq!(h.app().n, 10);
    assert_eq!(h.app().messages, 10);
    assert_eq!(h.redraw_count(), 1);
    assert_eq!(h.view_count(), 1);
}

#[test]
fn woken_alone_never_requests_a_frame() {
    let mut h = harness();
    h.send(PlatformEvent::Woken);
    assert_eq!(h.redraw_count(), 0);
    assert!(h.app().log.iter().any(|e| e == "Woken"));
}

#[test]
fn a_hundred_wakes_in_fifty_ms_are_coalesced_by_the_app_into_few_frames() {
    let mut h = harness();
    for _ in 0..100 {
        h.send(PlatformEvent::Woken);
        h.advance(Duration::from_micros(500));
    }
    h.advance(ms(100));
    assert!(h.redraw_count() >= 1, "ít nhất một khung để thấy kết quả");
    assert!(h.redraw_count() <= 4, "gộp khung: {}", h.redraw_count());
    assert_eq!(h.app().n, 100, "không mất cập nhật nào");
}

#[test]
fn state_changed_in_a_platform_hook_shows_up_in_the_next_frame() {
    let mut h = harness();
    let before = h.rect_of(&label_id()).unwrap().size.width;
    h.app_mut().n = 12_345;
    h.render();
    let after = h.rect_of(&label_id()).unwrap().size.width;
    assert!(
        after > before,
        "nhãn dài hơn thì rộng hơn: {before} -> {after}"
    );
    // Woken đổi `n` trong hook, hẹn giờ gộp rồi xin khung: khung đó thấy giá trị mới.
    h.send(PlatformEvent::Woken);
    h.advance(ms(16));
    assert_eq!(h.redraw_count(), 2);
    assert_eq!(h.view_count(), 2);
}

#[test]
fn view_is_lazy_and_runs_at_most_once_per_frame() {
    let mut h = harness();
    h.render();
    assert_eq!(h.view_count(), 0, "không có gì đổi thì không dựng lại");
    assert_eq!(h.draw_count(), 1, "nhưng vẫn draw");
    h.app_mut().n = 1;
    h.render();
    h.render();
    assert_eq!(h.view_count(), 1);
    assert_eq!(h.draw_count(), 3);
}

#[test]
fn app_timer_reaches_the_hook() {
    let mut h = harness();
    let id = {
        // Hẹn qua `Woken`: hook của app gọi `cx.set_timer_after`.
        h.send(PlatformEvent::Woken);
        h.app().coalesce.expect("đã hẹn")
    };
    h.advance(ms(15));
    assert!(!h.app().log.iter().any(|e| e.starts_with("Timer")));
    h.advance(ms(1));
    assert!(
        h.app()
            .log
            .iter()
            .any(|e| e == &format!("{:?}", PlatformEvent::Timer(id))),
        "{:?}",
        h.app().log
    );
}

#[test]
fn close_requested_exits_unless_the_app_handles_it() {
    let mut h = harness();
    h.send(PlatformEvent::CloseRequested);
    assert!(h.host().exited());

    let app = Counter {
        swallow_close: true,
        ..Counter::default()
    };
    let mut h = Harness::new(app, VIEWPORT);
    h.send(PlatformEvent::CloseRequested);
    assert!(!h.host().exited());
    assert!(h.app().log.iter().any(|e| e == "CloseRequested"));
}

#[test]
fn frame_events_reach_the_hook_but_make_no_redraw() {
    let mut h = harness();
    h.send(PlatformEvent::Frame(FrameOutcome::ResourceExhausted));
    assert_eq!(h.redraw_count(), 0);
    assert!(h.app().log.iter().any(|e| e.starts_with("Frame")));
}

/// Host đếm số lần UI gọi `draw` và `set_ime_cursor_area`, bọc `FakeHost`.
#[derive(Default)]
struct CountingHost {
    inner: FakeHost,
    draws: usize,
    ime_calls: usize,
}

impl UiHost for CountingHost {
    fn measure_text(&mut self, text: &str, style: &TextStyle) -> Size {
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
        self.draws += 1;
        self.inner.draw(list);
    }
    fn set_cursor(&mut self, icon: CursorIcon) {
        self.inner.set_cursor(icon);
    }
    fn set_ime_cursor_area(&mut self, area: Rect) -> Result<(), Error> {
        self.ime_calls += 1;
        self.inner.set_ime_cursor_area(area)
    }
    fn proxy(&self) -> Option<Proxy> {
        None
    }
    fn exit(&mut self) {
        self.inner.exit();
    }
}

#[test]
fn every_redraw_calls_draw_exactly_once_even_when_nothing_changed() {
    let mut app = UiApp::new(Counter::default());
    let mut host = CountingHost::default();
    app.handle(
        PlatformEvent::Resized {
            size: VIEWPORT,
            scale_factor: 1.0,
        },
        &mut host,
    );
    for i in 1..=5 {
        app.handle(PlatformEvent::RedrawRequested, &mut host);
        assert_eq!(host.draws, i);
    }
    assert_eq!(app.view_count(), 1, "chỉ khung đầu dựng view");
}

#[test]
fn with_draw_false_never_calls_draw_but_still_runs_the_pipeline() {
    let mut app = UiApp::new(Counter::default()).with_draw(false);
    let mut host = CountingHost::default();
    app.handle(
        PlatformEvent::Resized {
            size: VIEWPORT,
            scale_factor: 1.0,
        },
        &mut host,
    );
    app.handle(PlatformEvent::RedrawRequested, &mut host);
    assert_eq!(host.draws, 0);
    assert_eq!(app.view_count(), 1);
    assert_eq!(app.layout().len(), 2);
}

/// App đặt vùng IME hai lần cùng giá trị rồi một giá trị khác.
struct ImeApp;

impl Ui for ImeApp {
    type Msg = ();
    fn update(&mut self, _: ()) {}
    fn view(&self) -> Element<()> {
        Element::label("x")
    }
    fn on_message(&mut self, _: (), cx: &mut UiCx<'_>) {
        let area = Rect::new(Point::new(1.0, 2.0), Size::new(3.0, 4.0));
        cx.set_ime_cursor_area(area).unwrap();
        cx.set_ime_cursor_area(area).unwrap();
    }
}

#[test]
fn ime_area_is_only_forwarded_when_it_changes() {
    let mut app = UiApp::new(ImeApp);
    let mut host = CountingHost::default();
    let scope = app.handle(PlatformEvent::RedrawRequested, &mut host);
    assert_eq!(host.ime_calls, 0);
    for _ in 0..3 {
        app.post(scope, [()], &mut host);
    }
    assert_eq!(host.ime_calls, 1, "cùng vùng thì không gọi lại");
}

/// App ghi lại số lần nhận `Resized`/`Timer`; mỗi `Resized` đặt một hẹn, hook `Timer` có thể xin thoát.
#[derive(Default)]
struct Lifecycle {
    resized: u32,
    timers: u32,
    woken: u32,
    exit_on_resized: bool,
    exit_on_timer: bool,
}

impl Ui for Lifecycle {
    type Msg = ();

    fn update(&mut self, _: ()) {}

    fn view(&self) -> Element<()> {
        Element::label("l")
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
        match event {
            PlatformEvent::Resized { .. } => {
                self.resized += 1;
                cx.set_timer_after(ms(1_000)).unwrap();
                if self.exit_on_resized {
                    cx.exit();
                }
            }
            PlatformEvent::Woken => {
                self.woken += 1;
                // Hai hẹn cùng hạn.
                cx.set_timer_after(ms(10)).unwrap();
                cx.set_timer_after(ms(10)).unwrap();
            }
            PlatformEvent::Timer(_) => {
                self.timers += 1;
                cx.request_redraw();
                if self.exit_on_timer {
                    cx.exit();
                }
            }
            _ => {}
        }
        EventFlow::Continue
    }
}

#[test]
fn the_builder_runs_the_init_hook_exactly_once() {
    let h = Harness::new(Lifecycle::default(), VIEWPORT);
    assert_eq!(h.app().resized, 1);
    assert_eq!(h.host().pending_timers(), 1);

    let h = Harness::builder(Lifecycle::default(), VIEWPORT)
        .scale(2.0)
        .measure(FixedAdvanceMeasure::new(1.0))
        .start();
    assert_eq!(
        h.app().resized,
        1,
        "scale và measure không gửi thêm Resized"
    );
    assert_eq!(
        h.host().pending_timers(),
        1,
        "không giữ hẹn của lần khởi tạo trước"
    );
    assert_eq!(h.draw_count(), 0, "bộ đếm tính từ sau khung đầu");
    assert!(h.presented().is_some());
}

#[test]
fn the_builder_measure_reaches_the_layout_and_the_ime_cache_stays_in_sync() {
    let area = Rect::new(Point::new(1.0, 2.0), Size::new(3.0, 4.0));
    struct Counting(Arc<AtomicUsize>);
    impl TextMeasure for Counting {
        fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
            self.0.fetch_add(1, Ordering::Relaxed);
            FixedAdvanceMeasure::new(1.0).measure(text, style)
        }
    }
    let calls = Arc::new(AtomicUsize::new(0));
    let _ = Harness::builder(Counter::default(), VIEWPORT)
        .measure(Counting(calls.clone()))
        .start();
    assert!(
        calls.load(Ordering::Relaxed) > 0,
        "bản đo chữ của builder được dùng để dựng khung đầu"
    );

    let mut h = Harness::builder(ImeApp, VIEWPORT)
        .measure(FixedAdvanceMeasure::new(1.0))
        .start();
    h.post([()]);
    assert_eq!(h.host().ime_area(), Some(area));
    h.post([()]);
    assert_eq!(h.host().ime_area(), Some(area));
}

#[test]
fn after_exit_the_harness_stops_delivering_timers_and_frames() {
    let mut h = Harness::new(
        Lifecycle {
            exit_on_timer: true,
            ..Lifecycle::default()
        },
        VIEWPORT,
    );
    assert!(!h.exited());
    h.send(PlatformEvent::Woken);
    h.advance(ms(100));
    assert!(h.exited());
    assert_eq!(h.app().timers, 1, "hẹn thứ hai cùng hạn không được phát");
    assert_eq!(h.redraw_count(), 0, "không có khung sau khi đã thoát");
    // Thoát rồi thì sự kiện, thông điệp và thời gian đều bị bỏ qua.
    let now = h.host().now();
    h.send(PlatformEvent::Woken);
    h.post([()]);
    h.advance(Duration::from_secs(5));
    assert_eq!(h.app().woken, 1);
    assert_eq!(h.app().timers, 1);
    assert_eq!(h.host().now(), now);
}

#[test]
fn exit_from_resized_means_nothing_more_is_delivered() {
    let mut h = Harness::new(
        Lifecycle {
            exit_on_resized: true,
            ..Lifecycle::default()
        },
        VIEWPORT,
    );
    assert!(h.exited());
    h.send(PlatformEvent::Woken);
    h.advance(Duration::from_secs(5));
    assert_eq!(h.app().resized, 1);
    assert_eq!(h.app().woken, 0);
    assert_eq!(h.app().timers, 0);
}

#[test]
fn a_message_handler_can_exit_through_the_context() {
    let app = Counter {
        exit_on_message: true,
        ..Counter::default()
    };
    let mut h = Harness::new(app, VIEWPORT);
    h.post([1]);
    assert!(h.host().exited());
}

#[test]
fn invalid_view_keeps_drawing_and_reports_the_error() {
    let mut h = harness();
    // `presented` đã có khung đầu, nên chỉ so được "có present" qua bộ đếm và nội dung qua so sánh.
    let good = h.presented().cloned().expect("khung đầu");
    let draws = h.draw_count();
    h.app_mut().duplicate_keys = true;
    h.render();
    assert!(matches!(
        h.ui_app().last_error(),
        Some(UiError::Reconcile(_))
    ));
    assert_eq!(h.draw_count(), draws + 1, "khung lỗi vẫn phải draw");
    assert_eq!(h.presented(), Some(&good), "vẽ lại đúng cây tốt cuối");
    assert_eq!(h.layout().len(), 2, "giữ layout cuối cùng tốt");
    h.app_mut().duplicate_keys = false;
    h.render();
    assert!(
        h.ui_app().last_error().is_none(),
        "view đúng lại thì hết lỗi"
    );
    assert_eq!(h.draw_count(), draws + 2);
}

#[test]
fn zero_and_invalid_viewports_do_not_panic() {
    let mut h = harness();
    let good = h.presented().cloned().expect("khung đầu");
    let draws = h.draw_count();
    h.send(PlatformEvent::Resized {
        size: Size::new(f32::NAN, 10.0),
        scale_factor: f32::NAN,
    });
    assert!(matches!(h.ui_app().last_error(), Some(UiError::Layout(_))));
    assert_eq!(h.draw_count(), draws + 1, "viewport hỏng vẫn phải draw");
    assert_eq!(h.presented(), Some(&good), "giữ khung tốt cuối cùng");
    h.send(PlatformEvent::Resized {
        size: Size::new(0.0, 0.0),
        scale_factor: 1.0,
    });
    assert!(h.ui_app().last_error().is_none());
    assert_eq!(h.draw_count(), draws + 2);
}

/// Issue #65: khi cửa sổ thu nhỏ, app vẫn thấy `Resized` 0x0 và `UiCx::viewport` 0x0 (hợp đồng cũ), nhưng layout của khung
/// giữ vùng nhìn khác rỗng gần nhất: hình học và vị trí cuộn còn nguyên khi mở lại.
#[test]
fn a_minimized_window_keeps_the_last_layout_while_the_app_sees_the_real_size() {
    #[derive(Default)]
    struct Rows {
        viewports: Vec<(Size, Size)>,
    }
    impl Ui for Rows {
        type Msg = ();
        fn update(&mut self, _: ()) {}
        fn view(&self) -> Element<()> {
            let rows = (0..40).map(|i| {
                Element::label(format!("dòng {i}"))
                    .with_key(format!("r{i}"))
                    .height(Length::Fixed(30.0))
            });
            Element::scroll_view(rows.collect::<Vec<_>>())
                .with_key("sv")
                .width(Length::Fill(1.0))
                .height(Length::Fill(1.0))
        }
        fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
            if let PlatformEvent::Resized { size, .. } = event {
                self.viewports.push((*size, cx.viewport()));
            }
            EventFlow::Continue
        }
    }
    let zero = Size::new(0.0, 0.0);
    let mut h = Harness::new(Rows::default(), VIEWPORT);
    let top = h.layout().clone();
    h.scroll_at(Point::new(5.0, 5.0), -2.0);
    let scrolled = h.layout().clone();
    assert_ne!(scrolled, top, "đã cuộn");
    for size in [zero, VIEWPORT] {
        let draws = h.draw_count();
        h.send(PlatformEvent::Resized {
            size,
            scale_factor: 1.0,
        });
        assert_eq!(h.draw_count(), draws + 1, "vẫn đúng một khung");
        assert_eq!(h.layout(), &scrolled, "{size:?}");
    }
    assert_eq!(
        h.app().viewports,
        [(VIEWPORT, VIEWPORT), (zero, zero), (VIEWPORT, VIEWPORT)]
    );
}

#[test]
fn request_redraw_after_through_the_context_rebuilds_the_view() {
    struct Delayed;
    impl Ui for Delayed {
        type Msg = ();
        fn update(&mut self, _: ()) {}
        fn view(&self) -> Element<()> {
            Element::label("x")
        }
        fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
            if matches!(event, PlatformEvent::Woken) {
                cx.request_redraw_after(ms(30)).unwrap();
            }
            EventFlow::Continue
        }
    }
    let mut h = Harness::new(Delayed, VIEWPORT);
    h.send(PlatformEvent::Woken);
    assert_eq!(h.redraw_count(), 0);
    h.advance(ms(29));
    assert_eq!(h.redraw_count(), 0);
    h.advance(ms(1));
    assert_eq!(h.redraw_count(), 1);
    assert_eq!(h.view_count(), 1);
}

#[test]
fn context_exposes_viewport_and_scale() {
    struct Probe(std::sync::Arc<std::sync::Mutex<Option<(Size, f32)>>>);
    impl Ui for Probe {
        type Msg = ();
        fn update(&mut self, _: ()) {}
        fn view(&self) -> Element<()> {
            Element::label("x")
        }
        fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
            if matches!(event, PlatformEvent::Woken) {
                *self.0.lock().unwrap() = Some((cx.viewport(), cx.scale_factor()));
            }
            EventFlow::Continue
        }
    }
    let seen = std::sync::Arc::new(std::sync::Mutex::new(None));
    let mut h = Harness::builder(Probe(seen.clone()), VIEWPORT)
        .scale(1.5)
        .start();
    h.send(PlatformEvent::Woken);
    assert_eq!(*seen.lock().unwrap(), Some((VIEWPORT, 1.5)));
}

/// App hẹn lặp: `Woken` đặt một hẹn lặp mỗi 100 ms và một hẹn một lần ở 250 ms; mỗi lần bắn ghi nhãn.
#[derive(Default)]
struct Ticker {
    tick: Option<TimerId>,
    once: Option<TimerId>,
    log: Vec<&'static str>,
}

impl Ui for Ticker {
    type Msg = ();

    fn update(&mut self, _: ()) {}

    fn view(&self) -> Element<()> {
        Element::label("t")
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
        match event {
            PlatformEvent::Woken => {
                self.tick = Some(cx.set_timer_after(ms(100)).unwrap());
                self.once = Some(cx.set_timer_after(ms(250)).unwrap());
            }
            PlatformEvent::Timer(id) if Some(*id) == self.tick => {
                self.log.push("tick");
                // Hẹn lại tính từ thời điểm của hẹn vừa bắn, không phải từ cuối `advance`.
                self.tick = Some(cx.set_timer_after(ms(100)).unwrap());
            }
            PlatformEvent::Timer(id) if Some(*id) == self.once => self.log.push("once"),
            _ => {}
        }
        EventFlow::Continue
    }
}

#[test]
fn advance_steps_through_every_deadline_so_a_repeating_timer_fires_each_time() {
    let mut h = Harness::new(Ticker::default(), VIEWPORT);
    h.send(PlatformEvent::Woken);
    let start = h.host().now();
    h.advance(Duration::from_secs(1));
    let ticks = h.app().log.iter().filter(|l| **l == "tick").count();
    assert_eq!(ticks, 10, "hẹn lặp 100 ms trong 1 s: {:?}", h.app().log);
    assert_eq!(h.host().now() - start, Duration::from_secs(1));
    assert_eq!(h.host().pending_timers(), 1, "hẹn lặp kế tiếp đang chờ");
}

#[test]
fn advance_fires_timers_in_deadline_order_across_re_arms() {
    let mut h = Harness::new(Ticker::default(), VIEWPORT);
    h.send(PlatformEvent::Woken);
    h.advance(ms(300));
    // 100, 200, một lần ở 250, rồi 300.
    assert_eq!(h.app().log, ["tick", "tick", "once", "tick"]);
}

#[test]
fn advance_split_in_pieces_matches_one_big_advance() {
    let mut whole = Harness::new(Ticker::default(), VIEWPORT);
    whole.send(PlatformEvent::Woken);
    whole.advance(ms(700));
    let mut parts = Harness::new(Ticker::default(), VIEWPORT);
    parts.send(PlatformEvent::Woken);
    for _ in 0..7 {
        parts.advance(ms(100));
    }
    assert_eq!(whole.app().log, parts.app().log);
}

/// `Woken` hẹn một `Notify` và một `Redraw` cùng hạn; hook `Timer` gọi `cx.request_redraw()`.
struct Mixed;

impl Ui for Mixed {
    type Msg = ();

    fn update(&mut self, _: ()) {}

    fn view(&self) -> Element<()> {
        Element::label("m")
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
        match event {
            PlatformEvent::Woken => {
                cx.set_timer_after(ms(10)).unwrap();
                cx.request_redraw_after(ms(10)).unwrap();
            }
            PlatformEvent::Timer(_) => cx.request_redraw(),
            _ => {}
        }
        EventFlow::Continue
    }
}

#[test]
fn notify_hook_redraw_and_redraw_timer_due_together_make_one_frame() {
    let mut h = Harness::new(Mixed, VIEWPORT);
    h.send(PlatformEvent::Woken);
    assert_eq!(h.redraw_count(), 0);
    h.advance(ms(10));
    assert_eq!(h.redraw_count(), 1, "engine gộp thành một khung");
    assert_eq!(h.draw_count(), 1);
    assert_eq!(h.view_count(), 1);
}

#[test]
fn any_forwarded_event_marks_the_view_dirty_without_a_manual_redraw_request() {
    let mut h = harness();
    // `Woken` đổi `n` và chỉ hẹn timer (không gọi `cx.request_redraw`/`invalidate`).
    h.send(PlatformEvent::Woken);
    assert_eq!(h.app().n, 1);
    assert_eq!(h.view_count(), 0, "chưa có khung nào");
    h.render();
    assert_eq!(
        h.view_count(),
        1,
        "sự kiện đã chuyển cho app phải đánh dấu dựng lại"
    );
}

/// `Woken` lần 1 hẹn một `Notify` và một `Redraw`; `Woken` lần 2 huỷ cả hai và ghi kết quả.
#[derive(Default)]
struct Canceller {
    notify: Option<TimerId>,
    redraw: Option<TimerId>,
    results: Vec<bool>,
    timers_seen: u32,
}

impl Ui for Canceller {
    type Msg = ();

    fn update(&mut self, _: ()) {}

    fn view(&self) -> Element<()> {
        Element::label("c")
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
        match event {
            PlatformEvent::Woken => match (self.notify, self.redraw) {
                (None, None) => {
                    self.notify = Some(cx.set_timer_after(ms(10)).unwrap());
                    self.redraw = Some(cx.request_redraw_after(ms(30)).unwrap());
                }
                (Some(n), Some(r)) => {
                    self.results.push(cx.cancel_timer(n));
                    self.results.push(cx.cancel_timer(r));
                    // Huỷ lần hai: id đã huỷ.
                    self.results.push(cx.cancel_timer(n));
                }
                _ => {}
            },
            PlatformEvent::Timer(_) => self.timers_seen += 1,
            _ => {}
        }
        EventFlow::Continue
    }
}

#[test]
fn cx_cancel_timer_cancels_app_timers_and_pending_frame_timers() {
    let mut h = Harness::new(Canceller::default(), VIEWPORT);
    h.send(PlatformEvent::Woken);
    assert_eq!(h.host().pending_timers(), 2);
    h.send(PlatformEvent::Woken);
    assert_eq!(h.app().results, [true, true, false]);
    assert_eq!(h.host().pending_timers(), 0);
    h.advance(Duration::from_secs(1));
    assert_eq!(h.app().timers_seen, 0, "hẹn đã huỷ không bắn");
    assert_eq!(h.redraw_count(), 0, "hẹn khung đã huỷ không sinh khung");
}

#[test]
fn cx_invalidate_rebuilds_the_view_but_never_requests_a_frame() {
    struct Invalidator;
    impl Ui for Invalidator {
        type Msg = ();
        fn update(&mut self, _: ()) {}
        fn view(&self) -> Element<()> {
            Element::label("i")
        }
        fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
            if matches!(event, PlatformEvent::Woken) {
                cx.invalidate();
            }
            EventFlow::Continue
        }
    }
    let mut h = Harness::new(Invalidator, VIEWPORT);
    h.send(PlatformEvent::Woken);
    assert_eq!(h.redraw_count(), 0, "invalidate không xin khung");
    assert_eq!(h.view_count(), 0);
    assert!(h.host().pending_draw().is_none());
    h.render();
    assert_eq!(h.view_count(), 1, "khung kế tiếp dựng lại view");
}

#[test]
#[should_panic(expected = "không tiến thời gian")]
fn advance_panics_when_the_app_re_arms_a_zero_delay_timer_forever() {
    struct Storm;
    impl Ui for Storm {
        type Msg = ();
        fn update(&mut self, _: ()) {}
        fn view(&self) -> Element<()> {
            Element::label("s")
        }
        fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
            if matches!(event, PlatformEvent::Woken | PlatformEvent::Timer(_)) {
                cx.set_timer_after(Duration::ZERO).unwrap();
            }
            EventFlow::Continue
        }
    }
    let mut h = Harness::new(Storm, VIEWPORT);
    h.send(PlatformEvent::Woken);
    h.advance(ms(1));
}

#[test]
#[should_panic(expected = "làm tràn Instant")]
fn advance_panics_instead_of_silently_stalling_when_the_duration_overflows() {
    let mut h = Harness::new(Counter::default(), VIEWPORT);
    h.advance(Duration::MAX);
}
