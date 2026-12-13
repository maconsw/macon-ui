//! Giao giữa U-CANVAS và U-OVERLAY: canvas nền và canvas trong modal (bảng "Đường giao sự kiện × trạng thái modal" ở
//! `changes/U-OVERLAY.md`, hàng canvas).
//!
//! Canvas nền đang focus (và hover, hay giữ capture); modal mở: canvas nền nhận đúng các thông báo mất trạng thái
//! (`CaptureLost`, `PointerLeft`, `FocusLost`, theo thứ tự của `next_transition`) rồi **không** nhận phím, chữ, IME hay sự
//! kiện con trỏ nào nữa; canvas trong modal nhận chúng bình thường. Modal đóng: focus trả về canvas nền, nó nhận
//! `FocusGained` (đời hiện tại) qua cổng giao, rồi lại nhận sự kiện. Thuần CPU: `Harness` (`FakeHost`).

use std::sync::{Arc, Mutex};

use macon_ui::app::UiCx;
use macon_ui::components::Element;
use macon_ui::engine::display_list::DisplayList;
use macon_ui::engine::geometry::{Point, Size};
use macon_ui::engine::input::{ButtonState, Key, Modifiers, PointerButton};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::WidgetId;
use macon_ui::layouts::{Insets, Length};
use macon_ui::runtime::Ui;
use macon_ui::testing::Harness;
use macon_ui::widgets::canvas::{Canvas, CanvasEvent};
use macon_ui::widgets::modal::Modal;

const VIEWPORT: Size = Size::new(400.0, 300.0);

/// `CanvasEvent` rút gọn.
#[derive(Debug, Clone, PartialEq)]
enum Ev {
    G,
    L,
    Left,
    CaptureLost,
    Press,
    Release,
    Moved,
    Secondary(ButtonState),
    Scroll,
    Key(ButtonState),
    Text,
    Preedit,
    ImeOn,
    Window(bool),
    Resized,
    Other(String),
}

fn norm(event: &CanvasEvent) -> Ev {
    match event {
        CanvasEvent::FocusGained => Ev::G,
        CanvasEvent::FocusLost => Ev::L,
        CanvasEvent::PointerLeft => Ev::Left,
        CanvasEvent::CaptureLost => Ev::CaptureLost,
        CanvasEvent::PointerButton {
            button: PointerButton::Primary,
            state: ButtonState::Pressed,
            ..
        } => Ev::Press,
        CanvasEvent::PointerButton {
            button: PointerButton::Primary,
            state: ButtonState::Released,
            ..
        } => Ev::Release,
        CanvasEvent::PointerButton { state, .. } => Ev::Secondary(*state),
        CanvasEvent::PointerMoved { .. } => Ev::Moved,
        CanvasEvent::Scroll { .. } => Ev::Scroll,
        CanvasEvent::Key { state, .. } => Ev::Key(*state),
        CanvasEvent::Text(_) => Ev::Text,
        CanvasEvent::ImePreedit { .. } => Ev::Preedit,
        CanvasEvent::ImeEnabled => Ev::ImeOn,
        CanvasEvent::WindowFocus(yes) => Ev::Window(*yes),
        CanvasEvent::Resized { .. } => Ev::Resized,
        other => Ev::Other(format!("{other:?}")),
    }
}

/// Nhật ký chung của mọi bộ nhận: (canvas, sự kiện), theo thứ tự gọi thật.
type Trace = Arc<Mutex<Vec<(char, Ev)>>>;

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Open,
    Close,
    /// Bọc canvas nền trong `Column` thay vì `Row` (cùng khóa): tổ tiên đổi loại, canvas nền bị đặt lại (đời mới).
    ResetBase,
    Focus(WidgetId),
}

/// Nền: `bar` (hàng) chứa canvas `base` 100 × 60 ở góc trên trái. Modal `dlg` (khi mở): cột `body` chứa canvas `inner`
/// 120 × 80, ở giữa cửa sổ (không chồng lên `base`).
#[derive(Debug, Default)]
struct App {
    trace: Trace,
    open: bool,
    base_in_column: bool,
}

fn canvas(trace: &Trace, name: char) -> Element<Msg> {
    let trace = Arc::clone(trace);
    let c = Canvas::new(|_| DisplayList::new()).on_event(move |event| {
        trace.lock().expect("nhật ký").push((name, norm(&event)));
        None
    });
    Element::canvas(c)
}

impl Ui for App {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Open => self.open = true,
            Msg::Close => self.open = false,
            Msg::ResetBase => self.base_in_column = true,
            Msg::Focus(_) => {}
        }
    }

    fn view(&self) -> Element<Msg> {
        let base = canvas(&self.trace, 'b')
            .with_key("base")
            .width(Length::Fixed(100.0))
            .height(Length::Fixed(60.0));
        let bar = if self.base_in_column {
            Element::column(vec![base])
        } else {
            Element::row(vec![base])
        }
        .with_key("bar")
        .padding(Insets::all(10.0));
        let mut layers = vec![bar];
        if self.open {
            let inner = canvas(&self.trace, 'i')
                .with_key("inner")
                .width(Length::Fixed(120.0))
                .height(Length::Fixed(80.0));
            let body = Element::column(vec![inner]).with_key("body");
            layers.push(Element::modal(Modal::new(body)).with_key("dlg"));
        }
        Element::stack(layers)
    }

    fn on_message(&mut self, msg: Msg, cx: &mut UiCx<'_>) {
        if let Msg::Focus(id) = &msg {
            cx.focus(id);
        }
        self.update(msg);
    }
}

fn base_id() -> WidgetId {
    WidgetId::from_keys(["bar", "base"])
}

fn inner_id() -> WidgetId {
    WidgetId::from_keys(["dlg", "body", "inner"])
}

fn center(h: &Harness<App>, id: &WidgetId) -> Point {
    let r = h.rect_of(id).expect("canvas có trong layout");
    Point::new(
        r.origin.x + r.size.width / 2.0,
        r.origin.y + r.size.height / 2.0,
    )
}

fn take(h: &Harness<App>) -> Vec<(char, Ev)> {
    std::mem::take(&mut *h.app().trace.lock().expect("nhật ký"))
}

/// Sự kiện của riêng canvas `name` trong `trace`.
fn of(trace: &[(char, Ev)], name: char) -> Vec<Ev> {
    trace
        .iter()
        .filter(|(n, _)| *n == name)
        .map(|(_, ev)| ev.clone())
        .collect()
}

fn key(c: &str, state: ButtonState) -> PlatformEvent {
    PlatformEvent::key(Key::Character(c.into()), state, false, Modifiers::default())
}

fn button(button: PointerButton, state: ButtonState, position: Point) -> PlatformEvent {
    PlatformEvent::PointerButton {
        button,
        state,
        position,
    }
}

/// Mọi loại sự kiện đầu vào mà một canvas có thể nhận, nhắm vào điểm `at` (con trỏ) và widget đang focus (phím, chữ,
/// IME).
fn every_input(h: &mut Harness<App>, at: Point) {
    h.hover(at);
    h.send(key("x", ButtonState::Pressed));
    h.send(PlatformEvent::TextInput("x".into()));
    h.send(key("x", ButtonState::Released));
    h.send(PlatformEvent::ImeEnabled);
    h.ime_preedit("à", None);
    h.type_text("độc lập");
    h.send(button(PointerButton::Primary, ButtonState::Pressed, at));
    h.send(button(PointerButton::Primary, ButtonState::Released, at));
    h.send(button(PointerButton::Secondary, ButtonState::Pressed, at));
    h.send(button(PointerButton::Secondary, ButtonState::Released, at));
    h.scroll_at(at, 1.0);
}

/// Điều mà [`every_input`] giao cho canvas đang focus và đang ở dưới con trỏ (hover từ trước).
fn every_input_delivered() -> Vec<Ev> {
    vec![
        Ev::Moved,
        Ev::Key(ButtonState::Pressed),
        Ev::Text,
        Ev::Key(ButtonState::Released),
        Ev::ImeOn,
        Ev::Preedit,
        Ev::Text,
        Ev::Press,
        Ev::Release,
        Ev::Secondary(ButtonState::Pressed),
        Ev::Secondary(ButtonState::Released),
        Ev::Scroll,
    ]
}

/// Canvas nền focus và hover; modal mở: nền nhận `PointerLeft` rồi `FocusLost` (thứ tự của `next_transition`: capture,
/// hover, focus) và từ đó không nhận gì, kể cả khi con trỏ nằm ngay trên nó (scrim che) hay phím đang tới widget focus;
/// canvas trong modal nhận focus ban đầu và mọi sự kiện. Modal đóng: nền nhận `FocusGained` (focus được trả về) qua cổng,
/// rồi lại nhận mọi sự kiện. Đột biến "cổng không kiểm phạm vi modal và `settle_*` không cắt nền" làm đỏ phần giữa;
/// "không trả focus" làm đỏ phần cuối.
#[test]
fn a_base_canvas_goes_quiet_while_a_modal_is_open_and_resumes_when_it_closes() {
    let mut h = Harness::new(App::default(), VIEWPORT);
    h.post([Msg::Focus(base_id())]);
    assert_eq!(h.focused(), Some(base_id()), "tiền đề: canvas nền focus");
    let on_base = center(&h, &base_id());
    h.hover(on_base);
    let start = take(&h);
    assert!(
        of(&start, 'b').contains(&Ev::G),
        "tiền đề: canvas nền đã nhận FocusGained: {start:?}"
    );

    // Mở modal.
    h.post([Msg::Open]);
    assert_eq!(
        h.focused(),
        Some(inner_id()),
        "modal mở: focus vào canvas trong modal"
    );
    let opened = take(&h);
    assert_eq!(
        of(&opened, 'b'),
        vec![Ev::Left, Ev::L],
        "canvas nền: rời hover, mất focus khi modal mở: {opened:?}"
    );
    assert!(
        of(&opened, 'i').contains(&Ev::G),
        "canvas trong modal nhận FocusGained: {opened:?}"
    );

    // Mọi sự kiện nhắm vào canvas nền (con trỏ trên nó, phím tới widget đang focus) khi modal mở.
    every_input(&mut h, on_base);
    let blocked = take(&h);
    assert_eq!(
        of(&blocked, 'b'),
        Vec::<Ev>::new(),
        "canvas nền không nhận phím, chữ, IME hay con trỏ khi modal mở: {blocked:?}"
    );
    // Phím, chữ, IME tới canvas trong modal (đang focus); con trỏ ở trên scrim, không tới nó.
    assert_eq!(
        of(&blocked, 'i'),
        vec![
            Ev::Key(ButtonState::Pressed),
            Ev::Text,
            Ev::Key(ButtonState::Released),
            Ev::ImeOn,
            Ev::Preedit,
            Ev::Text,
        ],
        "canvas trong modal nhận phím, chữ, IME: {blocked:?}"
    );

    // Canvas trong modal nhận cả sự kiện con trỏ trên nó.
    let on_inner = center(&h, &inner_id());
    h.hover(on_inner);
    take(&h);
    every_input(&mut h, on_inner);
    let inside = take(&h);
    assert_eq!(
        of(&inside, 'i'),
        every_input_delivered(),
        "canvas trong modal nhận mọi sự kiện như canvas thường: {inside:?}"
    );
    assert_eq!(of(&inside, 'b'), Vec::<Ev>::new(), "nền vẫn im: {inside:?}");

    // Đóng modal: focus trả về canvas nền, nó nhận `FocusGained` của đời hiện tại.
    h.hover(on_base);
    take(&h);
    h.post([Msg::Close]);
    assert_eq!(
        h.focused(),
        Some(base_id()),
        "modal đóng: focus trả về canvas nền"
    );
    let closed = take(&h);
    let base_after = of(&closed, 'b');
    assert_eq!(
        base_after.iter().filter(|ev| **ev == Ev::G).count(),
        1,
        "canvas nền nhận đúng một FocusGained khi modal đóng: {closed:?}"
    );
    assert!(
        !base_after.contains(&Ev::L),
        "không FocusLost thừa: {closed:?}"
    );

    // Lại nhận mọi sự kiện.
    every_input(&mut h, on_base);
    let resumed = take(&h);
    assert_eq!(
        of(&resumed, 'b'),
        every_input_delivered(),
        "canvas nền lại nhận mọi sự kiện sau khi modal đóng: {resumed:?}"
    );
}

/// Canvas nền đang giữ capture (nút chính đang nhấn trên nó) khi modal mở: capture bị huỷ (chính sách của bảng
/// overlay: chủ capture ra ngoài phạm vi modal thì mất capture), canvas nhận `CaptureLost` rồi `PointerLeft`, `FocusLost`;
/// lần nhả tới sau không tới nó, kể cả khi nhả ngay trên nó.
#[test]
fn a_base_canvas_holding_the_pointer_loses_capture_when_a_modal_opens() {
    let mut h = Harness::new(App::default(), VIEWPORT);
    let on_base = center(&h, &base_id());
    h.hover(on_base);
    h.send(button(
        PointerButton::Primary,
        ButtonState::Pressed,
        on_base,
    ));
    assert_eq!(
        h.focused(),
        Some(base_id()),
        "tiền đề: nhấn focus canvas nền"
    );
    let pressed = take(&h);
    assert!(
        of(&pressed, 'b').contains(&Ev::Press),
        "tiền đề: canvas nền nhận lần nhấn: {pressed:?}"
    );

    h.post([Msg::Open]);
    let opened = take(&h);
    assert_eq!(
        of(&opened, 'b'),
        vec![Ev::CaptureLost, Ev::Left, Ev::L],
        "modal mở khi đang nhấn: nền mất capture, hover, focus: {opened:?}"
    );

    h.send(button(
        PointerButton::Primary,
        ButtonState::Released,
        on_base,
    ));
    h.send(PlatformEvent::PointerMoved { position: on_base });
    let after = take(&h);
    assert_eq!(
        of(&after, 'b'),
        Vec::<Ev>::new(),
        "lần nhả và lần rê sau đó không tới canvas nền: {after:?}"
    );
}

/// Cửa sổ mất/nhận focus khi modal mở: `WindowFocus` tới canvas đang focus (trong modal), không tới canvas nền.
#[test]
fn window_focus_reaches_the_modal_canvas_not_the_base_one() {
    let mut h = Harness::new(App::default(), VIEWPORT);
    h.post([Msg::Focus(base_id())]);
    h.post([Msg::Open]);
    take(&h);
    h.window_focus(false);
    h.window_focus(true);
    let trace = take(&h);
    assert_eq!(of(&trace, 'b'), Vec::<Ev>::new(), "nền im: {trace:?}");
    assert_eq!(
        of(&trace, 'i'),
        vec![Ev::Window(false), Ev::Window(true)],
        "canvas trong modal nhận WindowFocus: {trace:?}"
    );
}

/// Canvas nền bị đặt lại (tổ tiên đổi loại: đời mới cùng id) trong lúc modal mở: ký ức focus của nền trỏ tới đời cũ bị
/// quên, nên khi modal đóng không ai nhận focus và đời mới **không** nhận `FocusGained` (nó chưa từng được focus); đời cũ
/// đã nhận `FocusLost` lúc modal mở và không nhận gì thêm.
#[test]
fn a_base_canvas_reset_under_the_modal_does_not_get_focus_back() {
    let mut h = Harness::new(App::default(), VIEWPORT);
    h.post([Msg::Focus(base_id())]);
    h.post([Msg::Open]);
    take(&h);
    h.post([Msg::ResetBase]);
    let reset = take(&h);
    assert!(
        !of(&reset, 'b').contains(&Ev::G),
        "đặt lại dưới modal không trao focus: {reset:?}"
    );
    h.post([Msg::Close]);
    assert_eq!(h.focused(), None, "ký ức trỏ tới đời đã kết thúc bị quên");
    let closed = take(&h);
    assert!(
        !of(&closed, 'b').contains(&Ev::G),
        "đời mới của canvas nền không nhận FocusGained: {closed:?}"
    );
}
