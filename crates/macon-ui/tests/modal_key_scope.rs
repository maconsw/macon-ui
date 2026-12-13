//! Ràng buộc phạm vi của modal trên mọi đường giao sự kiện (review overlay-r3): mỗi hàng của bảng "Đường giao sự
//! kiện × trạng thái modal" ở `changes/U-OVERLAY.md` có test ở đây (hoặc ở `tests/modal.rs`, ghi trong bảng), rồi một
//! mô hình thuần dữ liệu của các hàng phím được so với `UiApp` thật trên chuỗi ngẫu nhiên (PRNG tự viết, hạt cố định).
//! Thuần CPU: `Harness` (`FakeHost`), không font, không GPU.
//!
//! Cảnh thử: nền có hai "terminal" `base/t0`, `base/t1` (widget "app đóng vai": focus được, giữ mọi phím); hai modal
//! `m0` (A), `m1` (B), mỗi modal hai terminal `mK/body/t0..t1`, không có `on_dismiss`. Mỗi terminal có thể bị xoá
//! rồi thêm lại. Thứ tự modal trong cây đổi được (modal cuối nằm trên cùng).

use std::collections::HashMap;

use macon_ui::app::UiCx;
use macon_ui::components::{Element, KeyCapture};
use macon_ui::engine::geometry::{Point, Size};
use macon_ui::engine::input::{ButtonState, Key, Modifiers, NamedKey, PhysicalKey, PointerButton};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::WidgetId;
use macon_ui::layouts::{Insets, Length};
use macon_ui::runtime::{EventFlow, KeyPress, Ui};
use macon_ui::testing::Harness;
use macon_ui::widgets::modal::Modal;
use macon_ui::widgets::tabs::{Tab, TabBar};

const VIEWPORT: Size = Size {
    width: 400.0,
    height: 300.0,
};
const MODALS: usize = 2;
const PER_LAYER: usize = 2;
const A: usize = 0;
const B: usize = 1;

const SCENARIOS: u64 = 1_200;
const STEPS: usize = 40;
const SEED: u64 = 0x6d6f_6461_6c6b_6579; // "modalkey"

// ---------------------------------------------------------------------------------------------
// Cảnh (dữ liệu thuần, dùng chung cho app và mô hình)
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Layer {
    Base,
    Modal(usize),
}

impl Layer {
    fn slot(self) -> usize {
        match self {
            Layer::Base => 0,
            Layer::Modal(m) => m + 1,
        }
    }
}

/// Một terminal của cảnh: tầng và số thứ tự trong tầng.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct W {
    layer: Layer,
    n: usize,
}

fn base(n: usize) -> W {
    W {
        layer: Layer::Base,
        n,
    }
}

fn md(m: usize, n: usize) -> W {
    W {
        layer: Layer::Modal(m),
        n,
    }
}

const ALL: [W; 6] = [
    W {
        layer: Layer::Base,
        n: 0,
    },
    W {
        layer: Layer::Base,
        n: 1,
    },
    W {
        layer: Layer::Modal(0),
        n: 0,
    },
    W {
        layer: Layer::Modal(0),
        n: 1,
    },
    W {
        layer: Layer::Modal(1),
        n: 0,
    },
    W {
        layer: Layer::Modal(1),
        n: 1,
    },
];

fn id_of(w: W) -> WidgetId {
    let key = format!("t{}", w.n);
    match w.layer {
        Layer::Base => WidgetId::from_keys(["base".to_owned(), key]),
        Layer::Modal(m) => WidgetId::from_keys([format!("m{m}"), "body".to_owned(), key]),
    }
}

fn w_of(id: &WidgetId) -> Option<W> {
    ALL.into_iter().find(|&w| id_of(w) == *id)
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Op {
    /// Chèn modal vào vị trí `at` (theo thứ tự cây) của danh sách modal.
    Open {
        modal: usize,
        at: usize,
    },
    Close(usize),
    /// Đổi thứ tự hai modal đang mở (khi có đủ hai).
    Swap,
    /// Xoá hoặc thêm lại một terminal.
    Toggle(W),
}

#[derive(Debug, Clone, Default)]
struct Scene {
    /// Modal đang mở theo thứ tự cây (cái cuối nằm trên cùng).
    modals: Vec<usize>,
    removed: [[bool; PER_LAYER]; MODALS + 1],
}

impl Scene {
    fn apply(&mut self, op: Op) {
        match op {
            Op::Open { modal, at } => {
                if !self.modals.contains(&modal) {
                    let at = at.min(self.modals.len());
                    self.modals.insert(at, modal);
                }
            }
            Op::Close(modal) => self.modals.retain(|&m| m != modal),
            Op::Swap => {
                if self.modals.len() == 2 {
                    self.modals.swap(0, 1);
                }
            }
            Op::Toggle(w) => {
                let r = &mut self.removed[w.layer.slot()][w.n];
                *r = !*r;
            }
        }
    }

    fn top(&self) -> Layer {
        self.modals.last().map_or(Layer::Base, |&m| Layer::Modal(m))
    }

    fn in_tree(&self, w: W) -> bool {
        let present = match w.layer {
            Layer::Base => true,
            Layer::Modal(m) => self.modals.contains(&m),
        };
        present && !self.removed[w.layer.slot()][w.n]
    }

    /// Phạm vi focus (viết lại từ bảng, không dùng mã của crate): terminal có trong cây, thuộc tầng trên cùng.
    fn in_scope(&self, w: W) -> bool {
        self.in_tree(w) && w.layer == self.top()
    }
}

// ---------------------------------------------------------------------------------------------
// App thật
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Apply(Op),
}

struct App {
    scene: Scene,
    /// Sự kiện app nhận ở `on_platform_event` (phím, chữ, IME, cuộn, nút phụ), cùng `cx.event_target()`.
    log: Vec<(String, Option<WidgetId>)>,
    /// Lần nhấn/lặp `Ui::on_key` thấy.
    on_key: Vec<String>,
}

fn term(n: usize) -> Element<Msg> {
    Element::panel(vec![])
        .with_key(format!("t{n}"))
        .width(Length::Fixed(80.0))
        .height(Length::Fixed(40.0))
        .focusable(true)
        .key_capture(KeyCapture::ALL)
}

fn key_name(key: &Key) -> String {
    match key {
        Key::Named(n) => format!("{n:?}"),
        Key::Character(c) => c.to_lowercase(),
        _ => "?".into(),
    }
}

fn describe(event: &PlatformEvent) -> Option<String> {
    Some(match event {
        PlatformEvent::Key {
            key, state, repeat, ..
        } => format!(
            "key:{}:{}",
            key_name(key),
            match (state, repeat) {
                (ButtonState::Released, _) => "up",
                (ButtonState::Pressed, false) => "down",
                (ButtonState::Pressed, true) => "rep",
            }
        ),
        PlatformEvent::TextInput(s) => format!("text:{s}"),
        PlatformEvent::ImePreedit { text, .. } => format!("preedit:{text}"),
        PlatformEvent::Scroll { .. } => "scroll".into(),
        PlatformEvent::PointerButton {
            button: PointerButton::Secondary,
            ..
        } => "secondary".into(),
        _ => return None,
    })
}

impl App {
    fn terminals(&self, layer: Layer) -> Vec<Element<Msg>> {
        (0..PER_LAYER)
            .filter(|&n| !self.scene.removed[layer.slot()][n])
            .map(term)
            .collect()
    }
}

impl Ui for App {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        let Msg::Apply(op) = msg;
        self.scene.apply(op);
    }

    fn view(&self) -> Element<Msg> {
        let mut layers = vec![
            Element::column(self.terminals(Layer::Base))
                .fill()
                .with_key("base"),
        ];
        for &m in &self.scene.modals {
            let body = Element::column(self.terminals(Layer::Modal(m)))
                .padding(Insets::all(8.0))
                .gap(8.0)
                .with_key("body");
            layers.push(
                Element::modal(Modal::new(body).width(Length::Fixed(160.0)))
                    .with_key(format!("m{m}")),
            );
        }
        Element::stack(layers)
    }

    fn on_key(&mut self, key: &KeyPress, _cx: &mut UiCx<'_>) -> EventFlow {
        let kind = if key.repeat { "rep" } else { "down" };
        self.on_key.push(format!("{}:{kind}", key_name(&key.key)));
        EventFlow::Continue
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
        if let Some(line) = describe(event) {
            self.log.push((line, cx.event_target().cloned()));
        }
        EventFlow::Continue
    }
}

fn harness() -> Harness<App> {
    Harness::new(
        App {
            scene: Scene::default(),
            log: Vec::new(),
            on_key: Vec::new(),
        },
        VIEWPORT,
    )
}

fn apply(h: &mut Harness<App>, op: Op) {
    h.post([Msg::Apply(op)]);
}

// ---------------------------------------------------------------------------------------------
// Phím của kịch bản
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum K {
    A,
    B,
    Tab,
    Esc,
}

const KEYS: [K; 4] = [K::A, K::B, K::Tab, K::Esc];

impl K {
    fn key(self) -> Key {
        match self {
            K::A => Key::Character("a".into()),
            K::B => Key::Character("b".into()),
            K::Tab => Key::Named(NamedKey::Tab),
            K::Esc => Key::Named(NamedKey::Escape),
        }
    }

    fn physical(self) -> PhysicalKey {
        match self {
            K::A => PhysicalKey::KeyA,
            K::B => PhysicalKey::KeyB,
            K::Tab => PhysicalKey::Tab,
            K::Esc => PhysicalKey::Escape,
        }
    }

    /// Chữ engine phát kèm lần nhấn (phím có tên không ra chữ).
    fn text(self) -> Option<&'static str> {
        match self {
            K::A => Some("a"),
            K::B => Some("b"),
            K::Tab | K::Esc => None,
        }
    }

    fn name(self) -> String {
        key_name(&self.key())
    }
}

/// Gửi một sự kiện phím (và `TextInput` ngay sau lần nhấn/lặp nếu `with_text`, như engine).
fn send_key(h: &mut Harness<App>, k: K, state: ButtonState, repeat: bool, with_text: bool) {
    h.send(PlatformEvent::key_with_physical(
        k.key(),
        k.physical(),
        state,
        repeat,
        Modifiers::default(),
    ));
    if state == ButtonState::Pressed
        && with_text
        && let Some(text) = k.text()
    {
        h.send(PlatformEvent::TextInput(text.into()));
    }
}

fn down(h: &mut Harness<App>, k: K) {
    send_key(h, k, ButtonState::Pressed, false, false);
}

fn rep(h: &mut Harness<App>, k: K) {
    send_key(h, k, ButtonState::Pressed, true, false);
}

fn up(h: &mut Harness<App>, k: K) {
    send_key(h, k, ButtonState::Released, false, false);
}

/// Nhật ký từ vị trí `from`, dạng `(dòng, terminal đích)`.
fn log_since(h: &Harness<App>, from: usize) -> Vec<(String, Option<W>)> {
    h.app().log[from..]
        .iter()
        .map(|(line, target)| (line.clone(), target.as_ref().and_then(w_of)))
        .collect()
}

/// Nhật ký rỗng (kiểu đã định).
const NONE: [(String, Option<W>); 0] = [];

fn line(s: &str, w: W) -> (String, Option<W>) {
    (s.to_owned(), Some(w))
}

/// Nền có `base/t0` giữ focus (nhấp vào nó).
fn base_focused() -> Harness<App> {
    let mut h = harness();
    h.click(&id_of(base(0)));
    assert_eq!(h.focused(), Some(id_of(base(0))));
    h
}

// ---------------------------------------------------------------------------------------------
// Từng hàng của bảng
// ---------------------------------------------------------------------------------------------

/// Hàng "Lặp phím", S2 (phát hiện chặn của overlay-r3): giữ phím trên terminal nền, modal mở, lần lặp không tới nền.
/// Cả phím ký tự và Esc (terminal giữ Esc).
#[test]
fn a_key_held_on_the_base_stops_repeating_into_it_once_a_modal_opens() {
    for k in [K::A, K::Esc] {
        let mut h = base_focused();
        let start = h.app().log.len();
        down(&mut h, k);
        rep(&mut h, k);
        assert_eq!(
            log_since(&h, start),
            [
                line(&format!("key:{}:down", k.name()), base(0)),
                line(&format!("key:{}:rep", k.name()), base(0)),
            ],
            "{k:?}: trước khi modal mở, lần lặp tới nền"
        );
        apply(&mut h, Op::Open { modal: A, at: 0 });
        assert_eq!(h.focused(), Some(id_of(md(A, 0))));
        let mark = h.app().log.len();
        rep(&mut h, k);
        rep(&mut h, k);
        assert_eq!(
            log_since(&h, mark),
            NONE,
            "{k:?}: lần lặp không tới nền, không tới modal"
        );
    }
}

/// Hàng "Nhả phím", S2: lần nhả của phím đã bị cắt bị nuốt.
#[test]
fn a_release_on_the_base_after_a_modal_opened_is_swallowed() {
    let mut h = base_focused();
    down(&mut h, K::A);
    apply(&mut h, Op::Open { modal: A, at: 0 });
    let mark = h.app().log.len();
    up(&mut h, K::A);
    assert_eq!(log_since(&h, mark), NONE);
    // Lần nhấn mới trong modal tới widget của modal, cả lặp và nhả.
    down(&mut h, K::A);
    rep(&mut h, K::A);
    up(&mut h, K::A);
    assert_eq!(
        log_since(&h, mark),
        [
            line("key:a:down", md(A, 0)),
            line("key:a:rep", md(A, 0)),
            line("key:a:up", md(A, 0)),
        ]
    );
}

/// Hàng "`TextInput` của lần nhấn", S2: chữ chờ của lần nhấn trên nền bị bỏ khi modal mở trước lúc nó tới.
#[test]
fn the_text_of_a_press_on_the_base_is_dropped_once_a_modal_opens() {
    let mut h = base_focused();
    down(&mut h, K::A);
    // `post` không phải sự kiện nên ô văn bản không hết hạn; khung chốt (`RedrawRequested`) cũng không.
    apply(&mut h, Op::Open { modal: A, at: 0 });
    let mark = h.app().log.len();
    h.type_text("a");
    assert_eq!(
        log_since(&h, mark),
        NONE,
        "chữ của lần nhấn trên nền không tới đâu cả"
    );
    // Văn bản độc lập kế tiếp đi theo focus (trong modal).
    h.type_text("é");
    assert_eq!(log_since(&h, mark), [line("text:é", md(A, 0))]);
}

/// Hàng "Lặp phím", S3: đường phím đã bị cắt không hồi lại khi modal đóng (focus đã về nền); lần nhấn mới thì có.
#[test]
fn a_cut_key_stays_cut_after_the_modal_closes_until_pressed_again() {
    let mut h = base_focused();
    down(&mut h, K::A);
    apply(&mut h, Op::Open { modal: A, at: 0 });
    apply(&mut h, Op::Close(A));
    assert_eq!(h.focused(), Some(id_of(base(0))), "focus về nền");
    let mark = h.app().log.len();
    rep(&mut h, K::A);
    up(&mut h, K::A);
    assert_eq!(
        log_since(&h, mark),
        NONE,
        "lặp và nhả của lần nhấn đã bị cắt"
    );
    down(&mut h, K::A);
    rep(&mut h, K::A);
    up(&mut h, K::A);
    assert_eq!(
        log_since(&h, mark),
        [
            line("key:a:down", base(0)),
            line("key:a:rep", base(0)),
            line("key:a:up", base(0)),
        ]
    );
}

/// Hàng "Phím nhấn"/"Lặp"/"Nhả", S1: lần nhấn trong modal lặp và nhả ở chính widget đó.
#[test]
fn a_key_pressed_inside_the_modal_repeats_and_releases_there() {
    let mut h = base_focused();
    apply(&mut h, Op::Open { modal: A, at: 0 });
    h.click(&id_of(md(A, 1)));
    let mark = h.app().log.len();
    send_key(&mut h, K::B, ButtonState::Pressed, false, true);
    send_key(&mut h, K::B, ButtonState::Pressed, true, true);
    up(&mut h, K::B);
    assert_eq!(
        log_since(&h, mark),
        [
            line("key:b:down", md(A, 1)),
            line("text:b", md(A, 1)),
            line("key:b:rep", md(A, 1)),
            line("text:b", md(A, 1)),
            line("key:b:up", md(A, 1)),
        ]
    );
}

/// Hàng "Lặp phím", S2 với hai modal: phím giữ trên terminal của modal dưới bị cắt khi modal khác phủ lên (mở ở trên,
/// hoặc đổi thứ tự cây).
#[test]
fn a_key_held_in_the_lower_modal_is_cut_when_another_modal_covers_it() {
    for cover in [Op::Open { modal: B, at: 1 }, Op::Swap] {
        let mut h = base_focused();
        if cover == Op::Swap {
            // B mở dưới A (A vẫn trên cùng); đổi thứ tự đưa B lên trên.
            apply(&mut h, Op::Open { modal: A, at: 0 });
            apply(&mut h, Op::Open { modal: B, at: 0 });
        } else {
            apply(&mut h, Op::Open { modal: A, at: 0 });
        }
        assert_eq!(h.focused(), Some(id_of(md(A, 0))));
        let mark = h.app().log.len();
        down(&mut h, K::A);
        apply(&mut h, cover);
        assert_eq!(h.focused(), Some(id_of(md(B, 0))), "{cover:?}");
        rep(&mut h, K::A);
        up(&mut h, K::A);
        assert_eq!(
            log_since(&h, mark),
            [line("key:a:down", md(A, 0))],
            "{cover:?}: lặp và nhả không tới modal dưới"
        );
    }
}

/// Hàng "Lặp phím", S3: phím giữ trên widget của modal vừa đóng (widget bị xoá) bị nuốt.
#[test]
fn a_key_held_in_a_modal_that_closes_is_swallowed() {
    let mut h = base_focused();
    apply(&mut h, Op::Open { modal: A, at: 0 });
    let mark = h.app().log.len();
    down(&mut h, K::A);
    apply(&mut h, Op::Close(A));
    rep(&mut h, K::A);
    up(&mut h, K::A);
    assert_eq!(log_since(&h, mark), [line("key:a:down", md(A, 0))]);
}

/// Hàng "Lặp phím", S2 với đích điều hướng: giữ Tab khi không có focus, modal mở, lần lặp đi vòng trong modal.
#[test]
fn holding_tab_from_the_base_keeps_navigating_inside_the_modal() {
    let mut h = harness();
    assert_eq!(h.focused(), None);
    down(&mut h, K::Tab);
    assert_eq!(
        h.focused(),
        Some(id_of(base(0))),
        "Tab điều hướng trong nền"
    );
    // Tab vẫn giữ (đường phím là điều hướng): mở modal.
    apply(&mut h, Op::Open { modal: A, at: 0 });
    assert_eq!(h.focused(), Some(id_of(md(A, 0))));
    rep(&mut h, K::Tab);
    assert_eq!(h.focused(), Some(id_of(md(A, 1))));
    rep(&mut h, K::Tab);
    assert_eq!(h.focused(), Some(id_of(md(A, 0))), "quay vòng trong modal");
    assert!(h.app().log.is_empty(), "điều hướng không tới app");
}

/// Hàng "`TextInput` độc lập, `Ime*`", S1/S2: tới widget đang focus, luôn trong modal.
#[test]
fn standalone_text_and_ime_go_to_the_focused_widget_of_the_modal() {
    let mut h = base_focused();
    apply(&mut h, Op::Open { modal: A, at: 0 });
    let mark = h.app().log.len();
    h.ime_preedit("x", None);
    h.type_text("é");
    assert_eq!(
        log_since(&h, mark),
        [line("preedit:x", md(A, 0)), line("text:é", md(A, 0))]
    );
}

/// Hàng "Con lăn, nút chuột phụ": chuyển tiếp cho app không gắn widget nào, có modal hay không.
#[test]
fn scroll_and_secondary_buttons_reach_the_app_without_a_target_while_a_modal_is_open() {
    let mut h = base_focused();
    apply(&mut h, Op::Open { modal: A, at: 0 });
    let mark = h.app().log.len();
    let p = Point::new(10.0, 10.0); // trên terminal nền, dưới scrim
    h.scroll_at(p, 1.0);
    h.send(PlatformEvent::PointerButton {
        button: PointerButton::Secondary,
        state: ButtonState::Pressed,
        position: p,
    });
    assert_eq!(
        h.app().log[mark..],
        [("scroll".to_owned(), None), ("secondary".to_owned(), None)]
    );
}

/// Hàng "`Ui::on_key`": cấp app thấy mọi lần nhấn và lặp kể cả khi modal mở (và khi phím đã bị cắt).
#[test]
fn on_key_still_sees_presses_and_repeats_while_a_modal_is_open() {
    let mut h = base_focused();
    down(&mut h, K::A);
    apply(&mut h, Op::Open { modal: A, at: 0 });
    rep(&mut h, K::A);
    down(&mut h, K::B);
    assert_eq!(h.app().on_key, ["a:down", "a:rep", "b:down"]);
}

/// Hàng "Hover", S2: con trỏ đứng yên trên widget nền; modal mở thì widget nền mất hover ngay khi chốt khung.
#[test]
fn a_hovered_base_widget_loses_hover_when_a_modal_opens_under_a_still_pointer() {
    let mut h = harness();
    h.hover(Point::new(10.0, 10.0));
    assert_eq!(h.ui_app().runtime().hovered(), Some(&id_of(base(0))));
    apply(&mut h, Op::Open { modal: A, at: 0 });
    assert_ne!(
        h.ui_app().runtime().hovered(),
        Some(&id_of(base(0))),
        "widget nền không còn hover"
    );
}

// ---------------------------------------------------------------------------------------------
// Mô hình ngẫu nhiên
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
        usize::try_from(self.next() % n as u64).expect("n nhỏ")
    }

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }

    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())]
    }
}

#[derive(Debug, Clone, Copy)]
enum Step {
    Press(K, bool),
    Repeat(K, bool),
    Release(K),
    /// `TextInput` độc lập.
    Text,
    /// Nhấp một terminal (đang có trong phạm vi).
    Click(W),
    Op(Op),
}

/// Đích đã ghi của một lần nhấn theo mô hình.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Dest {
    Forward(W),
    /// Đích chuyển tiếp đã bị cắt vì ra ngoài phạm vi khi đang giữ (không phải vì bị xoá): để đếm độ phủ.
    CutByScope,
    /// Mọi đích khác (không ai, điều hướng, modal, đích đã bị xoá).
    Other,
}

#[derive(Debug, Default)]
struct Model {
    scene: Scene,
    held: HashMap<K, Dest>,
    slot: Option<Dest>,
    /// Nhật ký mong đợi.
    log: Vec<(String, Option<WidgetId>)>,
    /// Độ phủ: lần lặp/nhả/chữ bị nuốt vì đích đã bị cắt do phạm vi; lần lặp tới đích.
    suppressed_by_scope: usize,
    repeats_delivered: usize,
}

impl Model {
    fn send(&mut self, line: String, to: W) {
        self.log.push((line, Some(id_of(to))));
    }

    fn consume_text(&mut self, text: &str, focus: Option<W>) {
        match self.slot.take() {
            Some(Dest::Forward(w)) => self.send(format!("text:{text}"), w),
            Some(Dest::CutByScope) => self.suppressed_by_scope += 1,
            Some(Dest::Other) => {}
            None => {
                if let Some(f) = focus {
                    self.send(format!("text:{text}"), f);
                }
            }
        }
    }

    /// Khung chốt sau khi cảnh đổi: đích chuyển tiếp không còn trong cây hoặc ra ngoài phạm vi bị cắt.
    fn commit(&mut self) {
        let scene = &self.scene;
        let cut = |d: &mut Dest| {
            if let Dest::Forward(w) = *d
                && !scene.in_scope(w)
            {
                *d = if scene.in_tree(w) {
                    Dest::CutByScope
                } else {
                    Dest::Other
                };
            }
        };
        self.held.values_mut().for_each(cut);
        if let Some(d) = &mut self.slot {
            cut(d);
        }
    }

    /// `focus`: widget đang focus của hệ thật **trước** bước (đã được kiểm là nằm trong phạm vi).
    fn step(&mut self, step: Step, focus: Option<W>) {
        // Mọi sự kiện khác `TextInput`/`RedrawRequested` làm chữ chờ hết hạn; `post` không phải sự kiện.
        if !matches!(step, Step::Text | Step::Op(_)) {
            self.slot = None;
        }
        match step {
            Step::Press(k, with_text) => {
                // Mọi widget focus được là terminal giữ mọi phím: lần nhấn chuyển tiếp tới widget đang focus.
                let dest = focus.map_or(Dest::Other, Dest::Forward);
                if let Dest::Forward(w) = dest {
                    self.send(format!("key:{}:down", k.name()), w);
                }
                self.held.insert(k, dest);
                self.slot = k.text().map(|_| dest);
                if with_text && let Some(text) = k.text() {
                    self.consume_text(text, focus);
                }
            }
            Step::Repeat(k, with_text) => {
                let dest = self.held.get(&k).copied().unwrap_or(Dest::Other);
                match dest {
                    Dest::Forward(w) => {
                        self.repeats_delivered += 1;
                        self.send(format!("key:{}:rep", k.name()), w);
                    }
                    Dest::CutByScope => self.suppressed_by_scope += 1,
                    Dest::Other => {}
                }
                self.slot = k.text().map(|_| dest);
                if with_text && let Some(text) = k.text() {
                    self.consume_text(text, focus);
                }
            }
            Step::Release(k) => match self.held.remove(&k) {
                Some(Dest::Forward(w)) => self.send(format!("key:{}:up", k.name()), w),
                Some(Dest::CutByScope) => self.suppressed_by_scope += 1,
                Some(Dest::Other) | None => {}
            },
            Step::Text => self.consume_text("é", focus),
            Step::Click(_) => {}
            Step::Op(op) => {
                self.scene.apply(op);
                self.commit();
            }
        }
    }
}

fn run_step(h: &mut Harness<App>, step: Step) {
    match step {
        Step::Press(k, t) => send_key(h, k, ButtonState::Pressed, false, t),
        Step::Repeat(k, t) => send_key(h, k, ButtonState::Pressed, true, t),
        Step::Release(k) => send_key(h, k, ButtonState::Released, false, false),
        Step::Text => {
            h.type_text("é");
        }
        Step::Click(w) => {
            h.click(&id_of(w));
        }
        Step::Op(op) => apply(h, op),
    }
}

fn gen_step(rng: &mut Rng, model: &Model) -> Step {
    let held: Vec<K> = KEYS
        .into_iter()
        .filter(|k| model.held.contains_key(k))
        .collect();
    let key_for = |rng: &mut Rng| -> K {
        if !held.is_empty() && rng.chance(85) {
            rng.pick(&held)
        } else {
            rng.pick(&KEYS)
        }
    };
    let scope: Vec<W> = ALL
        .into_iter()
        .filter(|&w| model.scene.in_scope(w))
        .collect();
    match rng.below(100) {
        0..=17 => Step::Press(rng.pick(&KEYS), rng.chance(70)),
        18..=39 => Step::Repeat(key_for(rng), rng.chance(70)),
        40..=51 => Step::Release(key_for(rng)),
        52..=56 => Step::Text,
        57..=63 if !scope.is_empty() => Step::Click(rng.pick(&scope)),
        64..=77 => Step::Op(Op::Open {
            modal: rng.below(MODALS),
            at: rng.below(MODALS + 1),
        }),
        78..=87 => Step::Op(Op::Close(rng.below(MODALS))),
        88..=91 => Step::Op(Op::Swap),
        _ => Step::Op(Op::Toggle(rng.pick(&ALL))),
    }
}

fn fail(scenario: u64, trace: &[Step], why: &str) -> ! {
    panic!(
        "kịch bản {scenario}, bước {}: {why}\ncác bước: {trace:#?}",
        trace.len() - 1
    )
}

#[test]
fn key_delivery_under_modals_matches_the_table_model() {
    let mut rng = Rng(SEED);
    let (mut suppressed, mut repeats, mut forwarded) = (0usize, 0usize, 0usize);
    for scenario in 0..SCENARIOS {
        let mut h = harness();
        let mut model = Model::default();
        let mut trace = Vec::new();
        for _ in 0..STEPS {
            let step = gen_step(&mut rng, &model);
            trace.push(step);
            let focus = h.focused().map(|id| {
                w_of(&id).unwrap_or_else(|| fail(scenario, &trace, &format!("focus lạ {id}")))
            });
            let before = h.app().log.len();
            run_step(&mut h, step);
            model.step(step, focus);
            let log = &h.app().log;
            // Bất biến độc lập với mô hình: mọi sự kiện có đích tới app đều có đích trong phạm vi hiện tại.
            for (line, target) in &log[before..] {
                if let Some(t) = target
                    && !w_of(t).is_some_and(|w| model.scene.in_scope(w))
                {
                    fail(scenario, &trace, &format!("{line} tới {t}, ngoài phạm vi"));
                }
            }
            if *log != model.log {
                fail(
                    scenario,
                    &trace,
                    &format!(
                        "nhật ký app khác mô hình\n  thật:    {:?}\n  mô hình: {:?}",
                        &log[before..],
                        model.log.get(before..)
                    ),
                );
            }
            if let Some(f) = h.focused()
                && !w_of(&f).is_some_and(|w| model.scene.in_scope(w))
            {
                fail(scenario, &trace, &format!("focus {f} ngoài phạm vi"));
            }
        }
        suppressed += model.suppressed_by_scope;
        repeats += model.repeats_delivered;
        forwarded += model.log.len();
    }
    // Chuỗi phải thật sự chạm tới hai nhánh: đường phím bị cắt vì phạm vi, và lần lặp tới đích hợp lệ.
    assert!(
        suppressed > 300,
        "chỉ {suppressed} lần lặp/nhả/chữ bị nuốt vì phạm vi"
    );
    assert!(repeats > 1_000, "chỉ {repeats} lần lặp tới đích");
    assert!(forwarded > 10_000, "chỉ {forwarded} sự kiện tới app");
}

/// PRNG cố định: cùng hạt giống ra cùng chuỗi (kịch bản lỗi tái hiện được).
#[test]
fn the_scenario_generator_is_deterministic() {
    let (mut a, mut b) = (Rng(SEED), Rng(SEED));
    for _ in 0..1000 {
        assert_eq!(a.next(), b.next());
    }
}

// ---------------------------------------------------------------------------------------------
// Thanh tab (U-TABS) dưới modal: nút giữa, nút chính, con lăn
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum TabMsg {
    Select(String),
    Close(String),
    Open,
    Shut,
}

/// Nền là một thanh tab (đóng được) ở mép trên; modal (không có widget focus được) phủ lên khi `open`.
struct TabsUnder {
    tabs: usize,
    open: bool,
    msgs: Vec<TabMsg>,
    /// Sự kiện con trỏ app nhận ở `on_platform_event`, cùng `event_target`.
    log: Vec<(String, Option<WidgetId>)>,
}

impl Ui for TabsUnder {
    type Msg = TabMsg;

    fn update(&mut self, msg: TabMsg) {
        match msg {
            TabMsg::Open => self.open = true,
            TabMsg::Shut => self.open = false,
            other => self.msgs.push(other),
        }
    }

    fn view(&self) -> Element<TabMsg> {
        let tabs = (0..self.tabs)
            .map(|i| {
                let key = format!("t{i}");
                Tab::new(key.as_str(), key.clone(), TabMsg::Select(key.clone()))
                    .closable(TabMsg::Close(key))
            })
            .collect();
        let mut layers = vec![
            Element::column(vec![
                Element::tab_bar(TabBar::new(tabs).tab_width(100.0, 100.0)).with_key("bar"),
            ])
            .fill()
            .with_key("base"),
        ];
        if self.open {
            layers.push(
                Element::modal(Modal::new(Element::label("hộp thoại").with_key("body")))
                    .with_key("dialog"),
            );
        }
        Element::stack(layers)
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
        let line = match event {
            PlatformEvent::Scroll { .. } => "scroll",
            PlatformEvent::PointerButton {
                button: PointerButton::Middle,
                ..
            } => "middle",
            _ => return EventFlow::Continue,
        };
        self.log.push((line.to_owned(), cx.event_target().cloned()));
        EventFlow::Continue
    }
}

fn tabs_under(tabs: usize) -> Harness<TabsUnder> {
    Harness::new(
        TabsUnder {
            tabs,
            open: false,
            msgs: Vec::new(),
            log: Vec::new(),
        },
        VIEWPORT,
    )
}

/// Trên thân tab đầu (thanh ở mép trên, tab rộng 100, nút đóng ở cuối tab).
const ON_FIRST_TAB: Point = Point { x: 30.0, y: 10.0 };

fn button_at(h: &mut Harness<TabsUnder>, button: PointerButton, state: ButtonState) {
    h.send(PlatformEvent::PointerButton {
        button,
        state,
        position: ON_FIRST_TAB,
    });
}

fn bar_scroll(h: &Harness<TabsUnder>) -> f32 {
    h.ui_app()
        .runtime()
        .state(&WidgetId::from_keys(["base", "bar"]))
        .map_or(0.0, |s| s.scroll_offset)
}

/// Hàng "Nhấn/nhả chuột" với thanh tab, S2 và S3: lần nhấn nút giữa (đóng tab) hay nút chính (chọn tab) trên thanh nền
/// bị cắt khi modal mở, và không hồi lại khi modal đóng trước lúc nhả. Đối chứng: không có modal thì cùng thao tác
/// đóng/chọn tab.
#[test]
fn a_press_held_on_a_tab_bar_is_cut_by_a_modal_even_if_it_closes_before_the_release() {
    for button in [PointerButton::Middle, PointerButton::Primary] {
        let mut control = tabs_under(3);
        control.hover(ON_FIRST_TAB);
        button_at(&mut control, button, ButtonState::Pressed);
        button_at(&mut control, button, ButtonState::Released);
        let expected = match button {
            PointerButton::Middle => TabMsg::Close("t0".into()),
            _ => TabMsg::Select("t0".into()),
        };
        assert_eq!(control.app().msgs, [expected], "{button:?}: đối chứng");

        for close_first in [false, true] {
            let mut h = tabs_under(3);
            h.hover(ON_FIRST_TAB);
            button_at(&mut h, button, ButtonState::Pressed);
            h.post([TabMsg::Open]);
            if close_first {
                h.post([TabMsg::Shut]);
            }
            button_at(&mut h, button, ButtonState::Released);
            assert!(
                h.app().msgs.is_empty(),
                "{button:?}, modal đóng trước lúc nhả: {close_first}: {:?}",
                h.app().msgs
            );
            assert!(
                h.app().log.is_empty(),
                "{button:?}: lần nhả của lần nhấn thanh đã nhận không tới app: {:?}",
                h.app().log
            );
        }
    }
}

/// Hàng "Con lăn" với thanh tab, S1: thanh tràn dưới modal không cuộn; sự kiện tới app không gắn widget nào.
/// Đối chứng: không có modal thì cùng cú cuộn làm dải trượt.
#[test]
fn the_wheel_over_a_tab_bar_under_a_modal_does_not_scroll_it() {
    let mut control = tabs_under(12);
    control.scroll_at(ON_FIRST_TAB, -3.0);
    assert!(bar_scroll(&control) > 0.0, "đối chứng: dải trượt");
    assert!(
        control.app().log.is_empty(),
        "đối chứng: thanh dùng cú cuộn"
    );

    let mut h = tabs_under(12);
    h.post([TabMsg::Open]);
    h.scroll_at(ON_FIRST_TAB, -3.0);
    assert_eq!(bar_scroll(&h), 0.0, "thanh dưới modal không cuộn");
    assert_eq!(h.app().log, [("scroll".to_owned(), None)]);
}
