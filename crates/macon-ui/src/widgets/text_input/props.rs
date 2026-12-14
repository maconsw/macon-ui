//! Kiểm tra theo thuộc tính của khung đã vẽ (Codex u8b-r6): vòng 7 của cùng khu vực (`TextFrame`, ánh xạ
//! preedit/con trỏ, bảng `CaretStops`) đều là lỗi "trường hợp biên Unicode/preedit", nên lớp lỗi được đóng bằng **một mô
//! hình tham chiếu** chạy trên đầu vào ngẫu nhiên thay vì thêm từng ví dụ.
//!
//! - **Sinh** (PRNG `SplitMix64` tự viết, seed cố định, không thêm phụ thuộc): chuỗi đã chốt và preedit từ bảng chữ
//!   [`ALPHABET`] (ASCII, khoảng trắng, `é` dựng sẵn, dấu tổ hợp U+0301/U+0302 kể cả đứng đầu chuỗi, ZWJ, VS16, emoji và
//!   chuỗi emoji ZWJ, cờ bằng cặp regional indicator, CJK, Hangul, chữ toàn khổ); điểm neo và con trỏ ở byte bất kỳ (kể
//!   cả giữa ký tự), preedit có khoảng con trỏ hợp lệ hay không, độ lệch cuộn, vùng nội dung, clip của tổ tiên (kể cả rời
//!   cửa sổ), tỉ lệ; ô focus hay không; bản đo con trỏ **hợp lệ** (mô hình: mỗi ký tự một bề rộng riêng, 0 cho dấu tổ hợp
//!   và ZWJ; `MeasureCaret` thật) và **không hợp lệ** (NaN, vô cực, âm, giảm, thiếu hay thừa phần tử); `stops` hợp lệ và
//!   không hợp lệ cho `MeasureCaret`.
//! - **Oracle** hiển nhiên đúng, không dùng bộ tách của engine: [`oracle_boundaries`] là bộ tách grapheme viết riêng cho
//!   đúng bảng chữ này (UAX #29: GB9 không ngắt trước Extend/ZWJ, GB11 `ExtPict Extend* ZWJ × ExtPict`, GB12/13 cặp
//!   regional indicator; bảng chữ không có Control, Prepend, SpacingMark, jamo L/V/T nên mọi chỗ khác đều ngắt), và
//!   hoành độ của một ranh giới trong bản đo mô hình là tổng bề rộng ký tự đứng trước nó.
//! - **Thuộc tính** (mọi lời gọi `frame_of`, `CaretStops::x_at`/`x_in`, `TextFrame::to_committed`/`ime_area`,
//!   `TextFrames::hit`, `MeasureCaret::caret_positions` không panic):
//!   1. bảng của khung có đúng các ranh giới của oracle, hoành độ hữu hạn, ≥ 0, không giảm (bản đo mô hình: đúng tổng
//!      bề rộng); dựng lại với khung trước cùng chữ thì dùng lại bảng;
//!   2. gạch chân preedit là dãy grapheme **nhỏ nhất phủ** preedit (từ ranh giới ≤ đầu tới ranh giới ≥ cuối), nên rộng
//!      > 0 khi preedit không rỗng và các grapheme nó chạm có bề rộng;
//!   3. con trỏ IME nằm trong gạch chân: ở đầu preedit là đầu gạch chân, ở cuối là cuối gạch chân; không có preedit thì
//!      đúng hoành độ của ranh giới con trỏ; vùng chọn đúng hai đầu của nó;
//!   4. vùng IME hữu hạn, nằm trong `bounds` của khung và trong cửa sổ;
//!   5. ánh xạ chữ đã vẽ → chuỗi đã chốt không giảm, trong độ dài, trên ranh giới ký tự; nhấn chuột ở **mọi** hoành độ
//!      (kể cả NaN, vô cực) cho một ranh giới grapheme (oracle) của chuỗi đã chốt;
//!   6. `MeasureCaret`: `stops` hợp lệ cho đúng số phần tử, không giảm; không hợp lệ cho `Vec` rỗng (rustdoc).

use super::*;
use crate::layouts::FixedAdvanceMeasure;

/// Số trường hợp ngẫu nhiên của mỗi thuộc tính.
const CASES: usize = 3000;

/// PRNG `SplitMix64`: đủ đều cho sinh dữ liệu thử, xác định theo seed.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Số nguyên đều trong `0..n` (`n > 0`).
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn chance(&mut self, num: usize, den: usize) -> bool {
        self.below(den) < num
    }

    /// Số thực đều trong `[lo, hi)`.
    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (self.next() >> 40) as f32 / (1u64 << 24) as f32 * (hi - lo)
    }

    fn pick<T: Copy>(&mut self, xs: &[T]) -> T {
        xs[self.below(xs.len())]
    }
}

/// Bảng chữ của mọi chuỗi sinh ra.
const ALPHABET: &[char] = &[
    'a',
    'b',
    ' ',
    'é',
    '\u{0301}',
    '\u{0302}',
    '\u{200D}',
    '\u{FE0F}',
    '\u{1F468}',
    '\u{1F469}',
    '\u{1F467}',
    '\u{2764}',
    '\u{1F1FB}',
    '\u{1F1F3}',
    '界',
    '한',
    'Ａ',
];

/// Lớp ngắt grapheme (UAX #29) của các ký tự trong [`ALPHABET`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    Extend,
    Zwj,
    RegionalIndicator,
    Pictographic,
    Other,
}

fn class(c: char) -> Class {
    match c {
        '\u{0301}' | '\u{0302}' | '\u{FE0F}' => Class::Extend,
        '\u{200D}' => Class::Zwj,
        '\u{1F1E6}'..='\u{1F1FF}' => Class::RegionalIndicator,
        '\u{1F468}' | '\u{1F469}' | '\u{1F467}' | '\u{2764}' => Class::Pictographic,
        _ => Class::Other,
    }
}

/// Bề rộng (dp) của một ký tự trong bản đo mô hình: dấu tổ hợp, VS16 và ZWJ rộng 0; còn lại khác nhau theo loại.
fn char_width(c: char) -> f32 {
    match c {
        '\u{0301}' | '\u{0302}' | '\u{FE0F}' | '\u{200D}' => 0.0,
        '界' | '한' | 'Ａ' => 14.0,
        '\u{1F468}' | '\u{1F469}' | '\u{1F467}' => 16.0,
        '\u{2764}' => 12.0,
        '\u{1F1E6}'..='\u{1F1FF}' => 9.0,
        ' ' => 4.0,
        _ => 7.0,
    }
}

/// Hoành độ mô hình của byte `b`: tổng bề rộng các ký tự trước nó.
fn model_x(text: &str, b: usize) -> f32 {
    text.get(..b)
        .map_or(0.0, |p| p.chars().map(char_width).sum())
}

/// Ranh giới grapheme của `s` (chuỗi trên [`ALPHABET`]) theo đúng các luật UAX #29 áp dụng được cho bảng chữ này.
fn oracle_boundaries(s: &str) -> Vec<usize> {
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    let mut out = vec![0];
    // Số regional indicator liên tiếp kết thúc ở ký tự trước chỗ đang xét.
    let mut ri_run = 0;
    for i in 1..chars.len() {
        let (prev, next) = (class(chars[i - 1].1), class(chars[i].1));
        ri_run = if prev == Class::RegionalIndicator {
            ri_run + 1
        } else {
            0
        };
        let joined = match (prev, next) {
            // GB9: × (Extend | ZWJ).
            (_, Class::Extend | Class::Zwj) => true,
            // GB11: ExtPict Extend* ZWJ × ExtPict.
            (Class::Zwj, Class::Pictographic) => {
                chars[..i - 1]
                    .iter()
                    .rev()
                    .map(|&(_, c)| class(c))
                    .find(|&k| k != Class::Extend)
                    == Some(Class::Pictographic)
            }
            // GB12/13: cặp regional indicator.
            (Class::RegionalIndicator, Class::RegionalIndicator) => ri_run % 2 == 1,
            _ => false,
        };
        if !joined {
            out.push(chars[i].0);
        }
    }
    if !s.is_empty() {
        out.push(s.len());
    }
    out
}

fn random_text(rng: &mut Rng, max: usize) -> String {
    let n = rng.below(max + 1);
    (0..n).map(|_| rng.pick(ALPHABET)).collect()
}

/// Bản đo con trỏ của trường hợp thử.
enum Metrics {
    /// Mô hình: hoành độ = [`model_x`].
    Model,
    /// `MeasureCaret` thật trên bản đo 0,5 em mỗi ký tự.
    Real(MeasureCaret<FixedAdvanceMeasure>),
    /// Host sai hợp đồng: hoành độ rác, số phần tử tuỳ ý.
    Garbage(Rng),
}

impl CaretMetrics for Metrics {
    fn caret_positions(&mut self, text: &str, style: &TextStyle, stops: &[usize]) -> Vec<f32> {
        match self {
            Self::Model => stops.iter().map(|&b| model_x(text, b)).collect(),
            Self::Real(m) => m.caret_positions(text, style, stops),
            Self::Garbage(rng) => {
                let n = rng.below(stops.len() + 3);
                (0..n)
                    .map(|_| {
                        rng.pick(&[
                            f32::NAN,
                            f32::INFINITY,
                            f32::NEG_INFINITY,
                            -5.0,
                            0.0,
                            3.5,
                            40.0,
                            1e30,
                        ])
                    })
                    .collect()
            }
        }
    }
}

/// Hoành độ của bảng tại ranh giới lớn nhất `≤ b` / nhỏ nhất `≥ b`, tra tuyến tính trên ranh giới **oracle**.
fn floor_x(bytes: &[usize], xs: &[f32], b: usize) -> f32 {
    let i = bytes.iter().rposition(|&k| k <= b).unwrap_or(0);
    xs[i]
}

fn ceil_x(bytes: &[usize], xs: &[f32], b: usize) -> f32 {
    let i = bytes
        .iter()
        .position(|&k| k >= b)
        .unwrap_or(bytes.len() - 1);
    xs[i]
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::new(Point::new(x, y), Size::new(w, h))
}

fn finite(r: Rect) -> bool {
    [r.origin.x, r.origin.y, r.size.width, r.size.height]
        .iter()
        .all(|v| v.is_finite())
}

fn within(inner: Rect, outer: Rect, eps: f32) -> bool {
    inner.origin.x >= outer.origin.x - eps
        && inner.origin.y >= outer.origin.y - eps
        && inner.origin.x + inner.size.width <= outer.origin.x + outer.size.width + eps
        && inner.origin.y + inner.size.height <= outer.origin.y + outer.size.height + eps
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() <= 1e-3 * (1.0 + a.abs().max(b.abs()))
}

/// Bộ tách oracle khớp bộ tách của crate (`grapheme_boundaries`, qua `text_index` của engine) trên bảng chữ: kiểm chính
/// oracle, và mọi chuỗi sinh ra ở các thuộc tính dưới.
#[test]
fn the_oracle_segmentation_matches_the_crate_on_the_alphabet() {
    let mut rng = Rng(0x5EED_0001);
    for _ in 0..CASES {
        let s = random_text(&mut rng, 12);
        assert_eq!(grapheme_boundaries(&s), oracle_boundaries(&s), "{s:?}");
    }
    // Các trường hợp oracle phải phân biệt.
    assert_eq!(oracle_boundaries("\u{0301}"), [0, 2]);
    assert_eq!(oracle_boundaries("a\u{0301}"), [0, 3]);
    assert_eq!(oracle_boundaries("\u{1F468}\u{200D}\u{1F469}"), [0, 11]);
    assert_eq!(oracle_boundaries("a\u{200D}\u{1F469}"), [0, 4, 8]);
    assert_eq!(oracle_boundaries("\u{1F1FB}\u{1F1F3}\u{1F1FB}"), [0, 8, 12]);
}

/// Thuộc tính 6: `MeasureCaret` (API công khai) với `stops` ngẫu nhiên, hợp lệ hay không: không panic; hợp lệ (tăng
/// ngặt, từ 0 tới độ dài, trên ranh giới ký tự) thì đúng số phần tử và không giảm; không hợp lệ thì rỗng.
#[test]
fn measure_caret_never_panics_and_answers_by_the_validity_of_stops() {
    let mut rng = Rng(0x5EED_0002);
    let style = TextStyle::new(14.0);
    for _ in 0..CASES {
        let text = random_text(&mut rng, 8);
        let mut stops: Vec<usize> = if rng.chance(1, 2) {
            oracle_boundaries(&text)
        } else {
            (0..rng.below(6))
                .map(|_| rng.below(text.len() + 3))
                .collect()
        };
        if rng.chance(1, 3) {
            stops.sort_unstable();
        }
        let valid = stops.first() == Some(&0)
            && stops.last() == Some(&text.len())
            && stops.windows(2).all(|w| w[0] < w[1])
            && stops.iter().all(|&b| text.is_char_boundary(b));
        let xs = MeasureCaret(FixedAdvanceMeasure::new(0.5)).caret_positions(&text, &style, &stops);
        if valid {
            assert_eq!(xs.len(), stops.len(), "{text:?} {stops:?}");
            assert!(
                xs.windows(2).all(|w| w[0] <= w[1]),
                "{text:?} {stops:?} {xs:?}"
            );
        } else {
            assert!(xs.is_empty(), "{text:?} {stops:?} {xs:?}");
        }
    }
}

/// Thuộc tính 1–5 trên khung đã vẽ của một ô (xem tài liệu module).
#[test]
fn text_frames_match_the_grapheme_model() {
    let mut rng = Rng(0x5EED_0003);
    let theme = Theme::light();
    let style = TextStyle::new(14.0);
    let window = rect(0.0, 0.0, 400.0, 300.0);
    let id = WidgetId::from_keys(["t"]);
    let (mut preedits, mut merged) = (0, 0);
    for case in 0..CASES {
        let committed = random_text(&mut rng, 10);
        let tree: Element<()> = Element::column(vec![
            Element::text_input(TextInput::new(committed.clone(), |_| ())).with_key("t"),
        ]);
        let mut runtime = UiRuntime::new();
        runtime.reconcile(&tree).expect("cây hợp lệ");
        let mut edit = TextEditState::new(committed.clone());
        let anchor = rng.below(committed.len() + 2);
        let caret = rng.below(committed.len() + 2);
        edit.apply(EditCommand::SetCaret {
            byte: anchor,
            select: false,
        });
        edit.apply(EditCommand::SetCaret {
            byte: caret,
            select: true,
        });
        let committed_b = oracle_boundaries(&committed);
        assert!(
            committed_b.contains(&edit.caret()),
            "{committed:?} {edit:?}"
        );
        if rng.chance(2, 3) {
            let text = random_text(&mut rng, 4);
            let cursor = match rng.below(4) {
                0 => None,
                1 => Some((0, 0)),
                2 => Some((text.len(), text.len())),
                _ => Some((rng.below(text.len() + 2), rng.below(text.len() + 2))),
            };
            edit.apply(EditCommand::SetPreedit(Preedit::new(text, cursor)));
        }
        runtime.set_edit(&id, Some(edit.clone()));
        let scroll = rng.pick(&[0.0, 5.0, 30.0, 500.0, -3.0, f32::NAN]);
        runtime.set_text_scroll_x(&id, scroll);
        let focused = rng.chance(4, 5);
        if focused {
            runtime.set_focus(Some(id.clone()));
        }
        let content = rect(
            rng.range(-100.0, 300.0),
            rng.range(-50.0, 250.0),
            rng.range(1.0, 250.0),
            rng.range(10.0, 60.0),
        );
        let mut node = LayoutNode::new(id.clone(), "text_input", content);
        node.clip = match rng.below(3) {
            0 => None,
            1 => Some(rect(
                rng.range(-50.0, 350.0),
                rng.range(-50.0, 250.0),
                rng.range(0.0, 200.0),
                rng.range(0.0, 100.0),
            )),
            _ => Some(rect(500.0, 400.0, 50.0, 50.0)),
        };
        let scale = rng.pick(&[1.0, 1.25, 2.0]);
        let input = FrameInput {
            theme: &theme,
            scale,
            window,
            caret_on: true,
            generation: 0,
        };
        let spec = FrameSpec {
            style,
            placeholder: if rng.chance(1, 2) { "Họ tên" } else { "" },
            disabled: false,
        };
        let model = rng.below(3);
        let mut metrics = match model {
            0 => Metrics::Model,
            1 => Metrics::Real(MeasureCaret(FixedAdvanceMeasure::new(0.5))),
            _ => Metrics::Garbage(Rng(rng.next())),
        };
        let what = format!("#{case}: {committed:?} {edit:?} model {model} scale {scale}");
        let frame = frame_of(&id, &spec, &node, &runtime, None, &mut metrics, &input)
            .expect("vùng nội dung có diện tích");
        let again = frame_of(
            &id,
            &spec,
            &node,
            &runtime,
            Some(&frame),
            &mut metrics,
            &input,
        )
        .expect("vùng nội dung có diện tích");
        assert!(
            Arc::ptr_eq(&frame.stops, &again.stops),
            "dùng lại bảng: {what}"
        );
        assert_eq!(frame, again, "{what}");

        // 1. Bảng: ranh giới oracle; hoành độ hữu hạn, ≥ 0, không giảm; bản đo mô hình: đúng tổng bề rộng.
        let painted = frame.painted().to_owned();
        let (shown, range) = edit.display();
        assert_eq!(painted, if shown.is_empty() { "" } else { shown.as_str() });
        let bytes = oracle_boundaries(&painted);
        let xs = frame.stops.xs.clone();
        assert_eq!(frame.stops.bytes, bytes, "{what}");
        assert_eq!(xs.len(), bytes.len(), "{what}");
        assert!(
            xs.iter().all(|x| x.is_finite() && *x >= 0.0),
            "{what} {xs:?}"
        );
        assert!(xs.windows(2).all(|w| w[0] <= w[1]), "{what} {xs:?}");
        if model == 0 {
            let expected: Vec<f32> = bytes.iter().map(|&b| model_x(&painted, b)).collect();
            assert_eq!(xs, expected, "{what}");
        }
        for b in 0..=painted.len() + 2 {
            let _ = frame.stops.x_at(b);
            let _ = frame.stops.x_in(&(b.min(1)..b), b);
        }

        // 2–4. Ô đang focus: gạch chân, con trỏ, vùng chọn, vùng IME.
        let origin_x = frame.origin.x;
        if focused {
            let caret_box = frame.caret.expect("ô focus có con trỏ");
            match (&range, edit.preedit()) {
                (Some(r), Some(p)) => {
                    preedits += 1;
                    if !bytes.contains(&r.start) || !bytes.contains(&r.end) {
                        merged += 1;
                    }
                    let x0 = floor_x(&bytes, &xs, r.start);
                    let x1 = ceil_x(&bytes, &xs, r.end);
                    let line = frame.underline.expect("preedit có gạch chân");
                    assert!(close(line.origin.x, origin_x + x0), "{what} {line:?}");
                    assert!(close(line.size.width, x1 - x0), "{what} {line:?}");
                    // Các grapheme preedit chạm có ký tự rộng > 0 (bản đo mô hình): gạch chân rộng > 0.
                    let lo = bytes.iter().rposition(|&k| k <= r.start).unwrap_or(0);
                    let hi = bytes
                        .iter()
                        .position(|&k| k >= r.end)
                        .unwrap_or(bytes.len() - 1);
                    if model == 0
                        && painted[bytes[lo]..bytes[hi]]
                            .chars()
                            .any(|c| char_width(c) > 0.0)
                    {
                        assert!(line.size.width > 0.0, "{what} {line:?}");
                    }
                    let c = r.start + p.cursor.map_or(p.text.len(), |(_, end)| end);
                    let at = |x: f32| snap_to_pixel(origin_x + x, scale);
                    let expected = if c == r.end {
                        x1
                    } else {
                        floor_x(&bytes, &xs, c)
                    };
                    assert_eq!(caret_box.origin.x, at(expected), "{what} con trỏ {c}");
                    assert!(
                        (at(x0)..=at(x1)).contains(&caret_box.origin.x),
                        "{what}: con trỏ IME trong gạch chân"
                    );
                    if c == r.start {
                        assert_eq!(caret_box.origin.x, at(x0), "{what}");
                    }
                    assert!(frame.selection.is_empty(), "{what}");
                }
                _ => {
                    assert!(frame.underline.is_none(), "{what}");
                    let x = floor_x(&bytes, &xs, edit.caret());
                    assert_eq!(
                        caret_box.origin.x,
                        snap_to_pixel(origin_x + x, scale),
                        "{what}"
                    );
                    let sel = edit.selection();
                    if sel.is_empty() {
                        assert!(frame.selection.is_empty(), "{what}");
                    } else {
                        let (a, b) = (
                            floor_x(&bytes, &xs, sel.start),
                            floor_x(&bytes, &xs, sel.end),
                        );
                        let [band] = frame.selection.as_slice() else {
                            panic!("{what}: một dải chọn");
                        };
                        assert!(close(band.origin.x, origin_x + a), "{what} {band:?}");
                        assert!(close(band.size.width, b - a), "{what} {band:?}");
                    }
                }
            }
            let area = frame.ime_area().expect("vùng IME hữu hạn");
            assert!(
                finite(area) && area.size.width >= 0.0 && area.size.height >= 0.0,
                "{what}"
            );
            assert!(
                within(area, frame.bounds, 1e-3),
                "{what} {area:?} {:?}",
                frame.bounds
            );
            assert!(within(area, window, 1e-3), "{what} {area:?}");
        } else {
            assert!(frame.caret.is_none() && frame.underline.is_none(), "{what}");
            assert_eq!(frame.ime_area(), None, "{what}");
        }

        // 5. Ánh xạ về chuỗi đã chốt và hit-test.
        let mut last = 0;
        for &b in &frame.stops.bytes {
            let r = frame.to_committed(b);
            assert!(r >= last, "{what}: không giảm");
            assert!(
                r <= committed.len() && committed.is_char_boundary(r),
                "{what}: {b} → {r}"
            );
            last = r;
        }
        let mut frames = TextFrames::default();
        frames.insert(id.clone(), frame.clone());
        let mut probes = vec![
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            -1e9,
            1e9,
            rng.range(-50.0, 400.0),
        ];
        for &x in &xs {
            probes.extend([x - 0.5, x, x + 0.5]);
        }
        for x in probes {
            let at = Point::new(origin_x + x, frame.origin.y);
            let hit = frames.hit(&id, edit.text(), at);
            assert!(
                hit.is_some_and(|b| committed_b.contains(&b)),
                "{what}: nhấn tại {x} → {hit:?}"
            );
        }
    }
    // Sinh dữ liệu chạm đúng lớp lỗi: nhiều preedit, trong đó có preedit mà biên nằm giữa một grapheme của chữ đã vẽ.
    assert!(preedits > CASES / 4, "{preedits}");
    assert!(merged > CASES / 50, "{merged}");
}
