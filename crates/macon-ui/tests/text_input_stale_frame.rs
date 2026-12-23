//! Hit-test chuột của `TextInput` trên **khung đã vẽ** (U8b r3, thiết kế lại ở r4): sự kiện chuột có thể tới trước
//! `RedrawRequested` khi state đã đổi (`Harness::send_before_redraw`). Hit-test chỉ đọc khung đã chốt của lần vẽ cuối
//! (bảng vị trí con trỏ của chữ đã vẽ, gốc, cấu trúc preedit) rồi đưa vị trí sang chuỗi hiện tại **có cấu trúc**, không
//! đoán bằng tiền tố/hậu tố chung:
//!
//! - hoành độ → chuỗi đã chốt lúc vẽ trong **một** bước, trên tập đích của khung (r7): ranh giới của chữ đã vẽ trước
//!   preedit (giữ) và sau preedit (dịch theo chênh lệch độ dài), cùng hai đầu vùng bị che ở hai đầu preedit; điểm gần
//!   nhất, cách đều: trước;
//! - rồi qua từng lần sửa chuỗi đã chốt từ sau lần vẽ, vùng bị thay lấy từ chính lệnh sửa (trước hay đúng đầu vùng: giữ,
//!   nên không bao giờ nhảy qua chữ vừa chèn chưa vẽ; trong vùng: về đầu; sau: dịch).
//!
//! Bảng: {khớp, state dài hơn (chèn cuối, chèn đầu), ngắn hơn, thay giữa, app đổi giá trị, preedit đã vẽ, preedit chưa
//! vẽ} × {nhấn, kéo, nhả}; rồi mô hình ngẫu nhiên (bảng chữ **nhỏ** nên chữ lặp và preedit trùng chữ xung quanh xảy ra
//! thường xuyên) xen kẽ chèn chữ, xoá, di chuyển, chọn, preedit, nhấn, kéo, nhả và (thỉnh thoảng) vẽ. Đo giả 0,5 em (7
//! dp/ký tự).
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
    /// Chuỗi sau lần nhấn: `current`, cộng preedit (được chốt trước khi đặt con trỏ).
    pressed: &'static str,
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
            pressed: "abcd",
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
            pressed: "abcdxy",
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
            pressed: "xyabcd",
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
            pressed: "ab",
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
            pressed: "aXYZd",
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
            pressed: "abcdx",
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
            redrawn: "abxycd",
            pressed: "abxycd",
            // Preedit được chốt nguyên văn: hai đầu gạch chân là hai đầu chữ đó, chỗ khác trên đó về đầu gần hơn.
            hits: &[
                (0.0, 0),
                (2.0, 2),
                (3.0, 4),
                (4.0, 4),
                (5.0, 5),
                (6.0, 6),
                (40.0, 6),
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
            redrawn: "abcdxy",
            pressed: "abcdxy",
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
        text_index::is_grapheme_boundary(row.pressed, byte),
        Ok(true),
        "{} / {what}: {byte} không phải ranh giới grapheme của {:?}",
        row.name,
        row.pressed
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
            assert_eq!(text, row.pressed, "{}: chuỗi sau lần nhấn", row.name);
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
            assert_eq!(state(&h), (row.pressed.to_owned(), expected, expected));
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
            assert_eq!(text, row.pressed);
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
                (row.pressed.to_owned(), expected, anchor_expected),
                "{}: nhả giữ vùng chọn",
                row.name
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Mô hình ngẫu nhiên: chữ lặp, preedit, chèn chữ và chuột xen kẽ, không vẽ lại giữa chừng
// ---------------------------------------------------------------------------------------------

const SEED: u64 = 0x7374_616c_6566_726d; // "staleFrm"
const SCENARIOS: u64 = 200;
const STEPS: usize = 50;
const MAX_CHARS: usize = 40;

/// Bảng chữ **nhỏ** (chữ lặp và preedit trùng chữ xung quanh hay xảy ra): mỗi phần tử một grapheme, không nhập với phần
/// tử kề (`ă` dựng sẵn và `a` + U+0306 tổ hợp).
const ALPHABET: [&str; 5] = ["a", "b", "ă", "a\u{0306}", "e"];

/// Preedit, từ cùng bảng chữ.
const PREEDITS: [&str; 4] = ["a", "ab", "ă", "e"];

/// Grapheme khác có thể xuất hiện: bản viết hoa khi app viết hoa giá trị.
const EXTRA: [&str; 5] = ["A", "B", "Ă", "A\u{0306}", "E"];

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

/// Ranh giới grapheme của chuỗi ghép từ `ALPHABET`/`EXTRA` (mỗi phần tử một grapheme) kèm hoành độ (7 dp mỗi ký tự).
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

/// Ranh giới của chữ đã vẽ gần `x` nhất, cách đều thì ranh giới trước: chỉ để đếm ca quy tắc tiền tố cũ sai.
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

/// Mô hình (viết độc lập với mã của crate) của khung đã vẽ: chữ đã vẽ, cấu trúc preedit `(vùng trong chữ đã vẽ, vùng bị
/// che của chuỗi đã chốt)`, và các lần sửa chuỗi đã chốt từ sau lần vẽ `(đầu, cuối trước, cuối sau)`.
struct Model {
    painted: String,
    preedit: Option<(usize, usize, usize, usize)>,
    edits: Vec<(usize, usize, usize)>,
    /// Chuỗi hiện tại sau lần sửa cuối.
    current: String,
}

/// State soạn thảo của ô: (chuỗi đã chốt, vùng chọn, preedit).
fn edit_state(h: &Harness<Form>) -> (String, std::ops::Range<usize>, Option<String>) {
    let edit = h
        .ui_app()
        .runtime()
        .state(&name())
        .and_then(|s| s.edit.clone())
        .expect("ô có state soạn thảo");
    let preedit = edit.preedit().map(|p| p.text.clone());
    (edit.text().to_owned(), edit.selection(), preedit)
}

/// Hoành độ của ranh giới `b` trong `text`.
fn x_of(text: &str, b: usize) -> f32 {
    let found = stops(text).into_iter().find(|&(k, _)| k == b);
    found.expect("đầu preedit là ranh giới").1
}

impl Model {
    /// Khung vừa vẽ: chụp lại từ state (preedit che vùng chọn), kiểm đúng là chữ đã present.
    fn painted_now(h: &Harness<Form>) -> Self {
        let (text, sel, preedit) = edit_state(h);
        let (shown, preedit) = match preedit {
            Some(p) => (
                format!("{}{p}{}", &text[..sel.start], &text[sel.end..]),
                Some((sel.start, sel.start + p.len(), sel.start, sel.end)),
            ),
            None => (text.clone(), None),
        };
        assert_eq!(painted(h), shown, "khung đã vẽ");
        Self {
            painted: shown,
            preedit,
            edits: Vec::new(),
            current: text,
        }
    }

    /// Lần sửa chuỗi đã chốt `before` → `after` thay vùng `range` (theo nghĩa của thao tác, mô hình tự tính).
    fn edited(&mut self, before: &str, after: &str, range: std::ops::Range<usize>) {
        if before != after {
            let end_after = after.len() - (before.len() - range.end);
            self.edits.push((range.start, range.end, end_after));
        }
        after.clone_into(&mut self.current);
    }

    /// Byte của chuỗi hiện tại dưới hoành độ `x` của chữ đã vẽ: **một** bước trên tập đích (bảng chữ này không có
    /// grapheme ghép qua biên preedit, nên hai đầu preedit là ranh giới của chữ đã vẽ), rồi qua các lần sửa.
    fn hit(&self, x: f32) -> usize {
        let st = stops(&self.painted);
        let targets: Vec<(usize, f32)> = match self.preedit {
            None => st,
            Some((s0, s1, r0, r1)) => {
                let at = |b: usize| {
                    st.iter()
                        .find(|&&(k, _)| k == b)
                        .expect("đầu preedit là ranh giới")
                        .1
                };
                st.iter()
                    .filter(|&&(b, _)| b < s0)
                    .copied()
                    .chain([(r0, at(s0)), (r1, at(s1))])
                    .chain(
                        st.iter()
                            .filter(|&&(b, _)| b > s1)
                            .map(|&(b, bx)| (b - s1 + r1, bx)),
                    )
                    .collect()
            }
        };
        let mut best = targets[0];
        for &(b, bx) in &targets {
            if (x - bx).abs() < (x - best.1).abs() {
                best = (b, bx);
            }
        }
        // Nhấn ở cuối gạch chân khi chính chữ đang thấy vừa được chốt tại chỗ (lần sửa duy nhất): sau chữ đó.
        if let (Some((s0, s1, r0, r1)), [(start, end_before, end_after)]) =
            (self.preedit, self.edits.as_slice())
            && best.1 > x_of(&self.painted, s0)
            && best.0 == r1
            && best.1 == x_of(&self.painted, s1)
            && (*start, *end_before) == (r0, r1)
            && self.current[*start..*end_after] == self.painted[s0..s1]
        {
            return *end_after;
        }
        let mut p = best.0;
        for &(start, end_before, end_after) in &self.edits {
            p = if p <= start {
                p
            } else if p >= end_before {
                p - end_before + end_after
            } else {
                start
            };
        }
        p
    }

    fn stale(&self, current: &str) -> bool {
        self.painted != current || !self.edits.is_empty()
    }
}

/// Quy tắc **cũ** (r3, đã bỏ): tiền tố/hậu tố chung giữa chữ đã vẽ và chuỗi hiện tại. Chỉ để đếm số lần mô hình gặp
/// trường hợp mà quy tắc cũ cho kết quả khác (chữ lặp, preedit trùng chữ xung quanh): đột biến trở lại quy tắc đó phải đỏ.
fn prefix_rule(painted: &str, current: &str, byte: usize) -> usize {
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
    if byte <= p {
        byte
    } else if s > 0 && byte >= painted.len() - s {
        current.len() - (painted.len() - byte)
    } else {
        p
    }
}

#[test]
fn random_typing_preedit_and_clicking_on_stale_frames_follow_the_painted_structure() {
    let mut rng = SplitMix64(SEED);
    let mut stale_hits = 0;
    let mut prefix_rule_wrong = 0;
    let mut preedit_hits = 0;
    for scenario in 0..SCENARIOS {
        let len = rng.below(8);
        let value: String = (0..len)
            .map(|_| ALPHABET[rng.below(ALPHABET.len())])
            .collect();
        // Một phần tư số kịch bản: app viết hoa mọi giá trị nhận được (giá trị có điều khiển bị app đổi ở khung kế).
        let mut h = start(&value, scenario % 4 == 3);
        let mut model = Model::painted_now(&h);
        let mut held = false;
        for step in 0..STEPS {
            let ctx = || format!("kịch bản {scenario} bước {step}");
            let (mut current, sel, composing) = edit_state(&h);
            let (_, caret, _) = state(&h);
            match rng.below(10) {
                0 | 1 if current.chars().count() < MAX_CHARS - 4 => {
                    let n = 1 + rng.below(3);
                    let s: String = (0..n)
                        .map(|_| ALPHABET[rng.below(ALPHABET.len())])
                        .collect();
                    text_now(&mut h, &s);
                    let after = state(&h).0;
                    model.edited(&current, &after, sel);
                }
                2 => {
                    key_now(&mut h, NamedKey::Backspace, false);
                    let after = state(&h).0;
                    let range = if sel.is_empty() {
                        caret - (current.len() - after.len())..caret
                    } else {
                        sel
                    };
                    model.edited(&current, &after, range);
                }
                3 => {
                    let k = [
                        NamedKey::Home,
                        NamedKey::End,
                        NamedKey::ArrowLeft,
                        NamedKey::ArrowRight,
                    ][rng.below(4)];
                    key_now(&mut h, k, rng.below(2) == 0);
                }
                4 if current.chars().count() < MAX_CHARS - 4 => {
                    preedit_now(&mut h, PREEDITS[rng.below(PREEDITS.len())]);
                }
                5 => {
                    h.render();
                    model = Model::painted_now(&h);
                }
                _ => {
                    // Chuột: nhấn (hay kéo nếu đang giữ, hay nhả) tại một điểm ngẫu nhiên trên chữ đã vẽ.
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
                    // Nhấn hay kéo trong ô đang soạn: chữ dở được chốt trước khi chuột đặt con trỏ.
                    let mut anchor_before = anchor_before;
                    if let Some(p) = composing {
                        let after = format!("{}{p}{}", &current[..sel.start], &current[sel.end..]);
                        anchor_before = sel.start + p.len();
                        model.edited(&current, &after, sel);
                        current = after;
                        // Phiên cũ kết thúc: preedit kế thuộc phiên mới.
                        h.send_before_redraw(PlatformEvent::ImeDisabled);
                    }
                    let (text, caret, anchor) = state(&h);
                    assert_eq!(text, current, "{}: chuột không đổi chuỗi", ctx());
                    let byte = model_hit(&model.painted, x);
                    let expected = model.hit(x);
                    if model.stale(&current) {
                        stale_hits += 1;
                    }
                    if model.preedit.is_some() {
                        preedit_hits += 1;
                    }
                    if prefix_rule(&model.painted, &current, byte) != expected {
                        prefix_rule_wrong += 1;
                    }
                    assert_eq!(
                        text_index::is_grapheme_boundary(&current, caret),
                        Ok(true),
                        "{}: con trỏ {caret} không phải ranh giới grapheme của {current:?}",
                        ctx()
                    );
                    assert_eq!(
                        caret,
                        expected,
                        "{}: x {x} trên {:?} (byte {byte}, preedit {:?}, sửa {:?}) → {current:?}",
                        ctx(),
                        model.painted,
                        model.preedit,
                        model.edits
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
    // Mô hình phải thật sự thử khung cũ, preedit đã vẽ và những ca mà quy tắc tiền tố chung cũ sai, đủ nhiều.
    assert!(
        stale_hits >= 300,
        "chỉ {stale_hits} lần nhấn/kéo trên khung cũ"
    );
    assert!(
        preedit_hits >= 100,
        "chỉ {preedit_hits} lần nhấn/kéo trên preedit đã vẽ"
    );
    assert!(
        prefix_rule_wrong >= 50,
        "chỉ {prefix_rule_wrong} ca quy tắc tiền tố chung cũ sai"
    );
}
