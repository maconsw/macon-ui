//! Chạy một [`UiApp`] trên `headless` THẬT của engine với kịch bản input theo thời gian ảo: cùng vòng lặp,
//! `Context`, hẹn giờ và `Proxy` như đường cửa sổ, nhưng không cửa sổ và (với [`UiApp::with_draw`]`(false)`)
//! không GPU. Đo chữ bằng `Context::measure_text` thật nên cần font hệ thống; thiếu font thì chạy trả
//! `Error::Font` (test in `SKIPPED`, trừ khi đặt `MACON_REQUIRE_GPU`).
//!
//! Dùng thẳng `HeadlessRunner::with_script` của engine (E-HEADLESS-INPUT), không có lớp bọc hẹn giờ riêng.
//! Khác [`Harness`](crate::testing::Harness) (CPU thuần, `FakeHost`, `FixedAdvanceMeasure`): ở đây chữ đo bằng
//! font thật nên cỡ nút và toạ độ phụ thuộc font máy; test nên tính toạ độ từ layout của một lượt chạy
//! thăm dò (kịch bản rỗng) thay vì cứng số.

use std::time::Duration;

use crate::app::UiApp;
use crate::engine::Error;
use crate::engine::geometry::{Point, Size};
use crate::engine::headless::{HeadlessConfig, HeadlessRunner, InputScript, TimeMode};
use crate::engine::input::{ButtonState, PointerButton};
use crate::engine::platform::{App, Context, PlatformEvent};
use crate::runtime::Ui;

/// Experimental: Figures from one [`run_scripted_app`] run, countable and deterministic (not wall-clock time): used as
/// a work budget in tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct ScriptedRun {
    /// Number of events the engine actually delivered to `UiApp` in this run (each `App::event`): the first `Resized`,
    /// script events timed no later than `duration` (later ones are never emitted so not counted),
    /// `Timer`, `Woken`, `ClipboardText`, `RedrawRequested`: the same set the engine's `max_events` counts.
    pub events: usize,
    /// Number of frames (`RedrawRequested`) emitted.
    pub frames: usize,
    /// Number of times `Ui::view` was called in this run.
    pub views: usize,
}

/// Bọc `&mut UiApp` để đếm số liệu; mượn thay vì lấy quyền sở hữu nên lấy lại app sau khi chạy không cần
/// `Arc<Mutex<_>>` (`HeadlessRunner::run` nhận `impl App`, không đòi `'static`).
struct Counting<'a, A: Ui>
where
    A::Msg: Clone + 'static,
{
    app: &'a mut UiApp<A>,
    events: &'a mut usize,
    frames: &'a mut usize,
}

impl<A: Ui> App for Counting<'_, A>
where
    A::Msg: Clone + 'static,
{
    fn event(&mut self, event: PlatformEvent, ctx: &mut Context) {
        if *self.events == 0 {
            // Sự kiện đầu tiên engine giao (`Resized`): mọi lỗi khởi tạo của engine (font, tràn mốc) đã qua, nên
            // chỉ từ đây lượt chạy mới đổi `UiApp`; lỗi trước đó để nguyên hẹn giờ và chuỗi nhấp của nó.
            self.app.begin_rerun();
        }
        *self.events += 1;
        if matches!(event, PlatformEvent::RedrawRequested) {
            *self.frames += 1;
        }
        self.app.handle(event, ctx);
    }
}

/// Dựng [`InputScript`] từ danh sách; lỗi (sự kiện do engine sở hữu, hoặc quá `MAX_SCRIPT_EVENTS` sự kiện) trả về trước khi chạy.
fn build_script(script: Vec<(Duration, PlatformEvent)>) -> Result<InputScript, Error> {
    let mut out = InputScript::new();
    for (at, event) in script {
        out.push(at, event)?;
    }
    Ok(out)
}

/// Experimental: Runs `app` (wrapped) on the real `headless` with a virtual clock (`TimeMode::Virtual`: no sleeping,
/// deterministic), up to time `duration` or until the app calls `exit`, emitting `script` at the right times. The app
/// is borrowed so layout, runtime, `view_count`, `last_error` can still be read after the run. Can be called again on
/// the same `app` (each sends the first `Resized`); the contract between two runs is in the "Rerunning" section below.
///
/// All errors before the engine delivers the first event (invalid script, `Error::Font`, `Error::Budget` due to time
/// overflow) return WITHOUT changing `app`: the previous run's UI timers and click chain are intact.
///
/// Frame build errors (`UiError`) do NOT make this function return `Err`: a failed frame keeps the last good tree and
/// layout, the error is in [`UiApp::last_error`] (of the latest build) for the caller to check; [`run_scripted`] does
/// return `Err`.
///
/// `script` is pairs of (time from start, event); events owned by the engine (`RedrawRequested`, `Woken`, `Timer`,
/// `Frame`) are rejected with `Error::InvalidEvent` BEFORE running. Script events timed `0` are emitted before the
/// run's first frame so they hit-test on the EXISTING layout and input index: with a new `app` there is nothing yet
/// (input hits no widget), so give input aimed at widgets a time `> 0`. When rerunning an `app` with a layout, the
/// layout and index of the previous run's last frame survive the `Resized` (it only marks for rebuild and requests a
/// frame), so time-`0` input hit-tests on that OLD layout, not the layout at the new `size`. For a clean run use a new
/// `UiApp`. Events timed after `duration` are never emitted.
///
/// # Rerunning
/// Each run has a new engine, virtual clock and timer scheduler (`TimerId` counts from the start again). Kept across
/// runs: app state, layout, input index, widget state (focus, pressed, hover), `view_count`, `last_error`. Dropped at
/// the start of a run: pending internal UI timers (double-click deadline) and the click chain tied to them, so the
/// first click of the next run counts from 1 again (`click_count`). The app's own timers (`Timer` scheduled via `UiCx`)
/// are also lost with the old engine: the app must not keep a previous run's `TimerId`, and a timer pending at the end
/// of the previous run never fires.
///
/// Real painting only when `app` is left at `with_draw(true)` (the `UiApp::new` default); that needs a GPU adapter.
/// Tests without a GPU use `UiApp::new(..).with_draw(false)`.
///
/// # Errors
/// `Error::Font` when the machine has no system fonts; `Error::InvalidEvent` when the script has an invalid event
/// (first of all engine-owned events);
/// `Error::Budget` when the script has more than `MAX_SCRIPT_EVENTS` events, when a time overflows `Instant`, or when
/// the run emits more than `max_events` events to the app (the app requests frames or sets timers forever). This
/// function **does not let you set** `max_events`: it uses the `HeadlessConfig::new` default `DEFAULT_MAX_EVENTS`
/// (1,000,000); each script event, the first `Resized`, `Timer`, `Woken`, frame and `ClipboardText` counts as one (the
/// same counting as [`ScriptedRun::events`]);
/// `Error::InvalidSize` when `size` is invalid.
pub fn run_scripted_app<A: Ui>(
    app: &mut UiApp<A>,
    size: Size,
    script: Vec<(Duration, PlatformEvent)>,
    duration: Duration,
) -> Result<ScriptedRun, Error>
where
    A::Msg: Clone + 'static,
{
    let script = build_script(script)?;
    let config = HeadlessConfig::new(size)
        .with_time(TimeMode::Virtual)
        .with_duration(Some(duration));
    let views_before = app.view_count();
    let (mut events, mut frames) = (0, 0);
    HeadlessRunner::new(config).with_script(script).run(
        Counting {
            app: &mut *app,
            events: &mut events,
            frames: &mut frames,
        },
        |_| {},
    )?;
    Ok(ScriptedRun {
        events,
        frames,
        views: app.view_count() - views_before,
    })
}

/// Experimental: Runs `app` on the real `headless` with an input script in virtual time then returns the app for state
/// checks. Wraps the app with `UiApp::new(app).with_draw(false)` (no GPU). See [`run_scripted_app`] for the timing and
/// error rules; use that function if you need layout or figures.
///
/// # Errors
/// As [`run_scripted_app`]; additionally, if the latest frame build failed (`UiApp::last_error`, e.g. a `view` tree
/// with duplicate keys) it returns `Error::EventLoop` carrying the `UiError` text: `engine::Error` has no dedicated
/// variant for UI errors and the signature per spec 4.16 is kept. For the exact error type use [`run_scripted_app`].
pub fn run_scripted<A: Ui + 'static>(
    app: A,
    size: Size,
    script: Vec<(Duration, PlatformEvent)>,
    duration: Duration,
) -> Result<A, Error>
where
    A::Msg: Clone + 'static,
{
    let mut app = UiApp::new(app).with_draw(false);
    run_scripted_app(&mut app, size, script, duration)?;
    // `into_app` bỏ phần còn lại của `UiApp`, kể cả `last_error`: báo trước khi bỏ, không để khung lỗi thành `Ok`.
    if let Some(e) = app.last_error() {
        return Err(Error::EventLoop(format!(
            "UiApp could not build a frame: {e}"
        )));
    }
    Ok(app.into_app())
}

/// Experimental: The three events of one primary-button click at `position` with the same time `at`: move, press,
/// release (like [`Harness::click_at`](crate::testing::Harness::click_at)). Append to a [`run_scripted`] script.
pub fn click_events(at: Duration, position: Point) -> Vec<(Duration, PlatformEvent)> {
    let button = |state| PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state,
        position,
    };
    vec![
        (at, PlatformEvent::PointerMoved { position }),
        (at, button(ButtonState::Pressed)),
        (at, button(ButtonState::Released)),
    ]
}
