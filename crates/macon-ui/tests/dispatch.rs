//! Test của U6: phát sự kiện input vào widget (hit-test, hover, nhấp, capture, nhấp đúp), focus (Tab, focus
//! lock, thoát focus, `UiCx::focus`), phím tắt cấp app, bơm input của `Harness` và `audit_targets`. Thuần
//! CPU: `FakeHost`, `FixedAdvanceMeasure`, thời gian ảo, không font, không GPU.

use std::time::Duration;

use macon_ui::app::{EventScope, UiApp, UiCx, UiHost};
use macon_ui::components::{Element, ElementKind, KeyCapture};
use macon_ui::engine::Error;
use macon_ui::engine::display_list::DisplayList;
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::input::{
    ButtonState, CursorIcon, Key, Modifiers, NamedKey, PhysicalKey, PointerButton, ScrollDelta,
};
use macon_ui::engine::platform::{PlatformEvent, RedrawMode};
use macon_ui::engine::scheduler::{Proxy, TimerId};
use macon_ui::engine::text::TextStyle;
use macon_ui::id::WidgetId;
use macon_ui::layouts::{Insets, Length};
use macon_ui::runtime::{EventFlow, KeyPress, Ui};
use macon_ui::shortcuts::KeyChord;
use macon_ui::testing::{FakeHost, Harness, audit_targets};

const VIEWPORT: Size = Size {
    width: 400.0,
    height: 300.0,
};

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn id(key: &str) -> WidgetId {
    WidgetId::from_keys([key])
}

fn center(r: Rect) -> Point {
    Point::new(
        r.origin.x + r.size.width / 2.0,
        r.origin.y + r.size.height / 2.0,
    )
}

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Press(&'static str),
    /// Gọi `cx.focus` tới nút `b`.
    FocusB,
    /// Gọi `cx.focus` tới nút `ghost` (chưa có trong cây).
    FocusGhost,
    /// Thêm nút `new` rồi `cx.focus` tới nó, trong cùng một thông điệp.
    AddAndFocus,
    /// Gọi `cx.focus` tới widget `t` (terminal).
    FocusT,
    /// App đặt một hẹn giờ 10 ms của riêng nó.
    StartTimer,
    Next,
    Prev,
    Blur,
}

/// App thử: giữ sẵn một cây, ghi lại thông điệp, phím tắt và sự kiện chuyển tiếp.
struct Demo {
    tree: Element<Msg>,
    msgs: Vec<Msg>,
    /// Sự kiện nền tảng app nhìn thấy (đã rút gọn thành chuỗi, bỏ `Resized`, `Frame`...).
    log: Vec<String>,
    keys: Vec<KeyPress>,
    /// Hợp phím mà `on_key` nuốt (trả `Handled`).
    swallow: Option<KeyChord>,
    focus_results: Vec<bool>,
    /// `cx.event_target()` lúc app nhận mỗi sự kiện chuyển tiếp (đích mà app phải biết).
    forward_targets: Vec<Option<WidgetId>>,
    /// `cx.focused()` cùng lúc đó: khác `forward_targets` khi focus đã đổi sau lần nhấn.
    forward_focus: Vec<Option<WidgetId>>,
    /// Khi nhận một lần nhấn phím được chuyển tiếp, `on_platform_event` gọi `cx.focus` tới widget này.
    focus_on_key_down: Option<WidgetId>,
}

impl Demo {
    fn new(tree: Element<Msg>) -> Self {
        Self {
            tree,
            msgs: Vec::new(),
            log: Vec::new(),
            keys: Vec::new(),
            swallow: None,
            focus_results: Vec::new(),
            forward_targets: Vec::new(),
            forward_focus: Vec::new(),
            focus_on_key_down: None,
        }
    }
}

fn describe(event: &PlatformEvent) -> Option<String> {
    Some(match event {
        PlatformEvent::Key { key, state, .. } => format!(
            "key:{}:{}",
            match key {
                Key::Named(n) => format!("{n:?}"),
                Key::Character(c) => c.clone(),
                _ => "?".into(),
            },
            if *state == ButtonState::Pressed {
                "down"
            } else {
                "up"
            }
        ),
        PlatformEvent::TextInput(s) => format!("text:{s}"),
        PlatformEvent::ImePreedit { text, .. } => format!("preedit:{text}"),
        PlatformEvent::ImeEnabled => "ime-on".into(),
        PlatformEvent::Scroll { delta, position } => match delta {
            ScrollDelta::Lines { y, .. } => format!("scroll:{y}@{},{}", position.x, position.y),
            _ => "scroll".into(),
        },
        PlatformEvent::PointerButton { button, state, .. } => {
            format!("button:{button:?}:{state:?}")
        }
        PlatformEvent::PointerMoved { .. } => "moved".into(),
        PlatformEvent::Timer(_) => "timer".into(),
        PlatformEvent::ModifiersChanged(_) => "mods".into(),
        PlatformEvent::FocusChanged(on) => format!("window-focus:{on}"),
        _ => return None,
    })
}

impl Ui for Demo {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        self.msgs.push(msg);
    }

    fn view(&self) -> Element<Msg> {
        self.tree.clone()
    }

    fn on_message(&mut self, msg: Msg, cx: &mut UiCx<'_>) {
        match &msg {
            Msg::FocusB => self.focus_results.push(cx.focus(&id("b"))),
            Msg::FocusGhost => self.focus_results.push(cx.focus(&id("ghost"))),
            Msg::AddAndFocus => {
                self.tree = column(vec![
                    Element::button("add", Msg::AddAndFocus).with_key("add"),
                    Element::button("new", Msg::Press("new")).with_key("new"),
                ]);
                self.focus_results.push(cx.focus(&id("new")));
            }
            Msg::FocusT => self.focus_results.push(cx.focus(&id("t"))),
            Msg::StartTimer => {
                cx.set_timer_after(ms(10)).expect("hẹn giờ của app");
            }
            Msg::Next => cx.focus_next(),
            Msg::Prev => cx.focus_prev(),
            Msg::Blur => cx.blur(),
            Msg::Press(_) => {}
        }
        self.msgs.push(msg);
    }

    fn on_key(&mut self, key: &KeyPress, _cx: &mut UiCx<'_>) -> EventFlow {
        self.keys.push(key.clone());
        match &self.swallow {
            Some(chord) if chord.matches(&key.key, key.modifiers) => EventFlow::Handled,
            _ => EventFlow::Continue,
        }
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
        if let Some(line) = describe(event) {
            self.log.push(line);
            self.forward_targets.push(cx.event_target().cloned());
            self.forward_focus.push(cx.focused().cloned());
        }
        if let PlatformEvent::Key {
            state: ButtonState::Pressed,
            ..
        } = event
            && let Some(to) = &self.focus_on_key_down
        {
            cx.focus(to);
        }
        EventFlow::Continue
    }
}

fn column(children: Vec<Element<Msg>>) -> Element<Msg> {
    Element::column(children)
}

/// Nút có khóa `name`, phát `Press(name)`.
fn button(name: &'static str) -> Element<Msg> {
    Element::button(name, Msg::Press(name)).with_key(name)
}

/// Nút vô hiệu (không có thông điệp).
fn disabled_button(name: &'static str) -> Element<Msg> {
    Element::new(ElementKind::Button {
        label: name.into(),
        on_press: None,
    })
    .with_key(name)
}

/// Một cột các nút theo thứ tự `names`.
fn buttons(names: &[&'static str]) -> Element<Msg> {
    column(names.iter().copied().map(button).collect())
}

/// Widget giữ phím kiểu canvas terminal: focus được, giữ mọi phím điều hướng, vùng cố định.
fn term(name: &'static str) -> Element<Msg> {
    Element::panel(vec![])
        .with_key(name)
        .width(Length::Fixed(80.0))
        .height(Length::Fixed(40.0))
        .focusable(true)
        .key_capture(KeyCapture::ALL)
}

fn harness(tree: Element<Msg>) -> Harness<Demo> {
    Harness::new(Demo::new(tree), VIEWPORT)
}

fn rect(h: &Harness<Demo>, name: &str) -> Rect {
    h.rect_of(&id(name))
        .unwrap_or_else(|| panic!("widget {name} không có trong layout"))
}

fn down(h: &mut Harness<Demo>, p: Point) {
    h.send(PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state: ButtonState::Pressed,
        position: p,
    });
}

fn up(h: &mut Harness<Demo>, p: Point) {
    h.send(PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state: ButtonState::Released,
        position: p,
    });
}

const FAR: Point = Point { x: 390.0, y: 290.0 };

// ---------------------------------------------------------------------------------------------
// Con trỏ: click, capture, hover
// ---------------------------------------------------------------------------------------------

#[test]
fn a_click_emits_exactly_one_message() {
    let mut h = harness(buttons(&["a", "b"]));
    h.click(&id("a"));
    assert_eq!(h.app().msgs, [Msg::Press("a")]);
    h.click(&id("b"));
    assert_eq!(h.app().msgs, [Msg::Press("a"), Msg::Press("b")]);
}

#[test]
fn a_click_is_one_message_one_frame_and_one_view() {
    let mut h = harness(buttons(&["a"]));
    h.hover(center(rect(&h, "a")));
    let (redraws, views) = (h.redraw_count(), h.view_count());
    let p = center(rect(&h, "a"));
    down(&mut h, p);
    up(&mut h, p);
    assert_eq!(h.app().msgs.len(), 1);
    // Nhấn (vẽ trạng thái nhấn) và nhả (thông điệp + vẽ lại): mỗi sự kiện tối đa một khung.
    assert_eq!(h.redraw_count() - redraws, 2);
    assert_eq!(
        h.view_count() - views,
        1,
        "chỉ thông điệp mới dựng lại view"
    );
}

#[test]
fn press_inside_and_release_outside_emits_nothing() {
    let mut h = harness(buttons(&["a", "b"]));
    let (a, b) = (center(rect(&h, "a")), center(rect(&h, "b")));
    down(&mut h, a);
    up(&mut h, b);
    assert!(h.app().msgs.is_empty());
    assert_eq!(
        h.ui_app().runtime().capture().owner(),
        None,
        "đã nhả capture"
    );
}

#[test]
fn dragging_away_and_back_keeps_the_capture_and_still_clicks() {
    let mut h = harness(buttons(&["a", "b"]));
    let a = center(rect(&h, "a"));
    down(&mut h, a);
    assert_eq!(h.ui_app().runtime().capture().owner(), Some(&id("a")));
    assert!(h.ui_app().runtime().state(&id("a")).unwrap().pressed);

    h.hover(FAR);
    assert_eq!(
        h.ui_app().runtime().capture().owner(),
        Some(&id("a")),
        "kéo ra xa vẫn giữ capture"
    );
    assert!(
        !h.ui_app().runtime().state(&id("a")).unwrap().pressed,
        "ra ngoài thì không vẽ là đang nhấn"
    );

    h.hover(center(rect(&h, "b")));
    assert_eq!(h.ui_app().runtime().hovered(), Some(&id("b")));
    h.hover(a);
    assert!(h.ui_app().runtime().state(&id("a")).unwrap().pressed);
    up(&mut h, a);
    assert_eq!(h.app().msgs, [Msg::Press("a")]);
}

#[test]
fn pointer_leaving_the_window_keeps_the_capture_until_release() {
    let mut h = harness(buttons(&["a"]));
    let a = center(rect(&h, "a"));
    down(&mut h, a);
    h.send(PlatformEvent::PointerLeft);
    assert_eq!(
        h.ui_app().runtime().capture().owner(),
        Some(&id("a")),
        "PointerLeft không huỷ capture (U6)"
    );
    assert_eq!(h.ui_app().runtime().hovered(), None);
    up(&mut h, FAR);
    assert!(h.app().msgs.is_empty(), "nhả ở ngoài thì không phải click");
    assert_eq!(h.ui_app().runtime().capture().owner(), None);
}

#[test]
fn a_new_press_cancels_a_capture_whose_release_was_lost() {
    let mut h = harness(buttons(&["a", "b"]));
    let (a, b) = (center(rect(&h, "a")), center(rect(&h, "b")));
    down(&mut h, a);
    h.send(PlatformEvent::PointerLeft); // nhả ngoài cửa sổ không bao giờ tới
    down(&mut h, b);
    assert_eq!(h.ui_app().runtime().capture().owner(), Some(&id("b")));
    assert!(!h.ui_app().runtime().state(&id("a")).unwrap().pressed);
    up(&mut h, b);
    assert_eq!(h.app().msgs, [Msg::Press("b")], "không click ma cho `a`");
}

#[test]
fn hover_enter_and_leave_update_runtime_state() {
    let mut h = harness(buttons(&["a", "b"]));
    assert_eq!(h.ui_app().runtime().hovered(), None);
    h.hover(center(rect(&h, "a")));
    assert_eq!(h.ui_app().runtime().hovered(), Some(&id("a")));
    assert!(h.ui_app().runtime().state(&id("a")).unwrap().hovered);
    h.hover(center(rect(&h, "b")));
    assert_eq!(h.ui_app().runtime().hovered(), Some(&id("b")));
    assert!(!h.ui_app().runtime().state(&id("a")).unwrap().hovered);
    h.hover(FAR);
    assert_eq!(h.ui_app().runtime().hovered(), None);
    h.hover(center(rect(&h, "a")));
    h.send(PlatformEvent::PointerLeft);
    assert_eq!(h.ui_app().runtime().hovered(), None);
}

#[test]
fn hover_changes_the_cursor_icon_and_buttons_use_the_pointer() {
    let tree = column(vec![
        button("a"),
        Element::label("t")
            .with_key("t")
            .width(Length::Fixed(60.0))
            .height(Length::Fixed(20.0))
            .cursor_icon(CursorIcon::Text),
        disabled_button("off"),
    ]);
    let mut h = harness(tree);
    assert_eq!(h.host().cursor(), CursorIcon::Default);
    h.hover(center(rect(&h, "a")));
    assert_eq!(h.host().cursor(), CursorIcon::Pointer);
    h.hover(center(rect(&h, "t")));
    assert_eq!(
        h.host().cursor(),
        CursorIcon::Text,
        "cursor_icon tường minh"
    );
    h.hover(center(rect(&h, "off")));
    assert_eq!(
        h.host().cursor(),
        CursorIcon::Default,
        "nút vô hiệu không đổi con trỏ"
    );
    h.hover(center(rect(&h, "a")));
    h.hover(FAR);
    assert_eq!(h.host().cursor(), CursorIcon::Default);
}

/// Host đếm số lần `set_cursor`, bọc `FakeHost`.
#[derive(Default)]
struct CursorCounter {
    inner: FakeHost,
    set_cursor_calls: usize,
}

impl UiHost for CursorCounter {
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
        self.inner.draw(list);
    }
    fn set_cursor(&mut self, icon: CursorIcon) {
        self.set_cursor_calls += 1;
        self.inner.set_cursor(icon);
    }
    fn set_ime_cursor_area(&mut self, area: Rect) -> Result<(), Error> {
        self.inner.set_ime_cursor_area(area)
    }
    fn proxy(&self) -> Option<Proxy> {
        None
    }
    fn exit(&mut self) {
        self.inner.exit();
    }
}

#[test]
fn set_cursor_is_only_called_when_the_icon_changes() {
    let mut app = UiApp::new(Demo::new(buttons(&["a"])));
    let mut host = CursorCounter::default();
    app.handle(
        PlatformEvent::Resized {
            size: VIEWPORT,
            scale_factor: 1.0,
        },
        &mut host,
    );
    app.handle(PlatformEvent::RedrawRequested, &mut host);
    let r = app.layout().get(&id("a")).unwrap().rect;
    let inside = |dx: f32| Point::new(r.origin.x + 1.0 + dx, r.origin.y + 1.0);
    let moved = |position| PlatformEvent::PointerMoved { position };
    let calls = |h: &CursorCounter| h.set_cursor_calls;

    app.handle(moved(FAR), &mut host);
    assert_eq!(calls(&host), 0, "đã là Default: không gọi");
    app.handle(moved(inside(0.0)), &mut host);
    assert_eq!(calls(&host), 1);
    app.handle(moved(inside(2.0)), &mut host);
    app.handle(moved(inside(3.0)), &mut host);
    assert_eq!(calls(&host), 1, "rê trong cùng widget: không gọi lại");
    app.handle(moved(FAR), &mut host);
    assert_eq!(calls(&host), 2);
    app.handle(moved(FAR), &mut host);
    assert_eq!(calls(&host), 2);
}

#[test]
fn moving_inside_a_widget_does_not_request_frames() {
    let mut h = harness(buttons(&["a"]));
    let r = rect(&h, "a");
    h.hover(Point::new(r.origin.x + 1.0, r.origin.y + 1.0));
    assert_eq!(h.redraw_count(), 1, "vào widget: vẽ hover");
    h.hover(Point::new(r.origin.x + 2.0, r.origin.y + 1.0));
    h.hover(Point::new(r.origin.x + 3.0, r.origin.y + 2.0));
    assert_eq!(h.redraw_count(), 1, "rê trong widget: không vẽ lại");
    h.hover(FAR);
    assert_eq!(h.redraw_count(), 2, "ra khỏi widget: vẽ lại");
    h.hover(Point::new(FAR.x - 1.0, FAR.y));
    assert_eq!(h.redraw_count(), 2, "rê ngoài widget: không vẽ lại");
    assert!(h.app().log.is_empty(), "rê chuột không tới app");
}

#[test]
fn clicking_the_child_of_a_button_hits_the_button() {
    let tree = column(vec![
        Element::button("x", Msg::Press("a"))
            .with_child(Element::label("con"))
            .with_key("a"),
    ]);
    let mut h = harness(tree);
    let child = id("a").positional_child(0);
    assert!(h.rect_of(&child).is_some());
    h.click(&child);
    assert_eq!(h.app().msgs, [Msg::Press("a")]);
    assert_eq!(h.ui_app().runtime().hovered(), Some(&id("a")));
}

#[test]
fn a_button_styled_disabled_is_as_inert_as_one_without_a_message() {
    let tree = column(vec![button("a").disabled(true), button("b")]);
    let mut h = harness(tree);
    assert_eq!(h.interactive_ids(), [id("b")]);
    h.press("Tab");
    assert_eq!(
        h.focused(),
        Some(id("b")),
        "Tab bỏ qua nút `.disabled(true)`"
    );
    let a = center(rect(&h, "a"));
    down(&mut h, a);
    up(&mut h, a);
    assert!(
        h.app().msgs.is_empty(),
        "nhấp vào nút vô hiệu không phát gì"
    );
}

#[test]
fn a_disabled_button_is_inert_but_other_widgets_still_work() {
    let mut h = harness(column(vec![disabled_button("off"), button("a")]));
    h.click(&id("off"));
    assert!(h.app().msgs.is_empty());
    assert_eq!(h.focused(), None, "không focus");
    assert_eq!(h.ui_app().runtime().hovered(), None, "không hover");
    assert_eq!(
        h.ui_app().runtime().capture().owner(),
        None,
        "không capture"
    );
    h.click(&id("a"));
    assert_eq!(h.app().msgs, [Msg::Press("a")]);
}

#[test]
fn a_widget_clipped_by_a_scroll_view_cannot_be_hit_outside_the_clip() {
    let tall = |name| button(name).height(Length::Fixed(20.0));
    let tree = column(vec![
        Element::scroll_view(vec![tall("a"), tall("b"), tall("c")])
            .with_key("sv")
            .width(Length::Fixed(100.0))
            .height(Length::Fixed(30.0)),
    ]);
    let mut h = harness(tree);
    let inner = |name| WidgetId::from_keys(["sv", name]);
    let c = h.layout().get(&inner("c")).unwrap();
    assert!(c.clip.is_some(), "c nằm trong vùng cắt của ScrollView");
    let c_center = center(c.rect);
    assert!(c_center.y > 30.0, "c nằm ngoài vùng nhìn thấy");
    h.click_at(c_center);
    assert!(h.app().msgs.is_empty(), "phần bị cắt không nhận click");
    h.click(&inner("a"));
    assert_eq!(h.app().msgs, [Msg::Press("a")]);
}

#[test]
fn hover_follows_the_layout_when_it_moves_under_a_still_pointer() {
    let mut h = harness(column(vec![button("a")]));
    let p = center(rect(&h, "a"));
    h.hover(p);
    assert_eq!(h.ui_app().runtime().hovered(), Some(&id("a")));
    assert_eq!(h.host().cursor(), CursorIcon::Pointer);
    // Một nhãn cao chen lên trên: nút trượt xuống, con trỏ đứng yên nay nằm trên nhãn.
    h.app_mut().tree = column(vec![
        Element::label("đệm")
            .with_key("pad")
            .height(Length::Fixed(100.0)),
        button("a"),
    ]);
    h.render();
    assert!(rect(&h, "a").origin.y >= 100.0);
    assert_eq!(h.ui_app().runtime().hovered(), None);
    assert_eq!(h.host().cursor(), CursorIcon::Default);
}

#[test]
fn input_before_the_first_frame_is_harmless() {
    let mut app = UiApp::new(Demo::new(buttons(&["a"])));
    let mut host = FakeHost::new();
    app.handle(
        PlatformEvent::PointerMoved {
            position: Point::new(5.0, 5.0),
        },
        &mut host,
    );
    app.handle(
        PlatformEvent::PointerButton {
            button: PointerButton::Primary,
            state: ButtonState::Pressed,
            position: Point::new(5.0, 5.0),
        },
        &mut host,
    );
    app.handle(PlatformEvent::TextInput("x".into()), &mut host);
    assert!(app.app().msgs.is_empty());
    assert_eq!(app.runtime().hovered(), None);
}

// ---------------------------------------------------------------------------------------------
// Nhấp đúp (hẹn giờ 500 ms ảo)
// ---------------------------------------------------------------------------------------------

#[test]
fn a_double_click_within_500ms_counts_two_and_a_third_counts_three() {
    let mut h = harness(buttons(&["a"]));
    assert_eq!(h.click_count(), 0);
    h.click(&id("a"));
    assert_eq!(h.click_count(), 1);
    h.advance(ms(200));
    h.click(&id("a"));
    assert_eq!(h.click_count(), 2);
    h.advance(ms(200));
    h.click(&id("a"));
    assert_eq!(h.click_count(), 3, "mỗi lần nhấn gia hạn hẹn 500 ms");
}

#[test]
fn clicks_more_than_500ms_apart_count_one() {
    let mut h = harness(buttons(&["a"]));
    h.click(&id("a"));
    h.advance(ms(499));
    h.click(&id("a"));
    assert_eq!(h.click_count(), 2, "499 ms vẫn là nhấp đúp");
    h.advance(ms(501));
    h.click(&id("a"));
    assert_eq!(h.click_count(), 1, "quá 500 ms về 1");
}

/// Biên của hạn nhấp đúp, đo từ CÙNG một lần nhấp. Hẹn 500 ms bắn khi đến hạn (`<=`), nên đúng 500 ms đã
/// hết hạn: 499 ms đếm tiếp (2), 500 và 501 ms về 1.
#[test]
fn the_double_click_window_closes_at_exactly_500ms() {
    for (gap, expected) in [(1, 2), (499, 2), (500, 1), (501, 1), (2000, 1)] {
        let mut h = harness(buttons(&["a"]));
        h.click(&id("a"));
        h.advance(ms(gap));
        h.click(&id("a"));
        assert_eq!(h.click_count(), expected, "hai lần nhấp cách {gap} ms");
    }
}

#[test]
fn clicking_a_different_widget_restarts_the_count() {
    let mut h = harness(buttons(&["a", "b"]));
    h.click(&id("a"));
    h.click(&id("b"));
    assert_eq!(h.click_count(), 1);
    h.click(&id("b"));
    assert_eq!(h.click_count(), 2);
}

#[test]
fn the_click_timer_is_internal_and_never_reaches_the_app() {
    let mut h = harness(buttons(&["a"]));
    h.click(&id("a"));
    assert_eq!(h.host().pending_timers(), 1, "hẹn giờ nhấp đúp");
    h.advance(Duration::from_secs(1));
    assert_eq!(h.host().pending_timers(), 0);
    assert!(
        !h.app().log.iter().any(|l| l == "timer"),
        "hẹn giờ nội bộ không tới app: {:?}",
        h.app().log
    );
}

#[test]
fn rapid_clicks_never_leave_more_than_one_pending_click_timer() {
    let mut h = harness(buttons(&["a"]));
    for _ in 0..10 {
        h.click(&id("a"));
        assert_eq!(h.host().pending_timers(), 1);
    }
    assert_eq!(h.click_count(), 10);
}

// ---------------------------------------------------------------------------------------------
// Mất focus cửa sổ
// ---------------------------------------------------------------------------------------------

#[test]
fn losing_window_focus_cancels_the_capture_and_the_pressed_state() {
    let mut h = harness(buttons(&["a"]));
    let a = center(rect(&h, "a"));
    down(&mut h, a);
    assert_eq!(h.host().pending_timers(), 1);
    let redraws = h.redraw_count();
    h.window_focus(false);
    assert_eq!(h.ui_app().runtime().capture().owner(), None);
    assert!(!h.ui_app().runtime().state(&id("a")).unwrap().pressed);
    assert_eq!(h.host().pending_timers(), 0, "chuỗi nhấp cũng bị bỏ");
    assert!(h.redraw_count() > redraws, "vẽ lại vòng focus nhạt");
    up(&mut h, a);
    assert!(h.app().msgs.is_empty(), "không còn click sau khi mất focus");
    assert!(h.app().log.contains(&"window-focus:false".to_string()));
}

#[test]
fn a_stray_key_release_after_losing_window_focus_is_not_forwarded() {
    let mut h = harness(column(vec![term("t"), button("b")]));
    h.click(&id("t"));
    h.send(PlatformEvent::key(
        Key::Character("a".into()),
        ButtonState::Pressed,
        false,
        Modifiers::default(),
    ));
    h.window_focus(false);
    // Lần nhả tới sau khi cửa sổ mất focus (hoặc của một lần nhấn cũ): lần nhấn tương ứng đã bị quên.
    h.send(PlatformEvent::key(
        Key::Character("a".into()),
        ButtonState::Released,
        false,
        Modifiers::default(),
    ));
    let keys: Vec<_> = h
        .app()
        .log
        .iter()
        .filter(|l| l.starts_with("key:"))
        .collect();
    assert_eq!(keys, ["key:a:down"], "không có lần nhả lạc: {keys:?}");
}

#[test]
fn window_focus_changes_request_a_frame_but_repeats_do_not() {
    let mut h = harness(buttons(&["a"]));
    h.window_focus(true);
    assert_eq!(h.redraw_count(), 0, "không đổi, đang có focus");
    h.window_focus(false);
    assert_eq!(h.redraw_count(), 1);
    h.window_focus(true);
    assert_eq!(h.redraw_count(), 2);
}

// ---------------------------------------------------------------------------------------------
// Sự kiện không widget nào nhận được chuyển tiếp cho app
// ---------------------------------------------------------------------------------------------

#[test]
fn unhandled_pointer_events_reach_the_app_and_handled_ones_do_not() {
    let mut h = harness(buttons(&["a"]));
    let p = Point::new(10.0, 200.0);
    h.scroll_at(p, 3.0);
    h.send(PlatformEvent::PointerButton {
        button: PointerButton::Secondary,
        state: ButtonState::Pressed,
        position: p,
    });
    h.send(PlatformEvent::ModifiersChanged(Modifiers::default()));
    assert_eq!(
        h.app().log,
        ["scroll:3@10,200", "button:Secondary:Pressed", "mods"]
    );
    // Nhấp nút chính và rê chuột do UI xử lý hết.
    h.app_mut().log.clear();
    h.click(&id("a"));
    assert!(h.app().log.is_empty(), "{:?}", h.app().log);
}

// ---------------------------------------------------------------------------------------------
// Focus: Tab, nhấp, vô hiệu
// ---------------------------------------------------------------------------------------------

#[test]
fn tab_and_shift_tab_cycle_in_tree_order() {
    let mut h = harness(buttons(&["a", "b", "c"]));
    assert_eq!(h.focused(), None);
    let mut seen = Vec::new();
    for _ in 0..4 {
        h.press("Tab");
        seen.push(h.focused().unwrap());
    }
    assert_eq!(seen, [id("a"), id("b"), id("c"), id("a")], "quay vòng");
    h.press("Shift+Tab");
    assert_eq!(h.focused(), Some(id("c")), "lùi quay vòng");
    h.press("Shift+Tab");
    assert_eq!(h.focused(), Some(id("b")));
    assert!(h.ui_app().runtime().state(&id("b")).unwrap().focused);
    assert!(!h.ui_app().runtime().state(&id("c")).unwrap().focused);
}

#[test]
fn shift_tab_with_no_focus_starts_from_the_last_widget() {
    let mut h = harness(buttons(&["a", "b", "c"]));
    h.press("Shift+Tab");
    assert_eq!(h.focused(), Some(id("c")));
}

#[test]
fn tab_skips_disabled_and_non_focusable_widgets() {
    let tree = column(vec![
        button("a"),
        disabled_button("off"),
        button("quiet").focusable(false),
        Element::label("chữ"),
        button("b"),
    ]);
    let mut h = harness(tree);
    h.press("Tab");
    assert_eq!(h.focused(), Some(id("a")));
    h.press("Tab");
    assert_eq!(h.focused(), Some(id("b")));
    h.press("Tab");
    assert_eq!(h.focused(), Some(id("a")));
    assert_eq!(h.interactive_ids(), [id("a"), id("quiet"), id("b")]);
}

#[test]
fn tab_with_nothing_to_focus_does_nothing() {
    let mut h = harness(column(vec![Element::label("x")]));
    h.press("Tab").press("Shift+Tab");
    assert_eq!(h.focused(), None);
    assert!(h.app().log.is_empty(), "Tab không bị chuyển tiếp");
}

#[test]
fn tab_with_ctrl_is_not_navigation() {
    let mut h = harness(buttons(&["a", "b"]));
    h.press("Ctrl+Tab");
    assert_eq!(h.focused(), None);
}

#[test]
fn clicking_a_focusable_widget_focuses_it() {
    let mut h = harness(column(vec![button("a"), term("t")]));
    h.click(&id("t"));
    assert_eq!(h.focused(), Some(id("t")));
    h.click(&id("a"));
    assert_eq!(h.focused(), Some(id("a")));
}

#[test]
fn pressing_a_non_focusable_target_or_empty_space_keeps_the_focus() {
    let mut h = harness(column(vec![button("a"), button("quiet").focusable(false)]));
    h.click(&id("a"));
    h.click(&id("quiet"));
    assert_eq!(
        h.focused(),
        Some(id("a")),
        "nút không focus được không cướp focus"
    );
    assert_eq!(h.app().msgs.len(), 2, "nhưng vẫn bấm được");
    h.click_at(FAR);
    assert_eq!(h.focused(), Some(id("a")));
}

#[test]
fn a_focused_widget_that_is_removed_clears_the_focus() {
    let mut h = harness(buttons(&["a", "b"]));
    h.click(&id("b"));
    assert_eq!(h.focused(), Some(id("b")));
    h.app_mut().tree = buttons(&["a"]);
    h.render();
    assert_eq!(h.focused(), None);
    assert!(h.ui_app().runtime().state(&id("b")).is_none());
    h.press("Tab");
    assert_eq!(h.focused(), Some(id("a")));
}

#[test]
fn a_focused_widget_that_becomes_disabled_loses_the_focus() {
    let mut h = harness(buttons(&["a"]));
    h.click(&id("a"));
    assert_eq!(h.focused(), Some(id("a")));
    h.app_mut().tree = column(vec![disabled_button("a")]);
    h.render();
    assert_eq!(h.focused(), None);
    assert!(!h.ui_app().runtime().state(&id("a")).unwrap().focused);
}

#[test]
fn focus_survives_rebuilds_of_an_unchanged_tree() {
    let mut h = harness(buttons(&["a", "b"]));
    h.press("Tab");
    h.render();
    h.render();
    assert_eq!(h.focused(), Some(id("a")));
}

#[test]
fn focus_changes_request_a_frame() {
    let mut h = harness(buttons(&["a", "b"]));
    let before = h.redraw_count();
    h.press("Tab");
    assert!(h.redraw_count() > before, "vòng focus phải được vẽ");
}

// ---------------------------------------------------------------------------------------------
// Phím: kích hoạt nút, KeyCapture, on_key, thoát focus
// ---------------------------------------------------------------------------------------------

#[test]
fn enter_and_space_activate_the_focused_button_once() {
    let mut h = harness(buttons(&["a", "b"]));
    h.press("Tab");
    h.key(NamedKey::Enter);
    assert_eq!(h.app().msgs, [Msg::Press("a")]);
    h.key(NamedKey::Space);
    assert_eq!(h.app().msgs, [Msg::Press("a"), Msg::Press("a")]);
    assert!(
        h.app().log.is_empty(),
        "nút xử lý Enter/Space (cả nhấn lẫn nhả): không chuyển tiếp: {:?}",
        h.app().log
    );
}

#[test]
fn enter_with_no_focus_or_with_ctrl_activates_nothing() {
    let mut h = harness(buttons(&["a"]));
    h.key(NamedKey::Enter);
    h.press("Tab");
    h.press("Ctrl+Enter");
    assert!(h.app().msgs.is_empty());
}

#[test]
fn a_held_key_repeats_do_not_reactivate_the_button() {
    let mut h = harness(buttons(&["a"]));
    h.press("Tab");
    for repeat in [false, true, true] {
        h.send(PlatformEvent::key(
            Key::Named(NamedKey::Space),
            ButtonState::Pressed,
            repeat,
            Modifiers::default(),
        ));
    }
    assert_eq!(h.app().msgs, [Msg::Press("a")]);
}

#[test]
fn a_capturing_widget_receives_tab_escape_and_arrows_instead_of_the_ui() {
    let mut h = harness(column(vec![term("t"), button("b")]));
    h.click(&id("t"));
    for name in [
        "Tab",
        "Shift+Tab",
        "Escape",
        "ArrowDown",
        "Enter",
        "PageUp",
        "Home",
    ] {
        h.press(name);
        assert_eq!(h.focused(), Some(id("t")), "{name} không được đổi focus");
    }
    let downs: Vec<_> = h
        .app()
        .log
        .iter()
        .filter(|l| l.ends_with(":down"))
        .collect();
    assert_eq!(
        downs,
        [
            "key:Tab:down",
            "key:Tab:down",
            "key:Escape:down",
            "key:ArrowDown:down",
            "key:Enter:down",
            "key:PageUp:down",
            "key:Home:down"
        ],
        "widget giữ phím nên app (đóng vai widget) nhận được"
    );
}

#[test]
fn a_widget_without_capture_lets_the_ui_use_navigation_keys_but_gets_the_rest() {
    let plain = Element::panel(vec![])
        .with_key("p")
        .width(Length::Fixed(80.0))
        .height(Length::Fixed(40.0))
        .focusable(true);
    let mut h = harness(column(vec![plain, button("b")]));
    h.click(&id("p"));
    h.press("Tab");
    assert_eq!(
        h.focused(),
        Some(id("b")),
        "Tab đi tiếp vì widget không giữ"
    );
    h.click(&id("p"));
    h.press("a").press("F5").press("Space");
    let downs: Vec<_> = h
        .app()
        .log
        .iter()
        .filter(|l| l.ends_with(":down"))
        .collect();
    assert_eq!(
        downs,
        ["key:a:down", "key:F5:down", "key:Space:down"],
        "phím không phải điều hướng luôn tới widget đang focus"
    );
}

#[test]
fn a_partial_capture_only_holds_its_own_groups() {
    let arrows = Element::panel(vec![])
        .with_key("p")
        .width(Length::Fixed(80.0))
        .height(Length::Fixed(40.0))
        .focusable(true)
        .key_capture(KeyCapture::NONE.with_arrows(true));
    let mut h = harness(column(vec![arrows, button("b")]));
    h.click(&id("p"));
    h.press("ArrowLeft");
    assert_eq!(h.focused(), Some(id("p")));
    h.press("Tab");
    assert_eq!(h.focused(), Some(id("b")), "Tab không bị giữ");
    assert_eq!(h.app().log, ["key:ArrowLeft:down", "key:ArrowLeft:up"]);
}

#[test]
fn app_shortcuts_run_before_a_widget_that_holds_every_key() {
    let mut h = harness(column(vec![term("t")]));
    h.app_mut().swallow = Some(KeyChord::parse("Ctrl+Shift+P").unwrap());
    h.click(&id("t"));
    h.press("Ctrl+Shift+P");
    assert_eq!(h.app().keys.len(), 1, "on_key thấy phím");
    assert!(
        h.app().log.is_empty(),
        "on_key trả Handled nên widget không nhận: {:?}",
        h.app().log
    );
    // Phím không bị nuốt thì vẫn tới widget sau on_key.
    h.press("Ctrl+Shift+O");
    assert_eq!(h.app().keys.len(), 2);
    assert_eq!(h.app().log, ["key:O:down", "key:O:up"]);
}

#[test]
fn on_key_sees_every_press_with_its_modifiers_and_repeat_flag() {
    let mut h = harness(buttons(&["a"]));
    h.press("Ctrl+K");
    h.send(PlatformEvent::key(
        Key::Named(NamedKey::F2),
        ButtonState::Pressed,
        true,
        Modifiers::default(),
    ));
    let keys = &h.app().keys;
    assert_eq!(keys.len(), 2, "lúc nhả không gọi on_key");
    assert_eq!(keys[0].key, Key::Character("k".into()));
    assert!(keys[0].modifiers.ctrl && !keys[0].modifiers.shift && !keys[0].repeat);
    assert_eq!(keys[1].key, Key::Named(NamedKey::F2));
    assert!(keys[1].repeat);
}

#[test]
fn a_handled_on_key_stops_tab_navigation_and_activation() {
    let mut h = harness(buttons(&["a", "b"]));
    h.app_mut().swallow = Some(KeyChord::parse("Tab").unwrap());
    h.press("Tab");
    assert_eq!(h.focused(), None, "on_key nuốt Tab");
    h.app_mut().swallow = None;
    h.press("Tab");
    assert_eq!(h.focused(), Some(id("a")));
}

/// r3 #3: `on_key` trả `Handled` (phím tắt thường đổi trạng thái app) thì UI tự xin đúng một khung và khung đó
/// dựng lại `view`; lần nhả của phím đó và phím `Continue` không ai nhận thì không xin thêm.
#[test]
fn a_handled_on_key_requests_one_frame_that_rebuilds_the_view() {
    let mut h = harness(buttons(&["a"]));
    h.app_mut().swallow = Some(KeyChord::parse("Ctrl+K").unwrap());
    h.render();
    let (redraws, views) = (h.redraw_count(), h.view_count());
    h.press("Ctrl+K");
    assert_eq!(h.app().keys.len(), 1);
    assert_eq!(h.redraw_count(), redraws + 1, "Handled: một khung");
    assert_eq!(h.view_count(), views + 1, "khung đó dựng lại `view`");
    h.press("Ctrl+J");
    assert_eq!(
        h.redraw_count(),
        redraws + 1,
        "Continue, không ai nhận: UI không xin khung thay app"
    );
}

#[test]
fn the_focus_escape_chord_leaves_a_widget_that_holds_tab() {
    let mut h = harness(column(vec![term("t"), button("b")]));
    h.click(&id("t"));
    h.press("Tab");
    assert_eq!(h.focused(), Some(id("t")), "bị giữ");
    h.app_mut().log.clear();
    h.press("Ctrl+Shift+F6");
    assert_eq!(h.focused(), Some(id("b")), "thoát sang vùng focus kế tiếp");
    assert!(h.app().log.is_empty(), "hợp phím thoát không tới widget");
    h.press("Ctrl+Shift+F6");
    assert_eq!(h.focused(), Some(id("t")), "quay vòng");
}

#[test]
fn the_focus_escape_chord_with_a_lone_widget_drops_the_focus() {
    let mut h = harness(column(vec![term("t")]));
    h.click(&id("t"));
    h.press("Ctrl+Shift+F6");
    assert_eq!(h.focused(), None);
    h.press("Tab");
    assert_eq!(h.focused(), Some(id("t")), "Tab vào lại được");
    // Không có focus thì chuyển tới widget đầu tiên.
    h.press("Ctrl+Shift+F6").press("Ctrl+Shift+F6");
    assert_eq!(h.focused(), Some(id("t")));
}

#[test]
fn the_focus_escape_chord_can_be_changed_or_disabled() {
    let tree = || column(vec![term("t"), button("b")]);
    let mut h = harness(tree()).with_focus_escape(Some(KeyChord::parse("Ctrl+Shift+F7").unwrap()));
    h.click(&id("t"));
    h.press("Ctrl+Shift+F6");
    assert_eq!(h.focused(), Some(id("t")), "hợp phím cũ không còn tác dụng");
    h.press("Ctrl+Shift+F7");
    assert_eq!(h.focused(), Some(id("b")));

    let mut off = harness(tree()).with_focus_escape(None);
    off.click(&id("t"));
    off.press("Ctrl+Shift+F6");
    assert_eq!(off.focused(), Some(id("t")), "tắt hợp phím thoát");
    assert_eq!(off.app().log, ["key:F6:down", "key:F6:up"], "tới widget");
}

#[test]
fn an_app_shortcut_can_override_the_focus_escape_chord() {
    let mut h = harness(column(vec![term("t"), button("b")]));
    h.app_mut().swallow = Some(KeyChord::parse("Ctrl+Shift+F6").unwrap());
    h.click(&id("t"));
    h.press("Ctrl+Shift+F6");
    assert_eq!(
        h.focused(),
        Some(id("t")),
        "on_key chạy trước hợp phím thoát"
    );
}

// ---------------------------------------------------------------------------------------------
// Văn bản, IME, phím nhả
// ---------------------------------------------------------------------------------------------

#[test]
fn text_and_ime_only_reach_the_focused_widget() {
    let mut h = harness(column(vec![term("t"), button("b")]));
    h.type_text("x").ime_preedit("ư", Some((0, 1)));
    assert!(
        h.app().log.is_empty(),
        "không focus thì bỏ: {:?}",
        h.app().log
    );
    h.click(&id("t"));
    h.type_text("é").ime_preedit("ơ", None);
    assert_eq!(h.app().log, ["text:é", "preedit:ơ"]);
}

#[test]
fn key_releases_only_go_to_the_focused_widget() {
    let mut h = harness(column(vec![term("t"), button("b")]));
    h.key(NamedKey::F5);
    assert!(h.app().log.is_empty(), "không focus thì bỏ cả nhấn lẫn nhả");
    h.click(&id("t"));
    h.key(NamedKey::Tab);
    assert_eq!(h.app().log, ["key:Tab:down", "key:Tab:up"]);
}

#[test]
fn a_released_navigation_key_that_the_widget_does_not_hold_is_dropped() {
    let mut h = harness(buttons(&["a", "b"]));
    h.key(NamedKey::Tab); // a nhận focus lúc nhấn; lúc nhả Tab không tới widget (bị nuốt)
    assert_eq!(h.focused(), Some(id("a")));
    assert!(h.app().log.is_empty(), "{:?}", h.app().log);
}

/// Một lần gõ phím như engine thật phát (`platform/mod.rs`): `Key` nhấn, rồi `TextInput` nếu phím cho ra chữ
/// (Space cho `" "`), rồi `Key` nhả.
fn type_key(h: &mut Harness<Demo>, key: Key, text: Option<&str>) {
    for state in [ButtonState::Pressed, ButtonState::Released] {
        h.send(PlatformEvent::key(
            key.clone(),
            state,
            false,
            Modifiers::default(),
        ));
        if state == ButtonState::Pressed
            && let Some(text) = text
        {
            h.type_text(text);
        }
    }
}

#[test]
fn space_on_a_focused_button_activates_it_without_leaking_text_to_the_app() {
    let mut h = harness(buttons(&["a", "b"]));
    h.press("Tab");
    type_key(&mut h, Key::Named(NamedKey::Space), Some(" "));
    assert_eq!(h.app().msgs, [Msg::Press("a")]);
    assert!(
        h.app().log.is_empty(),
        "Key(Space) + TextInput(\" \") không được rò sang app: {:?}",
        h.app().log
    );
}

#[test]
fn typing_with_a_focused_button_reaches_nobody() {
    let mut h = harness(buttons(&["a", "b"]));
    h.press("Tab");
    type_key(&mut h, Key::Character("x".into()), Some("x"));
    h.type_text("é").ime_preedit("ơ", None);
    h.send(PlatformEvent::ImeEnabled);
    assert!(h.app().msgs.is_empty());
    assert!(
        h.app().log.is_empty(),
        "nút có hành vi riêng nên nuốt chữ, phím và IME: {:?}",
        h.app().log
    );
}

#[test]
fn a_stand_in_widget_gets_the_whole_key_and_text_sequence_and_the_app_can_tell_who() {
    let mut h = harness(column(vec![term("t"), button("b")]));
    h.click(&id("t"));
    type_key(&mut h, Key::Character("x".into()), Some("x"));
    type_key(&mut h, Key::Named(NamedKey::Space), Some(" "));
    assert_eq!(
        h.app().log,
        [
            "key:x:down",
            "text:x",
            "key:x:up",
            "key:Space:down",
            "text: ",
            "key:Space:up"
        ]
    );
    assert!(
        h.app()
            .forward_targets
            .iter()
            .all(|t| t.as_ref() == Some(&id("t"))),
        "UiCx::event_target() là widget chuyển tiếp: {:?}",
        h.app().forward_targets
    );
    assert_eq!(h.app().forward_targets.len(), 6);
}

#[test]
fn moving_the_focus_from_a_stand_in_to_a_button_stops_the_forwarding() {
    let mut h = harness(column(vec![term("t"), button("b")]));
    h.click(&id("t"));
    h.type_text("x");
    h.click(&id("b"));
    assert_eq!(h.focused(), Some(id("b")));
    h.type_text("y");
    assert_eq!(h.app().log, ["text:x"]);
}

#[test]
fn press_rejects_an_unreadable_chord() {
    let result = std::panic::catch_unwind(|| {
        let mut h = harness(buttons(&["a"]));
        h.press("Ctrl+Bogus");
    });
    assert!(result.is_err());
}

// ---------------------------------------------------------------------------------------------
// UiCx: focus, focus_next, focus_prev, blur
// ---------------------------------------------------------------------------------------------

#[test]
fn cx_focus_moves_the_focus_and_reports_success() {
    let tree = column(vec![
        Element::button("go", Msg::FocusB).with_key("go"),
        button("b"),
    ]);
    let mut h = harness(tree);
    h.click(&id("go"));
    assert_eq!(h.app().focus_results, [true]);
    assert_eq!(h.focused(), Some(id("b")), "cx.focus thắng focus do nhấp");
}

#[test]
fn cx_focus_next_prev_and_blur_follow_tab_order() {
    let tree = column(vec![
        button("a"),
        Element::button("next", Msg::Next)
            .with_key("next")
            .focusable(false),
        Element::button("prev", Msg::Prev)
            .with_key("prev")
            .focusable(false),
        Element::button("blur", Msg::Blur)
            .with_key("blur")
            .focusable(false),
        button("b"),
    ]);
    let mut h = harness(tree);
    h.click(&id("next"));
    assert_eq!(h.focused(), Some(id("a")), "từ không focus: widget đầu");
    h.click(&id("next"));
    assert_eq!(h.focused(), Some(id("b")));
    h.click(&id("next"));
    assert_eq!(h.focused(), Some(id("a")), "quay vòng");
    h.click(&id("prev"));
    assert_eq!(h.focused(), Some(id("b")), "quay vòng lùi");
    h.click(&id("blur"));
    assert_eq!(h.focused(), None);
}

#[test]
fn cx_focus_for_a_widget_added_by_the_same_message_applies_after_the_rebuild() {
    let mut h = harness(column(vec![
        Element::button("add", Msg::AddAndFocus).with_key("add"),
    ]));
    h.click(&id("add"));
    assert_eq!(
        h.app().focus_results,
        [false],
        "chưa có trong cây hiện tại nên chưa focus được"
    );
    assert_eq!(h.focused(), Some(id("new")), "áp dụng sau lần dựng khung");
}

#[test]
fn a_pending_cx_focus_is_dropped_if_the_widget_never_shows_up() {
    let tree = column(vec![
        Element::button("go", Msg::FocusGhost).with_key("go"),
        button("b"),
    ]);
    let mut h = harness(tree);
    h.click(&id("go"));
    assert_eq!(h.app().focus_results, [false]);
    assert_eq!(h.focused(), Some(id("go")), "giữ focus do nhấp");
    // Về sau `ghost` xuất hiện: yêu cầu cũ đã hết hạn, không tự focus.
    h.app_mut().tree = column(vec![
        Element::button("go", Msg::FocusGhost).with_key("go"),
        button("ghost"),
    ]);
    h.render();
    assert_eq!(h.focused(), Some(id("go")));
}

// ---------------------------------------------------------------------------------------------
// id, audit_targets
// ---------------------------------------------------------------------------------------------

#[test]
fn from_keys_addresses_nested_widgets_for_clicks() {
    let tree = column(vec![
        Element::row(vec![
            Element::button("term", Msg::Press("term")).with_key("term"),
        ])
        .with_key("main"),
    ]);
    let mut h = harness(tree);
    let target = WidgetId::from_keys(["main", "term"]);
    assert_eq!(target.to_string(), "/@main/@term");
    h.click(&target);
    assert_eq!(h.app().msgs, [Msg::Press("term")]);
    assert_eq!(h.focused(), Some(target));
}

#[test]
fn audit_targets_flags_a_20_by_20_button_and_accepts_24_by_24() {
    let sized = |name, side| {
        button(name)
            .width(Length::Fixed(side))
            .height(Length::Fixed(side))
    };
    let h = harness(column(vec![
        sized("small", 20.0),
        sized("ok", 24.0),
        Element::label("chữ"),
    ]));
    let ids = h.interactive_ids();
    assert_eq!(
        ids,
        [id("small"), id("ok")],
        "nhãn không bấm được thì không kiểm"
    );
    let issues = audit_targets(h.ui_app(), &ids, 24.0);
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0].id, id("small"));
    assert_eq!(issues[0].size, Size::new(20.0, 20.0));
    assert!(audit_targets(h.ui_app(), &ids, 20.0).is_empty());
}

#[test]
fn audit_targets_flags_a_single_short_side_and_unknown_ids() {
    let h = harness(column(vec![
        button("flat")
            .width(Length::Fixed(60.0))
            .height(Length::Fixed(23.0)),
    ]));
    let ghost = id("ghost");
    let issues = audit_targets(h.ui_app(), &[id("flat"), ghost.clone()], 24.0);
    assert_eq!(issues.len(), 2);
    assert_eq!(issues[0].size, Size::new(60.0, 23.0));
    assert_eq!(issues[1].id, ghost);
    assert_eq!(issues[1].size, Size::new(0.0, 0.0), "id lạ báo 0 x 0");
}

#[test]
fn clicking_a_widget_missing_from_the_layout_panics() {
    let result = std::panic::catch_unwind(|| {
        let mut h = harness(buttons(&["a"]));
        h.click(&id("không-có"));
    });
    assert!(
        result.is_err(),
        "click vào widget không có trong layout phải panic"
    );
}

// ---------------------------------------------------------------------------------------------
// Đích của phím và văn bản (nhấn, lặp, nhả, TextInput cùng đích)
// ---------------------------------------------------------------------------------------------

fn raw_key(
    h: &mut Harness<Demo>,
    key: Key,
    state: ButtonState,
    repeat: bool,
    modifiers: Modifiers,
) {
    h.send(PlatformEvent::key(key, state, repeat, modifiers));
}

fn char_key(c: &str) -> Key {
    Key::Character(c.into())
}

/// Sự kiện phím với phím vật lý tường minh (`PlatformEvent::key` đoán theo bố cục US).
fn phys_key(
    h: &mut Harness<Demo>,
    key: Key,
    physical: PhysicalKey,
    state: ButtonState,
    repeat: bool,
    modifiers: Modifiers,
) {
    h.send(PlatformEvent::key_with_physical(
        key, physical, state, repeat, modifiers,
    ));
}

// Không dựng `Modifiers` bằng literal (struct có thể mở rộng ở engine).
#[allow(clippy::field_reassign_with_default)]
fn shift_held() -> Modifiers {
    let mut m = Modifiers::default();
    m.shift = true;
    m
}

/// Codex u6-r4 (chặn): `Shift+1` ra `"!"`, thả Shift, lặp ra `"1"`, focus đổi sang nút, nhả ra `"1"`: lần lặp và
/// lần nhả cùng phím vật lý `Digit1` nên tới terminal đã nhận lần nhấn. Trước đây (ghép theo phím logic) lần lặp
/// bị nuốt, lần nhả bị nuốt và mục `"!"` nằm lại.
#[test]
fn a_shifted_press_repeats_and_releases_to_its_target_after_shift_is_released_first() {
    let mut h = harness(column(vec![term("t"), button("b")]));
    h.click(&id("t"));
    let none = Modifiers::default();
    let one = PhysicalKey::Digit1;
    phys_key(
        &mut h,
        char_key("!"),
        one,
        ButtonState::Pressed,
        false,
        shift_held(),
    );
    h.type_text("!");
    // Thả Shift trước phím 1.
    h.send(PlatformEvent::ModifiersChanged(none));
    phys_key(&mut h, char_key("1"), one, ButtonState::Pressed, true, none);
    h.type_text("1");
    h.click(&id("b"));
    assert_eq!(h.focused(), Some(id("b")));
    phys_key(
        &mut h,
        char_key("1"),
        one,
        ButtonState::Released,
        false,
        none,
    );
    assert_eq!(
        h.app().log,
        [
            "key:!:down",
            "text:!",
            "mods",
            "key:1:down",
            "text:1",
            "key:1:up"
        ]
    );
    let t = Some(id("t"));
    assert_eq!(
        h.app().forward_targets,
        [t.clone(), t.clone(), None, t.clone(), t.clone(), t],
        "lặp, chữ và nhả tới đích của lần nhấn, không theo focus"
    );
    // Không còn mục mồ côi: nhấn lại phím 1 khi nút đang focus bị nút nuốt, và lần nhả của nó cũng bị nuốt.
    phys_key(
        &mut h,
        char_key("1"),
        one,
        ButtonState::Pressed,
        false,
        none,
    );
    phys_key(
        &mut h,
        char_key("1"),
        one,
        ButtonState::Released,
        false,
        none,
    );
    assert_eq!(h.app().log.len(), 6);
}

/// Mất focus cửa sổ giữa lúc giữ `"!"`: lần nhả `"1"` tới sau khi có lại focus không được chuyển tiếp.
#[test]
fn losing_window_focus_while_a_shifted_key_is_held_swallows_its_release() {
    let mut h = harness(column(vec![term("t"), button("b")]));
    h.click(&id("t"));
    let none = Modifiers::default();
    let one = PhysicalKey::Digit1;
    phys_key(
        &mut h,
        char_key("!"),
        one,
        ButtonState::Pressed,
        false,
        shift_held(),
    );
    h.window_focus(false);
    h.window_focus(true);
    phys_key(
        &mut h,
        char_key("1"),
        one,
        ButtonState::Released,
        false,
        none,
    );
    assert_eq!(
        h.app().log,
        ["key:!:down", "window-focus:false", "window-focus:true"]
    );
    // Lần nhấn kế tiếp ghi mục mới như thường.
    phys_key(
        &mut h,
        char_key("1"),
        one,
        ButtonState::Pressed,
        false,
        none,
    );
    phys_key(
        &mut h,
        char_key("1"),
        one,
        ButtonState::Released,
        false,
        none,
    );
    assert_eq!(&h.app().log[3..], ["key:1:down", "key:1:up"]);
}

/// Codex u6-r4 (chặn): hai phím `Unidentified` khác mã quét cùng giữ không dùng chung một mục: mỗi lần nhả tới
/// đích của chính lần nhấn của nó.
#[test]
fn two_held_unidentified_keys_release_to_their_own_targets() {
    let mut h = harness(column(vec![term("t1"), term("t2")]));
    let none = Modifiers::default();
    let (k57, k58) = (PhysicalKey::Unidentified(57), PhysicalKey::Unidentified(58));
    let unknown = || Key::Unidentified;
    h.click(&id("t1"));
    phys_key(&mut h, unknown(), k57, ButtonState::Pressed, false, none);
    h.click(&id("t2"));
    phys_key(&mut h, unknown(), k58, ButtonState::Pressed, false, none);
    phys_key(&mut h, unknown(), k57, ButtonState::Released, false, none);
    phys_key(&mut h, unknown(), k58, ButtonState::Released, false, none);
    assert_eq!(
        h.app().log,
        ["key:?:down", "key:?:down", "key:?:up", "key:?:up"]
    );
    let (t1, t2) = (Some(id("t1")), Some(id("t2")));
    assert_eq!(
        h.app().forward_targets,
        [t1.clone(), t2.clone(), t1, t2],
        "mỗi lần nhả tới widget đã nhận lần nhấn của chính phím đó"
    );
}

#[test]
fn a_key_release_goes_to_the_widget_that_got_the_press_not_to_the_current_focus() {
    let mut h = harness(column(vec![term("t"), button("b")]));
    h.click(&id("t"));
    let none = Modifiers::default();
    raw_key(&mut h, char_key("a"), ButtonState::Pressed, false, none);
    // Con chuột chuyển focus sang nút `b` trong lúc `a` còn giữ.
    h.click(&id("b"));
    assert_eq!(h.focused(), Some(id("b")));
    raw_key(&mut h, char_key("a"), ButtonState::Released, false, none);
    assert_eq!(h.app().log, ["key:a:down", "key:a:up"]);
    assert_eq!(
        h.app().forward_targets,
        [Some(id("t")), Some(id("t"))],
        "nhả tới đúng widget đã nhận lần nhấn"
    );
    assert_eq!(
        h.app().forward_focus,
        [Some(id("t")), Some(id("b"))],
        "focus đã sang `b`, đích thì không"
    );
    assert_eq!(h.app().msgs, [Msg::Press("b")]);
}

#[test]
fn key_repeats_keep_going_to_the_widget_that_got_the_first_press() {
    let mut h = harness(column(vec![term("t"), button("b")]));
    h.click(&id("t"));
    let none = Modifiers::default();
    raw_key(&mut h, char_key("a"), ButtonState::Pressed, false, none);
    h.click(&id("b"));
    raw_key(&mut h, char_key("a"), ButtonState::Pressed, true, none);
    raw_key(&mut h, char_key("a"), ButtonState::Released, false, none);
    assert_eq!(h.app().log, ["key:a:down", "key:a:down", "key:a:up"]);
    assert!(
        h.app()
            .forward_targets
            .iter()
            .all(|t| t.as_ref() == Some(&id("t"))),
        "{:?}",
        h.app().forward_targets
    );
}

#[test]
fn a_press_that_never_reached_a_widget_does_not_forward_its_release_after_a_focus_change() {
    // `b` (nút) nuốt lần nhấn `a`; focus sang terminal rồi mới nhả: lần nhả không được tới app.
    let mut h = harness(column(vec![button("b"), term("t")]));
    h.press("Tab");
    assert_eq!(h.focused(), Some(id("b")));
    let none = Modifiers::default();
    raw_key(&mut h, char_key("a"), ButtonState::Pressed, false, none);
    h.click(&id("t"));
    raw_key(&mut h, char_key("a"), ButtonState::Released, false, none);
    assert!(h.app().log.is_empty(), "{:?}", h.app().log);
}

#[test]
fn a_held_key_whose_target_is_removed_drops_its_release_even_if_the_id_comes_back() {
    let mut h = harness(column(vec![term("t"), button("b")]));
    h.click(&id("t"));
    let none = Modifiers::default();
    raw_key(&mut h, char_key("a"), ButtonState::Pressed, false, none);
    h.app_mut().tree = column(vec![button("b")]);
    h.render();
    // Cùng khóa `t` xuất hiện lại: widget mới chưa từng nhận lần nhấn nên không nhận lần nhả.
    h.app_mut().tree = column(vec![term("t"), button("b")]);
    h.render();
    raw_key(&mut h, char_key("a"), ButtonState::Released, false, none);
    assert_eq!(h.app().log, ["key:a:down"], "{:?}", h.app().log);
}

#[test]
fn text_from_an_activating_space_is_dropped_even_if_on_message_moves_the_focus() {
    // `a` phát `FocusT`; `on_message` chuyển focus sang terminal ngay trước khi `TextInput(" ")` tới.
    let mut h = harness(column(vec![
        Element::button("a", Msg::FocusT).with_key("a"),
        term("t"),
    ]));
    h.press("Tab");
    assert_eq!(h.focused(), Some(id("a")));
    type_key(&mut h, Key::Named(NamedKey::Space), Some(" "));
    assert_eq!(h.app().msgs, [Msg::FocusT]);
    assert_eq!(h.focused(), Some(id("t")), "thông điệp đã đổi focus");
    assert!(
        h.app().log.is_empty(),
        "Space kích hoạt nút nên văn bản của nó không tới terminal: {:?}",
        h.app().log
    );
    // Văn bản độc lập (không đi kèm phím) vẫn theo focus mới.
    h.type_text("é");
    assert_eq!(h.app().log, ["text:é"]);
    assert_eq!(h.app().forward_targets, [Some(id("t"))]);
}

#[test]
fn text_follows_the_press_target_when_the_focus_moves_before_it_arrives() {
    // Engine phát `Key` rồi ngay sau đó `TextInput`, không sự kiện nào chen giữa; focus chỉ có thể đổi giữa hai
    // sự kiện do chính app khi nhận lần nhấn (ở đây `on_platform_event` gọi `cx.focus(b)`).
    let mut h = harness(column(vec![term("t"), button("b")]));
    h.click(&id("t"));
    h.app_mut().focus_on_key_down = Some(id("b"));
    let none = Modifiers::default();
    raw_key(&mut h, char_key("x"), ButtonState::Pressed, false, none);
    assert_eq!(h.focused(), Some(id("b")), "app đã đổi focus");
    h.type_text("x");
    raw_key(&mut h, char_key("x"), ButtonState::Released, false, none);
    assert_eq!(h.app().log, ["key:x:down", "text:x", "key:x:up"]);
    assert_eq!(
        h.app().forward_targets,
        [Some(id("t")), Some(id("t")), Some(id("t"))]
    );
    // Đã dùng hết: văn bản kế tiếp theo focus (nút `b` nuốt).
    h.type_text("y");
    assert_eq!(h.app().log.len(), 3);
}

#[test]
fn text_after_a_press_that_an_app_shortcut_handled_is_dropped() {
    // Phím tắt không kèm Ctrl (`Ctrl+K` không bao giờ kèm chữ: bộ lọc `key_text` của engine bỏ).
    let mut h = harness(column(vec![term("t")]));
    h.app_mut().swallow = Some(KeyChord::parse("Q").unwrap());
    h.click(&id("t"));
    let none = Modifiers::default();
    raw_key(&mut h, char_key("q"), ButtonState::Pressed, false, none);
    h.type_text("q");
    raw_key(&mut h, char_key("q"), ButtonState::Released, false, none);
    assert!(h.app().log.is_empty(), "{:?}", h.app().log);
    // Sau lần nhả, văn bản độc lập lại theo focus.
    h.type_text("é");
    assert_eq!(h.app().log, ["text:é"]);
}

#[test]
fn ime_events_ignore_a_pending_key_outcome_and_follow_the_focus() {
    let mut h = harness(column(vec![term("t")]));
    h.app_mut().swallow = Some(KeyChord::parse("Ctrl+K").unwrap());
    h.click(&id("t"));
    let ctrl = Modifiers {
        ctrl: true,
        ..Modifiers::default()
    };
    // Lần nhấn bị phím tắt nuốt (văn bản đi kèm của nó sẽ bị bỏ), nhưng IME là độc lập với phím.
    raw_key(&mut h, char_key("k"), ButtonState::Pressed, false, ctrl);
    h.ime_preedit("ơ", None);
    assert_eq!(h.app().log, ["preedit:ơ"]);
}

/// r3 #4: trên Windows, phím mà IME xử lý tới dưới dạng `Key::Unidentified` không chữ (winit: `VK_PROCESSKEY`
/// → `NamedKey::Process`, engine không có tên này); thứ tự giữa `Ime::Commit` và `Key` của phím chốt chữ thì
/// engine chưa bảo đảm. Quy tắc hiện tại (`crate::keyboard`, "Thứ tự sự kiện IME"): `TextInput` tới ngay sau
/// lần nhấn có thể sinh chữ mà không ra chữ được coi là chữ của lần nhấn, nên đi tới đích của lần nhấn (`t`),
/// kể cả khi app vừa đổi focus khi nhận lần nhấn đó. Khoá hành vi tạm thời cho tới khi engine gắn nguồn cho
/// `TextInput` (việc engine trong `changes/U6.md`).
#[test]
fn an_ime_commit_right_after_a_textless_unidentified_press_goes_where_the_press_went() {
    let mut h = harness(column(vec![term("t"), term("u")]));
    h.click(&id("t"));
    h.app_mut().focus_on_key_down = Some(id("u"));
    let none = Modifiers::default();
    raw_key(&mut h, Key::Unidentified, ButtonState::Pressed, false, none);
    assert_eq!(
        h.focused(),
        Some(id("u")),
        "app đổi focus khi nhận lần nhấn"
    );
    h.type_text("ấ");
    raw_key(
        &mut h,
        Key::Unidentified,
        ButtonState::Released,
        false,
        none,
    );
    assert_eq!(h.app().log, ["key:?:down", "text:ấ", "key:?:up"]);
    assert_eq!(
        h.app().forward_targets,
        [Some(id("t")), Some(id("t")), Some(id("t"))],
        "chữ chốt đi theo lần nhấn, không theo focus mới"
    );
}

/// r3 #4: phím có tên không sinh chữ (Enter) không nạp ô văn bản: `TextInput` tới ngay sau nó là văn bản độc lập
/// và đi tới widget đang focus lúc nó tới (`u`, focus app vừa đổi), không phải đích của Enter (`t`).
#[test]
fn an_ime_commit_right_after_a_named_non_text_press_follows_the_focus() {
    let mut h = harness(column(vec![term("t"), term("u")]));
    h.click(&id("t"));
    h.app_mut().focus_on_key_down = Some(id("u"));
    let none = Modifiers::default();
    let enter = || Key::Named(NamedKey::Enter);
    raw_key(&mut h, enter(), ButtonState::Pressed, false, none);
    assert_eq!(h.focused(), Some(id("u")));
    h.type_text("ấ");
    raw_key(&mut h, enter(), ButtonState::Released, false, none);
    assert_eq!(h.app().log, ["key:Enter:down", "text:ấ", "key:Enter:up"]);
    assert_eq!(
        h.app().forward_targets,
        [Some(id("t")), Some(id("u")), Some(id("t"))],
        "chữ độc lập theo focus; lần nhả theo lần nhấn"
    );
}

// ---------------------------------------------------------------------------------------------
// Codex u6-r2: bảng đường phím, chữ hết hạn, focus đang chờ bị huỷ
// ---------------------------------------------------------------------------------------------

/// r2 #1: lần nhấn bị nút nuốt cũng được ghi; giữ phím, focus sang terminal, lần lặp và lần nhả không tới
/// terminal (nó chưa từng nhận lần nhấn), kể cả chữ đi kèm các lần lặp.
#[test]
fn repeats_and_the_release_of_a_press_a_button_swallowed_never_reach_a_newly_focused_terminal() {
    let mut h = harness(column(vec![button("b"), term("t")]));
    h.press("Tab");
    assert_eq!(h.focused(), Some(id("b")));
    let none = Modifiers::default();
    raw_key(&mut h, char_key("a"), ButtonState::Pressed, false, none);
    h.type_text("a");
    h.click(&id("t"));
    assert_eq!(h.focused(), Some(id("t")));
    for _ in 0..3 {
        raw_key(&mut h, char_key("a"), ButtonState::Pressed, true, none);
        h.type_text("a");
    }
    raw_key(&mut h, char_key("a"), ButtonState::Released, false, none);
    assert!(h.app().log.is_empty(), "{:?}", h.app().log);
    // Lần nhấn mới, sau lần nhả, tới terminal như thường.
    type_key(&mut h, char_key("a"), Some("a"));
    assert_eq!(h.app().log, ["key:a:down", "text:a", "key:a:up"]);
}

/// Lần lặp theo đích của lần nhấn cả với điều hướng: giữ Tab đi tiếp vòng focus, kể cả qua một widget giữ Tab
/// (lần lặp không phải lần nhấn mới nên terminal không nhận nó).
#[test]
fn a_held_tab_keeps_navigating_through_a_widget_that_holds_tab() {
    let mut h = harness(column(vec![button("b"), term("t"), button("c")]));
    h.press("Tab");
    let none = Modifiers::default();
    let tab = || Key::Named(NamedKey::Tab);
    raw_key(&mut h, tab(), ButtonState::Pressed, false, none);
    assert_eq!(h.focused(), Some(id("t")));
    raw_key(&mut h, tab(), ButtonState::Pressed, true, none);
    assert_eq!(h.focused(), Some(id("c")), "lần lặp điều hướng tiếp");
    raw_key(&mut h, tab(), ButtonState::Released, false, none);
    assert!(h.app().log.is_empty(), "{:?}", h.app().log);
}

/// r2 #2: `UiCx::focus` cho widget chưa có để lại yêu cầu đang chờ; mọi đường đổi focus của người dùng trước
/// khung kế tiếp huỷ nó, nên focus không tự nhảy khi widget xuất hiện. Không dùng `Harness`: nó dựng khung ngay
/// sau mỗi sự kiện, còn engine gộp khung nên người dùng kịp đổi focus trước khi khung kế tiếp được dựng.
#[test]
fn a_pending_cx_focus_is_cancelled_by_a_user_focus_change_before_the_next_frame() {
    let tree = |ghost: bool| {
        let mut children = vec![
            Element::button("go", Msg::FocusGhost).with_key("go"),
            button("b"),
        ];
        if ghost {
            children.push(button("ghost"));
        }
        column(children)
    };
    let send = |app: &mut UiApp<Demo>, host: &mut FakeHost, event: PlatformEvent| {
        app.handle(event, host);
    };
    let click = |app: &mut UiApp<Demo>, host: &mut FakeHost, name: &str| {
        let p = center(app.layout().get(&id(name)).expect("có trong layout").rect);
        for state in [ButtonState::Pressed, ButtonState::Released] {
            app.handle(
                PlatformEvent::PointerButton {
                    button: PointerButton::Primary,
                    state,
                    position: p,
                },
                host,
            );
        }
    };
    for user in ["none", "click", "tab", "window"] {
        let mut app = UiApp::new(Demo::new(tree(false))).with_draw(false);
        let mut host = FakeHost::new();
        send(
            &mut app,
            &mut host,
            PlatformEvent::Resized {
                size: VIEWPORT,
                scale_factor: 1.0,
            },
        );
        send(&mut app, &mut host, PlatformEvent::RedrawRequested);
        click(&mut app, &mut host, "go");
        assert_eq!(app.app().focus_results, [false], "{user}: đang chờ");
        let expected = match user {
            "none" => id("ghost"),
            "click" => {
                click(&mut app, &mut host, "b");
                id("b")
            }
            "tab" => {
                for state in [ButtonState::Pressed, ButtonState::Released] {
                    send(
                        &mut app,
                        &mut host,
                        PlatformEvent::key(
                            Key::Named(NamedKey::Tab),
                            state,
                            false,
                            Modifiers::default(),
                        ),
                    );
                }
                id("b")
            }
            _ => {
                send(&mut app, &mut host, PlatformEvent::FocusChanged(false));
                send(&mut app, &mut host, PlatformEvent::FocusChanged(true));
                id("go")
            }
        };
        app.app_mut().tree = tree(true);
        send(&mut app, &mut host, PlatformEvent::RedrawRequested);
        assert_eq!(
            app.runtime().focused(),
            Some(&expected),
            "{user}: chỉ khi người dùng không đổi focus thì yêu cầu mới được áp dụng"
        );
    }
}

/// `UiApp` không vẽ, đã dựng khung đầu với `tree`. Dùng khi test cần nhiều sự kiện giữa hai khung (engine gộp
/// khung; `Harness` dựng khung ngay sau mỗi sự kiện).
fn bare_app(tree: Element<Msg>) -> (UiApp<Demo>, FakeHost) {
    let mut app = UiApp::new(Demo::new(tree)).with_draw(false);
    let mut host = FakeHost::new();
    app.handle(
        PlatformEvent::Resized {
            size: VIEWPORT,
            scale_factor: 1.0,
        },
        &mut host,
    );
    app.handle(PlatformEvent::RedrawRequested, &mut host);
    (app, host)
}

/// Nhấp `name`; trả scope của lần nhả (cho `post` ngay sau).
fn bare_click(app: &mut UiApp<Demo>, host: &mut FakeHost, name: &str) -> EventScope {
    let p = center(app.layout().get(&id(name)).expect("có trong layout").rect);
    let [pressed, released] =
        [ButtonState::Pressed, ButtonState::Released].map(|state| PlatformEvent::PointerButton {
            button: PointerButton::Primary,
            state,
            position: p,
        });
    app.handle(pressed, host);
    app.handle(released, host)
}

/// r3 #1: `cx.focus(b)` cho widget `b` **có** trong cây mà không focus được (vô hiệu, `focusable(false)`) bị từ
/// chối ngay và không được nhớ: `b` đủ điều kiện ở khung sau cũng không tự lấy focus. Chỉ widget **chưa có**
/// trong cây mới thành yêu cầu chờ (đối chứng `absent`).
#[test]
fn cx_focus_on_a_present_but_unfocusable_widget_is_refused_and_not_remembered() {
    let tree = |b: &str| {
        let mut children = vec![Element::button("go", Msg::FocusB).with_key("go")];
        match b {
            "disabled" => children.push(disabled_button("b")),
            "unfocusable" => children.push(button("b").focusable(false)),
            "absent" => {}
            _ => children.push(button("b")),
        }
        column(children)
    };
    for case in ["disabled", "unfocusable", "absent"] {
        let (mut app, mut host) = bare_app(tree(case));
        bare_click(&mut app, &mut host, "go");
        assert_eq!(app.app().focus_results, [false], "{case}");
        assert_eq!(app.runtime().focused(), Some(&id("go")), "{case}");
        // Trước khung kế tiếp, app làm `b` đủ điều kiện (bật lại / cho focus được / thêm vào cây).
        app.app_mut().tree = tree("enabled");
        app.handle(PlatformEvent::RedrawRequested, &mut host);
        let expected = if case == "absent" { id("b") } else { id("go") };
        assert_eq!(
            app.runtime().focused(),
            Some(&expected),
            "{case}: chỉ yêu cầu cho widget chưa có mới được nhớ"
        );
    }
}

/// r3 #1: lời gọi bị từ chối cũng huỷ yêu cầu chờ của lời gọi trước (lời gọi sau cùng quyết định).
#[test]
fn a_refused_cx_focus_cancels_an_earlier_pending_request() {
    let tree = |ghost: bool| {
        let mut children = vec![button("go"), disabled_button("b")];
        if ghost {
            children.push(button("ghost"));
        }
        column(children)
    };
    let (mut app, mut host) = bare_app(tree(false));
    let scope = bare_click(&mut app, &mut host, "go");
    app.post(scope, [Msg::FocusGhost, Msg::FocusB], &mut host);
    assert_eq!(app.app().focus_results, [false, false]);
    app.app_mut().tree = tree(true);
    app.handle(PlatformEvent::RedrawRequested, &mut host);
    assert_eq!(
        app.runtime().focused(),
        Some(&id("go")),
        "`ghost` xuất hiện nhưng yêu cầu của nó đã bị lời gọi sau huỷ"
    );
}

/// r2 #3: phím không sinh chữ (Tab) không để lại gì cho `TextInput` kế tiếp, và chữ chờ của một lần nhấn hết
/// hạn ở sự kiện khác: văn bản độc lập (dán, IME) sau một lần nhấp tới widget đang focus.
#[test]
fn standalone_text_after_a_click_reaches_the_focused_terminal_whatever_key_is_held() {
    let mut h = harness(column(vec![button("b"), button("c"), term("t")]));
    h.click(&id("b"));
    let none = Modifiers::default();
    let tab = || Key::Named(NamedKey::Tab);
    raw_key(&mut h, tab(), ButtonState::Pressed, false, none);
    assert_eq!(h.focused(), Some(id("c")));
    h.click(&id("t"));
    h.type_text("é");
    raw_key(&mut h, tab(), ButtonState::Released, false, none);
    assert_eq!(h.app().log, ["text:é"]);
    // Phím chữ mà nút nuốt, không ra chữ (phím chết, hay chữ bị bộ lọc trùng IME của engine bỏ): chữ chờ của nó
    // hết hạn ở lần nhấp, văn bản dán sau đó không bị bỏ theo lần nhấn.
    h.click(&id("c"));
    raw_key(&mut h, char_key("a"), ButtonState::Pressed, false, none);
    h.click(&id("t"));
    h.type_text("ü");
    raw_key(&mut h, char_key("a"), ButtonState::Released, false, none);
    assert_eq!(h.app().log, ["text:é", "text:ü"]);
    assert_eq!(h.app().forward_targets, [Some(id("t")), Some(id("t"))]);
}

// ---------------------------------------------------------------------------------------------
// Capture qua lần dựng lại khi chủ bị vô hiệu
// ---------------------------------------------------------------------------------------------

#[test]
fn a_press_survives_neither_a_disabled_frame_nor_the_rebuild_that_enables_it_again() {
    let gated = |enabled: bool| column(vec![button("a").disabled(!enabled)]);
    let mut h = harness(gated(true));
    let a = center(rect(&h, "a"));
    down(&mut h, a);
    assert_eq!(h.ui_app().runtime().capture().owner(), Some(&id("a")));
    h.app_mut().tree = gated(false);
    h.render();
    assert_eq!(
        h.ui_app().runtime().capture().owner(),
        None,
        "chủ capture bị vô hiệu: huỷ capture khi chốt khung"
    );
    assert!(!h.ui_app().runtime().state(&id("a")).unwrap().pressed);
    h.app_mut().tree = gated(true);
    h.render();
    up(&mut h, a);
    assert!(
        h.app().msgs.is_empty(),
        "lần nhả sau khi bật lại không phải click: {:?}",
        h.app().msgs
    );
    assert!(!h.ui_app().runtime().state(&id("a")).unwrap().pressed);
    // Nhấp mới vẫn chạy bình thường.
    h.click(&id("a"));
    assert_eq!(h.app().msgs, [Msg::Press("a")]);
}

// ---------------------------------------------------------------------------------------------
// Widget bị cắt hoàn toàn (ScrollView)
// ---------------------------------------------------------------------------------------------

/// Cuộn `sv` cao `view_h` chứa ba nút `a`, `b`, `c` cao `item_h`, rộng 100 dp, xếp dọc từ y = 0.
fn scrolled(view_h: f32, item_h: f32) -> Element<Msg> {
    let item = |name| {
        button(name)
            .width(Length::Fixed(100.0))
            .height(Length::Fixed(item_h))
    };
    column(vec![
        Element::scroll_view(vec![item("a"), item("b"), item("c")])
            .with_key("sv")
            .width(Length::Fixed(100.0))
            .height(Length::Fixed(view_h)),
    ])
}

fn inner(name: &str) -> WidgetId {
    WidgetId::from_keys(["sv", name])
}

#[test]
fn tab_skips_a_widget_that_is_clipped_out_entirely_but_not_one_that_is_partly_visible() {
    // a: 0..40 (thấy hết), b: 40..80 (thấy 20), c: 80..120 (cắt hoàn toàn).
    let mut h = harness(scrolled(60.0, 40.0));
    assert!(h.layout().get(&inner("c")).unwrap().clip.is_some());
    assert_eq!(h.interactive_ids(), [inner("a"), inner("b")]);
    h.press("Tab");
    assert_eq!(h.focused(), Some(inner("a")));
    h.press("Shift+Tab");
    assert_eq!(
        h.focused(),
        Some(inner("b")),
        "lùi từ `a` quay vòng: bỏ qua `c` (cắt hoàn toàn), tới `b` (cắt một phần vẫn vào vòng focus)"
    );
    // U7 r4 #3: `b` được cuộn vào kèm vòng focus 2 dp (độ lệch 22, không phải 20), nên `c` lộ 2 dp (58..60): giờ nó cắt
    // một phần và vào vòng focus.
    h.press("Tab");
    assert_eq!(h.focused(), Some(inner("c")), "vừa lộ ra một phần");
    assert!(h.app().msgs.is_empty());
}

#[test]
fn a_focused_widget_that_becomes_clipped_out_loses_the_focus_and_enter_does_nothing() {
    let mut h = harness(scrolled(200.0, 40.0));
    h.click(&inner("c"));
    assert_eq!(h.focused(), Some(inner("c")));
    assert_eq!(h.app().msgs, [Msg::Press("c")]);
    // Vùng nhìn thu nhỏ: `c` bị cắt hoàn toàn.
    h.app_mut().tree = scrolled(60.0, 40.0);
    h.render();
    assert_eq!(h.focused(), None, "mất focus khi bị cắt hoàn toàn");
    h.press("Enter");
    h.key(NamedKey::Space);
    assert_eq!(
        h.app().msgs,
        [Msg::Press("c")],
        "Enter/Space không kích hoạt `c`"
    );
    // Vùng nhìn rộng lại: `c` focus được lại (nhưng không tự lấy lại focus).
    h.app_mut().tree = scrolled(200.0, 40.0);
    h.render();
    assert_eq!(h.focused(), None);
    assert_eq!(h.interactive_ids().len(), 3);
}

/// Codex u6-r4 (nên sửa): nút đang được nhấn chuột mà bị cắt hoàn toàn ở một khung thì mất capture và trạng thái
/// nhấn; hiện lại trước lúc nhả cũng không phát click (cùng chính sách với nút bị vô hiệu ở
/// `a_press_survives_neither_a_disabled_frame_nor_the_rebuild_that_enables_it_again`).
#[test]
fn a_press_survives_neither_a_clipped_out_frame_nor_the_rebuild_that_shows_it_again() {
    let mut h = harness(scrolled(200.0, 40.0));
    let c = center(h.rect_of(&inner("c")).expect("`c` có trong layout"));
    down(&mut h, c);
    assert_eq!(h.ui_app().runtime().capture().owner(), Some(&inner("c")));
    assert!(h.ui_app().runtime().state(&inner("c")).unwrap().pressed);
    // Vùng nhìn thu nhỏ: `c` bị cắt hoàn toàn ở khung này.
    h.app_mut().tree = scrolled(60.0, 40.0);
    h.render();
    assert_eq!(
        h.ui_app().runtime().capture().owner(),
        None,
        "chủ capture bị cắt hoàn toàn: huỷ capture khi chốt khung"
    );
    assert!(!h.ui_app().runtime().state(&inner("c")).unwrap().pressed);
    // Hiện lại trước lúc nhả, nhả đúng chỗ cũ (lại nằm trong `c`).
    h.app_mut().tree = scrolled(200.0, 40.0);
    h.render();
    up(&mut h, c);
    assert!(
        h.app().msgs.is_empty(),
        "lần nhả sau khi hiện lại không phải click: {:?}",
        h.app().msgs
    );
    assert!(!h.ui_app().runtime().state(&inner("c")).unwrap().pressed);
    // Nhấp mới vẫn chạy bình thường.
    h.click(&inner("c"));
    assert_eq!(h.app().msgs, [Msg::Press("c")]);
}

/// Đối chứng: cắt **một phần** không huỷ capture, lần nhả trong phần còn thấy vẫn là click.
#[test]
fn a_press_survives_a_frame_where_its_owner_is_only_partly_clipped() {
    let mut h = harness(scrolled(200.0, 40.0));
    // `b`: 40..80; vùng nhìn 60 còn thấy 40..60.
    let p = Point::new(50.0, 50.0);
    down(&mut h, p);
    assert_eq!(h.ui_app().runtime().capture().owner(), Some(&inner("b")));
    h.app_mut().tree = scrolled(60.0, 40.0);
    h.render();
    assert_eq!(h.ui_app().runtime().capture().owner(), Some(&inner("b")));
    up(&mut h, p);
    assert_eq!(h.app().msgs, [Msg::Press("b")]);
}

#[test]
fn audit_targets_measures_the_visible_hit_area_not_the_layout_box() {
    // `b` cao 40 dp nhưng chỉ lộ 20 dp: vùng bấm thật nhỏ hơn 24 dp.
    let h = harness(scrolled(60.0, 40.0));
    assert_eq!(h.layout().get(&inner("b")).unwrap().rect.size.height, 40.0);
    let ids = h.interactive_ids();
    let issues = audit_targets(h.ui_app(), &ids, 24.0);
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0].id, inner("b"));
    assert_eq!(issues[0].size, Size::new(100.0, 20.0));
    assert_eq!(
        issues[0].region,
        Rect::new(Point::new(0.0, 40.0), Size::new(100.0, 20.0)),
        "vùng bấm là phần lộ ra"
    );
    // `c` bị cắt hoàn toàn nên đã không nằm trong `interactive_ids`; nếu đưa vào thì báo vùng bấm rỗng.
    let with_c = [inner("c")];
    let issues = audit_targets(h.ui_app(), &with_c, 24.0);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].size.height, 0.0, "một chiều bằng 0: {issues:?}");
}

/// Review overlay-r6 #1 (chuyển từ test đơn vị của `testing/targets.rs` khi audit chuyển sang đọc chỉ mục input,
/// overlay-r8): nút 40 x 40 chỉ còn 4 x 40 trong cửa sổ 100 x 100 được đo 4 x 40 như hit-test, dù không có `ScrollView`
/// nào; nằm hẳn ngoài cửa sổ thì có một chiều bằng 0.
#[test]
fn audit_targets_measures_the_target_through_the_window_edge() {
    let at = |x: f32, y: f32| {
        let tree = column(vec![
            button("b")
                .width(Length::Fixed(40.0))
                .height(Length::Fixed(40.0)),
        ])
        .padding(Insets::new(y, 0.0, 0.0, x));
        let h = Harness::new(Demo::new(tree), Size::new(100.0, 100.0));
        assert_eq!(
            rect(&h, "b"),
            Rect::new(Point::new(x, y), Size::new(40.0, 40.0)),
            "tiền đề: hộp layout nguyên 40 x 40 tại ({x}, {y})"
        );
        audit_targets(h.ui_app(), &[id("b")], 24.0)
    };
    assert!(at(10.0, 10.0).is_empty(), "trọn trong cửa sổ");
    let issues = at(96.0, 10.0);
    assert_eq!(issues.len(), 1, "mép phải cắt: 40 x 40 chỉ còn 4 x 40");
    assert_eq!(issues[0].size, Size::new(4.0, 40.0));
    assert_eq!(at(10.0, 90.0)[0].size, Size::new(40.0, 10.0));
    assert_eq!(
        at(100.0, 10.0)[0].size.width,
        0.0,
        "hẳn ngoài cửa sổ: một chiều bằng 0"
    );
}

// ---------------------------------------------------------------------------------------------
// Widget có vùng rỗng (kích thước 0), có hoặc không có clip
// ---------------------------------------------------------------------------------------------

/// Codex u6-r5 (nên sửa): chính sách "vùng rỗng không nhận focus/điểm trỏ/Enter/Space" áp cho mọi widget mà
/// `rect` giao `clip` rộng hoặc cao bằng 0, không chỉ widget bị cắt: `rect` kích thước 0 mà `clip` là `None`
/// (trước đây vẫn vào thứ tự focus) cũng là vùng rỗng.
///
/// Cột `a`, `b` (cỡ `w` x `hgt`), `c`; khi `scrolled` thì cả ba nằm trong một `ScrollView` đủ lớn (nên `clip` là
/// `Some` mà không cắt gì).
fn with_sized_b(w: f32, hgt: f32, scrolled: bool) -> Element<Msg> {
    let item = |name: &'static str, w: f32, hgt: f32| {
        button(name)
            .width(Length::Fixed(w))
            .height(Length::Fixed(hgt))
    };
    let items = vec![
        item("a", 100.0, 20.0),
        item("b", w, hgt),
        item("c", 100.0, 20.0),
    ];
    if scrolled {
        column(vec![
            Element::scroll_view(items)
                .with_key("sv")
                .width(Length::Fixed(100.0))
                .height(Length::Fixed(200.0)),
        ])
    } else {
        column(items)
    }
}

/// Id của `name` trong `with_sized_b`.
fn sized_id(name: &str, scrolled: bool) -> WidgetId {
    if scrolled { inner(name) } else { id(name) }
}

const EMPTY_SIZES: [(f32, f32); 3] = [(0.0, 10.0), (10.0, 0.0), (0.0, 0.0)];

#[test]
fn a_zero_sized_widget_is_not_focusable_or_clickable_with_or_without_a_clip() {
    for scrolled in [false, true] {
        for (w, hgt) in EMPTY_SIZES {
            let case = format!("{w} x {hgt}, scrolled = {scrolled}");
            let (a, b, c) = (
                sized_id("a", scrolled),
                sized_id("b", scrolled),
                sized_id("c", scrolled),
            );
            let mut h = harness(with_sized_b(w, hgt, scrolled));
            let node = h.layout().get(&b).expect("`b` có trong layout");
            assert!(
                node.rect.size.width == 0.0 || node.rect.size.height == 0.0,
                "{case}: layout phải cho `b` một chiều bằng 0: {:?}",
                node.rect
            );
            assert_eq!(node.clip.is_some(), scrolled, "{case}");
            let origin = node.rect.origin;
            assert_eq!(h.interactive_ids(), [a.clone(), c.clone()], "{case}");
            for expected in [&a, &c, &a] {
                h.press("Tab");
                assert_eq!(h.focused().as_ref(), Some(expected), "{case}: Tab bỏ `b`");
            }
            h.press("Shift+Tab");
            assert_eq!(h.focused(), Some(c.clone()), "{case}");
            // `UiCx::focus` từ chối `b`.
            h.post([Msg::FocusB]);
            assert_eq!(h.app().focus_results, [false], "{case}");
            assert_eq!(h.focused(), Some(c.clone()), "{case}");
            // Không nhận điểm trỏ ở chính góc của nó.
            h.click_at(origin);
            assert!(
                !h.app().msgs.contains(&Msg::Press("b")),
                "{case}: {:?}",
                h.app().msgs
            );
        }
    }
}

#[test]
fn a_focused_widget_that_shrinks_to_zero_loses_the_focus_and_enter_space_do_nothing() {
    for scrolled in [false, true] {
        for (w, hgt) in EMPTY_SIZES {
            let case = format!("{w} x {hgt}, scrolled = {scrolled}");
            let b = sized_id("b", scrolled);
            let mut h = harness(with_sized_b(100.0, 20.0, scrolled));
            h.click(&b);
            assert_eq!(h.focused(), Some(b.clone()), "{case}");
            assert_eq!(h.app().msgs, [Msg::Press("b")], "{case}");
            h.app_mut().tree = with_sized_b(w, hgt, scrolled);
            h.render();
            assert_eq!(h.focused(), None, "{case}: mất focus khi vùng rỗng");
            h.press("Enter");
            h.key(NamedKey::Space);
            assert_eq!(h.app().msgs, [Msg::Press("b")], "{case}: không kích hoạt");
            // Lớn lại: focus được lại nhưng không tự lấy lại focus.
            h.app_mut().tree = with_sized_b(100.0, 20.0, scrolled);
            h.render();
            assert_eq!(h.focused(), None, "{case}");
            assert_eq!(h.interactive_ids().len(), 3, "{case}");
        }
    }
}

#[test]
fn a_press_survives_neither_a_zero_sized_frame_nor_the_rebuild_that_restores_it() {
    let b = id("b");
    let mut h = harness(with_sized_b(100.0, 20.0, false));
    let p = center(h.rect_of(&b).expect("`b` có trong layout"));
    down(&mut h, p);
    assert_eq!(h.ui_app().runtime().capture().owner(), Some(&b));
    h.app_mut().tree = with_sized_b(0.0, 20.0, false);
    h.render();
    assert_eq!(h.ui_app().runtime().capture().owner(), None);
    assert!(!h.ui_app().runtime().state(&b).unwrap().pressed);
    h.app_mut().tree = with_sized_b(100.0, 20.0, false);
    h.render();
    up(&mut h, p);
    assert!(h.app().msgs.is_empty(), "{:?}", h.app().msgs);
}

/// Viewport 0 là đầu vào layout hợp lệ: các nút `Fill` có cỡ 0 nên không có gì để focus hay bấm.
#[test]
fn nothing_is_focusable_or_clickable_in_a_zero_viewport() {
    let fill = |name: &'static str| {
        button(name)
            .width(Length::Fill(1.0))
            .height(Length::Fill(1.0))
    };
    let mut h = Harness::new(
        Demo::new(column(vec![fill("a"), fill("b")])),
        Size::new(0.0, 0.0),
    );
    for name in ["a", "b"] {
        let r = h.rect_of(&id(name)).expect("có trong layout");
        assert!(r.size.width == 0.0 || r.size.height == 0.0, "{name}: {r:?}");
    }
    assert!(h.interactive_ids().is_empty());
    h.press("Tab");
    h.press("Shift+Tab");
    assert_eq!(h.focused(), None);
    h.press("Enter");
    h.key(NamedKey::Space);
    h.click_at(Point::new(0.0, 0.0));
    assert!(h.app().msgs.is_empty(), "{:?}", h.app().msgs);
}

// ---------------------------------------------------------------------------------------------
// Nhãn chỉ có cursor_icon: là đích con trỏ, không phải widget tương tác
// ---------------------------------------------------------------------------------------------

#[test]
fn a_label_with_only_a_cursor_icon_is_a_pointer_target_but_not_interactive() {
    let label = |name: &'static str| {
        Element::label(name)
            .with_key(name)
            .width(Length::Fixed(60.0))
            .height(Length::Fixed(20.0))
    };
    let mut h = harness(column(vec![
        label("t").cursor_icon(CursorIcon::Text),
        label("f").focusable(true),
        button("a"),
    ]));
    assert_eq!(
        h.interactive_ids(),
        [id("f"), id("a")],
        "nhãn chỉ có cursor_icon không nhận click hay focus"
    );
    h.press("Tab");
    assert_eq!(h.focused(), Some(id("f")), "Tab bỏ qua `t`");
    // Vẫn hover và đổi con trỏ.
    h.click(&id("a"));
    assert_eq!(h.click_count(), 1);
    assert_eq!(h.host().pending_timers(), 1);
    h.click(&id("t"));
    assert_eq!(h.host().cursor(), CursorIcon::Text);
    assert_eq!(
        h.click_count(),
        1,
        "nhấn vào `t` không đếm nhấp: {}",
        h.click_count()
    );
    assert_eq!(
        h.host().pending_timers(),
        0,
        "nhấn vào đích không tương tác cắt chuỗi nhấp"
    );
    assert_eq!(
        h.focused(),
        Some(id("a")),
        "nút `a` nhận focus lúc nhấp, `t` không đổi"
    );
}

// ---------------------------------------------------------------------------------------------
// Hẹn giờ: của UI và của app đi hai đường riêng
// ---------------------------------------------------------------------------------------------

#[test]
fn click_timers_never_reach_the_app_and_never_disturb_the_apps_own_timers() {
    let timer_events = |h: &Harness<Demo>| h.app().log.iter().filter(|l| *l == "timer").count();
    let mut h = harness(column(vec![
        Element::button("t", Msg::StartTimer).with_key("t"),
        button("a"),
    ]));
    h.click(&id("t"));
    assert_eq!(h.host().pending_timers(), 2, "hẹn của app + hẹn nhấp đúp");
    h.click(&id("a"));
    assert_eq!(
        h.host().pending_timers(),
        2,
        "hẹn nhấp đúp cũ bị huỷ và thay; hẹn của app còn nguyên"
    );
    h.advance(ms(10));
    assert_eq!(timer_events(&h), 1, "hẹn của app tới app đúng một lần");
    assert_eq!(h.host().pending_timers(), 1);
    h.advance(Duration::from_secs(1));
    assert_eq!(timer_events(&h), 1, "hẹn nhấp đúp không tới app");
    assert_eq!(h.host().pending_timers(), 0);
}
