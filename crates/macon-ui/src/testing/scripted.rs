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

/// Experimental: Số liệu của một lần chạy [`run_scripted_app`], đếm được và xác định (không phải thời gian
/// tường): dùng làm ngân sách công việc trong test.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct ScriptedRun {
    /// Số sự kiện đã phát cho app (kể cả `Resized` đầu, mọi sự kiện kịch bản, `Timer`, `Woken`,
    /// `RedrawRequested`).
    pub events: usize,
    /// Số khung (`RedrawRequested`) đã phát.
    pub frames: usize,
    /// Số lần `Ui::view` được gọi trong lần chạy này.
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
        *self.events += 1;
        if matches!(event, PlatformEvent::RedrawRequested) {
            *self.frames += 1;
        }
        self.app.handle(event, ctx);
    }
}

/// Dựng [`InputScript`] từ danh sách; lỗi (sự kiện do engine sở hữu, vượt trần) trả về trước khi chạy.
fn build_script(script: Vec<(Duration, PlatformEvent)>) -> Result<InputScript, Error> {
    let mut out = InputScript::new();
    for (at, event) in script {
        out.push(at, event)?;
    }
    Ok(out)
}

/// Experimental: Chạy `app` (đã bọc) trên `headless` thật, đồng hồ ảo (`TimeMode::Virtual`: không ngủ, xác
/// định), tới mốc `duration` hoặc tới khi app `exit`, phát `script` đúng mốc. App được mượn nên sau khi chạy
/// còn đọc được layout, runtime, `view_count`, `last_error`. Có thể gọi lại trên cùng `app` (mỗi lần gửi
/// `Resized` đầu).
///
/// `script` là các cặp (mốc tính từ lúc bắt đầu, sự kiện); sự kiện do engine sở hữu (`RedrawRequested`,
/// `Woken`, `Timer`, `Frame`) bị từ chối bằng `Error::InvalidEvent` TRƯỚC khi chạy. Sự kiện kịch bản có mốc
/// `0` được phát trước khung đầu nên chưa có layout để hit-test: đặt mốc `> 0` cho input vào widget. Sự kiện
/// có mốc sau `duration` không bao giờ được phát.
///
/// Vẽ thật chỉ khi `app` để `with_draw(true)` (mặc định của `UiApp::new`); khi đó cần adapter GPU. Test không
/// GPU dùng `UiApp::new(..).with_draw(false)`.
///
/// # Errors
/// `Error::Font` khi máy không có font hệ thống; `Error::InvalidEvent`/`Error::Budget` khi kịch bản không
/// hợp lệ hoặc vượt `max_events`; `Error::InvalidSize` khi `size` không hợp lệ.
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

/// Experimental: Chạy `app` trên `headless` thật với kịch bản input theo thời gian ảo rồi trả lại app để
/// kiểm trạng thái. Bọc app bằng `UiApp::new(app).with_draw(false)` (không GPU). Xem [`run_scripted_app`] cho
/// quy tắc mốc và lỗi; cần layout hay số liệu thì dùng hàm đó.
///
/// # Errors
/// Như [`run_scripted_app`].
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
    Ok(app.into_app())
}

/// Experimental: Ba sự kiện của một lần nhấp nút chính tại `position` cùng mốc `at`: rê tới, nhấn, nhả (như
/// [`Harness::click_at`](crate::testing::Harness::click_at)). Nối vào kịch bản của [`run_scripted`].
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
