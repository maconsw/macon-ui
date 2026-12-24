//! U-TEXT-MASK: `TextInput` che chữ (mật khẩu) qua `UiApp` thật (`Harness`): mỗi grapheme một ký tự che, con trỏ, vùng
//! chọn và chuột đúng chỗ, chữ thật không ra clipboard, `Debug`, bản dump hay display list, thao tác theo từ không lộ ranh
//! giới từ. Luật ở `changes/U-TEXT-MASK.md`. Đo giả 7 dp/ký tự; IME là sự kiện giả lập.

use macon_ui::components::Element;
use macon_ui::engine::display_list::DisplayList;
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::input::{ButtonState, NamedKey, PointerButton};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::WidgetId;
use macon_ui::layouts::{FixedAdvanceMeasure, LayoutInput, Length, layout};
use macon_ui::paint::{PaintInput, paint};
use macon_ui::runtime::{Ui, UiRuntime};
use macon_ui::testing::{Harness, dump_display_list};
use macon_ui::text_edit::{EditCommand, Preedit, TextEditState};
use macon_ui::themes::Theme;
use macon_ui::widgets::text_input::TextInput;

const VIEWPORT: Size = Size {
    width: 320.0,
    height: 200.0,
};
/// Bề rộng một ký tự của bản đo giả và đệm ngang của ô.
const ADV: f32 = 7.0;
const PAD: f32 = 8.0;

/// Sáu grapheme, mỗi cái một độ dài byte và số ký tự khác nhau; có khoảng trắng ở giữa.
const SECRET: &str = "Zé e\u{301}👩\u{200d}💻q";
const GRAPHEMES: [&str; 6] = ["Z", "é", " ", "e\u{301}", "👩\u{200d}💻", "q"];

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Secret(String),
    Plain(String),
    Reveal(bool),
    Remove,
    Disable,
}

#[derive(Default)]
struct Login {
    secret: String,
    plain: String,
    reveal: bool,
    changes: usize,
    removed: bool,
    disabled: bool,
}

impl Ui for Login {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Secret(s) => {
                self.secret = s;
                self.changes += 1;
            }
            Msg::Plain(s) => self.plain = s,
            Msg::Reveal(on) => self.reveal = on,
            Msg::Remove => self.removed = true,
            Msg::Disable => self.disabled = true,
        }
    }

    fn view(&self) -> Element<Msg> {
        let secret = TextInput::new(self.secret.clone(), Msg::Secret).masked(!self.reveal);
        let plain = TextInput::new(self.plain.clone(), Msg::Plain);
        let mut fields = vec![
            Element::text_input(plain)
                .width(Length::Fixed(200.0))
                .with_key("plain"),
        ];
        if !self.removed {
            let secret = Element::text_input(secret)
                .width(Length::Fixed(200.0))
                .disabled(self.disabled)
                .with_key("secret");
            fields.insert(0, secret);
        }
        Element::column(fields)
    }
}

fn id(key: &str) -> WidgetId {
    WidgetId::from_keys([key])
}

fn login(secret: &str) -> Harness<Login> {
    let mut h = Harness::new(
        Login {
            secret: secret.to_owned(),
            ..Login::default()
        },
        VIEWPORT,
    );
    h.key(NamedKey::Tab);
    assert_eq!(h.focused(), Some(id("secret")));
    h
}

fn edit(h: &Harness<Login>) -> TextEditState {
    h.ui_app()
        .runtime()
        .state(&id("secret"))
        .and_then(|s| s.edit.clone())
        .expect("ô phải có state")
}

/// Byte của ranh giới grapheme thứ `n` của [`SECRET`].
fn at(n: usize) -> usize {
    GRAPHEMES[..n].iter().map(|g| g.len()).sum()
}

fn mask(n: usize) -> String {
    "•".repeat(n)
}

/// Điểm cách mép chữ của ô che `chars` ký tự.
fn point(h: &Harness<Login>, chars: f32) -> Point {
    let r = h.rect_of(&id("secret")).expect("ô có hộp");
    Point::new(
        r.origin.x + PAD + chars * ADV,
        r.origin.y + r.size.height / 2.0,
    )
}

fn button(state: ButtonState, position: Point) -> PlatformEvent {
    PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state,
        position,
    }
}

/// Mọi grapheme của [`SECRET`] trừ khoảng trắng: không cái nào được có trong `out`.
fn assert_hidden(out: &str, what: &str) {
    for g in [
        "Zé",
        "é",
        "e\u{301}",
        "\u{301}",
        "👩",
        "💻",
        "\\u{301}",
        "\\u{200d}",
    ] {
        assert!(!out.contains(g), "{what} lộ {g:?}: {out}");
    }
}

fn presented(h: &Harness<Login>) -> &DisplayList {
    h.presented().expect("đã vẽ")
}

#[test]
fn one_mask_is_drawn_per_grapheme_and_the_text_never_leaves_the_state() {
    let mut h = login(SECRET);
    h.press("Ctrl+A");
    let list = presented(&h);
    let dump = dump_display_list(list);
    assert!(dump.contains(&format!("\"{}\"", mask(6))), "{dump}");
    assert_hidden(&dump, "dump");
    assert_hidden(&format!("{list:?}"), "display list");
    let state = h.ui_app().runtime().state(&id("secret")).expect("state");
    assert_hidden(&format!("{state:?}"), "WidgetState");
    assert_hidden(&format!("{:?}", h.ui_app().runtime()), "UiRuntime");
    assert_hidden(&format!("{:?}", h.app().view()), "Element");
    assert_hidden(&format!("{h:?}"), "Harness");
    // Chữ thật vẫn là của ô.
    assert_eq!(edit(&h).text(), SECRET);
}

#[test]
fn painting_without_an_app_is_masked_too() {
    let theme = Theme::light();
    let root = Element::column(vec![
        Element::text_input(TextInput::new(SECRET, Msg::Secret).masked(true))
            .width(Length::Fixed(200.0)),
    ]);
    let mut runtime = UiRuntime::new();
    runtime.reconcile(&root).expect("reconcile");
    let tree = layout(
        &root,
        &LayoutInput::new(VIEWPORT, 1.0, &theme),
        &mut FixedAdvanceMeasure::new(0.5),
        &runtime,
    )
    .expect("layout");
    let list = paint(&root, &tree, &runtime, &PaintInput::new(&theme, 1.0)).expect("paint");
    let dump = dump_display_list(&list);
    assert!(dump.contains(&mask(6)), "{dump}");
    assert_hidden(&dump, "paint");
}

#[test]
fn caret_selection_and_clicks_follow_the_masks() {
    let mut h = login(SECRET);
    for n in 0..=6 {
        for nudge in [-0.4, 0.4] {
            let p = point(&h, n as f32 + nudge);
            h.click_at(p);
            assert_eq!(edit(&h).caret(), at(n), "nhấp ở {n}{nudge:+}");
        }
        let caret: Rect = h.host().ime_area().expect("ô focus có vùng con trỏ");
        assert_eq!(caret.origin.x, point(&h, n as f32).x);
    }
    // Kéo từ 1 tới 4: ba ký tự che được tô.
    h.send(button(ButtonState::Pressed, point(&h, 1.0)));
    h.hover(point(&h, 4.0));
    h.send(button(ButtonState::Released, point(&h, 4.0)));
    assert_eq!(edit(&h).selection(), at(1)..at(4));
    let dump = dump_display_list(presented(&h));
    assert!(dump.contains("21.00x17.50"), "{dump}");
    // Mũi tên đi từng grapheme.
    h.press("Home").press("ArrowRight").press("ArrowRight");
    assert_eq!(edit(&h).caret(), at(2));
}

#[test]
fn a_click_before_the_next_frame_still_lands_on_the_painted_mask() {
    let mut h = login(SECRET);
    h.press("Home");
    let p = point(&h, 3.0);
    h.hover(p);
    h.send_before_redraw(PlatformEvent::TextInput("a".to_owned()));
    h.send(button(ButtonState::Pressed, p));
    assert_eq!(edit(&h).caret(), 1 + at(3));
}

#[test]
fn copy_and_cut_do_nothing_and_paste_works() {
    let mut h = login(SECRET);
    h.put_clipboard("cũ");
    h.press("Ctrl+A").press("Ctrl+C");
    assert_eq!(h.host().clipboard(), Some("cũ"));
    h.press("Ctrl+X").press("Shift+Delete");
    assert_eq!(h.host().clipboard(), Some("cũ"));
    assert_eq!((h.app().secret.as_str(), h.app().changes), (SECRET, 0));
    h.press("Ctrl+V");
    assert_eq!(h.app().secret, "cũ");
}

#[test]
fn word_moves_word_deletes_and_double_clicks_do_not_show_where_words_end() {
    let mut h = login("mot hai ba");
    h.press("Ctrl+ArrowLeft");
    assert_eq!(edit(&h).caret(), 0);
    h.press("Ctrl+ArrowRight");
    assert_eq!(edit(&h).caret(), 10);
    let p = point(&h, 5.0);
    h.click_at(p).click_at(p);
    assert_eq!(edit(&h).selection(), 5..5);
    h.press("Ctrl+Backspace");
    assert_eq!(h.app().secret, "ai ba");
    h.press("Ctrl+Delete");
    assert_eq!(h.app().secret, "");
}

#[test]
fn a_preedit_is_masked_and_commits_the_real_text() {
    let mut h = login("ab");
    h.press("ArrowLeft");
    h.ime_preedit("Zé", Some((1, 1)));
    let dump = dump_display_list(presented(&h));
    assert!(dump.contains(&format!("\"{}\"", mask(4))), "{dump}");
    assert_hidden(&dump, "dump");
    assert_hidden(&format!("{:?}", edit(&h)), "TextEditState");
    let caret = h.host().ime_area().expect("vùng con trỏ");
    assert_eq!(
        caret.origin.x,
        point(&h, 2.0).x,
        "con trỏ của IME ở giữa preedit"
    );
    h.ime_preedit("", None);
    h.type_text("Zé");
    assert_eq!(h.app().secret, "aZéb");
}

/// Cửa sổ ứng viên của IME hiện chữ thật, nên IME tắt khi ô che có focus và bật lại khi rời ô.
#[test]
fn the_ime_is_off_while_a_masked_field_has_the_focus() {
    let mut h = login("");
    assert_eq!(h.host().ime_allowed_calls(), [false]);
    h.type_text("a").type_text("b");
    assert_eq!(h.host().ime_allowed_calls(), [false], "chỉ gọi khi đổi");
    h.key(NamedKey::Tab);
    assert_eq!(h.host().ime_allowed_calls(), [false, true]);
    // Rời một ô thường đang soạn sang ô che: phiên cũ bị ngắt và IME không được bật lại.
    h.ime_preedit("x", None);
    h.press("Shift+Tab");
    h.type_text("c");
    assert_eq!(h.focused(), Some(id("secret")));
    assert_eq!(h.app().plain, "x");
    assert_eq!(h.host().ime_allowed_calls().last(), Some(&false));
    // Hiện chữ khi vẫn focus: IME bật lại.
    h.post([Msg::Reveal(true)]);
    assert_eq!(h.host().ime_allowed_calls().last(), Some(&true));
}

/// Host vẫn gửi preedit vào ô che rồi người dùng rời ô: lần tắt để bỏ phiên soạn không bị lần bật lại đè trong cùng sự kiện.
#[test]
fn leaving_a_masked_field_mid_composition_still_ends_the_session() {
    let mut h = login("");
    h.ime_preedit("x", None);
    h.send_before_redraw(PlatformEvent::key(
        macon_ui::engine::input::Key::Named(NamedKey::Tab),
        ButtonState::Pressed,
        false,
        Default::default(),
    ));
    assert_eq!(h.focused(), Some(id("plain")));
    assert_eq!(h.host().ime_allowed_calls().last(), Some(&false));
    h.render();
    assert_eq!(h.host().ime_allowed_calls().last(), Some(&true));
}

#[test]
fn a_masked_field_keeps_no_undo_history() {
    let mut h = login("");
    h.type_text("bí mật");
    h.press("Ctrl+A").key(NamedKey::Backspace);
    h.press("Ctrl+Z");
    assert_eq!(h.app().secret, "");

    // Chữ gõ lúc còn hiện không hoàn tác được sau khi che, và ngược lại.
    let mut s = TextEditState::new("");
    s.apply(EditCommand::Insert("a".to_owned()));
    let mut s = s.with_masked(true);
    assert!(s.is_masked());
    assert!(!s.apply(EditCommand::Undo).text_changed);
    s.apply(EditCommand::Insert("b".to_owned()));
    let mut s = s.with_masked(false);
    assert!(!s.apply(EditCommand::Undo).text_changed);
    s.apply(EditCommand::Insert("c".to_owned()));
    assert!(s.apply(EditCommand::Undo).text_changed);
    assert_eq!(s.text(), "ab");
}

#[test]
fn revealing_keeps_the_caret_and_shows_the_text() {
    let mut h = login(SECRET);
    h.press("Home").press("ArrowRight").press("ArrowRight");
    h.post([Msg::Reveal(true)]);
    assert_eq!(edit(&h).caret(), at(2));
    let dump = dump_display_list(presented(&h));
    assert!(dump.contains("Zé") && !dump.contains('•'), "{dump}");
    h.post([Msg::Reveal(false)]);
    assert_hidden(&dump_display_list(presented(&h)), "dump sau khi che lại");
}

#[test]
fn the_display_of_a_masked_state_is_masked() {
    let mut s = TextEditState::new(SECRET).with_masked(true);
    s.apply(EditCommand::SetPreedit(Preedit::new("e\u{301}x", None)));
    let (shown, range) = s.display();
    assert_eq!(shown, mask(8));
    assert_eq!(range, Some(6 * "•".len()..8 * "•".len()));
}

/// Ô đang focus chuyển sang che giữa lúc soạn: chữ dở được chốt vào ô như khi mất focus, và phiên của IME kết thúc.
#[test]
fn masking_the_focused_field_mid_composition_commits_the_preedit() {
    let mut h = login("ab");
    h.post([Msg::Reveal(true)]);
    h.ime_preedit("xyz", None);
    assert_eq!((h.app().secret.as_str(), h.app().changes), ("ab", 0));
    h.post([Msg::Reveal(false)]);
    assert_eq!((h.app().secret.as_str(), h.app().changes), ("abxyz", 1));
    assert_eq!(edit(&h).preedit(), None);
    let dump = dump_display_list(presented(&h));
    assert!(dump.contains(&format!("\"{}\"", mask(5))), "{dump}");
    assert_eq!(h.host().ime_allowed_calls().last(), Some(&false));

    // Phần cuối muộn của phiên đó không vào ô lần nữa, và IME không bật lại.
    h.ime_preedit("", None);
    h.send(PlatformEvent::TextInput("xyz".to_owned()));
    h.render();
    assert_eq!((h.app().secret.as_str(), h.app().changes), ("abxyz", 1));
    assert_eq!(h.host().ime_allowed_calls().last(), Some(&false));
}

/// Ô che bị gỡ khi đang soạn: chữ dở chờ trong runtime cũng không được in.
#[test]
fn the_debug_of_a_runtime_holding_an_interrupted_preedit_does_not_show_it() {
    let mut h = login("");
    h.ime_preedit(SECRET, None);
    let mut runtime = h.ui_app().runtime().clone();
    let empty: Element<Msg> = Element::column(vec![]);
    runtime.reconcile(&empty).expect("reconcile");
    assert_hidden(&format!("{runtime:?}"), "UiRuntime");
}

#[test]
fn the_ime_stays_off_when_the_window_loses_and_regains_the_focus() {
    let mut h = login("");
    h.send(PlatformEvent::FocusChanged(false));
    h.send(PlatformEvent::FocusChanged(true));
    assert_eq!(h.focused(), Some(id("secret")));
    assert_eq!(h.host().ime_allowed_calls(), [false]);
}

#[test]
fn the_ime_comes_back_when_the_masked_field_is_removed() {
    let mut h = login("");
    h.post([Msg::Remove]);
    assert_eq!(h.focused(), None);
    assert_eq!(h.host().ime_allowed_calls(), [false, true]);
}

#[test]
fn the_ime_comes_back_when_the_masked_field_is_disabled() {
    let mut h = login("");
    h.post([Msg::Disable]);
    assert_eq!(h.focused(), None);
    assert_eq!(h.host().ime_allowed_calls(), [false, true]);
}
