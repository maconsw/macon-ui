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
//! - **Thuộc tính** (mọi lời gọi `frame_of`, `CaretStops::x_at`/`x_in`, `TextFrame::targets`/`ime_area`,
//!   `TextFrames::hit`, `MeasureCaret::caret_positions` không panic):
//!   1. bảng của khung có đúng các ranh giới của oracle, hoành độ hữu hạn, ≥ 0, không giảm (bản đo mô hình: đúng tổng
//!      bề rộng); dựng lại với khung trước cùng chữ thì dùng lại bảng;
//!   2. gạch chân preedit là dãy grapheme **nhỏ nhất phủ** preedit (từ ranh giới ≤ đầu tới ranh giới ≥ cuối), nên rộng
//!      > 0 khi preedit không rỗng và các grapheme nó chạm có bề rộng;
//!   3. con trỏ IME nằm trong gạch chân: ở đầu preedit là đầu gạch chân, ở cuối là cuối gạch chân; không có preedit thì
//!      đúng hoành độ của ranh giới con trỏ; vùng chọn đúng hai đầu của nó;
//!   4. vùng IME hữu hạn, nằm trong `bounds` của khung và trong cửa sổ;
//!   5. (r7) tập đích của khung **bằng từng điểm** tập đích của mô hình tham chiếu ([`reference_targets`]: ranh giới
//!      oracle của chuỗi đã chốt ngoài vùng bị thay mà hoành độ nằm ngoài hẳn gạch chân, cộng hai đầu vùng bị thay ở hai
//!      đầu gạch chân); nhấn ở mọi hoành độ mẫu (NaN, vô cực, quanh mỗi điểm đích, đúng và quanh trung điểm của hai
//!      đích liền nhau, hai phía trung điểm gạch chân) cho **đúng** byte của mô hình (điểm gần nhất quét tuyến tính,
//!      bằng nhau: chỉ số nhỏ nhất), là ranh giới oracle của chuỗi đã chốt, không trong vùng bị thay, và nhấn trong gạch
//!      chân cho đúng một đầu vùng bị thay. Ca cố định viết tay: [`hit_tests_on_merged_and_replacing_preedits_match_hand_computed_targets`];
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
    let (mut with_preedit_targets, mut committed_start_excluded) = (0, 0);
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
        // Codex u8b-r8 #4: cùng đầu vào thì tập đích của preedit cũng được dùng lại, không dựng lại.
        match (&frame.targets, &again.targets) {
            (Some(a), Some(b)) => assert!(Arc::ptr_eq(a, b), "dùng lại tập đích: {what}"),
            (None, None) => {}
            _ => panic!("có preedit ở một khung mà không ở khung kia: {what}"),
        }
        assert_eq!(frame, again, "{what}");

        // 1. Bảng: ranh giới oracle; hoành độ hữu hạn, ≥ 0, không giảm; bản đo mô hình: đúng tổng bề rộng.
        let painted = frame.painted().to_owned();
        let (shown, range) = edit.display();
        assert_eq!(painted, if shown.is_empty() { "" } else { shown.as_str() });
        let bytes = oracle_boundaries(&painted);
        let xs = frame.stops.xs().to_vec();
        assert_eq!(frame.stops.bytes(), bytes, "{what}");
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

        // 5. Tập đích và hit-test: đúng **từng** điểm của mô hình tham chiếu, và đúng byte mong đợi ở mọi hoành độ mẫu.
        let model_targets = reference_targets(&committed, &edit, &bytes, &xs);
        let (txs, tbytes) = frame.targets();
        assert_eq!(
            (txs, tbytes),
            (&model_targets.xs[..], &model_targets.bytes[..]),
            "{what}: tập đích"
        );
        if range.is_some() {
            with_preedit_targets += 1;
            if !model_targets.bytes.contains(&0) {
                committed_start_excluded += 1;
            }
        }
        check_hits(
            &frame,
            &edit,
            &model_targets,
            rng.range(-50.0, 400.0),
            &what,
        );
    }
    // Sinh dữ liệu chạm đúng lớp lỗi: nhiều preedit, trong đó có preedit mà biên nằm giữa một grapheme của chữ đã vẽ.
    assert!(preedits > CASES / 4, "{preedits}");
    assert!(merged > CASES / 50, "{merged}");
    assert!(with_preedit_targets > CASES / 4, "{with_preedit_targets}");
    // Có trường hợp byte 0 của chuỗi đã chốt bị cụm preedit nuốt (lỗi Codex u8b-r7 #1 ở dạng ngẫu nhiên).
    assert!(committed_start_excluded > 0, "{committed_start_excluded}");
}

/// Tập đích tham chiếu `(hoành độ, byte của chuỗi đã chốt)` của khung vẽ `edit` (`painted_b`/`xs`: ranh giới **oracle**
/// của chữ đã vẽ và hoành độ của bảng), viết theo **nghĩa**, quét tuyến tính, không gọi mã của crate: mỗi ranh giới
/// grapheme (oracle) `c` của chuỗi đã chốt nằm trên chữ đã vẽ tại byte `p(c)` (trước vùng chọn: giữ; sau vùng chọn: dịch
/// theo chênh lệch độ dài preedit/vùng chọn; trong vùng chọn: bị preedit che, không phải đích), hoành độ là của ranh
/// giới oracle `≤ p(c)`. Ranh giới mà hoành độ nằm trong gạch chân `[x0, x1]` (dãy grapheme nhỏ nhất phủ preedit) **không**
/// phải đích; gạch chân đại diện bởi hai đầu vùng bị thay ở `x0` và `x1`.
fn reference_targets(
    committed: &str,
    edit: &TextEditState,
    painted_b: &[usize],
    xs: &[f32],
) -> Reference {
    let committed_b = oracle_boundaries(committed);
    let Some(r) = edit.display().1 else {
        return Reference {
            xs: xs.to_vec(),
            bytes: painted_b.to_vec(),
            underline: None,
        };
    };
    let sel = edit.selection();
    // Gạch chân: từ ranh giới ≤ đầu preedit tới ranh giới ≥ cuối preedit (thuộc tính 2).
    let (x0, x1) = (
        floor_x(painted_b, xs, r.start),
        ceil_x(painted_b, xs, r.end),
    );
    let mut before = Vec::new();
    let mut after = Vec::new();
    for &c in &committed_b {
        let x = if c <= sel.start {
            floor_x(painted_b, xs, c)
        } else if c >= sel.end {
            floor_x(painted_b, xs, c - sel.end + r.end)
        } else {
            continue;
        };
        if x < x0 {
            before.push((x, c));
        } else if x > x1 {
            after.push((x, c));
        }
    }
    let (xs, bytes) = before
        .into_iter()
        .chain([(x0, sel.start), (x1, sel.end)])
        .chain(after)
        .unzip();
    Reference {
        xs,
        bytes,
        underline: Some((x0, x1)),
    }
}

/// Tập đích tham chiếu và hai đầu gạch chân (có preedit).
struct Reference {
    xs: Vec<f32>,
    bytes: Vec<usize>,
    underline: Option<(f32, f32)>,
}

/// Chỉ số đích cho nhấn tại `x`, quét tuyến tính: NaN → đầu; quá hoành độ cuối → cuối; còn lại so điểm **gần nhất bên
/// trái** (hoành độ lớn nhất `≤ x`) với điểm **gần nhất bên phải** (nhỏ nhất `≥ x`), mỗi bên là chỉ số đầu của dãy
/// trùng; cách đều: bên trái. (Không so khoảng cách tới mọi điểm: với hoành độ rác cỡ 1e30, `|x − v|` làm tròn bằng
/// nhau cho cả những điểm không kề.)
fn reference_nearest(xs: &[f32], x: f32) -> usize {
    if x.is_nan() {
        return 0;
    }
    if x > xs[xs.len() - 1] {
        return xs.len() - 1;
    }
    let first_of = |v: f32| xs.iter().position(|&w| w == v).expect("có");
    let left = xs.iter().copied().filter(|&v| v <= x).reduce(f32::max);
    let right = xs.iter().copied().filter(|&v| v >= x).reduce(f32::min);
    match (left, right) {
        (Some(l), Some(r)) if x - l <= r - x => first_of(l),
        (_, Some(r)) => first_of(r),
        (Some(l), None) => first_of(l),
        (None, None) => 0,
    }
}

/// Nhấn ở mọi hoành độ mẫu (NaN, vô cực, mỗi điểm đích ± 0,5, trung điểm giữa hai đích liền nhau ± 0,25 và **đúng**
/// trung điểm (cách đều), hai phía trung điểm gạch chân, `extra`): kết quả **bằng** byte của mô hình tham chiếu; thêm
/// các bất biến độc lập: ranh giới grapheme (oracle) của chuỗi đã chốt, không trong vùng bị thay, nhấn **trong** gạch chân
/// cho đúng một đầu vùng bị thay, và thuộc tập đích của khung.
fn check_hits(frame: &TextFrame, edit: &TextEditState, model: &Reference, extra: f32, what: &str) {
    let (rxs, rbytes, underline) = (&model.xs, &model.bytes, model.underline);
    let id = WidgetId::from_keys(["t"]);
    let committed = edit.text();
    let committed_b = oracle_boundaries(committed);
    let sel = edit.selection();
    let mut frames = TextFrames::default();
    frames.insert(id.clone(), frame.clone());
    let mut probes = vec![f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1e9, 1e9, extra];
    for &x in rxs {
        probes.extend([x - 0.5, x, x + 0.5]);
    }
    for w in rxs.windows(2) {
        let m = (w[0] + w[1]) / 2.0;
        probes.extend([m - 0.25, m, m + 0.25]);
    }
    // Hai phía trung điểm gạch chân và sát hai đầu bên trong.
    if let Some((x0, x1)) = underline {
        let m = (x0 + x1) / 2.0;
        probes.extend([m - 0.25, m, m + 0.25, x0 + 0.1, x1 - 0.1]);
    }
    let (txs, tbytes) = frame.targets();
    for x in probes {
        let at = Point::new(frame.origin.x + x, frame.origin.y);
        let hit = frames.hit(&id, committed, at);
        // Hoành độ cục bộ mà `hit` thấy (cộng rồi trừ gốc có thể làm tròn: mẫu cách đều phải so trên đúng giá trị đó).
        let x = at.x - frame.origin.x;
        let expected = rbytes[reference_nearest(rxs, x)];
        assert_eq!(hit, Some(expected), "{what}: nhấn tại {x}");
        assert!(committed_b.contains(&expected), "{what}: {x} → {expected}");
        // Có preedit thì vùng chọn là vùng bị thay (không preedit: nhấn trong vùng chọn là hợp lệ).
        assert!(
            underline.is_none() || !(sel.start < expected && expected < sel.end),
            "{what}: {x} → {expected} trong vùng bị thay {sel:?}"
        );
        if let Some((x0, x1)) = underline
            && x0 < x
            && x < x1
        {
            assert!(
                expected == sel.start || expected == sel.end,
                "{what}: nhấn trong gạch chân tại {x} → {expected}, vùng bị thay {sel:?}"
            );
        }
        assert!(
            tbytes.contains(&expected) && txs.len() == tbytes.len(),
            "{what}: {expected} thuộc tập đích"
        );
    }
}

/// Khung vẽ (bản đo mô hình, gốc 0, ô focus rộng 400 dp, không cuộn) của chuỗi đã chốt `committed` với vùng chọn
/// `anchor..caret` và preedit `preedit`.
fn model_frame(
    committed: &str,
    anchor: usize,
    caret: usize,
    preedit: &str,
) -> (TextFrame, TextEditState) {
    model_frame_after(committed, anchor, caret, preedit, None)
}

/// Như [`model_frame`], với khung đã chốt `previous` của ô (dùng lại bảng và tập đích).
fn model_frame_after(
    committed: &str,
    anchor: usize,
    caret: usize,
    preedit: &str,
    previous: Option<&TextFrame>,
) -> (TextFrame, TextEditState) {
    let theme = Theme::light();
    let id = WidgetId::from_keys(["t"]);
    let tree: Element<()> = Element::column(vec![
        Element::text_input(TextInput::new(committed.to_owned(), |_| ())).with_key("t"),
    ]);
    let mut runtime = UiRuntime::new();
    runtime.reconcile(&tree).expect("cây hợp lệ");
    let mut edit = TextEditState::new(committed.to_owned());
    edit.apply(EditCommand::SetCaret {
        byte: anchor,
        select: false,
    });
    edit.apply(EditCommand::SetCaret {
        byte: caret,
        select: true,
    });
    assert_eq!(edit.selection(), anchor.min(caret)..anchor.max(caret));
    edit.apply(EditCommand::SetPreedit(Preedit::new(preedit, None)));
    runtime.set_edit(&id, Some(edit.clone()));
    runtime.set_focus(Some(id.clone()));
    let node = LayoutNode::new(id.clone(), "text_input", rect(0.0, 0.0, 400.0, 30.0));
    let input = FrameInput {
        theme: &theme,
        scale: 1.0,
        window: rect(0.0, 0.0, 400.0, 300.0),
        caret_on: true,
        generation: 0,
    };
    let spec = FrameSpec {
        style: TextStyle::new(14.0),
        placeholder: "",
        disabled: false,
    };
    let frame = frame_of(
        &id,
        &spec,
        &node,
        &runtime,
        previous,
        &mut Metrics::Model,
        &input,
    )
    .expect("vùng nội dung có diện tích");
    assert_eq!(frame.origin.x, 0.0);
    (frame, edit)
}

/// Codex u8b-r8 #4: tập đích của khung có preedit được **dùng lại** (cùng `Arc`, không dựng) khi bảng (cùng `Arc`), cấu
/// trúc preedit và phần bị che của chuỗi đã chốt giống khung trước; khác một trong các khoá thì dựng lại, và tập dựng lại
/// bằng tập dựng từ đầu (không có khung trước).
#[test]
fn preedit_targets_are_reused_exactly_when_their_inputs_match() {
    let builds = || HIT_TARGET_BUILDS.with(std::cell::Cell::get);
    let (first, _) = model_frame("xabcy", 1, 4, "z");
    let targets = |f: &TextFrame| Arc::clone(f.targets.as_ref().expect("có preedit"));
    // Cùng đầu vào (khung nhấp nháy, vẽ lại): không dựng.
    let before = builds();
    let (again, _) = model_frame_after("xabcy", 1, 4, "z", Some(&first));
    assert_eq!(builds(), before, "cùng đầu vào: không dựng lại tập đích");
    assert!(Arc::ptr_eq(&targets(&first), &targets(&again)));
    // Cùng chữ đã vẽ (`xzy`) và cấu trúc, khác phần bị che (`abc` → `pqr`): bảng dùng chung, tập dựng lại.
    let before = builds();
    let (other, _) = model_frame_after("xpqry", 1, 4, "z", Some(&first));
    assert!(Arc::ptr_eq(&first.stops, &other.stops), "cùng chữ đã vẽ");
    assert_eq!(builds(), before + 1, "khác phần bị che: dựng lại");
    let (fresh, _) = model_frame("xpqry", 1, 4, "z");
    assert_eq!(other.targets(), fresh.targets());
    // Khác cấu trúc (vùng bị thay `1..3`, chữ đã vẽ `xzcy` khác): dựng lại.
    let before = builds();
    let (moved, _) = model_frame_after("xabcy", 1, 3, "z", Some(&first));
    assert_eq!(builds(), before + 1, "khác cấu trúc: dựng lại");
    assert_eq!(moved.targets(), model_frame("xabcy", 1, 3, "z").0.targets());
}

/// Codex u8b-r7 #2: ca cố định, kỳ vọng **viết tay** (tập đích và byte ở từng hoành độ), kiểm cả với mô hình tham chiếu.
/// Bản đo mô hình: chữ Latin 7 dp, dấu tổ hợp và ZWJ 0, `界`/`한` 14, emoji người 16. Mỗi ca có hoành độ mà cách cũ
/// (chọn ranh giới chữ đã vẽ rồi quy đổi) cho byte khác, ghi ở chú thích.
#[test]
fn hit_tests_on_merged_and_replacing_preedits_match_hand_computed_targets() {
    type Case = (
        &'static str,
        &'static str,
        usize,
        usize,
        &'static str,
        &'static [f32],
        &'static [usize],
        &'static [(f32, usize)],
    );
    let cases: &[Case] = &[
        // Codex: `abc`, chọn `b`, preedit U+0301 → `a\u{301}c` (0, 7, 14). Cụm `a\u{301}` nuốt byte 0. Cách cũ: x = 2
        // → ranh giới 0 → byte 0 (ngoài vùng bị thay).
        (
            "chọn b, U+0301 ghép với a",
            "abc",
            1,
            2,
            "\u{301}",
            &[0.0, 7.0, 14.0],
            &[1, 2, 3],
            &[
                (-1.0, 1),
                (2.0, 1),
                (3.5, 1),
                (3.6, 2),
                (10.5, 2),
                (10.6, 3),
                (99.0, 3),
            ],
        ),
        // Không chọn gì, U+0301 chèn sau `a` → `a\u{301}bc`: hai đầu vùng bị thay đều là 1. Cách cũ: x = 1 → 0.
        (
            "chèn U+0301 sau a",
            "abc",
            1,
            1,
            "\u{301}",
            &[0.0, 7.0, 14.0, 21.0],
            &[1, 1, 2, 3],
            &[(1.0, 1), (5.0, 1), (10.5, 1), (10.6, 2), (25.0, 3)],
        ),
        // Preedit ghép với grapheme **sau**: `\u{301}b`, con trỏ 0, preedit `a` → `a\u{301}b` (0, 7, 14); byte 2 (sau
        // dấu) nằm dưới gạch chân, không phải đích. Cách cũ: x = 5 → ranh giới 3 → byte 2.
        (
            "a ghép với U+0301 sau",
            "\u{301}b",
            0,
            0,
            "a",
            &[0.0, 7.0, 14.0],
            &[0, 0, 3],
            &[(5.0, 0), (7.0, 0), (10.5, 0), (10.6, 3), (20.0, 3)],
        ),
        // Preedit chèn giữa: `abc`, con trỏ 1, preedit `xy` → `axybc` (0, 7, 14, 21, 28, 35).
        (
            "chèn giữa",
            "abc",
            1,
            1,
            "xy",
            &[0.0, 7.0, 21.0, 28.0, 35.0],
            &[0, 1, 1, 2, 3],
            &[
                (3.5, 0),
                (3.6, 1),
                (14.0, 1),
                (24.5, 1),
                (24.6, 2),
                (40.0, 3),
            ],
        ),
        // Thay vùng chọn: `abcd`, chọn `bc`, preedit `x界` → `ax界d` (0, 7, 14, 28, 35). Cách cũ: x = 19 → ranh giới 2
        // (14 dp, giữa preedit) → đầu (1); một bước: gần cuối gạch chân (28) hơn → 3.
        (
            "thay vùng chọn",
            "abcd",
            1,
            3,
            "x界",
            &[0.0, 7.0, 28.0, 35.0],
            &[0, 1, 3, 4],
            &[(17.5, 1), (17.6, 3), (19.0, 3), (31.5, 3), (31.6, 4)],
        ),
        // CJK: `a界b`, chọn `界`, preedit `한한` → `a한한b` (0, 7, 21, 35, 42). Cách cũ: x = 22 → ranh giới giữa hai `한`
        // (21) → cách đều → đầu (1); một bước: x = 22 gần cuối gạch chân (35) hơn → 4.
        (
            "CJK thay vùng chọn",
            "a界b",
            4,
            1,
            "한한",
            &[0.0, 7.0, 35.0, 42.0],
            &[0, 1, 4, 5],
            &[(21.0, 1), (22.0, 4), (38.5, 4), (38.6, 5)],
        ),
        // Grapheme rộng 0 ngay trước gạch chân: `\u{301}` đứng đầu (một grapheme, 0 dp), con trỏ 2, preedit `a` →
        // `\u{301}a` (0, 0, 7). Byte 0 ở **cùng** hoành độ với đầu gạch chân, nhỏ hơn, nên quy tắc "đầu dãy trùng" sẽ
        // chọn nó nếu nó thuộc tập; nó không thuộc tập. Cách cũ: x = 2 → ranh giới 0 → byte 0.
        (
            "dấu tổ hợp đứng đầu rộng 0",
            "\u{301}",
            2,
            2,
            "a",
            &[0.0, 7.0],
            &[2, 2],
            &[(-1.0, 2), (0.0, 2), (2.0, 2), (5.0, 2), (99.0, 2)],
        ),
        // ZWJ: `👩`, con trỏ 0, preedit `👨` + ZWJ → `👨‍👩` một grapheme (0, 32): cả chuỗi dưới gạch chân, mọi nhấn về
        // chỗ chèn 0. Cách cũ: x = 30 → ranh giới 11 → byte 4.
        (
            "ZWJ ghép với emoji sau",
            "\u{1F469}",
            0,
            0,
            "\u{1F468}\u{200D}",
            &[0.0, 32.0],
            &[0, 0],
            &[(-1.0, 0), (16.0, 0), (30.0, 0), (99.0, 0)],
        ),
        // ZWJ ghép với emoji trước: `👨‍` (ZWJ cuối) + `b`, con trỏ 7 (sau ZWJ), preedit `👩` → `👨‍👩b` (0, 32, 39); byte
        // 0 bị cụm nuốt. Cách cũ: x = 5 → ranh giới 0 → byte 0.
        (
            "emoji sau ZWJ đã chốt",
            "\u{1F468}\u{200D}b",
            7,
            7,
            "\u{1F469}",
            &[0.0, 32.0, 39.0],
            &[7, 7, 8],
            &[(5.0, 7), (16.0, 7), (35.5, 7), (35.6, 8)],
        ),
    ];
    for &(name, committed, anchor, caret, preedit, txs, tbytes, hits) in cases {
        let (frame, edit) = model_frame(committed, anchor, caret, preedit);
        assert_eq!(frame.targets(), (txs, tbytes), "{name}: tập đích");
        let painted = frame.painted().to_owned();
        let painted_b = oracle_boundaries(&painted);
        let model = reference_targets(committed, &edit, &painted_b, frame.stops.xs());
        assert_eq!(
            (&model.xs[..], &model.bytes[..]),
            (txs, tbytes),
            "{name}: mô hình tham chiếu"
        );
        let mut frames = TextFrames::default();
        let id = WidgetId::from_keys(["t"]);
        frames.insert(id.clone(), frame.clone());
        for &(x, expected) in hits {
            assert_eq!(
                frames.hit(&id, committed, Point::new(x, frame.origin.y)),
                Some(expected),
                "{name}: nhấn tại {x}"
            );
        }
        check_hits(&frame, &edit, &model, 0.0, name);
    }
}
