//! Ngân sách hiệu năng của `TextInput` (U8b).
//!
//! - Test thường (cổng CI, không phụ thuộc máy): số lần gọi `CaretMetrics::caret_x` mỗi khung **không tăng theo số ô**
//!   (chỉ ô đang focus được đo; ô không focus vẽ từ đầu vùng nội dung, không đo), và nhấp nháy không dựng lại `view`.
//! - `text_input_bench` (`#[ignore]`): bấm giờ một lần gõ (sự kiện `TextInput` + khung vẽ lại, qua `Harness`) và một
//!   khung nhấp nháy, trên biểu mẫu 1 và 50 ô, chuỗi 100 / 1.000 / 10.000 ký tự; in p50/p95/p99 (không assert thời
//!   gian). Đo chữ bằng `FixedAdvanceMeasure` (không font): phần bố cục chữ thật nằm ở engine (E-TXT1, chưa có).
//!
//! Chạy bench: `cargo test --release -p macon-ui --test bench_text_input -- --ignored --nocapture`.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use macon_ui::components::Element;
use macon_ui::engine::geometry::Size;
use macon_ui::engine::input::NamedKey;
use macon_ui::engine::text::TextStyle;
use macon_ui::layouts::Length;
use macon_ui::runtime::Ui;
use macon_ui::testing::Harness;
use macon_ui::themes::Theme;
use macon_ui::widgets::text_input::{CaretMetrics, TextInput};

/// Biểu mẫu `n` ô; ô đầu giữ `first`, các ô khác giữ một chuỗi ngắn.
struct Form {
    values: Vec<String>,
}

impl Form {
    fn new(n: usize, first: String) -> Self {
        let mut values = vec![first];
        values.extend((1..n).map(|i| format!("ô {i}")));
        Self { values }
    }
}

impl Ui for Form {
    type Msg = (usize, String);

    fn update(&mut self, (i, s): (usize, String)) {
        self.values[i] = s;
    }

    fn view(&self) -> Element<(usize, String)> {
        Element::scroll_view(
            self.values
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    Element::text_input(TextInput::new(v.clone(), move |s| (i, s)))
                        .with_key(format!("f{i}"))
                        .width(Length::Fixed(300.0))
                })
                .collect(),
        )
        .with_key("sv")
        .fill()
    }
}

/// Bản đo 7 dp mỗi byte, đếm lần gọi.
struct Counting(Arc<AtomicUsize>);

impl CaretMetrics for Counting {
    fn caret_x(&mut self, _text: &str, _style: &TextStyle, byte: usize) -> f32 {
        self.0.fetch_add(1, Ordering::Relaxed);
        byte as f32 * 7.0
    }
}

const VIEWPORT: Size = Size {
    width: 400.0,
    height: 600.0,
};

/// Số lần `caret_x` của một khung vẽ lại khi ô đầu đang focus, với `n` ô.
fn calls_per_frame(n: usize) -> usize {
    let calls = Arc::new(AtomicUsize::new(0));
    let mut h = Harness::builder(Form::new(n, "abc".to_owned()), VIEWPORT)
        .caret_metrics(Counting(calls.clone()))
        .start();
    h.key(NamedKey::Tab);
    let before = calls.load(Ordering::Relaxed);
    h.render();
    calls.load(Ordering::Relaxed) - before
}

#[test]
fn caret_measuring_per_frame_does_not_grow_with_the_number_of_inputs() {
    let one = calls_per_frame(1);
    let fifty = calls_per_frame(50);
    assert!(one > 0, "ô đang focus được đo");
    assert_eq!(fifty, one, "ô không focus không được đo");
    // Con trỏ và bề rộng chữ (không vùng chọn, không preedit).
    assert!(one <= 2, "{one} lần đo mỗi khung");
}

#[test]
fn blinking_repaints_without_rebuilding_the_view_or_measuring_unfocused_inputs() {
    let calls = Arc::new(AtomicUsize::new(0));
    let mut h = Harness::builder(Form::new(50, "abc".to_owned()), VIEWPORT)
        .caret_metrics(Counting(calls.clone()))
        .start();
    h.key(NamedKey::Tab);
    let (views, draws) = (h.view_count(), h.draw_count());
    let before = calls.load(Ordering::Relaxed);
    for _ in 0..10 {
        h.advance(Theme::light().motion.caret_blink);
    }
    assert_eq!(h.view_count(), views);
    assert_eq!(
        h.draw_count(),
        draws + 10,
        "mỗi lần nhấp nháy đúng một khung"
    );
    assert!(calls.load(Ordering::Relaxed) - before <= 10 * 2);
}

fn percentiles(mut samples: Vec<Duration>) -> (Duration, Duration, Duration) {
    samples.sort();
    let at = |p: f64| samples[((samples.len() as f64 - 1.0) * p).round() as usize];
    (at(0.50), at(0.95), at(0.99))
}

#[test]
#[ignore = "bench: chạy với --ignored --nocapture"]
fn text_input_bench() {
    const ROUNDS: usize = 200;
    const WARMUP: usize = 20;
    println!("TextInput bench (Harness, FixedAdvanceMeasure, MeasureCaret mặc định)");
    println!(
        "{:>6} {:>7} {:>10} {:>10} {:>10} | {:>10}",
        "ô", "ký tự", "gõ p50", "p95", "p99", "nháy p50"
    );
    for n in [1, 50] {
        for len in [100, 1_000, 10_000] {
            let mut h = Harness::new(Form::new(n, "x".repeat(len)), VIEWPORT);
            h.key(NamedKey::Tab);
            let mut typing = Vec::new();
            for i in 0..ROUNDS + WARMUP {
                let t = Instant::now();
                h.type_text("y");
                if i >= WARMUP {
                    typing.push(t.elapsed());
                }
            }
            let mut blink = Vec::new();
            for i in 0..ROUNDS + WARMUP {
                let t = Instant::now();
                h.advance(Theme::light().motion.caret_blink);
                if i >= WARMUP {
                    blink.push(t.elapsed());
                }
            }
            let (p50, p95, p99) = percentiles(typing);
            let (b50, _, _) = percentiles(blink);
            println!("{n:>6} {len:>7} {p50:>10.2?} {p95:>10.2?} {p99:>10.2?} | {b50:>10.2?}");
        }
    }
}
