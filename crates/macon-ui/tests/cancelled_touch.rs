//! ui#136: lần chạm bị hệ thống huỷ tới dưới dạng `PointerLeft` rồi nhả nút chính, không có `PointerMoved` ở giữa. Lần nhả
//! đó huỷ thao tác đang giữ. Mỗi ca có đối chứng: chuột kéo ra ngoài rồi `PointerMoved` trở lại thì mọi thứ như cũ.
//! Thanh tab, `dock` và thanh cuộn: `tests/tabs.rs`, `tests/dock_drag.rs`, `tests/scroll.rs`.

use macon_ui::components::Element;
use macon_ui::engine::display_list::DisplayList;
use macon_ui::engine::geometry::{Point, Size};
use macon_ui::engine::input::{ButtonState, PointerButton};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::{Key, WidgetId};
use macon_ui::layouts::Length;
use macon_ui::runtime::Ui;
use macon_ui::testing::Harness;
use macon_ui::widgets::canvas::{Canvas, CanvasEvent};
use macon_ui::widgets::checkbox::Checkbox;
use macon_ui::widgets::list::{ListItem, ListView};
use macon_ui::widgets::menu::{Menu, MenuItem};
use macon_ui::widgets::popup::Anchor;
use macon_ui::widgets::radio::RadioGroup;
use macon_ui::widgets::select::Select;
use macon_ui::widgets::slider::Slider;
use macon_ui::widgets::split::{Pane, SplitPane};
use macon_ui::widgets::switch::Switch;

const VIEWPORT: Size = Size {
    width: 400.0,
    height: 300.0,
};
/// Điểm ngoài cửa sổ.
const OUTSIDE: Point = Point { x: -40.0, y: -40.0 };

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Hit(&'static str),
    Radio(usize),
    Value(f64),
    Sizes(Vec<f32>),
    Canvas(CanvasEvent),
}

struct App {
    tree: Element<Msg>,
    msgs: Vec<Msg>,
}

impl Ui for App {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        self.msgs.push(msg);
    }

    fn view(&self) -> Element<Msg> {
        self.tree.clone()
    }
}

fn start(tree: Element<Msg>) -> Harness<App> {
    let msgs = Vec::new();
    Harness::new(App { tree, msgs }, VIEWPORT)
}

fn button(h: &mut Harness<App>, state: ButtonState, position: Point) {
    h.send(PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state,
        position,
    });
}

/// Chạm xuống: `PointerMoved` rồi nhấn.
fn touch(h: &mut Harness<App>, at: Point) {
    h.hover(at);
    button(h, ButtonState::Pressed, at);
}

/// Hệ thống huỷ lần chạm: `PointerLeft` rồi nhả, tại vị trí cuối.
fn cancel(h: &mut Harness<App>, at: Point) {
    h.send(PlatformEvent::PointerLeft);
    button(h, ButtonState::Released, at);
}

fn owner(h: &Harness<App>) -> Option<WidgetId> {
    h.ui_app().runtime().capture().owner().cloned()
}

fn take(h: &mut Harness<App>) -> Vec<Msg> {
    std::mem::take(&mut h.app_mut().msgs)
}

/// Điểm ở tỉ lệ `(fx, fy)` của widget `path`.
fn spot(h: &Harness<App>, path: &[&str], (fx, fy): (f32, f32)) -> Point {
    let id = WidgetId::from_keys(path.iter().copied());
    let r = h.rect_of(&id).unwrap_or_else(|| panic!("thiếu {path:?}"));
    Point::new(
        r.origin.x + r.size.width * fx,
        r.origin.y + r.size.height * fy,
    )
}

/// Một widget bấm được: tên, cây, đường khoá, chỗ bấm, thông điệp của một cú nhấp.
type Case = (
    &'static str,
    Element<Msg>,
    &'static [&'static str],
    (f32, f32),
    Msg,
);

fn cases() -> Vec<Case> {
    const MIDDLE: (f32, f32) = (0.5, 0.5);
    let one = |w: Element<Msg>| Element::column(vec![w.with_key("w")]);
    let hit = Msg::Hit;
    let row = |key| ListItem::new(key, key, Msg::Hit(key)).on_activate(Msg::Hit("activate"));
    let menu = Menu::new(Anchor::Widget(Key::new("file")), hit("dismiss")).item(MenuItem::new(
        "open",
        "Open",
        hit("open"),
    ));
    let menu = || {
        Element::stack(vec![
            Element::column(vec![Element::button("File", hit("file")).with_key("file")]),
            Element::menu(menu.clone()).with_key("menu"),
        ])
    };
    let select = Select::new("colour", hit("open"), hit("dismiss")).option(MenuItem::new(
        "red",
        "Red",
        hit("red"),
    ));
    vec![
        (
            "nút",
            one(Element::button("B", hit("button"))),
            &["w"],
            MIDDLE,
            hit("button"),
        ),
        (
            "checkbox",
            one(Element::checkbox(Checkbox::new("C", false, hit("check")))),
            &["w"],
            MIDDLE,
            hit("check"),
        ),
        (
            "switch",
            one(Element::switch(Switch::new("S", false, hit("switch")))),
            &["w"],
            MIDDLE,
            hit("switch"),
        ),
        (
            "radio",
            one(Element::radio_group(RadioGroup::new(
                ["một", "hai"],
                Some(0),
                Msg::Radio,
            ))),
            &["w"],
            (0.2, 0.75),
            Msg::Radio(1),
        ),
        (
            "hàng danh sách",
            one(Element::list(ListView::flat(vec![row("a"), row("b")]))),
            &["w", "b"],
            MIDDLE,
            hit("b"),
        ),
        (
            "mục menu",
            menu(),
            &["menu", "macon.menu.scroll", "macon.menu.items", "open"],
            MIDDLE,
            hit("open"),
        ),
        (
            "chỗ trống quanh menu",
            menu(),
            &["menu"],
            (0.95, 0.95),
            hit("dismiss"),
        ),
        (
            "nút của select",
            Element::column(vec![select.button()]),
            &["colour"],
            MIDDLE,
            hit("open"),
        ),
        (
            "mục của select",
            Element::stack(vec![
                Element::column(vec![select.button()]),
                select.menu().with_key("menu"),
            ]),
            &["menu", "macon.menu.scroll", "macon.menu.items", "red"],
            MIDDLE,
            hit("red"),
        ),
    ]
}

#[test]
fn a_cancelled_touch_activates_nothing_and_the_next_tap_works() {
    for (what, tree, path, at, want) in cases() {
        let mut h = start(tree);
        let p = spot(&h, path, at);
        touch(&mut h, p);
        let held = owner(&h).unwrap_or_else(|| panic!("{what}: không giữ capture"));
        cancel(&mut h, p);
        assert_eq!(take(&mut h), [], "{what}");
        assert_eq!(owner(&h), None, "{what}");
        assert_eq!(h.ui_app().runtime().hovered(), None, "{what}");
        assert!(
            !h.ui_app().runtime().state(&held).unwrap().pressed,
            "{what}"
        );
        // Lần chạm kế là một cú nhấp đơn: lần bị huỷ không góp vào nhấp đúp.
        touch(&mut h, p);
        button(&mut h, ButtonState::Released, p);
        assert_eq!(take(&mut h), [want], "{what}: lần chạm kế");
    }
}

#[test]
fn a_mouse_that_leaves_and_comes_back_still_clicks() {
    for (what, tree, path, at, want) in cases() {
        let mut h = start(tree);
        let p = spot(&h, path, at);
        touch(&mut h, p);
        h.send(PlatformEvent::PointerLeft);
        h.hover(OUTSIDE);
        h.hover(p);
        button(&mut h, ButtonState::Released, p);
        assert_eq!(take(&mut h), [want], "{what}");
        assert_eq!(owner(&h), None, "{what}");
    }
}

#[test]
fn a_press_after_the_pointer_left_is_a_new_click() {
    let mut h = start(Element::column(vec![
        Element::button("B", Msg::Hit("b")).with_key("w"),
    ]));
    let p = spot(&h, &["w"], (0.5, 0.5));
    h.send(PlatformEvent::PointerLeft);
    button(&mut h, ButtonState::Pressed, p);
    button(&mut h, ButtonState::Released, p);
    assert_eq!(take(&mut h), [Msg::Hit("b")]);
}

fn slider() -> (Harness<App>, impl Fn(f32) -> Point) {
    let slider = Slider::new(0.0, Msg::Value).range(0.0, 100.0).step(10.0);
    let h = start(Element::column(vec![
        Element::slider(slider)
            .with_key("w")
            .width(Length::Fixed(168.0)),
    ]));
    let left = spot(&h, &["w"], (0.0, 0.5));
    (h, move |f| Point::new(left.x + 12.0 + 144.0 * f, left.y))
}

#[test]
fn a_cancelled_touch_keeps_the_sent_slider_value() {
    let (mut h, at) = slider();
    touch(&mut h, at(0.3));
    cancel(&mut h, at(0.8));
    h.hover(at(0.5));
    assert_eq!(take(&mut h), [Msg::Value(30.0)]);
    assert_eq!(owner(&h), None);
}

#[test]
fn a_slider_dragged_outside_the_window_follows_the_mouse() {
    let (mut h, at) = slider();
    touch(&mut h, at(0.3));
    h.send(PlatformEvent::PointerLeft);
    let outside = Point::new(at(0.8).x, -30.0);
    h.hover(outside);
    button(&mut h, ButtonState::Released, outside);
    assert_eq!(take(&mut h), [Msg::Value(30.0), Msg::Value(80.0)]);
}

fn split(live: bool) -> Harness<App> {
    let blank = || Element::stack(vec![]);
    let panes = vec![Pane::fixed(blank(), 200.0), Pane::fill(blank(), 1.0)];
    let split = SplitPane::row(panes, Msg::Sizes).live(live);
    let mut h = start(Element::stack(vec![
        Element::split_pane(split).with_key("w"),
    ]));
    touch(&mut h, Point::new(204.0, 50.0));
    h.send_before_redraw(PlatformEvent::PointerMoved {
        position: Point::new(244.0, 50.0),
    });
    h
}

#[test]
fn a_cancelled_touch_ends_a_splitter_drag_without_a_new_size() {
    for (live, want) in [
        (false, vec![]),
        (true, vec![Msg::Sizes(vec![240.0, 152.0])]),
    ] {
        let mut h = split(live);
        cancel(&mut h, Point::new(260.0, 50.0));
        h.hover(Point::new(270.0, 50.0));
        assert_eq!(take(&mut h), want, "live = {live}");
        assert_eq!(owner(&h), None, "live = {live}");
    }
}

#[test]
fn a_splitter_dragged_outside_the_window_follows_the_mouse() {
    let mut h = split(false);
    h.send(PlatformEvent::PointerLeft);
    h.hover(Point::new(250.0, -20.0));
    button(&mut h, ButtonState::Released, Point::new(260.0, -20.0));
    assert_eq!(take(&mut h), [Msg::Sizes(vec![256.0, 136.0])]);
}

fn canvas() -> (Harness<App>, Point) {
    let canvas = Canvas::new(|_| DisplayList::new()).on_event(|e| Some(Msg::Canvas(e)));
    let mut h = start(Element::column(vec![
        Element::canvas(canvas)
            .with_key("w")
            .width(Length::Fixed(100.0))
            .height(Length::Fixed(80.0)),
    ]));
    let p = spot(&h, &["w"], (0.5, 0.5));
    touch(&mut h, p);
    take(&mut h);
    (h, p)
}

/// Lần nhấn hay nhả nút chính trong nhật ký, kèm số đếm nhấp.
fn buttons(msgs: &[Msg]) -> Vec<(ButtonState, u8)> {
    let button = |m: &Msg| match m {
        Msg::Canvas(CanvasEvent::PointerButton {
            state, click_count, ..
        }) => Some((*state, *click_count)),
        _ => None,
    };
    msgs.iter().filter_map(button).collect()
}

#[test]
fn a_canvas_hears_capture_lost_instead_of_a_cancelled_release() {
    let (mut h, p) = canvas();
    cancel(&mut h, p);
    let lost = [CanvasEvent::PointerLeft, CanvasEvent::CaptureLost].map(Msg::Canvas);
    assert_eq!(take(&mut h), lost);
    touch(&mut h, p);
    button(&mut h, ButtonState::Released, p);
    let next = [(ButtonState::Pressed, 1), (ButtonState::Released, 1)];
    assert_eq!(buttons(&take(&mut h)), next);
}

#[test]
fn a_canvas_dragged_outside_the_window_hears_the_release() {
    let (mut h, _) = canvas();
    h.send(PlatformEvent::PointerLeft);
    h.hover(OUTSIDE);
    button(&mut h, ButtonState::Released, OUTSIDE);
    let heard = take(&mut h);
    assert_eq!(buttons(&heard), [(ButtonState::Released, 1)]);
    assert!(!heard.contains(&Msg::Canvas(CanvasEvent::CaptureLost)));
}
