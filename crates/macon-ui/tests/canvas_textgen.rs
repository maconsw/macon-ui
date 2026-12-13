//! T-C4 hàng K6 trên engine THẬT (U-TEXTGEN): thế hệ chữ của canvas đi từ `Context::text_generation` qua `UiApp` tới
//! khoá bộ nhớ đệm. Chạy `UiApp` trên `headless` thật với đồng hồ ảo, không vẽ (`with_draw(false)`), nên không cần GPU;
//! cần font hệ thống như `tests/headless_scripted.rs` (thiếu font thì in `SKIPPED`, trừ khi đặt `MACON_REQUIRE_GPU`).
//!
//! Đường đổi font là `Context::set_font_config` thật của engine (một lời gọi thành công luôn tăng thế hệ, kể cả khi cấu
//! hình không đổi; xem `changes/E-TEXTGEN.md` của engine), gọi từ một `App` bọc ngoài `UiApp` ngay trước một `Resized`
//! của kịch bản. Không có host giả nào ở đây: `UiApp` nhận `Context` thật. Hàng K6 ở mức khoá (không cần font) nằm ở
//! `tests/canvas.rs` (`k6_*`, mô hình ngẫu nhiên) và `src/widgets/canvas.rs`.
//!
//! Dùng `Resized` làm "nhịp" vì `UiApp` đáp nó bằng một khung (đánh dấu dựng lại, xin khung) mà cỡ và tỉ lệ không đổi
//! thì các hàng K2–K5, K7 đều đứng yên: chỉ thế hệ chữ còn có thể làm painter chạy lại.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use macon_ui::app::UiApp;
use macon_ui::components::Element;
use macon_ui::engine::Error;
use macon_ui::engine::display_list::{DisplayList, RectPrimitive};
use macon_ui::engine::geometry::Size;
use macon_ui::engine::headless::{HeadlessConfig, HeadlessRunner, InputScript, TimeMode};
use macon_ui::engine::platform::{App, Context, PlatformEvent};
use macon_ui::engine::text::FontConfig;
use macon_ui::runtime::Ui;
use macon_ui::widgets::canvas::{Canvas, CanvasPaint};

const SIZE: Size = Size {
    width: 160.0,
    height: 100.0,
};

/// Một canvas phủ cửa sổ; painter đếm số lần gọi.
struct Doc {
    calls: Arc<AtomicUsize>,
}

impl Ui for Doc {
    type Msg = ();

    fn update(&mut self, _: ()) {}

    fn view(&self) -> Element<()> {
        let calls = Arc::clone(&self.calls);
        Element::canvas(Canvas::new(move |p: &CanvasPaint<'_>| {
            calls.fetch_add(1, Ordering::SeqCst);
            let mut list = DisplayList::new();
            list.push_rect(RectPrimitive::new(p.rect, p.theme.colors.primary));
            list
        }))
    }
}

/// Bọc `UiApp`: trước mỗi `Resized` có thứ tự (từ 1, tính cả `Resized` đầu của engine) nằm trong `bump_before`, đổi
/// font thật; ghi số lần painter đã chạy và thế hệ chữ engine báo sau mỗi `Resized` (sau khi `UiApp` đã xử lý nó và
/// khung của nó đã vẽ: engine phát khung kế tiếp trước sự kiện kịch bản sau).
struct Driver<'a> {
    ui: &'a mut UiApp<Doc>,
    calls: Arc<AtomicUsize>,
    resized: usize,
    bump_before: &'a [usize],
    /// (thế hệ chữ của engine, số lần painter đã chạy) lúc nhận mỗi `Resized`, TRƯỚC khi xử lý nó.
    seen: &'a mut Vec<(u64, usize)>,
}

impl App for Driver<'_> {
    fn event(&mut self, event: PlatformEvent, ctx: &mut Context) {
        if matches!(event, PlatformEvent::Resized { .. }) {
            self.resized += 1;
            if self.bump_before.contains(&self.resized) {
                ctx.set_font_config(FontConfig::default())
                    .expect("cấu hình font mặc định luôn hợp lệ");
            }
            self.seen
                .push((ctx.text_generation(), self.calls.load(Ordering::SeqCst)));
        }
        self.ui.handle(event, ctx);
    }
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// Chạy `resizes` `Resized` (cùng cỡ, cùng tỉ lệ) ở 10, 20, ... ms sau `Resized` đầu của engine. Trả
/// `(seen, calls cuối)`; `None` (kèm `SKIPPED`) nếu máy không có font hệ thống.
fn run(resizes: usize, bump_before: &[usize]) -> Option<(Vec<(u64, usize)>, usize)> {
    let calls = Arc::new(AtomicUsize::new(0));
    let mut ui = UiApp::new(Doc {
        calls: Arc::clone(&calls),
    })
    .with_draw(false);
    let mut script = InputScript::new();
    for n in 1..=resizes {
        script
            .push(
                ms(10 * n as u64),
                PlatformEvent::Resized {
                    size: SIZE,
                    scale_factor: 1.0,
                },
            )
            .expect("sự kiện kịch bản hợp lệ");
    }
    let config = HeadlessConfig::new(SIZE)
        .with_time(TimeMode::Virtual)
        .with_duration(Some(ms(10 * resizes as u64 + 10)));
    let mut seen = Vec::new();
    let result = HeadlessRunner::new(config).with_script(script).run(
        Driver {
            ui: &mut ui,
            calls: Arc::clone(&calls),
            resized: 0,
            bump_before,
            seen: &mut seen,
        },
        |_| {},
    );
    match result {
        Ok(_) => {}
        Err(Error::Font(e)) => {
            assert!(
                std::env::var_os("MACON_REQUIRE_GPU").is_none(),
                "canvas_textgen: MACON_REQUIRE_GPU đã đặt nhưng máy không có font hệ thống: {e}"
            );
            eprintln!("SKIPPED: canvas_textgen: máy không có font hệ thống ({e})");
            return None;
        }
        Err(other) => panic!("canvas_textgen: {other}"),
    }
    assert!(ui.last_error().is_none(), "{:?}", ui.last_error());
    Some((seen, calls.load(Ordering::SeqCst)))
}

/// T-C4 / K6 trên engine thật: đổi thế hệ chữ (`set_font_config`) ⇒ painter chạy lại đúng một lần; không đổi ⇒ không.
#[test]
fn k6_a_real_font_change_runs_the_painter_once_and_idle_resizes_do_not() {
    // Resized 1 (đầu, engine), 2..=6 (kịch bản). Đổi font ngay trước 3 và 5.
    let Some((seen, calls)) = run(5, &[3, 5]) else {
        return;
    };
    assert_eq!(seen.len(), 6, "{seen:?}");
    let generation = |n: usize| seen[n - 1].0;
    // Thế hệ của engine thật khớp những gì ta làm: đứng yên ở nhịp thường, tăng ở nhịp có đổi font.
    assert_eq!(
        generation(1),
        generation(2),
        "không ai đổi font giữa 1 và 2"
    );
    assert!(generation(3) > generation(2), "set_font_config tăng thế hệ");
    assert_eq!(generation(3), generation(4));
    assert!(generation(5) > generation(4));
    // Số lần painter đã chạy TRƯỚC khi mỗi `Resized` được xử lý (khung của `Resized` trước đã vẽ xong): 1 lần ở khung
    // đầu; `Resized` 2 không đổi gì nên không thêm; font đổi ở 3 thì khung của nó chạy painter (thấy ở 4); 4 không
    // thêm; font đổi ở 5 thì khung của nó chạy painter (thấy ở 6).
    let calls_before: Vec<usize> = seen.iter().map(|s| s.1).collect();
    assert_eq!(calls_before, [0, 1, 1, 2, 2, 3], "{seen:?}");
    assert_eq!(
        calls, 3,
        "đúng một lần cho mỗi lần đổi font, một lần cho khung đầu"
    );
}

/// Không đổi font ⇒ chỉ khung đầu chạy painter, dù có nhiều khung (mỗi `Resized` cùng cỡ là một khung dựng lại).
#[test]
fn k6_without_a_font_change_the_painter_runs_once() {
    let Some((seen, calls)) = run(4, &[]) else {
        return;
    };
    let first = seen[0].0;
    assert!(
        seen.iter().all(|s| s.0 == first),
        "thế hệ phải đứng yên: {seen:?}"
    );
    assert_eq!(calls, 1);
}
