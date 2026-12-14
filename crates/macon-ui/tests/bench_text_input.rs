//! Ngân sách hiệu năng của `TextInput` (U8b).
//!
//! - Test thường (cổng CI, không phụ thuộc máy): số lần gọi `CaretMetrics::caret_x` mỗi khung **không tăng theo số ô**
//!   (chỉ ô đang focus được đo; ô không focus vẽ từ đầu vùng nội dung, không đo), nhấp nháy không dựng lại `view`, và
//!   một lần hit-test mặc định gọi `caret_x` **O(log n)** lần (r3).
//! - `text_input_bench` (`#[ignore]`): bấm giờ một lần gõ (sự kiện `TextInput` + khung vẽ lại, qua `Harness`) và một
//!   khung nhấp nháy, trên biểu mẫu 1 và 50 ô, chuỗi 100 / 1.000 / 10.000 ký tự; in p50/p95/p99 (không assert thời
//!   gian). Đo chữ bằng `FixedAdvanceMeasure` (không font).
//! - `hit_test_bench` (`#[ignore]`, r3): hit-test (gọi thẳng `CaretMetrics::hit_test`), nhấn và kéo chọn (sự kiện qua
//!   `Harness`, gồm khung vẽ lại) trên chuỗi 1.000 / 10.000 / 100.000 grapheme chữ Việt **tổ hợp** (NFD), với ba bản đo:
//!   `MeasureCaret(FixedAdvanceMeasure)`; `MeasureCaret` trên `TextSystem::measure` của engine (font hệ thống, đúng
//!   đường của `Context::measure_text` mà `UiApp` dùng với engine được ghim); và `LayoutCaret` (bản đo của bench dựng
//!   trên `TextSystem::layout_text`: một bố cục mỗi chuỗi, con trỏ và hit-test đọc từ bố cục; đường mà host có API bố
//!   cục chữ cài qua `UiHost::caret_metrics`). Không có font hệ thống thì hai bản đo của engine in `SKIPPED`.
//!   Ngân sách PM: hit-test ≤ 0,5 ms với 10.000 grapheme.
//!
//! Chạy bench: `cargo test --release -p macon-ui --test bench_text_input -- --ignored --nocapture`.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use macon_ui::components::Element;
use macon_ui::engine::geometry::{Point, Size};
use macon_ui::engine::input::{ButtonState, NamedKey, PointerButton};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::engine::text::{Affinity, TextLayout, TextStyle, TextSystem};
use macon_ui::engine::text_index;
use macon_ui::layouts::{FixedAdvanceMeasure, Length, TextMeasure};
use macon_ui::runtime::Ui;
use macon_ui::testing::Harness;
use macon_ui::themes::Theme;
use macon_ui::widgets::text_input::{CaretMetrics, MeasureCaret, TextInput};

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

// ---------------------------------------------------------------------------------------------
// Hit-test và kéo chọn trên chuỗi dài (r3)
// ---------------------------------------------------------------------------------------------

/// Grapheme chữ Việt **tổ hợp** (NFD: chữ gốc + dấu, có grapheme ba ký tự).
const VIET: [&str; 11] = [
    "T",
    "i",
    "e\u{0302}\u{0301}",
    "n",
    "g",
    " ",
    "V",
    "i",
    "e\u{0302}\u{0323}",
    "t",
    " ",
];

/// Chuỗi đúng `n` grapheme chữ Việt tổ hợp.
fn viet(n: usize) -> String {
    (0..n).map(|i| VIET[i % VIET.len()]).collect()
}

/// Bản đo 7 dp mỗi ký tự, đếm lần gọi (hit-test mặc định).
struct CountingChars(Arc<AtomicUsize>);

impl CaretMetrics for CountingChars {
    fn caret_x(&mut self, text: &str, _style: &TextStyle, byte: usize) -> f32 {
        self.0.fetch_add(1, Ordering::Relaxed);
        // Kiểm ranh giới grapheme (quét cả chuỗi) chỉ trên chuỗi ngắn cho nhanh.
        if text.len() < 4096 {
            assert_eq!(text_index::is_grapheme_boundary(text, byte), Ok(true));
        }
        text[..byte].chars().count() as f32 * 7.0
    }
}

/// Cổng CI: hit-test mặc định gọi `caret_x` O(log n) lần (hai đầu chuỗi rồi tìm nhị phân theo byte: không quá
/// log2(số byte) + 2 lần nữa, có dư cho việc kẹp về ranh giới grapheme), và chỉ tại ranh giới grapheme (kiểm trên
/// chuỗi 1.000 grapheme; chuỗi dài hơn: bản đo cắt `text[..byte]`, panic nếu không phải ranh giới ký tự).
#[test]
fn default_hit_test_measures_logarithmically_many_times() {
    for n in [1_000, 10_000, 100_000] {
        let text = viet(n);
        let calls = Arc::new(AtomicUsize::new(0));
        let mut m = CountingChars(calls.clone());
        let style = TextStyle::new(14.0);
        let total = text.chars().count() as f32 * 7.0;
        let bound = 2 + (usize::BITS - text.len().leading_zeros()) as usize + 2;
        for k in 0..=20 {
            calls.store(0, Ordering::Relaxed);
            let x = total * k as f32 / 20.0 + 1.0;
            let at = m.hit_test(&text, &style, x);
            assert_eq!(text_index::is_grapheme_boundary(&text, at), Ok(true));
            let used = calls.load(Ordering::Relaxed);
            assert!(
                used <= bound,
                "{n} grapheme: {used} lần đo (giới hạn {bound})"
            );
        }
    }
}

/// `TextSystem::measure` của engine làm `TextMeasure` (đúng việc `Context::measure_text` làm).
struct EngineMeasure(TextSystem);

impl TextMeasure for EngineMeasure {
    fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
        self.0.measure(text, style)
    }
}

/// `CaretMetrics` dựng trên `TextSystem::layout_text`: một bố cục cho mỗi (chuỗi, kiểu chữ), con trỏ và hit-test đọc từ
/// bố cục đó (`TextLayout::caret_rect`, `TextLayout::hit_test`), không shape lại.
struct LayoutCaret {
    system: TextSystem,
    cached: Option<(String, TextStyle, TextLayout)>,
}

impl LayoutCaret {
    fn layout(&mut self, text: &str, style: &TextStyle) -> Option<&TextLayout> {
        let mut style = *style;
        style.max_width = None;
        let fresh = !matches!(&self.cached, Some((t, s, _)) if t == text && *s == style);
        if fresh {
            let layout = self.system.layout_text(text, &style, &[]).ok()?;
            self.cached = Some((text.to_owned(), style, layout));
        }
        self.cached.as_ref().map(|(_, _, l)| l)
    }
}

impl CaretMetrics for LayoutCaret {
    fn caret_x(&mut self, text: &str, style: &TextStyle, byte: usize) -> f32 {
        self.layout(text, style)
            .and_then(|l| l.caret_rect(byte, Affinity::Downstream).ok())
            .map_or(0.0, |r| r.origin.x)
    }

    fn hit_test(&mut self, text: &str, style: &TextStyle, x: f32) -> usize {
        if !x.is_finite() {
            return 0;
        }
        self.layout(text, style)
            .and_then(|l| l.hit_test(Point::new(x, 0.0)).ok())
            .map_or(0, |c| c.index)
    }
}

/// Hệ thống chữ có font hệ thống, hoặc `None` (in `SKIPPED`).
fn system_text() -> Option<TextSystem> {
    match TextSystem::new() {
        Ok(t) => Some(t),
        Err(e) => {
            println!("SKIPPED đo chữ thật: không có font hệ thống ({e})");
            None
        }
    }
}

/// Một ô dài một chuỗi `value`, rộng 300.
struct Long {
    value: String,
}

impl Ui for Long {
    type Msg = String;

    fn update(&mut self, s: String) {
        self.value = s;
    }

    fn view(&self) -> Element<String> {
        Element::stack(vec![
            Element::column(vec![
                Element::text_input(TextInput::new(self.value.clone(), |s| s))
                    .with_key("in")
                    .width(Length::Fixed(300.0)),
            ])
            .with_key("main"),
        ])
    }
}

/// Bấm giờ `rounds` mẫu của `f` sau `warmup` lần khởi động.
fn sample(
    rounds: usize,
    warmup: usize,
    mut f: impl FnMut(usize),
) -> (Duration, Duration, Duration) {
    let mut out = Vec::with_capacity(rounds);
    for i in 0..rounds + warmup {
        let t = Instant::now();
        f(i);
        if i >= warmup {
            out.push(t.elapsed());
        }
    }
    percentiles(out)
}

fn press_event(at: Point, state: ButtonState) -> PlatformEvent {
    PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state,
        position: at,
    }
}

/// Bench một bản đo: hit-test trực tiếp (trên toàn chuỗi), nhấn và kéo qua `Harness` (trong vùng nhìn của ô).
fn bench_metrics<M: CaretMetrics + 'static>(label: &str, make: &mut dyn FnMut() -> Option<M>) {
    let style = TextStyle::new(14.0);
    for n in [1_000, 10_000, 100_000] {
        let rounds = match n {
            1_000 => 200,
            10_000 => 50,
            _ => 10,
        };
        let text = viet(n);
        let Some(mut m) = make() else {
            return;
        };
        let total = m.caret_x(&text, &style, text.len()).max(1.0);
        let (h50, h95, h99) = sample(rounds, 3, |i| {
            let x = total * ((i * 7919) % 1000) as f32 / 1000.0;
            std::hint::black_box(m.hit_test(&text, &style, x));
        });
        let Some(m) = make() else {
            return;
        };
        let mut h = Harness::builder(
            Long {
                value: text.clone(),
            },
            VIEWPORT,
        )
        .caret_metrics(m)
        .start();
        h.key(NamedKey::Tab);
        let rect = h
            .rect_of(&macon_ui::id::WidgetId::from_keys(["main", "in"]))
            .expect("ô có trong cây");
        let y = rect.origin.y + rect.size.height / 2.0;
        let at = |i: usize| Point::new(rect.origin.x + 8.0 + ((i * 37) % 280) as f32, y);
        let (p50, p95, _) = sample(rounds, 3, |i| {
            h.send(press_event(at(i), ButtonState::Pressed));
            h.send(press_event(at(i), ButtonState::Released));
        });
        h.send(press_event(at(0), ButtonState::Pressed));
        let (d50, d95, _) = sample(rounds, 3, |i| {
            h.send(PlatformEvent::PointerMoved {
                position: at(i + 1),
            });
        });
        h.send(press_event(at(0), ButtonState::Released));
        println!(
            "{label:>14} {n:>7} | {h50:>10.2?} {h95:>10.2?} {h99:>10.2?} | {p50:>10.2?} {p95:>10.2?} | {d50:>10.2?} {d95:>10.2?}"
        );
    }
}

#[test]
#[ignore = "bench: chạy với --ignored --nocapture"]
fn hit_test_bench() {
    println!(
        "TextInput hit-test bench (chữ Việt NFD; nhấn = nhấn + nhả + khung vẽ lại; kéo = một lần rê + khung vẽ lại)"
    );
    println!(
        "{:>14} {:>7} | {:>10} {:>10} {:>10} | {:>10} {:>10} | {:>10} {:>10}",
        "bản đo", "graph.", "hit p50", "p95", "p99", "nhấn p50", "p95", "kéo p50", "p95"
    );
    bench_metrics("fixed", &mut || {
        Some(MeasureCaret(FixedAdvanceMeasure::new(0.5)))
    });
    bench_metrics("engine-measure", &mut || {
        system_text().map(|t| MeasureCaret(EngineMeasure(t)))
    });
    bench_metrics("engine-layout", &mut || {
        system_text().map(|system| LayoutCaret {
            system,
            cached: None,
        })
    });
}
