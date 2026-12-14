//! Hit-test chuột của `TextInput` khi state đã đổi mà **chưa vẽ lại** (U8b r3): sự kiện tới trước `RedrawRequested`
//! (`Harness::send_before_redraw`). Hit-test chỉ đọc khung đã vẽ (chữ đã vẽ, gốc, kiểu chữ, độ cuộn của cùng một lần
//! vẽ) rồi đưa chỉ số sang chuỗi hiện tại theo tiền tố/hậu tố chung dài nhất (`text_input::map_painted_byte`):
//!
//! - vị trí trong tiền tố chung giữ nguyên; trong hậu tố chung (khi có) giữ khoảng cách tới cuối; còn lại (trên phần
//!   đã bị thay, hay ở cuối chữ đã vẽ khi không có hậu tố chung) về đầu phần thay đổi `p`;
//! - nên con trỏ luôn là ranh giới grapheme của chuỗi hiện tại và không bao giờ nằm sau chữ chưa vẽ trừ khi nó bám vào
//!   một chữ đã vẽ còn nguyên ở hậu tố chung: kết quả `r ≤ p`, hoặc hậu tố chung khác rỗng và `r ≥ len − s`.
//!
//! Bảng: {khớp, state dài hơn (chèn cuối, chèn đầu), ngắn hơn, thay giữa, app đổi giá trị, preedit đã vẽ, preedit chưa
//! vẽ} × {nhấn, kéo, nhả}; rồi mô hình ngẫu nhiên xen kẽ chèn chữ, xoá, di chuyển, preedit, nhấn, kéo, nhả và (thỉnh
//! thoảng) vẽ. Đo giả 0,5 em (7 dp/ký tự).
//!
//! Giá trị do app đổi: `view` chạy lười ở `RedrawRequested`, nên giá trị mới chỉ vào state ở khung kế, cùng lúc với
//! khung đã vẽ mới; giữa hai khung state giữ chuỗi do người dùng sửa (hàng "app đổi giá trị").

use macon_ui::components::Element;
use macon_ui::engine::display_list::{DisplayList, Primitive};
use macon_ui::engine::geometry::{Point, Size};
use macon_ui::engine::input::{ButtonState, Key, Modifiers, NamedKey, PointerButton};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::engine::text_index;
use macon_ui::id::WidgetId;
use macon_ui::layouts::Length;
use macon_ui::runtime::Ui;
use macon_ui::testing::Harness;
use macon_ui::widgets::text_input::TextInput;

const VIEWPORT: Size = Size {
    width: 600.0,
    height: 200.0,
};
/// Ô rộng 560: vùng nội dung 544 dp ≈ 77 ký tự; chuỗi ở đây ≤ 60 ký tự nên không cuộn ngang.
const WIDTH: f32 = 560.0;
const ADV: f32 = 7.0;

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Change(String),
}

#[derive(Default)]
struct Form {
    value: String,
    /// App viết hoa mọi giá trị nhận được (giá trị có điều khiển bị app đổi).
    upper: bool,
}

impl Ui for Form {
    type Msg = Msg;

    fn update(&mut self, Msg::Change(s): Msg) {
        self.value = if self.upper { s.to_uppercase() } else { s };
    }

    fn view(&self) -> Element<Msg> {
        Element::stack(vec![
            Element::column(vec![
                Element::text_input(TextInput::new(self.value.clone(), Msg::Change))
                    .with_key("name")
                    .width(Length::Fixed(WIDTH)),
            ])
            .with_key("main"),
        ])
    }
}

fn name() -> WidgetId {
    WidgetId::from_keys(["main", "name"])
}

fn start(value: &str, upper: bool) -> Harness<Form> {
    let mut h = Harness::new(
        Form {
            value: value.to_owned(),
            upper,
        },
        VIEWPORT,
    );
    h.key(NamedKey::Tab);
    assert_eq!(h.focused(), Some(name()));
    h
}

/// Gốc chữ của ô (đầu vùng nội dung) và tung độ giữa ô.
fn origin(h: &Harness<Form>) -> (f32, f32) {
    let r = h.rect_of(&name()).expect("ô có trong cây");
    (r.origin.x + 8.0, r.origin.y + r.size.height / 2.0)
}

/// Chữ của ô ở khung đã present gần nhất ("" khi không vẽ chữ nào).
fn painted(h: &Harness<Form>) -> String {
    fn walk(list: &DisplayList, out: &mut Vec<String>) {
        for p in list.iter() {
            match p {
                Primitive::Text(t) => out.push(t.text.clone()),
                Primitive::Clip(group) => walk(group.content(), out),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(h.presented().expect("đã vẽ"), &mut out);
    assert!(out.len() <= 1, "chỉ có chữ của ô: {out:?}");
    out.pop().unwrap_or_default()
}

/// (chuỗi đã chốt, con trỏ, điểm neo) của state hiện tại.
fn state(h: &Harness<Form>) -> (String, usize, usize) {
    let edit = h
        .ui_app()
        .runtime()
        .state(&name())
        .and_then(|s| s.edit.clone())
        .expect("ô có state soạn thảo");
    let sel = edit.selection();
    let caret = edit.caret();
    let anchor = if caret == sel.start {
        sel.end
    } else {
        sel.start
    };
    (edit.text().to_owned(), caret, anchor)
}

// Không dựng `Modifiers` bằng literal (struct có thể mở rộng ở engine).
#[allow(clippy::field_reassign_with_default)]
fn shift(on: bool) -> Modifiers {
    let mut m = Modifiers::default();
    m.shift = on;
    m
}

fn key_now(h: &mut Harness<Form>, k: NamedKey, shifted: bool) {
    let m = shift(shifted);
    h.send_before_redraw(PlatformEvent::key(
        Key::Named(k),
        ButtonState::Pressed,
        false,
        m,
    ));
    h.send_before_redraw(PlatformEvent::key(
        Key::Named(k),
        ButtonState::Released,
        false,
        m,
    ));
}

fn text_now(h: &mut Harness<Form>, s: &str) {
    h.send_before_redraw(PlatformEvent::TextInput(s.to_owned()));
}

fn preedit_now(h: &mut Harness<Form>, s: &str) {
    h.send_before_redraw(PlatformEvent::ImePreedit {
        text: s.to_owned(),
        cursor: None,
    });
}

fn button_now(h: &mut Harness<Form>, at: Point, state: ButtonState) {
    h.send_before_redraw(PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state,
        position: at,
    });
}

fn move_now(h: &mut Harness<Form>, at: Point) {
    h.send_before_redraw(PlatformEvent::PointerMoved { position: at });
}

/// Điểm của ranh giới thứ `chars` ký tự trên chữ đã vẽ (lệch 1 dp về phải, vẫn gần ranh giới đó nhất).
fn at_char(h: &Harness<Form>, chars: f32) -> Point {
    let (x, y) = origin(h);
    Point::new(x + chars * ADV + 1.0, y)
}

// ---------------------------------------------------------------------------------------------
// Bảng trạng thái × thao tác
// ---------------------------------------------------------------------------------------------

/// Một hàng của bảng: dựng khung đã vẽ, đổi state **không vẽ lại**, rồi các vị trí nhấn trên chữ đã vẽ (theo số ký tự
/// từ đầu chữ đã vẽ) và byte con trỏ mong đợi trên chuỗi hiện tại.
struct Row {
    name: &'static str,
    value: &'static str,
    upper: bool,
    /// Dựng trước khi vẽ (vào khung đã vẽ).
    before: fn(&mut Harness<Form>),
    /// Đổi state sau lần vẽ, không vẽ lại.
    after: fn(&mut Harness<Form>),
    painted: &'static str,
    current: &'static str,
    /// Chuỗi của state (và chữ đã vẽ) sau khung kế tiếp.
    redrawn: &'static str,
    /// (ký tự trên chữ đã vẽ, byte mong đợi trên chuỗi hiện tại).
    hits: &'static [(f32, usize)],
}

fn nothing(_: &mut Harness<Form>) {}

fn rows() -> Vec<Row> {
    vec![
        Row {
            name: "khớp",
            value: "abcd",
            upper: false,
            before: nothing,
            after: nothing,
            painted: "abcd",
            current: "abcd",
            redrawn: "abcd",
            hits: &[(0.0, 0), (1.0, 1), (2.0, 2), (3.0, 3), (4.0, 4), (40.0, 4)],
        },
        Row {
            // Lỗi r3: nhấn bên phải chữ đang thấy từng cho con trỏ sau "xy" chưa vẽ.
            name: "state dài hơn (chèn cuối)",
            value: "abcd",
            upper: false,
            before: nothing,
            after: |h| text_now(h, "xy"),
            painted: "abcd",
            current: "abcdxy",
            redrawn: "abcdxy",
            hits: &[(0.0, 0), (2.0, 2), (4.0, 4), (40.0, 4)],
        },
        Row {
            name: "state dài hơn (chèn đầu)",
            value: "abcd",
            upper: false,
            before: nothing,
            after: |h| {
                key_now(h, NamedKey::Home, false);
                text_now(h, "xy");
            },
            painted: "abcd",
            current: "xyabcd",
            redrawn: "xyabcd",
            // Tiền tố chung rỗng: đầu chuỗi giữ 0; còn lại bám hậu tố chung "abcd".
            hits: &[(0.0, 0), (1.0, 3), (3.0, 5), (4.0, 6), (40.0, 6)],
        },
        Row {
            name: "state ngắn hơn",
            value: "abcd",
            upper: false,
            before: nothing,
            after: |h| {
                key_now(h, NamedKey::Backspace, false);
                key_now(h, NamedKey::Backspace, false);
            },
            painted: "abcd",
            current: "ab",
            redrawn: "ab",
            hits: &[(0.0, 0), (1.0, 1), (2.0, 2), (3.0, 2), (4.0, 2), (40.0, 2)],
        },
        Row {
            name: "thay giữa",
            value: "abcd",
            upper: false,
            before: nothing,
            after: |h| {
                key_now(h, NamedKey::Home, false);
                key_now(h, NamedKey::ArrowRight, false);
                key_now(h, NamedKey::ArrowRight, true);
                key_now(h, NamedKey::ArrowRight, true);
                text_now(h, "XYZ");
            },
            painted: "abcd",
            current: "aXYZd",
            redrawn: "aXYZd",
            // p = 1 ("a"), s = 1 ("d"): "b|c" đã mất về p; trước/sau "d" bám "d".
            hits: &[(0.0, 0), (1.0, 1), (2.0, 1), (3.0, 4), (4.0, 5), (40.0, 5)],
        },
        Row {
            // `view` chạy lười ở `RedrawRequested`: giá trị app đổi ("ABCDX") chỉ vào state ở khung kế, **cùng lúc** với
            // khung đã vẽ mới; trước đó state giữ chuỗi vừa gõ.
            name: "app đổi giá trị",
            value: "abcd",
            upper: true,
            before: nothing,
            after: |h| text_now(h, "x"),
            painted: "abcd",
            current: "abcdx",
            redrawn: "ABCDX",
            hits: &[(0.0, 0), (2.0, 2), (4.0, 4), (40.0, 4)],
        },
        Row {
            name: "preedit đã vẽ",
            value: "abcd",
            upper: false,
            before: |h| {
                key_now(h, NamedKey::Home, false);
                key_now(h, NamedKey::ArrowRight, false);
                key_now(h, NamedKey::ArrowRight, false);
                preedit_now(h, "xy");
            },
            after: nothing,
            painted: "abxycd",
            current: "abcd",
            redrawn: "abcd",
            // Trên preedit: về chỗ chèn (2); "c|d" của chữ đã vẽ là byte 3 của chuỗi đã chốt.
            hits: &[
                (0.0, 0),
                (2.0, 2),
                (3.0, 2),
                (4.0, 2),
                (5.0, 3),
                (6.0, 4),
                (40.0, 4),
            ],
        },
        Row {
            name: "preedit chưa vẽ",
            value: "abcd",
            upper: false,
            before: nothing,
            after: |h| preedit_now(h, "xy"),
            painted: "abcd",
            current: "abcd",
            redrawn: "abcd",
            hits: &[(0.0, 0), (2.0, 2), (4.0, 4), (40.0, 4)],
        },
    ]
}

/// Dựng hàng `row` tới lúc ngay trước thao tác chuột: khung đã vẽ là `row.painted`, state là `row.current`.
fn staged(row: &Row) -> Harness<Form> {
    let mut h = start(row.value, row.upper);
    (row.before)(&mut h);
    h.render();
    assert_eq!(painted(&h), row.painted, "{}: chữ đã vẽ", row.name);
    (row.after)(&mut h);
    assert_eq!(state(&h).0, row.current, "{}: chuỗi hiện tại", row.name);
    assert_eq!(painted(&h), row.painted, "{}: chưa vẽ lại", row.name);
    h
}

fn assert_valid(row: &Row, byte: usize, what: &str) {
    assert_eq!(
        text_index::is_grapheme_boundary(row.current, byte),
        Ok(true),
        "{} / {what}: {byte} không phải ranh giới grapheme của {:?}",
        row.name,
        row.current
    );
}

#[test]
fn press_on_a_stale_frame_maps_the_painted_position_to_the_current_text() {
    for row in rows() {
        for &(chars, expected) in row.hits {
            let mut h = staged(&row);
            let p = at_char(&h, chars);
            move_now(&mut h, p);
            button_now(&mut h, p, ButtonState::Pressed);
            let (text, caret, anchor) = state(&h);
            assert_eq!(text, row.current, "{}: nhấn không đổi chuỗi", row.name);
            assert_valid(&row, caret, "nhấn");
            assert_eq!(
                (caret, anchor),
                (expected, expected),
                "{}: nhấn tại ký tự {chars} của {:?} trên {:?}",
                row.name,
                row.painted,
                row.current
            );
            // Nhả: không đổi gì.
            button_now(&mut h, p, ButtonState::Released);
            assert_eq!(state(&h), (row.current.to_owned(), expected, expected));
            // Vẽ lại: khung mới là chuỗi của state, con trỏ vẫn trên ranh giới grapheme.
            h.render();
            assert_eq!(painted(&h), row.redrawn, "{}: sau khi vẽ lại", row.name);
            let (text, caret, _) = state(&h);
            assert_eq!(text, row.redrawn);
            assert_eq!(
                text_index::is_grapheme_boundary(&text, caret),
                Ok(true),
                "{}: sau khi vẽ lại",
                row.name
            );
        }
    }
}

#[test]
fn drag_on_a_stale_frame_selects_between_mapped_positions() {
    for row in rows() {
        let anchor_expected = row.hits[0].1;
        for &(chars, expected) in row.hits {
            let mut h = staged(&row);
            let from = at_char(&h, 0.0);
            let to = at_char(&h, chars);
            move_now(&mut h, from);
            button_now(&mut h, from, ButtonState::Pressed);
            move_now(&mut h, to);
            let (text, caret, anchor) = state(&h);
            assert_eq!(text, row.current);
            assert_valid(&row, caret, "kéo");
            assert_eq!(
                (caret, anchor),
                (expected, anchor_expected),
                "{}: kéo từ đầu tới ký tự {chars}",
                row.name
            );
            button_now(&mut h, to, ButtonState::Released);
            assert_eq!(
                state(&h),
                (row.current.to_owned(), expected, anchor_expected),
                "{}: nhả giữ vùng chọn",
                row.name
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Mô hình ngẫu nhiên: chèn chữ và chuột xen kẽ, không vẽ lại giữa chừng
// ---------------------------------------------------------------------------------------------

const SEED: u64 = 0x7374_616c_6566_726d; // "staleFrm"
const SCENARIOS: u64 = 200;
const STEPS: usize = 50;
const MAX_CHARS: usize = 60;

/// Grapheme ghép sẵn, không nhập với phần tử kề (ASCII, chữ Việt NFC, NFD `e` + dấu sắc, khoảng trắng).
const ALPHABET: [&str; 6] = ["a", "b", "ệ", "e\u{0301}", " ", "Đ"];

struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// Grapheme khác có thể xuất hiện: preedit ("x", "y") và bản viết hoa khi app viết hoa giá trị.
const EXTRA: [&str; 8] = ["x", "y", "A", "B", "Ệ", "E\u{0301}", "X", "Y"];

/// Ranh giới grapheme của chuỗi ghép từ `ALPHABET` (mỗi phần tử một grapheme) kèm hoành độ (7 dp mỗi ký tự).
fn stops(s: &str) -> Vec<(usize, f32)> {
    let mut out = vec![(0, 0.0)];
    let (mut byte, mut chars) = (0, 0);
    let mut rest = s;
    while !rest.is_empty() {
        let g = ALPHABET
            .iter()
            .chain(EXTRA.iter())
            .filter(|g| rest.starts_with(**g))
            .max_by_key(|g| g.len())
            .unwrap_or_else(|| panic!("chuỗi ngoài bảng chữ: {rest:?}"));
        byte += g.len();
        chars += g.chars().count();
        rest = &rest[g.len()..];
        out.push((byte, chars as f32 * ADV));
    }
    out
}

/// Mô hình hit-test trên chữ đã vẽ: ranh giới gần `x` nhất, cách đều thì ranh giới trước.
fn model_hit(painted: &str, x: f32) -> usize {
    let st = stops(painted);
    let mut best = st[0];
    for &(b, bx) in &st {
        if (x - bx).abs() < (x - best.1).abs() {
            best = (b, bx);
        }
    }
    best.0
}

/// Mô hình ánh xạ (viết độc lập với mã của crate): tiền tố/hậu tố chung theo ký tự.
fn model_map(painted: &str, current: &str, byte: usize) -> (usize, usize, usize) {
    let pc: Vec<char> = painted.chars().collect();
    let cc: Vec<char> = current.chars().collect();
    let mut p = 0;
    while p < pc.len() && p < cc.len() && pc[p] == cc[p] {
        p += 1;
    }
    let mut s = 0;
    while s < pc.len() - p && s < cc.len() - p && pc[pc.len() - 1 - s] == cc[cc.len() - 1 - s] {
        s += 1;
    }
    let bytes = |cs: &[char]| cs.iter().map(|c| c.len_utf8()).sum::<usize>();
    let (p, s) = (bytes(&pc[..p]), bytes(&pc[pc.len() - s..]));
    let mapped = if byte <= p {
        byte
    } else if s > 0 && byte >= painted.len() - s {
        current.len() - (painted.len() - byte)
    } else {
        p
    };
    (mapped, p, s)
}

#[test]
fn random_typing_and_clicking_without_redraws_never_point_into_unpainted_text() {
    let mut rng = SplitMix64(SEED);
    let mut stale_hits = 0;
    for scenario in 0..SCENARIOS {
        let len = rng.below(8);
        let value: String = (0..len)
            .map(|_| ALPHABET[rng.below(ALPHABET.len())])
            .collect();
        // Một phần tư số kịch bản: app viết hoa mọi giá trị nhận được (giá trị có điều khiển bị app đổi ở khung kế).
        let mut h = start(&value, scenario % 4 == 3);
        let mut held = false;
        for step in 0..STEPS {
            let ctx = || format!("kịch bản {scenario} bước {step}");
            let (current, _, _) = state(&h);
            match rng.below(9) {
                0 | 1 if current.chars().count() < MAX_CHARS - 4 => {
                    let n = 1 + rng.below(3);
                    let s: String = (0..n)
                        .map(|_| ALPHABET[rng.below(ALPHABET.len())])
                        .collect();
                    text_now(&mut h, &s);
                }
                2 => key_now(&mut h, NamedKey::Backspace, false),
                3 => {
                    let k = [NamedKey::Home, NamedKey::End, NamedKey::ArrowLeft][rng.below(3)];
                    key_now(&mut h, k, rng.below(2) == 0);
                }
                4 if current.chars().count() < MAX_CHARS - 4 => {
                    preedit_now(&mut h, ["x", "xy", "y"][rng.below(3)]);
                }
                5 => {
                    h.render();
                }
                _ => {
                    // Chuột: nhấn (hay kéo nếu đang giữ, hay nhả) tại một điểm ngẫu nhiên trên chữ đã vẽ.
                    let painted = painted(&h);
                    let (ox, oy) = origin(&h);
                    let x = rng.below((MAX_CHARS + 6) * 4) as f32 * (ADV / 4.0) - ADV;
                    let at = Point::new(ox + x, oy);
                    let (_, caret_before, anchor_before) = state(&h);
                    let action = if held { rng.below(3) } else { 0 };
                    match action {
                        0 => {
                            move_now(&mut h, at);
                            button_now(&mut h, at, ButtonState::Pressed);
                            held = true;
                        }
                        1 => move_now(&mut h, at),
                        _ => {
                            button_now(&mut h, at, ButtonState::Released);
                            held = false;
                            assert_eq!(
                                state(&h),
                                (current.clone(), caret_before, anchor_before),
                                "{}: nhả không đổi gì",
                                ctx()
                            );
                            continue;
                        }
                    }
                    let (text, caret, anchor) = state(&h);
                    assert_eq!(text, current, "{}: chuột không đổi chuỗi", ctx());
                    let byte = model_hit(&painted, x);
                    let (expected, p, s) = model_map(&painted, &current, byte);
                    if painted != current {
                        stale_hits += 1;
                    }
                    assert_eq!(
                        text_index::is_grapheme_boundary(&current, caret),
                        Ok(true),
                        "{}: con trỏ {caret} không phải ranh giới grapheme của {current:?}",
                        ctx()
                    );
                    assert!(
                        caret <= p || (s > 0 && caret >= current.len() - s),
                        "{}: con trỏ {caret} trỏ vào chữ chưa vẽ (đã vẽ {painted:?}, hiện tại {current:?}, p {p}, s {s})",
                        ctx()
                    );
                    assert_eq!(
                        caret,
                        expected,
                        "{}: x {x} trên {painted:?} (byte {byte}) → {current:?}",
                        ctx()
                    );
                    if action == 0 {
                        assert_eq!(anchor, caret, "{}: nhấn không Shift thu vùng chọn", ctx());
                    } else {
                        assert_eq!(anchor, anchor_before, "{}: kéo giữ điểm neo", ctx());
                    }
                }
            }
        }
    }
    // Mô hình phải thật sự thử khung cũ (chữ đã vẽ khác chuỗi hiện tại) đủ nhiều.
    assert!(
        stale_hits >= 300,
        "chỉ {stale_hits} lần nhấn/kéo trên khung cũ"
    );
}
