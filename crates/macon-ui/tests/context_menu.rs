//! Test của `Element::on_context_menu` (ui#121): nút phụ, phím ContextMenu và Shift+F10, quy tắc lan, modal, canvas. Thuần CPU.

use macon_ui::app::UiCx;
use macon_ui::components::Element;
use macon_ui::engine::display_list::DisplayList;
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::input::{ButtonState, NamedKey, PointerButton};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::{Key, WidgetId};
use macon_ui::layouts::Length;
use macon_ui::runtime::{EventFlow, Ui};
use macon_ui::testing::Harness;
use macon_ui::widgets::canvas::{Canvas, CanvasEvent};
use macon_ui::widgets::list::{ListItem, ListSection, ListView};
use macon_ui::widgets::menu::{Menu, MenuItem};
use macon_ui::widgets::popup::Anchor;
use macon_ui::widgets::table::{Table, TableColumn, TableRow};
use macon_ui::widgets::virtual_list::{RowHeight, VirtualList, VirtualRow};

type El = Element<Msg>;

const VIEWPORT: Size = Size {
    width: 400.0,
    height: 400.0,
};

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    /// Menu ngữ cảnh của phần tử mang tên này.
    Menu(&'static str, Point),
    Press,
    Select(usize),
    Canvas(PointerButton, ButtonState),
    /// Phím mà bộ nhận của canvas thấy.
    CanvasKey(ButtonState),
    Close,
}

/// Màn hình của một test: `view` là hàm thường, không trạng thái ngoài `open`.
struct Demo {
    view: fn() -> El,
    /// Mở `Menu` tại điểm nhận được.
    opens: bool,
    open: Option<Point>,
    msgs: Vec<Msg>,
    /// Nút phụ mà app thấy qua `on_platform_event`.
    seen: Vec<ButtonState>,
}

impl Ui for Demo {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match &msg {
            Msg::Menu(_, at) if self.opens => self.open = Some(*at),
            Msg::Close => self.open = None,
            _ => {}
        }
        self.msgs.push(msg);
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, _cx: &mut UiCx<'_>) -> EventFlow {
        if let PlatformEvent::PointerButton { state, .. } = event {
            self.seen.push(*state);
        }
        EventFlow::Continue
    }

    fn view(&self) -> El {
        let mut layers = vec![(self.view)()];
        if let Some(at) = self.open {
            let menu =
                Menu::new(Anchor::Point(at), Msg::Close).item(MenuItem::new("a", "A", Msg::Press));
            layers.push(Element::menu(menu).with_key("menu"));
        }
        Element::stack(layers)
    }
}

fn start(view: fn() -> El) -> Harness<Demo> {
    let demo = Demo {
        view,
        opens: false,
        open: None,
        msgs: Vec::new(),
        seen: Vec::new(),
    };
    Harness::new(demo, VIEWPORT)
}

fn id<const N: usize>(keys: [&str; N]) -> WidgetId {
    WidgetId::from_keys(keys)
}

fn rect(h: &Harness<Demo>, id: &WidgetId) -> Rect {
    h.rect_of(id)
        .unwrap_or_else(|| panic!("{id} không có trong layout"))
}

/// Điểm trong góc trên trái của widget.
fn inside(h: &Harness<Demo>, id: &WidgetId) -> Point {
    let r = rect(h, id);
    Point::new(r.origin.x + 3.0, r.origin.y + 3.0)
}

fn bottom_left(r: Rect) -> Point {
    Point::new(r.origin.x, r.origin.y + r.size.height)
}

fn button_event(button: PointerButton, state: ButtonState, position: Point) -> PlatformEvent {
    PlatformEvent::PointerButton {
        button,
        state,
        position,
    }
}

fn secondary(h: &mut Harness<Demo>, state: ButtonState, at: Point) {
    h.send(button_event(PointerButton::Secondary, state, at));
}

/// Nhấp phải tại `at`, rồi các thông điệp phát ra.
fn right_click(h: &mut Harness<Demo>, at: Point) -> Vec<Msg> {
    h.app_mut().msgs.clear();
    secondary(h, ButtonState::Pressed, at);
    secondary(h, ButtonState::Released, at);
    h.app().msgs.clone()
}

fn tagged(name: &'static str) -> impl Fn(Point) -> Msg + Send + Sync + 'static {
    move |at| Msg::Menu(name, at)
}

/// Panel có đăng ký; bên trong: nhãn có đăng ký, nhãn không, nút có, nút không, nút vô hiệu có.
fn nested() -> El {
    Element::panel(vec![
        Element::label("own")
            .with_key("own")
            .on_context_menu(tagged("own")),
        Element::label("plain").with_key("plain"),
        Element::button("menu", Msg::Press)
            .with_key("button")
            .on_context_menu(tagged("button")),
        Element::button("bare", Msg::Press).with_key("bare"),
        Element::button("off", Msg::Press)
            .with_key("off")
            .disabled(true)
            .on_context_menu(tagged("off")),
    ])
    .fill()
    .with_key("panel")
    .on_context_menu(tagged("panel"))
}

// ---- Chuột ----

#[test]
fn the_innermost_registered_element_gets_the_right_click_with_the_window_position() {
    let mut h = start(nested);
    for (key, name) in [
        ("own", "own"),
        ("plain", "panel"),
        ("button", "button"),
        ("bare", "panel"),
        ("off", "panel"),
    ] {
        let at = inside(&h, &id(["panel", key]));
        assert_eq!(right_click(&mut h, at), [Msg::Menu(name, at)], "{key}");
    }
}

#[test]
fn the_message_comes_on_press_and_the_app_never_sees_the_two_halves() {
    let mut h = start(nested);
    let at = inside(&h, &id(["panel", "own"]));
    secondary(&mut h, ButtonState::Pressed, at);
    assert_eq!(h.app().msgs.len(), 1);
    h.window_focus(false);
    secondary(&mut h, ButtonState::Released, at);
    assert_eq!(h.app().msgs.len(), 1);
    assert!(h.app().seen.is_empty(), "{:?}", h.app().seen);
}

fn unregistered() -> El {
    Element::panel(vec![Element::button("b", Msg::Press).with_key("b")])
        .fill()
        .with_key("panel")
}

#[test]
fn without_a_registration_the_app_still_gets_the_button() {
    let mut h = start(unregistered);
    let at = inside(&h, &id(["panel", "b"]));
    assert!(right_click(&mut h, at).is_empty());
    assert_eq!(h.app().seen, [ButtonState::Pressed, ButtonState::Released]);
}

#[test]
fn a_right_click_changes_neither_focus_nor_the_primary_press() {
    let mut h = start(nested);
    h.click(&id(["panel", "bare"]));
    let bare = h.focused();
    assert!(bare.is_some());
    let own = inside(&h, &id(["panel", "button"]));
    right_click(&mut h, own);
    assert_eq!(h.focused(), bare);

    let at = inside(&h, &id(["panel", "bare"]));
    h.send(button_event(
        PointerButton::Primary,
        ButtonState::Pressed,
        at,
    ));
    assert!(right_click(&mut h, at).is_empty(), "đang giữ nút chính");
    h.app_mut().msgs.clear();
    h.send(button_event(
        PointerButton::Primary,
        ButtonState::Released,
        at,
    ));
    assert_eq!(h.app().msgs, [Msg::Press], "lần nhấn chính vẫn hoàn tất");
}

// ---- Bàn phím ----

#[test]
fn the_context_menu_key_and_shift_f10_report_the_corner_below_the_focused_widget() {
    let mut h = start(nested);
    h.press("Tab");
    assert_eq!(h.focused(), Some(id(["panel", "button"])));
    let at = bottom_left(rect(&h, &id(["panel", "button"])));
    h.key(NamedKey::ContextMenu);
    h.press("Shift+F10");
    assert_eq!(
        h.app().msgs,
        [Msg::Menu("button", at), Msg::Menu("button", at)]
    );

    h.press("Tab");
    h.app_mut().msgs.clear();
    let at = bottom_left(rect(&h, &id(["panel", "bare"])));
    h.key(NamedKey::ContextMenu);
    assert_eq!(h.app().msgs, [Msg::Menu("panel", at)], "tổ tiên nhận");
}

#[test]
fn other_f10_chords_and_no_focus_do_nothing() {
    let mut h = start(nested);
    h.key(NamedKey::ContextMenu);
    h.press("Tab");
    h.press("F10");
    h.press("Ctrl+Shift+F10");
    assert!(h.app().msgs.is_empty(), "{:?}", h.app().msgs);
}

// ---- Danh sách, bảng ----

fn list() -> El {
    let item = |i: usize| ListItem::new(i.to_string(), format!("Mục {i}"), Msg::Select(i));
    let items = vec![
        item(0),
        item(1).on_context_menu(tagged("row1")),
        item(2).on_context_menu(tagged("row2")),
    ];
    Element::list(ListView::new(vec![ListSection::new("s", items)]))
        .with_key("list")
        .on_context_menu(tagged("list"))
}

/// Hàng thứ `n` của danh sách, theo layout.
fn nth_row(h: &Harness<Demo>, list: &WidgetId, n: usize) -> (WidgetId, Rect) {
    let node = h
        .layout()
        .nodes()
        .iter()
        .filter(|node| node.id.parent().as_ref() == Some(list))
        .nth(n)
        .unwrap_or_else(|| panic!("không có hàng {n}"));
    (node.id.clone(), node.rect)
}

#[test]
fn list_rows_report_their_own_menu_without_being_selected() {
    let mut h = start(list);
    for (n, name) in [(0, "list"), (1, "row1"), (2, "row2")] {
        let (row, _) = nth_row(&h, &id(["list"]), n);
        let at = inside(&h, &row);
        assert_eq!(right_click(&mut h, at), [Msg::Menu(name, at)], "hàng {n}");
    }
}

#[test]
fn keys_on_a_list_ask_the_active_row() {
    let mut h = start(list);
    h.press("Tab");
    assert_eq!(h.focused(), Some(id(["list"])));
    for (n, name) in [(0, "list"), (1, "row1"), (2, "row2")] {
        h.app_mut().msgs.clear();
        let at = bottom_left(nth_row(&h, &id(["list"]), n).1);
        h.press("Shift+F10");
        assert_eq!(h.app().msgs, [Msg::Menu(name, at)], "hàng {n}");
        h.key(NamedKey::ArrowDown);
    }
}

fn rows(row: fn(usize) -> VirtualRow<Msg>) -> VirtualList<Msg> {
    VirtualList::new(
        100,
        RowHeight::Fixed(30.0),
        |i| Key::new(i.to_string()),
        row,
    )
}

fn virtual_list() -> El {
    let rows = rows(|i| {
        let item = ListItem::new(i.to_string(), format!("Mục {i}"), Msg::Select(i));
        VirtualRow::Item {
            item: item.on_context_menu(tagged("virtual")),
            header: None,
        }
    });
    Element::scroll_view(vec![Element::virtual_list(rows).with_key("list")]).fill()
}

fn table() -> El {
    let rows = rows(|i| {
        let row = TableRow::new(i.to_string(), ["ô"], Msg::Select(i));
        VirtualRow::Cells(row.on_context_menu(tagged("table")))
    });
    let columns = vec![TableColumn::fill("A", 1.0)];
    Element::table(Table::new(columns, rows, |_| Msg::Close)).with_key("table")
}

/// Vùng của hàng danh sách thứ `n` trong cả cây.
fn entry(h: &Harness<Demo>, n: usize) -> Rect {
    let mut rows = h
        .layout()
        .nodes()
        .iter()
        .filter(|node| node.tag == "list_entry");
    rows.nth(n).expect("hàng").rect
}

#[test]
fn virtual_and_table_rows_report_too() {
    for (view, name) in [
        (virtual_list as fn() -> El, "virtual"),
        (table as fn() -> El, "table"),
    ] {
        let mut h = start(view);
        let row = entry(&h, 1);
        let at = Point::new(row.origin.x + 5.0, row.origin.y + 5.0);
        assert_eq!(right_click(&mut h, at), [Msg::Menu(name, at)]);
        h.press("Tab");
        h.app_mut().msgs.clear();
        h.key(NamedKey::ArrowDown);
        h.key(NamedKey::ContextMenu);
        assert_eq!(h.app().msgs, [Msg::Menu(name, bottom_left(row))], "phím");
    }
}

// ---- Cuộn ----

fn scrolled() -> El {
    let rows = (0..30)
        .map(|i| {
            Element::button(i.to_string(), Msg::Press)
                .with_key(i.to_string())
                .on_context_menu(tagged("row"))
        })
        .collect();
    Element::scroll_view(rows)
        .height(Length::Fixed(100.0))
        .with_key("scroll")
        .on_context_menu(tagged("scroll"))
}

#[test]
fn the_scrollbar_belongs_to_the_scroll_view_and_a_hidden_widget_reports_a_visible_point() {
    let mut h = start(scrolled);
    let area = rect(&h, &id(["scroll"]));
    let at = Point::new(area.origin.x + area.size.width - 2.0, area.origin.y + 5.0);
    assert_eq!(right_click(&mut h, at), [Msg::Menu("scroll", at)]);

    h.press("Tab");
    let middle = Point::new(area.origin.x + 20.0, area.origin.y + 50.0);
    h.scroll_at(middle, -20.0);
    h.app_mut().msgs.clear();
    h.key(NamedKey::ContextMenu);
    assert_eq!(h.app().msgs, [Msg::Menu("row", bottom_left(area))]);
}

// ---- Menu, modal ----

#[test]
fn the_point_opens_a_menu_there_and_the_menu_shields_what_is_below() {
    let mut h = start(nested);
    h.app_mut().opens = true;
    let at = inside(&h, &id(["panel", "own"]));
    right_click(&mut h, at);
    let menu = rect(&h, &id(["menu", "macon.menu.scroll"]));
    assert_eq!(menu.origin.x, at.x);
    assert!(menu.origin.y >= at.y);
    let outside = Point::new(390.0, 390.0);
    assert!(right_click(&mut h, outside).is_empty(), "nền bị chặn");
    h.press("Escape");
    assert_eq!(h.app().msgs, [Msg::Close]);
}

#[test]
fn the_menu_key_opens_and_focus_returns_to_the_widget() {
    let mut h = start(nested);
    h.app_mut().opens = true;
    h.press("Tab");
    h.press("Shift+F10");
    assert_ne!(h.focused(), Some(id(["panel", "button"])));
    h.press("Escape");
    assert_eq!(h.focused(), Some(id(["panel", "button"])));
}

// ---- Canvas ----

/// Canvas dưới một nhãn (gốc của nó không phải gốc cửa sổ), trong panel có đăng ký.
fn canvas(listens: bool, registered: bool) -> El {
    let mut canvas = Canvas::new(|_| DisplayList::new());
    if listens {
        canvas = canvas.on_event(|event| match event {
            CanvasEvent::PointerButton { button, state, .. } => Some(Msg::Canvas(button, state)),
            CanvasEvent::Key { state, .. } => Some(Msg::CanvasKey(state)),
            _ => None,
        });
    }
    let mut canvas = Element::canvas(canvas)
        .width(Length::Fixed(100.0))
        .height(Length::Fixed(100.0))
        .with_key("canvas");
    if registered {
        canvas = canvas.on_context_menu(tagged("canvas"));
    }
    Element::panel(vec![Element::label("trên"), canvas])
        .fill()
        .with_key("panel")
        .on_context_menu(tagged("panel"))
}

/// Hai nửa của một cú nhấp `button` mà bộ nhận của canvas thấy.
fn canvas_click(button: PointerButton) -> [Msg; 2] {
    [ButtonState::Pressed, ButtonState::Released].map(|state| Msg::Canvas(button, state))
}

#[test]
fn a_listening_canvas_without_its_own_menu_keeps_the_secondary_button_and_its_keys() {
    let mut h = start(|| canvas(true, false));
    let at = inside(&h, &id(["panel", "canvas"]));
    assert_eq!(
        right_click(&mut h, at),
        canvas_click(PointerButton::Secondary)
    );
    h.press("Tab");
    h.app_mut().msgs.clear();
    h.key(NamedKey::ContextMenu);
    assert_eq!(
        h.app().msgs,
        [ButtonState::Pressed, ButtonState::Released].map(Msg::CanvasKey)
    );
}

#[test]
fn a_canvas_with_its_own_menu_reports_the_window_position_with_or_without_a_handler() {
    for listens in [false, true] {
        let mut h = start(if listens {
            || canvas(true, true)
        } else {
            || canvas(false, true)
        });
        let canvas = id(["panel", "canvas"]);
        assert!(rect(&h, &canvas).origin.y > 0.0);
        let at = inside(&h, &canvas);
        assert_eq!(
            right_click(&mut h, at),
            [Msg::Menu("canvas", at)],
            "bộ nhận: {listens}"
        );
        assert!(h.app().seen.is_empty(), "{:?}", h.app().seen);
    }
}

#[test]
fn a_listening_canvas_with_its_own_menu_opens_it_with_the_keys() {
    let mut h = start(|| canvas(true, true));
    let canvas = id(["panel", "canvas"]);
    h.press("Tab");
    assert_eq!(h.focused(), Some(canvas.clone()));
    let at = bottom_left(rect(&h, &canvas));
    h.app_mut().msgs.clear();
    h.key(NamedKey::ContextMenu);
    assert_eq!(h.app().msgs, [Msg::Menu("canvas", at)]);
    h.app_mut().msgs.clear();
    h.press("F10");
    assert_eq!(
        h.app().msgs,
        [ButtonState::Pressed, ButtonState::Released].map(Msg::CanvasKey),
        "phím khác vẫn tới bộ nhận"
    );
}

#[test]
fn a_canvas_with_its_own_menu_still_gets_the_other_buttons_and_a_secondary_press_while_dragging() {
    let mut h = start(|| canvas(true, true));
    let at = inside(&h, &id(["panel", "canvas"]));
    h.send(button_event(
        PointerButton::Primary,
        ButtonState::Pressed,
        at,
    ));
    assert_eq!(
        right_click(&mut h, at),
        canvas_click(PointerButton::Secondary)
    );
    h.app_mut().msgs.clear();
    h.send(button_event(
        PointerButton::Primary,
        ButtonState::Released,
        at,
    ));
    for state in [ButtonState::Pressed, ButtonState::Released] {
        h.send(button_event(PointerButton::Middle, state, at));
    }
    let [press, release] = canvas_click(PointerButton::Middle);
    let primary = Msg::Canvas(PointerButton::Primary, ButtonState::Released);
    assert_eq!(h.app().msgs, [primary, press, release]);
}
