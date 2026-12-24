//! Test của `Element::scroll_row` (ui#96): cuộn ngang, và cuộn hai trục bằng cách lồng nó với `scroll_view`.

use macon_ui::components::Element;
use macon_ui::engine::display_list::{DisplayList, Primitive};
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::input::{ButtonState, Modifiers, NamedKey, PointerButton, ScrollDelta};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::{Key, WidgetId};
use macon_ui::layouts::{LayoutNode, Length, ScrollInfo};
use macon_ui::runtime::{EventFlow, Ui};
use macon_ui::testing::Harness;
use macon_ui::widgets::list::ListItem;
use macon_ui::widgets::table::{Table, TableColumn, TableRow};
use macon_ui::widgets::text_area::TextArea;
use macon_ui::widgets::text_input::TextInput;
use macon_ui::widgets::virtual_list::{RowHeight, VirtualList, VirtualRow};

const WINDOW: Size = Size {
    width: 200.0,
    height: 120.0,
};
/// Trong vùng nhìn, ngoài mọi thanh cuộn.
const INSIDE: Point = Point { x: 50.0, y: 40.0 };

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Hit(usize),
    Pick,
}

struct App {
    view: fn() -> Element<Msg>,
    hits: Vec<usize>,
    /// Sự kiện cuộn không widget nào nhận.
    forwarded: usize,
}

impl Ui for App {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        if let Msg::Hit(at) = msg {
            self.hits.push(at);
        }
    }

    fn view(&self) -> Element<Msg> {
        (self.view)()
    }

    fn on_platform_event(
        &mut self,
        event: &PlatformEvent,
        _cx: &mut macon_ui::app::UiCx<'_>,
    ) -> EventFlow {
        self.forwarded += usize::from(matches!(event, PlatformEvent::Scroll { .. }));
        EventFlow::Continue
    }
}

fn start(view: fn() -> Element<Msg>) -> Harness<App> {
    let app = App {
        view,
        hits: Vec::new(),
        forwarded: 0,
    };
    Harness::new(app, WINDOW)
}

/// Năm nút rộng 100 dp trong vùng nhìn 200 dp: cuộn được 300 dp.
fn five() -> Element<Msg> {
    let buttons = (0..5).map(|i| {
        Element::button(format!("{i}"), Msg::Hit(i))
            .width(Length::Fixed(100.0))
            .with_key(Key::new(format!("b{i}")))
    });
    Element::scroll_row(buttons.collect()).fill()
}

fn five_focusable() -> Element<Msg> {
    let labels = (0..5).map(|_| Element::label("x").width(Length::Fixed(100.0)));
    Element::scroll_row(labels.collect()).fill().focusable(true)
}

/// Hàng ngoài, cột trong, nội dung 500 × 400.
fn both() -> Element<Msg> {
    let big = Element::button("to", Msg::Hit(9))
        .width(Length::Fixed(500.0))
        .height(Length::Fixed(400.0));
    let inner = Element::scroll_view(vec![big])
        .width(Length::Fixed(500.0))
        .height(Length::Fill(1.0));
    Element::scroll_row(vec![inner]).fill()
}

fn wide_list() -> Element<Msg> {
    let rows = VirtualList::new(
        50,
        RowHeight::Fixed(28.0),
        |i| Key::new(format!("r{i}")),
        |i| VirtualRow::Item {
            item: ListItem::new(format!("r{i}"), "hàng", Msg::Pick),
            header: None,
        },
    );
    let body = Element::scroll_view(vec![Element::virtual_list(rows)])
        .width(Length::Fixed(600.0))
        .height(Length::Fill(1.0));
    Element::scroll_row(vec![body]).fill()
}

fn only_down() -> Element<Msg> {
    Element::scroll_view(vec![Element::label("x").height(Length::Fixed(900.0))]).fill()
}

fn tagged<'a>(h: &'a Harness<App>, tag: &str) -> &'a LayoutNode {
    let mut nodes = h.layout().nodes().iter();
    nodes.find(|n| n.tag == tag).expect("node")
}

fn info(h: &Harness<App>, tag: &str) -> ScrollInfo {
    tagged(h, tag).scroll.expect("trạng thái cuộn")
}

fn offset(h: &Harness<App>, tag: &str) -> f32 {
    info(h, tag).offset
}

fn wheel(h: &mut Harness<App>, x: f32, y: f32) {
    h.send(PlatformEvent::Scroll {
        delta: ScrollDelta::Points { x, y },
        position: INSIDE,
    });
}

fn mouse(h: &mut Harness<App>, state: ButtonState, position: Point) {
    h.send(PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state,
        position,
    });
}

fn button(h: &Harness<App>, i: usize) -> WidgetId {
    tagged(h, "scroll_row")
        .id
        .keyed_child(Key::new(format!("b{i}")))
}

fn right(r: Rect) -> f32 {
    r.origin.x + r.size.width
}

#[test]
fn the_horizontal_wheel_moves_the_content_and_stops_at_both_ends() {
    let mut h = start(five);
    assert_eq!(info(&h, "scroll_row").max_offset, 300.0);
    wheel(&mut h, -130.0, 0.0);
    assert_eq!(offset(&h, "scroll_row"), 130.0);
    assert_eq!(h.rect_of(&button(&h, 1)).unwrap().origin.x, -30.0);
    // Nút đang nằm dưới con trỏ là nút đã dời tới đó.
    h.click_at(Point::new(80.0, 10.0));
    assert_eq!(h.app().hits, [2]);
    wheel(&mut h, -9_000.0, 0.0);
    assert_eq!(offset(&h, "scroll_row"), 300.0);
    assert_eq!(h.app().forwarded, 0);
    wheel(&mut h, -10.0, 0.0);
    assert_eq!(h.app().forwarded, 1, "hết đường cuộn thì app nhận");
    wheel(&mut h, 9_000.0, 0.0);
    assert_eq!(offset(&h, "scroll_row"), 0.0);
}

#[test]
fn a_vertical_wheel_needs_shift_to_scroll_sideways() {
    let mut h = start(five);
    wheel(&mut h, 0.0, -40.0);
    assert_eq!((offset(&h, "scroll_row"), h.app().forwarded), (0.0, 1));
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    h.send(PlatformEvent::ModifiersChanged(shift));
    wheel(&mut h, 0.0, -40.0);
    assert_eq!((offset(&h, "scroll_row"), h.app().forwarded), (40.0, 1));
}

#[test]
fn shift_keeps_scrolling_down_where_nothing_scrolls_sideways() {
    let mut h = start(only_down);
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    h.send(PlatformEvent::ModifiersChanged(shift));
    wheel(&mut h, 0.0, -40.0);
    assert_eq!(offset(&h, "scroll_view"), 40.0);
}

#[test]
fn shift_at_the_right_end_does_not_turn_into_a_vertical_scroll() {
    let mut h = start(both);
    wheel(&mut h, -9_000.0, 0.0);
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    h.send(PlatformEvent::ModifiersChanged(shift));
    wheel(&mut h, 0.0, -40.0);
    assert_eq!(offset(&h, "scroll_row"), 300.0);
    assert_eq!(offset(&h, "scroll_view"), 0.0);
}

#[test]
fn the_thumb_lies_along_the_bottom_and_drags_sideways() {
    let mut h = start(five);
    let bar = info(&h, "scroll_row");
    let thumb = bar.thumb.expect("con trượt");
    assert_eq!(
        bar.track,
        Rect::new(Point::new(0.0, 114.0), Size::new(200.0, 6.0))
    );
    // 200 × 200 / 500.
    assert_eq!(thumb.size, Size::new(80.0, 6.0));
    let from = Point::new(20.0, 117.0);
    mouse(&mut h, ButtonState::Pressed, from);
    assert_eq!(offset(&h, "scroll_row"), 0.0, "nhấn không làm nhảy");
    // Hành trình 120 dp cho 300 dp nội dung; toạ độ dọc không có tác dụng.
    h.send(PlatformEvent::PointerMoved {
        position: Point::new(60.0, 5.0),
    });
    assert_eq!(offset(&h, "scroll_row"), 100.0);
    assert_eq!(info(&h, "scroll_row").thumb.unwrap().origin.x, 40.0);
    mouse(&mut h, ButtonState::Released, Point::new(60.0, 5.0));
    assert!(h.app().hits.is_empty(), "nút dưới thanh không được bấm");
    // Nhấn phần còn lại của dải: con trượt nhảy về giữa con trỏ.
    mouse(&mut h, ButtonState::Pressed, Point::new(199.0, 117.0));
    assert_eq!(offset(&h, "scroll_row"), 300.0);
}

#[test]
fn one_touchpad_event_scrolls_both_axes_of_nested_views() {
    let mut h = start(both);
    wheel(&mut h, -30.0, -50.0);
    assert_eq!(offset(&h, "scroll_row"), 30.0);
    assert_eq!(offset(&h, "scroll_view"), 50.0);
    let content = tagged(&h, "button").rect.origin;
    assert_eq!(content, Point::new(-30.0, -50.0));
    assert_eq!(h.app().forwarded, 0);
}

/// Thanh dọc của cột rộng hơn vùng nhìn đứng ở mép phải vùng nhìn, ở mọi độ lệch ngang, và kéo được ở đó.
#[test]
fn the_inner_vertical_bar_stays_in_sight() {
    let mut h = start(both);
    for x in [0.0, -70.0, -9_000.0] {
        wheel(&mut h, x, 0.0);
        let track = info(&h, "scroll_view").track;
        assert_eq!(right(track), 200.0, "lệch {}", offset(&h, "scroll_row"));
        assert_eq!(track.size.width, 6.0);
    }
    let thumb = info(&h, "scroll_view").thumb.unwrap();
    let from = Point::new(197.0, thumb.origin.y + 5.0);
    mouse(&mut h, ButtonState::Pressed, from);
    h.send(PlatformEvent::PointerMoved {
        position: Point::new(197.0, from.y + 20.0),
    });
    assert!(offset(&h, "scroll_view") > 0.0);
    assert_eq!(offset(&h, "scroll_row"), 300.0);
}

#[test]
fn tab_reveals_a_widget_that_is_scrolled_out_sideways() {
    let mut h = start(five);
    for i in 0..5 {
        h.key(NamedKey::Tab);
        let id = button(&h, i);
        assert_eq!(h.focused(), Some(id.clone()));
        let rect = h.rect_of(&id).unwrap();
        assert!(
            rect.origin.x >= 0.0 && right(rect) <= 200.0,
            "{i}: {rect:?}"
        );
    }
    h.key(NamedKey::Tab);
    assert_eq!(h.focused(), Some(button(&h, 0)));
    assert_eq!(offset(&h, "scroll_row"), 0.0);
}

#[test]
fn a_focused_row_scrolls_with_the_horizontal_keys() {
    let mut h = start(five_focusable);
    h.key(NamedKey::Tab);
    h.key(NamedKey::ArrowDown);
    assert_eq!(offset(&h, "scroll_row"), 0.0);
    h.key(NamedKey::ArrowRight);
    let line = offset(&h, "scroll_row");
    assert!(line > 0.0);
    h.key(NamedKey::PageDown);
    // Gần một vùng nhìn: 200 dp trừ một dòng chồng lấn.
    assert_eq!(offset(&h, "scroll_row"), 200.0);
    h.key(NamedKey::End);
    assert_eq!(offset(&h, "scroll_row"), 300.0);
    h.key(NamedKey::ArrowLeft);
    assert_eq!(offset(&h, "scroll_row"), 300.0 - line);
    h.key(NamedKey::Home);
    assert_eq!(offset(&h, "scroll_row"), 0.0);
}

/// Hàng rộng hơn vùng nhìn đang phủ kín nó thì không có gì để đưa vào: ↓ không kéo bảng về cột đầu.
#[test]
fn moving_the_active_row_keeps_the_horizontal_offset() {
    let mut h = start(wide_list);
    h.key(NamedKey::Tab);
    wheel(&mut h, -150.0, 0.0);
    for _ in 0..12 {
        h.key(NamedKey::ArrowDown);
        assert_eq!(offset(&h, "scroll_row"), 150.0);
    }
    assert!(offset(&h, "scroll_view") > 0.0, "vẫn cuộn dọc theo hàng");
}

/// Chữ bị mép trái cắt vẫn được vẽ phần còn lại, chứ không biến mất cả đoạn.
#[test]
fn a_row_scrolled_past_its_first_letter_still_draws_its_text() {
    fn texts(list: &DisplayList) -> usize {
        let count = |p: &Primitive| match p {
            Primitive::Text(_) => 1,
            Primitive::Clip(group) => texts(group.content()),
            _ => 0,
        };
        list.iter().map(count).sum()
    }
    let mut h = start(wide_list);
    let before = texts(h.render());
    assert!(before >= 4);
    wheel(&mut h, -12.0, 0.0);
    assert_eq!(texts(h.render()), before);
}

#[test]
fn a_wider_window_pulls_the_offset_back() {
    let mut h = start(five);
    wheel(&mut h, -9_000.0, 0.0);
    h.send(PlatformEvent::Resized {
        size: Size::new(450.0, 120.0),
        scale_factor: 1.0,
    });
    assert_eq!(offset(&h, "scroll_row"), 50.0);
}

/// Con `Fill` đầy vùng nhìn, nhưng không hẹp hơn bề rộng tự nhiên của nó.
#[test]
fn a_fill_child_is_never_narrower_than_its_content() {
    fn view() -> Element<Msg> {
        let wide = Element::label("").width(Length::Fixed(320.0));
        let child = Element::column(vec![wide]).fill();
        Element::scroll_row(vec![child]).fill()
    }
    let mut h = start(view);
    assert_eq!(tagged(&h, "column").rect.size.width, 320.0);
    h.send(PlatformEvent::Resized {
        size: Size::new(450.0, 120.0),
        scale_factor: 1.0,
    });
    assert_eq!(tagged(&h, "column").rect.size.width, 450.0);
    assert_eq!(info(&h, "scroll_row").thumb, None);
}

/// `ScrollView` (cao 200) trong `scroll_row`, thò ra dưới cửa sổ (cao 120): hàng ngoài không dời được nó theo chiều dọc, nên nó vẫn
/// là vùng cuộn dọc ngoài cùng và Tab đưa nút vào phần nằm trong cửa sổ (ui#95).
#[test]
fn tab_scrolls_a_scroll_view_in_a_row_into_the_part_inside_the_window() {
    fn tall() -> Element<Msg> {
        let buttons = (0..20).map(|i| {
            Element::button(format!("{i}"), Msg::Hit(i))
                .height(Length::Fixed(28.0))
                .with_key(Key::new(format!("b{i}")))
        });
        let inner = Element::scroll_view(buttons.collect())
            .width(Length::Fixed(200.0))
            .height(Length::Fixed(200.0));
        Element::scroll_row(vec![inner]).fill()
    }
    let mut h = start(tall);
    let mut seen = Vec::new();
    for i in 0..10 {
        h.press("Tab");
        let id = h.focused().expect("focus");
        assert!(!seen.contains(&id), "Tab {i} quay vòng: {id:?}");
        let r = h.rect_of(&id).unwrap();
        let bottom = r.origin.y + r.size.height;
        assert!(
            r.origin.y >= 0.0 && bottom <= WINDOW.height,
            "Tab {i}: {r:?}"
        );
        seen.push(id);
    }
}

/// ui#95, ui#100 theo chiều ngang: gõ vào ô nhập đang focus mà `scroll_row` đã cuộn khuất thì ô được cuộn về.
#[test]
fn typing_brings_a_field_scrolled_out_of_a_row_back() {
    fn form() -> Element<Msg> {
        let field = Element::text_input(TextInput::new(String::new(), |_| Msg::Pick))
            .width(Length::Fixed(100.0))
            .with_key("field");
        let rest = Element::label("x").width(Length::Fixed(500.0));
        Element::scroll_row(vec![field, rest]).fill()
    }
    let mut h = start(form);
    h.press("Tab");
    wheel(&mut h, -300.0, 0.0);
    assert_eq!(offset(&h, "scroll_row"), 300.0);
    h.type_text("a");
    assert_eq!(offset(&h, "scroll_row"), 0.0);
}

/// Ô nhiều dòng rộng hơn vùng nhìn, app giữ chữ đã gõ.
struct Note(String);

impl Ui for Note {
    type Msg = String;

    fn update(&mut self, text: String) {
        self.0 = text;
    }

    fn view(&self) -> Element<String> {
        let note = Element::text_area(TextArea::new(self.0.clone(), |text| text))
            .width(Length::Fixed(300.0));
        let rest = Element::label("").width(Length::Fixed(500.0));
        Element::scroll_row(vec![note, rest]).fill()
    }
}

/// Khoảng trắng cuối dòng treo ngoài bề rộng ngắt: con trỏ sau chúng được kẹp vào mép phải vùng nội dung của ô, `scroll_row`
/// không cuộn theo chúng ra ngoài ô.
#[test]
fn spaces_hanging_past_the_line_edge_scroll_no_further_than_the_field() {
    let mut h = Harness::new(Note(String::new()), WINDOW);
    let right_of_text = |h: &Harness<Note>| {
        let mut nodes = h.layout().nodes().iter();
        let area = nodes.find(|n| n.tag == "text_area").expect("ô nhập");
        area.content.origin.x + area.content.size.width
    };
    h.press("Tab");
    h.type_text("a");
    h.type_text(&" ".repeat(80));
    assert!(h.app().0.ends_with(' '));
    assert!(
        (right_of_text(&h) - WINDOW.width).abs() <= 1.0,
        "{}",
        right_of_text(&h)
    );
}

#[test]
fn a_row_too_low_for_its_table_header_shows_no_thumb() {
    // Tiêu đề 32 dp, thanh 6 dp: từ 38 dp thì thanh đứng dưới tiêu đề.
    fn table() -> Element<Msg> {
        let rows = VirtualList::new(
            50,
            RowHeight::Fixed(28.0),
            |i| Key::new(format!("r{i}")),
            |i| VirtualRow::Cells(TableRow::new(format!("r{i}"), ["a"], Msg::Pick)),
        );
        let columns = vec![TableColumn::fixed("Tên", 500.0)];
        Element::table(Table::new(columns, rows, |_| Msg::Pick))
    }
    fn tall(height: f32) -> Element<Msg> {
        // Nút gốc luôn lấy cỡ cửa sổ: chiều cao thử đặt ở con.
        let row = Element::scroll_row(vec![table()])
            .width(Length::Fill(1.0))
            .height(Length::Fixed(height));
        Element::column(vec![row]).fill()
    }
    fn low() -> Element<Msg> {
        tall(37.0)
    }
    fn enough() -> Element<Msg> {
        tall(38.0)
    }
    assert!(info(&start(enough), "scroll_row").thumb.is_some());
    let mut h = start(low);
    assert_eq!(info(&h, "scroll_row").thumb, None);
    // `wheel` đặt con trỏ ở y = 40, dưới vùng này.
    h.send(PlatformEvent::Scroll {
        delta: ScrollDelta::Points { x: -40.0, y: 0.0 },
        position: Point::new(50.0, 10.0),
    });
    assert_eq!(offset(&h, "scroll_row"), 40.0, "con lăn vẫn cuộn");
}
