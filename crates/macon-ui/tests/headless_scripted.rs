//! U-HARNESS: `UiApp` trên `headless` THẬT của engine với kịch bản input theo thời gian ảo
//! (`macon_ui::testing::{run_scripted, run_scripted_app, click_events}`). Đo chữ bằng font hệ thống thật
//! (`Context::measure_text`), không vẽ (`with_draw(false)`) nên không cần GPU. Thiếu font thì in `SKIPPED`
//! (trừ khi đặt `MACON_REQUIRE_GPU`, khi đó là lỗi), theo mẫu `tests/app_headless.rs`.
//!
//! Đồng hồ ảo: không ngủ, không phụ thuộc đồng hồ tường, nên `duration` không bị thời gian nạp font ăn mất
//! (khác `TimeMode::Real`, xem `changes/FIX-HEADLESS-FLAKE.md`). Mọi khẳng định ở đây về số lần và thứ tự,
//! không có khẳng định nào về thời gian tường; thời gian chỉ in ở `scripted_run_cost` (`#[ignore]`).

use std::sync::Mutex;
use std::time::{Duration, Instant};

use macon_ui::app::{UiApp, UiCx};
use macon_ui::components::Element;
use macon_ui::engine::geometry::{Point, Size};
use macon_ui::engine::input::{ButtonState, Key, Modifiers, NamedKey};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::engine::scheduler::Scheduler;
use macon_ui::engine::{Error, FrameOutcome};
use macon_ui::id::WidgetId;
use macon_ui::runtime::{EventFlow, Ui};
use macon_ui::testing::{ScriptedRun, click_events, run_scripted, run_scripted_app};

const SIZE: Size = Size {
    width: 320.0,
    height: 200.0,
};

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

type Script = Vec<(Duration, PlatformEvent)>;

fn inc_id() -> WidgetId {
    WidgetId::from_keys(["inc"])
}

/// Nút "+1" và một nhãn hiển thị bộ đếm; ghi lại mọi sự kiện nền tảng mà app nhìn thấy.
#[derive(Default)]
struct Counter {
    n: u32,
    /// Sự kiện nền tảng app nhìn thấy, dạng chữ: so được giữa các lần chạy (không có mốc thời gian trong
    /// `PlatformEvent`, nên thứ tự là bằng chứng của thời gian ảo).
    log: Vec<String>,
    /// Hẹn một `Timer` của app sau chừng này khi nhận `Resized` (`None`: không hẹn).
    timer: Option<Duration>,
    /// Giá trị `n` mà mỗi lần `view` đã đọc (nhãn "n = ..." của khung đó), theo thứ tự gọi: bằng chứng cả về
    /// SỐ lần dựng lại lẫn nhãn có phản ánh trạng thái mới. `Mutex` vì `view` nhận `&self`.
    views: Mutex<Vec<u32>>,
}

impl Counter {
    fn view_log(&self) -> Vec<u32> {
        self.views.lock().expect("nhật ký view").clone()
    }
}

impl Ui for Counter {
    type Msg = u32;

    fn update(&mut self, msg: u32) {
        self.n += msg;
    }

    fn view(&self) -> Element<u32> {
        self.views.lock().expect("nhật ký view").push(self.n);
        Element::column(vec![
            Element::button("+1", 1).with_key("inc"),
            Element::label(format!("n = {}", self.n)),
        ])
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
        match event {
            PlatformEvent::Resized { .. } => {
                if let Some(after) = self.timer {
                    cx.set_timer_after(after).expect("hẹn giờ của app");
                }
                self.log.push("resized".into());
            }
            PlatformEvent::Timer(_) => self.log.push("timer".into()),
            PlatformEvent::FocusChanged(on) => self.log.push(format!("focus:{on}")),
            PlatformEvent::Key { .. } => self.log.push("key".into()),
            _ => {}
        }
        EventFlow::Continue
    }
}

/// Thiếu font: panic nếu đặt `MACON_REQUIRE_GPU`, không thì in `SKIPPED` (dòng này là thứ job CI `gpu-linux` đếm
/// để cấm xanh giả; xem `changes/U-HARNESS.md`).
fn skip_missing_font(name: &str, e: &str) {
    assert!(
        std::env::var_os("MACON_REQUIRE_GPU").is_none(),
        "{name}: MACON_REQUIRE_GPU đã đặt nhưng máy không có font hệ thống: {e}"
    );
    eprintln!("SKIPPED: {name}: máy không có font hệ thống ({e})");
}

/// `None` (kèm `SKIPPED`) nếu máy không có font; `MACON_REQUIRE_GPU` đã đặt thì đó là lỗi. Lỗi khác là lỗi test.
fn or_skip<T>(name: &str, result: Result<T, Error>) -> Option<T> {
    match result {
        Ok(v) => Some(v),
        Err(Error::Font(e)) => {
            skip_missing_font(name, &e);
            None
        }
        Err(other) => panic!("{name}: {other}"),
    }
}

fn app(counter: Counter) -> UiApp<Counter> {
    UiApp::new(counter).with_draw(false)
}

/// Phím nhấn rồi nhả, không phím bổ trợ.
fn key_events(at: Duration, key: NamedKey) -> Script {
    [ButtonState::Pressed, ButtonState::Released]
        .into_iter()
        .map(|state| {
            (
                at,
                PlatformEvent::key(Key::Named(key), state, false, Modifiers::default()),
            )
        })
        .collect()
}

/// Tâm nút `inc` trong layout của khung đầu, đo bằng font thật: chạy thăm dò với kịch bản rỗng.
fn probe_button_center(name: &str) -> Option<Point> {
    let mut probe = app(Counter::default());
    or_skip(name, run_scripted_app(&mut probe, SIZE, Vec::new(), ms(10)))?;
    assert!(probe.last_error().is_none(), "{:?}", probe.last_error());
    let rect = probe
        .layout()
        .get(&inc_id())
        .expect("nút `inc` có trong layout")
        .rect;
    assert!(
        rect.size.width > 0.0 && rect.size.height > 0.0,
        "nút phải có kích thước thật: {rect:?}"
    );
    Some(Point::new(
        rect.origin.x + rect.size.width / 2.0,
        rect.origin.y + rect.size.height / 2.0,
    ))
}

#[test]
fn a_scripted_click_on_the_button_counts_once_with_the_real_font() {
    let Some(center) = probe_button_center("click") else {
        return;
    };
    let mut ui = app(Counter::default());
    let Some(stats) = or_skip(
        "click",
        run_scripted_app(&mut ui, SIZE, click_events(ms(5), center), ms(50)),
    ) else {
        return;
    };
    assert_eq!(ui.app().n, 1, "một lần nhấp = một thông điệp");
    assert!(ui.last_error().is_none(), "{:?}", ui.last_error());
    // Đúng hai lần dựng: khung đầu (n = 0) và khung sau nhấp (n = 1, nhãn đã đổi thật). Rê tới và nhấn chỉ
    // đổi hover/nhấn nên không dựng `view`; chỉ lần nhả (thông điệp) mới đánh dấu dựng lại.
    assert_eq!(ui.app().view_log(), [0, 1], "mỗi lần view đọc n hiện tại");
    assert_eq!(stats.views, 2, "{stats:?}");
    // Phiên bản trả app theo giá trị: cùng kết quả.
    let counter = or_skip(
        "click-by-value",
        run_scripted(
            Counter::default(),
            SIZE,
            click_events(ms(5), center),
            ms(50),
        ),
    )
    .expect("đã chạy được ở trên thì chạy được ở đây");
    assert_eq!(counter.n, 1);
}

#[test]
fn a_click_outside_every_widget_changes_nothing() {
    let Some(center) = probe_button_center("miss") else {
        return;
    };
    let far = Point::new(center.x, SIZE.height - 1.0);
    let Some(counter) = or_skip(
        "miss",
        run_scripted(Counter::default(), SIZE, click_events(ms(5), far), ms(50)),
    ) else {
        return;
    };
    assert_eq!(counter.n, 0);
}

#[test]
fn keyboard_activation_goes_through_the_real_loop() {
    // Tab chuyển focus tới nút (widget focus được đầu tiên), Enter kích hoạt nó.
    let mut script = key_events(ms(5), NamedKey::Tab);
    script.extend(key_events(ms(10), NamedKey::Enter));
    let Some(counter) = or_skip(
        "keyboard",
        run_scripted(Counter::default(), SIZE, script, ms(50)),
    ) else {
        return;
    };
    assert_eq!(counter.n, 1);
}

/// Cả kịch bản (nhấp, phím, mất focus, hẹn giờ của app) trả đúng cùng kết quả ở hai lần chạy.
#[test]
fn virtual_time_is_deterministic_across_runs() {
    let Some(center) = probe_button_center("determinism") else {
        return;
    };
    let script = || {
        let mut s = click_events(ms(5), center);
        s.extend(key_events(ms(20), NamedKey::Tab));
        s.push((ms(25), PlatformEvent::FocusChanged(false)));
        s.extend(click_events(ms(40), center));
        s
    };
    let run = || {
        let mut ui = app(Counter {
            timer: Some(ms(30)),
            ..Counter::default()
        });
        let stats = run_scripted_app(&mut ui, SIZE, script(), ms(100));
        let rect = ui.layout().get(&inc_id()).map(|n| n.rect);
        stats.map(|s| (s, ui.app().n, ui.app().log.clone(), rect))
    };
    let Some(first) = or_skip("determinism", run()) else {
        return;
    };
    let second = run().expect("lần hai cùng điều kiện với lần một");
    assert_eq!(first, second);
    assert_eq!(first.1, 2, "hai lần nhấp");
}

/// Giới hạn thời gian THẬT của một ca chạy đồng hồ ảo: rộng đủ cho nạp font trên máy chậm, hẹp hơn nhiều so với
/// thời gian ảo của ca.
const WALL_LIMIT: Duration = Duration::from_secs(60);

/// Chạy `f`; nếu quá `limit` thời gian thật thì in lỗi và thoát tiến trình (một lời gọi đồng bộ đang ngủ thật
/// không thể bị ngắt từ ngoài, nên không dùng được `assert` sau khi trả về). Trả kết quả của `f`.
fn with_wall_clock_limit<T>(name: &'static str, limit: Duration, f: impl FnOnce() -> T) -> T {
    let (done, wait) = std::sync::mpsc::channel::<()>();
    let watchdog = std::thread::spawn(move || {
        if wait.recv_timeout(limit) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
            eprintln!("{name}: quá {limit:?} thời gian thật: runner không chạy đồng hồ ảo?");
            std::process::exit(1);
        }
    });
    let started = Instant::now();
    let out = f();
    // Lỗi gửi chỉ có nghĩa watchdog đã thoát.
    let _ = done.send(());
    watchdog.join().expect("watchdog");
    assert!(
        started.elapsed() < limit,
        "{name}: chạy {:?} thời gian thật",
        started.elapsed()
    );
    out
}

/// Đồng hồ ảo nhảy thẳng tới mốc kế tiếp: kịch bản dài một giờ ảo chạy xong (không ngủ), sự kiện kịch bản và hẹn
/// giờ của app xen nhau đúng thứ tự mốc, và việc có mốc sau `duration` không bao giờ được phát.
#[test]
fn virtual_time_orders_script_events_and_app_timers_and_honours_the_duration() {
    let hour = Duration::from_secs(3600);
    let script: Script = vec![
        (hour / 4, PlatformEvent::FocusChanged(false)),
        (hour * 3 / 4, PlatformEvent::FocusChanged(true)),
        // Sau `duration`: không bao giờ tới app.
        (hour * 2, PlatformEvent::FocusChanged(false)),
    ];
    let mut ui = app(Counter {
        timer: Some(hour / 2),
        ..Counter::default()
    });
    // Nếu runner thoái lui sang thời gian thực, ca này chờ một giờ thật mà vẫn ra đúng thứ tự: chặn bằng đồng hồ
    // thật (rộng đủ cho nạp font), không chỉ bằng assertion sau khi trả về.
    let result = with_wall_clock_limit("virtual-hour", WALL_LIMIT, || {
        run_scripted_app(&mut ui, SIZE, script, hour)
    });
    if or_skip("virtual-hour", result).is_none() {
        return;
    }
    // `FocusChanged` luôn tới app; hẹn giờ 30 phút nằm giữa hai mốc. (`TextInput` không có widget focus thì bị bỏ.)
    assert_eq!(
        ui.app().log,
        ["resized", "focus:false", "timer", "focus:true"],
        "thứ tự theo mốc ảo"
    );
}

#[test]
fn a_script_event_owned_by_the_engine_is_rejected_before_running() {
    // Không cần font: kịch bản bị từ chối trước khi chạy.
    // `TimerId` không dựng được từ ngoài engine; lấy một cái từ `Scheduler` công khai.
    let timer = Scheduler::new()
        .after(Instant::now(), ms(1))
        .expect("hẹn giờ thử");
    for event in [
        PlatformEvent::Woken,
        PlatformEvent::RedrawRequested,
        PlatformEvent::Timer(timer),
        PlatformEvent::Frame(FrameOutcome::ResourceExhausted),
    ] {
        let script: Script = vec![(ms(1), event)];
        let mut ui = app(Counter::default());
        let err = run_scripted_app(&mut ui, SIZE, script, ms(10)).expect_err("phải bị từ chối");
        assert!(matches!(err, Error::InvalidEvent(_)), "{err:?}");
        // Chưa chạy gì: app không nhận cả `Resized` (nhật ký sự kiện rỗng), chưa `view`.
        assert!(ui.app().log.is_empty(), "{:?}", ui.app().log);
        assert_eq!(ui.view_count(), 0, "chưa chạy gì");
        assert!(ui.app().view_log().is_empty());
    }
}

/// Cây `view` trùng khóa: khung đầu lỗi. `run_scripted_app` trả `Ok` và để lỗi ở `last_error`; `run_scripted`
/// (trả `A` theo giá trị, mất `UiApp`) phải trả `Err`, không báo thành công.
#[test]
fn a_frame_build_error_reaches_the_caller_of_run_scripted() {
    struct Dup;
    impl Ui for Dup {
        type Msg = u32;
        fn update(&mut self, _: u32) {}
        fn view(&self) -> Element<u32> {
            Element::column(vec![
                Element::button("a", 1).with_key("k"),
                Element::button("b", 1).with_key("k"),
            ])
        }
    }
    let mut ui = UiApp::new(Dup).with_draw(false);
    let Some(stats) = or_skip(
        "dup-app",
        run_scripted_app(&mut ui, SIZE, Vec::new(), ms(10)),
    ) else {
        return;
    };
    assert!(stats.views >= 1, "{stats:?}");
    assert!(
        matches!(ui.last_error(), Some(macon_ui::app::UiError::Reconcile(_))),
        "{:?}",
        ui.last_error()
    );
    let err = match run_scripted(Dup, SIZE, Vec::new(), ms(10)) {
        Err(Error::Font(e)) => return skip_missing_font("dup-by-value", &e),
        Err(e) => e,
        Ok(_) => panic!("khung lỗi không được báo thành công"),
    };
    assert!(matches!(err, Error::EventLoop(_)), "{err:?}");
    assert!(err.to_string().contains("could not build a frame"), "{err}");
}

/// Hợp đồng chạy lại: input mốc `0` hit-test trên layout CÓ SẴN. `UiApp` mới chưa có layout nên trượt; `UiApp`
/// đã chạy một lần giữ layout và chỉ mục của khung cuối qua `Resized` (kể cả khi `size` đổi) nên trúng.
#[test]
fn input_at_time_zero_hits_the_previous_layout_only_when_rerunning() {
    let Some(center) = probe_button_center("rerun") else {
        return;
    };
    let bigger = Size::new(640.0, 480.0);
    let mut fresh = app(Counter::default());
    if or_skip(
        "rerun-fresh",
        run_scripted_app(
            &mut fresh,
            SIZE,
            click_events(Duration::ZERO, center),
            ms(50),
        ),
    )
    .is_none()
    {
        return;
    }
    assert_eq!(fresh.app().n, 0, "chưa có layout trước khung đầu: trượt");

    let mut reused = app(Counter::default());
    or_skip(
        "rerun-first",
        run_scripted_app(&mut reused, SIZE, Vec::new(), ms(10)),
    )
    .expect("đã chạy được ở trên");
    run_scripted_app(
        &mut reused,
        bigger,
        click_events(Duration::ZERO, center),
        ms(50),
    )
    .expect("lần chạy lại");
    assert_eq!(reused.app().n, 1, "trúng chỉ mục của khung lần trước");
    assert!(reused.last_error().is_none(), "{:?}", reused.last_error());
}

/// Hai nút cùng nhãn (nên cùng kích thước) xếp dọc; `flipped` đổi chỗ chúng. Thông điệp 1 là nút `a`, 2 là `b`.
#[derive(Default)]
struct Swap {
    flipped: bool,
    a: u32,
    b: u32,
}

impl Ui for Swap {
    type Msg = u8;

    fn update(&mut self, msg: u8) {
        match msg {
            1 => self.a += 1,
            _ => self.b += 1,
        }
    }

    fn view(&self) -> Element<u8> {
        let a = Element::button("same", 1).with_key("a");
        let b = Element::button("same", 2).with_key("b");
        Element::column(if self.flipped { vec![b, a] } else { vec![a, b] })
    }
}

/// Input mốc `0` của lượt chạy lại hit-test trên layout CŨ, không phải layout dựng ở khung đầu của lượt đó:
/// sau lượt một, `view` đổi chỗ hai nút nên điểm nhấp cũ nằm trên `a` ở layout cũ nhưng trên `b` ở layout mới.
#[test]
fn a_rerun_click_at_time_zero_lands_on_the_old_layout_button_not_the_new_one() {
    let (a_id, b_id) = (WidgetId::from_keys(["a"]), WidgetId::from_keys(["b"]));
    let mut ui = UiApp::new(Swap::default()).with_draw(false);
    if or_skip(
        "rerun-swap-first",
        run_scripted_app(&mut ui, SIZE, Vec::new(), ms(10)),
    )
    .is_none()
    {
        return;
    }
    let old_a = ui.layout().get(&a_id).expect("nút a").rect;
    let old_b = ui.layout().get(&b_id).expect("nút b").rect;
    let point = Point::new(
        old_a.origin.x + old_a.size.width / 2.0,
        old_a.origin.y + old_a.size.height / 2.0,
    );
    assert!(
        old_a.contains(point) && !old_b.contains(point),
        "{old_a:?} {old_b:?}"
    );

    // Lượt hai: `view` kế tiếp đổi chỗ hai nút. Nhấp mốc 0 (trước khung đầu của lượt) rồi nhấp lại ở 5 ms (sau
    // khung đã dựng với bố cục mới), cùng một điểm.
    ui.app_mut().flipped = true;
    let mut script = click_events(Duration::ZERO, point);
    script.extend(click_events(ms(5), point));
    run_scripted_app(&mut ui, SIZE, script, ms(50)).expect("lượt chạy lại");
    assert!(ui.last_error().is_none(), "{:?}", ui.last_error());
    assert_eq!(
        (ui.app().a, ui.app().b),
        (1, 1),
        "mốc 0 trúng `a` (layout cũ), mốc 5 ms trúng `b` (layout mới)"
    );
    let new_a = ui.layout().get(&a_id).expect("nút a").rect;
    let new_b = ui.layout().get(&b_id).expect("nút b").rect;
    assert!(
        new_b.contains(point) && !new_a.contains(point),
        "layout cuối phải đã đổi chỗ: a={new_a:?} b={new_b:?}"
    );
}

/// Hợp đồng chạy lại: mỗi lượt có engine mới nên `TimerId` đếm lại từ đầu; hẹn giờ nội bộ của UI (hạn nhấp đúp)
/// còn treo ở cuối lượt trước bị bỏ, không thì hẹn giờ đầu tiên của app ở lượt sau trùng id và bị UI nuốt.
#[test]
fn a_rerun_does_not_swallow_an_app_timer_with_a_stale_ui_timer_id() {
    let Some(center) = probe_button_center("rerun-timer") else {
        return;
    };
    let mut ui = app(Counter::default());
    // Lượt một kết thúc (50 ms) trước hạn nhấp đúp (500 ms): hẹn giờ của UI còn treo, mang id 0.
    if or_skip(
        "rerun-timer-first",
        run_scripted_app(&mut ui, SIZE, click_events(ms(5), center), ms(50)),
    )
    .is_none()
    {
        return;
    }
    assert_eq!(ui.app().n, 1);
    // Lượt hai: hẹn giờ đầu tiên của app cũng mang id 0.
    ui.app_mut().timer = Some(ms(30));
    run_scripted_app(&mut ui, SIZE, Vec::new(), ms(100)).expect("lượt chạy lại");
    assert_eq!(
        ui.app().log,
        ["resized", "resized", "timer"],
        "hẹn giờ của app lượt hai phải tới app"
    );
}

/// Cùng hợp đồng, phía chuỗi nhấp: chuỗi nhấp của lượt trước không nối sang lượt sau (đồng hồ ảo bắt đầu lại),
/// và nhấp ở lượt sau không huỷ nhầm hẹn giờ của app có cùng id với hẹn giờ nhấp đúp cũ.
#[test]
fn a_rerun_starts_a_fresh_click_chain_and_keeps_app_timers() {
    let Some(center) = probe_button_center("rerun-chain") else {
        return;
    };
    let mut ui = app(Counter::default());
    if or_skip(
        "rerun-chain-first",
        run_scripted_app(&mut ui, SIZE, click_events(ms(5), center), ms(50)),
    )
    .is_none()
    {
        return;
    }
    assert_eq!(ui.click_count(), 1);
    ui.app_mut().timer = Some(ms(30));
    run_scripted_app(&mut ui, SIZE, click_events(ms(5), center), ms(100)).expect("lượt chạy lại");
    assert_eq!(ui.app().n, 2, "hai lần nhấp, mỗi lượt một");
    assert_eq!(ui.click_count(), 1, "chuỗi nhấp bắt đầu lại ở lượt hai");
    assert_eq!(
        ui.app().log,
        ["resized", "resized", "timer"],
        "nhấp không được huỷ hẹn giờ của app"
    );
}

/// Ngân sách công việc XÁC ĐỊNH (đếm, không đo giờ): số lần `view` đúng bằng số lần trạng thái app đổi thật
/// (cộng khung đầu), không phụ thuộc số lần rê chuột; mỗi sự kiện kịch bản gây tối đa một khung.
#[test]
fn work_is_bounded_by_events_and_frames() {
    let Some(center) = probe_button_center("budget") else {
        return;
    };
    const MOVES: u64 = 300;
    const CLICKS: u64 = 20;
    // Rê tới lui trong nút.
    let moves = || -> Script {
        (0..MOVES)
            .map(|i| {
                let dx = if i % 2 == 0 { 0.0 } else { 1.0 };
                (
                    ms(5) + Duration::from_micros(i * 50),
                    PlatformEvent::PointerMoved {
                        position: Point::new(center.x + dx, center.y),
                    },
                )
            })
            .collect()
    };

    // Chỉ rê: hover đổi đúng một lần (vào nút), không có thông điệp, nên `view` chỉ chạy ở khung đầu. Nếu mỗi lần
    // rê dựng lại `view` thì số này là hàng trăm.
    let mut hover = app(Counter::default());
    let Some(hover_stats) = or_skip(
        "budget-hover",
        run_scripted_app(&mut hover, SIZE, moves(), ms(500)),
    ) else {
        return;
    };
    assert_eq!(hover.app().n, 0);
    assert_eq!(hover_stats.views, 1, "{hover_stats:?}");
    assert_eq!(hover.app().view_log(), [0]);

    // Rê rồi nhấp `CLICKS` lần (mỗi lần một mốc riêng): đúng một lần `view` cho khung đầu và mỗi lần nhấp, và
    // nhãn của từng lần dựng đọc đúng bộ đếm mới (0, 1, ..., CLICKS).
    let mut script = moves();
    for i in 0..CLICKS {
        script.extend(click_events(ms(100 + i * 2), center));
    }
    let scripted = script.len();
    let mut ui = app(Counter::default());
    let Some(stats) = or_skip("budget", run_scripted_app(&mut ui, SIZE, script, ms(500))) else {
        return;
    };
    let ScriptedRun {
        events,
        frames,
        views,
        ..
    } = stats;
    assert_eq!(ui.app().n as u64, CLICKS);
    assert!(ui.last_error().is_none());
    assert_eq!(views as u64, 1 + CLICKS, "{stats:?}");
    assert_eq!(
        ui.app().view_log(),
        (0..=CLICKS as u32).collect::<Vec<_>>(),
        "nhãn mỗi khung phản ánh bộ đếm mới"
    );
    // Mỗi sự kiện kịch bản xin tối đa một khung; thêm khung đầu (từ `Resized`).
    assert!(
        frames <= scripted + 1,
        "{frames} khung cho {scripted} sự kiện kịch bản: {stats:?}"
    );
    assert!(views <= frames, "view tối đa một lần mỗi khung: {stats:?}");
    // Tổng sự kiện phát cho app, theo loại fixture này nhận: `Resized` đầu + mọi sự kiện kịch bản (mốc đều trong
    // `duration`) + khung. Không có `Woken`/`Timer`: app không hẹn giờ, và hẹn giờ nhấp đúp 500 ms của UI (đặt ở mốc
    // <= 138 ms) vượt `duration` 500 ms nên không bao giờ bắn. Đẳng thức này chặn cả hai phía: thêm hay mất sự kiện
    // khi `frames` và `views` giữ nguyên đều làm hỏng nó.
    assert_eq!(events, 1 + scripted + frames, "{stats:?}");
}

/// Chi phí thật của đường headless: thời gian tường để chạy kịch bản dài trên cây `WIDGETS` nút, trừ lượt chạy
/// không có sự kiện (nạp font + khung đầu). CHỈ IN, không khẳng định.
///
/// Chạy: `cargo test --release -p macon-ui --test headless_scripted -- --ignored --nocapture`.
#[test]
#[ignore = "bench: chạy với --release --ignored --nocapture"]
fn scripted_run_cost() {
    const WIDGETS: usize = 1_000;
    const MOVES: u64 = 10_000;
    struct Wide(u32);
    impl Ui for Wide {
        type Msg = u32;
        fn update(&mut self, m: u32) {
            self.0 += m;
        }
        fn view(&self) -> Element<u32> {
            Element::column(
                (0..WIDGETS)
                    .map(|i| Element::button(format!("b{i}"), 1).with_key(format!("b{i}")))
                    .collect(),
            )
        }
    }
    let script = |n: u64| -> Script {
        (0..n)
            .map(|i| {
                (
                    ms(5) + Duration::from_micros(i * 10),
                    PlatformEvent::PointerMoved {
                        position: Point::new(
                            10.0 + (i % 100) as f32,
                            10.0 + ((i * 7) % 3000) as f32,
                        ),
                    },
                )
            })
            .collect()
    };
    let run = |n: u64| {
        let mut ui = UiApp::new(Wide(0)).with_draw(false);
        let t = Instant::now();
        let stats = run_scripted_app(&mut ui, SIZE, script(n), Duration::from_secs(60));
        (t.elapsed(), stats)
    };
    let (base, stats0) = run(0);
    if or_skip("bench", stats0).is_none() {
        return;
    }
    for round in 0..3 {
        let (full, stats) = run(MOVES);
        let stats = stats.expect("đã chạy được ở trên");
        let net = full.saturating_sub(base);
        println!(
            "scripted_run_cost round={round} widgets={WIDGETS} moves={MOVES} base={base:?} full={full:?} \
             net={net:?} per_event={:.2}us events={} frames={} views={}",
            net.as_secs_f64() * 1e6 / MOVES as f64,
            stats.events,
            stats.frames,
            stats.views
        );
    }
}
