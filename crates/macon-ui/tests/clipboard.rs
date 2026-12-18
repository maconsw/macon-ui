//! U-CLIPBOARD (P2-b1): chép, cắt, dán trong `TextInput` và `TextArea` qua `UiApp` thật, clipboard của app qua `UiCx`,
//! hai phương thức mặc định của `UiHost`, clipboard trong bộ nhớ và cổng cử chỉ của `FakeHost`, `Harness` giao câu trả
//! lời. Bốn luật của `changes/U-CLIPBOARD.md`: L1 cắt chỉ xoá khi ghi được nhận, L2 dán qua bộ lọc và giới hạn của chữ
//! gõ, L3 ô mất focus hay bị vô hiệu trước câu trả lời không nhận gì, L4 không in nội dung. Thuần CPU, trừ test cuối chạy
//! trên vòng `headless` thật của engine (cần font hệ thống; thiếu thì in `SKIPPED`, trừ khi đặt `MACON_REQUIRE_GPU`).
//!
//! IME ở đây là sự kiện giả lập; chưa thử trên cửa sổ thật, chưa thử clipboard của hệ điều hành.

use std::time::Duration;

use macon_ui::app::{UiApp, UiCx, UiHost};
use macon_ui::components::Element;
use macon_ui::engine::Error;
use macon_ui::engine::clipboard::{ClipboardError, MAX_CLIPBOARD_TEXT_BYTES};
use macon_ui::engine::display_list::DisplayList;
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::input::{ButtonState, CursorIcon, Key, Modifiers, NamedKey, PointerButton};
use macon_ui::engine::platform::{PlatformEvent, RedrawMode};
use macon_ui::engine::scheduler::{Proxy, TimerId};
use macon_ui::engine::text::TextStyle;
use macon_ui::id::WidgetId;
use macon_ui::layouts::Length;
use macon_ui::runtime::{EventFlow, KeyPress, Ui};
use macon_ui::testing::{FakeClipboardWrite, FakeHost, Harness, run_scripted_app};
use macon_ui::widgets::text_area::TextArea;
use macon_ui::widgets::text_input::TextInput;

const VIEWPORT: Size = Size {
    width: 400.0,
    height: 400.0,
};

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    A(String),
    B(String),
    Doc(String),
    Blur,
    DisableA,
    CopyFromApp(String),
    AskClipboard,
}

#[derive(Default)]
struct Form {
    a: String,
    b: String,
    doc: String,
    a_max: Option<usize>,
    doc_max: Option<usize>,
    a_disabled: bool,
    /// Focus ô `a` ở `Resized` đầu (test headless: không biết toạ độ trước).
    focus_a_on_start: bool,
    /// `on_key` xin đọc clipboard ở mọi lần nhấn rồi trả `Continue`.
    ask_on_key: bool,
    /// `on_change` của các ô, theo thứ tự.
    changes: Vec<Msg>,
    /// Mọi `ClipboardText` tới `on_platform_event`.
    answers: Vec<Result<String, ClipboardError>>,
    /// Kết quả của `UiCx::set_clipboard_text` ở `Msg::CopyFromApp` gần nhất.
    app_write: Option<Result<(), ClipboardError>>,
}

impl Form {
    fn with_a(a: &str) -> Self {
        Self {
            a: a.to_owned(),
            ..Self::default()
        }
    }
}

impl Ui for Form {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match &msg {
            Msg::A(s) => self.a = s.clone(),
            Msg::B(s) => self.b = s.clone(),
            Msg::Doc(s) => self.doc = s.clone(),
            Msg::DisableA => self.a_disabled = true,
            Msg::Blur | Msg::CopyFromApp(_) | Msg::AskClipboard => {}
        }
        if matches!(msg, Msg::A(_) | Msg::B(_) | Msg::Doc(_)) {
            self.changes.push(msg);
        }
    }

    fn on_message(&mut self, msg: Msg, cx: &mut UiCx<'_>) {
        match msg {
            Msg::Blur => cx.blur(),
            Msg::CopyFromApp(text) => self.app_write = Some(cx.set_clipboard_text(text)),
            Msg::AskClipboard => cx.request_clipboard_text(),
            other => self.update(other),
        }
    }

    fn on_key(&mut self, _key: &KeyPress, cx: &mut UiCx<'_>) -> EventFlow {
        if self.ask_on_key {
            cx.request_clipboard_text();
        }
        EventFlow::Continue
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
        match event {
            PlatformEvent::ClipboardText(answer) => self.answers.push(answer.clone()),
            PlatformEvent::Resized { .. } if self.focus_a_on_start => {
                cx.focus(&a());
            }
            _ => {}
        }
        EventFlow::Continue
    }

    fn view(&self) -> Element<Msg> {
        let mut a = TextInput::new(self.a.clone(), Msg::A);
        if let Some(n) = self.a_max {
            a = a.max_len(n);
        }
        let mut doc = TextArea::new(self.doc.clone(), Msg::Doc);
        if let Some(n) = self.doc_max {
            doc = doc.max_bytes(n);
        }
        Element::stack(vec![
            Element::column(vec![
                Element::text_input(a)
                    .with_key("a")
                    .disabled(self.a_disabled),
                Element::text_input(TextInput::new(self.b.clone(), Msg::B)).with_key("b"),
                Element::text_area(doc)
                    .with_key("doc")
                    .width(Length::Fixed(200.0)),
                Element::button("Hỏi", Msg::AskClipboard).with_key("ask"),
                Element::button("Chép", Msg::CopyFromApp("từ app".to_owned())).with_key("copy"),
            ])
            .with_key("main"),
        ])
    }
}

fn a() -> WidgetId {
    WidgetId::from_keys(["main", "a"])
}

fn b() -> WidgetId {
    WidgetId::from_keys(["main", "b"])
}

fn doc() -> WidgetId {
    WidgetId::from_keys(["main", "doc"])
}

fn ask() -> WidgetId {
    WidgetId::from_keys(["main", "ask"])
}

fn copy_button() -> WidgetId {
    WidgetId::from_keys(["main", "copy"])
}

/// Tab tới khi `id` có focus (thứ tự: a, b, doc, ask, copy).
fn focus(h: &mut Harness<Form>, id: &WidgetId) {
    for _ in 0..8 {
        if h.focused().as_ref() == Some(id) {
            return;
        }
        h.key(NamedKey::Tab);
    }
    panic!("không focus được {id}");
}

fn harness(form: Form, id: &WidgetId) -> Harness<Form> {
    let mut h = Harness::new(form, VIEWPORT);
    focus(&mut h, id);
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

fn key_events(key: Key, m: Modifiers) -> [PlatformEvent; 2] {
    [ButtonState::Pressed, ButtonState::Released]
        .map(|state| PlatformEvent::key(key.clone(), state, false, m))
}

/// Nhấn rồi nhả `key` kèm phím bổ trợ (bảng tên của `Harness::press` không có `Insert`).
fn chord(h: &mut Harness<Form>, key: Key, ctrl: bool, shift: bool) {
    for event in key_events(key, mods(ctrl, shift)) {
        h.send(event);
    }
}

fn ctrl_insert(h: &mut Harness<Form>) {
    chord(h, Key::Named(NamedKey::Insert), true, false);
}

fn shift_insert(h: &mut Harness<Form>) {
    chord(h, Key::Named(NamedKey::Insert), false, true);
}

/// Shift+← `n` lần: chọn `n` grapheme cuối (con trỏ ở cuối).
fn select_last(h: &mut Harness<Form>, n: usize) {
    for _ in 0..n {
        h.press("Shift+ArrowLeft");
    }
}

fn clipboard(h: &Harness<Form>) -> Option<&str> {
    h.host().clipboard()
}

// ---------------------------------------------------------------------------------------------
// Chép, cắt, dán
// ---------------------------------------------------------------------------------------------

#[test]
fn ctrl_c_and_ctrl_insert_copy_the_selection_and_keep_the_text() {
    let mut h = harness(Form::with_a("xin chào"), &a());
    select_last(&mut h, 4);
    h.press("Ctrl+C");
    assert_eq!(clipboard(&h), Some("chào"));
    h.put_clipboard("khác");
    ctrl_insert(&mut h);
    assert_eq!(clipboard(&h), Some("chào"));
    assert_eq!(h.app().a, "xin chào");
    assert!(h.app().changes.is_empty(), "chép không phát on_change");
}

#[test]
fn copy_and_cut_without_a_selection_leave_the_clipboard_alone() {
    let mut h = harness(Form::with_a("abc"), &a());
    h.put_clipboard("cũ");
    h.press("Ctrl+C");
    h.press("Ctrl+X");
    chord(&mut h, Key::Named(NamedKey::Delete), false, true);
    assert_eq!(clipboard(&h), Some("cũ"));
    assert_eq!(h.app().a, "abc");
    assert!(h.app().changes.is_empty());
    // Đối chứng: có vùng chọn thì chép được.
    h.press("Ctrl+A");
    h.press("Ctrl+C");
    assert_eq!(clipboard(&h), Some("abc"));
}

#[test]
fn ctrl_x_and_shift_delete_cut_the_selection_and_send_on_change() {
    let mut h = harness(Form::with_a("abcdef"), &a());
    select_last(&mut h, 2);
    h.press("Ctrl+X");
    assert_eq!(clipboard(&h), Some("ef"));
    assert_eq!(h.app().a, "abcd");
    select_last(&mut h, 2);
    chord(&mut h, Key::Named(NamedKey::Delete), false, true);
    assert_eq!(clipboard(&h), Some("cd"));
    assert_eq!(h.app().a, "ab");
    assert_eq!(
        h.app().changes,
        [Msg::A("abcd".to_owned()), Msg::A("ab".to_owned())]
    );
}

/// L1: host từ chối ghi thì cắt không xoá gì; host nhận lại thì cắt được.
#[test]
fn a_cut_whose_write_is_refused_deletes_nothing() {
    let mut h = harness(Form::with_a("abc"), &a());
    h.set_clipboard_available(false);
    h.press("Ctrl+A");
    h.press("Ctrl+X");
    chord(&mut h, Key::Named(NamedKey::Delete), false, true);
    assert_eq!(h.app().a, "abc");
    assert!(h.app().changes.is_empty());
    assert_eq!(clipboard(&h), None);
    // Vùng chọn còn nguyên: bật lại clipboard rồi cắt.
    h.set_clipboard_available(true);
    h.press("Ctrl+X");
    assert_eq!(h.app().a, "");
    assert_eq!(clipboard(&h), Some("abc"));
}

#[test]
fn ctrl_v_and_shift_insert_paste_at_the_caret_and_replace_the_selection() {
    let mut h = harness(Form::with_a("ab"), &a());
    h.put_clipboard("XY");
    h.press("Ctrl+V");
    assert_eq!(h.app().a, "abXY");
    h.press("Ctrl+A");
    shift_insert(&mut h);
    assert_eq!(h.app().a, "XY");
    assert_eq!(
        h.app().changes,
        [Msg::A("abXY".to_owned()), Msg::A("XY".to_owned())]
    );
    // Câu trả lời của ô là của UI: không tới `on_platform_event`.
    assert!(h.app().answers.is_empty(), "{:?}", h.app().answers);
}

/// L2: dán và gõ cùng một chuỗi cho cùng kết quả (bộ lọc một dòng, rồi `max_len`).
#[test]
fn pasted_text_goes_through_the_single_line_filter_and_max_len() {
    let raw = "ab\ncd\tef";
    let mut h = harness(
        Form {
            a_max: Some(5),
            ..Form::default()
        },
        &a(),
    );
    h.put_clipboard(raw);
    h.press("Ctrl+V");
    assert_eq!(h.app().a, "abcde");
    assert_eq!(h.app().changes, [Msg::A("abcde".to_owned())]);
    h.press("Ctrl+A");
    h.key(NamedKey::Delete);
    h.type_text(raw);
    assert_eq!(h.app().a, "abcde", "gõ cùng chuỗi");
}

/// L2 ở ô nhiều dòng: ngắt dòng thành `\n`, `max_bytes` cắt ở ranh giới grapheme; chép, cắt cũng giữ `\n`.
#[test]
fn pasting_into_a_text_area_keeps_line_breaks_and_honours_max_bytes() {
    let raw = "ab\r\ncd\u{2028}ef";
    let mut h = harness(
        Form {
            doc_max: Some(6),
            ..Form::default()
        },
        &doc(),
    );
    h.put_clipboard(raw);
    h.press("Ctrl+V");
    assert_eq!(h.app().doc, "ab\ncd\n");
    h.press("Ctrl+A");
    h.press("Ctrl+X");
    assert_eq!(clipboard(&h), Some("ab\ncd\n"));
    assert_eq!(h.app().doc, "");
    h.type_text(raw);
    assert_eq!(h.app().doc, "ab\ncd\n", "gõ cùng chuỗi");
    h.press("Ctrl+A");
    ctrl_insert(&mut h);
    shift_insert(&mut h);
    assert_eq!(h.app().doc, "ab\ncd\n");
}

#[test]
fn a_refused_read_changes_nothing_and_stays_inside_the_ui() {
    let mut h = harness(Form::with_a("ab"), &a());
    // Clipboard rỗng: `NotText`.
    h.press("Ctrl+V");
    // Clipboard tắt: `Unavailable`.
    h.put_clipboard("c");
    h.set_clipboard_available(false);
    h.press("Ctrl+V");
    assert_eq!(h.app().a, "ab");
    assert!(h.app().changes.is_empty());
    assert!(h.app().answers.is_empty(), "{:?}", h.app().answers);
    // Đối chứng.
    h.set_clipboard_available(true);
    h.press("Ctrl+V");
    assert_eq!(h.app().a, "abc");
}

// ---------------------------------------------------------------------------------------------
// L3: câu trả lời tới sau khi ô đã đổi (UiApp + FakeHost trực tiếp, giữ câu trả lời lại)
// ---------------------------------------------------------------------------------------------

/// Một sự kiện qua `FakeHost` như engine, **không** giao câu trả lời clipboard.
fn step(app: &mut UiApp<Form>, host: &mut FakeHost, event: PlatformEvent) {
    host.begin_event(&event);
    app.handle(event.clone(), host);
    host.end_event(&event);
}

fn press_keys(app: &mut UiApp<Form>, host: &mut FakeHost, key: Key, m: Modifiers) {
    for event in key_events(key, m) {
        step(app, host, event);
    }
}

/// `UiApp` với khung đầu, ô `a` có focus (Tab), clipboard là `XY`.
fn started(form: Form) -> (UiApp<Form>, FakeHost) {
    let mut host = FakeHost::new();
    host.put_clipboard("XY");
    let mut app = UiApp::new(form);
    step(
        &mut app,
        &mut host,
        PlatformEvent::Resized {
            size: VIEWPORT,
            scale_factor: 1.0,
        },
    );
    step(&mut app, &mut host, PlatformEvent::RedrawRequested);
    press_keys(
        &mut app,
        &mut host,
        Key::Named(NamedKey::Tab),
        Modifiers::default(),
    );
    step(&mut app, &mut host, PlatformEvent::RedrawRequested);
    assert_eq!(app.runtime().focused(), Some(&a()));
    (app, host)
}

/// Nhấn Ctrl+V (chưa nhả) và lấy câu trả lời mà host giữ lại.
fn ctrl_v_held(app: &mut UiApp<Form>, host: &mut FakeHost) -> Result<String, ClipboardError> {
    let [pressed, _] = key_events(Key::Character("v".into()), mods(true, false));
    step(app, host, pressed);
    host.take_clipboard_answer()
        .expect("ô đã xin đọc trong lần nhấn")
}

#[test]
fn a_field_that_lost_the_focus_before_the_answer_gets_nothing() {
    let (mut app, mut host) = started(Form::with_a("ab"));
    let answer = ctrl_v_held(&mut app, &mut host);
    assert_eq!(answer, Ok("XY".to_owned()));
    app.post([Msg::Blur], &mut host);
    step(&mut app, &mut host, PlatformEvent::ClipboardText(answer));
    assert_eq!(app.app().a, "ab");
    assert!(app.app().changes.is_empty());
    // Đối chứng: không đổi gì giữa chừng thì ô nhận.
    let (mut app, mut host) = started(Form::with_a("ab"));
    let answer = ctrl_v_held(&mut app, &mut host);
    step(&mut app, &mut host, PlatformEvent::ClipboardText(answer));
    assert_eq!(app.app().a, "abXY");
}

#[test]
fn a_field_disabled_before_the_answer_gets_nothing() {
    let (mut app, mut host) = started(Form::with_a("ab"));
    let answer = ctrl_v_held(&mut app, &mut host);
    assert_eq!(answer, Ok("XY".to_owned()));
    app.post([Msg::DisableA], &mut host);
    step(&mut app, &mut host, PlatformEvent::RedrawRequested);
    step(&mut app, &mut host, PlatformEvent::ClipboardText(answer));
    assert_eq!(app.app().a, "ab");
    assert!(app.app().changes.is_empty());
}

/// Host không trả lời (sự kiện input kế tới trước câu trả lời): ô quên lần xin, câu trả lời muộn đi tới app.
#[test]
fn an_input_event_before_the_answer_ends_the_wait_of_the_field() {
    let (mut app, mut host) = started(Form::with_a("ab"));
    let answer = ctrl_v_held(&mut app, &mut host);
    step(
        &mut app,
        &mut host,
        PlatformEvent::TextInput("z".to_owned()),
    );
    step(
        &mut app,
        &mut host,
        PlatformEvent::ClipboardText(answer.clone()),
    );
    assert_eq!(app.app().a, "abz");
    assert_eq!(app.app().answers, [answer]);
}

// ---------------------------------------------------------------------------------------------
// IME, app, host
// ---------------------------------------------------------------------------------------------

/// Đang soạn bằng IME: ba phím clipboard không làm gì; preedit và vùng chọn còn nguyên tới khi IME chốt.
#[test]
fn ime_composition_survives_the_clipboard_keys() {
    let mut h = harness(Form::with_a("ab"), &a());
    h.put_clipboard("XY");
    h.press("Ctrl+A");
    h.ime_preedit("ng", Some((2, 2)));
    h.press("Ctrl+V");
    shift_insert(&mut h);
    h.press("Ctrl+C");
    h.press("Ctrl+X");
    chord(&mut h, Key::Named(NamedKey::Delete), false, true);
    let edit = h
        .ui_app()
        .runtime()
        .state(&a())
        .and_then(|s| s.edit.clone())
        .expect("ô có state soạn thảo");
    assert_eq!(edit.preedit().map(|p| p.text.as_str()), Some("ng"));
    assert_eq!(edit.selected_text(), "ab");
    assert_eq!(clipboard(&h), Some("XY"));
    assert!(h.app().changes.is_empty());
    h.type_text("ngã");
    assert_eq!(h.app().a, "ngã");
    // Đối chứng: hết preedit thì dán được.
    h.press("Ctrl+V");
    assert_eq!(h.app().a, "ngãXY");
}

#[test]
fn the_answer_reaches_the_app_when_the_app_asked() {
    let mut h = Harness::new(Form::with_a("ab"), VIEWPORT);
    h.put_clipboard("hi");
    // Nút: yêu cầu gửi trong lần nhả nút chính, là cử chỉ.
    h.click(&ask());
    assert_eq!(h.app().answers, [Ok("hi".to_owned())]);
    assert_eq!(h.app().a, "ab");
    // App và ô cùng xin trong một lần nhấn: cả hai nhận cùng câu trả lời.
    focus(&mut h, &a());
    h.app_mut().ask_on_key = true;
    h.press("Ctrl+V");
    assert_eq!(h.app().a, "abhi");
    assert_eq!(h.app().answers, [Ok("hi".to_owned()), Ok("hi".to_owned())]);
}

#[test]
fn the_app_writes_the_clipboard_through_ui_cx() {
    let mut h = Harness::new(Form::default(), VIEWPORT);
    h.click(&copy_button());
    assert_eq!(h.app().app_write, Some(Ok(())));
    assert_eq!(clipboard(&h), Some("từ app"));
    h.set_clipboard_available(false);
    h.click(&copy_button());
    assert_eq!(h.app().app_write, Some(Err(ClipboardError::Unavailable)));
}

/// Host ngoài crate cài `UiHost` mà không biết clipboard: dùng hai thân mặc định.
struct BareHost(FakeHost);

impl UiHost for BareHost {
    fn measure_text(&mut self, text: &str, style: &TextStyle) -> Size {
        self.0.measure_text(text, style)
    }
    fn request_redraw(&mut self) {
        self.0.request_redraw();
    }
    fn request_redraw_after(&mut self, delay: Duration) -> Result<TimerId, Error> {
        self.0.request_redraw_after(delay)
    }
    fn set_timer_after(&mut self, delay: Duration) -> Result<TimerId, Error> {
        self.0.set_timer_after(delay)
    }
    fn cancel_timer(&mut self, id: TimerId) -> bool {
        self.0.cancel_timer(id)
    }
    fn set_redraw_mode(&mut self, mode: RedrawMode) {
        self.0.set_redraw_mode(mode);
    }
    fn draw(&mut self, list: DisplayList) {
        self.0.draw(list);
    }
    fn set_cursor(&mut self, icon: CursorIcon) {
        self.0.set_cursor(icon);
    }
    fn set_ime_cursor_area(&mut self, area: Rect) -> Result<(), Error> {
        self.0.set_ime_cursor_area(area)
    }
    fn proxy(&self) -> Option<Proxy> {
        None
    }
    fn exit(&mut self) {
        self.0.exit();
    }
}

/// Nhấn rồi nhả `key` trên `host` (không qua `Harness`), rồi một khung.
fn chord_on(app: &mut UiApp<Form>, host: &mut dyn UiHost, key: Key, m: Modifiers) {
    for event in key_events(key, m) {
        app.handle(event, &mut *host);
    }
    app.handle(PlatformEvent::RedrawRequested, host);
}

/// Ctrl+A, Ctrl+X rồi Ctrl+V trong ô `a` trên `host`; trả chuỗi của ô sau khi cắt và sau khi dán.
fn cut_then_paste(host: &mut dyn UiHost) -> (String, String) {
    let mut app = UiApp::new(Form::with_a("abc"));
    let resized = PlatformEvent::Resized {
        size: VIEWPORT,
        scale_factor: 1.0,
    };
    app.handle(resized, &mut *host);
    app.handle(PlatformEvent::RedrawRequested, &mut *host);
    let ctrl = mods(true, false);
    chord_on(
        &mut app,
        host,
        Key::Named(NamedKey::Tab),
        Modifiers::default(),
    );
    chord_on(&mut app, host, Key::Character("a".into()), ctrl);
    chord_on(&mut app, host, Key::Character("x".into()), ctrl);
    let after_cut = app.app().a.clone();
    chord_on(&mut app, host, Key::Character("v".into()), ctrl);
    (after_cut, app.app().a.clone())
}

#[test]
fn a_host_without_a_clipboard_refuses_writes_and_never_answers() {
    let mut bare = BareHost(FakeHost::new());
    assert_eq!(
        bare.set_clipboard_text("x".to_owned()),
        Err(ClipboardError::Unavailable)
    );
    bare.request_clipboard_text();
    assert_eq!(
        cut_then_paste(&mut bare),
        ("abc".to_owned(), "abc".to_owned())
    );
    // Đối chứng: `FakeHost` có clipboard nên cắt xoá được (dán thì không: không ai giao câu trả lời ở đây).
    let mut fake = FakeHost::new();
    assert_eq!(cut_then_paste(&mut fake), (String::new(), String::new()));
    assert_eq!(fake.clipboard(), Some("abc"));
}

#[test]
fn fake_host_follows_the_gesture_and_focus_rules_of_the_engine() {
    let key = PlatformEvent::key(
        Key::Named(NamedKey::Insert),
        ButtonState::Pressed,
        false,
        Modifiers::default(),
    );
    let button = PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state: ButtonState::Released,
        position: Point::new(1.0, 1.0),
    };
    let mut host = FakeHost::new();
    // Rỗng: `NotText`.
    host.begin_event(&key);
    host.request_clipboard_text();
    host.end_event(&key);
    assert_eq!(
        host.take_clipboard_answer(),
        Some(Err(ClipboardError::NotText))
    );

    host.put_clipboard("t");
    // Ngoài cử chỉ: `NotAllowed`, kể cả khi chưa từng gọi `begin_event`.
    let mut fresh = FakeHost::new();
    fresh.put_clipboard("t");
    fresh.request_clipboard_text();
    assert_eq!(
        fresh.take_clipboard_answer(),
        Some(Err(ClipboardError::NotAllowed))
    );
    let moved = PlatformEvent::PointerMoved {
        position: Point::new(1.0, 1.0),
    };
    host.begin_event(&moved);
    host.request_clipboard_text();
    host.end_event(&moved);
    assert_eq!(
        host.take_clipboard_answer(),
        Some(Err(ClipboardError::NotAllowed))
    );
    // Phím và nút: được; xin hai lần trong một sự kiện chỉ có một câu trả lời.
    for gesture in [&key, &button] {
        host.begin_event(gesture);
        host.request_clipboard_text();
        host.request_clipboard_text();
        host.end_event(gesture);
        assert_eq!(host.take_clipboard_answer(), Some(Ok("t".to_owned())));
        assert_eq!(host.take_clipboard_answer(), None);
    }
    // Lần nhấn đã xong: cờ cử chỉ không sống qua `end_event`.
    host.request_clipboard_text();
    assert_eq!(
        host.take_clipboard_answer(),
        Some(Err(ClipboardError::NotAllowed))
    );
    // Xin trong lúc xử lý câu trả lời: bị bỏ.
    let answer = PlatformEvent::ClipboardText(Ok("t".to_owned()));
    host.begin_event(&answer);
    host.request_clipboard_text();
    host.end_event(&answer);
    assert_eq!(host.take_clipboard_answer(), None);
    // Cửa sổ không focus: đọc bị từ chối, ghi bị bỏ mà vẫn `Ok`.
    host.begin_event(&PlatformEvent::FocusChanged(false));
    host.begin_event(&key);
    host.request_clipboard_text();
    assert_eq!(host.set_clipboard_text("w".to_owned()), Ok(()));
    host.end_event(&key);
    assert_eq!(
        host.take_clipboard_answer(),
        Some(Err(ClipboardError::NotAllowed))
    );
    assert_eq!(host.clipboard(), Some("t"));
    host.begin_event(&PlatformEvent::FocusChanged(true));
    assert_eq!(host.set_clipboard_text("w".to_owned()), Ok(()));
    assert_eq!(host.clipboard(), Some("w"));
    // Quá giới hạn của engine: `TooLarge`, nội dung cũ giữ nguyên.
    let len = MAX_CLIPBOARD_TEXT_BYTES + 1;
    assert_eq!(
        host.set_clipboard_text("x".repeat(len)),
        Err(ClipboardError::TooLarge { len })
    );
    assert_eq!(host.clipboard(), Some("w"));
    // Tắt: ghi và đọc đều `Unavailable`.
    host.set_clipboard_available(false);
    assert_eq!(
        host.set_clipboard_text("z".to_owned()),
        Err(ClipboardError::Unavailable)
    );
    host.begin_event(&key);
    host.request_clipboard_text();
    host.end_event(&key);
    assert_eq!(
        host.take_clipboard_answer(),
        Some(Err(ClipboardError::Unavailable))
    );
    assert_eq!(host.clipboard(), Some("w"));
    // Hệ điều hành bỏ lệnh ghi mà không báo, hay chuẩn hoá xuống dòng: lời gọi vẫn `Ok`.
    host.set_clipboard_available(true);
    host.set_clipboard_write(FakeClipboardWrite::Ignore);
    assert_eq!(host.set_clipboard_text("mới".to_owned()), Ok(()));
    assert_eq!(host.clipboard(), Some("w"));
    host.set_clipboard_write(FakeClipboardWrite::CrLf);
    assert_eq!(host.set_clipboard_text("a\nb".to_owned()), Ok(()));
    assert_eq!(host.clipboard(), Some("a\r\nb"));
    host.set_clipboard_write(FakeClipboardWrite::Store);
    assert_eq!(host.set_clipboard_text("a\nb".to_owned()), Ok(()));
    assert_eq!(host.clipboard(), Some("a\nb"));
}

/// L4: `Debug` của host giả, `Harness` và `UiApp` không in nội dung clipboard.
#[test]
fn debug_output_never_contains_the_clipboard_text() {
    let secret = "bí-mật-0042";
    let mut h = harness(Form::with_a(secret), &a());
    h.press("Ctrl+A");
    h.press("Ctrl+C");
    assert_eq!(clipboard(&h), Some(secret));
    for shown in [
        format!("{:?}", h.host()),
        format!("{h:?}"),
        format!("{:?}", h.ui_app()),
    ] {
        assert!(!shown.contains(secret), "{shown}");
    }
    assert!(format!("{:?}", h.host()).contains(&secret.len().to_string()));
}

// ---------------------------------------------------------------------------------------------
// Vòng headless thật của engine: `impl UiHost for Context`
// ---------------------------------------------------------------------------------------------

/// Chép từ ô `a`, dán vào ô `b` qua `Context` (clipboard trong bộ nhớ của headless, cổng cử chỉ thật của engine).
#[test]
fn copy_and_paste_go_through_the_real_engine_loop() {
    let ms = Duration::from_millis;
    let ctrl = |c: &str| key_events(Key::Character(c.into()), mods(true, false));
    let tab = key_events(Key::Named(NamedKey::Tab), Modifiers::default());
    let mut script = Vec::new();
    for (i, pair) in [ctrl("a"), ctrl("c"), tab, ctrl("v"), ctrl("a"), ctrl("x")]
        .into_iter()
        .enumerate()
    {
        let at = ms(10 + 10 * i as u64);
        script.push((at, pair[0].clone()));
        script.push((at + ms(1), pair[1].clone()));
    }
    let mut ui = UiApp::new(Form {
        a: "chép".to_owned(),
        focus_a_on_start: true,
        ..Form::default()
    })
    .with_draw(false);
    match run_scripted_app(&mut ui, VIEWPORT, script, ms(200)) {
        Ok(_) => {}
        Err(Error::Font(reason)) => {
            assert!(
                std::env::var_os("MACON_REQUIRE_GPU").is_none(),
                "MACON_REQUIRE_GPU set but no system fonts: {reason}"
            );
            eprintln!("SKIPPED: copy_and_paste_go_through_the_real_engine_loop: {reason}");
            return;
        }
        Err(e) => panic!("{e}"),
    }
    assert_eq!(ui.last_error(), None);
    assert_eq!(ui.app().a, "chép");
    // Ctrl+V dán "chép" vào `b`, rồi Ctrl+A, Ctrl+X cắt nó (ghi được nhận nên xoá).
    assert_eq!(
        ui.app().changes,
        [Msg::B("chép".to_owned()), Msg::B(String::new())]
    );
    assert!(ui.app().answers.is_empty(), "{:?}", ui.app().answers);
    assert_eq!(ui.runtime().focused(), Some(&b()));
}
