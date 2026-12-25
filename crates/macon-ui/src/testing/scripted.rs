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
    /// Số sự kiện engine thực sự chuyển tới `UiApp` trong lượt này (mỗi lần `App::event`): `Resized` đầu, các sự
    /// kiện kịch bản có mốc không quá `duration` (sự kiện mốc sau đó không bao giờ được phát nên không đếm),
    /// `Timer`, `Woken`, `ClipboardText`, `RedrawRequested`: cùng tập mà `max_events` của engine đếm.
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

/// Experimental: Chạy `app` (đã bọc) trên `headless` thật, đồng hồ ảo (`TimeMode::Virtual`: không ngủ, xác
/// định), tới mốc `duration` hoặc tới khi app `exit`, phát `script` đúng mốc. App được mượn nên sau khi chạy
/// còn đọc được layout, runtime, `view_count`, `last_error`. Có thể gọi lại trên cùng `app` (mỗi lần gửi
/// `Resized` đầu); hợp đồng giữa hai lượt ở đoạn "Chạy lại" dưới đây.
///
/// Mọi lỗi trước khi engine giao sự kiện đầu tiên (kịch bản không hợp lệ, `Error::Font`, `Error::Budget` do
/// tràn mốc) trả về mà KHÔNG đổi `app`: hẹn giờ UI và chuỗi nhấp của lượt trước còn nguyên.
///
/// Lỗi dựng khung (`UiError`) KHÔNG làm hàm này trả `Err`: khung lỗi giữ nguyên cây và layout tốt cuối, lỗi
/// nằm ở [`UiApp::last_error`] (của lần dựng gần nhất) để người gọi tự kiểm; [`run_scripted`] thì trả `Err`.
///
/// `script` là các cặp (mốc tính từ lúc bắt đầu, sự kiện); sự kiện do engine sở hữu (`RedrawRequested`,
/// `Woken`, `Timer`, `Frame`) bị từ chối bằng `Error::InvalidEvent` TRƯỚC khi chạy. Sự kiện kịch bản có mốc
/// `0` được phát trước khung đầu của lần chạy nên hit-test trên layout và chỉ mục input CÓ SẴN: với `app`
/// mới thì chưa có gì (input không trúng widget nào), nên đặt mốc `> 0` cho input vào widget. Chạy lại một
/// `app` đã có layout thì layout và chỉ mục của khung cuối lần chạy trước còn nguyên qua `Resized` (nó chỉ
/// đánh dấu dựng lại và xin khung), nên input mốc `0` hit-test trên layout CŨ đó, không phải layout ở `size`
/// mới. Muốn lượt chạy sạch thì dùng `UiApp` mới. Sự kiện có mốc sau `duration` không bao giờ được phát.
///
/// # Chạy lại
/// Mỗi lượt có engine, đồng hồ ảo và bộ hẹn giờ mới (`TimerId` đếm lại từ đầu). Giữ qua lượt: trạng thái app,
/// layout, chỉ mục input, state widget (focus, nhấn, hover), `view_count`, `last_error`. Bỏ ở đầu lượt: hẹn
/// giờ nội bộ của UI (hạn nhấp đúp) đang treo và chuỗi nhấp gắn với nó, nên lần nhấp đầu của lượt sau đếm lại
/// từ 1 (`click_count`). Hẹn giờ của chính app (`Timer` đã hẹn qua `UiCx`) cũng mất cùng engine cũ: app không
/// được giữ `TimerId` của lượt trước, và hẹn giờ đang treo ở cuối lượt trước không bao giờ bắn.
///
/// Vẽ thật chỉ khi `app` để `with_draw(true)` (mặc định của `UiApp::new`); khi đó cần adapter GPU. Test không
/// GPU dùng `UiApp::new(..).with_draw(false)`.
///
/// # Errors
/// `Error::Font` khi máy không có font hệ thống; `Error::InvalidEvent` khi kịch bản có sự kiện không hợp lệ (trước hết là sự kiện do engine sở hữu);
/// `Error::Budget` khi kịch bản có quá `MAX_SCRIPT_EVENTS` sự kiện, khi mốc tràn `Instant`, hoặc khi lượt chạy phát cho
/// app nhiều hơn `max_events` sự kiện (app tự xin khung hay tự hẹn giờ mãi). Hàm này **không cho đặt** `max_events`:
/// nó dùng giá trị mặc định `DEFAULT_MAX_EVENTS` (1 000 000) của `HeadlessConfig::new`; mỗi sự kiện kịch bản, `Resized`
/// đầu, `Timer`, `Woken`, khung và `ClipboardText` tính một (cùng cách đếm với [`ScriptedRun::events`]);
/// `Error::InvalidSize` khi `size` không hợp lệ.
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
/// Như [`run_scripted_app`]; thêm nữa, nếu lần dựng khung gần nhất lỗi (`UiApp::last_error`, ví dụ cây `view`
/// trùng khóa) thì trả `Error::EventLoop` mang chữ của `UiError`: `engine::Error` không có biến thể riêng cho
/// lỗi UI và chữ ký theo đặc tả 4.16 giữ nguyên. Cần kiểu lỗi chính xác thì dùng [`run_scripted_app`].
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
