//! U-TEXT-UNDO: hoàn tác và làm lại của `TextEditState` (lõi) và của `TextInput`, `TextArea` qua `UiApp` thật
//! (`Harness`). Luật ở `changes/U-TEXT-UNDO.md`.
//!
//! IME ở đây là sự kiện giả lập theo thứ tự winit phát; chưa thử bằng IME thật.

use macon_ui::components::Element;
use macon_ui::engine::geometry::{Point, Size};
use macon_ui::engine::input::NamedKey;
use macon_ui::id::WidgetId;
use macon_ui::layouts::Length;
use macon_ui::runtime::Ui;
use macon_ui::testing::Harness;
use macon_ui::text_edit::{
    EditCommand, EditOutcome, Motion, Preedit, TextEditState, UNDO_GROUP_BYTES, UNDO_MAX_BYTES,
    UNDO_MAX_STEPS,
};
use macon_ui::widgets::text_area::TextArea;
use macon_ui::widgets::text_input::TextInput;

// ── Lõi ──────────────────────────────────────────────────────────────────────────────────────

/// Gõ từng ký tự, như bàn phím.
fn typed(s: &mut TextEditState, text: &str) {
    for c in text.chars() {
        s.apply(EditCommand::Insert(c.to_string()));
    }
}

fn undo(s: &mut TextEditState) -> EditOutcome {
    s.apply(EditCommand::Undo)
}

fn redo(s: &mut TextEditState) -> EditOutcome {
    s.apply(EditCommand::Redo)
}

fn go(s: &mut TextEditState, motion: Motion, select: bool) {
    s.apply(EditCommand::Move { motion, select });
}

/// Mọi chuỗi đi qua khi hoàn tác tới hết.
fn undo_all(s: &mut TextEditState) -> Vec<String> {
    let mut seen = Vec::new();
    while undo(s).text_changed {
        seen.push(s.text().to_owned());
        assert!(seen.len() < 10_000, "hoàn tác không dừng");
    }
    seen
}

#[test]
fn typing_in_a_row_is_one_step_and_redo_brings_it_back() {
    let mut s = TextEditState::new("x");
    typed(&mut s, "tiếng");
    let out = undo(&mut s);
    assert!(out.text_changed && out.caret_moved);
    assert_eq!((s.text(), s.caret()), ("x", 1));
    assert_eq!(undo(&mut s), EditOutcome::default());
    assert!(redo(&mut s).text_changed);
    assert_eq!((s.text(), s.caret()), ("xtiếng", "xtiếng".len()));
    assert_eq!(redo(&mut s), EditOutcome::default());
}

#[test]
fn moving_the_caret_starts_a_new_step() {
    let mut s = TextEditState::new("");
    typed(&mut s, "ab");
    go(&mut s, Motion::Left, false);
    go(&mut s, Motion::Right, false);
    typed(&mut s, "cd");
    assert_eq!(undo_all(&mut s), ["ab", ""]);
}

#[test]
fn a_paste_is_its_own_step_on_both_sides() {
    let mut s = TextEditState::new("");
    typed(&mut s, "a");
    s.apply(EditCommand::Paste("b".to_owned()));
    typed(&mut s, "c");
    assert_eq!(s.text(), "abc");
    assert_eq!(undo_all(&mut s), ["ab", "a", ""]);
}

#[test]
fn deletions_break_typing_and_a_change_of_direction_breaks_deletions() {
    let mut s = TextEditState::new("0123456789");
    s.apply(EditCommand::SetCaret {
        byte: 5,
        select: false,
    });
    typed(&mut s, "ab");
    s.apply(EditCommand::Backspace);
    s.apply(EditCommand::Backspace);
    s.apply(EditCommand::Backspace);
    s.apply(EditCommand::Delete);
    s.apply(EditCommand::Delete);
    typed(&mut s, "z");
    assert_eq!(s.text(), "0123z789");
    assert_eq!(
        undo_all(&mut s),
        ["0123789", "012356789", "01234ab56789", "0123456789"]
    );
    // Con trỏ về chỗ của nó trước lần gõ đầu.
    assert_eq!(s.caret(), 5);
}

#[test]
fn a_word_or_selection_deletion_is_one_step_and_undo_restores_the_selection() {
    let mut s = TextEditState::new("một hai ba");
    s.apply(EditCommand::DeleteWordBackward);
    s.apply(EditCommand::DeleteWordBackward);
    assert_eq!(s.text(), "một ");
    assert_eq!(undo_all(&mut s), ["một hai ", "một hai ba"]);

    s.apply(EditCommand::SelectAll);
    typed(&mut s, "xy");
    assert_eq!(s.text(), "xy");
    undo(&mut s);
    assert_eq!((s.text(), s.selected_text()), ("một hai ba", "một hai ba"));
    redo(&mut s);
    assert_eq!((s.text(), s.caret(), s.selected_text()), ("xy", 2, ""));
}

#[test]
fn a_new_edit_drops_the_redo_steps_but_moving_does_not() {
    let mut s = TextEditState::new("");
    typed(&mut s, "ab");
    undo(&mut s);
    go(&mut s, Motion::Home, false);
    assert!(redo(&mut s).text_changed, "di chuyển không bỏ bước làm lại");
    undo(&mut s);
    typed(&mut s, "c");
    assert_eq!(redo(&mut s), EditOutcome::default());
    assert_eq!(s.text(), "c");
    // Chữ gõ sau một lần hoàn tác không nhập vào bước cũ hơn.
    typed(&mut s, "d");
    assert_eq!(undo_all(&mut s), [""]);
}

#[test]
fn typing_after_an_undo_does_not_join_the_step_before() {
    let mut s = TextEditState::new("");
    typed(&mut s, "a");
    s.apply(EditCommand::Paste("b".to_owned()));
    undo(&mut s);
    typed(&mut s, "c");
    assert_eq!(undo_all(&mut s), ["a", ""]);
}

#[test]
fn an_ime_commit_is_one_step() {
    let mut s = TextEditState::new("");
    typed(&mut s, "a");
    // winit: preedit, preedit rỗng, rồi chữ chốt.
    s.apply(EditCommand::SetPreedit(Preedit::new("vie", Some((3, 3)))));
    s.apply(EditCommand::SetPreedit(Preedit::new("", None)));
    s.apply(EditCommand::Insert("việt".to_owned()));
    typed(&mut s, "b");
    assert_eq!(undo_all(&mut s), ["aviệt", "a", ""]);
    // Chốt thẳng khi preedit còn hiện.
    s.apply(EditCommand::SetPreedit(Preedit::new("x", None)));
    s.apply(EditCommand::Insert("x".to_owned()));
    typed(&mut s, "y");
    assert_eq!(undo_all(&mut s), ["x", ""]);
}

#[test]
fn undo_and_redo_leave_a_live_preedit_alone() {
    let mut s = TextEditState::new("");
    typed(&mut s, "ab");
    s.apply(EditCommand::Paste("c".to_owned()));
    undo(&mut s);
    s.apply(EditCommand::SetPreedit(Preedit::new("đa", Some((3, 3)))));
    let before = s.clone();
    assert_eq!(undo(&mut s), EditOutcome::default());
    assert_eq!(redo(&mut s), EditOutcome::default());
    assert_eq!(s, before);
    assert_eq!(s.preedit().map(|p| p.text.as_str()), Some("đa"));
    // IME huỷ: lịch sử còn nguyên cả hai phía.
    s.apply(EditCommand::ClearPreedit);
    assert!(redo(&mut s).text_changed);
    assert_eq!(undo_all(&mut s), ["ab", ""]);
}

#[test]
fn a_different_app_value_clears_the_history_and_the_same_value_keeps_it() {
    let mut s = TextEditState::new("");
    typed(&mut s, "ab");
    s.set_text("ab");
    assert_eq!(undo_all(&mut s), [""]);
    redo(&mut s);
    s.set_text("AB");
    assert_eq!(undo(&mut s), EditOutcome::default());
    assert_eq!(redo(&mut s), EditOutcome::default());
    assert_eq!(s.text(), "AB");
}

#[test]
fn undo_never_exceeds_a_lowered_limit() {
    let mut s = TextEditState::new("abcdef").with_max_len(6);
    s.apply(EditCommand::SelectAll);
    s.apply(EditCommand::Delete);
    let mut s = s.with_max_len(3);
    undo(&mut s);
    assert_eq!(s.text(), "");
}

#[test]
fn the_history_is_bounded_in_steps() {
    let mut s = TextEditState::new("");
    for _ in 0..UNDO_MAX_STEPS + 50 {
        s.apply(EditCommand::Paste("x".to_owned()));
    }
    let seen = undo_all(&mut s);
    assert_eq!(seen.len(), UNDO_MAX_STEPS);
    // Bước cũ nhất bị bỏ, không phải bước mới nhất.
    assert_eq!(s.text().len(), 50);
}

#[test]
fn the_history_is_bounded_in_bytes() {
    let chunk = "x".repeat(UNDO_MAX_BYTES / 4);
    let mut s = TextEditState::new("");
    for _ in 0..6 {
        s.apply(EditCommand::Paste(chunk.clone()));
    }
    assert_eq!(undo_all(&mut s).len(), 4);
    // Một bước lớn hơn cả trần không giữ được, và không bước cũ nào nhảy qua nó.
    let mut s = TextEditState::new("");
    typed(&mut s, "a");
    s.apply(EditCommand::Paste("y".repeat(UNDO_MAX_BYTES + 1)));
    assert_eq!(undo(&mut s), EditOutcome::default());
    typed(&mut s, "b");
    assert!(undo(&mut s).text_changed);
    assert_eq!(s.text().len(), UNDO_MAX_BYTES + 2);
}

#[test]
fn a_very_long_run_of_typing_splits_into_bounded_steps() {
    let mut s = TextEditState::new("");
    typed(&mut s, &"x".repeat(UNDO_GROUP_BYTES + 10));
    assert_eq!(
        undo_all(&mut s),
        ["x".repeat(UNDO_GROUP_BYTES), String::new()]
    );
}

/// Dãy lệnh ngẫu nhiên: hoàn tác tới hết rồi làm lại tới hết đi qua đúng các chuỗi, và về đúng chuỗi cuối.
#[test]
fn random_edits_round_trip_through_undo_and_redo() {
    const PIECES: [&str; 7] = ["a", "e", "\u{301}", "👩\u{200d}💻", "🇻", "\n", "tiếng việt"];
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut below = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    for case in 0..400 {
        let start = "ab\u{301}c 🇻🇳 d";
        let mut s = if case % 2 == 0 {
            TextEditState::new(start)
        } else {
            TextEditState::multiline(start)
        };
        for _ in 0..40 {
            let piece = PIECES[below(PIECES.len())].to_owned();
            let cmd = match below(11) {
                0..=2 => EditCommand::Insert(piece),
                3 => EditCommand::Paste(piece),
                4 | 5 => EditCommand::Backspace,
                6 => EditCommand::Delete,
                7 => EditCommand::DeleteWordBackward,
                8 => EditCommand::Undo,
                9 => EditCommand::Redo,
                _ => EditCommand::SetCaret {
                    byte: below(s.text().len() + 1),
                    select: below(2) == 0,
                },
            };
            s.apply(cmd);
        }
        while redo(&mut s).text_changed {}
        let last = s.text().to_owned();
        let mut back = vec![last.clone()];
        back.extend(undo_all(&mut s));
        assert_eq!(back.last().map(String::as_str), Some(start), "ca {case}");
        let mut forth = vec![s.text().to_owned()];
        while redo(&mut s).text_changed {
            forth.push(s.text().to_owned());
        }
        forth.reverse();
        assert_eq!(forth, back, "ca {case}");
    }
}

// ── Ô nhập qua UiApp ─────────────────────────────────────────────────────────────────────────

const VIEWPORT: Size = Size {
    width: 320.0,
    height: 240.0,
};
/// Bề rộng một ký tự của bản đo giả (chữ body 14, 0,5 em) và đệm của ô.
const ADV: f32 = 7.0;
const PAD: f32 = 8.0;

/// App làm gì với chuỗi nhận được.
#[derive(Clone, Copy, PartialEq, Default)]
enum Policy {
    #[default]
    Echo,
    Upper,
    Reject,
}

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Changed(String),
    Set(String),
}

#[derive(Default)]
struct Field {
    area: bool,
    value: String,
    policy: Policy,
    changes: Vec<String>,
}

impl Ui for Field {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Changed(s) => {
                self.changes.push(s.clone());
                match self.policy {
                    Policy::Echo => self.value = s,
                    Policy::Upper => self.value = s.to_uppercase(),
                    Policy::Reject => {}
                }
            }
            Msg::Set(s) => self.value = s,
        }
    }

    fn view(&self) -> Element<Msg> {
        let field = if self.area {
            Element::text_area(TextArea::new(self.value.clone(), Msg::Changed))
        } else {
            Element::text_input(TextInput::new(self.value.clone(), Msg::Changed))
        };
        Element::column(vec![field.width(Length::Fixed(200.0)).with_key("f")]).with_key("main")
    }
}

fn f() -> WidgetId {
    WidgetId::from_keys(["f"])
}

fn field(area: bool, value: &str, policy: Policy) -> Harness<Field> {
    let mut h = Harness::new(
        Field {
            area,
            value: value.to_owned(),
            policy,
            ..Field::default()
        },
        VIEWPORT,
    );
    h.key(NamedKey::Tab);
    assert_eq!(h.focused(), Some(f()));
    h
}

fn edit(h: &Harness<Field>) -> TextEditState {
    h.ui_app()
        .runtime()
        .state(&f())
        .and_then(|s| s.edit.clone())
        .expect("ô phải có state")
}

#[test]
fn the_keys_undo_and_redo_in_both_fields_and_send_on_change() {
    for area in [false, true] {
        let mut h = field(area, "", Policy::Echo);
        h.type_text("a").type_text("b");
        h.press("ArrowLeft").press("ArrowRight");
        h.type_text("c");
        h.app_mut().changes.clear();
        h.press("Ctrl+Z").press("Ctrl+Z").press("Ctrl+Z");
        assert_eq!(h.app().changes, ["ab", ""], "area {area}");
        h.press("Ctrl+Y").press("Ctrl+Shift+Z").press("Ctrl+Y");
        assert_eq!(h.app().changes, ["ab", "", "ab", "abc"], "area {area}");
        assert_eq!(h.app().value, "abc");
        assert_eq!(edit(&h).caret(), 3);
    }
}

#[test]
fn a_clipboard_paste_and_a_cut_are_steps_of_their_own() {
    for area in [false, true] {
        let mut h = field(area, "", Policy::Echo);
        h.type_text("a").put_clipboard("b");
        h.press("Ctrl+V");
        h.type_text("c");
        h.press("Shift+ArrowLeft").press("Ctrl+X");
        assert_eq!(h.app().value, "ab", "area {area}");
        h.app_mut().changes.clear();
        for _ in 0..5 {
            h.press("Ctrl+Z");
        }
        assert_eq!(h.app().changes, ["abc", "ab", "a", ""], "area {area}");
    }
}

#[test]
fn undo_during_a_composition_keeps_the_preedit() {
    for area in [false, true] {
        let mut h = field(area, "", Policy::Echo);
        h.type_text("a");
        h.ime_preedit("vie", Some((3, 3)));
        h.press("Ctrl+Z").press("Ctrl+Y");
        assert_eq!(h.app().value, "a");
        assert_eq!(
            edit(&h).preedit().map(|p| p.text.clone()),
            Some("vie".to_owned())
        );
        h.ime_preedit("", None);
        h.type_text("việt").type_text("b");
        h.app_mut().changes.clear();
        for _ in 0..4 {
            h.press("Ctrl+Z");
        }
        assert_eq!(h.app().changes, ["aviệt", "a", ""], "area {area}");
    }
}

#[test]
fn a_value_the_app_sets_or_transforms_clears_the_history() {
    for area in [false, true] {
        let mut h = field(area, "", Policy::Echo);
        h.type_text("ab");
        h.post([Msg::Set("khác".to_owned())]);
        h.app_mut().changes.clear();
        h.press("Ctrl+Z").press("Ctrl+Y");
        assert_eq!(h.app().value, "khác", "area {area}");

        // App đổi chữ (viết hoa) hay từ chối: chuỗi của ô không còn là kết quả của lần sửa.
        for (policy, value) in [(Policy::Upper, "AB"), (Policy::Reject, "")] {
            let mut h = field(area, "", policy);
            h.type_text("ab");
            assert_eq!(edit(&h).text(), value);
            h.app_mut().changes.clear();
            h.press("Ctrl+Z").press("Ctrl+Y");
            assert!(h.app().changes.is_empty(), "area {area}");
            assert_eq!(edit(&h).text(), value);
        }
    }
}

/// Nhấn chuột tới trước khung kế sau một lần hoàn tác vẫn đi theo chữ đang thấy.
#[test]
fn a_press_before_the_frame_that_shows_an_undo_follows_the_painted_text() {
    use macon_ui::engine::input::{ButtonState, Key, Modifiers, PointerButton};
    use macon_ui::engine::platform::PlatformEvent;
    for area in [false, true] {
        let mut h = field(area, "0123456789", Policy::Echo);
        h.press("Ctrl+Home");
        h.type_text("abc");
        let rect = h.rect_of(&f()).expect("ô có hộp");
        // Ngay trước chữ "5" trên khung đang hiện "abc0123456789".
        let at = Point::new(
            rect.origin.x + PAD + 8.0 * ADV,
            rect.origin.y + if area { 14.0 } else { rect.size.height / 2.0 },
        );
        h.hover(at);
        #[allow(clippy::field_reassign_with_default)]
        let ctrl = {
            let mut m = Modifiers::default();
            m.ctrl = true;
            m
        };
        h.send_before_redraw(PlatformEvent::key(
            Key::Character("z".into()),
            ButtonState::Pressed,
            false,
            ctrl,
        ));
        h.send(PlatformEvent::PointerButton {
            button: PointerButton::Primary,
            state: ButtonState::Pressed,
            position: at,
        });
        assert_eq!(h.app().value, "0123456789", "area {area}");
        assert_eq!(edit(&h).caret(), 5, "area {area}");
    }
}
