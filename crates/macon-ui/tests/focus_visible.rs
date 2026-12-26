//! Test của quy tắc hiện vòng focus (#150): vòng chỉ vẽ khi focus đến từ bàn phím. Mỗi test một đường đổi focus hay một loại
//! phím; bảng quy tắc ở `changes/U-FOCUS-VISIBLE.md`. Đọc vòng từ danh sách vẽ đã present. Thuần CPU: `FakeHost`.

use macon_ui::app::UiCx;
use macon_ui::components::{Element, KeyCapture};
use macon_ui::engine::display_list::{DisplayList, Primitive};
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::input::{ButtonState, Key as InputKey, Modifiers, NamedKey, PointerButton};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::{Key, WidgetId};
use macon_ui::layouts::Length;
use macon_ui::runtime::{EventFlow, KeyPress, Ui};
use macon_ui::testing::Harness;
use macon_ui::themes::Theme;
use macon_ui::widgets::list::{ListItem, ListView};
use macon_ui::widgets::menu::{Menu, MenuItem};
use macon_ui::widgets::modal::Modal;
use macon_ui::widgets::popup::Anchor;
use macon_ui::widgets::radio::RadioGroup;
use macon_ui::widgets::slider::Slider;
use macon_ui::widgets::text_area::TextArea;
use macon_ui::widgets::text_input::TextInput;

const VIEWPORT: Size = Size {
    width: 400.0,
    height: 640.0,
};

#[derive(Debug, Clone, Copy, PartialEq)]
enum Overlay {
    Menu,
    Modal,
}

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Nothing,
    Open(Overlay),
    Close,
    /// `UiCx::focus` tới phần tử có khoá này trong cột.
    Focus(&'static str),
    Pick(usize),
}

struct Demo {
    theme: Theme,
    /// Các phần tử trong cột tắt vòng focus riêng (`Element::focus_ring(false)`).
    bare: bool,
    /// Số phím mà phần tử giữ phím đã chuyển tiếp cho app.
    forwarded: usize,
    open: Option<Overlay>,
    picked: Vec<usize>,
}

impl Demo {
    fn new() -> Self {
        Self {
            theme: Theme::light(),
            bare: false,
            forwarded: 0,
            open: None,
            picked: Vec::new(),
        }
    }
}

impl Ui for Demo {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Open(overlay) => self.open = Some(overlay),
            Msg::Close => self.open = None,
            Msg::Pick(i) => {
                self.picked.push(i);
                self.open = None;
            }
            Msg::Nothing | Msg::Focus(_) => {}
        }
    }

    fn on_message(&mut self, msg: Msg, cx: &mut UiCx<'_>) {
        if let Msg::Focus(key) = msg {
            cx.focus(&at(key));
        }
        self.update(msg);
    }

    fn on_key(&mut self, key: &KeyPress, cx: &mut UiCx<'_>) -> EventFlow {
        match &key.key {
            InputKey::Character(c) if key.modifiers.ctrl && c == "j" => {
                cx.focus(&at("b"));
                EventFlow::Handled
            }
            InputKey::Character(c) if key.modifiers.ctrl && c == "s" => EventFlow::Handled,
            _ => EventFlow::Continue,
        }
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, _cx: &mut UiCx<'_>) -> EventFlow {
        self.forwarded += usize::from(matches!(event, PlatformEvent::Key { .. }));
        EventFlow::Continue
    }

    fn view(&self) -> Element<Msg> {
        let items =
            (0..3).map(|i| ListItem::new(format!("i{i}"), format!("Item {i}"), Msg::Nothing));
        let children = vec![
            Element::button("A", Msg::Nothing).with_key("a"),
            Element::button("B", Msg::Nothing).with_key("b"),
            Element::button("Jump", Msg::Focus("b")).with_key("jump"),
            Element::button("Menu", Msg::Open(Overlay::Menu)).with_key("menu-button"),
            Element::button("Dialog", Msg::Open(Overlay::Modal)).with_key("modal-button"),
            Element::text_input(TextInput::new("text", |_| Msg::Nothing)).with_key("field"),
            Element::text_area(TextArea::new("text", |_| Msg::Nothing))
                .height(Length::Fixed(60.0))
                .with_key("area"),
            Element::radio_group(RadioGroup::new(["x", "y"], Some(0), |_| Msg::Nothing))
                .with_key("radio"),
            Element::slider(Slider::new(0.5, |_| Msg::Nothing)).with_key("slider"),
            Element::list(ListView::flat(items.collect())).with_key("list"),
            Element::panel(vec![])
                .height(Length::Fixed(40.0))
                .width(Length::Fixed(80.0))
                .focusable(true)
                .key_capture(KeyCapture::ALL)
                .with_key("terminal"),
        ];
        let children = children
            .into_iter()
            .map(|child| child.focus_ring(!self.bare));
        let body = Element::column(children.collect())
            .gap(8.0)
            .with_key("body");
        let mut layers = vec![body];
        match self.open {
            Some(Overlay::Menu) => {
                let menu = Menu::new(Anchor::Widget(Key::new("menu-button")), Msg::Close);
                let labels = ["Alpha", "Beta", "Gamma"];
                let menu = labels.iter().enumerate().fold(menu, |menu, (i, label)| {
                    menu.item(MenuItem::new(i.to_string(), *label, Msg::Pick(i)))
                });
                let off = MenuItem::new("off", "Off", Msg::Nothing).enabled(false);
                layers.push(Element::menu(menu.item(off)).with_key("menu"));
            }
            Some(Overlay::Modal) => {
                let content = Element::column(vec![
                    Element::button("Ok", Msg::Close).with_key("ok"),
                    Element::button("Cancel", Msg::Close).with_key("cancel"),
                ])
                .with_key("content");
                let modal = Modal::new(content).on_dismiss(Msg::Close);
                layers.push(Element::modal(modal).with_key("modal"));
            }
            None => {}
        }
        Element::stack(layers)
    }

    fn theme(&self) -> Theme {
        self.theme
    }
}

fn at(key: &str) -> WidgetId {
    WidgetId::from_keys(["body", key])
}

fn item(key: &str) -> WidgetId {
    WidgetId::from_keys(["menu", "macon.menu.scroll", "macon.menu.items", key])
}

fn start() -> Harness<Demo> {
    Harness::new(Demo::new(), VIEWPORT)
}

fn started_with(change: impl FnOnce(&mut Theme)) -> Harness<Demo> {
    let mut app = Demo::new();
    change(&mut app.theme);
    Harness::new(app, VIEWPORT)
}

/// Mọi vòng focus trong danh sách vẽ.
fn rings_in(list: &DisplayList, out: &mut Vec<Rect>) {
    let colour = Theme::light().colors.focus_ring;
    for p in list.iter() {
        match p {
            Primitive::Clip(group) => rings_in(group.content(), out),
            Primitive::Rect(r) if r.border.as_ref().is_some_and(|b| b.color == colour) => {
                out.push(r.rect);
            }
            _ => {}
        }
    }
}

/// Vòng của khung **đã present**: đọc không xin khung, nên một lần đổi vòng mà quên xin khung cũng bị bắt.
fn rings(h: &Harness<Demo>) -> Vec<Rect> {
    let mut out = Vec::new();
    rings_in(h.presented().expect("đã present"), &mut out);
    out
}

fn shows(h: &Harness<Demo>) -> bool {
    !rings(h).is_empty()
}

fn centre(h: &Harness<Demo>, id: &WidgetId) -> Point {
    let r = h.rect_of(id).unwrap_or_else(|| panic!("{id}"));
    Point::new(
        r.origin.x + r.size.width / 2.0,
        r.origin.y + r.size.height / 2.0,
    )
}

fn button(h: &mut Harness<Demo>, button: PointerButton, state: ButtonState, position: Point) {
    h.send(PlatformEvent::PointerButton {
        button,
        state,
        position,
    });
}

// ---------------------------------------------------------------------------------------------
// Tab, chuột
// ---------------------------------------------------------------------------------------------

#[test]
fn tab_and_shift_tab_show_the_ring() {
    let mut h = start();
    h.press("Tab");
    assert_eq!(h.focused(), Some(at("a")));
    assert!(shows(&h));
    h.press("Tab").press("Shift+Tab");
    assert_eq!(h.focused(), Some(at("a")));
    assert!(shows(&h));
}

#[test]
fn a_click_gives_the_focus_without_a_ring() {
    for key in ["a", "radio", "slider", "list", "terminal"] {
        let mut h = start();
        h.click(&at(key));
        assert_eq!(h.focused(), Some(at(key)));
        assert!(!shows(&h), "{key}");
    }
}

#[test]
fn a_press_hides_the_ring_before_the_release() {
    let mut h = start();
    h.press("Tab");
    let b = centre(&h, &at("b"));
    button(&mut h, PointerButton::Primary, ButtonState::Pressed, b);
    assert_eq!(h.focused(), Some(at("b")));
    assert!(!shows(&h));
}

#[test]
fn a_press_that_leaves_the_focus_alone_hides_the_ring_too() {
    let empty = Point::new(390.0, 635.0);
    for which in [
        PointerButton::Primary,
        PointerButton::Secondary,
        PointerButton::Middle,
    ] {
        let mut h = start();
        h.press("Tab");
        assert!(shows(&h));
        button(&mut h, which, ButtonState::Pressed, empty);
        assert_eq!(h.focused(), Some(at("a")), "{which:?}");
        assert!(!shows(&h), "{which:?}");
    }
}

#[test]
fn moving_the_pointer_and_the_wheel_leave_the_ring_alone() {
    let mut h = start();
    h.press("Tab");
    let b = centre(&h, &at("b"));
    h.hover(b);
    h.scroll_at(b, 1.0);
    assert!(shows(&h));
}

#[test]
fn tab_after_a_click_shows_the_ring_again() {
    let mut h = start();
    h.click(&at("a")).press("Tab");
    assert_eq!(h.focused(), Some(at("b")));
    assert!(shows(&h));
}

// ---------------------------------------------------------------------------------------------
// Phím sau khi nhấp
// ---------------------------------------------------------------------------------------------

#[test]
fn a_navigation_key_after_a_click_shows_the_ring_where_the_focus_is() {
    for key in [
        NamedKey::ArrowLeft,
        NamedKey::ArrowRight,
        NamedKey::ArrowUp,
        NamedKey::ArrowDown,
        NamedKey::Home,
        NamedKey::End,
        NamedKey::PageUp,
        NamedKey::PageDown,
    ] {
        let mut h = start();
        h.click(&at("a")).key(key);
        assert_eq!(h.focused(), Some(at("a")), "{key:?}");
        assert!(shows(&h), "{key:?}");
    }
}

#[test]
fn arrows_show_the_ring_in_a_clicked_group_and_list() {
    for key in ["radio", "list", "slider"] {
        let mut h = start();
        h.click(&at(key)).key(NamedKey::ArrowDown);
        assert!(shows(&h), "{key}");
    }
}

#[test]
fn a_key_the_clicked_widget_acts_on_shows_the_ring() {
    let mut h = start();
    h.click(&at("a")).key(NamedKey::Space);
    assert!(shows(&h));
}

#[test]
fn typing_shortcuts_and_escape_after_a_click_do_not_show_the_ring() {
    for chord in [
        "x",
        "Ctrl+S",
        "Ctrl+X",
        "Escape",
        "F5",
        "Ctrl+ArrowDown",
        "Alt+ArrowDown",
    ] {
        let mut h = start();
        h.click(&at("a")).press(chord);
        assert_eq!(h.focused(), Some(at("a")), "{chord}");
        assert!(!shows(&h), "{chord}");
    }
}

#[test]
#[allow(clippy::field_reassign_with_default)]
fn a_bare_modifier_after_a_click_changes_nothing() {
    let mut h = start();
    h.click(&at("a"));
    let mut shift = Modifiers::default();
    shift.shift = true;
    h.send(PlatformEvent::ModifiersChanged(shift));
    for key in [InputKey::Unidentified, InputKey::Named(NamedKey::CapsLock)] {
        for state in [ButtonState::Pressed, ButtonState::Released] {
            h.send(PlatformEvent::key(key.clone(), state, false, shift));
        }
    }
    assert!(!shows(&h));
    // Không tính là dùng bàn phím: focus do app đặt sau đó vẫn theo cú nhấp.
    h.post([Msg::Focus("b")]);
    assert_eq!(h.focused(), Some(at("b")));
    assert!(!shows(&h));
}

#[test]
fn keys_a_terminal_keeps_do_not_show_the_ring() {
    let mut h = start();
    h.click(&at("terminal"));
    h.key(NamedKey::ArrowUp).key(NamedKey::Tab).press("x");
    assert_eq!(h.focused(), Some(at("terminal")));
    assert!(!shows(&h));
}

// ---------------------------------------------------------------------------------------------
// Focus do app đặt, cửa sổ, hộp thoại
// ---------------------------------------------------------------------------------------------

#[test]
fn focus_set_by_the_app_follows_the_last_input() {
    // Chưa có input nào: hiện.
    let mut h = start();
    h.post([Msg::Focus("b")]);
    assert!(shows(&h), "chưa có input");
    // Nút được nhấp.
    let mut h = start();
    h.click(&at("jump"));
    assert_eq!(h.focused(), Some(at("b")));
    assert!(!shows(&h), "nhấp");
    // Cùng nút, bằng bàn phím.
    let mut h = start();
    h.press("Tab")
        .press("Tab")
        .press("Tab")
        .key(NamedKey::Enter);
    assert_eq!(h.focused(), Some(at("b")));
    assert!(shows(&h), "Enter");
    // Phím tắt sau một cú nhấp.
    let mut h = start();
    h.click(&at("a")).press("Ctrl+J");
    assert_eq!(h.focused(), Some(at("b")));
    assert!(shows(&h), "phím tắt");
}

/// App đặt focus ngay lúc khởi động: ở `Resized` đầu tiên, trước khi có khung nào.
struct Startup;

impl Ui for Startup {
    type Msg = Msg;

    fn update(&mut self, _msg: Msg) {}

    fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
        if matches!(event, PlatformEvent::Resized { .. }) {
            cx.focus(&at("b"));
        }
        EventFlow::Continue
    }

    fn view(&self) -> Element<Msg> {
        let body = Element::column(vec![
            Element::button("A", Msg::Nothing).with_key("a"),
            Element::button("B", Msg::Nothing).with_key("b"),
        ]);
        Element::stack(vec![body.with_key("body")])
    }
}

#[test]
fn focus_set_at_startup_shows_the_ring_until_the_first_press_of_a_button() {
    let count = |h: &Harness<Startup>| {
        let mut out = Vec::new();
        rings_in(h.presented().expect("đã present"), &mut out);
        out.len()
    };
    let mut h = Harness::new(Startup, VIEWPORT);
    assert_eq!(h.focused(), Some(at("b")));
    assert_eq!(count(&h), 1, "khung đầu");
    // Cửa sổ nhận focus, rê và lăn không phải là chọn cách nhập.
    let empty = Point::new(390.0, 635.0);
    h.window_focus(true).hover(empty).scroll_at(empty, 1.0);
    assert_eq!(count(&h), 1, "rê và lăn");
    h.click_at(empty);
    assert_eq!(h.focused(), Some(at("b")));
    assert_eq!(count(&h), 0, "nhấp");
}

#[test]
fn a_dialog_open_in_the_first_frame_shows_the_ring_on_its_first_button() {
    let mut app = Demo::new();
    app.open = Some(Overlay::Modal);
    let h = Harness::new(app, VIEWPORT);
    let ok = WidgetId::from_keys(["modal", "content", "ok"]);
    assert_eq!(h.focused(), Some(ok));
    assert!(shows(&h));
}

#[test]
fn the_window_getting_the_focus_back_keeps_the_ring_as_it_was() {
    let mut h = start();
    h.press("Tab").window_focus(false);
    assert!(!shows(&h));
    h.window_focus(true);
    assert!(shows(&h), "bàn phím");
    h.click(&at("a")).window_focus(false).window_focus(true);
    assert_eq!(h.focused(), Some(at("a")));
    assert!(!shows(&h), "chuột");
}

#[test]
fn a_dialog_and_the_focus_it_returns_follow_the_last_input() {
    let ok = WidgetId::from_keys(["modal", "content", "ok"]);
    // Mở và đóng bằng chuột.
    let mut h = start();
    h.click(&at("modal-button"));
    assert_eq!(h.focused(), Some(ok.clone()));
    assert!(!shows(&h), "mở bằng chuột");
    h.click(&ok);
    assert_eq!(h.focused(), Some(at("modal-button")));
    assert!(!shows(&h), "đóng bằng chuột");
    // Mở bằng chuột, đóng bằng Esc.
    h.click(&at("modal-button")).press("Escape");
    assert_eq!(h.focused(), Some(at("modal-button")));
    assert!(shows(&h), "đóng bằng Esc");
    // Mở bằng bàn phím, đóng bằng chuột.
    h.key(NamedKey::Enter);
    assert_eq!(h.focused(), Some(ok.clone()));
    assert!(shows(&h), "mở bằng Enter");
    h.click(&ok);
    assert_eq!(h.focused(), Some(at("modal-button")));
    assert!(!shows(&h), "đóng bằng chuột sau khi mở bằng phím");
}

// ---------------------------------------------------------------------------------------------
// Ô nhập
// ---------------------------------------------------------------------------------------------

#[test]
fn text_fields_show_the_ring_however_they_got_the_focus() {
    for key in ["field", "area"] {
        let mut h = start();
        h.click(&at(key));
        assert_eq!(h.focused(), Some(at(key)));
        assert!(shows(&h), "{key}");
        h.window_focus(false);
        assert!(!shows(&h), "{key}: cửa sổ không focus");
    }
}

// ---------------------------------------------------------------------------------------------
// Menu
// ---------------------------------------------------------------------------------------------

#[test]
fn a_menu_opened_with_the_mouse_has_no_ring_until_an_arrow_key() {
    let mut h = start();
    h.click(&at("menu-button"));
    assert!(!shows(&h));
    // Mục đầu chưa có dấu gì: phím ↓ đầu tiên tới chính nó, các phím sau đi tiếp.
    for key in ["0", "1", "2"] {
        h.key(NamedKey::ArrowDown);
        assert_eq!(rings(&h), vec![h.rect_of(&item(key)).unwrap()], "{key}");
    }
}

#[test]
fn enter_right_after_opening_a_menu_with_the_mouse_picks_the_first_item() {
    let mut h = start();
    h.click(&at("menu-button")).key(NamedKey::Enter);
    assert_eq!(h.app().picked, vec![0]);
}

#[test]
fn a_menu_opened_with_a_key_has_a_ring_on_its_first_item() {
    let mut h = start();
    h.click(&at("menu-button")).press("Escape");
    h.key(NamedKey::Enter);
    assert_eq!(rings(&h), vec![h.rect_of(&item("0")).unwrap()]);
    h.key(NamedKey::ArrowDown);
    assert_eq!(rings(&h), vec![h.rect_of(&item("1")).unwrap()]);
}

#[test]
fn the_down_arrow_goes_on_from_an_item_the_user_can_already_see() {
    // Rê tới mục đầu.
    let mut h = start();
    h.click(&at("menu-button"));
    let first = centre(&h, &item("0"));
    h.hover(first).key(NamedKey::ArrowDown);
    assert_eq!(rings(&h), vec![h.rect_of(&item("1")).unwrap()], "rê");
    // Gõ chữ.
    let mut h = start();
    h.click(&at("menu-button")).press("b");
    h.key(NamedKey::ArrowDown);
    assert_eq!(rings(&h), vec![h.rect_of(&item("2")).unwrap()], "gõ chữ");
    // Theme luôn vẽ vòng.
    let mut h = started_with(|theme| theme.controls.focus_ring_always = true);
    h.click(&at("menu-button"));
    assert_eq!(rings(&h), vec![h.rect_of(&item("0")).unwrap()]);
    h.key(NamedKey::ArrowDown);
    assert_eq!(rings(&h), vec![h.rect_of(&item("1")).unwrap()], "theme");
}

#[test]
fn typing_a_letter_in_a_menu_shows_the_ring_on_the_item_it_finds() {
    let mut h = start();
    h.click(&at("menu-button")).press("g");
    assert_eq!(rings(&h), vec![h.rect_of(&item("2")).unwrap()]);
}

#[test]
fn hovering_an_item_takes_the_ring_away_and_makes_it_the_active_item() {
    let mut h = start();
    h.post([Msg::Open(Overlay::Menu)]);
    assert!(shows(&h));
    let p = centre(&h, &item("2"));
    h.hover(p);
    assert!(!shows(&h));
    // Mũi tên đi tiếp từ mục đang rê.
    h.key(NamedKey::ArrowUp);
    assert_eq!(rings(&h), vec![h.rect_of(&item("1")).unwrap()]);
    // Rê lại trong cùng mục đó: con trỏ thật sự dời thì mục dưới nó lại thắng.
    h.hover(Point::new(p.x + 1.0, p.y));
    assert!(!shows(&h));
    h.key(NamedKey::Enter);
    assert_eq!(h.app().picked, vec![2], "Enter chọn mục đang có nền rê");
}

#[test]
fn a_repeated_pointer_position_and_a_disabled_item_leave_the_ring_alone() {
    let mut h = start();
    h.post([Msg::Open(Overlay::Menu)]);
    let off = centre(&h, &item("off"));
    h.hover(off);
    assert!(shows(&h), "mục vô hiệu");
    let first = centre(&h, &item("0"));
    h.hover(first).key(NamedKey::ArrowDown);
    h.hover(first);
    assert_eq!(rings(&h), vec![h.rect_of(&item("1")).unwrap()]);
}

#[test]
fn moving_over_the_menu_with_the_button_held_keeps_the_pressed_item() {
    let mut h = start();
    h.post([Msg::Open(Overlay::Menu)]);
    let (first, last) = (centre(&h, &item("0")), centre(&h, &item("2")));
    h.hover(first);
    button(&mut h, PointerButton::Primary, ButtonState::Pressed, first);
    h.hover(last).key(NamedKey::ArrowDown);
    assert_eq!(rings(&h), vec![h.rect_of(&item("1")).unwrap()]);
}

#[test]
fn hovering_a_plain_list_moves_nothing() {
    let mut h = start();
    h.post([Msg::Focus("list")]);
    let before = rings(&h);
    assert_eq!(before.len(), 1);
    h.hover(centre(&h, &WidgetId::from_keys(["body", "list", "i2"])));
    assert_eq!(rings(&h), before);
}

// ---------------------------------------------------------------------------------------------
// Theme
// ---------------------------------------------------------------------------------------------

#[test]
fn a_theme_can_always_show_the_ring() {
    let mut h = started_with(|theme| theme.controls.focus_ring_always = true);
    h.click(&at("a"));
    assert!(shows(&h));
    h.window_focus(false);
    assert!(!shows(&h));
}

#[test]
fn a_ring_width_of_zero_turns_the_ring_off() {
    let mut h = started_with(|theme| theme.controls.focus_ring_width = 0.0);
    for key in ["a", "field", "radio", "list"] {
        h.post([Msg::Focus(key)]);
        assert_eq!(h.focused(), Some(at(key)));
        assert!(!shows(&h), "{key}");
    }
}

#[test]
fn an_invalid_ring_width_falls_back_to_two() {
    for width in [-1.0, f32::NAN, f32::INFINITY] {
        let mut h = started_with(|theme| theme.controls.focus_ring_width = width);
        h.press("Tab");
        let a = h.rect_of(&at("a")).unwrap();
        assert_eq!(rings(&h)[0].size.width, a.size.width + 4.0, "{width}");
    }
}

// ---------------------------------------------------------------------------------------------
// Tắt vòng cho một phần tử (#148)
// ---------------------------------------------------------------------------------------------

#[test]
fn an_element_can_turn_its_ring_off_and_keep_the_focus_and_the_keys() {
    let mut app = Demo::new();
    app.bare = true;
    // Thắng cả công tắc "luôn vẽ" của theme.
    app.theme.controls.focus_ring_always = true;
    let mut h = Harness::new(app, VIEWPORT);
    for key in ["a", "field", "area", "radio", "slider", "list", "terminal"] {
        h.post([Msg::Focus(key)]);
        assert_eq!(h.focused(), Some(at(key)));
        assert!(!shows(&h), "{key}");
    }
    let before = h.app().forwarded;
    h.press("x");
    assert_eq!(h.app().forwarded, before + 2, "nhấn và nhả tới terminal");
}

#[test]
fn turning_the_ring_of_a_parent_off_leaves_its_children_alone() {
    struct Nested;
    impl Ui for Nested {
        type Msg = Msg;
        fn update(&mut self, _msg: Msg) {}
        fn view(&self) -> Element<Msg> {
            Element::panel(vec![Element::button("A", Msg::Nothing)])
                .focusable(true)
                .focus_ring(false)
        }
    }
    let mut h = Harness::new(Nested, VIEWPORT);
    let mut seen = Vec::new();
    for _ in 0..2 {
        h.press("Tab");
        let mut rings = Vec::new();
        rings_in(h.presented().unwrap(), &mut rings);
        seen.push(rings.len());
    }
    assert_eq!(seen, [0, 1], "panel rồi nút bên trong");
}
