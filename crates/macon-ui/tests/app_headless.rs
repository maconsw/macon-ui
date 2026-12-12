//! `UiApp` trên `headless::run` thật (không vẽ, thời gian ảo): chứng minh `impl UiHost for Context` dùng
//! được trong vòng lặp của engine và `Proxy` từ luồng nền đánh thức app. Cần font hệ thống (thiếu thì in
//! `SKIPPED`, trừ khi đặt `MACON_REQUIRE_GPU`); không cần GPU vì `with_draw(false)`.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use macon_ui::app::{UiApp, UiCx};
use macon_ui::components::Element;
use macon_ui::engine::Error;
use macon_ui::engine::geometry::Size;
use macon_ui::engine::headless::{self, HeadlessConfig, TimeMode};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::runtime::{EventFlow, Ui};

/// Nhật ký chia sẻ với test (app bị `headless::run` lấy mất quyền sở hữu).
type Log = Arc<Mutex<Vec<String>>>;

/// App lấy `Proxy` ở `Resized`, nhờ luồng nền đánh thức, rồi thoát khi nhận `Woken`.
struct WakeApp {
    log: Log,
}

impl Ui for WakeApp {
    type Msg = ();

    fn update(&mut self, _: ()) {}

    fn view(&self) -> Element<()> {
        Element::column(vec![Element::label("headless")])
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
        self.log.lock().unwrap().push(format!("{event:?}"));
        match event {
            PlatformEvent::Resized { .. } => {
                let proxy = cx.proxy().expect("Context luôn có Proxy");
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(50));
                    proxy.wake().unwrap();
                });
            }
            PlatformEvent::Woken => cx.exit(),
            _ => {}
        }
        EventFlow::Continue
    }
}

fn config() -> HeadlessConfig {
    HeadlessConfig::new(Size::new(320.0, 200.0)).with_time(TimeMode::Virtual)
}

/// Chạy; `None` nếu máy không có font (CI đặt `MACON_REQUIRE_GPU` thì là lỗi).
fn run_or_skip(app: impl macon_ui::engine::platform::App) -> Option<()> {
    match headless::run(config(), app, |_| panic!("app này không được vẽ")) {
        Ok(()) => Some(()),
        Err(Error::Font(e)) => {
            assert!(
                std::env::var_os("MACON_REQUIRE_GPU").is_none(),
                "MACON_REQUIRE_GPU đã đặt nhưng máy không có font hệ thống: {e}"
            );
            eprintln!("SKIPPED: máy không có font hệ thống ({e})");
            None
        }
        Err(other) => panic!("{other}"),
    }
}

#[test]
fn proxy_wake_from_a_background_thread_reaches_the_app_hook() {
    let log: Log = Arc::default();
    let app = UiApp::new(WakeApp { log: log.clone() }).with_draw(false);
    if run_or_skip(app).is_none() {
        return;
    }
    let log = log.lock().unwrap();
    assert!(
        log.first().is_some_and(|e| e.starts_with("Resized")),
        "{log:?}"
    );
    assert!(log.iter().any(|e| e == "Woken"), "{log:?}");
}

#[test]
fn ui_app_runs_the_whole_pipeline_on_the_real_context_without_drawing() {
    /// Đếm `view` và thoát sau khung đầu.
    struct OneFrame {
        views: Arc<Mutex<u32>>,
    }
    impl Ui for OneFrame {
        type Msg = ();
        fn update(&mut self, _: ()) {}
        fn view(&self) -> Element<()> {
            *self.views.lock().unwrap() += 1;
            Element::column(vec![Element::label("một khung")])
        }
        fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
            if matches!(event, PlatformEvent::Woken) {
                cx.exit();
            }
            EventFlow::Continue
        }
    }
    let views = Arc::new(Mutex::new(0));
    // Cuối cùng một luồng đánh thức để vòng lặp thoát: dùng hẹn giờ qua wrapper `App`.
    struct Wrapper<A: Ui>(UiApp<A>)
    where
        A::Msg: Clone + 'static;
    impl<A: Ui> macon_ui::engine::platform::App for Wrapper<A>
    where
        A::Msg: Clone + 'static,
    {
        fn event(&mut self, event: PlatformEvent, ctx: &mut macon_ui::engine::platform::Context) {
            if matches!(event, PlatformEvent::RedrawRequested) {
                let proxy = ctx.proxy();
                std::thread::spawn(move || {
                    let _ = proxy.wake();
                });
            }
            self.0.handle(event, ctx);
        }
    }
    let app = Wrapper(
        UiApp::new(OneFrame {
            views: views.clone(),
        })
        .with_draw(false),
    );
    if run_or_skip(app).is_none() {
        return;
    }
    assert_eq!(*views.lock().unwrap(), 1, "đúng một lần dựng view");
}
