//! Phiên soạn của IME bị ngắt giữa chừng (ui#66): đang có preedit ở một ô thì người dùng nhấp chỗ khác, focus đổi hay ô bị
//! gỡ. Chữ dở được chốt vào **ô đang soạn** đúng một lần, không sang ô mới, và phiên của hệ điều hành bị kết thúc.
//!
//! Sự kiện IME ở đây là **giả lập** theo thứ tự winit phát trên Windows; chưa kiểm bằng IME thật (`changes/U8b.md`).

use macon_ui::app::UiCx;
use macon_ui::components::Element;
use macon_ui::engine::geometry::{Point, Size};
use macon_ui::engine::input::{ButtonState, Key, Modifiers, NamedKey, PointerButton};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::WidgetId;
use macon_ui::layouts::Length;
use macon_ui::runtime::{EventFlow, KeyPress, Ui};
use macon_ui::testing::Harness;
use macon_ui::widgets::modal::Modal;
use macon_ui::widgets::text_area::TextArea;
use macon_ui::widgets::text_input::TextInput;

const VIEWPORT: Size = Size {
    width: 320.0,
    height: 400.0,
};
/// Bề rộng một ký tự của bản đo giả (chữ body 14, 0,5 em).
const ADV: f32 = 7.0;
const PAD: f32 = 8.0;

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    A(String),
    B(String),
    Ok,
    Open,
    RemoveA,
    DisableA,
    /// Code app đặt lại giá trị ô `a` rồi chuyển focus sang `b` trong cùng lời gọi.
    ResetAndLeave,
}

/// Hai ô `a`, `b` (một dòng hay nhiều dòng) và một nút.
#[derive(Default)]
struct Two {
    area: bool,
    a: String,
    b: String,
    /// Mọi thông điệp theo thứ tự.
    log: Vec<Msg>,
    max_len: Option<usize>,
    no_a: bool,
    a_disabled: bool,
    modal: bool,
}

impl Ui for Two {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        self.log.push(msg.clone());
        match msg {
            Msg::A(s) => self.a = s,
            Msg::B(s) => self.b = s,
            Msg::Ok => {}
            Msg::Open => self.modal = true,
            Msg::RemoveA => self.no_a = true,
            Msg::DisableA => self.a_disabled = true,
            Msg::ResetAndLeave => self.a.clear(),
        }
    }

    fn on_message(&mut self, msg: Msg, cx: &mut UiCx<'_>) {
        let leave = msg == Msg::ResetAndLeave;
        self.update(msg);
        if leave {
            assert!(cx.focus(&id("b")));
        }
    }

    fn on_key(&mut self, key: &KeyPress, cx: &mut UiCx<'_>) -> EventFlow {
        if key.key != Key::Named(NamedKey::F2) {
            return EventFlow::Continue;
        }
        self.a.clear();
        assert!(cx.focus(&id("b")));
        EventFlow::Handled
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
        if matches!(event, PlatformEvent::ModifiersChanged(_)) {
            self.a.clear();
            assert!(cx.focus(&id("b")));
        }
        EventFlow::Continue
    }

    fn view(&self) -> Element<Msg> {
        let field = |value: &str, on: fn(String) -> Msg| {
            if self.area {
                Element::text_area(TextArea::new(value, on).rows(2, 2))
            } else {
                let mut input = TextInput::new(value, on);
                if let Some(n) = self.max_len {
                    input = input.max_len(n);
                }
                Element::text_input(input)
            }
            .width(Length::Fixed(200.0))
        };
        let mut rows = Vec::new();
        if !self.no_a {
            rows.push(
                field(&self.a, Msg::A)
                    .with_key("a")
                    .disabled(self.a_disabled),
            );
        }
        rows.push(field(&self.b, Msg::B).with_key("b"));
        rows.push(Element::button("OK", Msg::Ok).with_key("ok"));
        let mut layers = vec![Element::column(rows).with_key("main")];
        if self.modal {
            let body = Element::column(vec![Element::button("Đóng", Msg::Ok).with_key("close")])
                .with_key("body");
            layers.push(Element::modal(Modal::new(body)).with_key("dialog"));
        }
        Element::stack(layers)
    }
}

fn id(key: &str) -> WidgetId {
    WidgetId::from_keys(["main", key])
}

/// Ô `a` đang focus với giá trị `value`, con trỏ ở cuối, IME đang soạn `preedit`.
fn composing(area: bool, value: &str, preedit: &str) -> Harness<Two> {
    start(
        Two {
            area,
            a: value.to_owned(),
            ..Two::default()
        },
        preedit,
    )
}

fn start(app: Two, preedit: &str) -> Harness<Two> {
    let mut h = Harness::new(app, VIEWPORT);
    h.key(NamedKey::Tab);
    assert_eq!(h.focused(), Some(id("a")));
    h.send(PlatformEvent::ImeEnabled);
    h.ime_preedit(preedit, Some((preedit.len(), preedit.len())));
    assert!(h.app().log.is_empty());
    h
}

/// Điều Windows có thể gửi khi phiên soạn bị kết thúc từ phía ứng dụng.
fn late_end(h: &mut Harness<Two>, text: &str) {
    h.ime_preedit("", None);
    h.type_text(text);
    h.send(PlatformEvent::ImeDisabled);
}

/// Một phiên soạn mới, trọn vẹn.
fn compose(h: &mut Harness<Two>, preedit: &str, text: &str) {
    h.send(PlatformEvent::ImeEnabled);
    h.ime_preedit(preedit, None);
    h.ime_preedit("", None);
    h.type_text(text);
    h.send(PlatformEvent::ImeDisabled);
}

fn a(s: &str) -> Msg {
    Msg::A(s.to_owned())
}

fn b(s: &str) -> Msg {
    Msg::B(s.to_owned())
}

fn press_at(h: &mut Harness<Two>, p: Point) {
    h.send_before_redraw(PlatformEvent::PointerMoved { position: p });
    h.send_before_redraw(PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state: ButtonState::Pressed,
        position: p,
    });
}

/// Điểm cách đầu chữ của dòng đầu ô `a` đúng `chars` ký tự.
fn at_char(h: &Harness<Two>, chars: f32) -> Point {
    let r = h.rect_of(&id("a")).expect("ô a");
    Point::new(r.origin.x + PAD + chars * ADV, r.origin.y + 14.0)
}

/// `(chuỗi, con trỏ, điểm neo, có preedit)` của ô `a`.
fn state(h: &Harness<Two>) -> (String, usize, usize, bool) {
    let s = h.ui_app().runtime().state(&id("a")).expect("ô a");
    let e = s.edit.as_ref().expect("state soạn thảo");
    let sel = e.selection();
    let anchor = if sel.start == e.caret() {
        sel.end
    } else {
        sel.start
    };
    (
        e.text().to_owned(),
        e.caret(),
        anchor,
        e.preedit().is_some(),
    )
}

#[test]
fn clicking_another_field_commits_the_composition_to_the_old_one_once() {
    for area in [false, true] {
        let mut h = composing(area, "xin ", "viê");
        h.click(&id("b"));
        assert_eq!(h.focused(), Some(id("b")), "area {area}");
        assert_eq!(h.app().log, [a("xin viê")], "area {area}");
        late_end(&mut h, "viê");
        assert_eq!(
            h.app().log,
            [a("xin viê")],
            "area {area}: không chốt lần hai"
        );
        assert_eq!(h.app().b, "", "area {area}: chữ dở không sang ô mới");
        compose(&mut h, "na", "nam");
        assert_eq!(h.app().log, [a("xin viê"), b("nam")], "area {area}");
    }
}

#[test]
fn a_late_preedit_of_the_interrupted_session_does_not_show_in_the_new_field() {
    let mut h = composing(false, "", "viê");
    h.click(&id("b"));
    h.ime_preedit("viê", None);
    let edit = h.ui_app().runtime().state(&id("b")).unwrap().edit.clone();
    assert!(edit.unwrap().preedit().is_none());
    h.type_text("viê");
    assert_eq!(h.app().log, [a("viê")]);
}

#[test]
fn a_silent_host_does_not_make_the_new_field_lose_typed_text() {
    let mut h = composing(false, "", "viê");
    h.click(&id("b"));
    // Host không phát gì khi phiên bị ngắt: chữ của phím kế, rồi chữ độc lập, vẫn vào ô mới.
    h.press("n").type_text("n").type_text("am");
    assert_eq!(h.app().b, "nam");
    assert_eq!(h.app().a, "viê");
}

#[test]
fn the_host_session_is_ended_now_and_reopened_at_the_next_event() {
    let mut h = composing(false, "", "viê");
    assert!(h.host().ime_allowed_calls().is_empty());
    let r = h.rect_of(&id("b")).unwrap();
    press_at(&mut h, Point::new(r.origin.x + 20.0, r.origin.y + 10.0));
    assert_eq!(
        h.host().ime_allowed_calls(),
        [false],
        "cùng sự kiện: chỉ tắt"
    );
    h.render();
    assert_eq!(h.host().ime_allowed_calls(), [false, true]);
    h.key(NamedKey::Tab);
    assert_eq!(
        h.host().ime_allowed_calls(),
        [false, true],
        "không soạn: không đụng IME"
    );
}

#[test]
fn clicking_a_button_commits_before_the_button_message() {
    for area in [false, true] {
        let mut h = composing(area, "", "viê");
        h.click(&id("ok"));
        assert_eq!(h.app().log, [a("viê"), Msg::Ok], "area {area}");
        late_end(&mut h, "viê");
        assert_eq!(h.app().log, [a("viê"), Msg::Ok], "area {area}");
    }
}

#[test]
fn opening_a_modal_commits_the_composition() {
    let mut h = composing(false, "x", "viê");
    h.post([Msg::Open]);
    assert_ne!(h.focused(), Some(id("a")));
    late_end(&mut h, "viê");
    assert_eq!(h.app().log, [Msg::Open, a("xviê")]);
}

#[test]
fn a_removed_or_disabled_field_ends_the_session_without_a_commit() {
    for msg in [Msg::RemoveA, Msg::DisableA] {
        let mut h = composing(false, "x", "viê");
        h.post([msg.clone()]);
        assert_eq!(
            h.host().ime_allowed_calls().first(),
            Some(&false),
            "{msg:?}"
        );
        h.click(&id("b"));
        late_end(&mut h, "viê");
        assert_eq!(
            h.app().log,
            std::slice::from_ref(&msg),
            "{msg:?}: ô không còn nhận chữ"
        );
        assert_eq!(h.host().ime_allowed_calls(), [false, true], "{msg:?}");
    }
}

#[test]
fn max_len_still_limits_the_committed_composition() {
    let app = Two {
        a: "abc".to_owned(),
        max_len: Some(4),
        ..Two::default()
    };
    let mut h = start(app, "xyz");
    h.click(&id("b"));
    assert_eq!(h.app().a, "abcx");
}

#[test]
fn drag_selecting_while_composing_commits_first() {
    for area in [false, true] {
        let mut h = composing(area, "abcd", "z");
        h.ime_preedit("", None);
        let p = at_char(&h, 0.0);
        press_at(&mut h, p);
        // Nút còn giữ, IME bắt đầu soạn, rồi chuột rê.
        h.ime_preedit("viê", None);
        h.send_before_redraw(PlatformEvent::PointerMoved {
            position: at_char(&h, 0.0),
        });
        assert_eq!(h.app().log, [a("viêabcd")], "area {area}");
        assert_eq!(h.host().ime_allowed_calls(), [false], "area {area}");
    }
}

#[test]
fn clicking_inside_the_composing_field_commits_then_places_the_caret() {
    for area in [false, true] {
        // Chữ đang thấy: "abviêcd", gạch chân ở ký tự 2..5.
        for (chars, caret) in [(0.0, 0), (1.0, 1), (2.0, 2), (5.0, 6), (6.0, 7), (25.0, 8)] {
            let mut h = composing(area, "abcd", "z");
            h.ime_preedit("", None);
            h.key(NamedKey::ArrowLeft).key(NamedKey::ArrowLeft);
            h.ime_preedit("viê", None);
            let p = at_char(&h, chars);
            press_at(&mut h, p);
            let what = format!("area {area}, ký tự {chars}");
            assert_eq!(h.app().log, [a("abviêcd")], "{what}");
            assert_eq!(
                state(&h),
                ("abviêcd".to_owned(), caret, caret, false),
                "{what}"
            );
            // Tay rung 1 dp trước khi vẽ lại: không chọn chữ nào.
            h.send_before_redraw(PlatformEvent::PointerMoved {
                position: Point::new(p.x + 1.0, p.y),
            });
            assert_eq!(state(&h).1, state(&h).2, "{what}: rê 1 dp không chọn");
            late_end(&mut h, "viê");
            assert_eq!(h.app().log, [a("abviêcd")], "{what}: không chốt lần hai");
            assert_eq!(h.host().ime_allowed_calls(), [false, true], "{what}");
        }
    }
}

/// Ba đường code app: `on_message`, `on_key`, `on_platform_event`.
fn reset_and_leave(h: &mut Harness<Two>, path: usize) {
    match path {
        0 => h.post([Msg::ResetAndLeave]),
        1 => h.key(NamedKey::F2),
        _ => h.send(PlatformEvent::ModifiersChanged(Modifiers::default())),
    };
}

#[test]
fn a_value_the_app_just_set_is_not_overwritten_when_it_also_moves_focus() {
    for area in [false, true] {
        for path in 0..3 {
            let what = format!("area {area}, đường {path}");
            let mut h = composing(area, "xin ", "viê");
            reset_and_leave(&mut h, path);
            assert_eq!(h.focused(), Some(id("b")), "{what}");
            // Chữ dở chèn vào giá trị MỚI của app, không khôi phục "xin ".
            assert_eq!(h.app().a, "viê", "{what}");
            let commits = |h: &Harness<Two>| {
                let log = &h.app().log;
                log.iter()
                    .filter(|m| matches!(m, Msg::A(_) | Msg::B(_)))
                    .cloned()
                    .collect::<Vec<_>>()
            };
            assert_eq!(commits(&h), [a("viê")], "{what}");
            assert_eq!(h.host().ime_allowed_calls(), [false, true], "{what}");
            late_end(&mut h, "viê");
            assert_eq!(commits(&h), [a("viê")], "{what}: không chốt lần hai");
            assert_eq!(h.app().b, "", "{what}");
        }
    }
}

#[test]
fn a_value_set_through_app_mut_survives_leaving_the_field_before_the_rebuild() {
    let mut h = composing(false, "xin ", "viê");
    h.app_mut().a.clear();
    let r = h.rect_of(&id("b")).expect("ô b");
    // Nhấn tới trước mọi khung: `view` chưa được dựng lại với giá trị mới.
    press_at(&mut h, Point::new(r.origin.x + 20.0, r.origin.y + 10.0));
    assert_eq!(h.focused(), Some(id("b")));
    h.render();
    assert_eq!(h.app().log, [a("viê")]);
}
