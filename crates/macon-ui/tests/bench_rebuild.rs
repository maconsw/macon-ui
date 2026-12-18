//! Bench thời gian một khung có dựng lại (`view → reconcile → layout`, rồi `paint`) của `UiApp` thật trên cây
//! 10.000 widget, so với khung chỉ vẽ (không dựng lại) của cùng cây. Chỉ dùng API công khai nên chạy được trên cả
//! bản trước lẫn bản sau một thay đổi của đường dựng lại (số TRƯỚC/SAU ghi ở `changes/`).
//!
//! Thời gian CHỈ được in, không bao giờ assert (máy đo khác nhau). Chạy:
//! `cargo test --release -p macon-ui --test bench_rebuild -- --ignored --nocapture`.
//!
//! Ba loại khung đo trên mỗi hình dạng cây:
//! - `paint`: `RedrawRequested` không có đánh dấu dựng lại (chỉ `paint` và `draw`);
//! - `rebuild_same`: thông điệp đổi trạng thái app nhưng cây `view` giữ nguyên, rồi `RedrawRequested`;
//! - `rebuild_churn`: mỗi khung thêm hoặc bớt một hàng có khoá (4 widget) ở giữa cây.
//!
//! Chi phí riêng của phần dựng lại xấp xỉ `rebuild_same - paint` (cùng cây, cùng `paint`).

use std::time::{Duration, Instant};

use macon_ui::app::{EventScope, UiApp};
use macon_ui::components::Element;
use macon_ui::engine::geometry::Size;
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::paint::{PaintInput, paint};
use macon_ui::runtime::Ui;
use macon_ui::testing::FakeHost;
use macon_ui::themes::Theme;

type El = Element<Msg>;

/// Số widget của cây đo.
const N: usize = 10_000;
/// Số khung khởi động (không tính) và số khung đo của mỗi loại.
const WARMUP: usize = 10;
const SAMPLES: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Msg {
    /// Đổi trạng thái app không đi vào cây.
    Tick,
    /// Thêm/bớt hàng ở giữa cây.
    Toggle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    /// Một `Stack` có `N - 1` lá không khoá (nhãn và nút xen kẽ).
    Flat,
    /// Một cột các hàng có khoá, mỗi hàng là `row` gồm nhãn, nút, nhãn (4 widget một hàng).
    Keyed,
}

struct Bench {
    shape: Shape,
    ticks: u64,
    extra: bool,
}

impl Ui for Bench {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Tick => self.ticks += 1,
            Msg::Toggle => self.extra = !self.extra,
        }
    }

    fn view(&self) -> El {
        match self.shape {
            Shape::Flat => {
                let mut kids: Vec<El> = (0..N - 1)
                    .map(|i| {
                        if i % 2 == 0 {
                            El::label(format!("mục {i}"))
                        } else {
                            El::button(format!("Nút {i}"), Msg::Tick)
                        }
                    })
                    .collect();
                if self.extra {
                    for j in 0..4 {
                        kids.insert(N / 2 + j, El::label("mới"));
                    }
                }
                El::stack(kids)
            }
            Shape::Keyed => {
                let rows = N / 4;
                let row = |i: usize| {
                    El::row(vec![
                        El::label(format!("hàng {i}")),
                        El::button("Mở", Msg::Tick),
                        El::label("chú thích"),
                    ])
                    .with_key(format!("r{i}"))
                };
                let mut kids: Vec<El> = (0..rows).map(row).collect();
                if self.extra {
                    kids.insert(rows / 2, row(usize::MAX));
                }
                El::column(kids)
            }
        }
    }
}

fn percentile(sorted: &[Duration], p: f64) -> Duration {
    let rank = ((sorted.len() as f64 - 1.0) * p).round() as usize;
    sorted[rank]
}

/// Thời gian của một khung, sau `post([msg])` (nếu có) trong `App::event` của khung trước (`scope`); `scope` thành scope
/// của khung này.
fn measure(
    app: &mut UiApp<Bench>,
    host: &mut FakeHost,
    scope: &mut EventScope,
    msg: Option<Msg>,
) -> Duration {
    if let Some(msg) = msg {
        app.post(*scope, [msg], host);
    }
    let start = Instant::now();
    *scope = app.handle(PlatformEvent::RedrawRequested, host);
    let took = start.elapsed();
    host.take_draw();
    took
}

fn run(shape: Shape, msg: Option<Msg>) -> (Duration, Duration) {
    let mut app = UiApp::new(Bench {
        shape,
        ticks: 0,
        extra: false,
    });
    let mut host = FakeHost::new();
    app.handle(
        PlatformEvent::Resized {
            size: Size::new(1280.0, 800.0),
            scale_factor: 1.0,
        },
        &mut host,
    );
    let mut scope = app.handle(PlatformEvent::RedrawRequested, &mut host);
    assert!(app.last_error().is_none(), "{:?}", app.last_error());
    assert!(
        app.runtime().len() >= N,
        "cây có {} widget",
        app.runtime().len()
    );
    for _ in 0..WARMUP {
        measure(&mut app, &mut host, &mut scope, msg);
    }
    let mut samples: Vec<Duration> = (0..SAMPLES)
        .map(|_| measure(&mut app, &mut host, &mut scope, msg))
        .collect();
    samples.sort();
    (percentile(&samples, 0.50), percentile(&samples, 0.95))
}

#[test]
#[ignore = "bench: chạy với --release --ignored --nocapture"]
fn rebuild_frame_bench() {
    println!(
        "bench_rebuild: N={N}, {SAMPLES} khung/loại sau {WARMUP} khung khởi động (thời gian handle(RedrawRequested))"
    );
    for shape in [Shape::Flat, Shape::Keyed] {
        for (name, msg) in [
            ("paint", None),
            ("rebuild_same", Some(Msg::Tick)),
            ("rebuild_churn", Some(Msg::Toggle)),
        ] {
            let (p50, p95) = run(shape, msg);
            println!(
                "{shape:?}\t{name}\tp50={:.3} ms\tp95={:.3} ms",
                p50.as_secs_f64() * 1e3,
                p95.as_secs_f64() * 1e3
            );
        }
    }
}

/// Tách hai phần của khung chỉ vẽ: `paint` gọi trực tiếp (không qua `UiApp`) và riêng phần tra `UiRuntime::state` cho
/// mọi nút của layout (paint tra state mỗi nút một lần).
#[test]
#[ignore = "bench: chạy với --release --ignored --nocapture"]
fn paint_and_state_lookup_bench() {
    for shape in [Shape::Flat, Shape::Keyed] {
        let mut app = UiApp::new(Bench {
            shape,
            ticks: 0,
            extra: false,
        });
        let mut host = FakeHost::new();
        app.handle(
            PlatformEvent::Resized {
                size: Size::new(1280.0, 800.0),
                scale_factor: 1.0,
            },
            &mut host,
        );
        app.handle(PlatformEvent::RedrawRequested, &mut host);
        let tree = app.app().view();
        let theme = Theme::light();
        let input = PaintInput::new(&theme, 1.0);
        let mut paints = Vec::new();
        let mut lookups = Vec::new();
        for i in 0..WARMUP + SAMPLES {
            let start = Instant::now();
            let list = paint(&tree, app.layout(), app.runtime(), &input).expect("vẽ được");
            let painted = start.elapsed();
            std::hint::black_box(list);
            let start = Instant::now();
            let mut hits = 0usize;
            for node in app.layout().nodes() {
                hits += usize::from(std::hint::black_box(app.runtime().state(&node.id)).is_some());
            }
            let looked = start.elapsed();
            assert_eq!(hits, app.layout().len());
            if i >= WARMUP {
                paints.push(painted);
                lookups.push(looked);
            }
        }
        paints.sort();
        lookups.sort();
        for (name, samples) in [("paint_fn", &paints), ("state_lookup", &lookups)] {
            println!(
                "{shape:?}\t{name}\tp50={:.3} ms\tp95={:.3} ms",
                percentile(samples, 0.50).as_secs_f64() * 1e3,
                percentile(samples, 0.95).as_secs_f64() * 1e3
            );
        }
    }
}
