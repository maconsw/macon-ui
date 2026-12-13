//! Test giao nhau của U7 (`ScrollView`) và U-TABS (`TabBar`): thanh tab nằm trong một `ScrollView` cuộn được. Nhấn
//! tab, cuộn, nhả (khung đã vẽ quyết định cú nhấp ở chỗ mới của tab; tab bị cuộn khuất hẳn thì lần nhấn bị huỷ); nút ×
//! của tab đã bị cuộn khỏi vùng nhìn không nhận nhấp; thanh cuộn của `ScrollView` vẽ đè lên thanh tab nên che nó (thứ tự
//! vẽ ngược). Thuần CPU: `Harness`, không font, không GPU.

use macon_ui::app::UiCx;
use macon_ui::components::Element;
use macon_ui::engine::display_list::{DisplayList, Primitive};
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::input::{ButtonState, PointerButton, ScrollDelta};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::icons::Icon;
use macon_ui::id::WidgetId;
use macon_ui::layouts::Length;
use macon_ui::runtime::{EventFlow, Ui};
use macon_ui::testing::Harness;
use macon_ui::themes::Theme;
use macon_ui::widgets::tabs::{Tab, TabBar, TabStrip};

const VIEWPORT: Size = Size {
    width: 400.0,
    height: 300.0,
};
/// Đỉnh của `ScrollView` (dưới nút `head` cao 40 dp) và chiều cao vùng nhìn của nó.
const SV_TOP: f32 = 40.0;
const SV_H: f32 = 100.0;
/// Điểm trong `ScrollView`, trên các hàng nút (không trên thanh tab, xa thanh cuộn): con lăn ở đây cuộn `ScrollView`.
const ROWS: Point = Point { x: 100.0, y: 120.0 };

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Select(String),
    Close(String),
    Head,
    Row(usize),
}

/// Cột `[nút head, ScrollView[TabBar, 5 hàng nút]]`: nội dung cuộn 36 + 5 × 40 dp trong vùng nhìn 100 dp.
struct App {
    keys: Vec<String>,
    selected: Option<String>,
    msgs: Vec<Msg>,
    /// Sự kiện nút chuột và cuộn tới `on_platform_event`.
    forwarded: Vec<String>,
    /// `TabBar::tab_width(min, max)`, nếu đặt.
    tab_width: Option<(f32, f32)>,
}

impl App {
    fn new(n: usize, selected: usize) -> Self {
        Self {
            keys: (0..n).map(|i| format!("t{i}")).collect(),
            selected: Some(format!("t{selected}")),
            msgs: Vec::new(),
            forwarded: Vec::new(),
            tab_width: None,
        }
    }

    fn bar(&self) -> TabBar<Msg> {
        let tabs = self
            .keys
            .iter()
            .map(|k| {
                Tab::new(k.as_str(), format!("Tab {k}"), Msg::Select(k.clone()))
                    .closable(Msg::Close(k.clone()))
            })
            .collect();
        let mut bar = TabBar::new(tabs);
        if let Some((min, max)) = self.tab_width {
            bar = bar.tab_width(min, max);
        }
        match &self.selected {
            Some(key) => bar.selected(key.as_str()),
            None => bar,
        }
    }
}

impl Ui for App {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match &msg {
            Msg::Select(key) => self.selected = Some(key.clone()),
            Msg::Close(key) => {
                self.keys.retain(|k| k != key);
                if self.selected.as_ref() == Some(key) {
                    self.selected = None;
                }
            }
            Msg::Head | Msg::Row(_) => {}
        }
        self.msgs.push(msg);
    }

    fn view(&self) -> Element<Msg> {
        let mut content = vec![Element::tab_bar(self.bar()).with_key("tabs")];
        content.extend((0..5).map(|i| {
            Element::button(format!("row {i}"), Msg::Row(i))
                .with_key(format!("r{i}"))
                .width(Length::Fixed(300.0))
                .height(Length::Fixed(40.0))
        }));
        Element::column(vec![
            Element::button("head", Msg::Head)
                .with_key("head")
                .width(Length::Fixed(VIEWPORT.width))
                .height(Length::Fixed(SV_TOP)),
            Element::scroll_view(content)
                .with_key("sv")
                .width(Length::Fixed(VIEWPORT.width))
                .height(Length::Fixed(SV_H)),
        ])
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, _cx: &mut UiCx<'_>) -> EventFlow {
        match event {
            PlatformEvent::PointerButton { button, state, .. } => {
                self.forwarded.push(format!("{button:?}:{state:?}"));
            }
            PlatformEvent::Scroll { .. } => self.forwarded.push("scroll".to_owned()),
            _ => {}
        }
        EventFlow::Continue
    }
}

fn sv() -> WidgetId {
    WidgetId::from_keys(["sv"])
}

fn bar_id() -> WidgetId {
    WidgetId::from_keys(["sv", "tabs"])
}

fn ui(app: App) -> Harness<App> {
    Harness::new(app, VIEWPORT)
}

fn bar_rect(h: &Harness<App>) -> Rect {
    h.rect_of(&bar_id()).expect("thanh có trong layout")
}

fn bar_scroll(h: &Harness<App>) -> f32 {
    h.ui_app()
        .runtime()
        .state(&bar_id())
        .map_or(0.0, |s| s.scroll_offset)
}

fn sv_scroll(h: &Harness<App>) -> f32 {
    h.ui_app()
        .runtime()
        .scroll_offset(&sv())
        .expect("ScrollView có state")
}

/// Hình học dải tab của khung đã dựng (rect đã cuộn theo `ScrollView`).
fn strip(h: &Harness<App>) -> TabStrip {
    h.app()
        .bar()
        .strip(bar_rect(h), bar_scroll(h), &Theme::light(), 1.0)
}

fn centre(r: Rect) -> Point {
    Point::new(
        r.origin.x + r.size.width / 2.0,
        r.origin.y + r.size.height / 2.0,
    )
}

fn pointer(h: &mut Harness<App>, button: PointerButton, state: ButtonState, p: Point) {
    h.send(PlatformEvent::PointerButton {
        button,
        state,
        position: p,
    });
}

/// Cuộn `ScrollView` thêm `dy` dp (dương: xem xuống cuối) bằng con lăn trên các hàng nút.
fn scroll_sv(h: &mut Harness<App>, dy: f32) {
    h.send(PlatformEvent::Scroll {
        delta: ScrollDelta::Points { x: 0.0, y: -dy },
        position: ROWS,
    });
}

fn texts(list: &DisplayList, out: &mut Vec<String>) {
    for p in list.iter() {
        match p {
            Primitive::Clip(group) => texts(group.content(), out),
            Primitive::Text(t) => out.push(t.text.clone()),
            _ => {}
        }
    }
}

/// Số nút × đã vẽ.
fn close_glyphs(h: &Harness<App>) -> usize {
    let glyph = Icon::Close.glyph().expect("× là chữ");
    let mut out = Vec::new();
    texts(h.presented().expect("đã có khung"), &mut out);
    out.iter().filter(|t| *t == glyph).count()
}

#[test]
fn a_tab_press_survives_a_scroll_of_the_scroll_view_and_is_judged_on_the_new_frame() {
    let mut h = ui(App::new(3, 0));
    assert!(
        !strip(&h).overflow(),
        "ba tab vừa thanh: con lăn trên thanh đi lên ScrollView"
    );
    assert_eq!(bar_rect(&h).origin.y, SV_TOP);

    // (a) Nhấn thân `t1`, cuộn 5 dp (thanh dời lên nhưng `t1` vẫn dưới con trỏ), nhả: cú nhấp trên khung mới.
    let p = Point::new(strip(&h).tab_rect(1).origin.x + 20.0, SV_TOP + 10.0);
    h.hover(p);
    pointer(&mut h, PointerButton::Primary, ButtonState::Pressed, p);
    scroll_sv(&mut h, 5.0);
    assert_eq!(sv_scroll(&h), 5.0);
    assert_eq!(
        bar_rect(&h).origin.y,
        SV_TOP - 5.0,
        "thanh dời theo ScrollView"
    );
    pointer(&mut h, PointerButton::Primary, ButtonState::Released, p);
    assert_eq!(h.app().msgs, [Msg::Select("t1".to_owned())]);

    // (b) Nhấn `t2`, cuộn tới khi thanh rời khỏi dưới con trỏ (còn một dải 1 dp thấy được), nhả: không phải cú nhấp
    // (không chọn tab, không nhấp hàng nút đang nằm dưới con trỏ).
    let p = Point::new(strip(&h).tab_rect(2).origin.x + 20.0, SV_TOP + 10.0);
    pointer(&mut h, PointerButton::Primary, ButtonState::Pressed, p);
    scroll_sv(&mut h, 30.0);
    assert_eq!(sv_scroll(&h), 35.0);
    assert!(!bar_rect(&h).contains(p), "thanh đã rời khỏi điểm nhả");
    pointer(&mut h, PointerButton::Primary, ButtonState::Released, p);
    assert_eq!(h.app().msgs, [Msg::Select("t1".to_owned())]);

    // (c) Nhấn `t0` trên dải còn thấy, cuộn cho thanh khuất hẳn (vùng rỗng: lần nhấn bị huỷ), cuộn lại, nhả đúng chỗ đã
    // nhấn: không kích hoạt (đã huỷ thì vùng hiện lại cũng không), và lần nhả không tới app.
    let p = Point::new(strip(&h).tab_rect(0).origin.x + 20.0, SV_TOP + 0.5);
    pointer(&mut h, PointerButton::Primary, ButtonState::Pressed, p);
    scroll_sv(&mut h, 10.0);
    assert_eq!(sv_scroll(&h), 45.0);
    assert!(
        bar_rect(&h).origin.y + bar_rect(&h).size.height <= SV_TOP,
        "thanh bị cắt hoàn toàn"
    );
    scroll_sv(&mut h, -10.0);
    assert!(
        bar_rect(&h).contains(p),
        "vùng của t0 đã hiện lại dưới điểm nhả"
    );
    pointer(&mut h, PointerButton::Primary, ButtonState::Released, p);
    assert_eq!(h.app().msgs, [Msg::Select("t1".to_owned())]);
    assert!(
        h.app().forwarded.is_empty(),
        "nút chính và con lăn trên ScrollView không tới app: {:?}",
        h.app().forwarded
    );
}

#[test]
fn a_close_button_scrolled_out_of_the_view_takes_no_click() {
    let mut h = ui(App::new(3, 1));
    let close = centre(strip(&h).close_rect(1));
    assert_eq!(
        close_glyphs(&h),
        1,
        "× của tab chọn hiện khi thanh thấy trọn"
    );

    // Cuộn 20 dp: nửa trên của thanh (và phần trên của ×) ra khỏi vùng nhìn. × không còn nằm trọn trong thân thấy được
    // của tab nên không được vẽ, và không có vùng bấm.
    scroll_sv(&mut h, 20.0);
    assert_eq!(close_glyphs(&h), 0, "× bị cắt thì không vẽ");
    let moved = centre(strip(&h).close_rect(1));
    assert!(
        moved.y < SV_TOP,
        "tâm × đã ra khỏi vùng nhìn của ScrollView"
    );
    // Chỗ của × (đã cuộn) nằm trên nút `head`: nút đó nhận cú nhấp, tab không.
    h.click_at(moved);
    assert_eq!(h.app().msgs, [Msg::Head]);
    // Phần còn thấy của tab ngay dưới chỗ × là thân tab: chọn, không đóng.
    h.click_at(Point::new(moved.x, SV_TOP + 5.0));
    assert_eq!(h.app().msgs, [Msg::Head, Msg::Select("t1".to_owned())]);

    // Thanh khuất hẳn: chỗ cũ của × giờ là hàng nút, không có gì của thanh tab.
    scroll_sv(&mut h, 20.0);
    h.click_at(close);
    assert!(
        !h.app().msgs.iter().any(|m| matches!(m, Msg::Close(_))),
        "× bị cuộn khỏi vùng nhìn không bao giờ đóng tab: {:?}",
        h.app().msgs
    );
    assert_eq!(h.app().keys.len(), 3);

    // Đối chứng: cuộn về đầu thì × hiện lại đúng chỗ cũ và nhấp được.
    scroll_sv(&mut h, -40.0);
    assert_eq!(sv_scroll(&h), 0.0);
    assert_eq!(close_glyphs(&h), 1);
    let before = h.app().msgs.len();
    h.click_at(close);
    assert_eq!(h.app().msgs[before..], [Msg::Close("t1".to_owned())]);
}

#[test]
fn the_scroll_bar_covers_the_tab_bar_inside_a_scroll_view() {
    let mut h = ui(App::new(8, 0));
    let s = strip(&h);
    assert!(s.overflow(), "tám tab tràn: có nút ▸ ở mép phải thanh");
    let info = h
        .layout()
        .get(&sv())
        .and_then(|n| n.scroll)
        .expect("ScrollView có thông tin cuộn");
    assert!(info.thumb.is_some(), "nội dung tràn: có con trượt");
    let next = s.next_button();
    // Điểm trên ▸ nằm dưới dải thanh cuộn (dải vẽ sau thanh tab nên ở trên nó) và điểm trên ▸ ngoài dải.
    let covered = Point::new(
        info.track.origin.x + info.track.size.width / 2.0,
        centre(next).y,
    );
    let open = Point::new(info.track.origin.x - 4.0, centre(next).y);
    assert!(next.contains(covered) && info.track.contains(covered));
    assert!(next.contains(open) && !info.track.contains(open));

    // Hover dưới dải thanh cuộn: không tab nào hover; hover trên thân một tab thì có.
    h.hover(centre(s.tab_rect(0)));
    let part = |h: &Harness<App>| {
        h.ui_app()
            .runtime()
            .state(&bar_id())
            .and_then(|s| s.hover_part)
    };
    assert_eq!(part(&h), Some(0));
    h.hover(covered);
    assert_eq!(part(&h), None, "thanh cuộn che thanh tab");

    // Nút chính trên dải: của thanh cuộn, không phải nút ▸ (dải tab không cuộn).
    h.click_at(covered);
    assert_eq!(bar_scroll(&h), 0.0, "▸ dưới thanh cuộn không nhận nhấp");
    // Nút giữa trên dải: không tab nào nhận, đi tiếp cho app.
    pointer(&mut h, PointerButton::Middle, ButtonState::Pressed, covered);
    pointer(
        &mut h,
        PointerButton::Middle,
        ButtonState::Released,
        covered,
    );
    assert_eq!(h.app().forwarded, ["Middle:Pressed", "Middle:Released"]);
    // Ngoài dải, ▸ nhận nhấp như thường.
    h.click_at(open);
    assert!(bar_scroll(&h) > 0.0, "▸ ngoài thanh cuộn cuộn dải tab");

    // Con lăn trên dải: đi thẳng lên ScrollView (không cuộn dải tab), dù dải tab còn cuộn được.
    let tabs_before = bar_scroll(&h);
    let sv_before = sv_scroll(&h);
    h.scroll_at(covered, -1.0);
    assert_eq!(bar_scroll(&h), tabs_before);
    assert!(sv_scroll(&h) > sv_before, "ScrollView cuộn");
    assert!(h.app().msgs.is_empty(), "{:?}", h.app().msgs);
}

#[test]
fn a_tab_under_the_scroll_bar_takes_no_hover_click_or_middle_click() {
    // Bốn tab 100 dp lấp đúng thanh 400 dp: phần cuối của `t3` nằm dưới dải thanh cuộn của `ScrollView`.
    let mut app = App::new(4, 0);
    app.tab_width = Some((100.0, 100.0));
    let mut h = ui(app);
    let s = strip(&h);
    assert!(!s.overflow(), "bốn tab vừa thanh");
    let track = h
        .layout()
        .get(&sv())
        .and_then(|n| n.scroll)
        .expect("ScrollView có thông tin cuộn")
        .track;
    let last = s.tab_rect(3);
    let covered = Point::new(track.origin.x + track.size.width / 2.0, last.origin.y + 8.0);
    let open = Point::new(last.origin.x + 10.0, covered.y);
    assert!(last.contains(covered) && track.contains(covered));
    assert!(last.contains(open) && !track.contains(open));

    let part = |h: &Harness<App>| {
        h.ui_app()
            .runtime()
            .state(&bar_id())
            .and_then(|s| s.hover_part)
    };
    h.hover(open);
    assert_eq!(part(&h), Some(3));
    h.hover(covered);
    assert_eq!(part(&h), None, "dưới thanh cuộn không có tab hover");

    // Nút chính: của thanh cuộn (không chọn `t3`). Nút giữa: không đóng `t3`, đi tiếp cho app.
    h.click_at(covered);
    pointer(&mut h, PointerButton::Middle, ButtonState::Pressed, covered);
    pointer(
        &mut h,
        PointerButton::Middle,
        ButtonState::Released,
        covered,
    );
    assert!(h.app().msgs.is_empty(), "{:?}", h.app().msgs);
    assert_eq!(h.app().forwarded, ["Middle:Pressed", "Middle:Released"]);

    // Ngoài dải, cùng tab nhận nhấp như thường.
    h.click_at(open);
    assert_eq!(h.app().msgs, [Msg::Select("t3".to_owned())]);
}
