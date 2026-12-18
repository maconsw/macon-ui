//! U-CLIPBOARD (P2-b1): chép, cắt, dán trong `TextInput` và `TextArea` qua `UiApp` thật, clipboard của app qua `UiCx`,
//! hai phương thức mặc định của `UiHost`, clipboard trong bộ nhớ và cổng cử chỉ của `FakeHost`, `Harness` giao câu trả
//! lời. Năm luật của `changes/U-CLIPBOARD.md`: L1 cắt chỉ xoá khi đọc lại clipboard thấy đúng chuỗi đã ghi, L2 dán qua bộ
//! lọc và giới hạn của chữ gõ, L3 ô mất focus hay bị vô hiệu trước câu trả lời không nhận gì, L4 không in nội dung, L5 câu
//! trả lời chỉ được dùng khi tới **ngay sau** sự kiện đã xin; tới sau một sự kiện khác thì bị bỏ (uclip-redesign, mục 8 của
//! `changes/U-CLIPBOARD.md`). Thuần CPU, trừ hai test cuối chạy trên vòng `headless` thật của engine (cần font hệ thống;
//! thiếu font thì test đỏ, không bỏ qua).
//!
//! IME ở đây là sự kiện giả lập; chưa thử trên cửa sổ thật, chưa thử clipboard của hệ điều hành.

use std::time::Duration;

use macon_ui::app::{EventScope, UiApp, UiCx, UiError, UiHost};
use macon_ui::components::Element;
use macon_ui::engine::Error;
use macon_ui::engine::clipboard::{ClipboardError, MAX_CLIPBOARD_TEXT_BYTES};
use macon_ui::engine::display_list::DisplayList;
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::headless::{HeadlessConfig, HeadlessRunner, InputScript, TimeMode};
use macon_ui::engine::input::{ButtonState, CursorIcon, Key, Modifiers, NamedKey, PointerButton};
use macon_ui::engine::platform::{App, Context, PlatformEvent, RedrawMode};
use macon_ui::engine::scheduler::{Proxy, TimerId};
use macon_ui::engine::text::TextStyle;
use macon_ui::id::WidgetId;
use macon_ui::layouts::Length;
use macon_ui::runtime::{EventFlow, KeyPress, Ui};
use macon_ui::testing::{FakeClipboardWrite, FakeHost, Harness, run_scripted_app};
use macon_ui::widgets::canvas::{Canvas, CanvasEvent};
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
    FocusA,
}

#[derive(Default)]
struct Form {
    a: String,
    b: String,
    doc: String,
    a_max: Option<usize>,
    doc_max: Option<usize>,
    a_disabled: bool,
    /// Ô `a` bị gỡ khỏi cây (thêm lại sau: cùng id, đời mới).
    a_removed: bool,
    /// Ô `a` là `TextArea` thay vì `TextInput` (đổi loại cùng id: đặt lại, đời mới).
    a_area: bool,
    /// Focus ô `a` ở `Resized` đầu (test headless: không biết toạ độ trước).
    focus_a_on_start: bool,
    /// `on_key` xin đọc clipboard ở mọi lần nhấn rồi trả `Continue`.
    ask_on_key: bool,
    /// `on_platform_event` xin đọc lại mỗi khi nhận một câu trả lời (engine bỏ yêu cầu đó).
    ask_on_answer: bool,
    /// `on_key` gọi `UiCx::exit` rồi trả `Continue` (phím vẫn tới ô).
    exit_on_key: bool,
    /// `on_platform_event` xin đọc khi nhận `CloseRequested` rồi để UI thoát.
    ask_on_close: bool,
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
            Msg::Blur | Msg::CopyFromApp(_) | Msg::AskClipboard | Msg::FocusA => {}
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
            Msg::FocusA => {
                let _ = cx.focus(&a());
            }
            other => self.update(other),
        }
    }

    fn on_key(&mut self, _key: &KeyPress, cx: &mut UiCx<'_>) -> EventFlow {
        if self.ask_on_key {
            cx.request_clipboard_text();
        }
        if self.exit_on_key {
            cx.exit();
        }
        EventFlow::Continue
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
        match event {
            PlatformEvent::ClipboardText(answer) => {
                self.answers.push(answer.clone());
                if self.ask_on_answer {
                    cx.request_clipboard_text();
                }
            }
            PlatformEvent::CloseRequested if self.ask_on_close => cx.request_clipboard_text(),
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
        let a = if self.a_area {
            Element::text_area(TextArea::new(self.a.clone(), Msg::A)).width(Length::Fixed(200.0))
        } else {
            Element::text_input(a)
        };
        let mut fields = Vec::new();
        if !self.a_removed {
            fields.push(a.with_key("a").disabled(self.a_disabled));
        }
        Element::stack(vec![
            Element::column(
                fields
                    .into_iter()
                    .chain([
                        Element::text_input(TextInput::new(self.b.clone(), Msg::B)).with_key("b"),
                        Element::text_area(doc)
                            .with_key("doc")
                            .width(Length::Fixed(200.0)),
                        Element::button("Hỏi", Msg::AskClipboard).with_key("ask"),
                        Element::button("Chép", Msg::CopyFromApp("từ app".to_owned()))
                            .with_key("copy"),
                    ])
                    .collect(),
            )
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

/// Vùng chọn của ô `id`.
fn selected(app: &UiApp<Form>, id: &WidgetId) -> String {
    app.runtime()
        .state(id)
        .and_then(|s| s.edit.clone())
        .expect("ô có state soạn thảo")
        .selected_text()
        .to_owned()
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

/// L1: hệ điều hành bỏ lệnh ghi mà không báo (`Ok`): đọc lại thấy nội dung cũ (`Err(NotText)` khi rỗng, chuỗi khác khi có),
/// nên cắt chỉ còn là chép không thành; vùng chọn giữ nguyên, không `on_change`, câu trả lời không tới app.
#[test]
fn a_cut_whose_write_is_silently_dropped_keeps_the_selection() {
    let mut h = harness(Form::with_a("abc"), &a());
    h.set_clipboard_write(FakeClipboardWrite::Ignore);
    h.press("Ctrl+A");
    h.press("Ctrl+X");
    assert_eq!(clipboard(&h), None);
    assert_eq!(h.app().a, "abc");
    h.put_clipboard("cũ");
    h.press("Ctrl+X");
    chord(&mut h, Key::Named(NamedKey::Delete), false, true);
    assert_eq!(h.app().a, "abc");
    assert!(h.app().changes.is_empty());
    assert_eq!(clipboard(&h), Some("cũ"));
    assert_eq!(selected(h.ui_app(), &a()), "abc");
    assert!(h.app().answers.is_empty(), "{:?}", h.app().answers);
    // Đối chứng: hệ điều hành ghi được thì cắt xoá.
    h.set_clipboard_write(FakeClipboardWrite::Store);
    h.press("Ctrl+X");
    assert_eq!(h.app().a, "");
    assert_eq!(clipboard(&h), Some("abc"));
    assert_eq!(h.app().changes, [Msg::A(String::new())]);
}

/// L1 (nhỏ của Codex uclip-r4): đọc lại xác nhận nội dung clipboard **tại lúc đọc**, không xác nhận lần ghi này thành
/// công. Hệ điều hành bỏ lệnh ghi (`Ignore`) mà clipboard vốn chứa đúng vùng chọn: đọc lại khớp, nên cắt vẫn xoá, và an
/// toàn vì chữ vẫn có trong clipboard.
#[test]
fn a_dropped_cut_write_over_the_same_text_still_deletes_and_keeps_it_in_the_clipboard() {
    let mut h = harness(Form::with_a("abc"), &a());
    h.put_clipboard("abc");
    h.set_clipboard_write(FakeClipboardWrite::Ignore);
    h.press("Ctrl+A");
    h.press("Ctrl+X");
    assert_eq!(h.app().a, "");
    assert_eq!(h.app().changes, [Msg::A(String::new())]);
    assert_eq!(clipboard(&h), Some("abc"));
    assert!(h.app().answers.is_empty(), "{:?}", h.app().answers);
}

/// L1: hệ điều hành chuẩn hoá xuống dòng (`\n` thành `\r\n`): đọc lại khác từng byte với chuỗi đã ghi, nên cắt chỉ chép.
#[test]
fn a_cut_read_back_with_other_line_breaks_only_copies() {
    let mut h = harness(
        Form {
            doc: "ab\ncd".to_owned(),
            ..Form::default()
        },
        &doc(),
    );
    h.set_clipboard_write(FakeClipboardWrite::CrLf);
    h.press("Ctrl+A");
    h.press("Ctrl+X");
    assert_eq!(clipboard(&h), Some("ab\r\ncd"));
    assert_eq!(h.app().doc, "ab\ncd");
    assert_eq!(selected(h.ui_app(), &doc()), "ab\ncd");
    assert!(h.app().changes.is_empty());
    // Đối chứng: ghi đúng từng byte thì cắt xoá.
    h.set_clipboard_write(FakeClipboardWrite::Store);
    h.press("Ctrl+X");
    assert_eq!(h.app().doc, "");
    assert_eq!(clipboard(&h), Some("ab\ncd"));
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
// L3, L5: câu trả lời tới sau một sự kiện khác (UiApp + FakeHost trực tiếp, giữ câu trả lời lại)
// ---------------------------------------------------------------------------------------------

/// Một sự kiện qua `FakeHost` như engine, **không** giao câu trả lời clipboard. Trả scope của `handle` (cho `post`).
fn step<A: Ui>(app: &mut UiApp<A>, host: &mut FakeHost, event: PlatformEvent) -> EventScope
where
    A::Msg: Clone + 'static,
{
    host.begin_event(&event);
    let scope = app.handle(event.clone(), host);
    host.end_event(&event);
    scope
}

/// Một `App::event` của một `App` tự cài quanh `UiApp`: `handle(event)` rồi `post(messages)`, cùng một sự kiện của host;
/// trả câu trả lời mà sự kiện đó đã xin (host giữ lại, chưa giao).
fn event_with_post(
    app: &mut UiApp<Form>,
    host: &mut FakeHost,
    event: PlatformEvent,
    messages: Vec<Msg>,
) -> Option<Result<String, ClipboardError>> {
    host.begin_event(&event);
    let scope = app.handle(event.clone(), host);
    app.post(scope, messages, host);
    host.end_event(&event);
    host.take_clipboard_answer()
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
    ctrl_v_scoped(app, host).1
}

/// Như `ctrl_v_held`, kèm scope của lần nhấn (để `post` trong cùng sự kiện).
fn ctrl_v_scoped(
    app: &mut UiApp<Form>,
    host: &mut FakeHost,
) -> (EventScope, Result<String, ClipboardError>) {
    let [pressed, _] = key_events(Key::Character("v".into()), mods(true, false));
    let scope = step(app, host, pressed);
    let held = host
        .take_clipboard_answer()
        .expect("ô đã xin đọc trong lần nhấn");
    (scope, held)
}

fn answer(app: &mut UiApp<Form>, host: &mut FakeHost, answer: Result<String, ClipboardError>) {
    step(app, host, PlatformEvent::ClipboardText(answer));
}

#[test]
fn a_field_that_lost_the_focus_before_the_answer_gets_nothing() {
    let (mut app, mut host) = started(Form::with_a("ab"));
    let (scope, held) = ctrl_v_scoped(&mut app, &mut host);
    assert_eq!(held, Ok("XY".to_owned()));
    app.post(scope, [Msg::Blur], &mut host);
    answer(&mut app, &mut host, held);
    assert_eq!(app.app().a, "ab");
    assert!(app.app().changes.is_empty());
    // Đối chứng: câu trả lời tới ngay sau lần xin thì ô nhận.
    let (mut app, mut host) = started(Form::with_a("ab"));
    let held = ctrl_v_held(&mut app, &mut host);
    answer(&mut app, &mut host, held);
    assert_eq!(app.app().a, "abXY");
}

#[test]
fn a_field_disabled_before_the_answer_gets_nothing() {
    let (mut app, mut host) = started(Form::with_a("ab"));
    let (scope, held) = ctrl_v_scoped(&mut app, &mut host);
    assert_eq!(held, Ok("XY".to_owned()));
    app.post(scope, [Msg::DisableA], &mut host);
    step(&mut app, &mut host, PlatformEvent::RedrawRequested);
    answer(&mut app, &mut host, held);
    assert_eq!(app.app().a, "ab");
    assert!(app.app().changes.is_empty());
}

/// Một sự kiện input khác giữa lần xin và câu trả lời: câu trả lời muộn, bị bỏ, dù ô đã xin vẫn đang focus.
#[test]
fn a_paste_answer_after_other_input_is_dropped() {
    let (mut app, mut host) = started(Form::with_a("ab"));
    let held = ctrl_v_held(&mut app, &mut host);
    step(
        &mut app,
        &mut host,
        PlatformEvent::TextInput("z".to_owned()),
    );
    answer(&mut app, &mut host, held);
    assert_eq!(app.app().a, "abz");
    assert!(app.app().answers.is_empty(), "{:?}", app.app().answers);
    // Đối chứng: câu trả lời ngay sau lần xin thì dán.
    let timely = ctrl_v_held(&mut app, &mut host);
    answer(&mut app, &mut host, timely);
    assert_eq!(app.app().a, "abzXY");
}

/// Nên sửa của Codex uclip-r4: `post` không đặt ranh giới sự kiện. Một `post` (không đổi focus, không xin gì) ngay sau
/// `handle` của lần xin thuộc cùng sự kiện, nên câu trả lời tới sau đó vẫn đúng hạn và dán. Đối chứng: `post` ở một sự
/// kiện sau (`handle(Woken)` rồi `post`) làm câu trả lời muộn.
#[test]
fn a_post_after_the_request_in_the_same_event_keeps_the_answer() {
    let (mut app, mut host) = started(Form::with_a("ab"));
    let [pressed, _] = key_events(Key::Character("v".into()), mods(true, false));
    let held = event_with_post(&mut app, &mut host, pressed, vec![Msg::FocusA])
        .expect("ô đã xin đọc trong lần nhấn");
    assert_eq!(app.runtime().focused(), Some(&a()));
    answer(&mut app, &mut host, held);
    assert_eq!(app.app().a, "abXY");
    assert_eq!(app.app().changes, [Msg::A("abXY".to_owned())]);
    let held = ctrl_v_held(&mut app, &mut host);
    let later = event_with_post(&mut app, &mut host, PlatformEvent::Woken, vec![Msg::FocusA]);
    assert!(later.is_none());
    answer(&mut app, &mut host, held);
    assert_eq!(
        app.app().a,
        "abXY",
        "câu trả lời tới sau một sự kiện khác vẫn dán"
    );
}

/// Nên sửa của Codex uclip-r4: một `App::event` gọi `handle` rồi `post`, với host giả. (a) chỉ `handle` xin (ô dán), (b) chỉ
/// `post` xin (app), (c) cả hai: câu trả lời của sự kiện gộp tới đúng một lần, đúng chỗ, và lần dán kế tiếp vẫn đúng. (d)
/// `post` xin trong cùng sự kiện với `handle(ClipboardText)`: host bỏ yêu cầu (như engine), UI không chờ nó, lần dán kế tiếp
/// vẫn đúng.
#[test]
fn handle_then_post_in_one_event_share_one_answer() {
    let ctrl_v = || key_events(Key::Character("v".into()), mods(true, false))[0].clone();
    let end = || key_events(Key::Named(NamedKey::End), Modifiers::default())[0].clone();
    // (sự kiện, thông điệp post, chữ của `a` sau câu trả lời, số câu app nhận)
    let cases = [
        ("a", ctrl_v(), Msg::FocusA, "abXY", 0),
        ("b", end(), Msg::AskClipboard, "ab", 1),
        ("c", ctrl_v(), Msg::AskClipboard, "abXY", 1),
    ];
    for (name, event, message, text, answers) in cases {
        let (mut app, mut host) = started(Form::with_a("ab"));
        let held = event_with_post(&mut app, &mut host, event, vec![message])
            .unwrap_or_else(|| panic!("({name}) sự kiện gộp đã xin đọc"));
        assert_eq!(held, Ok("XY".to_owned()), "({name})");
        answer(&mut app, &mut host, held);
        assert_eq!(app.app().a, text, "({name}) chữ sau câu trả lời");
        assert_eq!(app.app().answers.len(), answers, "({name}) câu app nhận");
        let next = ctrl_v_held(&mut app, &mut host);
        answer(&mut app, &mut host, next);
        assert_eq!(app.app().a, format!("{text}XY"), "({name}) lần dán kế tiếp");
        assert_eq!(
            app.app().answers.len(),
            answers,
            "({name}) lần dán kế tiếp tới app"
        );
    }
    // (d)
    let (mut app, mut host) = started(Form::with_a("ab"));
    let held = ctrl_v_held(&mut app, &mut host);
    let again = event_with_post(
        &mut app,
        &mut host,
        PlatformEvent::ClipboardText(held),
        vec![Msg::AskClipboard],
    );
    assert!(
        again.is_none(),
        "(d) host trả lời yêu cầu gửi trong lúc xử lý câu trả lời"
    );
    assert_eq!(app.app().a, "abXY");
    let next = ctrl_v_held(&mut app, &mut host);
    answer(&mut app, &mut host, next);
    assert_eq!(app.app().a, "abXYXY", "(d) lần dán kế tiếp");
    assert!(app.app().answers.is_empty(), "{:?}", app.app().answers);
}

/// Chặn của Codex uclip-r5 (uclip-fix4): `post` nhận [`EventScope`] mà `handle` trả về, nên `post` trước `handle` của cùng
/// `App::event` không còn viết được mà không giữ scope của một sự kiện trước. (a) Dãy hợp lệ của câu trả lời:
/// `handle(Ctrl+V)`, rồi `handle(ClipboardText)` và `post(scope của nó, [xin đọc])` trong cùng `App::event`: lần xin bị bỏ
/// (như engine), ô vẫn dán, app không nhận. (b) `post` với scope **cũ** (của một `handle` trước lần gần nhất) xin đọc:
/// thông điệp vẫn chạy nhưng lần xin không được ghi nhận và không đụng lần xin đang chờ: ô xin ở `handle` gần nhất vẫn
/// dán, app không nhận; là lần xin duy nhất thì câu trả lời không tới ai, lần dán kế vẫn đúng. (c) `post(scope hiện tại,
/// [xin đọc])`: app nhận đúng một lần.
#[test]
fn a_post_records_a_clipboard_request_only_in_the_scope_of_the_latest_handle() {
    let ctrl_v = || key_events(Key::Character("v".into()), mods(true, false))[0].clone();
    // (a)
    let (mut app, mut host) = started(Form::with_a("ab"));
    let held = ctrl_v_held(&mut app, &mut host);
    let again = event_with_post(
        &mut app,
        &mut host,
        PlatformEvent::ClipboardText(held),
        vec![Msg::AskClipboard],
    );
    assert!(
        again.is_none(),
        "(a) host trả lời yêu cầu gửi trong lúc xử lý câu trả lời"
    );
    assert_eq!(app.app().a, "abXY", "(a) ô dán");
    assert!(app.app().answers.is_empty(), "(a) {:?}", app.app().answers);
    let next = ctrl_v_held(&mut app, &mut host);
    answer(&mut app, &mut host, next);
    assert_eq!(app.app().a, "abXYXY", "(a) lần dán kế tiếp");
    assert!(app.app().answers.is_empty(), "(a) {:?}", app.app().answers);

    // (b) Scope cũ trong cùng `App::event` với lần xin của ô.
    let (mut app, mut host) = started(Form::with_a("ab"));
    let old = step(&mut app, &mut host, PlatformEvent::Woken);
    host.begin_event(&ctrl_v());
    let latest = app.handle(ctrl_v(), &mut host);
    assert_ne!(old, latest, "(b) mỗi `handle` phát một scope mới");
    app.post(old, [Msg::AskClipboard], &mut host);
    host.end_event(&ctrl_v());
    let held = host.take_clipboard_answer().expect("(b) ô đã xin đọc");
    answer(&mut app, &mut host, held);
    assert_eq!(app.app().a, "abXY", "(b) ô dán");
    assert!(
        app.app().answers.is_empty(),
        "(b) `post` với scope cũ nhận câu trả lời: {:?}",
        app.app().answers
    );
    // (b) Scope cũ là lần xin duy nhất của sự kiện (cử chỉ: host đọc được): câu trả lời không tới ai.
    let old = step(&mut app, &mut host, PlatformEvent::Woken);
    let click = PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state: ButtonState::Released,
        position: Point::new(VIEWPORT.width - 5.0, VIEWPORT.height - 5.0),
    };
    host.begin_event(&click);
    let _ = app.handle(click.clone(), &mut host);
    app.post(old, [Msg::AskClipboard], &mut host);
    host.end_event(&click);
    let held = host
        .take_clipboard_answer()
        .expect("(b) host nhận lần xin của `post`");
    assert_eq!(held, Ok("XY".to_owned()));
    answer(&mut app, &mut host, held);
    assert!(
        app.app().answers.is_empty(),
        "(b) `post` với scope cũ nhận câu trả lời: {:?}",
        app.app().answers
    );
    assert_eq!(app.app().a, "abXY", "(b) câu không ai chờ dán vào ô");
    let next = ctrl_v_held(&mut app, &mut host);
    answer(&mut app, &mut host, next);
    assert_eq!(app.app().a, "abXYXY", "(b) lần dán kế tiếp");
    assert!(app.app().answers.is_empty(), "(b) {:?}", app.app().answers);

    // (c)
    let (mut app, mut host) = started(Form::with_a("ab"));
    let end = key_events(Key::Named(NamedKey::End), Modifiers::default())[0].clone();
    let held = event_with_post(&mut app, &mut host, end, vec![Msg::AskClipboard])
        .expect("(c) app đã xin đọc");
    answer(&mut app, &mut host, held);
    assert_eq!(app.app().answers, [Ok("XY".to_owned())], "(c)");
    let next = ctrl_v_held(&mut app, &mut host);
    answer(&mut app, &mut host, next);
    assert_eq!(app.app().a, "abXY", "(c) lần dán kế tiếp");
    assert_eq!(app.app().answers.len(), 1, "(c) app nhận đúng một lần");
}

/// Nên sửa của Codex uclip-r6 (uclip-fix5): [`EventScope`] của một `UiApp` không được nhận ở `UiApp` khác. Hai `UiApp` đi
/// qua cùng số lần `handle` (scope của hai bên cùng số sự kiện); `B.post(scope của A, [xin đọc])` trong `App::event` mà ô
/// của B xin dán: lần xin của `post` bị bỏ như scope cũ, ô của B vẫn dán, app của B không nhận. Đối chứng: cùng dãy với
/// scope của chính B thì app nhận.
#[test]
fn a_post_never_records_a_request_with_the_scope_of_another_ui_app() {
    let ctrl_v = || key_events(Key::Character("v".into()), mods(true, false))[0].clone();
    for own in [false, true] {
        let (mut a_app, mut a_host) = started(Form::with_a("ab"));
        let (mut b_app, mut b_host) = started(Form::with_a("ab"));
        // Lần `handle` thứ sáu của mỗi bên: `Woken` ở A, lần nhấn Ctrl+V ở B.
        let a_scope = step(&mut a_app, &mut a_host, PlatformEvent::Woken);
        b_host.begin_event(&ctrl_v());
        let b_scope = b_app.handle(ctrl_v(), &mut b_host);
        let scope = if own { b_scope } else { a_scope };
        b_app.post(scope, [Msg::AskClipboard], &mut b_host);
        b_host.end_event(&ctrl_v());
        let held = b_host.take_clipboard_answer().expect("ô của B đã xin đọc");
        answer(&mut b_app, &mut b_host, held);
        assert_eq!(b_app.app().a, "abXY", "(scope của B: {own}) ô của B dán");
        let want = if own {
            vec![Ok("XY".to_owned())]
        } else {
            Vec::new()
        };
        assert_eq!(
            b_app.app().answers,
            want,
            "(scope của B: {own}) câu app của B nhận"
        );
        assert!(a_app.app().answers.is_empty(), "app của A không nhận gì");
        let next = ctrl_v_held(&mut b_app, &mut b_host);
        answer(&mut b_app, &mut b_host, next);
        assert_eq!(b_app.app().a, "abXYXY", "(scope của B: {own}) lần dán kế");
    }
}

fn tab(app: &mut UiApp<Form>, host: &mut FakeHost, back: bool) {
    press_keys(app, host, Key::Named(NamedKey::Tab), mods(false, back));
    step(app, host, PlatformEvent::RedrawRequested);
}

/// L5 (Codex uclip-r1): `a` xin dán, Tab, `b` xin dán, rồi host trả lời muộn cả hai theo thứ tự. Câu của `a` tới ngay sau sự
/// kiện của `b` nhưng là câu muộn, nên không dán vào `b`; câu của `b` tới sau câu của `a`, cũng muộn. Rồi một lần dán đúng hạn
/// vào `b` vẫn được.
#[test]
fn late_answers_never_paste_into_another_field() {
    let (mut app, mut host) = started(Form::with_a("ab"));
    let first = ctrl_v_held(&mut app, &mut host);
    tab(&mut app, &mut host, false);
    assert_eq!(app.runtime().focused(), Some(&b()));
    host.put_clipboard("ZW");
    let second = ctrl_v_held(&mut app, &mut host);
    assert_eq!(
        (&first, &second),
        (&Ok("XY".to_owned()), &Ok("ZW".to_owned()))
    );
    answer(&mut app, &mut host, first);
    assert_eq!(app.app().b, "", "câu trả lời của a dán vào b");
    answer(&mut app, &mut host, second);
    assert_eq!(
        (app.app().a.as_str(), app.app().b.as_str()),
        ("ab", ""),
        "câu trả lời muộn dán vào một ô"
    );
    assert!(app.app().changes.is_empty());
    assert!(app.app().answers.is_empty(), "{:?}", app.app().answers);
    let timely = ctrl_v_held(&mut app, &mut host);
    answer(&mut app, &mut host, timely);
    assert_eq!(app.app().b, "ZW");
}

/// L5: như trên, nhưng focus đã về `a` khi các câu muộn tới: không ô nào nhận, kể cả ô đã xin.
#[test]
fn late_answers_reach_no_field_even_the_one_that_asked() {
    let (mut app, mut host) = started(Form::with_a("ab"));
    let first = ctrl_v_held(&mut app, &mut host);
    tab(&mut app, &mut host, false);
    host.put_clipboard("ZW");
    let second = ctrl_v_held(&mut app, &mut host);
    tab(&mut app, &mut host, true);
    assert_eq!(app.runtime().focused(), Some(&a()));
    answer(&mut app, &mut host, first);
    answer(&mut app, &mut host, second);
    assert_eq!((app.app().a.as_str(), app.app().b.as_str()), ("ab", ""));
    assert!(app.app().changes.is_empty());
}

/// L5: câu trả lời của nhiều lần nhấn Ctrl+V liên tiếp mà host giữ lại đều muộn, kể cả câu của lần cuối (nó tới sau các câu
/// khác): không ô nào đổi. Sau đó lần dán đúng hạn vẫn được: không còn câu nào bị coi là muộn.
#[test]
fn held_answers_of_many_presses_are_all_dropped() {
    let (mut app, mut host) = started(Form::default());
    let mut held = Vec::new();
    for i in 0..9 {
        host.put_clipboard(i.to_string());
        held.push(ctrl_v_held(&mut app, &mut host));
    }
    for late in held {
        answer(&mut app, &mut host, late);
    }
    assert_eq!(app.app().a, "");
    assert!(app.app().answers.is_empty(), "{:?}", app.app().answers);
    host.put_clipboard("ok");
    let timely = ctrl_v_held(&mut app, &mut host);
    answer(&mut app, &mut host, timely);
    assert_eq!(app.app().a, "ok");
}

/// Thay ô `a` bằng một ô mới **cùng id** (đời mới): gỡ rồi thêm lại, hay đổi loại (`TextInput` thành `TextArea`); rồi
/// focus ô mới.
fn replace_a(app: &mut UiApp<Form>, host: &mut FakeHost, reset: bool) {
    let scope = if reset {
        app.app_mut().a_area = true;
        step(app, host, PlatformEvent::RedrawRequested)
    } else {
        app.app_mut().a_removed = true;
        step(app, host, PlatformEvent::RedrawRequested);
        assert_eq!(app.runtime().focused(), None);
        app.app_mut().a_removed = false;
        step(app, host, PlatformEvent::RedrawRequested)
    };
    app.post(scope, [Msg::FocusA], host);
    step(app, host, PlatformEvent::RedrawRequested);
    assert_eq!(app.runtime().focused(), Some(&a()), "reset {reset}");
}

/// CHẶN của Codex uclip-r2: câu trả lời muộn của lần dán của `a` không tới ô **mới** cùng id `a` (gỡ rồi thêm lại, hay
/// đổi loại), dù ô mới đang focus.
#[test]
fn a_late_paste_answer_never_reaches_a_new_field_with_the_same_id() {
    for reset in [false, true] {
        let (mut app, mut host) = started(Form::with_a("ab"));
        let held = ctrl_v_held(&mut app, &mut host);
        assert_eq!(held, Ok("XY".to_owned()));
        replace_a(&mut app, &mut host, reset);
        answer(&mut app, &mut host, held);
        assert_eq!(
            app.app().a,
            "ab",
            "reset {reset}: câu trả lời của ô cũ dán vào ô mới cùng id"
        );
        assert!(app.app().changes.is_empty(), "reset {reset}");
        assert!(app.app().answers.is_empty(), "reset {reset}");
        // Đối chứng: ô mới tự xin thì nhận.
        let again = ctrl_v_held(&mut app, &mut host);
        answer(&mut app, &mut host, again);
        assert!(app.app().a.contains("XY"), "reset {reset}: {}", app.app().a);
    }
}

/// CHẶN của Codex uclip-r2: câu trả lời muộn của lần cắt của `a` không xoá chữ của ô **mới** cùng id, dù ô mới có cùng
/// chuỗi, cùng vùng chọn và đang focus.
#[test]
fn a_late_cut_answer_never_deletes_in_a_new_field_with_the_same_id() {
    for reset in [false, true] {
        let (mut app, mut host) = started(Form::with_a("abc"));
        select_all(&mut app, &mut host);
        let held = ctrl_x_held(&mut app, &mut host);
        assert_eq!(held, Ok("abc".to_owned()));
        replace_a(&mut app, &mut host, reset);
        select_all(&mut app, &mut host);
        assert_eq!(selected(&app, &a()), "abc", "reset {reset}");
        answer(&mut app, &mut host, held);
        assert_eq!(
            app.app().a,
            "abc",
            "reset {reset}: lần cắt của ô cũ xoá chữ của ô mới cùng id"
        );
        assert!(app.app().changes.is_empty(), "reset {reset}");
        // Đối chứng: ô mới tự cắt thì xoá.
        let again = ctrl_x_held(&mut app, &mut host);
        answer(&mut app, &mut host, again);
        assert_eq!(app.app().a, "", "reset {reset}");
    }
}

/// App xin đọc trong `post` ở một sự kiện sau: `handle` của lần nhả nút chính ở chỗ trống (cử chỉ), rồi `post`.
fn post_ask(app: &mut UiApp<Form>, host: &mut FakeHost) -> Result<String, ClipboardError> {
    let click = PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state: ButtonState::Released,
        position: Point::new(VIEWPORT.width - 5.0, VIEWPORT.height - 5.0),
    };
    event_with_post(app, host, click, vec![Msg::AskClipboard]).expect("app đã xin đọc trong post")
}

/// Codex uclip-r2: ô xin dán, rồi app xin trong `post` ở một sự kiện sau đó: câu của ô tới sau sự kiện đó nên muộn (không
/// tới ô, không tới app), câu của app tới sau câu của ô nên cũng muộn. Rồi câu trả lời tới ngay sau sự kiện của nó thì tới
/// app; lần dán đúng hạn ngay sau đó tới ô, không tới app.
#[test]
fn an_app_request_in_a_later_post_never_takes_the_field_answer() {
    let (mut app, mut host) = started(Form::with_a("ab"));
    let first = ctrl_v_held(&mut app, &mut host);
    host.put_clipboard("ZW");
    let second = post_ask(&mut app, &mut host);
    assert_eq!(second, Ok("ZW".to_owned()));
    answer(&mut app, &mut host, first);
    answer(&mut app, &mut host, second);
    assert_eq!(app.app().a, "ab", "câu muộn dán vào ô");
    assert!(
        app.app().answers.is_empty(),
        "câu muộn tới app: {:?}",
        app.app().answers
    );
    let third = post_ask(&mut app, &mut host);
    answer(&mut app, &mut host, third);
    assert_eq!(app.app().answers, [Ok("ZW".to_owned())]);
    assert_eq!(app.app().a, "ab");
    let fourth = ctrl_v_held(&mut app, &mut host);
    answer(&mut app, &mut host, fourth);
    assert_eq!(app.app().a, "abZW");
    assert_eq!(app.app().answers.len(), 1);
}

/// Nhấn Ctrl+X (chưa nhả) và lấy câu trả lời của lần đọc xác nhận mà host giữ lại.
fn ctrl_x_held(app: &mut UiApp<Form>, host: &mut FakeHost) -> Result<String, ClipboardError> {
    ctrl_x_scoped(app, host).1
}

/// Như `ctrl_x_held`, kèm scope của lần nhấn (để `post` trong cùng sự kiện).
fn ctrl_x_scoped(
    app: &mut UiApp<Form>,
    host: &mut FakeHost,
) -> (EventScope, Result<String, ClipboardError>) {
    let [pressed, _] = key_events(Key::Character("x".into()), mods(true, false));
    let scope = step(app, host, pressed);
    let held = host
        .take_clipboard_answer()
        .expect("lần cắt xin đọc lại để xác nhận");
    (scope, held)
}

fn select_all(app: &mut UiApp<Form>, host: &mut FakeHost) {
    press_keys(app, host, Key::Character("a".into()), mods(true, false));
}

/// L1 + L3: ô mất focus trước câu trả lời xác nhận: không xoá (clipboard vẫn có chuỗi đã chép).
#[test]
fn a_cut_confirmed_after_the_field_lost_the_focus_keeps_the_text() {
    let (mut app, mut host) = started(Form::with_a("abc"));
    select_all(&mut app, &mut host);
    let (scope, held) = ctrl_x_scoped(&mut app, &mut host);
    assert_eq!(held, Ok("abc".to_owned()));
    // Ghi đã có hiệu lực, nhưng vùng chọn chỉ bị xoá khi câu trả lời xác nhận tới.
    assert_eq!(app.app().a, "abc");
    app.post(scope, [Msg::Blur], &mut host);
    answer(&mut app, &mut host, held);
    assert_eq!(app.app().a, "abc");
    assert!(app.app().changes.is_empty());
    assert_eq!(host.clipboard(), Some("abc"));
    // Đối chứng: câu trả lời khớp tới ngay sau lần cắt thì xoá vùng chọn.
    let (mut app, mut host) = started(Form::with_a("abc"));
    select_all(&mut app, &mut host);
    let held = ctrl_x_held(&mut app, &mut host);
    answer(&mut app, &mut host, held);
    assert_eq!(app.app().a, "");
    assert_eq!(app.app().changes, [Msg::A(String::new())]);
}

/// L1: vùng chọn đã đổi trước câu trả lời xác nhận: không xoá.
#[test]
fn a_cut_confirmed_after_the_selection_changed_keeps_the_text() {
    let (mut app, mut host) = started(Form::with_a("abc"));
    select_all(&mut app, &mut host);
    let held = ctrl_x_held(&mut app, &mut host);
    press_keys(
        &mut app,
        &mut host,
        Key::Named(NamedKey::ArrowLeft),
        mods(false, true),
    );
    let now = selected(&app, &a());
    assert_ne!(now, "abc");
    answer(&mut app, &mut host, held);
    assert_eq!(app.app().a, "abc");
    assert_eq!(selected(&app, &a()), now);
}

/// L1 + L5: hai lần cắt liên tiếp mà câu trả lời đều tới muộn: không xoá gì, kể cả khi vùng chọn lúc câu sau tới khớp lần
/// cắt sau ("def").
#[test]
fn two_late_cut_answers_delete_nothing() {
    let (mut app, mut host) = started(Form::with_a("abcdef"));
    let shift_left = |app: &mut UiApp<Form>, host: &mut FakeHost| {
        press_keys(
            app,
            host,
            Key::Named(NamedKey::ArrowLeft),
            mods(false, true),
        );
    };
    shift_left(&mut app, &mut host);
    shift_left(&mut app, &mut host);
    let first = ctrl_x_held(&mut app, &mut host);
    shift_left(&mut app, &mut host);
    let second = ctrl_x_held(&mut app, &mut host);
    assert_eq!(
        (&first, &second),
        (&Ok("ef".to_owned()), &Ok("def".to_owned()))
    );
    assert_eq!(selected(&app, &a()), "def");
    answer(&mut app, &mut host, first);
    answer(&mut app, &mut host, second);
    assert_eq!(app.app().a, "abcdef");
    assert!(app.app().changes.is_empty());
}

/// CHẶN của Codex uclip-r3: lần cắt ghi `abc`, câu trả lời đọc lại (`Ok("abc")`) bị host giữ; trong lúc đó một lần chép
/// khác (app `post` ở một sự kiện sau) ghi đè clipboard. Ô vẫn focus và vẫn chọn `abc`, nhưng câu trả lời tới sau sự kiện
/// chép nên muộn: không xoá (xoá lúc này thì mất `abc`, vì clipboard đã là chuỗi khác).
#[test]
fn a_cut_answer_held_past_another_copy_never_deletes() {
    let (mut app, mut host) = started(Form::with_a("abc"));
    select_all(&mut app, &mut host);
    let held = ctrl_x_held(&mut app, &mut host);
    assert_eq!(held, Ok("abc".to_owned()));
    let copy = vec![Msg::CopyFromApp("XYZ".to_owned())];
    assert!(event_with_post(&mut app, &mut host, PlatformEvent::Woken, copy).is_none());
    assert_eq!(host.clipboard(), Some("XYZ"));
    assert_eq!(app.runtime().focused(), Some(&a()));
    assert_eq!(selected(&app, &a()), "abc");
    answer(&mut app, &mut host, held);
    assert_eq!(app.app().a, "abc", "xoá chữ khi clipboard đã bị ghi đè");
    assert!(app.app().changes.is_empty());
    assert_eq!(host.clipboard(), Some("XYZ"));
}

/// Nên sửa của Codex uclip-r3: `Ctrl+V`, rồi IME bắt đầu soạn (`ImePreedit`), rồi câu trả lời: muộn, bị bỏ; preedit, chữ
/// và vị trí con trỏ còn nguyên.
#[test]
fn a_paste_answer_after_an_ime_preedit_is_dropped() {
    let (mut app, mut host) = started(Form::with_a("ab"));
    let held = ctrl_v_held(&mut app, &mut host);
    step(
        &mut app,
        &mut host,
        PlatformEvent::ImePreedit {
            text: "ng".to_owned(),
            cursor: Some((2, 2)),
        },
    );
    answer(&mut app, &mut host, held);
    let edit = app
        .runtime()
        .state(&a())
        .and_then(|s| s.edit.clone())
        .expect("ô có state soạn thảo");
    assert_eq!(edit.preedit().map(|p| p.text.as_str()), Some("ng"));
    assert_eq!(edit.text(), "ab");
    assert_eq!(edit.selection(), 2..2);
    assert!(app.app().changes.is_empty());
}

/// Nên sửa của Codex uclip-r3: cửa sổ mất focus (`FocusChanged(false)`) giữa lần xin và câu trả lời, cho cả dán và cắt: câu
/// trả lời muộn, bị bỏ (ô vẫn giữ focus widget khi cửa sổ mất focus).
#[test]
fn answers_after_the_window_lost_the_focus_are_dropped() {
    let (mut app, mut host) = started(Form::with_a("abc"));
    let paste = ctrl_v_held(&mut app, &mut host);
    step(&mut app, &mut host, PlatformEvent::FocusChanged(false));
    assert_eq!(app.runtime().focused(), Some(&a()));
    answer(&mut app, &mut host, paste);
    assert_eq!(app.app().a, "abc");
    step(&mut app, &mut host, PlatformEvent::FocusChanged(true));
    select_all(&mut app, &mut host);
    let cut = ctrl_x_held(&mut app, &mut host);
    assert_eq!(cut, Ok("abc".to_owned()));
    step(&mut app, &mut host, PlatformEvent::FocusChanged(false));
    answer(&mut app, &mut host, cut);
    assert_eq!(app.app().a, "abc");
    assert!(app.app().changes.is_empty());
}

/// Cổng lúc giao xét focus của cửa sổ: host (tự cài) không biết cửa sổ đã mất focus và trả lời `Ok` cho lần dán xin trong
/// lúc đó; câu trả lời tới ngay nhưng ô không nhận. Cửa sổ có focus lại thì dán được.
#[test]
fn a_paste_while_the_window_is_unfocused_gets_nothing() {
    let (mut app, mut host) = started(Form::with_a("ab"));
    // UI nhận `FocusChanged(false)`, host thì không (không `begin_event`).
    app.handle(PlatformEvent::FocusChanged(false), &mut host);
    let held = ctrl_v_held(&mut app, &mut host);
    assert_eq!(held, Ok("XY".to_owned()));
    answer(&mut app, &mut host, held);
    assert_eq!(app.app().a, "ab");
    assert!(app.app().changes.is_empty());
    step(&mut app, &mut host, PlatformEvent::FocusChanged(true));
    let timely = ctrl_v_held(&mut app, &mut host);
    answer(&mut app, &mut host, timely);
    assert_eq!(app.app().a, "abXY");
}

/// Thoát: lần xin của sự kiện có `exit` không được chờ (engine không giao gì sau `exit`), nên câu trả lời mà một host vẫn
/// gửi không tới ô, không tới app. Cả `UiCx::exit` (ở `on_key`, trước khi phím tới ô) lẫn `CloseRequested`.
#[test]
fn nothing_waits_for_an_answer_after_exit() {
    let (mut app, mut host) = started(Form::with_a("ab"));
    app.app_mut().exit_on_key = true;
    app.app_mut().ask_on_key = true;
    let held = ctrl_v_held(&mut app, &mut host);
    assert!(host.exited());
    answer(&mut app, &mut host, held);
    assert_eq!(app.app().a, "ab");
    assert!(app.app().answers.is_empty(), "{:?}", app.app().answers);

    let (mut app, mut host) = started(Form {
        ask_on_close: true,
        ..Form::with_a("ab")
    });
    step(&mut app, &mut host, PlatformEvent::CloseRequested);
    assert!(host.exited());
    let held = host
        .take_clipboard_answer()
        .expect("app đã xin đọc khi nhận CloseRequested");
    answer(&mut app, &mut host, held);
    assert!(app.app().answers.is_empty(), "{:?}", app.app().answers);
}

/// Câu trả lời mà không ai trong UI xin (host tự gửi, hay app tự gọi host ngoài `UiCx`): không tới ô, không tới app.
#[test]
fn an_answer_nobody_asked_for_reaches_nobody() {
    let (mut app, mut host) = started(Form::with_a("ab"));
    answer(&mut app, &mut host, Ok("XY".to_owned()));
    assert_eq!(app.app().a, "ab");
    assert!(app.app().answers.is_empty(), "{:?}", app.app().answers);
}

/// Hai lần cắt liên tiếp qua `Harness` (câu trả lời tới ngay, như engine): mỗi lần xoá đúng vùng chọn của nó.
#[test]
fn two_cuts_in_a_row_each_delete_their_selection() {
    let mut h = harness(Form::with_a("abcdef"), &a());
    select_last(&mut h, 2);
    h.press("Ctrl+X");
    select_last(&mut h, 2);
    h.press("Ctrl+X");
    assert_eq!(h.app().a, "ab");
    assert_eq!(clipboard(&h), Some("cd"));
    assert_eq!(
        h.app().changes,
        [Msg::A("abcd".to_owned()), Msg::A("ab".to_owned())]
    );
}

/// Nên sửa của Codex uclip-r2: clipboard chứa chuỗi **khác** vùng chọn trước lần cắt. Cắt xoá vùng chọn chỉ vì lần ghi của
/// chính nó có hiệu lực trước lần đọc xác nhận; lần dán kế nhận đúng chuỗi vừa cắt.
#[test]
fn a_cut_over_other_clipboard_text_writes_before_it_reads_back() {
    let mut h = harness(Form::with_a("abc"), &a());
    h.put_clipboard("cũ");
    h.press("Ctrl+A");
    h.press("Ctrl+X");
    assert_eq!(h.app().a, "");
    assert_eq!(clipboard(&h), Some("abc"));
    h.press("Ctrl+V");
    assert_eq!(h.app().a, "abc");
    assert_eq!(
        h.app().changes,
        [Msg::A(String::new()), Msg::A("abc".to_owned())]
    );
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
    // App xin trong chính lần cắt: câu trả lời của lần đọc xác nhận cũng tới app, và ô vẫn xoá.
    h.press("Ctrl+A");
    h.press("Ctrl+X");
    assert_eq!(h.app().a, "");
    assert_eq!(h.app().answers.last(), Some(&Ok("abhi".to_owned())));
}

/// L5: xin đọc trong lúc xử lý `ClipboardText` bị engine bỏ (không có câu trả lời), nên UI không chờ nó: lần dán kế vẫn
/// nhận đúng câu trả lời của mình, và app không nhận thêm.
#[test]
fn a_request_made_while_handling_an_answer_is_not_waited_for() {
    let mut h = Harness::new(
        Form {
            a: "ab".to_owned(),
            ask_on_answer: true,
            ..Form::default()
        },
        VIEWPORT,
    );
    h.put_clipboard("hi");
    h.click(&ask());
    assert_eq!(h.app().answers, [Ok("hi".to_owned())]);
    focus(&mut h, &a());
    h.press("Ctrl+V");
    assert_eq!(h.app().a, "abhi");
    assert_eq!(h.app().answers, [Ok("hi".to_owned())]);
}

#[derive(Debug, Clone, PartialEq)]
enum PingMsg {
    Gained(usize),
}

/// Hai canvas nhận focus; mỗi `FocusGained` chuyển focus sang canvas kia, mãi mãi: `settle` chạm giới hạn và để lại việc
/// chưa báo cho đầu sự kiện kế. `ask`: `on_message` của `FocusGained` cũng xin đọc clipboard.
#[derive(Default)]
struct PingPong {
    ask: bool,
    answers: Vec<Result<String, ClipboardError>>,
}

const PING: [&str; 2] = ["p0", "p1"];

impl Ui for PingPong {
    type Msg = PingMsg;

    fn update(&mut self, _msg: PingMsg) {}

    fn on_message(&mut self, msg: PingMsg, cx: &mut UiCx<'_>) {
        let PingMsg::Gained(slot) = msg;
        if self.ask {
            cx.request_clipboard_text();
        }
        let _ = cx.focus(&WidgetId::from_keys([PING[1 - slot]]));
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, _cx: &mut UiCx<'_>) -> EventFlow {
        if let PlatformEvent::ClipboardText(answer) = event {
            self.answers.push(answer.clone());
        }
        EventFlow::Continue
    }

    fn view(&self) -> Element<PingMsg> {
        let canvas = |slot: usize| {
            let canvas = Canvas::new(|_| DisplayList::new())
                .focusable(true)
                .on_event(move |event| {
                    (event == CanvasEvent::FocusGained).then_some(PingMsg::Gained(slot))
                });
            Element::canvas(canvas)
                .with_key(PING[slot])
                .width(Length::Fixed(50.0))
                .height(Length::Fixed(20.0))
        };
        Element::column(vec![canvas(0), canvas(1)])
    }
}

/// CHẶN của Codex uclip-r4: lần `settle` của sự kiện trước chạm giới hạn, nên callback canvas còn chờ chạy ở đầu lượt
/// `ClipboardText` và xin đọc ở đó. App chưa xin ở sự kiện trước, nên câu trả lời không tới app (yêu cầu trong lượt
/// `ClipboardText` bị engine bỏ, không phải lần xin mà câu này trả lời). Đối chứng: app đã xin ở sự kiện trước thì nhận
/// đúng một câu.
#[test]
fn a_request_from_a_pending_canvas_callback_never_takes_the_answer() {
    for asked_before in [false, true] {
        let mut host = FakeHost::new();
        host.put_clipboard("XY");
        let mut app = UiApp::new(PingPong::default());
        let resized = PlatformEvent::Resized {
            size: VIEWPORT,
            scale_factor: 1.0,
        };
        step(&mut app, &mut host, resized);
        step(&mut app, &mut host, PlatformEvent::RedrawRequested);
        app.app_mut().ask = asked_before;
        let [tab, _] = key_events(Key::Named(NamedKey::Tab), Modifiers::default());
        step(&mut app, &mut host, tab);
        assert_eq!(
            app.settle_error(),
            Some(&UiError::SettleLimit { limit: 8 }),
            "asked_before {asked_before}: còn callback canvas chờ sự kiện kế"
        );
        let held = host.take_clipboard_answer();
        assert_eq!(held.is_some(), asked_before);
        // Từ đây callback canvas xin đọc, kể cả lượt chạy ở đầu `ClipboardText`.
        app.app_mut().ask = true;
        let answer = held.unwrap_or(Ok("XY".to_owned()));
        step(&mut app, &mut host, PlatformEvent::ClipboardText(answer));
        let want = if asked_before {
            vec![Ok("XY".to_owned())]
        } else {
            Vec::new()
        };
        assert_eq!(
            app.app().answers,
            want,
            "asked_before {asked_before}: câu trả lời tới app"
        );
        assert!(host.take_clipboard_answer().is_none());
    }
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
    // Host nhận lệnh ghi nhưng không ai giao câu trả lời đọc (ở đây không ai lấy câu trả lời của `FakeHost`): ghi có hiệu
    // lực, nhưng không có xác nhận nên cắt không bao giờ xoá; dán không nhận gì.
    let mut fake = FakeHost::new();
    assert_eq!(
        cut_then_paste(&mut fake),
        ("abc".to_owned(), "abc".to_owned())
    );
    assert_eq!(fake.clipboard(), Some("abc"));
}

/// Nhỏ của Codex uclip-r6 (uclip-fix5): thứ tự lỗi đọc của `FakeHost` như rustdoc ghi: `NotAllowed` (cổng cử chỉ và focus,
/// xét lúc xin) trước `Unavailable` (clipboard tắt), rồi `TooLarge`, rồi `NotText`.
#[test]
fn fake_host_read_errors_follow_the_documented_precedence() {
    let key = PlatformEvent::key(
        Key::Named(NamedKey::Insert),
        ButtonState::Pressed,
        false,
        Modifiers::default(),
    );
    let read = |host: &mut FakeHost, event: Option<&PlatformEvent>| {
        if let Some(event) = event {
            host.begin_event(event);
        }
        host.request_clipboard_text();
        if let Some(event) = event {
            host.end_event(event);
        }
        host.take_clipboard_answer()
    };
    let mut host = FakeHost::new();
    host.set_clipboard_available(false);
    // Ngoài cử chỉ, clipboard tắt: `NotAllowed`.
    assert_eq!(read(&mut host, None), Some(Err(ClipboardError::NotAllowed)));
    // Cửa sổ mất focus, trong cử chỉ, clipboard tắt: `NotAllowed`.
    let blur = PlatformEvent::FocusChanged(false);
    host.begin_event(&blur);
    host.end_event(&blur);
    assert_eq!(
        read(&mut host, Some(&key)),
        Some(Err(ClipboardError::NotAllowed))
    );
    let focus = PlatformEvent::FocusChanged(true);
    host.begin_event(&focus);
    host.end_event(&focus);
    // Trong cử chỉ, clipboard tắt và quá giới hạn: `Unavailable`.
    host.put_clipboard("x".repeat(MAX_CLIPBOARD_TEXT_BYTES + 1));
    assert_eq!(
        read(&mut host, Some(&key)),
        Some(Err(ClipboardError::Unavailable))
    );
    // Bật lại: `TooLarge`, rồi rỗng: `NotText`.
    host.set_clipboard_available(true);
    assert_eq!(
        read(&mut host, Some(&key)),
        Some(Err(ClipboardError::TooLarge {
            len: MAX_CLIPBOARD_TEXT_BYTES + 1
        }))
    );
    host.put_clipboard("");
    assert_eq!(
        read(&mut host, Some(&key)),
        Some(Err(ClipboardError::NotText))
    );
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

/// Chép từ ô `a`, dán vào ô `b` qua `Context` (clipboard trong bộ nhớ của headless, cổng cử chỉ thật của engine); gõ thêm
/// vào `b` để vùng chọn **khác** clipboard (`chép`), rồi cắt `b` và dán lại (Codex uclip-r2: chứng minh ghi trước, đọc sau).
#[test]
fn copy_and_paste_go_through_the_real_engine_loop() {
    let ms = Duration::from_millis;
    let ctrl = |c: &str| key_events(Key::Character(c.into()), mods(true, false));
    let tab = key_events(Key::Named(NamedKey::Tab), Modifiers::default());
    let typed = PlatformEvent::TextInput("!".to_owned());
    let mut script = Vec::new();
    for (i, pair) in [
        ctrl("a"),
        ctrl("c"),
        tab,
        ctrl("v"),
        [typed.clone(), typed],
        ctrl("a"),
        ctrl("x"),
        ctrl("v"),
    ]
    .into_iter()
    .enumerate()
    {
        let at = ms(10 + 10 * i as u64);
        script.push((at, pair[0].clone()));
        // Cặp `TextInput` chỉ gửi một lần.
        if !matches!(pair[1], PlatformEvent::TextInput(_)) {
            script.push((at + ms(1), pair[1].clone()));
        }
    }
    let mut ui = UiApp::new(Form {
        a: "chép".to_owned(),
        focus_a_on_start: true,
        ..Form::default()
    })
    .with_draw(false);
    // Không bỏ qua khi thiếu font (Codex uclip-r1): một trong hai test đi qua `impl UiHost for Context`.
    let run = match run_scripted_app(&mut ui, VIEWPORT, script, ms(200)) {
        Ok(run) => run,
        Err(Error::Font(reason)) => {
            panic!("the headless engine loop needs system fonts and found none: {reason}")
        }
        Err(e) => panic!("{e}"),
    };
    assert_eq!(ui.last_error(), None);
    assert_eq!(ui.app().a, "chép");
    // Ctrl+V dán "chép" vào `b`, gõ "!", rồi Ctrl+A, Ctrl+X cắt "chép!" khi clipboard còn là "chép": engine áp lệnh ghi
    // rồi đọc lại trong cùng sự kiện, câu trả lời khớp chuỗi vừa ghi nên xoá; Ctrl+V dán lại đúng "chép!".
    assert_eq!(
        ui.app().changes,
        [
            Msg::B("chép".to_owned()),
            Msg::B("chép!".to_owned()),
            Msg::B(String::new()),
            Msg::B("chép!".to_owned()),
        ]
    );
    assert!(ui.app().answers.is_empty(), "{:?}", ui.app().answers);
    assert_eq!(ui.runtime().focused(), Some(&b()));
    println!(
        "VERIFIED: copy_and_paste_go_through_the_real_engine_loop ran {} engine events",
        run.events
    );
}

/// `App` tự cài quanh `UiApp`, như ứng dụng thật: mỗi `App::event` gọi `handle`, rồi `post` một thông điệp nếu kịch bản có
/// cho sự kiện đó (lần nhấn phím thứ `i`, hay mọi câu trả lời clipboard). Engine gộp mọi lần xin đọc của một `App::event`.
struct Wrapper<'a> {
    ui: &'a mut UiApp<Form>,
    on_press: Vec<Option<Msg>>,
    presses: usize,
    on_answer: Option<Msg>,
}

impl App for Wrapper<'_> {
    fn event(&mut self, event: PlatformEvent, ctx: &mut Context) {
        let post = match &event {
            PlatformEvent::Key {
                state: ButtonState::Pressed,
                ..
            } => {
                self.presses += 1;
                self.on_press.get(self.presses - 1).cloned().flatten()
            }
            PlatformEvent::ClipboardText(_) => self.on_answer.clone(),
            _ => None,
        };
        let scope = self.ui.handle(event, ctx);
        if let Some(message) = post {
            self.ui.post(scope, [message], ctx);
        }
    }
}

/// Chạy `Wrapper` trên vòng `headless` thật: ô `a` ("ab", có focus từ đầu) chép chính nó (Ctrl+A, Ctrl+C), End, rồi các
/// lần nhấn `presses` (phím, thông điệp `post` cùng sự kiện). Thiếu font thì đỏ, không bỏ qua.
fn run_wrapped(presses: Vec<(Key, Option<Msg>)>, on_answer: Option<Msg>) -> UiApp<Form> {
    let ms = Duration::from_millis;
    let mut keys = vec![
        (Key::Character("a".into()), mods(true, false), None),
        (Key::Character("c".into()), mods(true, false), None),
        (Key::Named(NamedKey::End), Modifiers::default(), None),
    ];
    for (key, post) in presses {
        let m = if matches!(key, Key::Character(_)) {
            mods(true, false)
        } else {
            Modifiers::default()
        };
        keys.push((key, m, post));
    }
    let mut script = InputScript::new();
    let mut on_press = Vec::new();
    for (i, (key, m, post)) in keys.into_iter().enumerate() {
        let at = ms(10 + 10 * i as u64);
        let [pressed, released] = key_events(key, m);
        script.push(at, pressed).expect("sự kiện kịch bản hợp lệ");
        script
            .push(at + ms(1), released)
            .expect("sự kiện kịch bản hợp lệ");
        on_press.push(post);
    }
    let duration = ms(10 + 10 * on_press.len() as u64 + 50);
    let mut ui = UiApp::new(Form {
        a: "ab".to_owned(),
        focus_a_on_start: true,
        ..Form::default()
    })
    .with_draw(false);
    let config = HeadlessConfig::new(VIEWPORT)
        .with_time(TimeMode::Virtual)
        .with_duration(Some(duration));
    let wrapper = Wrapper {
        ui: &mut ui,
        on_press,
        presses: 0,
        on_answer,
    };
    match HeadlessRunner::new(config)
        .with_script(script)
        .run(wrapper, |_| {})
    {
        Ok(()) => {}
        Err(Error::Font(reason)) => {
            panic!("the headless engine loop needs system fonts and found none: {reason}")
        }
        Err(e) => panic!("{e}"),
    }
    assert_eq!(ui.last_error(), None);
    ui
}

/// Nên sửa của Codex uclip-r4, trên engine thật qua `App` tự cài: một `App::event` gọi `handle` rồi `post`. (a) chỉ `handle`
/// xin (Ctrl+V của ô), (b) chỉ `post` xin (app, ở lần nhấn End), (c) cả hai: câu trả lời của sự kiện gộp tới đúng một lần,
/// đúng chỗ, và lần dán kế tiếp vẫn đúng. (d) `post` xin trong cùng `App::event` với câu trả lời: engine bỏ yêu cầu, lần dán
/// kế tiếp vẫn đúng.
#[test]
fn handle_then_post_in_one_engine_event_share_one_answer() {
    let v = || Key::Character("v".into());
    let end = || Key::Named(NamedKey::End);
    let ab = || Ok::<String, ClipboardError>("ab".to_owned());
    // (tên, các lần nhấn, post ở câu trả lời, các lần `on_change` của `a`, các câu app nhận)
    let cases = [
        (
            "a",
            vec![(v(), Some(Msg::FocusA)), (v(), None)],
            None,
            vec!["abab", "ababab"],
            vec![],
        ),
        (
            "b",
            vec![(end(), Some(Msg::AskClipboard)), (v(), None)],
            None,
            vec!["abab"],
            vec![ab()],
        ),
        (
            "c",
            vec![(v(), Some(Msg::AskClipboard)), (v(), None)],
            None,
            vec!["abab", "ababab"],
            vec![ab()],
        ),
        (
            "d",
            vec![(v(), None), (v(), None)],
            Some(Msg::AskClipboard),
            vec!["abab", "ababab"],
            vec![],
        ),
    ];
    for (name, presses, on_answer, changes, answers) in cases {
        let ui = run_wrapped(presses, on_answer);
        let want: Vec<Msg> = changes.iter().map(|s| Msg::A((*s).to_owned())).collect();
        assert_eq!(ui.app().changes, want, "({name}) các lần dán");
        assert_eq!(ui.app().answers, answers, "({name}) câu app nhận");
    }
    println!(
        "VERIFIED: handle_then_post_in_one_engine_event_share_one_answer ran 4 headless engine loops"
    );
}
