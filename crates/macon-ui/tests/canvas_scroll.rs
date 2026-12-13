//! Test giao nhau của U7 (`ScrollView`) và U-CANVAS (`Canvas`): canvas nằm trong một `ScrollView` cuộn được. Nhấn
//! canvas; con lăn ngoài canvas cuộn `ScrollView` rồi canvas nhận `PointerMoved` và `Scroll` đúng toạ độ cục bộ **sau**
//! cuộn (gốc là `rect` của khung đã cuộn); con lăn trên canvas tới bộ nhận của nó (canvas có bộ nhận gặp trước
//! `ScrollView` trên đường leo), không cuộn `ScrollView`; thanh cuộn vẽ đè lên canvas nên che nó (`pointer_target`): rê
//! vào dải là `PointerLeft`, nhấn, nhả và con lăn trên dải không tới canvas. Thuần CPU: `Harness`, không font, không GPU.

use std::sync::{Arc, Mutex};

use macon_ui::app::UiCx;
use macon_ui::components::Element;
use macon_ui::engine::display_list::DisplayList;
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::input::{ButtonState, Key, NamedKey, PointerButton, ScrollDelta};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::WidgetId;
use macon_ui::layouts::Length;
use macon_ui::runtime::{EventFlow, KeyPress, Ui};
use macon_ui::testing::Harness;
use macon_ui::themes::Theme;
use macon_ui::widgets::canvas::{Canvas, CanvasEvent};

const VIEWPORT: Size = Size {
    width: 300.0,
    height: 200.0,
};
/// Bề rộng và chiều cao vùng nhìn của `ScrollView` (đặt ở góc trên-trái cửa sổ).
const SV_W: f32 = 200.0;
const SV_H: f32 = 100.0;
/// Phần đầu nội dung (trên canvas) và chiều cao canvas.
const TOP_H: f32 = 50.0;
const CANVAS_H: f32 = 100.0;

type Log = Arc<Mutex<Vec<CanvasEvent>>>;

/// `ScrollView[top 50, canvas 100, bottom 200]` cao 100: nội dung 350 dp, cuộn được 250 dp.
struct App {
    log: Log,
}

impl Ui for App {
    type Msg = ();

    fn update(&mut self, _msg: ()) {}

    fn view(&self) -> Element<()> {
        let log = Arc::clone(&self.log);
        let canvas = Canvas::new(|_| DisplayList::new()).on_event(move |event| {
            log.lock().expect("nhật ký").push(event);
            None
        });
        Element::column(vec![
            Element::scroll_view(vec![
                block(TOP_H).with_key("top"),
                Element::canvas(canvas)
                    .with_key("cv")
                    .width(Length::Fixed(SV_W))
                    .height(Length::Fixed(CANVAS_H)),
                block(200.0).with_key("bottom"),
            ])
            .with_key("sv")
            .width(Length::Fixed(SV_W))
            .height(Length::Fixed(SV_H)),
        ])
    }
}

fn block(h: f32) -> Element<()> {
    Element::column(vec![])
        .width(Length::Fixed(SV_W))
        .height(Length::Fixed(h))
}

fn sv() -> WidgetId {
    WidgetId::from_keys(["sv"])
}

fn cv() -> WidgetId {
    WidgetId::from_keys(["sv", "cv"])
}

fn line() -> f32 {
    Theme::light().typography.scroll_line_height
}

fn offset(h: &Harness<App>) -> f32 {
    h.ui_app()
        .runtime()
        .scroll_offset(&sv())
        .expect("sv có trong runtime")
}

fn track(h: &Harness<App>) -> Rect {
    h.layout()
        .get(&sv())
        .and_then(|node| node.scroll)
        .filter(|scroll| scroll.thumb.is_some())
        .expect("sv cuộn được và có con trượt")
        .track
}

fn take(log: &Log) -> Vec<CanvasEvent> {
    std::mem::take(&mut *log.lock().expect("nhật ký"))
}

fn local(p: Point, rect: Rect) -> Point {
    Point::new(p.x - rect.origin.x, p.y - rect.origin.y)
}

fn moved_at(events: &[CanvasEvent]) -> Vec<Point> {
    events
        .iter()
        .filter_map(|e| match e {
            CanvasEvent::PointerMoved { position, .. } => Some(*position),
            _ => None,
        })
        .collect()
}

fn scrolled_at(events: &[CanvasEvent]) -> Vec<Point> {
    events
        .iter()
        .filter_map(|e| match e {
            CanvasEvent::Scroll { position, .. } => Some(*position),
            _ => None,
        })
        .collect()
}

fn buttons(events: &[CanvasEvent]) -> Vec<(ButtonState, Point)> {
    events
        .iter()
        .filter_map(|e| match e {
            CanvasEvent::PointerButton {
                button: PointerButton::Primary,
                state,
                position,
                ..
            } => Some((*state, *position)),
            _ => None,
        })
        .collect()
}

fn mouse(h: &mut Harness<App>, state: ButtonState, position: Point) {
    h.send(PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state,
        position,
    });
}

#[test]
fn a_canvas_in_a_scrolled_view_gets_local_points_after_the_scroll_and_nothing_under_the_scrollbar()
{
    let log = Log::default();
    let mut h = Harness::new(
        App {
            log: Arc::clone(&log),
        },
        VIEWPORT,
    );
    h.render();
    let r0 = h.rect_of(&cv()).expect("canvas có trong layout");
    assert_eq!(r0.origin.y, TOP_H, "canvas ngay dưới phần đầu, chưa cuộn");
    take(&log);

    // 1. Nhấn canvas (ngoài dải thanh cuộn): nhấn và nhả tới bộ nhận ở toạ độ cục bộ.
    let p = Point::new(20.0, r0.origin.y + 10.0);
    h.click_at(p);
    let events = take(&log);
    assert_eq!(moved_at(&events), vec![Point::new(20.0, 10.0)]);
    assert_eq!(
        buttons(&events),
        vec![
            (ButtonState::Pressed, Point::new(20.0, 10.0)),
            (ButtonState::Released, Point::new(20.0, 10.0)),
        ]
    );

    // 2. Con lăn trên phần đầu (không trên canvas): `ScrollView` cuộn một dòng, canvas không nhận `Scroll`.
    let above = Point::new(20.0, 20.0);
    h.scroll_at(above, -1.0);
    let events = take(&log);
    assert_eq!(offset(&h), line(), "ScrollView cuộn một dòng");
    assert!(
        scrolled_at(&events).is_empty(),
        "con lăn ngoài canvas: {events:?}"
    );
    let r1 = h.rect_of(&cv()).expect("canvas còn trong layout");
    assert_eq!(
        r1.origin.y,
        r0.origin.y - line(),
        "canvas dời lên theo độ lệch"
    );

    // 3. Rê lại tới đúng điểm cũ của cửa sổ: toạ độ cục bộ tính từ `rect` đã cuộn.
    h.hover(p);
    let events = take(&log);
    let after = local(p, r1);
    assert_eq!(after, Point::new(20.0, 10.0 + line()));
    assert_eq!(moved_at(&events), vec![after]);

    // 4. Con lăn trên canvas: tới bộ nhận ở toạ độ cục bộ sau cuộn, `ScrollView` không cuộn thêm.
    h.scroll_at(p, -1.0);
    let events = take(&log);
    assert_eq!(scrolled_at(&events), vec![after]);
    assert_eq!(
        offset(&h),
        line(),
        "canvas nhận con lăn, ScrollView đứng yên"
    );

    // 5. Dải thanh cuộn vẽ đè lên canvas: rê vào là `PointerLeft`, nhấn và nhả không tới canvas.
    let strip = track(&h);
    let q = Point::new(strip.origin.x + strip.size.width / 2.0, p.y);
    assert!(
        r1.contains(q) && strip.contains(q),
        "điểm thử nằm trên cả canvas lẫn dải thanh cuộn"
    );
    h.hover(q);
    let events = take(&log);
    assert!(
        events.contains(&CanvasEvent::PointerLeft),
        "rê vào dải: canvas thôi hover ({events:?})"
    );
    assert!(moved_at(&events).is_empty(), "không PointerMoved dưới dải");
    mouse(&mut h, ButtonState::Pressed, q);
    assert_eq!(
        h.ui_app().runtime().capture().owner(),
        Some(&sv()),
        "nhấn trên dải là của thanh cuộn"
    );
    mouse(&mut h, ButtonState::Released, q);
    let events = take(&log);
    assert!(buttons(&events).is_empty(), "nhấn/nhả trên dải: {events:?}");

    // 6. Con lăn trên dải: theo `pointer_target`, tới `ScrollView` (cuộn), không tới canvas bên dưới.
    let before = offset(&h);
    h.send(PlatformEvent::Scroll {
        delta: ScrollDelta::Lines { x: 0.0, y: -1.0 },
        position: q,
    });
    let events = take(&log);
    assert!(
        scrolled_at(&events).is_empty(),
        "con lăn trên dải: {events:?}"
    );
    assert!(offset(&h) > before, "ScrollView cuộn tiếp");
}

// ---------------------------------------------------------------------------------------------
// Phím: settle sau `on_key` (U-CANVAS) × phím chỉ cuộn `ScrollView` (U7)
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum HopMsg {
    Lost,
}

/// Cột `[canvas a, ScrollView sv focus được (nội dung 300 dp trong 100 dp)]`. `on_key` của mũi tên xuống chuyển focus
/// sang `sv` rồi trả `Continue`; bộ nhận của canvas trả `HopMsg::Lost` khi mất focus.
#[derive(Default)]
struct Hop {
    msgs: Vec<HopMsg>,
}

impl Ui for Hop {
    type Msg = HopMsg;

    fn update(&mut self, msg: HopMsg) {
        self.msgs.push(msg);
    }

    fn view(&self) -> Element<HopMsg> {
        let canvas = Canvas::new(|_| DisplayList::new()).on_event(|event| match event {
            CanvasEvent::FocusLost => Some(HopMsg::Lost),
            _ => None,
        });
        Element::column(vec![
            Element::canvas(canvas)
                .with_key("a")
                .width(Length::Fixed(SV_W))
                .height(Length::Fixed(40.0)),
            Element::scroll_view(vec![
                Element::column(vec![])
                    .width(Length::Fixed(SV_W))
                    .height(Length::Fixed(300.0)),
            ])
            .with_key("sv")
            .focusable(true)
            .width(Length::Fixed(SV_W))
            .height(Length::Fixed(SV_H)),
        ])
    }

    fn on_key(&mut self, key: &KeyPress, cx: &mut UiCx<'_>) -> EventFlow {
        if key.key == Key::Named(NamedKey::ArrowDown) {
            cx.focus(&sv());
        }
        EventFlow::Continue
    }
}

/// c7-5: `on_key` chuyển focus khỏi canvas rồi `Continue`; settle giao `FocusLost` và chạy `on_message` của nó (trạng
/// thái app đổi) trước khi phím tới `sv`, rồi phím chỉ cuộn `sv`. Thông điệp đó vẫn phải làm `view` dựng lại: đường "phím
/// chỉ cuộn thì chỉ layout lại" (U7) không được xoá cờ dựng lại do settle đặt.
#[test]
fn a_message_run_by_the_settle_after_on_key_still_rebuilds_the_view_when_the_key_only_scrolls() {
    let mut h = Harness::new(Hop::default(), VIEWPORT);
    h.render();
    h.click(&WidgetId::from_keys(["a"]));
    assert_eq!(h.focused(), Some(WidgetId::from_keys(["a"])));
    let views = h.view_count();
    h.key(NamedKey::ArrowDown);
    assert_eq!(h.focused(), Some(sv()), "on_key chuyển focus sang sv");
    assert_eq!(
        h.app().msgs,
        vec![HopMsg::Lost],
        "settle giao FocusLost trước phím"
    );
    assert_eq!(
        h.ui_app().runtime().scroll_offset(&sv()),
        Some(line()),
        "phím tới sv và chỉ cuộn nó"
    );
    assert!(
        h.view_count() > views,
        "on_message của FocusLost đã chạy: view phải dựng lại"
    );
}
