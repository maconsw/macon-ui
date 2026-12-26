//! Test của #157: vùng cuộn bám cuối (`Element::follow_end`), báo cho app (`Element::on_end_change`) và nhảy về cuối
//! (`UiCx::scroll_to_end`). Thuần CPU: `FakeHost`, bản đo cố định, sự kiện giả.

use macon_ui::app::{UiCx, UiFrameStats};
use macon_ui::components::Element;
use macon_ui::engine::geometry::{Point, Size};
use macon_ui::engine::input::{ButtonState, Key, Modifiers, NamedKey, PointerButton, ScrollDelta};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::WidgetId;
use macon_ui::layouts::{Length, ScrollInfo};
use macon_ui::runtime::Ui;
use macon_ui::testing::Harness;
use macon_ui::widgets::list::ListItem;
use macon_ui::widgets::virtual_list::{RowHeight, VirtualList, VirtualRow};

const VIEWPORT: Size = Size {
    width: 300.0,
    height: 300.0,
};
const ROW: f32 = 40.0;
const VIEW: f32 = 100.0;
const INSIDE: Point = Point { x: 50.0, y: 50.0 };

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    /// Thêm hàng ở cuối.
    Add(usize),
    /// Thêm hàng rồi nhảy về cuối trong cùng một thông điệp.
    AddAndJump(usize),
    Rows(usize),
    RowHeight(f32),
    ViewHeight(f32),
    Follow(bool),
    Key(&'static str),
    Jump,
    Reveal(usize),
    JumpThenReveal(usize),
    RevealThenJump(usize),
    AtEnd(bool),
    Pressed,
    /// Danh sách ảo: hàng này mang khoá của hàng liền sau (lỗi của app).
    Clash(usize),
}

#[derive(Clone, Copy, PartialEq)]
enum Body {
    Column,
    Sideways,
    Virtual,
}

struct App {
    body: Body,
    rows: usize,
    row: f32,
    view: f32,
    follow: bool,
    key: &'static str,
    clash: Option<usize>,
    /// Mọi lần `on_end_change` báo, theo thứ tự.
    seen: Vec<bool>,
    jumped: Vec<bool>,
}

fn app(rows: usize) -> App {
    App {
        body: Body::Column,
        rows,
        row: ROW,
        view: VIEW,
        follow: true,
        key: "sv",
        clash: None,
        seen: Vec::new(),
        jumped: Vec::new(),
    }
}

impl App {
    fn id(&self) -> WidgetId {
        WidgetId::from_keys([self.key])
    }

    fn row_id(&self, i: usize) -> WidgetId {
        WidgetId::from_keys([self.key.to_owned(), format!("r{i}")])
    }
}

impl Ui for App {
    type Msg = Msg;

    fn update(&mut self, _: Msg) {}

    fn on_message(&mut self, msg: Msg, cx: &mut UiCx<'_>) {
        match msg {
            Msg::Add(n) => self.rows += n,
            Msg::AddAndJump(n) => {
                self.rows += n;
                self.jumped.push(cx.scroll_to_end(&self.id()));
            }
            Msg::Rows(n) => self.rows = n,
            Msg::RowHeight(h) => self.row = h,
            Msg::ViewHeight(h) => self.view = h,
            Msg::Follow(yes) => self.follow = yes,
            Msg::Key(key) => self.key = key,
            Msg::Jump => self.jumped.push(cx.scroll_to_end(&self.id())),
            Msg::Reveal(i) => cx.scroll_into_view(&self.row_id(i)),
            Msg::JumpThenReveal(i) => {
                cx.scroll_to_end(&self.id());
                cx.scroll_into_view(&self.row_id(i));
            }
            Msg::RevealThenJump(i) => {
                cx.scroll_into_view(&self.row_id(i));
                cx.scroll_to_end(&self.id());
            }
            Msg::AtEnd(yes) => self.seen.push(yes),
            Msg::Pressed => {}
            Msg::Clash(i) => self.clash = Some(i),
        }
    }

    fn view(&self) -> Element<Msg> {
        let long = Length::Fixed(self.row);
        let row =
            |i: usize| Element::button(format!("row {i}"), Msg::Pressed).with_key(format!("r{i}"));
        let clash = self.clash;
        let name = move |i: usize| format!("r{}", if clash == Some(i) { i + 1 } else { i });
        let area = match self.body {
            Body::Column => Element::scroll_view(
                (0..self.rows)
                    .map(|i| row(i).height(long).width(Length::Fixed(100.0)))
                    .collect(),
            ),
            Body::Sideways => Element::scroll_row(
                (0..self.rows)
                    .map(|i| row(i).width(long).height(Length::Fixed(40.0)))
                    .collect(),
            ),
            Body::Virtual => Element::scroll_view(vec![Element::virtual_list(VirtualList::new(
                self.rows,
                RowHeight::Fixed(self.row),
                move |i| name(i).into(),
                move |i| VirtualRow::Item {
                    item: ListItem::new(name(i), format!("row {i}"), Msg::Pressed),
                    header: None,
                },
            ))]),
        };
        let area = area
            .with_key(self.key)
            .focusable(true)
            .follow_end(self.follow)
            .on_end_change(Msg::AtEnd);
        let (w, h) = match self.body {
            Body::Sideways => (self.view, 60.0),
            Body::Column | Body::Virtual => (200.0, self.view),
        };
        Element::column(vec![area.width(Length::Fixed(w)).height(Length::Fixed(h))])
    }
}

fn start(app: App) -> Harness<App> {
    Harness::new(app, VIEWPORT)
}

fn info(h: &Harness<App>) -> ScrollInfo {
    h.layout()
        .get(&h.app().id())
        .and_then(|node| node.scroll)
        .expect("vùng cuộn có trong layout")
}

fn offset(h: &Harness<App>) -> f32 {
    info(h).offset
}

fn at_end(h: &Harness<App>) -> bool {
    let info = info(h);
    info.offset == info.max_offset
}

fn stats(h: &Harness<App>) -> UiFrameStats {
    h.ui_app().frame_stats()
}

fn points(dy: f32) -> PlatformEvent {
    PlatformEvent::Scroll {
        delta: ScrollDelta::Points { x: 0.0, y: dy },
        position: INSIDE,
    }
}

fn button(state: ButtonState, position: Point) -> PlatformEvent {
    PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state,
        position,
    }
}

fn key(k: NamedKey) -> PlatformEvent {
    PlatformEvent::key(
        Key::Named(k),
        ButtonState::Pressed,
        false,
        Modifiers::default(),
    )
}

/// Vùng 100 dp, 10 hàng 40 dp: độ lệch tối đa 300.
fn scrolled_back() -> Harness<App> {
    let mut h = start(app(10));
    h.send(points(50.0));
    assert_eq!(offset(&h), 250.0);
    h
}

#[test]
fn it_starts_at_the_end_and_follows_growing_content() {
    let mut h = start(app(10));
    assert_eq!(offset(&h), 300.0);
    for rows in 1..=3 {
        h.post([Msg::Add(1)]);
        assert_eq!(offset(&h), 300.0 + ROW * rows as f32);
    }
}

#[test]
fn following_costs_no_extra_layout_pass() {
    let mut h = start(app(10));
    h.post([Msg::Add(1)]);
    assert!(at_end(&h));
    assert_eq!(stats(&h).layout_passes, 1);
}

#[test]
fn without_follow_end_growing_content_does_not_scroll() {
    let mut h = start(App {
        follow: false,
        ..app(10)
    });
    assert_eq!(offset(&h), 0.0);
    h.send(key(NamedKey::End)).send(points(-1000.0));
    assert_eq!(offset(&h), 300.0);
    h.post([Msg::Add(1)]);
    assert_eq!(offset(&h), 300.0);
}

#[test]
fn content_that_starts_short_is_followed_once_it_overflows() {
    let mut h = start(app(1));
    assert_eq!(info(&h).max_offset, 0.0);
    h.post([Msg::Add(9)]);
    assert_eq!(offset(&h), 300.0);
}

#[test]
fn scrolling_up_stops_following_and_the_content_stays_put() {
    let mut h = scrolled_back();
    h.post([Msg::Add(5)]);
    assert_eq!(offset(&h), 250.0);
    h.post([Msg::Add(5)]);
    assert_eq!(offset(&h), 250.0);
}

/// Touchpad chậm: mỗi sự kiện nhỏ hơn một pixel vẫn là cuộn lên, và cộng dồn được.
#[test]
fn a_scroll_smaller_than_a_pixel_stops_following() {
    let mut h = start(app(10));
    h.send(points(0.25));
    h.post([Msg::Add(1)]);
    assert!(!at_end(&h));
    for _ in 0..7 {
        h.send(points(0.25));
    }
    assert_eq!(offset(&h), 298.0);
}

/// Cuộn lên tới trước khung mang nội dung mới: ý người dùng thắng.
#[test]
fn scrolling_up_before_the_frame_with_new_content_wins() {
    let mut h = start(app(10));
    h.send_before_redraw(points(30.0));
    h.post([Msg::Add(5)]);
    assert_eq!(offset(&h), 270.0);
}

#[test]
fn returning_to_the_end_resumes_following() {
    let mut h = scrolled_back();
    h.post([Msg::Add(1)]);
    h.send(points(-20.0));
    h.post([Msg::Add(1)]);
    assert_eq!(offset(&h), 270.0);
    h.send(points(-1000.0));
    assert!(at_end(&h));
    h.post([Msg::Add(3)]);
    assert!(at_end(&h));
}

#[test]
fn keys_stop_and_resume_following() {
    for (back, forward) in [
        (NamedKey::PageUp, NamedKey::PageDown),
        (NamedKey::ArrowUp, NamedKey::ArrowDown),
        (NamedKey::Home, NamedKey::End),
    ] {
        let mut h = start(app(10));
        h.press("Tab");
        assert_eq!(h.focused(), Some(h.app().id()));
        h.send(key(back));
        let read = offset(&h);
        assert!(read < 300.0, "{back:?}");
        h.post([Msg::Add(0)]);
        assert_eq!(offset(&h), read, "{back:?}");
        h.send(key(forward));
        h.post([Msg::Add(2)]);
        assert_eq!(offset(&h), 380.0, "{forward:?}");
    }
}

#[test]
fn dragging_the_scroll_bar_stops_and_resumes_following() {
    let mut h = start(app(10));
    let thumb = info(&h).thumb.expect("con trượt");
    let grab = Point::new(thumb.origin.x + 2.0, thumb.origin.y + 5.0);
    h.hover(grab).send(button(ButtonState::Pressed, grab));
    h.post([Msg::Add(1)]);
    assert!(at_end(&h), "chỉ nhấn thì chưa cuộn");
    h.hover(Point::new(grab.x, grab.y - 20.0));
    let read = offset(&h);
    assert!(read < info(&h).max_offset);
    h.post([Msg::Add(1)]);
    assert_eq!(offset(&h), read);
    h.hover(Point::new(grab.x, 1000.0));
    h.send(button(ButtonState::Released, grab));
    h.post([Msg::Add(1)]);
    assert!(at_end(&h));
}

#[test]
fn shrinking_until_the_end_is_visible_resumes_following() {
    let mut h = scrolled_back();
    h.post([Msg::Rows(5)]);
    assert_eq!(offset(&h), 100.0);
    h.post([Msg::Rows(10)]);
    assert_eq!(offset(&h), 300.0);
}

#[test]
fn it_follows_when_rows_or_the_area_change_size() {
    let mut h = start(app(10));
    h.post([Msg::RowHeight(50.0)]);
    assert_eq!(offset(&h), 400.0);
    h.post([Msg::ViewHeight(60.0)]);
    assert_eq!(offset(&h), 440.0);
    h.post([Msg::ViewHeight(160.0)]);
    assert_eq!(offset(&h), 340.0);
    h.post([Msg::RowHeight(30.0)]);
    assert_eq!(offset(&h), 140.0);
}

#[test]
fn turning_it_on_does_not_move_a_reader() {
    let mut h = start(App {
        follow: false,
        ..app(10)
    });
    h.post([Msg::Follow(true)]);
    assert_eq!(offset(&h), 0.0);
    h.post([Msg::Add(1)]);
    assert_eq!(offset(&h), 0.0);
    h.post([Msg::Follow(false)]);
    h.send(points(-1000.0));
    h.post([Msg::Follow(true), Msg::Add(1)]);
    assert!(at_end(&h));
}

#[test]
fn scroll_to_end_jumps_and_resumes_following() {
    let mut h = scrolled_back();
    h.post([Msg::Jump]);
    assert_eq!(offset(&h), 300.0);
    h.post([Msg::Add(1)]);
    assert_eq!(offset(&h), 340.0);
    h.send(points(100.0));
    h.post([Msg::AddAndJump(4)]);
    assert_eq!(offset(&h), 500.0);
    assert_eq!(h.app().jumped, [true, true]);
    let stored = h.ui_app().runtime().scroll_offset(&h.app().id());
    assert_eq!(stored, Some(500.0));
}

#[test]
fn scroll_to_end_works_without_follow_end() {
    let mut h = start(App {
        follow: false,
        ..app(10)
    });
    h.post([Msg::AddAndJump(1)]);
    assert_eq!(offset(&h), 340.0);
    h.post([Msg::Add(1)]);
    assert_eq!(offset(&h), 340.0);
}

#[test]
fn scroll_to_end_rejects_what_is_not_a_scroll_area() {
    struct Plain(Vec<bool>);
    impl Ui for Plain {
        type Msg = ();
        fn update(&mut self, (): ()) {}
        fn on_message(&mut self, (): (), cx: &mut UiCx<'_>) {
            for key in ["label", "missing"] {
                self.0.push(cx.scroll_to_end(&WidgetId::from_keys([key])));
            }
        }
        fn view(&self) -> Element<()> {
            Element::column(vec![Element::label("x").with_key("label")])
        }
    }
    let mut h = Harness::new(Plain(Vec::new()), VIEWPORT);
    h.post([()]);
    assert_eq!(h.app().0, [false, false]);
    let state = h
        .ui_app()
        .runtime()
        .scroll_offset(&WidgetId::from_keys(["label"]));
    assert_eq!(state, Some(0.0));
}

#[test]
fn showing_a_widget_above_stops_following() {
    let mut h = start(app(10));
    h.post([Msg::Reveal(2)]);
    assert_eq!(offset(&h), 80.0);
    h.post([Msg::Add(1)]);
    assert_eq!(offset(&h), 80.0);
    h.post([Msg::Reveal(10)]);
    h.post([Msg::Add(1)]);
    assert!(at_end(&h));
}

#[test]
fn the_last_of_scroll_to_end_and_scroll_into_view_wins() {
    let mut h = scrolled_back();
    h.post([Msg::JumpThenReveal(2)]);
    assert_eq!(offset(&h), 80.0);
    h.post([Msg::Add(1)]);
    assert_eq!(offset(&h), 80.0);
    h.post([Msg::RevealThenJump(1)]);
    assert!(at_end(&h));
}

#[test]
fn the_app_hears_when_the_end_is_left_and_reached() {
    let mut h = start(app(10));
    assert_eq!(h.app().seen, [true]);
    h.post([Msg::Add(1)]);
    assert_eq!(h.app().seen, [true]);
    h.send(points(10.0)).send(points(10.0));
    assert_eq!(h.app().seen, [true, false]);
    h.post([Msg::Add(1)]);
    assert_eq!(h.app().seen, [true, false]);
    h.send(points(-1000.0));
    assert_eq!(h.app().seen, [true, false, true]);
    h.post([Msg::Reveal(0)]);
    h.post([Msg::Jump]);
    assert_eq!(h.app().seen, [true, false, true, false, true]);
}

#[test]
fn a_plain_scroll_view_reports_the_end_too() {
    let mut h = start(App {
        follow: false,
        ..app(1)
    });
    assert_eq!(h.app().seen, [true]);
    h.post([Msg::Add(9)]);
    assert_eq!(h.app().seen, [true, false]);
    h.send(points(-1000.0));
    assert_eq!(h.app().seen, [true, false, true]);
}

/// Mở cuộc trò chuyện khác (khoá khác): vùng mới bắt đầu ở cuối và báo lại, nên app không giữ giá trị của vùng cũ.
#[test]
fn a_new_area_starts_at_the_end_and_reports_again() {
    let mut h = scrolled_back();
    h.post([Msg::Key("other")]);
    assert_eq!(offset(&h), 300.0);
    assert_eq!(h.app().seen, [true, false, true]);
}

#[test]
fn a_scroll_row_follows_its_end() {
    let mut h = start(App {
        body: Body::Sideways,
        ..app(10)
    });
    assert_eq!(offset(&h), 300.0);
    h.post([Msg::Add(1)]);
    assert_eq!(offset(&h), 340.0);
}

#[test]
fn a_virtual_list_is_followed_with_its_last_rows_built() {
    let last_is_visible = |h: &Harness<App>| {
        let id = h
            .layout()
            .nodes()
            .iter()
            .find(|node| node.tag == "virtual_list")
            .expect("danh sách")
            .id
            .keyed_child(format!("r{}", h.app().rows - 1).into());
        let rect = h.rect_of(&id).expect("hàng cuối có node");
        rect.origin.y + rect.size.height == VIEW
    };
    let mut h = start(App {
        body: Body::Virtual,
        ..app(1000)
    });
    assert!(at_end(&h) && last_is_visible(&h));
    for grown in [1, 500] {
        h.post([Msg::Add(grown)]);
        assert!(at_end(&h) && last_is_visible(&h));
    }
    h.send(points(500.0));
    let read = offset(&h);
    h.post([Msg::Add(500)]);
    assert_eq!(offset(&h), read);
}

/// Focus vào danh sách đòi cuộn về hàng hoạt động ở đầu, nhưng các hàng ở đó trùng khoá nên khung bỏ lần cuộn: vùng vẫn ở cuối và
/// app không nghe báo rời cuối.
#[test]
fn a_reveal_undone_by_a_duplicate_key_keeps_following() {
    let mut h = start(App {
        body: Body::Virtual,
        ..app(1000)
    });
    h.post([Msg::Clash(2)]);
    h.press("Tab").press("Tab");
    assert_ne!(h.focused(), Some(h.app().id()), "danh sách giữ focus");
    assert_eq!(h.app().seen, [true]);
    assert!(at_end(&h));
    assert!(h.ui_app().last_error().is_some(), "đã gặp khoá trùng");
}

/// Vùng lồng nhau: mỗi vùng tự giữ vị trí so với cuối của nó.
#[test]
fn nested_areas_follow_their_own_ends() {
    struct Nested(usize);
    impl Ui for Nested {
        type Msg = ();
        fn update(&mut self, (): ()) {
            self.0 += 1;
        }
        fn view(&self) -> Element<()> {
            let block = |height| Element::column(vec![]).height(Length::Fixed(height));
            let area = |key: &'static str, height, children| {
                Element::scroll_view(children)
                    .with_key(key)
                    .width(Length::Fixed(200.0))
                    .height(Length::Fixed(height))
                    .follow_end(true)
            };
            let grown = ROW * self.0 as f32;
            let inner = area("inner", 100.0, vec![block(360.0 + grown)]);
            let outer = vec![block(100.0), inner, block(grown)];
            Element::column(vec![area("outer", 150.0, outer)])
        }
    }
    let offsets = |h: &Harness<Nested>| {
        ["inner", "outer"].map(|key| {
            let mut nodes = h.layout().nodes().iter();
            let area = nodes.find(|node| node.id == key_id(key));
            area.and_then(|node| node.scroll).expect("vùng cuộn").offset
        })
    };
    fn key_id(key: &str) -> WidgetId {
        let outer = WidgetId::from_keys(["outer"]);
        if key == "outer" {
            outer
        } else {
            outer.keyed_child("inner".into())
        }
    }
    let mut h = Harness::new(Nested(1), VIEWPORT);
    assert_eq!(offsets(&h), [300.0, 90.0]);
    // Rời cuối vùng trong: vùng ngoài vẫn bám.
    h.send(points(50.0)).post([()]);
    assert_eq!(offsets(&h), [250.0, 130.0]);
    // Vùng trong hết đường lùi thì vùng ngoài nhận con lăn và thôi bám.
    h.send(points(1000.0)).send(points(30.0)).post([()]);
    assert_eq!(offsets(&h), [0.0, 100.0]);
    // Về cuối vùng trong không làm vùng ngoài bám lại.
    h.send(points(-1000.0)).post([()]);
    assert_eq!(offsets(&h), [420.0, 100.0]);
}
