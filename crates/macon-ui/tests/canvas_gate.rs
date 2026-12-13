//! Cổng giao duy nhất tới canvas (Codex canvas-r6): thứ tự **gọi** bộ nhận so với `Ui::on_message`, cho mọi loại sự kiện
//! đầu vào, và thứ tự vẽ → `draw` → `Resized` của một khung.
//!
//! Bộ nhận và `on_message` cùng ghi vào một nhật ký chung (`Arc<Mutex<..>>`, như app thật chia sẻ trạng thái với bộ nhận
//! của nó), nên test thấy thứ tự gọi thật chứ không chỉ thứ tự thông điệp. Quy tắc (bảng "Cổng giao" ở
//! `changes/U-CANVAS.md`): mỗi lần giao, (a) mọi chuyển trạng thái đang chờ được giao **từng cái**, mỗi cái rồi
//! `on_message` của nó ngay, tới khi ổn định; (b) đích được tính lại theo trạng thái lúc đó; (c) bộ nhận được gọi.
//!
//! Kịch bản chung: canvas A đang focus; một bước làm focus sang B; `on_message` của `FocusGained(B)` chuyển focus sang C.
//! Phím, chữ, IME tới C (đích theo focus lúc giao); sự kiện con trỏ tới canvas mà quy tắc con trỏ chọn (chủ capture, đích
//! hover, điểm), không theo focus, nhưng chỉ **sau** khi cả dãy chuyển trạng thái đó đã qua `on_message`.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use macon_ui::app::{UiApp, UiCx, UiHost};
use macon_ui::components::Element;
use macon_ui::engine::Error;
use macon_ui::engine::display_list::DisplayList;
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::input::{ButtonState, CursorIcon, Key, Modifiers, PointerButton};
use macon_ui::engine::platform::{PlatformEvent, RedrawMode};
use macon_ui::engine::scheduler::{Proxy, TimerId};
use macon_ui::engine::text::TextStyle;
use macon_ui::id::WidgetId;
use macon_ui::layouts::{Insets, Length};
use macon_ui::runtime::{EventFlow, KeyPress, Ui};
use macon_ui::testing::{FakeHost, Harness};
use macon_ui::widgets::canvas::{Canvas, CanvasEvent};

const VIEWPORT: Size = Size::new(300.0, 100.0);

/// `CanvasEvent` rút gọn (toạ độ, cỡ, phím cụ thể có test riêng ở `tests/canvas.rs`).
#[derive(Debug, Clone, PartialEq)]
enum Ev {
    G,
    L,
    Left,
    CaptureLost,
    Press(u8),
    Release(u8),
    Moved,
    Secondary(ButtonState),
    Scroll,
    Key(ButtonState),
    Text,
    Preedit,
    ImeOn,
    ImeOff,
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
            click_count,
            ..
        } => Ev::Press(*click_count),
        CanvasEvent::PointerButton {
            button: PointerButton::Primary,
            state: ButtonState::Released,
            click_count,
            ..
        } => Ev::Release(*click_count),
        CanvasEvent::PointerButton { state, .. } => Ev::Secondary(*state),
        CanvasEvent::PointerMoved { .. } => Ev::Moved,
        CanvasEvent::Scroll { .. } => Ev::Scroll,
        CanvasEvent::Key { state, .. } => Ev::Key(*state),
        CanvasEvent::Text(_) => Ev::Text,
        CanvasEvent::ImePreedit { .. } => Ev::Preedit,
        CanvasEvent::ImeEnabled => Ev::ImeOn,
        CanvasEvent::ImeDisabled => Ev::ImeOff,
        CanvasEvent::WindowFocus(yes) => Ev::Window(*yes),
        CanvasEvent::Resized { .. } => Ev::Resized,
        other => Ev::Other(format!("{other:?}")),
    }
}

/// Một lần gọi, theo thứ tự thật.
#[derive(Debug, Clone, PartialEq)]
enum Call {
    /// Bộ nhận của canvas `name` được gọi với sự kiện.
    Receiver(char, Ev),
    /// `on_message` bắt đầu với thông điệp mà bộ nhận của `name` trả.
    Update(char, Ev),
    /// Painter của canvas chạy (chỉ test `Resized`).
    Paint,
    /// `UiHost::draw` (chỉ test `Resized`).
    Draw,
}

type Trace = Arc<Mutex<Vec<Call>>>;

fn record(trace: &Trace, call: Call) {
    trace.lock().expect("nhật ký").push(call);
}

fn take(trace: &Trace) -> Vec<Call> {
    std::mem::take(&mut *trace.lock().expect("nhật ký"))
}

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Canvas(char, CanvasEvent),
    Focus(char),
}

fn id(name: char) -> WidgetId {
    WidgetId::from_keys([name.to_string()])
}

/// Ba canvas A, B, C trên một hàng. `on_key` của phím `b` focus B rồi `Continue`; `on_message` của `FocusGained(B)` focus C.
#[derive(Debug, Default)]
struct Gate {
    trace: Trace,
}

impl Ui for Gate {
    type Msg = Msg;

    fn update(&mut self, _msg: Msg) {}

    fn view(&self) -> Element<Msg> {
        let cells = ['a', 'b', 'c']
            .into_iter()
            .map(|name| {
                let trace = Arc::clone(&self.trace);
                let canvas = Canvas::new(|_| DisplayList::new()).on_event(move |event| {
                    record(&trace, Call::Receiver(name, norm(&event)));
                    Some(Msg::Canvas(name, event))
                });
                Element::canvas(canvas)
                    .with_key(name.to_string())
                    .width(Length::Fixed(80.0))
                    .height(Length::Fixed(40.0))
            })
            .collect();
        Element::row(cells).padding(Insets::all(10.0)).gap(10.0)
    }

    fn on_key(&mut self, key: &KeyPress, cx: &mut UiCx<'_>) -> EventFlow {
        if key.key == Key::Character("b".into()) && !key.repeat {
            cx.focus(&id('b'));
        }
        EventFlow::Continue
    }

    fn on_message(&mut self, msg: Msg, cx: &mut UiCx<'_>) {
        match msg {
            Msg::Canvas(name, event) => {
                record(&self.trace, Call::Update(name, norm(&event)));
                if name == 'b' && event == CanvasEvent::FocusGained {
                    cx.focus(&id('c'));
                }
            }
            Msg::Focus(name) => {
                cx.focus(&id(name));
            }
        }
    }
}

fn center(h: &Harness<Gate>, name: char) -> Point {
    let r = h.rect_of(&id(name)).expect("canvas");
    Point::new(
        r.origin.x + r.size.width / 2.0,
        r.origin.y + r.size.height / 2.0,
    )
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

/// Loại sự kiện đầu vào được giao (hàng của bảng "Cổng giao").
#[derive(Debug, Clone, Copy)]
enum Input {
    /// Lần nhấn phím `b`: `on_key` focus B (cùng sự kiện).
    KeyPress,
    /// Lần nhả của phím đó (đi theo đích lần nhấn).
    KeyRelease,
    /// `TextInput` đi kèm lần nhấn phím `b` (đi theo đích lần nhấn).
    TextWithKey,
    /// Văn bản độc lập (focus sang B ở `post` ngay trước).
    Text,
    ImePreedit,
    ImeEnabled,
    ImeDisabled,
    /// Nhấn nút chính trên B: lần nhấn focus B (cùng sự kiện).
    PointerPress,
    /// Nhả nút chính trên B sau lần nhấn đó.
    PointerRelease,
    /// Kéo: nhấn trên B rồi rê sang C (B giữ capture).
    PointerMoved,
    /// Nút phụ trên A (focus sang B ở `post` ngay trước).
    Secondary,
    /// Cuộn trên A (focus sang B ở `post` ngay trước).
    Scroll,
    /// Nhấn trên B rồi cửa sổ mất focus: `CaptureLost` cho B, `WindowFocus(false)` cho canvas đang focus.
    WindowFocusLost,
}

/// Chạy một hàng: A focus, xoá nhật ký, rồi các sự kiện của hàng. Trả nhật ký gọi.
fn run(input: Input) -> Vec<Call> {
    let mut h = Harness::new(Gate::default(), VIEWPORT);
    h.post([Msg::Focus('a')]);
    assert_eq!(h.focused(), Some(id('a')), "tiền đề: A focus");
    let trace = Arc::clone(&h.app().trace);
    take(&trace);
    let (a, b, c) = (center(&h, 'a'), center(&h, 'b'), center(&h, 'c'));
    let press_b = button(PointerButton::Primary, ButtonState::Pressed, b);
    let focus_b = |h: &mut Harness<Gate>| {
        h.post([Msg::Focus('b')]);
    };
    match input {
        Input::KeyPress => {
            h.send(key("b", ButtonState::Pressed));
        }
        Input::KeyRelease => {
            h.send(key("b", ButtonState::Pressed));
            h.send(key("b", ButtonState::Released));
        }
        Input::TextWithKey => {
            h.send(key("b", ButtonState::Pressed));
            h.send(PlatformEvent::TextInput("b".into()));
        }
        Input::Text => {
            focus_b(&mut h);
            h.send(PlatformEvent::TextInput("x".into()));
        }
        Input::ImePreedit => {
            focus_b(&mut h);
            h.send(PlatformEvent::ImePreedit {
                text: "à".into(),
                cursor: None,
            });
        }
        Input::ImeEnabled => {
            focus_b(&mut h);
            h.send(PlatformEvent::ImeEnabled);
        }
        Input::ImeDisabled => {
            focus_b(&mut h);
            h.send(PlatformEvent::ImeDisabled);
        }
        Input::PointerPress => {
            h.send(press_b);
        }
        Input::PointerRelease => {
            h.send(press_b);
            h.send(button(PointerButton::Primary, ButtonState::Released, b));
        }
        Input::PointerMoved => {
            h.send(press_b);
            h.send(PlatformEvent::PointerMoved { position: c });
        }
        Input::Secondary => {
            focus_b(&mut h);
            h.send(button(PointerButton::Secondary, ButtonState::Pressed, a));
        }
        Input::Scroll => {
            focus_b(&mut h);
            h.scroll_at(a, 1.0);
        }
        Input::WindowFocusLost => {
            h.send(press_b);
            h.send(PlatformEvent::FocusChanged(false));
        }
    }
    take(&trace)
}

/// Dãy (canvas, sự kiện) mà bộ nhận nhận, thành nhật ký gọi mong đợi: mỗi lần gọi bộ nhận **ngay sau** là `on_message`
/// của nó, trước lần gọi kế.
fn alternating(expected: &[(char, Ev)]) -> Vec<Call> {
    expected
        .iter()
        .flat_map(|(name, ev)| {
            [
                Call::Receiver(*name, ev.clone()),
                Call::Update(*name, ev.clone()),
            ]
        })
        .collect()
}

/// Mỗi loại sự kiện đầu vào đi qua cổng: dãy chuyển trạng thái "A mất, B nhận, `on_message` chuyển sang C" được giao
/// trọn (mỗi cái rồi `on_message` của nó) **trước** khi bộ nhận được gọi cho sự kiện hiện tại, và sự kiện tới đích tính
/// lúc giao. Đột biến "giao thẳng ở đường chuột" (bộ nhận của lần nhấn được gọi lúc định tuyến, trước `on_message` của
/// `FocusGained`) làm đỏ các hàng con trỏ; "giao chuyển trạng thái theo lô" làm đỏ mọi hàng.
#[test]
fn every_input_reaches_its_canvas_only_after_the_focus_chain_it_caused_has_run() {
    use ButtonState::{Pressed, Released};
    // A focus → B (bước của hàng) → `on_message(FocusGained(B))` focus C.
    let chain = [('a', Ev::L), ('b', Ev::G), ('b', Ev::L), ('c', Ev::G)];
    let cases: [(Input, Vec<(char, Ev)>); 13] = [
        (Input::KeyPress, vec![('c', Ev::Key(Pressed))]),
        (
            Input::KeyRelease,
            vec![('c', Ev::Key(Pressed)), ('c', Ev::Key(Released))],
        ),
        (
            Input::TextWithKey,
            vec![('c', Ev::Key(Pressed)), ('c', Ev::Text)],
        ),
        (Input::Text, vec![('c', Ev::Text)]),
        (Input::ImePreedit, vec![('c', Ev::Preedit)]),
        (Input::ImeEnabled, vec![('c', Ev::ImeOn)]),
        (Input::ImeDisabled, vec![('c', Ev::ImeOff)]),
        // Con trỏ: tới canvas được nhấn (chủ capture), dù focus đã sang C.
        (Input::PointerPress, vec![('b', Ev::Press(1))]),
        (
            Input::PointerRelease,
            vec![('b', Ev::Press(1)), ('b', Ev::Release(1))],
        ),
        // Rê sang C khi B giữ capture: hover rời B (`PointerLeft`, chuyển trạng thái, giao trước), rồi `PointerMoved` tới
        // chủ capture B.
        (
            Input::PointerMoved,
            vec![('b', Ev::Press(1)), ('b', Ev::Left), ('b', Ev::Moved)],
        ),
        // Nút phụ và cuộn: tới canvas dưới con trỏ (A), không theo focus.
        (Input::Secondary, vec![('a', Ev::Secondary(Pressed))]),
        (Input::Scroll, vec![('a', Ev::Scroll)]),
        // Mất focus cửa sổ: `CaptureLost` (chuyển trạng thái, bước settle của cổng) rồi `WindowFocus` cho canvas đang
        // focus lúc giao (C).
        (
            Input::WindowFocusLost,
            vec![
                ('b', Ev::Press(1)),
                ('b', Ev::CaptureLost),
                ('c', Ev::Window(false)),
            ],
        ),
    ];
    for (input, tail) in cases {
        let mut want: Vec<(char, Ev)> = chain.to_vec();
        want.extend(tail);
        assert_eq!(run(input), alternating(&want), "hàng {input:?}");
    }
}

/// Codex canvas-r6 (chặn), viết tường minh: lần nhấn chuột focus B, `on_message` của `FocusGained(B)` chuyển focus sang
/// C. Bộ nhận của B nhận lần nhấn **sau** khi `on_message` của `FocusGained(B)` (và của `FocusLost(B)`, `FocusGained(C)`
/// mà nó gây ra) đã chạy; lúc đó trạng thái chia sẻ đã thấy focus ở C.
#[test]
fn a_pointer_press_reaches_its_receiver_after_on_message_of_the_focus_gained_it_caused() {
    let calls = run(Input::PointerPress);
    let press = calls
        .iter()
        .position(|c| *c == Call::Receiver('b', Ev::Press(1)))
        .expect("B nhận lần nhấn");
    let gained_c = calls
        .iter()
        .position(|c| *c == Call::Update('c', Ev::G))
        .expect("on_message của FocusGained(C)");
    assert!(gained_c < press, "{calls:?}");
}

// ---------------------------------------------------------------------------------------------
// `Resized` sau khi vẽ (Codex canvas-r6, nên sửa)
// ---------------------------------------------------------------------------------------------

/// Một canvas phủ cửa sổ; painter ghi `Paint`, bộ nhận và `on_message` ghi như trên.
#[derive(Debug, Default)]
struct Sizing {
    trace: Trace,
}

impl Ui for Sizing {
    type Msg = Msg;

    fn update(&mut self, _msg: Msg) {}

    fn view(&self) -> Element<Msg> {
        let paint = Arc::clone(&self.trace);
        let events = Arc::clone(&self.trace);
        let canvas = Canvas::new(move |_| {
            record(&paint, Call::Paint);
            DisplayList::new()
        })
        .on_event(move |event| {
            record(&events, Call::Receiver('s', norm(&event)));
            Some(Msg::Canvas('s', event))
        });
        Element::canvas(canvas).with_key("s")
    }

    fn on_message(&mut self, msg: Msg, _cx: &mut UiCx<'_>) {
        if let Msg::Canvas(name, event) = msg {
            record(&self.trace, Call::Update(name, norm(&event)));
        }
    }
}

/// `FakeHost` ghi `draw` vào nhật ký chung.
struct DrawLog {
    inner: FakeHost,
    trace: Trace,
}

impl UiHost for DrawLog {
    fn measure_text(&mut self, text: &str, style: &TextStyle) -> Size {
        self.inner.measure_text(text, style)
    }
    fn request_redraw(&mut self) {
        self.inner.request_redraw();
    }
    fn request_redraw_after(&mut self, delay: Duration) -> Result<TimerId, Error> {
        self.inner.request_redraw_after(delay)
    }
    fn set_timer_after(&mut self, delay: Duration) -> Result<TimerId, Error> {
        self.inner.set_timer_after(delay)
    }
    fn cancel_timer(&mut self, id: TimerId) -> bool {
        self.inner.cancel_timer(id)
    }
    fn set_redraw_mode(&mut self, mode: RedrawMode) {
        self.inner.set_redraw_mode(mode);
    }
    fn draw(&mut self, list: DisplayList) {
        record(&self.trace, Call::Draw);
        self.inner.draw(list);
    }
    fn set_cursor(&mut self, icon: CursorIcon) {
        self.inner.set_cursor(icon);
    }
    fn set_ime_cursor_area(&mut self, area: Rect) -> Result<(), Error> {
        self.inner.set_ime_cursor_area(area)
    }
    fn proxy(&self) -> Option<Proxy> {
        self.inner.proxy()
    }
    fn exit(&mut self) {
        self.inner.exit();
    }
}

/// `Resized` của một khung được giao **sau** khi khung đó được vẽ (painter chạy, rồi `draw`), trong cùng
/// `RedrawRequested` (trước khung kế): lần đầu, và khi cỡ đổi. Trước r6 bộ nhận nhận `Resized` lúc dựng khung, trước cả
/// painter.
#[test]
fn resized_is_delivered_after_the_frame_is_painted_and_drawn() {
    let app = Sizing::default();
    let trace = Arc::clone(&app.trace);
    let mut ui = UiApp::new(app);
    let mut host = DrawLog {
        inner: FakeHost::new(),
        trace: Arc::clone(&trace),
    };
    let want = [
        Call::Paint,
        Call::Draw,
        Call::Receiver('s', Ev::Resized),
        Call::Update('s', Ev::Resized),
    ];
    for size in [VIEWPORT, Size::new(400.0, 150.0)] {
        ui.handle(
            PlatformEvent::Resized {
                size,
                scale_factor: 1.0,
            },
            &mut host,
        );
        assert!(
            take(&trace).is_empty(),
            "Resized của cửa sổ chưa dựng khung"
        );
        ui.handle(PlatformEvent::RedrawRequested, &mut host);
        assert_eq!(take(&trace), want, "cỡ {size:?}");
    }
    // Khung kế (thông điệp `Resized` xin nó): cỡ không đổi, không gì được giao lại.
    ui.handle(PlatformEvent::RedrawRequested, &mut host);
    assert!(
        !take(&trace)
            .iter()
            .any(|c| matches!(c, Call::Receiver(_, Ev::Resized))),
        "Resized chỉ một lần mỗi cỡ"
    );
}
