//! `UiApp` trên `headless::run` thật (không vẽ, đồng hồ thật, KHÔNG có thời hạn): chứng minh `impl UiHost for
//! Context` dùng được trong vòng lặp của engine và `Proxy` từ luồng nền đánh thức app. Cần font hệ thống (thiếu
//! thì in `SKIPPED`, trừ khi đặt `MACON_REQUIRE_GPU`); không cần GPU vì `with_draw(false)`.
//!
//! Tất định, không phụ thuộc đồng hồ tường: luồng đánh thức chỉ được tạo trong callback của app (app đã chạy
//! trong vòng lặp, `Proxy` chưa đóng) và gọi `wake` ngay; app chỉ `exit` khi nhận `Woken`, và không có
//! `duration` nên vòng lặp chỉ dừng qua `exit`. Vì vậy `wake` luôn tới trước `Proxy::close` và `Woken` luôn
//! được phát. (Trước đây có `duration` 20 s: engine tính mốc hết hạn TRƯỚC khi nạp font hệ thống, nên khi nạp
//! font chậm quá 20 s, như đã gặp trên Windows CI, vòng lặp bắt đầu khi đã quá hạn: chỉ còn `Resized` được
//! phát, khung và `Woken` có mốc sau hạn bị bỏ, và `wake` 50 ms sau gặp `Proxy` đã đóng.)

use std::io::Write as _;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use macon_ui::app::{UiApp, UiCx};
use macon_ui::components::Element;
use macon_ui::engine::Error;
use macon_ui::engine::geometry::Size;
use macon_ui::engine::headless::{self, HeadlessConfig, TimeMode};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::engine::scheduler::Proxy;
use macon_ui::runtime::{EventFlow, Ui};

/// Nhật ký chia sẻ với test (app bị `headless::run` lấy mất quyền sở hữu).
type Log = Arc<Mutex<Vec<String>>>;

/// Các luồng đánh thức đang chạy; test join chúng để lỗi `wake` hoặc panic của luồng nền thành lỗi test.
type Wakers = Arc<Mutex<Vec<JoinHandle<Result<(), String>>>>>;

/// Chỉ để phát hiện TREO (wake bị mất trong engine), không quyết định đỗ/trượt: chạy xong thì canh gác thoát
/// ngay. Không dùng `HeadlessConfig::duration` cho việc này vì hạn đó tính cả lúc nạp font (xem đầu tệp).
const HANG_LIMIT: Duration = Duration::from_secs(300);

/// Đánh thức vòng lặp từ một luồng nền. Chỉ gọi trong callback của app: khi đó vòng lặp đang chạy nên
/// `Proxy` chưa đóng, và app chưa thể thoát trước khi nhận `Woken` này. Kết quả của `wake` trả qua
/// `JoinHandle`.
fn spawn_waker(proxy: Proxy, wakers: &Wakers) {
    let handle = std::thread::spawn(move || proxy.wake().map_err(|e| format!("{e:?}")));
    wakers.lock().unwrap().push(handle);
}

/// Join mọi luồng đánh thức; panic (kèm thông điệp) nếu luồng panic hoặc `proxy.wake()` lỗi.
fn join_wakers(wakers: &Wakers) {
    let handles = std::mem::take(&mut *wakers.lock().unwrap());
    for handle in handles {
        let result = handle.join().expect("luồng đánh thức đã panic");
        if let Err(e) = result {
            panic!("proxy.wake() từ luồng nền lỗi: {e}");
        }
    }
}

/// App lấy `Proxy` ở `Resized`, nhờ luồng nền đánh thức, rồi thoát khi nhận `Woken`.
struct WakeApp {
    log: Log,
    wakers: Wakers,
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
                spawn_waker(proxy, &self.wakers);
            }
            PlatformEvent::Woken => cx.exit(),
            _ => {}
        }
        EventFlow::Continue
    }
}

/// Không có `duration`: vòng lặp chỉ dừng khi app gọi `exit` (sau `Woken`), không bao giờ do đồng hồ.
fn config() -> HeadlessConfig {
    HeadlessConfig::new(Size::new(320.0, 200.0))
        .with_time(TimeMode::Real)
        .with_duration(None)
}

/// Canh gác treo: quá [`HANG_LIMIT`] mà `run` chưa trả về thì in lý do ra stderr thật (bỏ qua phần chụp
/// output của test) và kết thúc tiến trình với mã lỗi, thay vì để CI treo. Thả `Sender` trả về (khi chạy
/// xong) làm luồng canh gác thoát ngay.
fn spawn_hang_guard(name: &'static str) -> (mpsc::Sender<()>, JoinHandle<()>) {
    let (done, finished) = mpsc::channel::<()>();
    let guard = std::thread::spawn(move || {
        if let Err(RecvTimeoutError::Timeout) = finished.recv_timeout(HANG_LIMIT) {
            let _ = writeln!(
                std::io::stderr(),
                "{name}: headless::run chưa trả về sau {HANG_LIMIT:?}: Woken không tới app (wake bị mất?)"
            );
            std::process::exit(101);
        }
    });
    (done, guard)
}

/// Chạy; `None` nếu máy không có font (CI đặt `MACON_REQUIRE_GPU` thì là lỗi).
fn run_or_skip(name: &'static str, app: impl macon_ui::engine::platform::App) -> Option<()> {
    let (done, guard) = spawn_hang_guard(name);
    let result = headless::run(config(), app, |_| panic!("app này không được vẽ"));
    drop(done);
    guard.join().expect("luồng canh gác treo đã panic");
    match result {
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
    let wakers: Wakers = Arc::default();
    let app = UiApp::new(WakeApp {
        log: log.clone(),
        wakers: wakers.clone(),
    })
    .with_draw(false);
    if run_or_skip("proxy_wake", app).is_none() {
        return;
    }
    join_wakers(&wakers);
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
    // Kết quả thật của pipeline, chụp sau mỗi `RedrawRequested` (app bị `headless::run` lấy mất quyền sở hữu):
    // `(view_count, số nút layout, lỗi dựng/vẽ)`. `view_count` tăng TRƯỚC `reconcile` và `layout` nên chỉ
    // đếm `view` thì không chứng minh được khung dựng thành công.
    type Snapshot = Option<(usize, usize, Option<String>)>;
    let frame: Arc<Mutex<Snapshot>> = Arc::default();
    // Cuối cùng một luồng đánh thức để vòng lặp thoát: dùng hẹn giờ qua wrapper `App`.
    struct Wrapper<A: Ui>(UiApp<A>, Wakers, bool, Arc<Mutex<Snapshot>>)
    where
        A::Msg: Clone + 'static;
    impl<A: Ui> macon_ui::engine::platform::App for Wrapper<A>
    where
        A::Msg: Clone + 'static,
    {
        fn event(&mut self, event: PlatformEvent, ctx: &mut macon_ui::engine::platform::Context) {
            // Chỉ đánh thức một lần: sau `exit` một `wake` thứ hai có thể lỗi hợp lệ. Đánh thức ở khung đầu
            // nên `Woken` (và `exit`) luôn tới sau khung đó.
            if matches!(event, PlatformEvent::RedrawRequested) && !self.2 {
                self.2 = true;
                spawn_waker(ctx.proxy(), &self.1);
            }
            let redraw = matches!(event, PlatformEvent::RedrawRequested);
            self.0.handle(event, ctx);
            if redraw {
                // `paint` luôn chạy trong khung này và lỗi của nó cũng vào `last_error`: `None` nghĩa là
                // view → reconcile → layout → paint đều thành công. (`with_draw(false)` nên không có
                // `DisplayList` để kiểm.)
                *self.3.lock().unwrap() = Some((
                    self.0.view_count(),
                    self.0.layout().len(),
                    self.0.last_error().map(ToString::to_string),
                ));
            }
        }
    }
    let wakers: Wakers = Arc::default();
    let app = Wrapper(
        UiApp::new(OneFrame {
            views: views.clone(),
        })
        .with_draw(false),
        wakers.clone(),
        false,
        frame.clone(),
    );
    if run_or_skip("whole_pipeline", app).is_none() {
        return;
    }
    join_wakers(&wakers);
    assert_eq!(*views.lock().unwrap(), 1, "đúng một lần dựng view");
    let frame = frame.lock().unwrap().clone().expect("chưa có khung nào");
    // Cột + nhãn: reconcile đã dựng id và layout đã đặt cả hai nút.
    assert_eq!(frame, (1, 2, None), "pipeline phải dựng khung không lỗi");
}
