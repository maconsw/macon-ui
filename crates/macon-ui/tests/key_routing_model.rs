//! Test mô hình tham chiếu cho định tuyến phím, văn bản và focus đang chờ (máy trạng thái `crate::keyboard`).
//!
//! Sinh ngẫu nhiên (PRNG tự viết, hạt giống cố định, [`SCENARIOS`] kịch bản) các chuỗi nhấn, lặp, nhả (kể cả
//! nhả lạc và nhấn lại khi lần nhả bị mất, và lần lặp/nhả mang phím logic khác lần nhấn trên cùng phím vật lý:
//! `"!"` rồi `"1"` khi Shift đổi giữa chừng), `TextInput` đi kèm phím hay độc lập, nhấp, `UiCx::{focus,
//! focus_next, blur}`, thêm/bớt widget, dựng lại khung và mất focus cửa sổ; chạy trên `UiApp` + `FakeHost` (khung
//! chỉ được dựng khi kịch bản gửi `RedrawRequested`, như engine gộp khung) và so từng bước với một mô hình đơn
//! giản viết lại từ quy tắc ở `//!` của `dispatch`/`keyboard`, không dùng mã của crate:
//!
//! - nhật ký sự kiện phím/văn bản mà app nhận (cùng `UiCx::event_target`) phải đúng như mô hình;
//! - widget đang focus phải đúng như mô hình (focus không tự nhảy, yêu cầu đang chờ bị huỷ đúng lúc);
//! - bất biến độc lập với mô hình: lần lặp hay lần nhả nào tới app thì lần nhấn tương ứng đã tới app, tới
//!   đúng widget đó.
//!
//! Lỗi in số kịch bản và toàn bộ các bước đã chạy để tái hiện.

use std::collections::HashMap;

use macon_ui::app::{EventScope, UiApp, UiCx};
use macon_ui::components::{Element, KeyCapture};
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::input::{ButtonState, Key, Modifiers, NamedKey, PhysicalKey, PointerButton};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::WidgetId;
use macon_ui::layouts::Length;
use macon_ui::runtime::{EventFlow, KeyPress, Ui};
use macon_ui::testing::FakeHost;

/// Số kịch bản và số bước mỗi kịch bản.
const SCENARIOS: u64 = 600;
const STEPS: usize = 60;
const SEED: u64 = 0x6b65_795f_726f_7574; // "key_rout"

const VIEWPORT: Size = Size {
    width: 400.0,
    height: 300.0,
};

// ---------------------------------------------------------------------------------------------
// PRNG (SplitMix64): đủ cho sinh kịch bản, không phụ thuộc crate ngoài.
// ---------------------------------------------------------------------------------------------

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        // `n` nhỏ (vài chục): lệch modulo không đáng kể cho mục đích này.
        usize::try_from(self.next() % n as u64).expect("n nhỏ")
    }

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }

    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())]
    }
}

// ---------------------------------------------------------------------------------------------
// App thử
// ---------------------------------------------------------------------------------------------

/// Widget của cây: ba "terminal" (app đóng vai: focus được, giữ mọi phím) và hai nút. `t2` và `g` có thể bị
/// bớt/thêm; `g` vắng mặt lúc đầu (đích của `UiCx::focus` cho widget chưa có).
const T1: &str = "t1";
const B1: &str = "b1";
const G: &str = "g";
const T2: &str = "t2";
const B2: &str = "b2";
const ORDER: [&str; 5] = [T1, B1, G, T2, B2];

fn is_terminal(name: &str) -> bool {
    matches!(name, "t1" | "t2" | "g")
}

fn wid(name: &str) -> WidgetId {
    WidgetId::from_keys([name])
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Msg {
    /// Nút `b1`: không làm gì ngoài phát thông điệp.
    Plain,
    /// Nút `b2`: `cx.focus(g)` (đang chờ nếu `g` chưa có).
    FocusG,
    /// `cx.focus(id)` từ app.
    Focus(&'static str),
    Next,
    Blur,
}

struct App {
    /// Trạng thái app mong muốn: `t2` và `g` có trong cây không (áp dụng ở lần dựng khung kế tiếp).
    t2: bool,
    g: bool,
    /// Sự kiện phím/văn bản app nhận ở `on_platform_event`, cùng `cx.event_target()`.
    log: Vec<(String, Option<WidgetId>)>,
}

fn term(name: &'static str) -> Element<Msg> {
    Element::panel(vec![])
        .with_key(name)
        .width(Length::Fixed(80.0))
        .height(Length::Fixed(40.0))
        .focusable(true)
        .key_capture(KeyCapture::ALL)
}

fn describe(event: &PlatformEvent) -> Option<String> {
    Some(match event {
        PlatformEvent::Key { key, state, .. } => format!(
            "key:{}:{}",
            key_name(key),
            if *state == ButtonState::Pressed {
                "down"
            } else {
                "up"
            }
        ),
        PlatformEvent::TextInput(s) => format!("text:{s}"),
        _ => return None,
    })
}

fn key_name(key: &Key) -> String {
    match key {
        Key::Named(n) => format!("{n:?}"),
        Key::Character(c) => c.to_lowercase(),
        _ => "?".into(),
    }
}

impl Ui for App {
    type Msg = Msg;

    fn update(&mut self, _msg: Msg) {}

    fn view(&self) -> Element<Msg> {
        let mut children = vec![term(T1), Element::button("b1", Msg::Plain).with_key(B1)];
        if self.g {
            children.push(term(G));
        }
        if self.t2 {
            children.push(term(T2));
        }
        children.push(Element::button("b2", Msg::FocusG).with_key(B2));
        Element::column(children)
    }

    fn on_message(&mut self, msg: Msg, cx: &mut UiCx<'_>) {
        match msg {
            Msg::Plain => {}
            Msg::FocusG => {
                cx.focus(&wid(G));
            }
            Msg::Focus(name) => {
                cx.focus(&wid(name));
            }
            Msg::Next => cx.focus_next(),
            Msg::Blur => cx.blur(),
        }
    }

    /// Phím tắt cấp app: `Ctrl+K` (cả lần lặp).
    fn on_key(&mut self, key: &KeyPress, _cx: &mut UiCx<'_>) -> EventFlow {
        if key.modifiers.ctrl && key.key == Key::Character("k".into()) {
            EventFlow::Handled
        } else {
            EventFlow::Continue
        }
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
        if let Some(line) = describe(event) {
            self.log.push((line, cx.event_target().cloned()));
        }
        EventFlow::Continue
    }
}

// ---------------------------------------------------------------------------------------------
// Bước của kịch bản
// ---------------------------------------------------------------------------------------------

/// Một sự kiện phím của kịch bản: phím logic cùng phím vật lý của nó. Hai biến thể có thể là **cùng một phím
/// vật lý** ([`TestKey::phys`]): `Bang` (`"!"`, Shift giữ) và `One` (`"1"`) đều là `Digit1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum TestKey {
    A,
    Space,
    Tab,
    Enter,
    /// `Ctrl+K`: phím tắt app nuốt.
    CtrlK,
    /// `Shift+1`: `"!"` ở `Digit1`.
    Bang,
    /// `"1"` ở `Digit1` (không Shift).
    One,
    /// Phím `Unidentified` có mã quét 57.
    U57,
    /// Phím `Unidentified` có mã quét 58.
    U58,
    /// `"ж"` ở `Unidentified(0)` (không có mã quét): chỉ phân biệt được bằng phím logic.
    Zhe,
    /// `"ф"` ở `Unidentified(0)`.
    Ef,
}

const KEYS: [TestKey; 11] = [
    TestKey::A,
    TestKey::Space,
    TestKey::Tab,
    TestKey::Enter,
    TestKey::CtrlK,
    TestKey::Bang,
    TestKey::One,
    TestKey::U57,
    TestKey::U58,
    TestKey::Zhe,
    TestKey::Ef,
];

impl TestKey {
    fn key(self) -> Key {
        match self {
            TestKey::A => Key::Character("a".into()),
            TestKey::Space => Key::Named(NamedKey::Space),
            TestKey::Tab => Key::Named(NamedKey::Tab),
            TestKey::Enter => Key::Named(NamedKey::Enter),
            TestKey::CtrlK => Key::Character("k".into()),
            TestKey::Bang => Key::Character("!".into()),
            TestKey::One => Key::Character("1".into()),
            TestKey::U57 | TestKey::U58 => Key::Unidentified,
            TestKey::Zhe => Key::Character("ж".into()),
            TestKey::Ef => Key::Character("ф".into()),
        }
    }

    fn physical(self) -> PhysicalKey {
        match self {
            TestKey::A => PhysicalKey::KeyA,
            TestKey::Space => PhysicalKey::Space,
            TestKey::Tab => PhysicalKey::Tab,
            TestKey::Enter => PhysicalKey::Enter,
            TestKey::CtrlK => PhysicalKey::KeyK,
            TestKey::Bang | TestKey::One => PhysicalKey::Digit1,
            TestKey::U57 => PhysicalKey::Unidentified(57),
            TestKey::U58 => PhysicalKey::Unidentified(58),
            TestKey::Zhe | TestKey::Ef => PhysicalKey::Unidentified(0),
        }
    }

    /// Định danh phím mà mô hình dùng để ghép nhấn/lặp/nhả (viết lại từ quy tắc, không dùng mã của crate):
    /// phím vật lý, trừ `Unidentified(0)` thì thêm phím logic. `Bang` và `One` là một phím.
    fn phys(self) -> TestKey {
        match self {
            TestKey::Bang => TestKey::One,
            other => other,
        }
    }

    // Không dựng `Modifiers` bằng literal (struct có thể mở rộng ở engine).
    #[allow(clippy::field_reassign_with_default)]
    fn modifiers(self) -> Modifiers {
        let mut m = Modifiers::default();
        m.ctrl = self == TestKey::CtrlK;
        m.shift = self == TestKey::Bang;
        m
    }

    /// Chữ mà engine phát kèm lần nhấn (bộ lọc `key_text`: không có cho phím có tên trừ Space, không có khi
    /// kèm Ctrl). Phím `Unidentified` có thể ra chữ (phím lạ có chữ).
    fn text(self) -> Option<&'static str> {
        match self {
            TestKey::A => Some("a"),
            TestKey::Space => Some(" "),
            TestKey::Bang => Some("!"),
            TestKey::One => Some("1"),
            TestKey::U57 | TestKey::U58 => Some("ß"),
            TestKey::Zhe => Some("ж"),
            TestKey::Ef => Some("ф"),
            TestKey::Tab | TestKey::Enter | TestKey::CtrlK => None,
        }
    }

    fn name(self) -> String {
        key_name(&self.key())
    }
}

#[derive(Debug, Clone, Copy)]
enum Step {
    /// Lần nhấn (không lặp). `with_text`: engine có phát `TextInput` ngay sau không (phím có thể sinh chữ mà
    /// không ra chữ: phím chết, chữ bị bộ lọc trùng IME của engine bỏ).
    Press(TestKey, bool),
    Repeat(TestKey, bool),
    Release(TestKey),
    /// `TextInput` độc lập (dán, IME chốt chữ).
    Text,
    /// Nhấp vào widget (đang có trong khung đã dựng) hoặc chỗ trống (`None`).
    Click(Option<&'static str>),
    Post(Msg),
    /// Thêm/bớt `t2` hay `g` trong `view` (chưa dựng khung).
    Toggle(&'static str),
    /// Dựng lại khung (`RedrawRequested` với `view` đã đổi).
    Rebuild,
    WindowFocus(bool),
}

/// Kết quả của một lần nhấn/lặp theo mô hình.
#[derive(Debug, Clone, PartialEq)]
enum Dest {
    Forward(&'static str),
    /// Mọi đích không chuyển tiếp (nút, app, điều hướng, không ai, đích đã bị xoá).
    Swallowed,
    /// Tab đã điều hướng: lần lặp điều hướng tiếp.
    Navigation,
}

// ---------------------------------------------------------------------------------------------
// Mô hình tham chiếu
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct Model {
    want_t2: bool,
    want_g: bool,
    /// Widget của khung đã dựng gần nhất, theo thứ tự cây (mọi widget đều focus được).
    built: Vec<&'static str>,
    focus: Option<&'static str>,
    pending: Option<&'static str>,
    /// Theo [`TestKey::phys`]: đích của lần nhấn và phím logic của nó.
    held: HashMap<TestKey, (Dest, TestKey)>,
    /// Số lần nhả được chuyển tiếp mà phím logic khác lần nhấn (Shift đổi giữa chừng).
    mixed_releases: usize,
    /// Đích của `TextInput` kế tiếp nếu nó là chữ của lần nhấn/lặp ngay trước.
    slot: Option<Dest>,
    log: Vec<(String, Option<WidgetId>)>,
}

impl Model {
    fn new() -> Self {
        let mut model = Self {
            want_t2: true,
            want_g: false,
            built: Vec::new(),
            focus: None,
            pending: None,
            held: HashMap::new(),
            mixed_releases: 0,
            slot: None,
            log: Vec::new(),
        };
        model.built = model.wanted();
        model
    }

    fn wanted(&self) -> Vec<&'static str> {
        ORDER
            .into_iter()
            .filter(|w| match *w {
                T2 => self.want_t2,
                G => self.want_g,
                _ => true,
            })
            .collect()
    }

    fn forward(&mut self, line: String, to: &'static str) {
        self.log.push((line, Some(wid(to))));
    }

    /// Tab: widget kế tiếp (quay vòng) trong khung đã dựng; huỷ yêu cầu đang chờ.
    fn tab(&mut self) {
        self.pending = None;
        let order = &self.built;
        let next = match self.focus.and_then(|f| order.iter().position(|w| *w == f)) {
            Some(i) => order[(i + 1) % order.len()],
            None => order[0],
        };
        self.focus = Some(next);
    }

    /// `cx.focus(name)`.
    fn cx_focus(&mut self, name: &'static str) {
        if self.built.contains(&name) {
            self.focus = Some(name);
            self.pending = None;
        } else {
            self.pending = Some(name);
        }
    }

    /// Nút được kích hoạt (nhấp, Enter, Space).
    fn activate(&mut self, button: &'static str) {
        if button == B2 {
            self.cx_focus(G);
        }
    }

    fn consume_text(&mut self, text: &str) {
        match self.slot.take() {
            Some(Dest::Forward(to)) => self.forward(format!("text:{text}"), to),
            Some(Dest::Swallowed | Dest::Navigation) => {}
            None => {
                if let Some(f) = self.focus.filter(|f| is_terminal(f)) {
                    self.forward(format!("text:{text}"), f);
                }
            }
        }
    }

    fn step(&mut self, step: Step) {
        // Mọi sự kiện khác `TextInput`/`RedrawRequested` làm chữ chờ hết hạn; thông điệp và đổi `view` không
        // phải sự kiện.
        if !matches!(
            step,
            Step::Text | Step::Post(_) | Step::Toggle(_) | Step::Rebuild
        ) {
            self.slot = None;
        }
        match step {
            Step::Press(k, with_text) => {
                let dest = if k == TestKey::CtrlK {
                    Dest::Swallowed
                } else {
                    match self.focus {
                        Some(f) if is_terminal(f) => Dest::Forward(f),
                        Some(button) => match k {
                            TestKey::Space | TestKey::Enter => {
                                self.activate(button);
                                Dest::Swallowed
                            }
                            TestKey::Tab => {
                                self.tab();
                                Dest::Navigation
                            }
                            _ => Dest::Swallowed,
                        },
                        None if k == TestKey::Tab => {
                            self.tab();
                            Dest::Navigation
                        }
                        None => Dest::Swallowed,
                    }
                };
                if let Dest::Forward(to) = dest {
                    self.forward(format!("key:{}:down", k.name()), to);
                }
                self.held.insert(k.phys(), (dest.clone(), k));
                self.slot = k.text().map(|_| dest);
                if with_text && let Some(text) = k.text() {
                    self.consume_text(text);
                }
            }
            Step::Repeat(k, with_text) => {
                let dest = if k == TestKey::CtrlK {
                    Dest::Swallowed
                } else {
                    self.held
                        .get(&k.phys())
                        .map_or(Dest::Swallowed, |(d, _)| d.clone())
                };
                match dest {
                    Dest::Forward(to) => self.forward(format!("key:{}:down", k.name()), to),
                    Dest::Navigation => self.tab(),
                    Dest::Swallowed => {}
                }
                self.slot = k.text().map(|_| dest);
                if with_text && let Some(text) = k.text() {
                    self.consume_text(text);
                }
            }
            Step::Release(k) => {
                if let Some((Dest::Forward(to), pressed)) = self.held.remove(&k.phys()) {
                    self.forward(format!("key:{}:up", k.name()), to);
                    if pressed != k {
                        self.mixed_releases += 1;
                    }
                }
            }
            Step::Text => self.consume_text("é"),
            Step::Click(target) => {
                if let Some(w) = target {
                    self.focus = Some(w);
                    self.pending = None;
                    if !is_terminal(w) {
                        self.activate(w);
                    }
                }
            }
            Step::Post(msg) => match msg {
                Msg::Focus(name) => self.cx_focus(name),
                Msg::Next => {
                    self.pending = None;
                    self.tab();
                }
                Msg::Blur => {
                    self.pending = None;
                    self.focus = None;
                }
                Msg::Plain | Msg::FocusG => unreachable!("không sinh"),
            },
            Step::Toggle(name) => match name {
                T2 => self.want_t2 = !self.want_t2,
                G => self.want_g = !self.want_g,
                _ => unreachable!(),
            },
            Step::Rebuild => {
                let built = self.wanted();
                let gone: Vec<_> = self
                    .built
                    .iter()
                    .copied()
                    .filter(|w| !built.contains(w))
                    .collect();
                let dead = |d: &mut Dest| {
                    if matches!(d, Dest::Forward(w) if gone.contains(w)) {
                        *d = Dest::Swallowed;
                    }
                };
                for (d, _) in self.held.values_mut() {
                    dead(d);
                }
                if let Some(d) = &mut self.slot {
                    dead(d);
                }
                if self.focus.is_some_and(|f| gone.contains(&f)) {
                    self.focus = None;
                }
                if let Some(p) = self.pending.take()
                    && built.contains(&p)
                {
                    self.focus = Some(p);
                }
                self.built = built;
            }
            Step::WindowFocus(on) => {
                if !on {
                    self.held.clear();
                    self.pending = None;
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Hệ thống thật
// ---------------------------------------------------------------------------------------------

struct Sut {
    ui: UiApp<App>,
    host: FakeHost,
    /// Scope của lần `handle` gần nhất: `Step::Post` thuộc sự kiện đó.
    scope: Option<EventScope>,
}

fn center(r: Rect) -> Point {
    Point::new(
        r.origin.x + r.size.width / 2.0,
        r.origin.y + r.size.height / 2.0,
    )
}

/// Góc dưới phải: ngoài mọi widget của cột.
const EMPTY: Point = Point { x: 395.0, y: 295.0 };

impl Sut {
    fn new() -> Self {
        let mut sut = Self {
            ui: UiApp::new(App {
                t2: true,
                g: false,
                log: Vec::new(),
            })
            .with_draw(false),
            host: FakeHost::new(),
            scope: None,
        };
        sut.send(PlatformEvent::Resized {
            size: VIEWPORT,
            scale_factor: 1.0,
        });
        sut.send(PlatformEvent::RedrawRequested);
        sut
    }

    fn send(&mut self, event: PlatformEvent) {
        self.scope = Some(self.ui.handle(event, &mut self.host));
    }

    fn key(&mut self, k: TestKey, state: ButtonState, repeat: bool, with_text: bool) {
        self.send(PlatformEvent::key_with_physical(
            k.key(),
            k.physical(),
            state,
            repeat,
            k.modifiers(),
        ));
        // Như engine (`platform/mod.rs`): `TextInput` ngay sau `Key` nhấn, không sự kiện nào chen giữa.
        if state == ButtonState::Pressed
            && with_text
            && let Some(text) = k.text()
        {
            self.send(PlatformEvent::TextInput(text.into()));
        }
    }

    fn click_at(&mut self, p: Point) {
        self.send(PlatformEvent::PointerMoved { position: p });
        for state in [ButtonState::Pressed, ButtonState::Released] {
            self.send(PlatformEvent::PointerButton {
                button: PointerButton::Primary,
                state,
                position: p,
            });
        }
    }

    fn step(&mut self, step: Step) {
        match step {
            Step::Press(k, with_text) => self.key(k, ButtonState::Pressed, false, with_text),
            Step::Repeat(k, with_text) => self.key(k, ButtonState::Pressed, true, with_text),
            Step::Release(k) => self.key(k, ButtonState::Released, false, false),
            Step::Text => self.send(PlatformEvent::TextInput("é".into())),
            Step::Click(target) => {
                let p = match target {
                    Some(w) => center(
                        self.ui
                            .layout()
                            .get(&wid(w))
                            .unwrap_or_else(|| panic!("{w} không có trong layout"))
                            .rect,
                    ),
                    None => EMPTY,
                };
                self.click_at(p);
            }
            Step::Post(msg) => {
                let scope = self.scope.expect("`Sut::new` đã gửi `Resized`");
                self.ui.post(scope, [msg], &mut self.host);
            }
            Step::Toggle(name) => {
                let app = self.ui.app_mut();
                match name {
                    T2 => app.t2 = !app.t2,
                    _ => app.g = !app.g,
                }
            }
            Step::Rebuild => {
                // `app_mut` đánh dấu dựng lại kể cả khi không có gì đổi.
                self.ui.app_mut();
                self.send(PlatformEvent::RedrawRequested);
            }
            Step::WindowFocus(on) => self.send(PlatformEvent::FocusChanged(on)),
        }
    }

    fn focused(&self) -> Option<WidgetId> {
        self.ui.runtime().focused().cloned()
    }
}

// ---------------------------------------------------------------------------------------------
// Sinh kịch bản
// ---------------------------------------------------------------------------------------------

fn gen_step(rng: &mut Rng, model: &Model) -> Step {
    // Mọi mặt logic của phím đang giữ: giữ `"!"` thì lặp/nhả có thể ra `"1"` (Shift đã thả) và ngược lại.
    let held: Vec<TestKey> = KEYS
        .into_iter()
        .filter(|k| model.held.contains_key(&k.phys()))
        .collect();
    let key_for = |rng: &mut Rng| -> TestKey {
        // Thường là phím đang giữ; đôi khi phím không giữ (lặp/nhả lạc).
        if !held.is_empty() && rng.chance(85) {
            rng.pick(&held)
        } else {
            rng.pick(&KEYS)
        }
    };
    let roll = rng.below(100);
    match roll {
        0..=24 => {
            let k = rng.pick(&KEYS);
            Step::Press(k, rng.chance(80))
        }
        25..=36 => {
            let k = key_for(rng);
            Step::Repeat(k, rng.chance(80))
        }
        37..=54 => Step::Release(key_for(rng)),
        55..=62 => Step::Text,
        63..=74 => {
            if rng.chance(15) {
                Step::Click(None)
            } else {
                Step::Click(Some(rng.pick(&model.built)))
            }
        }
        75..=81 => Step::Post(Msg::Focus(rng.pick(&[T1, B1, G, T2]))),
        82..=84 => Step::Post(if rng.chance(50) { Msg::Next } else { Msg::Blur }),
        85..=90 => Step::Toggle(rng.pick(&[T2, G])),
        91..=97 => Step::Rebuild,
        _ => Step::WindowFocus(rng.chance(50)),
    }
}

/// Bất biến độc lập với mô hình: trong các sự kiện phím app nhận ở một bước, lần lặp/nhả nào tới app thì lần
/// nhấn (không lặp) gần nhất của phím đó đã tới app, tới cùng widget.
fn check_holds(
    step: Step,
    new_lines: &[(String, Option<WidgetId>)],
    press_target: &mut HashMap<TestKey, Option<WidgetId>>,
) -> Result<(), String> {
    let keys = new_lines.iter().filter(|(l, _)| l.starts_with("key:"));
    match step {
        Step::Press(k, _) => {
            let got = keys.map(|(_, t)| t.clone()).next().flatten();
            press_target.insert(k.phys(), got);
        }
        Step::Repeat(k, _) | Step::Release(k) => {
            for (line, target) in keys {
                let pressed = press_target.get(&k.phys()).cloned().flatten();
                if pressed.is_none() || pressed != *target {
                    return Err(format!(
                        "{line} tới {target:?} nhưng lần nhấn của nó tới {pressed:?}"
                    ));
                }
            }
            if matches!(step, Step::Release(_)) {
                press_target.remove(&k.phys());
            }
        }
        Step::WindowFocus(false) => press_target.clear(),
        _ => {}
    }
    Ok(())
}

fn fail(scenario: u64, trace: &[Step], why: &str) -> ! {
    panic!(
        "kịch bản {scenario}, bước {}: {why}\ncác bước: {trace:#?}",
        trace.len() - 1
    )
}

#[test]
fn key_text_and_focus_routing_matches_the_reference_model() {
    let mut rng = Rng(SEED);
    let mut forwarded = 0usize;
    let mut released_forwarded = 0usize;
    let mut mixed_releases = 0usize;
    for scenario in 0..SCENARIOS {
        let mut sut = Sut::new();
        let mut model = Model::new();
        let mut press_target = HashMap::new();
        let mut trace: Vec<Step> = Vec::new();
        for _ in 0..STEPS {
            let step = gen_step(&mut rng, &model);
            trace.push(step);
            let before = sut.ui.app().log.len();
            sut.step(step);
            model.step(step);
            let bad = |why: String| fail(scenario, &trace, &why);
            let log = &sut.ui.app().log;
            if let Err(why) = check_holds(step, &log[before..], &mut press_target) {
                bad(why);
            }
            if *log != model.log {
                bad(format!(
                    "nhật ký app khác mô hình\n  thật:    {:?}\n  mô hình: {:?}",
                    &log[before..],
                    model.log.get(before..)
                ));
            }
            if sut.focused() != model.focus.map(wid) {
                bad(format!(
                    "focus {:?}, mô hình {:?} (đang chờ theo mô hình: {:?})",
                    sut.focused(),
                    model.focus,
                    model.pending
                ));
            }
        }
        mixed_releases += model.mixed_releases;
        forwarded += sut.ui.app().log.len();
        released_forwarded += sut
            .ui
            .app()
            .log
            .iter()
            .filter(|(l, _)| l.ends_with(":up"))
            .count();
    }
    // Kịch bản phải thật sự chạm tới đường chuyển tiếp (không thì so sánh trống rỗng).
    assert!(forwarded > 5_000, "chỉ {forwarded} sự kiện tới app");
    assert!(released_forwarded > 500, "chỉ {released_forwarded} lần nhả");
    // Và tới đường ghép theo phím vật lý: lần nhả mang phím logic khác lần nhấn mà vẫn tới đích của nó.
    assert!(
        mixed_releases > 20,
        "chỉ {mixed_releases} lần nhả đổi phím logic"
    );
}

/// PRNG cố định: cùng hạt giống ra cùng chuỗi (kịch bản lỗi tái hiện được).
#[test]
fn the_scenario_generator_is_deterministic() {
    let (mut a, mut b) = (Rng(SEED), Rng(SEED));
    for _ in 0..1000 {
        assert_eq!(a.next(), b.next());
    }
}
