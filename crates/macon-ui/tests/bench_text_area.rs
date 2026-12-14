//! Ngân sách hiệu năng của `TextArea`.
//!
//! - Test thường (không phụ thuộc máy, số đếm xác định): trên tài liệu 5.000 đoạn **có ngắt mềm** (mỗi đoạn 2 dòng), sửa
//!   một đoạn đo lại (một lời gọi `CaretMetrics::caret_positions`) và ngắt dòng lại **đúng một** đoạn; di chuyển con
//!   trỏ, nhấn, kéo, nhấp nháy không đo; đổi bề rộng ô ngắt lại các đoạn đã đo mà không đo lại; khung đầu đo tối đa
//!   số dòng thấy được + 3 dòng đệm đoạn (đoạn chưa đo tính là một dòng).
//! - `text_area_bench` (`#[ignore]`): bấm giờ trên tài liệu 5.000 đoạn chữ Việt, ô 600 × 20 dòng, qua `Harness`: khung
//!   đầu (`Resized` + layout + vẽ), gõ một chữ ở giữa tài liệu (sự kiện `TextInput` + khung vẽ lại), nhấn và kéo
//!   (hit-test trên khung đã chốt, **không** vẽ lại, và kèm khung). Hai bản đo: `engine-measure` là đường mặc định của
//!   `UiApp` với `TextSystem::measure` của engine (font hệ thống, đúng việc `Context::measure_text` làm) và `fixed`
//!   (`FixedAdvanceMeasure`, không font). Thêm hit-test trên **dòng dài có preedit dài**: một đoạn 5.000 ký tự (ngắt
//!   mềm thành nhiều chục dòng), preedit 600 ký tự vắt qua nhiều dòng thấy được; nhấn và kéo không vẽ lại trên khung có
//!   preedit (tập đích của đoạn có preedit). In p50/p95/p99 và **assert** p50 của hàng `engine-measure` ≤ ngân sách: gõ
//!   ≤ 4 ms, nhấn/kéo (cả có preedit) ≤ 1 ms, khung đầu ≤ 20 ms.
//!
//! Chạy bench: `cargo test --release -p macon-ui --test bench_text_area -- --ignored --nocapture`. Lệnh này **đòi font
//! hệ thống**: hàng `fixed` chạy trước (không cần font), rồi thiếu font thì bench **panic** ("không có phông hệ thống:
//! ngân sách engine không kiểm được"), không bao giờ báo đạt mà chưa kiểm ngân sách.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use macon_ui::components::Element;
use macon_ui::engine::display_list::{DisplayList, Primitive};
use macon_ui::engine::geometry::{Point, Size};
use macon_ui::engine::input::{ButtonState, Key, Modifiers, NamedKey, PointerButton};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::engine::text::{TextStyle, TextSystem};
use macon_ui::id::WidgetId;
use macon_ui::layouts::{FixedAdvanceMeasure, Length, TextMeasure};
use macon_ui::runtime::Ui;
use macon_ui::testing::Harness;
use macon_ui::widgets::text_area::TextArea;
use macon_ui::widgets::text_input::CaretMetrics;

const PARAGRAPHS: usize = 5000;
const VIEWPORT: Size = Size {
    width: 800.0,
    height: 600.0,
};

struct Editor {
    value: String,
    width: f32,
    rows: usize,
}

impl Ui for Editor {
    type Msg = String;

    fn update(&mut self, s: String) {
        self.value = s;
    }

    fn view(&self) -> Element<String> {
        Element::stack(vec![
            Element::column(vec![
                Element::text_area(
                    TextArea::new(self.value.clone(), |s| s).rows(self.rows, self.rows),
                )
                .with_key("doc")
                .width(Length::Fixed(self.width)),
            ])
            .with_key("main"),
        ])
    }
}

fn doc() -> WidgetId {
    WidgetId::from_keys(["main", "doc"])
}

/// Số ký tự của đoạn duy nhất trong phép đo dòng dài có preedit, và của preedit.
const LONG_CHARS: usize = 5000;
const PREEDIT_CHARS: usize = 600;

/// `n` ký tự chữ Việt (NFC) lặp một câu có khoảng trắng (có chỗ ngắt mềm `Word`), không có `\n`.
fn vietnamese(n: usize) -> String {
    "Tiếng Việt có dấu, gõ thử một đoạn văn bản thật dài. "
        .chars()
        .cycle()
        .take(n)
        .collect()
}

/// Tài liệu `PARAGRAPHS` đoạn chữ Việt (NFC), mỗi đoạn ~100 ký tự.
fn document() -> String {
    (0..PARAGRAPHS)
        .map(|i| {
            format!(
                "Đoạn {i}: Tiếng Việt có dấu, gõ thử một đoạn văn bản dài vừa phải để ngắt dòng mềm trong ô soạn thảo."
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[allow(clippy::field_reassign_with_default)]
fn ctrl() -> Modifiers {
    let mut m = Modifiers::default();
    m.ctrl = true;
    m
}

fn key(h: &mut Harness<Editor>, k: NamedKey, m: Modifiers) {
    for state in [ButtonState::Pressed, ButtonState::Released] {
        h.send(PlatformEvent::key(Key::Named(k), state, false, m));
    }
}

fn button(at: Point, state: ButtonState) -> PlatformEvent {
    PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state,
        position: at,
    }
}

/// Bản đo con trỏ của host: 7 dp mỗi ký tự, đếm lời gọi `caret_positions` (mỗi lời gọi đo một đoạn).
struct Counting(Arc<AtomicUsize>);

impl CaretMetrics for Counting {
    fn caret_positions(&mut self, text: &str, _style: &TextStyle, stops: &[usize]) -> Vec<f32> {
        self.0.fetch_add(1, Ordering::SeqCst);
        stops
            .iter()
            .map(|&b| text[..b].chars().count() as f32 * 7.0)
            .collect()
    }
}

// ---------------------------------------------------------------------------------------------
// Số đếm xác định
// ---------------------------------------------------------------------------------------------

#[test]
fn editing_one_wrapped_paragraph_of_a_large_document_measures_exactly_one() {
    let calls = Arc::new(AtomicUsize::new(0));
    let mut h = Harness::builder(
        Editor {
            value: document(),
            width: 600.0,
            rows: 20,
        },
        VIEWPORT,
    )
    .caret_metrics(Counting(calls.clone()))
    .start();
    let first = calls.load(Ordering::SeqCst);
    // Đoạn chưa đo tính là 1 dòng: khung đầu đo tối đa 20 dòng thấy được + 3 dòng đệm = 23 đoạn (không phụ thuộc
    // độ dài tài liệu).
    assert!((1..=23).contains(&first), "khung đầu đo {first} đoạn");
    h.key(NamedKey::Tab);
    key(&mut h, NamedKey::Home, ctrl());
    for _ in 0..100 {
        key(&mut h, NamedKey::PageDown, Modifiers::default());
    }
    let count = || calls.load(Ordering::SeqCst);
    let mut last = count();
    for (i, c) in "Gõ chữ ệ 👩\u{200d}💻".chars().enumerate() {
        h.type_text(&c.to_string());
        let now = count();
        assert_eq!(now - last, 1, "chữ thứ {i}: đo đúng một đoạn");
        last = now;
    }
    key(&mut h, NamedKey::Backspace, Modifiers::default());
    assert_eq!(count() - last, 1, "xoá: một đoạn");
    last = count();
    // Di chuyển trong vùng đã đo, nhấn, kéo, nhấp nháy: không đo.
    for k in [
        NamedKey::ArrowUp,
        NamedKey::ArrowDown,
        NamedKey::ArrowLeft,
        NamedKey::Home,
        NamedKey::End,
    ] {
        key(&mut h, k, Modifiers::default());
    }
    let r = h.rect_of(&doc()).expect("ô");
    let p = Point::new(r.origin.x + 50.0, r.origin.y + 60.0);
    h.advance(Duration::from_secs(1));
    h.hover(p);
    h.send(button(p, ButtonState::Pressed));
    h.hover(Point::new(p.x + 80.0, p.y + 40.0));
    h.send(button(
        Point::new(p.x + 80.0, p.y + 40.0),
        ButtonState::Released,
    ));
    h.advance(Duration::from_secs(3));
    assert_eq!(count() - last, 0, "không sửa thì không đo");
    // Đổi bề rộng: ngắt lại trên bảng đã có, không đo lại.
    h.app_mut().width = 500.0;
    h.render();
    assert_eq!(count() - last, 0, "đổi bề rộng không đo lại");
}

// ---------------------------------------------------------------------------------------------
// Bench
// ---------------------------------------------------------------------------------------------

struct EngineMeasure(TextSystem);

impl TextMeasure for EngineMeasure {
    fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
        self.0.measure(text, style)
    }
}

/// Chữ của engine với font hệ thống. Không có font thì **panic**: bench chạy tường minh để kiểm ngân sách engine, nên
/// thiếu font là kết quả không kiểm được chứ không phải "đạt".
fn system_text() -> TextSystem {
    TextSystem::new().unwrap_or_else(|e| {
        panic!("không có phông hệ thống: ngân sách engine không kiểm được ({e})")
    })
}

fn percentiles(mut samples: Vec<Duration>) -> (Duration, Duration, Duration) {
    samples.sort();
    let at = |p: f64| samples[((samples.len() as f64 - 1.0) * p).round() as usize];
    (at(0.50), at(0.95), at(0.99))
}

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

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

fn row(label: &str, what: &str, (p50, p95, p99): (Duration, Duration, Duration)) -> f64 {
    println!(
        "{label:>14} {what:<26} p50 {:>8.3} ms  p95 {:>8.3} ms  p99 {:>8.3} ms",
        ms(p50),
        ms(p95),
        ms(p99)
    );
    ms(p50)
}

/// Bấm giờ một bản đo; trả p50 (ms) của (khung đầu, gõ, nhấn không vẽ, kéo không vẽ).
fn run(label: &str, make: &mut dyn FnMut() -> Box<dyn TextMeasure>) -> (f64, f64, f64, f64) {
    let text = document();
    let editor = || Editor {
        value: text.clone(),
        width: 600.0,
        rows: 20,
    };
    let first = row(
        label,
        "khung đầu",
        sample(10, 2, |_| {
            let m = make();
            let h = Harness::builder(editor(), VIEWPORT)
                .measure(BoxedMeasure(m))
                .start();
            std::hint::black_box(h.presented().is_some());
        }),
    );
    let mut h = Harness::builder(editor(), VIEWPORT)
        .measure(BoxedMeasure(make()))
        .start();
    h.key(NamedKey::Tab);
    key(&mut h, NamedKey::Home, ctrl());
    for _ in 0..40 {
        key(&mut h, NamedKey::PageDown, Modifiers::default());
    }
    let typing = row(
        label,
        "gõ một chữ (kèm khung)",
        sample(200, 20, |i| {
            h.type_text(if i % 2 == 0 { "ệ" } else { "a" });
        }),
    );
    let r = h.rect_of(&doc()).expect("ô");
    let base = Point::new(r.origin.x + 20.0, r.origin.y + 30.0);
    let at = |i: usize| {
        Point::new(
            base.x + (i % 37) as f32 * 13.0,
            base.y + (i % 17) as f32 * 17.5,
        )
    };
    h.advance(Duration::from_secs(1));
    // Mỗi lần nhấn cách lần trước 1 s (không thành nhấp đúp); thời gian trôi và khung của nó nằm ngoài phép đo.
    let mut presses = Vec::with_capacity(200);
    for i in 0..220 {
        h.advance(Duration::from_secs(1));
        let p = at(i);
        let t = Instant::now();
        h.send_before_redraw(PlatformEvent::PointerMoved { position: p });
        h.send_before_redraw(button(p, ButtonState::Pressed));
        h.send_before_redraw(button(p, ButtonState::Released));
        if i >= 20 {
            presses.push(t.elapsed());
        }
    }
    let press = row(label, "nhấn + nhả (không vẽ lại)", percentiles(presses));
    h.render();
    h.advance(Duration::from_secs(1));
    let p = at(0);
    h.hover(p);
    h.send(button(p, ButtonState::Pressed));
    let drag = row(
        label,
        "kéo (không vẽ lại)",
        sample(200, 20, |i| {
            h.send_before_redraw(PlatformEvent::PointerMoved {
                position: at(i + 1),
            });
        }),
    );
    row(
        label,
        "kéo (kèm khung)",
        sample(200, 20, |i| {
            h.send(PlatformEvent::PointerMoved {
                position: at(i + 3),
            });
        }),
    );
    h.send(button(at(0), ButtonState::Released));
    (first, typing, press, drag)
}

/// Bấm giờ hit-test trên **một** đoạn `LONG_CHARS` ký tự có preedit `PREEDIT_CHARS` ký tự vắt qua nhiều dòng thấy
/// được; trả p50 (ms) của (nhấn + nhả, kéo), cả hai không vẽ lại (khung đã vẽ có preedit).
fn run_long_preedit(label: &str, make: &mut dyn FnMut() -> Box<dyn TextMeasure>) -> (f64, f64) {
    let mut h = Harness::builder(
        Editor {
            value: vietnamese(LONG_CHARS),
            width: 600.0,
            rows: 20,
        },
        VIEWPORT,
    )
    .measure(BoxedMeasure(make()))
    .start();
    h.key(NamedKey::Tab);
    key(&mut h, NamedKey::Home, ctrl());
    let r = h.rect_of(&doc()).expect("ô");
    let base = Point::new(r.origin.x + 20.0, r.origin.y + 12.0);
    let at = |i: usize| {
        Point::new(
            base.x + (i % 37) as f32 * 15.0,
            base.y + (i % 19) as f32 * 17.5,
        )
    };
    // Con trỏ ở dòng thứ 6 của ô: preedit chiếm khoảng dòng 6..14, các dòng trên và dưới nó có đích đã chốt, dòng giữa
    // nằm trọn dưới gạch chân.
    let caret = Point::new(r.origin.x + 300.0, r.origin.y + 6.0 * 17.5 + 12.0);
    h.hover(caret);
    h.send(button(caret, ButtonState::Pressed));
    h.send(button(caret, ButtonState::Released));
    let preedit: String = "nhập liệu IME dài "
        .chars()
        .cycle()
        .take(PREEDIT_CHARS)
        .collect();
    h.ime_preedit(&preedit, None);
    let mut presses = Vec::with_capacity(200);
    for i in 0..220 {
        // Nhấn xoá preedit trong state; khung kế tiếp (ngoài phép đo) dựng lại preedit ở con trỏ mới.
        h.advance(Duration::from_secs(1));
        h.ime_preedit(&preedit, None);
        assert_preedit_painted(&h);
        let p = at(i);
        let t = Instant::now();
        h.send_before_redraw(PlatformEvent::PointerMoved { position: p });
        h.send_before_redraw(button(p, ButtonState::Pressed));
        h.send_before_redraw(button(p, ButtonState::Released));
        if i >= 20 {
            presses.push(t.elapsed());
        }
    }
    let press = row(label, "nhấn dòng dài + preedit", percentiles(presses));
    h.advance(Duration::from_secs(1));
    h.ime_preedit(&preedit, None);
    assert_preedit_painted(&h);
    // Nhấn không vẽ lại: khung đã vẽ (có preedit) là nguồn của mọi lần kéo dưới.
    h.send_before_redraw(PlatformEvent::PointerMoved { position: at(0) });
    h.send_before_redraw(button(at(0), ButtonState::Pressed));
    let drag = row(
        label,
        "kéo dòng dài + preedit",
        sample(200, 20, |i| {
            h.send_before_redraw(PlatformEvent::PointerMoved {
                position: at(i + 1),
            });
        }),
    );
    h.send(button(at(0), ButtonState::Released));
    (press, drag)
}

/// Khung đã vẽ có preedit trải nhiều dòng (≥ 3 dòng đã vẽ chứa chữ của preedit) và có dòng chữ đã chốt: phép đo đi
/// qua tập đích của đoạn có preedit.
fn assert_preedit_painted(h: &Harness<Editor>) {
    fn walk(list: &DisplayList, out: &mut Vec<String>) {
        for p in list.iter() {
            match p {
                Primitive::Text(t) => out.push(t.text.clone()),
                Primitive::Clip(group) => walk(group.content(), out),
                _ => {}
            }
        }
    }
    let mut lines = Vec::new();
    walk(h.presented().expect("đã vẽ"), &mut lines);
    let with_preedit = lines.iter().filter(|l| l.contains("nhập")).count();
    let committed = lines.iter().filter(|l| l.contains("Tiếng")).count();
    assert!(
        with_preedit >= 3 && committed >= 1,
        "khung không có preedit dài: {with_preedit} dòng preedit, {committed} dòng đã chốt"
    );
}

/// `TextMeasure` hộp hoá (cho phép chọn bản đo khi chạy).
struct BoxedMeasure(Box<dyn TextMeasure>);

impl TextMeasure for BoxedMeasure {
    fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
        self.0.measure(text, style)
    }
}

#[test]
#[ignore = "bench: chạy với --ignored --nocapture"]
fn text_area_bench() {
    println!(
        "TextArea bench: {PARAGRAPHS} đoạn, ô 600 × 20 dòng, qua Harness (đường đo mặc định của UiApp)"
    );
    run("fixed", &mut || Box::new(FixedAdvanceMeasure::default()));
    run_long_preedit("fixed", &mut || Box::new(FixedAdvanceMeasure::default()));
    // Thiếu font: panic ở đây (sau phần không cần font), không bao giờ "đạt" mà chưa kiểm ngân sách engine.
    drop(system_text());
    let (first, typing, press, drag) = run("engine-measure", &mut || {
        Box::new(EngineMeasure(system_text()))
    });
    let (long_press, long_drag) = run_long_preedit("engine-measure", &mut || {
        Box::new(EngineMeasure(system_text()))
    });
    assert!(first <= 20.0, "khung đầu p50 {first:.3} ms > 20 ms");
    assert!(typing <= 4.0, "gõ p50 {typing:.3} ms > 4 ms");
    assert!(press <= 1.0, "nhấn p50 {press:.3} ms > 1 ms");
    assert!(drag <= 1.0, "kéo p50 {drag:.3} ms > 1 ms");
    assert!(
        long_press <= 1.0,
        "nhấn dòng dài + preedit p50 {long_press:.3} ms > 1 ms"
    );
    assert!(
        long_drag <= 1.0,
        "kéo dòng dài + preedit p50 {long_drag:.3} ms > 1 ms"
    );
}
