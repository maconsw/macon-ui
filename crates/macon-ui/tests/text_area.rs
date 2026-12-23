//! Test của ô soạn văn bản nhiều dòng `TextArea` qua `UiApp` thật (`Harness`, `FakeHost`): Enter/Shift+Enter/Ctrl+Enter,
//! nối đoạn bằng Backspace/Delete, grapheme (tiếng Việt NFC/NFD, emoji ZWJ) qua chỗ ngắt mềm, ↑/↓ giữ cột mong muốn,
//! Home/End theo dòng hiển thị, PageUp/PageDown, chọn qua nhiều dòng rồi gõ thay, nhấn/kéo trên khung đã vẽ (không đo
//! tiền tố), app đổi giá trị giữa chừng (khung khác state), preedit nhiều dòng, `on_change` chỉ khi chuỗi đã chốt đổi,
//! cuộn giữ con trỏ, con lăn, chỉ vẽ dòng thấy được (± đệm), số lần đo, hàng của ô, chữ gợi ý, vô hiệu, nhấp nháy, đầu
//! vào xấu, golden. Thuần CPU: đo giả 0,5 em/ký tự (chữ body 14 → 7 dp/ký tự, dòng 17,5 dp), không font, không GPU.
//!
//! **Mọi test IME ở đây (preedit, chốt chữ) đưa sự kiện giả lập qua `Harness`/`FakeHost` theo hợp đồng của engine; chưa
//! có test nào dùng IME thật.** Telex, Unikey, IME tiếng Nhật nhiều dòng trên cửa sổ thật còn chờ kiểm tay.
//!
//! Golden nằm ở `tests/golden/text_area/`; ghi lại bằng `MACON_UI_UPDATE_GOLDEN=1`.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use macon_ui::app::UiCx;
use macon_ui::components::Element;
use macon_ui::engine::display_list::{DisplayList, Primitive};
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::input::{ButtonState, Key, Modifiers, NamedKey, PointerButton, ScrollDelta};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::engine::scheduler::TimerId;
use macon_ui::engine::text::TextStyle;
use macon_ui::id::WidgetId;
use macon_ui::layouts::{FixedAdvanceMeasure, Length, TextMeasure};
use macon_ui::runtime::{EventFlow, KeyPress, Ui};
use macon_ui::testing::{
    Harness, assert_golden, audit_targets, audit_text_sizes, dump_display_list,
};
use macon_ui::themes::Theme;
use macon_ui::widgets::modal::Modal;
use macon_ui::widgets::text_area::{TextArea, Wrap};
use macon_ui::widgets::text_input::CaretMetrics;

const VIEWPORT: Size = Size {
    width: 400.0,
    height: 300.0,
};
/// Bề rộng ô `doc`: vùng nội dung rộng 184 (đệm ngang 8), bề rộng ngắt 183 (trừ con trỏ 1 dp) = 26 ký tự.
const WIDTH: f32 = 200.0;
const ADV: f32 = 7.0;
const LINE: f32 = 17.5;
/// Đệm dọc của ô (`spacing.xs`).
const PAD_Y: f32 = 4.0;

/// Làm tròn pixel ở tỉ lệ 1 (gốc dòng và hộp layout được làm tròn).
fn snap(v: f32) -> f32 {
    v.round()
}

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Change(String),
    Submit,
    Ok,
}

struct Doc {
    value: String,
    accept: bool,
    upper: bool,
    changes: Vec<String>,
    submits: usize,
    submit: bool,
    wrap: Wrap,
    width: f32,
    rows: (usize, usize),
    placeholder: String,
    max_bytes: Option<usize>,
    disabled: bool,
    /// Số sự kiện con lăn tới `on_platform_event` (không widget nào nhận).
    wheels: usize,
}

impl Default for Doc {
    fn default() -> Self {
        Self {
            value: String::new(),
            accept: true,
            upper: false,
            changes: Vec::new(),
            submits: 0,
            submit: false,
            wrap: Wrap::Word,
            width: WIDTH,
            rows: (3, 8),
            placeholder: String::new(),
            max_bytes: None,
            disabled: false,
            wheels: 0,
        }
    }
}

impl Doc {
    fn with(value: &str) -> Self {
        Self {
            value: value.to_owned(),
            ..Self::default()
        }
    }
}

impl Ui for Doc {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Change(s) => {
                self.changes.push(s.clone());
                if self.accept {
                    self.value = if self.upper { s.to_uppercase() } else { s };
                }
            }
            Msg::Submit => self.submits += 1,
            Msg::Ok => {}
        }
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, _cx: &mut UiCx<'_>) -> EventFlow {
        if let PlatformEvent::Scroll { .. } = event {
            self.wheels += 1;
        }
        EventFlow::Continue
    }

    fn view(&self) -> Element<Msg> {
        let mut area = TextArea::new(self.value.clone(), Msg::Change)
            .wrap(self.wrap)
            .rows(self.rows.0, self.rows.1)
            .placeholder(&self.placeholder);
        if self.submit {
            area = area.on_submit(Msg::Submit);
        }
        if let Some(n) = self.max_bytes {
            area = area.max_bytes(n);
        }
        Element::stack(vec![
            Element::column(vec![
                Element::text_area(area)
                    .with_key("doc")
                    .width(Length::Fixed(self.width))
                    .disabled(self.disabled),
                Element::button("OK", Msg::Ok).with_key("ok"),
            ])
            .with_key("main"),
        ])
    }
}

fn doc() -> WidgetId {
    WidgetId::from_keys(["main", "doc"])
}

fn ok_button() -> WidgetId {
    WidgetId::from_keys(["main", "ok"])
}

/// Ô `doc` được focus bằng Tab (con trỏ ở cuối chuỗi).
fn focused(app: Doc) -> Harness<Doc> {
    let mut h = Harness::new(app, VIEWPORT);
    h.key(NamedKey::Tab);
    assert_eq!(h.focused(), Some(doc()));
    h
}

// Không dựng `Modifiers` bằng literal (struct có thể mở rộng ở engine).
#[allow(clippy::field_reassign_with_default)]
fn mods(ctrl: bool, shift: bool) -> Modifiers {
    let mut m = Modifiers::default();
    m.ctrl = ctrl;
    m.shift = shift;
    m
}

#[allow(clippy::field_reassign_with_default)]
fn alt() -> Modifiers {
    let mut m = Modifiers::default();
    m.alt = true;
    m
}

fn key_with(h: &mut Harness<Doc>, k: NamedKey, m: Modifiers, repeat: bool) {
    h.send(PlatformEvent::key(
        Key::Named(k),
        ButtonState::Pressed,
        repeat,
        m,
    ));
    h.send(PlatformEvent::key(
        Key::Named(k),
        ButtonState::Released,
        false,
        m,
    ));
}

/// Nhấn rồi nhả một phím có tên kèm phím bổ trợ.
fn named(h: &mut Harness<Doc>, k: NamedKey, ctrl: bool, shift: bool) {
    key_with(h, k, mods(ctrl, shift), false);
}

fn times(h: &mut Harness<Doc>, k: NamedKey, n: usize) {
    for _ in 0..n {
        named(h, k, false, false);
    }
}

fn value(h: &Harness<Doc>) -> &str {
    &h.app().value
}

/// (chuỗi đã chốt, con trỏ, điểm neo) của state hiện tại.
fn state(h: &Harness<Doc>) -> (String, usize, usize) {
    let edit = h
        .ui_app()
        .runtime()
        .state(&doc())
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

fn caret(h: &Harness<Doc>) -> usize {
    state(h).1
}

fn scroll_y(h: &Harness<Doc>) -> f32 {
    h.ui_app()
        .runtime()
        .state(&doc())
        .map_or(0.0, |s| s.text_scroll_y)
}

/// Gốc của vùng nội dung của ô.
fn origin(h: &Harness<Doc>) -> (f32, f32) {
    let r = h.rect_of(&doc()).expect("ô có trong cây");
    (r.origin.x + 8.0, r.origin.y + PAD_Y)
}

/// Vùng nội dung của ô.
fn content(h: &Harness<Doc>) -> Rect {
    let r = h.rect_of(&doc()).expect("ô có trong cây");
    Rect::new(
        Point::new(r.origin.x + 8.0, r.origin.y + PAD_Y),
        Size::new(r.size.width - 16.0, r.size.height - 2.0 * PAD_Y),
    )
}

/// Điểm của ranh giới thứ `chars` trên dòng hiển thị `line` (không cuộn), lệch 1 dp về phải.
fn at(h: &Harness<Doc>, line: f32, chars: f32) -> Point {
    let (x, y) = origin(h);
    Point::new(x + chars * ADV + 1.0, y + line * LINE + LINE / 2.0)
}

fn press(h: &mut Harness<Doc>, p: Point) {
    h.hover(p);
    h.send(PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state: ButtonState::Pressed,
        position: p,
    });
}

fn release(h: &mut Harness<Doc>, p: Point) {
    h.send(PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state: ButtonState::Released,
        position: p,
    });
}

fn ime(h: &Harness<Doc>) -> Rect {
    h.host().ime_area().expect("đã báo vùng IME")
}

fn inside(inner: Rect, outer: Rect) -> bool {
    inner.origin.x >= outer.origin.x - 1e-3
        && inner.origin.y >= outer.origin.y - 1e-3
        && inner.origin.x + inner.size.width <= outer.origin.x + outer.size.width + 1e-3
        && inner.origin.y + inner.size.height <= outer.origin.y + outer.size.height + 1e-3
}

/// Chữ đã vẽ (mọi `TextPrimitive`, theo thứ tự vẽ, trừ nhãn nút "OK").
fn painted(h: &Harness<Doc>) -> Vec<String> {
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
    out.retain(|t| t != "OK");
    out
}

fn dump(h: &Harness<Doc>) -> String {
    dump_display_list(h.presented().expect("đã vẽ"))
}

/// Bản đo con trỏ đếm số lời gọi (một lời gọi = một đoạn được đo), 7 dp mỗi ký tự.
struct Counting(Arc<AtomicUsize>);

impl CaretMetrics for Counting {
    fn caret_positions(&mut self, text: &str, _style: &TextStyle, stops: &[usize]) -> Vec<f32> {
        self.0.fetch_add(1, Ordering::SeqCst);
        stops
            .iter()
            .map(|&b| text[..b].chars().count() as f32 * ADV)
            .collect()
    }
}

fn counting(app: Doc) -> (Harness<Doc>, Arc<AtomicUsize>) {
    let calls = Arc::new(AtomicUsize::new(0));
    let h = Harness::builder(app, VIEWPORT)
        .caret_metrics(Counting(calls.clone()))
        .start();
    (h, calls)
}

fn lines(n: usize, f: impl Fn(usize) -> String) -> String {
    (0..n).map(f).collect::<Vec<_>>().join("\n")
}

/// Ô 20 dòng (cao hơn vùng nhìn 150) trong `ScrollView`, chữ đủ 20 dòng.
struct Tall(String);

impl Ui for Tall {
    type Msg = String;

    fn update(&mut self, value: String) {
        self.0 = value;
    }

    fn view(&self) -> Element<String> {
        let gap = |key: &'static str| {
            Element::column(vec![])
                .with_key(key)
                .height(Length::Fixed(60.0))
        };
        Element::column(vec![
            Element::scroll_view(vec![
                gap("head"),
                Element::text_area(TextArea::new(self.0.clone(), |s| s).rows(20, 20))
                    .with_key("doc")
                    .width(Length::Fixed(WIDTH)),
                gap("tail"),
            ])
            .with_key("sv")
            .width(Length::Fixed(260.0))
            .height(Length::Fixed(150.0)),
        ])
    }
}

/// ui#100: gõ hay dời con trỏ trong ô cao hơn vùng nhìn thì `ScrollView` cuộn theo **dòng con trỏ**, không căn đỉnh ô.
#[test]
fn typing_in_a_box_taller_than_the_viewport_keeps_the_caret_line_in_view() {
    let mut h = Harness::new(Tall(lines(20, |i| format!("d{i}"))), VIEWPORT);
    let sv = WidgetId::from_keys(["sv"]);
    h.key(NamedKey::Tab);
    assert_eq!(h.focused(), Some(WidgetId::from_keys(["sv", "doc"])));
    let caret_in_view = |h: &Harness<Tall>, what: &str| {
        let caret = h.host().ime_area().expect("đã báo vùng IME");
        assert!(inside(caret, h.rect_of(&sv).unwrap()), "{what}: {caret:?}");
        assert!(caret.size.height >= LINE - 1.0, "{what}: bị cắt {caret:?}");
    };
    h.type_text("!");
    assert!(h.app().0.ends_with("d19!"));
    caret_in_view(&h, "gõ ở dòng cuối");
    for i in 0..19 {
        h.key(NamedKey::ArrowUp);
        caret_in_view(&h, &format!("lên {i}"));
    }
    h.scroll_at(Point::new(20.0, 20.0), -20.0);
    h.ime_preedit("ch", Some((2, 2)));
    caret_in_view(&h, "soạn IME ở dòng đầu");
}

/// ui#100: khoảng trắng cuối dòng treo ngoài bề rộng ngắt, con trỏ sau nó nằm ngoài vùng nội dung theo chiều ngang: dòng
/// con trỏ vẫn được giữ trong tầm nhìn, `ScrollView` không nhảy về đỉnh ô.
#[test]
fn a_space_hanging_past_the_line_edge_keeps_the_caret_line_in_view() {
    // 25 ký tự, gõ thêm `x` là vừa đầy dòng 26 ký tự; dấu cách sau đó treo.
    let text = lines(20, |i| {
        if i == 19 {
            "x".repeat(25)
        } else {
            format!("d{i}")
        }
    });
    let mut h = Harness::new(Tall(text), VIEWPORT);
    let doc = WidgetId::from_keys(["sv", "doc"]);
    h.key(NamedKey::Tab);
    h.type_text("x");
    let before = h.rect_of(&doc).unwrap();
    h.type_text(" ");
    assert!(h.app().0.ends_with("x "));
    assert_eq!(h.rect_of(&doc).unwrap(), before);
}

// ---------------------------------------------------------------------------------------------
// Enter, nối đoạn
// ---------------------------------------------------------------------------------------------

#[test]
fn enter_inserts_a_line_feed_and_each_commit_emits_on_change_once() {
    let mut h = focused(Doc::default());
    h.type_text("ab");
    named(&mut h, NamedKey::Enter, false, false);
    h.type_text("cd");
    assert_eq!(value(&h), "ab\ncd");
    assert_eq!(h.app().changes, ["ab", "ab\n", "ab\ncd"]);
    assert_eq!(painted(&h), ["ab", "cd"]);
}

#[test]
fn shift_or_ctrl_enter_submits_once_when_on_submit_is_set() {
    let mut h = focused(Doc {
        submit: true,
        ..Doc::with("x")
    });
    named(&mut h, NamedKey::Enter, false, true);
    assert_eq!(h.app().submits, 1);
    named(&mut h, NamedKey::Enter, true, false);
    assert_eq!(h.app().submits, 2);
    // Lặp phím không gửi lại.
    key_with(&mut h, NamedKey::Enter, mods(true, false), true);
    assert_eq!(h.app().submits, 2);
    assert_eq!(value(&h), "x");
    assert!(h.app().changes.is_empty());
    // Enter trơn vẫn xuống dòng.
    named(&mut h, NamedKey::Enter, false, false);
    assert_eq!(value(&h), "x\n");
    assert_eq!(h.app().submits, 2);
}

#[test]
fn without_on_submit_shift_enter_inserts_and_ctrl_or_alt_enter_do_nothing() {
    let mut h = focused(Doc::with("x"));
    named(&mut h, NamedKey::Enter, false, true);
    assert_eq!(value(&h), "x\n");
    named(&mut h, NamedKey::Enter, true, false);
    key_with(&mut h, NamedKey::Enter, alt(), false);
    assert_eq!(value(&h), "x\n");
    assert_eq!(h.app().changes, ["x\n"]);
}

#[test]
fn backspace_at_a_paragraph_start_and_delete_at_its_end_join_paragraphs() {
    let mut h = focused(Doc::with("ab\ncd"));
    named(&mut h, NamedKey::Home, true, false);
    named(&mut h, NamedKey::ArrowDown, false, false);
    assert_eq!(caret(&h), 3);
    named(&mut h, NamedKey::Backspace, false, false);
    assert_eq!(value(&h), "abcd");
    assert_eq!(caret(&h), 2);
    named(&mut h, NamedKey::Enter, false, false);
    assert_eq!(value(&h), "ab\ncd");
    named(&mut h, NamedKey::ArrowLeft, false, false);
    named(&mut h, NamedKey::Delete, false, false);
    assert_eq!(value(&h), "abcd");
    assert_eq!(painted(&h), ["abcd"]);
}

#[test]
fn backspace_removes_whole_graphemes_and_then_the_line_feed() {
    let mut h = focused(Doc::with("a\ne\u{301}👩\u{200d}💻"));
    named(&mut h, NamedKey::Backspace, false, false);
    assert_eq!(value(&h), "a\ne\u{301}");
    named(&mut h, NamedKey::Backspace, false, false);
    assert_eq!(value(&h), "a\n");
    named(&mut h, NamedKey::Backspace, false, false);
    assert_eq!(value(&h), "a");
}

#[test]
fn commits_normalize_line_breaks_and_drop_other_controls() {
    let mut h = focused(Doc::default());
    h.type_text("a\r\nb\tc\u{2028}d\re");
    assert_eq!(value(&h), "a\nb\tc\nd\ne");
    assert_eq!(painted(&h), ["a", "b\tc", "d", "e"]);
    h.type_text("\u{0}\u{7f}f");
    assert_eq!(value(&h), "a\nb\tc\nd\nef");
}

/// Bản đo có mốc tab như engine: 7 dp mỗi ký tự, tab nhảy tới mốc kế tiếp (mỗi mốc 8 dấu cách) tính từ đầu chuỗi được đo.
struct TabMeasure;

fn tab_x(line: &str) -> f32 {
    line.chars().fold(0.0, |x, c| match c {
        '\t' => ((x / (8.0 * ADV)).floor() + 1.0) * 8.0 * ADV,
        _ => x + ADV,
    })
}

impl TextMeasure for TabMeasure {
    fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
        let height = FixedAdvanceMeasure::default().measure(text, style).height;
        Size::new(tab_x(text), height)
    }
}

fn tabbed(app: Doc) -> Harness<Doc> {
    let mut h = Harness::builder(app, VIEWPORT).measure(TabMeasure).start();
    h.key(NamedKey::Tab);
    assert_eq!(h.focused(), Some(doc()));
    h
}

/// ui#67: sửa một chữ không làm mất tab của phần còn lại, dán TSV giữ nguyên cột.
#[test]
fn editing_and_pasting_keep_every_tab() {
    let mut h = tabbed(Doc::with("fn a() {\n\tb\tc\n}"));
    h.type_text("x");
    assert_eq!(h.app().changes, ["fn a() {\n\tb\tc\n}x"]);
    h.press("Ctrl+A");
    h.put_clipboard("id\ttên\r\n1\tệ\r\n");
    h.press("Ctrl+V");
    assert_eq!(value(&h), "id\ttên\n1\tệ\n");
    assert_eq!(painted(&h), ["id\ttên", "1\tệ"]);
    // Phím Tab vẫn chuyển focus, không chèn.
    h.key(NamedKey::Tab);
    assert_eq!(h.focused(), Some(ok_button()));
    assert_eq!(value(&h), "id\ttên\n1\tệ\n");
}

/// Mốc tab tính từ đầu **dòng** đã vẽ: ở dòng mềm thứ hai, con trỏ và hit-test theo số đo của chính dòng đó.
#[test]
fn a_tab_after_a_soft_break_is_measured_from_its_own_line() {
    let text = "ab\tcd\tef\tgh ij\tk";
    let mut h = tabbed(Doc::with(text));
    assert_eq!(painted(&h), ["ab\tcd\tef\tgh ", "ij\tk"]);
    let (x0, _) = origin(&h);
    assert_eq!(ime(&h).origin.x, snap(x0 + tab_x("ij\tk")));
    named(&mut h, NamedKey::ArrowLeft, false, false);
    assert_eq!(ime(&h).origin.x, snap(x0 + tab_x("ij\t")));
    named(&mut h, NamedKey::ArrowLeft, false, false);
    assert_eq!(ime(&h).origin.x, snap(x0 + tab_x("ij")));
    // Nhấn ngay trước chữ "k" đã vẽ (57 dp từ đầu dòng), và gần mốc tab đầu của dòng trên.
    let (x, y) = origin(&h);
    press(&mut h, Point::new(x + tab_x("ij\t") + 1.0, y + 1.5 * LINE));
    assert_eq!(caret(&h), text.len() - 1);
    press(&mut h, Point::new(x + tab_x("ab\t") + 1.0, y + 0.5 * LINE));
    assert_eq!(caret(&h), 3);
}

/// Ô đổi bề rộng: đoạn có tab ngắt lại bằng số đo từ đầu mỗi dòng mới.
#[test]
fn a_resized_box_remeasures_tabs_on_the_new_lines() {
    let mut h = tabbed(Doc::with("ab\tcd\tef\tgh ij\tk"));
    h.app_mut().width = 100.0;
    h.render();
    // Bề rộng ngắt 83: "ab\tcd\t" có tab cuối treo; "ef\tgh " 77 dp; "ij\tk" 63 dp.
    assert_eq!(painted(&h), ["ab\tcd\t", "ef\tgh ", "ij\tk"]);
    let (x0, _) = origin(&h);
    assert_eq!(ime(&h).origin.x, snap(x0 + tab_x("ij\tk")));
}

/// ui#67: giá trị của app dài hơn trần hiện trọn; gõ thêm không đổi gì, xoá và thay ngắn hơn vẫn chạy và `on_change` nhận
/// chuỗi chỉ khác ở chỗ người dùng sửa.
#[test]
fn an_app_value_over_max_bytes_is_never_cut() {
    let mut h = focused(Doc {
        max_bytes: Some(5),
        ..Doc::with("abcdefgh")
    });
    assert_eq!(painted(&h), ["abcdefgh"]);
    h.type_text("x");
    h.put_clipboard("dán");
    h.press("Ctrl+V");
    named(&mut h, NamedKey::Enter, false, false);
    h.ime_preedit("viê", None);
    h.type_text("viê");
    assert!(h.app().changes.is_empty(), "{:?}", h.app().changes);
    assert_eq!(painted(&h), ["abcdefgh"]);
    named(&mut h, NamedKey::Backspace, false, false);
    assert_eq!(value(&h), "abcdefg");
    h.press("Ctrl+A");
    h.type_text("xyz");
    assert_eq!(value(&h), "xyz");
}

#[test]
fn max_bytes_cuts_typing_on_grapheme_boundaries() {
    let mut h = focused(Doc {
        max_bytes: Some(5),
        ..Doc::default()
    });
    h.type_text("ệệ");
    assert_eq!(value(&h), "ệ");
    h.type_text("ab");
    assert_eq!(value(&h), "ệab");
    h.type_text("c");
    named(&mut h, NamedKey::Enter, false, false);
    assert_eq!(value(&h), "ệab");
    assert_eq!(h.app().changes, ["ệ", "ệab"], "không đổi thì không phát");
}

// ---------------------------------------------------------------------------------------------
// Ngắt dòng mềm
// ---------------------------------------------------------------------------------------------

#[test]
fn soft_breaks_never_split_vietnamese_nfc_nfd_or_zwj_emoji() {
    let units = ["e\u{301}", "👩\u{200d}💻", "ệ", "e\u{323}\u{302}", "a"];
    let para: String = (0..14).flat_map(|_| units).collect();
    for wrap in [Wrap::Word, Wrap::Anywhere] {
        let h = Harness::new(
            Doc {
                wrap,
                width: 160.0,
                rows: (8, 8),
                ..Doc::with(&para)
            },
            VIEWPORT,
        );
        let lines = painted(&h);
        assert!(lines.len() > 3, "{wrap:?}: đoạn được ngắt mềm: {lines:?}");
        assert_eq!(
            lines.concat(),
            para,
            "{wrap:?}: các dòng ghép lại đúng đoạn"
        );
        for line in &lines {
            let mut rest = line.as_str();
            while let Some(u) = units.iter().find(|u| rest.starts_with(**u)) {
                rest = &rest[u.len()..];
            }
            assert!(
                rest.is_empty(),
                "{wrap:?}: dòng cắt giữa grapheme: {line:?}"
            );
        }
    }
}

#[test]
fn word_wrap_breaks_after_spaces_within_the_content_width() {
    let h = Harness::new(
        Doc::with("aaaa bbbb cccc dddd eeee ffff gggg\nngắn"),
        VIEWPORT,
    );
    assert_eq!(
        painted(&h),
        ["aaaa bbbb cccc dddd eeee ", "ffff gggg", "ngắn"]
    );
}

#[test]
fn wrap_none_keeps_one_line_and_scrolls_horizontally_to_the_caret() {
    let mut h = focused(Doc {
        wrap: Wrap::None,
        ..Doc::default()
    });
    let text = "x".repeat(40);
    h.type_text(&text);
    assert_eq!(painted(&h), [text.as_str()]);
    let scroll_x = h
        .ui_app()
        .runtime()
        .state(&doc())
        .map_or(0.0, |s| s.text_scroll_x);
    assert!(scroll_x > 0.0, "cuộn ngang theo con trỏ");
    assert!(inside(ime(&h), content(&h)), "con trỏ trong vùng nội dung");
    named(&mut h, NamedKey::Home, false, false);
    let scroll_x = h
        .ui_app()
        .runtime()
        .state(&doc())
        .map_or(-1.0, |s| s.text_scroll_x);
    assert_eq!(scroll_x, 0.0);
}

fn scroll_x(h: &Harness<Doc>) -> f32 {
    h.ui_app()
        .runtime()
        .state(&doc())
        .map_or(-1.0, |s| s.text_scroll_x)
}

/// Hợp đồng con lăn của ô (`Wrap::None`): con lăn **dọc** được ô nhận khi ô còn cuộn được theo chiều dọc; con lăn
/// **ngang** không bao giờ bị ô nuốt (đi tiếp lên tổ tiên; ở đây không tổ tiên nào cuộn ngang nên tới app), kể cả khi
/// nội dung còn tràn ngang về cả hai phía. Cuộn ngang của chữ chỉ theo con trỏ (cuộn ngang bằng con lăn: U-TEXT-HSCROLL).
#[test]
fn a_horizontal_wheel_passes_the_box_even_when_its_text_overflows_sideways() {
    let mut h = focused(Doc {
        wrap: Wrap::None,
        rows: (3, 3),
        ..Doc::default()
    });
    for i in 0..10 {
        if i > 0 {
            named(&mut h, NamedKey::Enter, false, false);
        }
        h.type_text(&format!("{i}{}", "x".repeat(60)));
    }
    // Con trỏ ở giữa dòng cuối: chữ tràn ngang cả trái lẫn phải.
    times(&mut h, NamedKey::ArrowLeft, 30);
    let (x0, y0) = (scroll_x(&h), scroll_y(&h));
    assert!(x0 > 0.0, "tràn trái: {x0}");
    assert!(x0 + content(&h).size.width < 61.0 * ADV, "tràn phải: {x0}");
    assert!(y0 > 0.0, "còn cuộn lên được: {y0}");
    let mid = at(&h, 1.0, 1.0);
    for (i, x) in [-40.0, 40.0, -3.0, 3.0].into_iter().enumerate() {
        h.send(PlatformEvent::Scroll {
            delta: ScrollDelta::Points { x, y: 0.0 },
            position: mid,
        });
        assert_eq!(h.app().wheels, i + 1, "con lăn ngang {x} tới app");
        assert_eq!(scroll_x(&h), x0, "ô không cuộn ngang theo con lăn");
        assert_eq!(scroll_y(&h), y0);
    }
    h.send(PlatformEvent::Scroll {
        delta: ScrollDelta::Lines { x: 2.0, y: 0.0 },
        position: mid,
    });
    assert_eq!(h.app().wheels, 5);
    assert_eq!(scroll_x(&h), x0);
    // Con lăn dọc: ô còn cuộn lên được nên nhận (không tới app).
    h.scroll_at(mid, 1.0);
    assert_eq!(h.app().wheels, 5, "con lăn dọc bị ô nhận");
    assert!(scroll_y(&h) < y0, "cuộn dọc: {}", scroll_y(&h));
    assert_eq!(scroll_x(&h), x0);
}

#[test]
fn a_narrower_box_rewraps_without_changing_the_value() {
    let mut h = focused(Doc::with("aaaa bbbb cccc dddd eeee ffff gggg"));
    assert_eq!(painted(&h).len(), 2);
    h.app_mut().width = 100.0;
    h.render();
    let lines = painted(&h);
    assert!(lines.len() > 2, "{lines:?}");
    assert_eq!(lines.concat(), "aaaa bbbb cccc dddd eeee ffff gggg");
    assert!(h.app().changes.is_empty());
}

// ---------------------------------------------------------------------------------------------
// Di chuyển dọc, Home/End
// ---------------------------------------------------------------------------------------------

#[test]
fn up_and_down_keep_the_desired_column_across_short_lines() {
    let mut h = focused(Doc::with("abcdefgh\nab\nabcdefgh"));
    named(&mut h, NamedKey::Home, true, false);
    times(&mut h, NamedKey::ArrowRight, 6);
    assert_eq!(caret(&h), 6);
    named(&mut h, NamedKey::ArrowDown, false, false);
    assert_eq!(caret(&h), 11, "dòng ngắn: cuối dòng");
    named(&mut h, NamedKey::ArrowDown, false, false);
    assert_eq!(caret(&h), 18, "cột 6 được nhớ");
    named(&mut h, NamedKey::ArrowUp, false, false);
    assert_eq!(caret(&h), 11);
    named(&mut h, NamedKey::ArrowUp, false, false);
    assert_eq!(caret(&h), 6);
    // Lệnh ngang xoá cột mong muốn.
    named(&mut h, NamedKey::ArrowDown, false, false);
    named(&mut h, NamedKey::ArrowLeft, false, false);
    assert_eq!(caret(&h), 10);
    named(&mut h, NamedKey::ArrowDown, false, false);
    assert_eq!(caret(&h), 13, "cột mới là 1");
}

#[test]
fn up_on_the_first_line_goes_to_the_start_and_down_on_the_last_to_the_end() {
    let mut h = focused(Doc::with("abc\ndef"));
    named(&mut h, NamedKey::Home, true, false);
    named(&mut h, NamedKey::ArrowRight, false, false);
    named(&mut h, NamedKey::ArrowUp, false, false);
    assert_eq!(caret(&h), 0);
    named(&mut h, NamedKey::ArrowRight, false, false);
    named(&mut h, NamedKey::ArrowDown, false, false);
    assert_eq!(caret(&h), 5);
    named(&mut h, NamedKey::ArrowDown, false, false);
    assert_eq!(caret(&h), 7);
}

#[test]
fn up_and_down_step_through_soft_lines_of_one_paragraph() {
    let mut h = focused(Doc::with("aaaa bbbb cccc dddd eeee ffff gggg"));
    named(&mut h, NamedKey::Home, true, false);
    times(&mut h, NamedKey::ArrowRight, 2);
    named(&mut h, NamedKey::ArrowDown, false, false);
    assert_eq!(caret(&h), 27);
    let (_, y) = origin(&h);
    assert_eq!(
        ime(&h).origin.y,
        snap(y + LINE),
        "con trỏ trên dòng mềm thứ hai"
    );
    named(&mut h, NamedKey::ArrowUp, false, false);
    assert_eq!(caret(&h), 2);
}

#[test]
fn home_and_end_follow_the_visual_line_and_end_stays_on_the_upper_line() {
    let mut h = focused(Doc::with("aaaa bbbb cccc dddd eeee ffff gggg"));
    let (x, y) = origin(&h);
    named(&mut h, NamedKey::Home, false, false);
    assert_eq!(caret(&h), 25, "đầu dòng mềm");
    named(&mut h, NamedKey::End, false, false);
    assert_eq!(caret(&h), 34);
    named(&mut h, NamedKey::ArrowUp, false, false);
    assert_eq!(caret(&h), 9);
    named(&mut h, NamedKey::End, false, false);
    assert_eq!(caret(&h), 25, "cuối dòng mềm trên");
    // Byte 25 cũng là đầu dòng dưới: con trỏ vẽ ở cuối dòng trên.
    assert_eq!(ime(&h).origin, Point::new(x + 25.0 * ADV, y));
    h.type_text("X");
    assert_eq!(value(&h), "aaaa bbbb cccc dddd eeee Xffff gggg");
    named(&mut h, NamedKey::End, true, false);
    assert_eq!(caret(&h), 35);
    named(&mut h, NamedKey::Home, true, false);
    assert_eq!(caret(&h), 0);
}

#[test]
fn page_down_and_page_up_move_by_the_visible_line_count() {
    let mut h = focused(Doc {
        rows: (3, 3),
        ..Doc::with(&lines(30, |i| format!("l{i:02}")))
    });
    named(&mut h, NamedKey::Home, true, false);
    named(&mut h, NamedKey::PageDown, false, false);
    assert_eq!(caret(&h), 12, "3 dòng");
    named(&mut h, NamedKey::PageDown, false, false);
    assert_eq!(caret(&h), 24);
    named(&mut h, NamedKey::PageUp, false, false);
    assert_eq!(caret(&h), 12);
    named(&mut h, NamedKey::ArrowRight, false, false);
    named(&mut h, NamedKey::PageDown, false, false);
    assert_eq!(caret(&h), 25, "giữ cột");
    assert!(
        inside(ime(&h), content(&h)),
        "con trỏ được cuộn vào tầm nhìn"
    );
}

#[test]
fn shift_arrows_select_across_lines_and_typing_replaces_the_selection() {
    let mut h = focused(Doc::with("abc\ndef\nghi"));
    named(&mut h, NamedKey::Home, true, false);
    named(&mut h, NamedKey::ArrowRight, false, false);
    named(&mut h, NamedKey::ArrowDown, false, true);
    named(&mut h, NamedKey::ArrowDown, false, true);
    let (_, c, a) = state(&h);
    assert_eq!((a, c), (1, 9));
    assert!(h.app().changes.is_empty(), "chọn không phát on_change");
    h.type_text("Z");
    assert_eq!(value(&h), "aZhi");
    assert_eq!(h.app().changes, ["aZhi"]);
}

#[test]
fn ctrl_a_selects_every_paragraph() {
    let mut h = focused(Doc::with("a\nb\nc"));
    h.press("Ctrl+A");
    h.type_text("z");
    assert_eq!(value(&h), "z");
}

#[test]
fn tab_leaves_the_box_while_arrows_stay_in_it() {
    let mut h = focused(Doc::with("a\nb"));
    named(&mut h, NamedKey::ArrowUp, false, false);
    named(&mut h, NamedKey::ArrowDown, false, false);
    assert_eq!(h.focused(), Some(doc()));
    h.key(NamedKey::Tab);
    assert_eq!(h.focused(), Some(ok_button()));
}

// ---------------------------------------------------------------------------------------------
// Chuột
// ---------------------------------------------------------------------------------------------

#[test]
fn press_and_drag_select_across_lines() {
    let mut h = focused(Doc::with("abc\ndef\nghi"));
    h.advance(Duration::from_secs(1));
    let from = at(&h, 0.0, 1.0);
    let to = at(&h, 2.0, 2.0);
    press(&mut h, from);
    assert_eq!(caret(&h), 1);
    h.hover(at(&h, 1.0, 1.0));
    assert_eq!(state(&h).1, 5);
    h.hover(to);
    release(&mut h, to);
    let (_, c, a) = state(&h);
    assert_eq!((a, c), (1, 10));
    h.type_text("-");
    assert_eq!(value(&h), "a-i");
}

#[test]
fn a_press_past_a_line_end_or_below_the_text_lands_on_that_line_end() {
    let mut h = focused(Doc::with("ab\ncdef"));
    h.advance(Duration::from_secs(1));
    let p = at(&h, 0.0, 20.0);
    press(&mut h, p);
    release(&mut h, p);
    assert_eq!(caret(&h), 2, "không sang đoạn sau");
    h.advance(Duration::from_secs(1));
    // Dòng 2 không có chữ (ô cao 3 dòng): dòng cuối đã vẽ.
    let p = at(&h, 2.0, 1.0);
    press(&mut h, p);
    release(&mut h, p);
    assert_eq!(caret(&h), 4);
}

#[test]
fn a_press_on_a_soft_break_end_keeps_the_caret_on_the_upper_line() {
    let mut h = focused(Doc::with("aaaa bbbb cccc dddd eeee ffff gggg"));
    h.advance(Duration::from_secs(1));
    let (x, y) = origin(&h);
    let p = at(&h, 0.0, 25.4);
    press(&mut h, p);
    release(&mut h, p);
    assert_eq!(caret(&h), 25);
    assert_eq!(ime(&h).origin, Point::new(x + 25.0 * ADV, y));
}

#[test]
fn pressing_and_dragging_never_measure_text() {
    let (mut h, calls) = counting(Doc::with(&lines(40, |i| format!("dòng {i} có chữ"))));
    h.key(NamedKey::Tab);
    named(&mut h, NamedKey::Home, true, false);
    h.advance(Duration::from_secs(1));
    let before = calls.load(Ordering::SeqCst);
    let from = at(&h, 0.0, 2.0);
    press(&mut h, from);
    for k in 0..6 {
        h.hover(at(&h, k as f32, 3.0 + k as f32));
    }
    let end = at(&h, 5.0, 8.0);
    release(&mut h, end);
    let (_, c, a) = state(&h);
    assert!(c > a, "đã chọn qua nhiều dòng");
    assert_eq!(
        calls.load(Ordering::SeqCst),
        before,
        "hit-test đọc bảng của khung, không đo"
    );
}

// ---------------------------------------------------------------------------------------------
// Khung đã vẽ khác state
// ---------------------------------------------------------------------------------------------

#[test]
fn a_press_before_the_redraw_maps_through_an_unpainted_line_break() {
    let mut h = focused(Doc::with("abc\ndef"));
    named(&mut h, NamedKey::Home, true, false);
    h.advance(Duration::from_secs(1));
    // State có thêm "\n" ở đầu, khung đã vẽ chưa có.
    h.send_before_redraw(PlatformEvent::key(
        Key::Named(NamedKey::Enter),
        ButtonState::Pressed,
        false,
        Modifiers::default(),
    ));
    assert_eq!(state(&h).0, "\nabc\ndef");
    // Nhấn trên chữ đã vẽ: dòng 1 ("def"), sau "d" (byte 5 của khung) → byte 6 của chuỗi hiện tại.
    let p = at(&h, 1.0, 1.0);
    h.send_before_redraw(PlatformEvent::PointerMoved { position: p });
    h.send_before_redraw(PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state: ButtonState::Pressed,
        position: p,
    });
    assert_eq!(caret(&h), 6);
    h.send(PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state: ButtonState::Released,
        position: p,
    });
    h.type_text("X");
    assert_eq!(value(&h), "\nabc\ndXef");
}

#[test]
fn an_app_rewriting_the_value_reaches_state_and_frame_together() {
    let mut h = focused(Doc {
        upper: true,
        ..Doc::with("abc\ndef")
    });
    h.type_text("x");
    assert_eq!(value(&h), "ABC\nDEFX");
    assert_eq!(state(&h).0, "ABC\nDEFX");
    assert_eq!(painted(&h), ["ABC", "DEFX"]);
    h.advance(Duration::from_secs(1));
    // Sửa tiếp trước khung kế: lần nhấn đi qua lần sửa đó trên khung mới.
    h.send_before_redraw(PlatformEvent::TextInput("y".to_owned()));
    assert_eq!(state(&h).0, "ABC\nDEFXy");
    let p = at(&h, 0.0, 1.0);
    h.send_before_redraw(PlatformEvent::PointerMoved { position: p });
    h.send_before_redraw(PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state: ButtonState::Pressed,
        position: p,
    });
    assert_eq!(caret(&h), 1);
    h.send(PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state: ButtonState::Released,
        position: p,
    });
    assert_eq!(value(&h), "ABC\nDEFXY");
}

#[test]
fn arrow_keys_before_the_redraw_read_the_painted_frame_mapped_to_the_state() {
    let mut h = focused(Doc::with("abcdef\nabcdef"));
    named(&mut h, NamedKey::Home, true, false);
    times(&mut h, NamedKey::ArrowRight, 3);
    // Chèn "XY" trước con trỏ rồi ↓ trước khi vẽ lại: khung là "abcdef\nabcdef", con trỏ (byte 5) ở byte 3 của khung.
    h.send_before_redraw(PlatformEvent::TextInput("XY".to_owned()));
    for state in [ButtonState::Pressed, ButtonState::Released] {
        h.send_before_redraw(PlatformEvent::key(
            Key::Named(NamedKey::ArrowDown),
            state,
            false,
            Modifiers::default(),
        ));
    }
    // Dòng dưới, cột của byte 3 khung (21 dp): byte 10 của khung → 12 của chuỗi hiện tại.
    assert_eq!(caret(&h), 12);
    h.render();
    h.type_text("|");
    assert_eq!(value(&h), "abcXYdef\nabc|def");
}

// ---------------------------------------------------------------------------------------------
// IME
// ---------------------------------------------------------------------------------------------

#[test]
fn preedit_is_painted_in_its_line_and_only_the_commit_emits_on_change() {
    let mut h = focused(Doc::with("abc\ndef"));
    named(&mut h, NamedKey::Home, true, false);
    named(&mut h, NamedKey::ArrowRight, false, false);
    let (x, y) = origin(&h);
    h.ime_preedit("xy", None);
    assert_eq!(painted(&h), ["axybc", "def"]);
    assert_eq!(value(&h), "abc\ndef");
    assert!(h.app().changes.is_empty(), "preedit không phát on_change");
    assert_eq!(ime(&h).origin, Point::new(x + 3.0 * ADV, y));
    h.ime_preedit("xyz", Some((1, 1)));
    assert_eq!(ime(&h).origin, Point::new(x + 2.0 * ADV, y));
    assert!(h.app().changes.is_empty());
    h.type_text("xyz");
    assert_eq!(value(&h), "axyzbc\ndef");
    assert_eq!(h.app().changes, ["axyzbc\ndef"]);
}

#[test]
fn a_preedit_crossing_a_soft_break_is_underlined_on_both_lines_and_the_caret_follows_it() {
    let mut h = focused(Doc::with("aaaa bbbb cccc dddd eee"));
    let (x, y) = origin(&h);
    h.ime_preedit("zzzzzzzz", Some((2, 2)));
    assert_eq!(painted(&h), ["aaaa bbbb cccc dddd ", "eeezzzzzzzz"]);
    // Con trỏ IME sau "zz" trên dòng mềm thứ hai.
    assert_eq!(ime(&h).origin, Point::new(x + 5.0 * ADV, snap(y + LINE)));
    assert!(h.app().changes.is_empty());
    // Gạch chân dưới "zzzzzzzz" (từ 3 ký tự tới 11 ký tự, dòng 2).
    let d = dump(&h);
    assert!(
        d.contains(&format!("rect {:.2},", x + 3.0 * ADV)),
        "gạch chân bắt đầu sau \"eee\":\n{d}"
    );
}

#[test]
fn a_preedit_over_a_selection_across_lines_replaces_it_only_on_commit() {
    let mut h = focused(Doc::with("abc\ndef"));
    named(&mut h, NamedKey::Home, true, false);
    named(&mut h, NamedKey::ArrowRight, false, false);
    named(&mut h, NamedKey::ArrowDown, false, true);
    h.ime_preedit("Q", None);
    assert_eq!(painted(&h), ["aQef"]);
    assert_eq!(value(&h), "abc\ndef");
    // Huỷ preedit: vùng chọn còn nguyên.
    h.send(PlatformEvent::ImeDisabled);
    assert_eq!(painted(&h), ["abc", "def"]);
    let (_, c, a) = state(&h);
    assert_eq!((a, c), (1, 5));
    h.ime_preedit("Q", None);
    h.type_text("Q");
    assert_eq!(value(&h), "aQef");
    assert_eq!(h.app().changes, ["aQef"]);
}

#[test]
fn a_preedit_with_line_breaks_stays_on_one_line() {
    let mut h = focused(Doc::with("ab"));
    h.ime_preedit("x\ny\r\nz", None);
    let lines = painted(&h);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(!lines[0].contains('\n'));
    assert!(lines[0].starts_with("ab"));
    assert!(h.app().changes.is_empty());
}

#[test]
fn moving_focus_away_commits_the_preedit_once() {
    let mut h = focused(Doc::with("ab\ncd"));
    h.ime_preedit("xy", None);
    assert_eq!(painted(&h), ["ab", "cdxy"]);
    h.key(NamedKey::Tab);
    assert_eq!(h.focused(), Some(ok_button()));
    assert_eq!(painted(&h), ["ab", "cdxy"]);
    assert_eq!(value(&h), "ab\ncdxy");
    assert_eq!(h.app().changes, ["ab\ncdxy"]);
}

#[test]
fn the_ime_area_follows_the_caret_line() {
    let mut h = focused(Doc::with("abc\ndef\nghi"));
    let (x, y) = origin(&h);
    named(&mut h, NamedKey::Home, true, false);
    assert_eq!(ime(&h).origin, Point::new(x, y));
    named(&mut h, NamedKey::ArrowDown, false, false);
    assert_eq!(ime(&h).origin, Point::new(x, snap(y + LINE)));
    named(&mut h, NamedKey::End, false, false);
    assert_eq!(ime(&h).origin, Point::new(x + 3.0 * ADV, snap(y + LINE)));
    assert_eq!(ime(&h).size, Size::new(1.0, LINE));
}

#[test]
fn navigation_selection_and_presses_never_emit_on_change() {
    let mut h = focused(Doc::with("abc\ndef"));
    for k in [
        NamedKey::ArrowUp,
        NamedKey::ArrowLeft,
        NamedKey::Home,
        NamedKey::End,
        NamedKey::ArrowDown,
        NamedKey::PageUp,
        NamedKey::PageDown,
    ] {
        named(&mut h, k, false, false);
        named(&mut h, k, false, true);
    }
    h.advance(Duration::from_secs(1));
    let p = at(&h, 0.0, 1.0);
    press(&mut h, p);
    release(&mut h, p);
    assert!(h.app().changes.is_empty());
    named(&mut h, NamedKey::Enter, false, false);
    assert_eq!(h.app().changes, ["a\nbc\ndef"]);
}

// ---------------------------------------------------------------------------------------------
// Cuộn, chỉ vẽ phần thấy được, số lần đo
// ---------------------------------------------------------------------------------------------

#[test]
fn typing_past_the_last_row_scrolls_to_keep_the_caret_visible() {
    let mut h = focused(Doc {
        rows: (1, 3),
        ..Doc::default()
    });
    for i in 0..12 {
        h.type_text(&format!("L{i}"));
        named(&mut h, NamedKey::Enter, false, false);
        let caret = ime(&h);
        assert!(inside(caret, content(&h)), "dòng {i}: {caret:?}");
    }
    assert_eq!(
        h.rect_of(&doc()).unwrap().size.height,
        snap(3.0 * LINE + 2.0 * PAD_Y)
    );
    assert!((scroll_y(&h) - (13.0 * LINE - content(&h).size.height)).abs() < 1e-3);
    named(&mut h, NamedKey::Home, true, false);
    assert_eq!(scroll_y(&h), 0.0);
    assert!(inside(ime(&h), content(&h)));
}

#[test]
fn the_wheel_scrolls_the_text_and_the_next_edit_reveals_the_caret_again() {
    let mut h = focused(Doc {
        rows: (3, 3),
        ..Doc::with(&lines(20, |i| format!("line {i}")))
    });
    let bottom = 20.0 * LINE - content(&h).size.height;
    assert!((scroll_y(&h) - bottom).abs() < 1e-3);
    let mid = at(&h, 1.0, 1.0);
    h.scroll_at(mid, 2.0);
    let up = scroll_y(&h);
    assert!(up < bottom, "cuộn lên: {up}");
    assert_eq!(caret(&h), state(&h).0.len(), "con lăn không dời con trỏ");
    h.type_text("!");
    assert!(
        (scroll_y(&h) - bottom).abs() < 1e-3,
        "sửa thì con trỏ về tầm nhìn: {} (đáy {bottom}, đã cuộn {up})",
        scroll_y(&h)
    );
    // Chạm đầu: con lăn không đi quá 0.
    h.scroll_at(mid, 1000.0);
    assert_eq!(scroll_y(&h), 0.0);
}

#[test]
fn only_visible_lines_and_their_padding_are_painted() {
    let text = lines(5000, |i| format!("dòng {i}"));
    let mut h = Harness::new(Doc::with(&text), VIEWPORT);
    let first = painted(&h);
    // Ô 8 dòng không cuộn: 8 dòng thấy được + 3 dòng đệm dưới.
    assert_eq!(first.len(), 11, "{first:?}");
    assert_eq!(first[0], "dòng 0");
    h.key(NamedKey::Tab);
    let last = painted(&h);
    assert!(last.len() <= 8 + 1 + 2 * 3, "{}", last.len());
    assert_eq!(last.last().map(String::as_str), Some("dòng 4999"));
}

#[test]
fn the_first_frame_measures_only_the_visible_paragraphs() {
    let (mut h, calls) = counting(Doc::with(&lines(5000, |i| format!("dòng {i}"))));
    let first = calls.load(Ordering::SeqCst);
    assert!((1..=11).contains(&first), "khung đầu đo {first} đoạn");
    h.key(NamedKey::Tab);
    let focus = calls.load(Ordering::SeqCst) - first;
    assert!(
        focus <= 8 + 1 + 2 * 3,
        "focus (cuộn xuống cuối) đo {focus} đoạn"
    );
}

#[test]
fn editing_one_paragraph_measures_exactly_that_paragraph() {
    let (mut h, calls) = counting(Doc::with(&lines(5000, |i| format!("dòng {i}"))));
    h.key(NamedKey::Tab);
    let mut last = calls.load(Ordering::SeqCst);
    let mut step = |what: &str, expect: Option<usize>| {
        let now = calls.load(Ordering::SeqCst);
        if let Some(expect) = expect {
            assert_eq!(now - last, expect, "{what}");
        }
        last = now;
    };
    h.type_text("x");
    step("gõ ở đoạn cuối", Some(1));
    h.type_text("ệ");
    step("gõ tiếp", Some(1));
    named(&mut h, NamedKey::Backspace, false, false);
    step("xoá một grapheme", Some(1));
    // Enter ở cuối: đoạn cũ giữ nguyên (dùng lại), đoạn mới rỗng (không cần đo).
    named(&mut h, NamedKey::Enter, false, false);
    step("Enter ở cuối", Some(0));
    named(&mut h, NamedKey::Backspace, false, false);
    step("nối lại", Some(0));
    // Về đầu tài liệu (đo các đoạn đầu lần đầu), rồi gõ ở đoạn đầu.
    named(&mut h, NamedKey::Home, true, false);
    step("Ctrl+Home", None);
    h.type_text("y");
    step("gõ ở đoạn đầu", Some(1));
    assert!(value(&h).starts_with("ydòng 0\n"));
    assert!(value(&h).ends_with("dòng 4999x"));
}

// ---------------------------------------------------------------------------------------------
// Hàng, chữ gợi ý, giá trị có điều khiển, vô hiệu, nhấp nháy
// ---------------------------------------------------------------------------------------------

#[test]
fn the_box_height_follows_the_paragraph_count_within_its_rows() {
    let height = |doc: Doc| {
        let h = Harness::new(doc, VIEWPORT);
        h.rect_of(&WidgetId::from_keys(["main", "doc"]))
            .unwrap()
            .size
            .height
    };
    let rows = |n: f32| snap(n * LINE + 2.0 * PAD_Y);
    assert_eq!(height(Doc::with("a")), rows(3.0));
    assert_eq!(height(Doc::with("a\nb\nc\nd\ne")), rows(5.0));
    assert_eq!(height(Doc::with(&lines(12, |i| i.to_string()))), rows(8.0));
    // Dòng mềm không làm ô cao thêm.
    assert_eq!(height(Doc::with(&"aaaa ".repeat(40))), rows(3.0));
    assert_eq!(
        height(Doc {
            rows: (0, 0),
            ..Doc::with("a\nb")
        }),
        rows(1.0)
    );
    assert_eq!(
        height(Doc {
            rows: (5, 2),
            ..Doc::with("a")
        }),
        rows(5.0)
    );
}

#[test]
fn enter_grows_the_box_up_to_max_rows() {
    let mut h = focused(Doc::with("a"));
    let rows =
        |h: &Harness<Doc>| ((h.rect_of(&doc()).unwrap().size.height - 2.0 * PAD_Y) / LINE).round();
    assert_eq!(rows(&h), 3.0);
    for _ in 0..3 {
        named(&mut h, NamedKey::Enter, false, false);
    }
    assert_eq!(rows(&h), 4.0);
    for _ in 0..10 {
        named(&mut h, NamedKey::Enter, false, false);
    }
    assert_eq!(rows(&h), 8.0);
}

#[test]
fn the_placeholder_shows_its_lines_only_while_empty() {
    let mut h = focused(Doc {
        placeholder: "Ghi chú\ndòng hai".to_owned(),
        ..Doc::default()
    });
    assert_eq!(painted(&h), ["Ghi chú", "dòng hai"]);
    h.ime_preedit("x", None);
    assert_eq!(painted(&h), ["x"], "preedit che chữ gợi ý");
    h.type_text("x");
    assert_eq!(painted(&h), ["x"]);
}

#[test]
fn an_app_rejecting_a_change_keeps_its_value_on_screen() {
    let mut h = focused(Doc {
        accept: false,
        ..Doc::with("a\nb")
    });
    named(&mut h, NamedKey::Enter, false, false);
    h.type_text("x");
    assert_eq!(value(&h), "a\nb");
    assert_eq!(painted(&h), ["a", "b"]);
    assert_eq!(h.app().changes, ["a\nb\n", "a\nbx"]);
}

#[test]
fn a_disabled_box_takes_no_focus_input_or_timer() {
    let mut h = Harness::new(
        Doc {
            disabled: true,
            ..Doc::with("a")
        },
        VIEWPORT,
    );
    h.key(NamedKey::Tab);
    assert_eq!(h.focused(), Some(ok_button()));
    let p = at(&h, 0.0, 1.0);
    h.click_at(p);
    assert_ne!(h.focused(), Some(doc()));
    h.type_text("x");
    assert_eq!(value(&h), "a");
    assert_eq!(h.host().pending_timers(), 0);
}

#[test]
fn the_caret_blinks_only_while_focused() {
    let mut h = Harness::new(Doc::with("a\nb"), VIEWPORT);
    assert_eq!(h.host().pending_timers(), 0);
    h.key(NamedKey::Tab);
    assert_eq!(h.host().pending_timers(), 1, "một hẹn nhấp nháy");
    h.key(NamedKey::Tab);
    assert_eq!(h.focused(), Some(ok_button()));
    assert_eq!(h.host().pending_timers(), 0, "rời ô thì huỷ hẹn");
}

/// App một ô nhiều dòng: ở lần nhấn phím đầu (trước khi Tab đặt focus và hẹn nhấp nháy được xin) hẹn một giờ của chính
/// nó cùng hạn với hẹn nhấp nháy; khi giờ đó bắn thì bỏ focus. Ghi mọi `Timer` tới `on_platform_event`.
#[derive(Default)]
struct BlurOnTimer {
    own: Option<TimerId>,
    seen: Vec<TimerId>,
}

impl Ui for BlurOnTimer {
    type Msg = String;

    fn update(&mut self, _: String) {}

    fn on_key(&mut self, _: &KeyPress, cx: &mut UiCx<'_>) -> EventFlow {
        if self.own.is_none() {
            self.own = cx.set_timer_after(Theme::light().motion.caret_blink).ok();
        }
        EventFlow::Continue
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
        if let PlatformEvent::Timer(id) = event {
            self.seen.push(*id);
            if Some(*id) == self.own {
                cx.blur();
            }
        }
        EventFlow::Continue
    }

    fn view(&self) -> Element<String> {
        Element::stack(vec![
            Element::column(vec![
                Element::text_area(TextArea::new("ab\ncd", |s| s))
                    .with_key("doc")
                    .width(Length::Fixed(WIDTH)),
            ])
            .with_key("main"),
        ])
    }
}

/// Hẹn của app và hẹn nhấp nháy đến hạn cùng lúc (`Harness` lấy cả lô rồi mới giao): giờ của app bỏ focus, lần đồng bộ
/// huỷ hẹn nhấp nháy đã bắn; sự kiện muộn của hẹn đó bị UI tiêu thụ (đường huỷ duy nhất qua bộ ghi hẹn), không tới app.
#[test]
fn a_blink_timer_fired_in_the_same_batch_as_a_blur_never_reaches_the_app() {
    let mut h = Harness::new(BlurOnTimer::default(), VIEWPORT);
    h.key(NamedKey::Tab);
    assert_eq!(h.focused(), Some(doc()));
    let own = h.app().own.expect("app đã hẹn giờ");
    assert_eq!(h.host().pending_timers(), 2, "giờ của app và hẹn nhấp nháy");
    h.advance(Theme::light().motion.caret_blink);
    assert_eq!(h.focused(), None, "giờ của app đã bỏ focus");
    assert_eq!(h.app().seen, vec![own], "hẹn nhấp nháy đã huỷ bị tiêu thụ");
    assert_eq!(h.host().pending_timers(), 0);
    h.key(NamedKey::Tab);
    assert_eq!(h.host().pending_timers(), 1);
    assert_eq!(h.app().seen.len(), 1);
}

/// App có modal (`on_dismiss`) chứa một ô nhiều dòng.
struct Dialog {
    open: bool,
    value: String,
    dismisses: usize,
}

#[derive(Debug, Clone, PartialEq)]
enum DialogMsg {
    Change(String),
    Dismiss,
}

impl Ui for Dialog {
    type Msg = DialogMsg;

    fn update(&mut self, msg: DialogMsg) {
        match msg {
            DialogMsg::Change(s) => self.value = s,
            DialogMsg::Dismiss => {
                self.dismisses += 1;
                self.open = false;
            }
        }
    }

    fn view(&self) -> Element<DialogMsg> {
        let mut layers = vec![Element::column(vec![Element::label("nền")]).with_key("main")];
        if self.open {
            let body = Element::column(vec![
                Element::text_area(TextArea::new(self.value.clone(), DialogMsg::Change))
                    .with_key("note"),
            ])
            .with_key("body");
            layers.push(
                Element::modal(
                    Modal::new(body)
                        .width(Length::Fixed(240.0))
                        .on_dismiss(DialogMsg::Dismiss),
                )
                .with_key("dialog"),
            );
        }
        Element::stack(layers)
    }
}

#[test]
fn escape_in_a_modal_text_area_dismisses_the_modal_and_enter_stays_in_the_box() {
    let note = WidgetId::from_keys(["dialog", "body", "note"]);
    let mut h = Harness::new(
        Dialog {
            open: true,
            value: "a".to_owned(),
            dismisses: 0,
        },
        VIEWPORT,
    );
    h.click(&note);
    assert_eq!(h.focused(), Some(note));
    h.advance(Duration::from_secs(1));
    for state in [ButtonState::Pressed, ButtonState::Released] {
        h.send(PlatformEvent::key(
            Key::Named(NamedKey::Enter),
            state,
            false,
            Modifiers::default(),
        ));
    }
    assert_eq!(h.app().value, "a\n", "Enter xuống dòng trong ô");
    assert!(h.app().open);
    for state in [ButtonState::Pressed, ButtonState::Released] {
        h.send(PlatformEvent::key(
            Key::Named(NamedKey::Escape),
            state,
            false,
            Modifiers::default(),
        ));
    }
    assert_eq!(h.app().dismisses, 1, "Esc không bị ô giữ");
    assert!(!h.app().open);
    assert_eq!(
        h.host().pending_timers(),
        0,
        "ô biến mất: huỷ hẹn nhấp nháy"
    );
}

#[test]
fn the_box_passes_the_text_size_and_target_audits() {
    let h = focused(Doc::with("Xin chào\ndòng hai"));
    assert!(audit_text_sizes(h.presented().unwrap(), 12.0).is_empty());
    assert!(audit_targets(h.ui_app(), &h.interactive_ids(), 24.0).is_empty());
}

// ---------------------------------------------------------------------------------------------
// Đầu vào xấu
// ---------------------------------------------------------------------------------------------

#[test]
fn hostile_pointer_and_wheel_input_never_panics() {
    let mut h = focused(Doc {
        rows: (3, 3),
        ..Doc::with(&lines(30, |i| format!("ệ{i}👩\u{200d}💻")))
    });
    let mid = at(&h, 1.0, 1.0);
    for p in [
        Point::new(f32::NAN, f32::NAN),
        Point::new(f32::INFINITY, f32::NEG_INFINITY),
        Point::new(-1e30, 1e30),
        Point::new(mid.x, f32::NAN),
        Point::new(f32::NAN, mid.y),
    ] {
        h.advance(Duration::from_secs(1));
        press(&mut h, p);
        h.hover(Point::new(p.y, p.x));
        release(&mut h, p);
    }
    for lines in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e30, -1e30, 0.0] {
        h.scroll_at(mid, lines);
        let y = scroll_y(&h);
        assert!(y.is_finite() && y >= 0.0, "{lines}: {y}");
    }
    let (text, c, a) = state(&h);
    assert!(text.is_char_boundary(c) && text.is_char_boundary(a));
    assert!(h.app().changes.is_empty());
}

#[test]
fn an_empty_or_zero_width_box_never_panics() {
    for width in [0.0, 1.0, 8.0, 16.0, 17.0] {
        let mut h = Harness::new(
            Doc {
                width,
                ..Doc::with("ab\ncd")
            },
            VIEWPORT,
        );
        h.key(NamedKey::Tab);
        let focused = h.focused() == Some(doc());
        h.type_text("x");
        named(&mut h, NamedKey::ArrowUp, false, false);
        named(&mut h, NamedKey::End, false, false);
        named(&mut h, NamedKey::ArrowDown, false, true);
        h.ime_preedit("y", None);
        let p = at(&h, 0.0, 0.0);
        h.click_at(p);
        // Ô không có vùng nội dung thì không nhận focus bằng Tab; có thì vẫn soạn được.
        assert_eq!(value(&h).contains('x'), focused, "{width}");
    }
}

// ---------------------------------------------------------------------------------------------
// Golden
// ---------------------------------------------------------------------------------------------

fn golden_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/text_area")
        .join(format!("{name}.txt"))
}

#[test]
fn golden_wrapped_text_with_a_selection_across_lines() {
    let mut h = focused(Doc::with(
        "Xin chào\nTiếng Việt có dấu và một dòng rất dài để ngắt mềm\ncuối",
    ));
    named(&mut h, NamedKey::Home, true, false);
    times(&mut h, NamedKey::ArrowRight, 4);
    named(&mut h, NamedKey::ArrowDown, false, true);
    named(&mut h, NamedKey::ArrowDown, false, true);
    assert_golden(golden_path("wrapped_selection"), &dump(&h));
}

#[test]
fn golden_preedit_across_a_soft_break() {
    let mut h = focused(Doc::with("aaaa bbbb cccc dddd eee"));
    h.ime_preedit("zzzzzzzz", Some((2, 2)));
    assert_golden(golden_path("preedit_soft_break"), &dump(&h));
}

#[test]
fn golden_placeholder() {
    let h = Harness::new(
        Doc {
            placeholder: "Ghi chú\ndòng hai".to_owned(),
            ..Doc::default()
        },
        VIEWPORT,
    );
    assert_golden(golden_path("placeholder"), &dump(&h));
}
