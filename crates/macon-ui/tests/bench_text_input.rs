//! Ngân sách hiệu năng của `TextInput` (U8b).
//!
//! - Test thường (cổng CI, không phụ thuộc máy, r4): bảng vị trí con trỏ (`CaretMetrics::caret_positions`) được đo
//!   **một lần mỗi lần chữ đổi**, không theo khung hay số ô (đổi focus, di chuyển con trỏ, nhấp nháy, nhấn, kéo không
//!   đo); nhấp nháy không dựng lại `view`; bản đo mặc định theo đoạn đo O(n) ký tự cho cả bảng; gõ chữ ở cuối chuỗi
//!   dài trên đường mặc định của `UiApp` chỉ đo đoạn mới.
//! - `text_input_bench` (`#[ignore]`): bấm giờ một lần gõ (sự kiện `TextInput` + khung vẽ lại, qua `Harness`) và một
//!   khung nhấp nháy, trên biểu mẫu 1 và 50 ô, chuỗi 100 / 1.000 / 10.000 ký tự; in p50/p95/p99 (không assert thời
//!   gian). Đo chữ bằng `FixedAdvanceMeasure` (không font).
//! - `hit_test_bench` (`#[ignore]`, r4): trên chuỗi 1.000 / 10.000 / 100.000 grapheme chữ Việt **tổ hợp** (NFD), lặp
//!   hoặc đa dạng, bấm giờ: dựng một bảng (một lời gọi `caret_positions`), gõ một chữ (kèm khung), hit-test qua
//!   `Harness` **không** vẽ lại (tra bảng của khung đã vẽ), nhấn + nhả và kéo (kèm khung). Ba bản đo: `fixed` và
//!   `engine-measure` là **đường mặc định** (`Harness` chỉ cài `TextMeasure`; `UiApp` dựng bảng bằng bản đo theo đoạn
//!   có nhớ đệm) với `FixedAdvanceMeasure` và với `TextSystem::measure` của engine (font hệ thống, đúng việc
//!   `Context::measure_text` làm); `engine-layout` cài `UiHost::caret_metrics` một bản đo dựng trên **một**
//!   `TextSystem::layout_text` mỗi bảng. Không có font hệ thống thì hai hàng engine in `SKIPPED`. Ngân sách PM:
//!   hit-test ≤ 0,5 ms với 10.000 grapheme.
//!
//! - `preedit_redraw_bench` (`#[ignore]`, r8): bấm giờ riêng khung vẽ lại khi ô 10.000 grapheme đang có preedit ngắn
//!   (bảng và tập đích của preedit được dùng lại); in p50/p95/p99 và **assert** p50 ≤ ngân sách (số đo home1 ở
//!   `changes/U8b.md`).
//!
//! Chạy bench: `cargo test --release -p macon-ui --test bench_text_input -- --ignored --nocapture`.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use macon_ui::components::Element;
use macon_ui::engine::geometry::{Point, Size};
use macon_ui::engine::input::{ButtonState, NamedKey, PointerButton};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::engine::text::{Affinity, TextStyle, TextSystem};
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

/// Bản đo con trỏ của host: 7 dp mỗi byte, đếm lời gọi `caret_positions` (mỗi lời gọi là một bảng của một ô).
struct Counting(Arc<AtomicUsize>);

impl CaretMetrics for Counting {
    fn caret_positions(&mut self, _text: &str, _style: &TextStyle, stops: &[usize]) -> Vec<f32> {
        self.0.fetch_add(1, Ordering::Relaxed);
        stops.iter().map(|&b| b as f32 * 7.0).collect()
    }
}

const VIEWPORT: Size = Size {
    width: 400.0,
    height: 600.0,
};

/// Cổng CI (r4): khung đầu đo mỗi ô **một** lần; đổi focus, di chuyển con trỏ, nhấp nháy, nhấn và kéo không đo; gõ chữ
/// vào ô đang focus đo đúng ô đó một lần, với 1 hay 50 ô.
#[test]
fn caret_tables_are_measured_once_per_text_change_not_per_frame_or_input() {
    for n in [1, 50] {
        let calls = Arc::new(AtomicUsize::new(0));
        let mut h = Harness::builder(Form::new(n, "abc".to_owned()), VIEWPORT)
            .caret_metrics(Counting(calls.clone()))
            .start();
        let count = || calls.load(Ordering::Relaxed);
        assert_eq!(count(), n, "{n} ô: khung đầu đo mỗi ô một lần");
        h.key(NamedKey::Tab);
        assert_eq!(count(), n, "đổi focus: bảng dùng lại");
        h.type_text("x");
        assert_eq!(count(), n + 1, "gõ chữ: chỉ ô đang focus được đo lại");
        h.key(NamedKey::ArrowLeft);
        for _ in 0..10 {
            h.advance(Theme::light().motion.caret_blink);
        }
        let first = h.focused().expect("ô đầu đang focus");
        let rect = h.rect_of(&first).expect("ô đầu có trong cây");
        let at = Point::new(rect.origin.x + 12.0, rect.origin.y + rect.size.height / 2.0);
        h.click_at(at);
        h.send(press_event(at, ButtonState::Pressed));
        h.send(PlatformEvent::PointerMoved {
            position: Point::new(at.x + 9.0, at.y),
        });
        h.send(press_event(at, ButtonState::Released));
        assert_eq!(
            count(),
            n + 1,
            "di chuyển con trỏ, nhấp nháy, nhấn, kéo: không đo"
        );
    }
}

#[test]
fn blinking_repaints_without_rebuilding_the_view_or_measuring() {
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
    assert_eq!(calls.load(Ordering::Relaxed), before, "nhấp nháy không đo");
}

/// `TextMeasure` 7 dp mỗi ký tự, đếm lần đo và tổng số ký tự đã đo.
#[derive(Clone, Default)]
struct CountingMeasure {
    calls: Arc<AtomicUsize>,
    chars: Arc<AtomicUsize>,
}

impl TextMeasure for CountingMeasure {
    fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
        self.calls.fetch_add(1, Ordering::Relaxed);
        self.chars
            .fetch_add(text.chars().count(), Ordering::Relaxed);
        FixedAdvanceMeasure::new(0.5).measure(text, style)
    }
}

/// Cổng CI (r4): bản đo mặc định theo đoạn đo O(n × độ dài đoạn) ký tự cho cả bảng (đo tiền tố cả chuỗi là O(n²): với
/// 10.000 grapheme khoảng 5·10⁷ ký tự), và cho đúng bề rộng tiền tố tại mọi ranh giới.
#[test]
fn the_default_caret_table_measures_linearly_many_characters() {
    let style = TextStyle::new(14.0);
    for n in [1_000, 10_000, 100_000] {
        let text = viet(n);
        let stops = boundaries(&text);
        assert_eq!(stops.len(), n + 1);
        let counting = CountingMeasure::default();
        let mut m = MeasureCaret(counting.clone());
        let xs = m.caret_positions(&text, &style, &stops);
        let calls = counting.calls.load(Ordering::Relaxed);
        let chars = counting.chars.load(Ordering::Relaxed);
        assert!(calls <= 2 * n, "{n} grapheme: {calls} lần đo");
        assert!(chars <= 40 * n, "{n} grapheme: {chars} ký tự đã đo");
        // Oracle (Codex u8b-r5): đúng một hoành độ mỗi ranh giới, kể cả điểm cuối; số ký tự tích luỹ tính trong một lượt
        // (O(n)), kiểm **mọi** ranh giới.
        assert_eq!(xs.len(), stops.len(), "{n} grapheme: số hoành độ");
        let (mut chars_before, mut prev) = (0usize, 0usize);
        for (k, (&b, &x)) in stops.iter().zip(&xs).enumerate() {
            chars_before += text[prev..b].chars().count();
            prev = b;
            assert_eq!(x, chars_before as f32 * 7.0, "ranh giới {k}");
        }
        assert_eq!(stops.last(), Some(&text.len()));
        assert_eq!(
            xs.last().copied(),
            Some(text.chars().count() as f32 * 7.0),
            "{n} grapheme: điểm cuối là bề rộng cả chuỗi"
        );
    }
}

/// Cổng CI (r4), đường mặc định của `UiApp` (không có `caret_metrics`): gõ thêm chữ ở cuối chuỗi 10.000 grapheme chỉ đo
/// đoạn mới (bề rộng các đoạn khác được nhớ); nhấn và kéo không đo.
#[test]
fn typing_at_the_end_of_a_long_text_measures_only_the_new_segment() {
    let counting = CountingMeasure::default();
    let mut h = Harness::builder(
        Long {
            value: viet(10_000),
        },
        VIEWPORT,
    )
    .measure(counting.clone())
    .start();
    h.key(NamedKey::Tab);
    let count = || counting.calls.load(Ordering::Relaxed);
    let before = count();
    h.type_text("y");
    let typed = count() - before;
    assert!((1..=70).contains(&typed), "{typed} lần đo cho một chữ gõ");
    let rect = h
        .rect_of(&macon_ui::id::WidgetId::from_keys(["main", "in"]))
        .expect("ô có trong cây");
    let at = Point::new(rect.origin.x + 40.0, rect.origin.y + rect.size.height / 2.0);
    let before = count();
    h.send(press_event(at, ButtonState::Pressed));
    h.send(PlatformEvent::PointerMoved {
        position: Point::new(at.x + 30.0, at.y),
    });
    h.send(press_event(at, ButtonState::Released));
    assert_eq!(count(), before, "nhấn, kéo: không đo");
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

/// Ngân sách p50 của một khung vẽ lại (không dựng lại `view`) khi ô 10.000 grapheme đang có preedit (r8, home1, release:
/// p50 6,5 µs khi tập đích được dùng lại, 738 µs khi dựng lại mỗi khung; ngân sách ≈ 15 lần số đo, dưới 1/7 số đo khi
/// không dùng lại; xem `changes/U8b.md`).
const PREEDIT_REDRAW_BUDGET: Duration = Duration::from_micros(100);

/// Codex u8b-r8 #4: bấm giờ **riêng** khung vẽ lại khi ô dài đang có preedit ngắn (IME đang soạn ở cuối chuỗi 10.000
/// grapheme chữ Việt tổ hợp, đường mặc định, `FixedAdvanceMeasure`). Khung không dựng lại `view` và chữ đã vẽ không đổi,
/// nên bảng **và** tập đích của preedit được dùng lại; trước r8 tập đích được dựng lại mỗi khung (tách cả chuỗi đã chốt,
/// tra bảng tại mọi ranh giới). In p50/p95/p99 và assert p50 ≤ [`PREEDIT_REDRAW_BUDGET`].
#[test]
#[ignore = "bench: chạy với --ignored --nocapture"]
fn preedit_redraw_bench() {
    const ROUNDS: usize = 200;
    let mut h = Harness::builder(
        Long {
            value: viet(10_000),
        },
        VIEWPORT,
    )
    .measure(FixedAdvanceMeasure::new(0.5))
    .start();
    h.key(NamedKey::Tab);
    h.ime_preedit("vie\u{0302}\u{0323}", Some((1, 1)));
    let views = h.view_count();
    let (p50, p95, p99) = sample(ROUNDS, 5, |_| {
        h.render();
    });
    assert_eq!(h.view_count(), views, "vẽ lại không dựng lại view");
    println!(
        "preedit redraw (10.000 grapheme, preedit 3 grapheme ở cuối): p50 {p50:.2?} p95 {p95:.2?} p99 {p99:.2?} (ngân sách p50 {PREEDIT_REDRAW_BUDGET:?})"
    );
    assert!(
        p50 <= PREEDIT_REDRAW_BUDGET,
        "p50 {p50:?} vượt ngân sách {PREEDIT_REDRAW_BUDGET:?}"
    );
}

// ---------------------------------------------------------------------------------------------
// Hit-test, nhấn, kéo, gõ trên chuỗi dài qua đường chạy mặc định (r4)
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

/// Chuỗi đúng `n` grapheme chữ Việt tổ hợp, lặp hai từ (`Tiếng Việt `).
fn viet(n: usize) -> String {
    (0..n).map(|i| VIET[i % VIET.len()]).collect()
}

/// Chuỗi đúng `n` grapheme chữ Việt tổ hợp (NFD) gồm các âm tiết **ngẫu nhiên** (phụ âm đầu, nguyên âm có dấu phụ, dấu
/// thanh, phụ âm cuối), cách nhau bằng dấu cách: hầu hết các từ khác nhau (trường hợp xấu cho việc nhớ bề rộng đoạn).
fn varied(n: usize) -> String {
    const ONSETS: [&str; 23] = [
        "", "b", "c", "ch", "d", "đ", "g", "h", "kh", "l", "m", "n", "ng", "nh", "ph", "qu", "r",
        "s", "t", "th", "tr", "v", "x",
    ];
    const VOWELS: [&str; 12] = [
        "a",
        "a\u{0306}",
        "a\u{0302}",
        "e",
        "e\u{0302}",
        "i",
        "o",
        "o\u{0302}",
        "o\u{031B}",
        "u",
        "u\u{031B}",
        "y",
    ];
    const TONES: [&str; 6] = [
        "", "\u{0301}", "\u{0300}", "\u{0309}", "\u{0303}", "\u{0323}",
    ];
    const CODAS: [&str; 9] = ["", "c", "ch", "m", "n", "ng", "nh", "p", "t"];
    let mut state = 0x5eed_u64;
    let mut next = |k: usize| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((state >> 33) % k as u64) as usize
    };
    let (mut text, mut count) = (String::new(), 0);
    while count < n {
        let mut syllable = String::new();
        syllable.push_str(ONSETS[next(ONSETS.len())]);
        syllable.push_str(VOWELS[next(VOWELS.len())]);
        syllable.push_str(TONES[next(TONES.len())]);
        syllable.push_str(CODAS[next(CODAS.len())]);
        syllable.push(' ');
        count += text_index::grapheme_count(&syllable);
        text.push_str(&syllable);
    }
    let end = text_index::grapheme_to_byte(&text, n).expect("đủ grapheme");
    text.truncate(end);
    text
}

/// Mọi ranh giới grapheme của `text` (gồm 0 và `text.len()`).
fn boundaries(text: &str) -> Vec<usize> {
    let mut out = vec![0];
    let mut at = 0;
    while at < text.len() {
        at += text_index::next_grapheme(&text[at..], 0)
            .expect("ranh giới")
            .expect("chưa hết chuỗi");
        out.push(at);
    }
    out
}

/// `TextSystem::measure` của engine làm `TextMeasure`: đúng việc `Context::measure_text` làm (một dòng uỷ quyền), nên
/// `FakeHost` dùng nó là đường của `UiApp` trên `Context` của engine được ghim.
struct EngineMeasure(TextSystem);

impl TextMeasure for EngineMeasure {
    fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
        self.0.measure(text, style)
    }
}

/// `CaretMetrics` dựng trên **một** `TextSystem::layout_text` mỗi lời gọi: hoành độ tại mọi ranh giới đọc từ bố cục đó
/// (`TextLayout::caret_rect`), không shape lại. Đường của host có API bố cục chữ (`UiHost::caret_metrics`).
struct LayoutCaret(TextSystem);

impl CaretMetrics for LayoutCaret {
    fn caret_positions(&mut self, text: &str, style: &TextStyle, stops: &[usize]) -> Vec<f32> {
        let mut style = *style;
        style.max_width = None;
        let Ok(layout) = self.0.layout_text(text, &style, &[]) else {
            return vec![0.0; stops.len()];
        };
        stops
            .iter()
            .map(|&b| {
                layout
                    .caret_rect(b, Affinity::Downstream)
                    .map_or(0.0, |r| r.origin.x)
            })
            .collect()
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

/// Bản đo của một hàng bench.
#[derive(Clone, Copy)]
enum Kind {
    /// Đường mặc định, `FakeHost` đo bằng `FixedAdvanceMeasure` (không font).
    Fixed,
    /// Đường mặc định, `FakeHost` đo bằng `TextSystem::measure` (font hệ thống): đường của `Context`.
    EngineMeasure,
    /// Hook `UiHost::caret_metrics` với [`LayoutCaret`].
    EngineLayout,
}

impl Kind {
    fn label(self) -> &'static str {
        match self {
            Self::Fixed => "fixed",
            Self::EngineMeasure => "engine-measure",
            Self::EngineLayout => "engine-layout",
        }
    }

    /// Bản đo con trỏ dùng để bấm giờ việc dựng **một** bảng (không có bộ nhớ đệm đoạn của `UiApp`).
    fn metrics(self) -> Option<Box<dyn CaretMetrics>> {
        match self {
            Self::Fixed => Some(Box::new(MeasureCaret(FixedAdvanceMeasure::new(0.5)))),
            Self::EngineMeasure => {
                system_text().map(|t| Box::new(MeasureCaret(EngineMeasure(t))) as Box<_>)
            }
            Self::EngineLayout => system_text().map(|t| Box::new(LayoutCaret(t)) as Box<_>),
        }
    }

    /// `Harness` của ô `Long` với bản đo của hàng: hai hàng đầu **không** cài `caret_metrics` (đường mặc định).
    fn harness(self, value: String) -> Option<Harness<Long>> {
        let builder = Harness::builder(Long { value }, VIEWPORT);
        match self {
            Self::Fixed => Some(builder.measure(FixedAdvanceMeasure::new(0.5)).start()),
            Self::EngineMeasure => system_text().map(|t| builder.measure(EngineMeasure(t)).start()),
            Self::EngineLayout => {
                system_text().map(|t| builder.caret_metrics(LayoutCaret(t)).start())
            }
        }
    }
}

/// Bench một hàng: dựng bảng (một lời gọi `caret_positions`), gõ một chữ ở cuối (khung vẽ lại), hit-test qua `Harness`
/// **không** vẽ lại (định tuyến, tra bảng của khung đã chốt, ánh xạ, `SetCaret`), nhấn + nhả kèm khung vẽ lại, kéo (một
/// lần rê) kèm khung vẽ lại.
fn bench_row(kind: Kind, text_label: &str, make: fn(usize) -> String) {
    let style = TextStyle::new(14.0);
    for n in [1_000, 10_000, 100_000] {
        let rounds = match n {
            1_000 => 200,
            10_000 => 50,
            _ => 10,
        };
        if matches!(kind, Kind::EngineLayout) && n == 100_000 {
            // `TextLayout::caret_rect` duyệt bố cục mỗi lần gọi: bảng n ranh giới là O(n²) (home1: 7 ms với 1.000
            // grapheme, 751 ms với 10.000), nên hàng 100.000 tốn hàng chục phút mà không đổi kết luận.
            println!(
                "{:>14} {text_label:>8} {n:>7} | SKIPPED (caret_rect O(n) mỗi ranh giới)",
                kind.label()
            );
            continue;
        }
        let started = Instant::now();
        let progress = |phase: &str| {
            eprintln!(
                "  [{} {text_label} {n}] {phase} xong sau {:.2?}",
                kind.label(),
                started.elapsed()
            );
        };
        let text = make(n);
        let stops = boundaries(&text);
        let Some(mut m) = kind.metrics() else {
            return;
        };
        let (t50, _, _) = sample(rounds.min(20), 2, |_| {
            std::hint::black_box(m.caret_positions(&text, &style, &stops));
        });
        progress("bảng");
        let Some(mut h) = kind.harness(text.clone()) else {
            return;
        };
        h.key(NamedKey::Tab);
        let (g50, g95, _) = sample(rounds, 3, |_| {
            h.type_text("y");
        });
        progress("gõ");
        let rect = h
            .rect_of(&macon_ui::id::WidgetId::from_keys(["main", "in"]))
            .expect("ô có trong cây");
        let y = rect.origin.y + rect.size.height / 2.0;
        let at = |i: usize| Point::new(rect.origin.x + 8.0 + ((i * 37) % 280) as f32, y);
        h.render();
        let mut hits = Vec::with_capacity(rounds);
        for i in 0..rounds + 3 {
            let t = Instant::now();
            h.send_before_redraw(press_event(at(i), ButtonState::Pressed));
            let elapsed = t.elapsed();
            h.send_before_redraw(press_event(at(i), ButtonState::Released));
            if i >= 3 {
                hits.push(elapsed);
            }
        }
        let (h50, h95, h99) = percentiles(hits);
        progress("hit");
        h.render();
        let (p50, p95, _) = sample(rounds, 3, |i| {
            h.send(press_event(at(i), ButtonState::Pressed));
            h.send(press_event(at(i), ButtonState::Released));
        });
        progress("nhấn");
        h.send(press_event(at(0), ButtonState::Pressed));
        let (d50, d95, _) = sample(rounds, 3, |i| {
            h.send(PlatformEvent::PointerMoved {
                position: at(i + 1),
            });
        });
        h.send(press_event(at(0), ButtonState::Released));
        println!(
            "{:>14} {text_label:>8} {n:>7} | {t50:>10.2?} | {g50:>10.2?} {g95:>10.2?} | {h50:>10.2?} {h95:>10.2?} {h99:>10.2?} | {p50:>10.2?} {p95:>10.2?} | {d50:>10.2?} {d95:>10.2?}",
            kind.label()
        );
    }
}

#[test]
#[ignore = "bench: chạy với --ignored --nocapture"]
fn hit_test_bench() {
    println!(
        "TextInput bench r4 (chữ Việt NFD; bảng = một lời gọi caret_positions; gõ = một chữ + khung; hit = nhấn qua Harness không vẽ lại; nhấn = nhấn + nhả + khung; kéo = một lần rê + khung)"
    );
    println!(
        "{:>14} {:>8} {:>7} | {:>10} | {:>10} {:>10} | {:>10} {:>10} {:>10} | {:>10} {:>10} | {:>10} {:>10}",
        "bản đo",
        "chữ",
        "graph.",
        "bảng p50",
        "gõ p50",
        "p95",
        "hit p50",
        "p95",
        "p99",
        "nhấn p50",
        "p95",
        "kéo p50",
        "p95"
    );
    for kind in [Kind::Fixed, Kind::EngineMeasure, Kind::EngineLayout] {
        bench_row(kind, "lặp", viet);
        bench_row(kind, "đa dạng", varied);
    }
}
