//! Test của U7: `ScrollView` dọc. Layout có độ lệch cuộn (kẹp, snap, cắt, `content_size`), vẽ thanh cuộn (golden),
//! con lăn (dòng/dp, hướng, `ScrollView` trong cùng, chuyển ra ngoài), thanh cuộn kéo bằng capture, phím khi
//! `ScrollView` có focus, `UiCx::scroll_into_view`, focus bằng phím cuộn vào tầm nhìn, đổi cỡ kẹp lại độ lệch, hit-test
//! trong vùng đã cuộn, và một mô hình tham chiếu viết lại từ quy tắc. Thuần CPU: `FakeHost`, `FixedAdvanceMeasure`, không
//! font, không GPU.
//!
//! Golden nằm ở `tests/golden/scroll/`; ghi lại bằng `MACON_UI_UPDATE_GOLDEN=1`.
//!
//! Bench (`#[ignore]`, chỉ in số, không assert thời gian): `cargo test --release -p macon-ui --test scroll -- --ignored
//! --nocapture bench`.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use macon_ui::app::{EventScope, UiApp, UiCx, UiError};
use macon_ui::components::{Element, SurfaceRole};
use macon_ui::engine::display_list::{ClipShape, DisplayList, Primitive, RectPrimitive};
use macon_ui::engine::geometry::{Color, Point, Rect, Size};
use macon_ui::engine::input::{
    ButtonState, CursorIcon, Key, Modifiers, NamedKey, PointerButton, ScrollDelta,
};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::WidgetId;
use macon_ui::layouts::{FixedAdvanceMeasure, LayoutInput, LayoutTree, Length, layout};
use macon_ui::paint::{PaintInput, paint};
use macon_ui::runtime::{EventFlow, KeyPress, Ui, UiRuntime};
use macon_ui::testing::{FakeHost, Harness, assert_golden, dump_display_list};
use macon_ui::themes::Theme;

const VIEWPORT: Size = Size {
    width: 400.0,
    height: 300.0,
};
const ROW_H: f32 = 40.0;
const VIEW_H: f32 = 100.0;
/// Độ dày vòng focus của theme (`controls.focus_ring_width`): cuộn widget đang focus vào tầm nhìn chừa thêm chừng này
/// (Codex u7-r4 #3), nên Tab tới hàng 2 (80..120) cuộn `20 + RING` chứ không phải 20.
const RING: f32 = 2.0;
/// Điểm nằm trong `ScrollView` (cách xa thanh cuộn và mép) dùng cho con lăn.
const INSIDE: Point = Point { x: 90.0, y: 50.0 };

fn pt(x: f32, y: f32) -> Point {
    Point::new(x, y)
}

fn approx(a: f32, b: f32, tolerance: f32, what: &str) {
    assert!((a - b).abs() <= tolerance, "{what}: {a} khác {b}");
}

// ---------------------------------------------------------------------------------------------
// Ứng dụng thử: cột [ScrollView(n nút), nút "after"]
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Row(usize),
    After,
    Reveal(usize),
    RevealTwice(usize, usize),
    FocusSv,
    FocusRow(usize),
    Blur,
    /// Đổi số hàng rồi, trong cùng một thông điệp, gọi `focus(r{focus})` và `scroll_into_view(r{reveal})` theo thứ tự
    /// `focus_first`.
    Grow {
        rows: usize,
        focus: usize,
        reveal: usize,
        focus_first: bool,
    },
}

struct App {
    rows: usize,
    row_h: f32,
    row_w: f32,
    view_h: f32,
    focusable: bool,
    disabled: bool,
    /// `ScrollView` vắng mặt khỏi `view` (xoá rồi thêm lại cùng khoá).
    hidden: bool,
    /// Hàng bị vô hiệu (nếu có).
    disabled_row: Option<usize>,
    /// Nhấp trúng hàng hay nút `after`.
    clicked: Vec<Msg>,
    /// Số sự kiện cuộn tới `on_platform_event` (không `ScrollView` nào nhận).
    forwarded: usize,
    /// Số phím và văn bản tới `on_platform_event`.
    forwarded_input: usize,
    /// `on_key` gọi `cx.invalidate()` (app đã đổi trạng thái) rồi trả `Continue`.
    invalidate_on_key: bool,
    /// `view` có hai nút cùng khoá `after`: dựng lại lỗi (`reconcile`), cây tốt cuối được giữ.
    duplicate: bool,
}

impl App {
    fn new(rows: usize) -> Self {
        Self {
            rows,
            row_h: ROW_H,
            row_w: 180.0,
            view_h: VIEW_H,
            focusable: false,
            disabled: false,
            hidden: false,
            disabled_row: None,
            clicked: Vec::new(),
            forwarded: 0,
            forwarded_input: 0,
            invalidate_on_key: false,
            duplicate: false,
        }
    }
}

fn sv() -> WidgetId {
    WidgetId::from_keys(["sv"])
}

fn row(i: usize) -> WidgetId {
    WidgetId::from_keys(["sv".to_owned(), format!("r{i}")])
}

impl Ui for App {
    type Msg = Msg;

    fn update(&mut self, _msg: Msg) {}

    fn view(&self) -> Element<Msg> {
        let rows: Vec<Element<Msg>> = (0..self.rows)
            .map(|i| {
                Element::button(format!("row {i}"), Msg::Row(i))
                    .with_key(format!("r{i}"))
                    .width(Length::Fixed(self.row_w))
                    .height(Length::Fixed(self.row_h))
                    .disabled(self.disabled_row == Some(i))
            })
            .collect();
        let after = Element::button("after", Msg::After).with_key("after");
        if self.hidden {
            return Element::column(vec![after]);
        }
        let mut children = vec![
            Element::scroll_view(rows)
                .with_key("sv")
                .width(Length::Fixed(200.0))
                .height(Length::Fixed(self.view_h))
                .focusable(self.focusable)
                .disabled(self.disabled),
            after,
        ];
        if self.duplicate {
            children.push(Element::button("after", Msg::After).with_key("after"));
        }
        Element::column(children)
    }

    fn on_message(&mut self, msg: Msg, cx: &mut UiCx<'_>) {
        match msg {
            Msg::Reveal(i) => cx.scroll_into_view(&row(i)),
            Msg::RevealTwice(a, b) => {
                cx.scroll_into_view(&row(a));
                cx.scroll_into_view(&row(b));
            }
            Msg::FocusSv => {
                cx.focus(&sv());
            }
            Msg::FocusRow(i) => {
                let focused = cx.focus(&row(i));
                self.clicked.push(Msg::FocusRow(usize::from(focused)));
            }
            Msg::Blur => cx.blur(),
            Msg::Grow {
                rows,
                focus,
                reveal,
                focus_first,
            } => {
                self.rows = rows;
                if focus_first {
                    cx.focus(&row(focus));
                    cx.scroll_into_view(&row(reveal));
                } else {
                    cx.scroll_into_view(&row(reveal));
                    cx.focus(&row(focus));
                }
            }
            msg @ (Msg::Row(_) | Msg::After) => self.clicked.push(msg),
        }
    }

    fn on_key(&mut self, _key: &KeyPress, cx: &mut UiCx<'_>) -> EventFlow {
        if self.invalidate_on_key {
            cx.invalidate();
        }
        EventFlow::Continue
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, _cx: &mut UiCx<'_>) -> EventFlow {
        match event {
            PlatformEvent::Scroll { .. } => self.forwarded += 1,
            PlatformEvent::Key { .. } | PlatformEvent::TextInput(_) => self.forwarded_input += 1,
            _ => {}
        }
        EventFlow::Continue
    }
}

fn harness(app: App) -> Harness<App> {
    Harness::new(app, VIEWPORT)
}

/// Độ lệch mà runtime đang giữ.
fn offset(h: &Harness<App>) -> f32 {
    h.ui_app()
        .runtime()
        .scroll_offset(&sv())
        .expect("sv có trong runtime")
}

/// Độ lệch đã áp trong layout của khung đã dựng.
fn applied(h: &Harness<App>) -> f32 {
    h.layout()
        .get(&sv())
        .and_then(|node| node.scroll)
        .expect("sv là ScrollView")
        .offset
}

/// Quay con lăn xuống `lines` dòng (đưa nội dung lên): `y` âm theo quy ước engine.
fn down(h: &mut Harness<App>, lines: f32) {
    h.scroll_at(INSIDE, -lines);
}

fn up(h: &mut Harness<App>, lines: f32) {
    h.scroll_at(INSIDE, lines);
}

fn mouse(h: &mut Harness<App>, state: ButtonState, position: Point) {
    h.send(PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state,
        position,
    });
}

fn line() -> f32 {
    Theme::light().typography.scroll_line_height
}

fn thumb(h: &Harness<App>) -> Rect {
    h.layout()
        .get(&sv())
        .and_then(|node| node.scroll)
        .and_then(|scroll| scroll.thumb)
        .expect("có con trượt")
}

// ---------------------------------------------------------------------------------------------
// Kẹp, nội dung ngắn, đơn vị
// ---------------------------------------------------------------------------------------------

#[test]
fn the_offset_is_clamped_to_zero_and_to_the_content_overflow() {
    let mut h = harness(App::new(50)); // nội dung 2000, vùng nhìn 100: tối đa 1900
    let max = 1900.0;
    down(&mut h, 10_000.0);
    assert_eq!(offset(&h), max);
    assert_eq!(applied(&h), max);
    let node = h.layout().get(&sv()).unwrap();
    assert_eq!(
        node.content_size.height, 2000.0,
        "content_size là bao hộp chưa cuộn"
    );
    assert_eq!(node.scroll.unwrap().max_offset, max);
    let last = h.rect_of(&row(49)).unwrap();
    assert_eq!(
        last.origin.y + last.size.height,
        VIEW_H,
        "hàng cuối sát đáy vùng nhìn"
    );
    up(&mut h, 10_000.0);
    assert_eq!(offset(&h), 0.0);
    assert_eq!(h.rect_of(&row(0)).unwrap().origin.y, 0.0);
}

#[test]
fn content_shorter_than_the_viewport_has_offset_zero_no_thumb_and_forwards_the_wheel() {
    let mut h = harness(App::new(2)); // 80 dp trong vùng nhìn 100
    let scroll = h.layout().get(&sv()).unwrap().scroll.unwrap();
    assert_eq!(scroll.max_offset, 0.0);
    assert_eq!(
        scroll.thumb, None,
        "không có gì để cuộn thì không có con trượt"
    );
    down(&mut h, 5.0);
    assert_eq!(offset(&h), 0.0);
    assert_eq!(h.app().forwarded, 1, "không cuộn được: chuyển tiếp cho app");
}

#[test]
fn lines_scale_by_scroll_line_height_and_points_are_dp() {
    let mut h = harness(App::new(50));
    down(&mut h, 3.0);
    assert_eq!(offset(&h), 3.0 * line());
    h.send(PlatformEvent::Scroll {
        delta: ScrollDelta::Points { x: 0.0, y: -15.0 },
        position: INSIDE,
    });
    assert_eq!(
        offset(&h),
        3.0 * line() + 15.0,
        "Points là dp, không nhân dòng"
    );
    h.send(PlatformEvent::Scroll {
        delta: ScrollDelta::Points { x: 0.0, y: 5.0 },
        position: INSIDE,
    });
    assert_eq!(
        offset(&h),
        3.0 * line() + 10.0,
        "y dương đưa nội dung xuống: độ lệch giảm"
    );
    assert_eq!(h.app().forwarded, 0);
}

#[test]
fn a_horizontal_only_wheel_is_forwarded_to_the_app() {
    let mut h = harness(App::new(50));
    h.send(PlatformEvent::Scroll {
        delta: ScrollDelta::Lines { x: 3.0, y: 0.0 },
        position: INSIDE,
    });
    assert_eq!(offset(&h), 0.0);
    assert_eq!(h.app().forwarded, 1);
}

#[test]
fn scroll_offset_of_an_unknown_widget_is_none() {
    let h = harness(App::new(3));
    assert_eq!(
        h.ui_app()
            .runtime()
            .scroll_offset(&WidgetId::from_keys(["nope"])),
        None
    );
    assert_eq!(h.ui_app().runtime().scroll_offset(&sv()), Some(0.0));
}

#[test]
fn scrolling_asks_for_a_relayout_not_a_new_view() {
    let mut h = harness(App::new(50));
    let views = h.view_count();
    let draws = h.draw_count();
    down(&mut h, 3.0);
    down(&mut h, 2.0);
    h.scroll_at(INSIDE, 1.0);
    assert_eq!(h.view_count(), views, "cuộn không gọi Ui::view");
    assert_eq!(h.draw_count(), draws + 3, "mỗi lần cuộn một khung được vẽ");
    assert_eq!(offset(&h), 4.0 * line());
}

// ---------------------------------------------------------------------------------------------
// Hit-test trong vùng đã cuộn, cắt
// ---------------------------------------------------------------------------------------------

#[test]
fn a_scrolled_row_is_hit_where_it_is_drawn() {
    let mut h = harness(App::new(50));
    down(&mut h, 5.0); // 100 dp: hàng i ở y = 40 i - 100
    let r3 = h.rect_of(&row(3)).unwrap();
    assert_eq!((r3.origin.y, r3.size.height), (20.0, 40.0));
    h.click_at(pt(90.0, 40.0));
    assert_eq!(
        h.app().clicked,
        [Msg::Row(3)],
        "không phải hàng 1 ở vị trí cũ"
    );
}

#[test]
fn a_row_outside_the_clip_cannot_be_hit_where_its_box_would_be() {
    let mut h = harness(App::new(50));
    // Hàng 2 chiếm 80..120 nhưng vùng nhìn dừng ở 100; (30, 110) nằm trong hộp của nó nhưng ngoài clip: nút `after`.
    let r2 = h.rect_of(&row(2)).unwrap();
    assert!(r2.origin.y + r2.size.height > VIEW_H);
    h.click_at(pt(30.0, 110.0));
    assert_eq!(h.app().clicked, [Msg::After]);
    // Cuộn cho hàng 5 (y 200..240) vào chỗ ở dưới vùng nhìn: vẫn không trúng.
    h.click_at(pt(30.0, 210.0));
    assert_eq!(
        h.app().clicked,
        [Msg::After],
        "ngoài ScrollView không có hàng nào"
    );
}

#[test]
fn clicking_a_partly_visible_row_does_not_scroll_it() {
    let mut h = harness(App::new(50));
    h.click_at(pt(30.0, 90.0)); // hàng 2 (80..120), thấy 80..100
    assert_eq!(h.app().clicked, [Msg::Row(2)]);
    assert_eq!(h.focused(), Some(row(2)));
    assert_eq!(
        offset(&h),
        0.0,
        "nhấp chuột không cuộn: nút không được dời khỏi dưới con trỏ"
    );
}

#[test]
fn hover_follows_the_content_that_scrolls_under_a_still_pointer() {
    let mut h = harness(App::new(50));
    h.hover(INSIDE); // (90, 50): hàng 1 (40..80)
    assert_eq!(h.ui_app().runtime().hovered(), Some(&row(1)));
    h.scroll_at(INSIDE, -1.0); // 20 dp: (50 + 20) / 40 = hàng 1
    assert_eq!(h.ui_app().runtime().hovered(), Some(&row(1)));
    h.scroll_at(INSIDE, -1.0); // 40 dp: (50 + 40) / 40 = hàng 2
    assert_eq!(
        h.ui_app().runtime().hovered(),
        Some(&row(2)),
        "con trỏ đứng yên, nội dung trượt"
    );
    assert!(h.ui_app().runtime().state(&row(2)).unwrap().hovered);
    assert!(!h.ui_app().runtime().state(&row(1)).unwrap().hovered);
}

#[test]
fn a_wheel_event_moves_the_stored_pointer_to_its_position() {
    let mut h = harness(App::new(50));
    let elsewhere = pt(90.0, 90.0);
    h.hover(INSIDE); // (90, 50): hàng 1
    assert_eq!(h.ui_app().runtime().hovered(), Some(&row(1)));
    // Con lăn ở vị trí khác vị trí rê gần nhất (không có `PointerMoved` giữa hai sự kiện): sau khi cuộn 20 dp, hover
    // tính tại vị trí của con lăn: (90 + 20) / 40 = hàng 2, không phải (50 + 20) / 40 = hàng 1 của vị trí cũ.
    h.scroll_at(elsewhere, -1.0);
    assert_eq!(offset(&h), line());
    assert_eq!(
        h.ui_app().runtime().hovered(),
        Some(&row(2)),
        "hover sau layout lại theo vị trí của sự kiện cuộn"
    );
}

#[test]
fn a_non_primary_button_event_moves_the_stored_pointer_to_its_position() {
    let mut h = harness(App::new(50));
    h.hover(INSIDE); // hàng 1
    assert_eq!(h.ui_app().runtime().hovered(), Some(&row(1)));
    // Nút giữa được chuyển tiếp cho app (dựng lại khung) nhưng vẫn mang toạ độ: hover theo toạ độ đó.
    h.send(PlatformEvent::PointerButton {
        button: PointerButton::Middle,
        state: ButtonState::Pressed,
        position: pt(90.0, 90.0), // hàng 2
    });
    assert_eq!(h.ui_app().runtime().hovered(), Some(&row(2)));
}

#[test]
fn a_disabled_scroll_view_ignores_the_wheel_and_its_scrollbar() {
    let mut app = App::new(50);
    app.disabled = true;
    let mut h = harness(app);
    down(&mut h, 3.0);
    assert_eq!(offset(&h), 0.0);
    assert_eq!(h.app().forwarded, 1);
    let p = pt(197.0, 10.0);
    h.hover(p);
    mouse(&mut h, ButtonState::Pressed, p);
    assert_eq!(h.ui_app().runtime().capture().owner(), None);
}

// ---------------------------------------------------------------------------------------------
// Thanh cuộn: hình học, kéo
// ---------------------------------------------------------------------------------------------

#[test]
fn the_thumb_is_six_dp_wide_inside_the_track_and_tracks_the_offset() {
    let mut h = harness(App::new(50));
    let info = h.layout().get(&sv()).unwrap().scroll.unwrap();
    let sv_rect = h.rect_of(&sv()).unwrap();
    let t = thumb(&h);
    assert_eq!(info.track.size.width, 6.0, "controls.scrollbar_width");
    assert_eq!(
        info.track.origin.x + info.track.size.width,
        sv_rect.origin.x + sv_rect.size.width
    );
    assert_eq!((info.track.origin.y, info.track.size.height), (0.0, VIEW_H));
    assert_eq!(t.size.width, 6.0);
    assert_eq!(
        t.size.height, 24.0,
        "100 * 100 / 2000 = 5, nâng lên controls.min_target"
    );
    assert_eq!(t.origin.y, info.track.origin.y, "độ lệch 0: sát đỉnh dải");
    down(&mut h, 10_000.0);
    let t = thumb(&h);
    assert_eq!(
        t.origin.y + t.size.height,
        VIEW_H,
        "độ lệch tối đa: sát đáy dải"
    );
    // Nội dung ngắn: dài tỉ lệ (100 * 100 / 200 = 50).
    let h = harness(App::new(5));
    assert_eq!(thumb(&h).size.height, 50.0);
}

#[test]
fn the_scrollbar_wins_over_a_row_under_it() {
    let mut app = App::new(50);
    app.row_w = 200.0; // hàng phủ cả dải thanh cuộn
    let mut h = harness(app);
    h.click_at(pt(197.0, 10.0)); // trên con trượt
    assert!(
        h.app().clicked.is_empty(),
        "không phải click vào hàng 0: {:?}",
        h.app().clicked
    );
    assert_eq!(offset(&h), 0.0);
    h.click_at(pt(100.0, 10.0));
    assert_eq!(
        h.app().clicked,
        [Msg::Row(0)],
        "đối chứng: cùng hàng, ngoài dải"
    );
}

// --- Bảng r5: hành động × vị trí × capture (`changes/U7.md`, "Codex u7-r5"), một hàm `pointer_target` ----------------

/// `row_w = 200`: hàng phủ cả dải thanh cuộn (nút nằm dưới dải). `row_w = 180`: dải nằm trên nền của `ScrollView`.
fn strip_app(row_w: f32) -> Harness<App> {
    let mut app = App::new(50);
    app.row_w = row_w;
    harness(app)
}

/// Mép trái của dải thanh cuộn (đóng; mép phải trùng mép phải của `ScrollView`).
fn track_x(h: &Harness<App>) -> f32 {
    h.layout()
        .get(&sv())
        .and_then(|node| node.scroll)
        .expect("sv là ScrollView")
        .track
        .origin
        .x
}

/// Các điểm trong dải (con trượt, dải ngoài con trượt, mép trái, mép trên), cho `x0 = track_x`.
fn strip_points(x0: f32) -> [Point; 4] {
    [
        pt(x0 + 3.0, 10.0),
        pt(x0 + 3.0, 60.0),
        pt(x0, 10.0),
        pt(x0, 0.0),
    ]
}

fn pressed_of(h: &Harness<App>, id: &WidgetId) -> bool {
    h.ui_app().runtime().state(id).expect("có state").pressed
}

fn hovered_id(h: &Harness<App>) -> Option<WidgetId> {
    h.ui_app().runtime().hovered().cloned()
}

#[test]
fn hover_and_cursor_ignore_whatever_is_under_the_scrollbar_strip() {
    // Hover × {trong dải trên nút, trong dải trên nền, mép dải, ngoài dải} × capture không.
    for row_w in [200.0, 180.0] {
        let mut h = strip_app(row_w);
        let x0 = track_x(&h);
        for p in strip_points(x0) {
            h.hover(pt(100.0, 10.0));
            assert_eq!(hovered_id(&h), Some(row(0)), "đối chứng, ngoài dải");
            assert_eq!(h.host().cursor(), CursorIcon::Pointer);
            h.hover(p);
            assert_eq!(
                hovered_id(&h),
                None,
                "row_w {row_w}, {p:?}: dưới thanh cuộn không hover"
            );
            assert!(!h.ui_app().runtime().state(&row(0)).unwrap().hovered);
            assert_eq!(
                h.host().cursor(),
                CursorIcon::Default,
                "row_w {row_w}, {p:?}: con trỏ của nút dưới dải không được đặt"
            );
        }
    }
    let mut h = strip_app(200.0);
    let x0 = track_x(&h);
    h.hover(pt(x0 - 0.01, 10.0)); // ngay ngoài mép trái của dải
    assert_eq!(hovered_id(&h), Some(row(0)));
    assert_eq!(h.host().cursor(), CursorIcon::Pointer);
}

#[test]
fn a_press_in_the_strip_belongs_to_the_scrollbar_and_outside_it_to_the_button() {
    // Nhấn × vị trí × capture không; nhả ngay tại chỗ nhấn: không phát thông điệp nào của nút.
    for row_w in [200.0, 180.0] {
        for i in 0..4 {
            let mut h = strip_app(row_w);
            let p = strip_points(track_x(&h))[i];
            h.hover(p);
            mouse(&mut h, ButtonState::Pressed, p);
            assert_eq!(
                h.ui_app().runtime().capture().owner(),
                Some(&sv()),
                "row_w {row_w}, {p:?}"
            );
            mouse(&mut h, ButtonState::Released, p);
            assert!(h.app().clicked.is_empty(), "row_w {row_w}, {p:?}");
        }
    }
    let mut h = strip_app(200.0);
    let outside = pt(track_x(&h) - 0.01, 10.0);
    h.hover(outside);
    mouse(&mut h, ButtonState::Pressed, outside);
    assert_eq!(h.ui_app().runtime().capture().owner(), Some(&row(0)));
    mouse(&mut h, ButtonState::Released, outside);
    assert_eq!(h.app().clicked, [Msg::Row(0)]);
}

#[test]
fn a_button_press_dragged_into_the_scrollbar_strip_does_not_click_on_release() {
    // Rê khi đang capture nút × nhả, trong dải (trên nút, trên nền, mép): không phát; Codex u7-r5 #1.
    for row_w in [200.0, 180.0] {
        for i in 0..4 {
            let mut h = strip_app(row_w);
            let p = strip_points(track_x(&h))[i];
            let start = pt(100.0, 10.0);
            h.hover(start);
            mouse(&mut h, ButtonState::Pressed, start);
            assert_eq!(h.ui_app().runtime().capture().owner(), Some(&row(0)));
            assert!(pressed_of(&h, &row(0)));
            h.hover(p);
            assert_eq!(
                h.ui_app().runtime().capture().owner(),
                Some(&row(0)),
                "rê không đổi chủ capture"
            );
            assert!(
                !pressed_of(&h, &row(0)),
                "row_w {row_w}, {p:?}: con trỏ ở trên thanh cuộn, nút không còn hiện nhấn"
            );
            assert_eq!(offset(&h), 0.0, "nút không kéo thanh cuộn");
            mouse(&mut h, ButtonState::Released, p);
            assert!(
                h.app().clicked.is_empty(),
                "row_w {row_w}, {p:?}: nhả trên thanh cuộn: {:?}",
                h.app().clicked
            );
            assert_eq!(h.ui_app().runtime().capture().owner(), None);
            assert!(!pressed_of(&h, &row(0)));
        }
    }
}

#[test]
fn a_button_press_that_leaves_the_strip_again_still_clicks() {
    // Rê vào dải rồi ra ngoài dải, nhả ngoài (kể cả ngay mép): vẫn là click (nhả trên đúng chủ capture).
    let mut h = strip_app(200.0);
    let x0 = track_x(&h);
    let start = pt(100.0, 10.0);
    h.hover(start);
    mouse(&mut h, ButtonState::Pressed, start);
    h.hover(pt(x0 + 3.0, 10.0));
    assert!(!pressed_of(&h, &row(0)));
    h.hover(pt(x0 - 0.01, 10.0));
    assert!(pressed_of(&h, &row(0)), "ra khỏi dải thì nhấn lại");
    mouse(&mut h, ButtonState::Released, pt(x0 - 0.01, 10.0));
    assert_eq!(h.app().clicked, [Msg::Row(0)]);
}

#[test]
fn a_scrollbar_drag_goes_on_outside_the_strip_and_its_release_never_clicks() {
    // Rê khi đang capture thanh cuộn × {ngoài dải, trong dải} × nhả: vẫn kéo; nhả không phát thông điệp.
    let mut h = strip_app(200.0);
    let x0 = track_x(&h);
    let grab = pt(x0 + 3.0, 12.0);
    h.hover(grab);
    mouse(&mut h, ButtonState::Pressed, grab);
    assert_eq!(h.ui_app().runtime().capture().owner(), Some(&sv()));
    h.hover(pt(100.0, 50.0)); // ngoài dải, trên hàng 1
    approx(offset(&h), 950.0, 0.01, "kéo tiếp ngoài dải");
    assert!(pressed_of(&h, &sv()));
    h.hover(pt(x0 + 3.0, 30.0)); // lại trong dải
    approx(offset(&h), 450.0, 0.01, "kéo trong dải");
    h.hover(pt(100.0, 10.0));
    mouse(&mut h, ButtonState::Released, pt(100.0, 10.0)); // nhả ngoài dải, trên hàng 0
    assert!(h.app().clicked.is_empty(), "{:?}", h.app().clicked);
    assert_eq!(h.ui_app().runtime().capture().owner(), None);
    assert!(!pressed_of(&h, &sv()));
}

#[test]
fn dragging_the_thumb_scrolls_proportionally_with_capture() {
    let mut h = harness(App::new(50)); // dải 0..100, con trượt 24 dp, nên di chuyển được 76 dp ứng với 1900 dp
    let grab = pt(197.0, 12.0);
    h.hover(grab);
    mouse(&mut h, ButtonState::Pressed, grab);
    assert_eq!(h.ui_app().runtime().capture().owner(), Some(&sv()));
    assert!(h.ui_app().runtime().state(&sv()).unwrap().pressed);
    assert_eq!(offset(&h), 0.0, "nhấn đúng con trượt không làm nó nhảy");
    h.hover(pt(100.0, 50.0)); // ra ngoài dải: vẫn kéo
    approx(offset(&h), 950.0, 0.01, "giữa dải");
    h.hover(pt(-50.0, 900.0)); // ra ngoài cửa sổ, quá đáy
    assert_eq!(offset(&h), 1900.0);
    assert!(
        h.ui_app().runtime().state(&sv()).unwrap().pressed,
        "đang kéo thì ScrollView vẫn bị nhấn dù con trỏ ở ngoài nó"
    );
    h.hover(pt(300.0, -500.0)); // quá đỉnh
    assert_eq!(offset(&h), 0.0);
    h.hover(pt(197.0, 30.0));
    approx(offset(&h), 450.0, 0.01, "y = 30 ứng với đỉnh con trượt 18");
    mouse(&mut h, ButtonState::Released, pt(197.0, 30.0));
    assert_eq!(h.ui_app().runtime().capture().owner(), None);
    assert!(!h.ui_app().runtime().state(&sv()).unwrap().pressed);
    h.hover(pt(197.0, 60.0));
    approx(
        offset(&h),
        450.0,
        0.01,
        "nhả rồi thì rê chuột không kéo nữa",
    );
    assert!(h.app().clicked.is_empty());
    assert_eq!(h.app().forwarded, 0);
}

/// ui#136: `PointerLeft` không dừng lần kéo khi chuột còn báo vị trí; nhả ngay sau `PointerLeft` thì chỉ kết thúc nó.
#[test]
fn a_scrollbar_drag_survives_leaving_the_window_and_a_cancelled_touch_ends_it() {
    let mut h = harness(App::new(50));
    let grab = pt(197.0, 12.0);
    h.hover(grab);
    mouse(&mut h, ButtonState::Pressed, grab);
    h.send(PlatformEvent::PointerLeft);
    h.hover(pt(-50.0, 50.0));
    approx(offset(&h), 950.0, 0.01, "vẫn kéo ở ngoài cửa sổ");
    h.send(PlatformEvent::PointerLeft);
    mouse(&mut h, ButtonState::Released, pt(197.0, 30.0));
    approx(offset(&h), 950.0, 0.01, "không áp vị trí nhả");
    assert_eq!(h.ui_app().runtime().capture().owner(), None);
    assert!(!h.ui_app().runtime().state(&sv()).unwrap().pressed);
    h.hover(pt(197.0, 60.0));
    approx(offset(&h), 950.0, 0.01, "đã thôi kéo");
}

#[test]
fn pressing_the_track_off_the_thumb_centres_the_thumb_on_the_pointer_and_keeps_dragging() {
    let mut h = harness(App::new(50));
    let p = pt(197.0, 80.0);
    h.hover(p);
    mouse(&mut h, ButtonState::Pressed, p);
    // Con trượt 24 dp nhảy về giữa y = 80: đỉnh 68 (68 / 76 * 1900 = 1700).
    approx(offset(&h), 1700.0, 0.01, "nhảy tới con trỏ");
    let t = thumb(&h);
    approx(
        t.origin.y + t.size.height / 2.0,
        80.0,
        0.5,
        "giữa con trượt ở con trỏ",
    );
    h.hover(pt(197.0, 50.0));
    approx(offset(&h), 950.0, 0.01, "kéo tiếp từ vị trí vừa nhảy");
    mouse(&mut h, ButtonState::Released, pt(197.0, 50.0));
    assert!(h.app().clicked.is_empty());
}

#[test]
fn a_drag_ends_when_the_window_loses_focus() {
    let mut h = harness(App::new(50));
    let grab = pt(197.0, 12.0);
    h.hover(grab);
    mouse(&mut h, ButtonState::Pressed, grab);
    h.hover(pt(197.0, 50.0));
    let at = offset(&h);
    assert!(at > 0.0);
    h.window_focus(false);
    assert_eq!(h.ui_app().runtime().capture().owner(), None);
    h.hover(pt(197.0, 90.0));
    assert_eq!(offset(&h), at, "capture đã huỷ: rê chuột không kéo nữa");
    assert!(!h.ui_app().runtime().state(&sv()).unwrap().pressed);
}

#[test]
fn a_stale_drag_cannot_survive_into_the_next_press() {
    let mut h = harness(App::new(50));
    let grab = pt(197.0, 12.0);
    h.hover(grab);
    mouse(&mut h, ButtonState::Pressed, grab);
    h.window_focus(false); // capture bị huỷ, lần nhả không bao giờ tới
    h.window_focus(true);
    // Nhấn vào nội dung (không phải thanh cuộn) rồi rê: không được kéo theo lần kéo cũ.
    let inside = pt(50.0, 50.0);
    h.hover(inside);
    mouse(&mut h, ButtonState::Pressed, inside);
    h.hover(pt(50.0, 95.0));
    assert_eq!(offset(&h), 0.0);
    mouse(&mut h, ButtonState::Released, pt(50.0, 95.0));
}

// ---------------------------------------------------------------------------------------------
// Con lăn: ScrollView trong cùng, chuyển ra ngoài
// ---------------------------------------------------------------------------------------------

type El = Element<()>;

struct Tree(El);

impl Ui for Tree {
    type Msg = ();
    fn update(&mut self, _msg: ()) {}
    fn view(&self) -> El {
        self.0.clone()
    }
}

fn filler(h: f32) -> El {
    El::column(vec![])
        .width(Length::Fixed(100.0))
        .height(Length::Fixed(h))
}

/// Ngoài cao 200 chứa [trong cao 100 chứa filler 400, filler 600]: trong tối đa 300, ngoài (nội dung 700) tối đa 500.
fn nested() -> El {
    El::column(vec![
        El::scroll_view(vec![
            El::scroll_view(vec![filler(400.0).with_key("a")])
                .with_key("inner")
                .width(Length::Fixed(150.0))
                .height(Length::Fixed(100.0)),
            filler(600.0).with_key("tail"),
        ])
        .with_key("outer")
        .width(Length::Fixed(200.0))
        .height(Length::Fixed(200.0)),
    ])
}

fn nested_offsets(h: &Harness<Tree>) -> (f32, f32) {
    let rt = h.ui_app().runtime();
    (
        rt.scroll_offset(&WidgetId::from_keys(["outer", "inner"]))
            .unwrap(),
        rt.scroll_offset(&WidgetId::from_keys(["outer"])).unwrap(),
    )
}

#[test]
fn the_wheel_goes_to_the_innermost_scroll_view_then_chains_outward_when_it_cannot_scroll() {
    let mut h = Harness::new(Tree(nested()), VIEWPORT);
    let over_inner = pt(50.0, 50.0);
    h.scroll_at(over_inner, -5.0); // 100 dp
    assert_eq!(
        nested_offsets(&h),
        (100.0, 0.0),
        "ScrollView trong cùng trước"
    );
    h.scroll_at(over_inner, -20.0); // quá cuối của trong
    assert_eq!(
        nested_offsets(&h),
        (300.0, 0.0),
        "kẹp ở cuối của trong; ngoài chưa nhận sự kiện này"
    );
    h.scroll_at(over_inner, -2.0); // trong đã ở cuối: ngoài nhận
    assert_eq!(
        nested_offsets(&h),
        (300.0, 40.0),
        "chuyển ra ScrollView ngoài hơn"
    );
    h.scroll_at(over_inner, 1.0); // lên: trong còn cuộn lên được nên nó nhận (con trỏ vẫn nằm trên nó)
    assert_eq!(
        nested_offsets(&h),
        (280.0, 40.0),
        "lên thì trong cuộn được lên: nó nhận"
    );
}

#[test]
fn the_wheel_over_a_scroll_view_that_cannot_scroll_in_that_direction_reaches_the_outer_one() {
    let mut h = Harness::new(Tree(nested()), VIEWPORT);
    // Trong ở đầu (0): cuộn lên không được, nên ngoài nhận; ngoài cũng ở đầu nên chuyển tiếp cho app (không panic).
    h.scroll_at(pt(50.0, 50.0), 3.0);
    assert_eq!(nested_offsets(&h), (0.0, 0.0));
    // Ngoài cuộn xuống trước để ở giữa, rồi cuộn lên khi trong ở đầu: ngoài nhận.
    h.scroll_at(pt(50.0, 150.0), -5.0); // trên filler "tail": chỉ ngoài nhận
    assert_eq!(nested_offsets(&h), (0.0, 100.0));
    h.scroll_at(pt(50.0, 50.0), 2.0); // trong (đang ở y = -100..0, con trỏ y=50 nằm trên "tail"): ngoài nhận
    assert_eq!(nested_offsets(&h), (0.0, 60.0));
}

#[test]
fn the_wheel_off_every_scroll_view_reaches_the_app() {
    let mut h = harness(App::new(50));
    h.scroll_at(pt(30.0, 110.0), -3.0); // trên nút `after`
    assert_eq!(offset(&h), 0.0);
    assert_eq!(h.app().forwarded, 1);
}

// ---------------------------------------------------------------------------------------------
// Phím khi ScrollView có focus
// ---------------------------------------------------------------------------------------------

fn focused_sv() -> Harness<App> {
    let mut app = App::new(50);
    app.focusable = true;
    let mut h = harness(app);
    h.press("Tab");
    assert_eq!(h.focused(), Some(sv()));
    h
}

#[test]
fn keys_scroll_a_focused_scroll_view() {
    let mut h = focused_sv();
    let page = VIEW_H - line();
    h.key(NamedKey::ArrowDown);
    assert_eq!(offset(&h), line());
    h.key(NamedKey::ArrowDown);
    assert_eq!(offset(&h), 2.0 * line());
    h.key(NamedKey::PageDown);
    assert_eq!(offset(&h), 2.0 * line() + page);
    h.key(NamedKey::ArrowUp);
    assert_eq!(offset(&h), line() + page);
    h.key(NamedKey::PageUp);
    assert_eq!(offset(&h), line());
    h.key(NamedKey::End);
    assert_eq!(offset(&h), 1900.0);
    h.key(NamedKey::ArrowDown);
    assert_eq!(offset(&h), 1900.0, "kẹp ở cuối");
    h.key(NamedKey::Home);
    assert_eq!(offset(&h), 0.0);
    h.key(NamedKey::PageUp);
    assert_eq!(offset(&h), 0.0, "kẹp ở đầu");
    assert_eq!(h.app().forwarded, 0);
    assert!(h.app().clicked.is_empty());
}

#[test]
fn a_held_arrow_key_keeps_scrolling_and_a_modified_one_does_not() {
    let mut h = focused_sv();
    for (state, repeat) in [
        (ButtonState::Pressed, false),
        (ButtonState::Pressed, true),
        (ButtonState::Pressed, true),
        (ButtonState::Released, false),
    ] {
        h.send(PlatformEvent::key(
            Key::Named(NamedKey::ArrowDown),
            state,
            repeat,
            Modifiers::default(),
        ));
    }
    assert_eq!(offset(&h), 3.0 * line(), "nhấn rồi hai lần lặp");
    h.press("Alt+ArrowDown");
    assert_eq!(offset(&h), 3.0 * line(), "kèm Alt: không cuộn");
}

#[test]
fn arrow_keys_do_nothing_to_the_scroll_view_when_a_button_inside_it_has_the_focus() {
    let mut h = harness(App::new(50));
    h.press("Tab"); // hàng 0 (ScrollView không focus được mặc định)
    assert_eq!(h.focused(), Some(row(0)));
    h.key(NamedKey::ArrowDown);
    h.key(NamedKey::PageDown);
    assert_eq!(offset(&h), 0.0);
}

#[test]
fn a_scroll_view_swallows_text_it_does_not_use() {
    let mut h = focused_sv();
    h.type_text("x");
    h.press("a");
    assert_eq!(
        h.app().forwarded_input,
        0,
        "phím và chữ không dùng bị nuốt, không tới app"
    );
    assert_eq!(offset(&h), 0.0);
}

// ---------------------------------------------------------------------------------------------
// scroll_into_view, focus vào tầm nhìn
// ---------------------------------------------------------------------------------------------

#[test]
fn scroll_into_view_brings_row_40_into_the_viewport() {
    let mut h = harness(App::new(50));
    h.post([Msg::Reveal(40)]); // hàng 40: y 1600..1640
    assert_eq!(
        offset(&h),
        1600.0 + ROW_H - VIEW_H,
        "cuộn ít nhất có thể: hàng sát đáy"
    );
    let r = h.rect_of(&row(40)).unwrap();
    let view = h.rect_of(&sv()).unwrap();
    assert!(
        r.origin.y >= view.origin.y
            && r.origin.y + r.size.height <= view.origin.y + view.size.height,
        "hàng 40 nằm trong vùng nhìn: {r:?} trong {view:?}"
    );
    h.post([Msg::Reveal(0)]);
    assert_eq!(offset(&h), 0.0, "đưa hàng ở trên về: sát đỉnh");
    // Đã trong tầm nhìn thì không cuộn.
    h.post([Msg::Reveal(1)]);
    assert_eq!(offset(&h), 0.0);
}

#[test]
fn scroll_into_view_aligns_the_top_of_a_widget_taller_than_the_viewport() {
    let mut app = App::new(10);
    app.row_h = 150.0; // cao hơn vùng nhìn 100
    let mut h = harness(app);
    h.post([Msg::Reveal(3)]); // hàng 3: y 450..600
    assert_eq!(offset(&h), 450.0, "căn đỉnh");
}

#[test]
fn only_the_last_scroll_request_of_a_frame_is_kept_and_a_missing_widget_is_dropped() {
    let mut h = harness(App::new(50));
    h.post([Msg::RevealTwice(5, 45)]);
    assert_eq!(
        offset(&h),
        45.0 * ROW_H + ROW_H - VIEW_H,
        "yêu cầu cuối thắng"
    );
    let before = offset(&h);
    h.post([Msg::Reveal(55)]); // chỉ có 50 hàng: r55 chưa có trong khung kế tiếp
    assert_eq!(
        offset(&h),
        before,
        "widget không có trong khung: yêu cầu bị bỏ"
    );
    // Yêu cầu bị bỏ không nằm lại cho khung sau: thêm hàng (r55 xuất hiện, ở 2200..2240) rồi vẽ lại không cuộn.
    h.app_mut().rows = 60;
    h.render();
    assert!(h.rect_of(&row(55)).is_some(), "r55 đã có trong khung");
    assert_eq!(offset(&h), before);
}

struct Nest;

impl Ui for Nest {
    type Msg = ();
    fn update(&mut self, _msg: ()) {}
    fn view(&self) -> El {
        El::column(vec![
            El::scroll_view(vec![
                filler(300.0).with_key("top"),
                El::scroll_view(vec![
                    filler(400.0).with_key("a"),
                    filler(20.0).with_key("deep"),
                ])
                .with_key("inner")
                .width(Length::Fixed(150.0))
                .height(Length::Fixed(100.0)),
                filler(300.0).with_key("tail"),
            ])
            .with_key("outer")
            .width(Length::Fixed(200.0))
            .height(Length::Fixed(200.0)),
        ])
    }
    fn on_message(&mut self, _msg: (), cx: &mut UiCx<'_>) {
        cx.scroll_into_view(&WidgetId::from_keys(["outer", "inner", "deep"]));
    }
}

#[test]
fn scroll_into_view_scrolls_every_scroll_view_ancestor_from_the_inside_out() {
    let mut h = Harness::new(Nest, VIEWPORT);
    h.post([()]);
    let deep = h
        .rect_of(&WidgetId::from_keys(["outer", "inner", "deep"]))
        .unwrap();
    let inner = h.rect_of(&WidgetId::from_keys(["outer", "inner"])).unwrap();
    let outer = h.rect_of(&WidgetId::from_keys(["outer"])).unwrap();
    let inside = |a: Rect, b: Rect| {
        a.origin.y >= b.origin.y && a.origin.y + a.size.height <= b.origin.y + b.size.height
    };
    assert!(inside(deep, inner), "{deep:?} trong {inner:?}");
    assert!(inside(inner, outer), "{inner:?} trong {outer:?}");
    let rt = h.ui_app().runtime();
    assert_eq!(
        rt.scroll_offset(&WidgetId::from_keys(["outer", "inner"])),
        Some(320.0)
    );
    assert_eq!(
        rt.scroll_offset(&WidgetId::from_keys(["outer"])),
        Some(200.0)
    );
}

#[test]
fn tab_to_a_partly_visible_row_scrolls_it_into_view_and_shift_tab_scrolls_back() {
    let mut h = harness(App::new(50));
    h.press("Tab");
    h.press("Tab");
    assert_eq!(offset(&h), 0.0, "hàng 0 và 1 đã thấy hết");
    h.press("Tab"); // hàng 2 (80..120) thấy một phần
    assert_eq!(h.focused(), Some(row(2)));
    let r = h.rect_of(&row(2)).unwrap();
    assert!(
        r.origin.y + r.size.height + RING <= VIEW_H,
        "cả vòng focus (rect nới {RING} dp) nằm trong vùng nhìn: {r:?}"
    );
    assert_eq!(offset(&h), 20.0 + RING);
    // Hàng 0 giờ thấy một phần (-22..18): Shift+Tab hai lần tới đó và cuộn về.
    h.press("Shift+Tab");
    h.press("Shift+Tab");
    assert_eq!(h.focused(), Some(row(0)));
    assert_eq!(offset(&h), 0.0);
}

#[test]
fn cx_focus_scrolls_a_widget_into_view_whether_partly_visible_or_scrolled_out() {
    let mut h = harness(App::new(50));
    h.post([Msg::FocusRow(2)]); // thấy một phần (80..120 trong 100)
    assert_eq!(h.focused(), Some(row(2)));
    assert_eq!(
        offset(&h),
        20.0 + RING,
        "focus bằng `UiCx::focus` cuộn widget (cả vòng focus) vào tầm nhìn"
    );
    h.post([Msg::FocusRow(45)]); // bị vùng cuộn cắt hết
    assert_eq!(h.focused(), Some(row(45)));
    assert_eq!(offset(&h), 46.0 * ROW_H + RING - VIEW_H);
    assert_eq!(h.app().clicked, [Msg::FocusRow(1), Msg::FocusRow(1)]);
}

// ---------------------------------------------------------------------------------------------
// ui#86: bàn phím tới widget đã cuộn khỏi vùng nhìn
// ---------------------------------------------------------------------------------------------

/// `inner` nằm trọn trong `outer`.
fn within(inner: Rect, outer: Rect) -> bool {
    inner.origin.x >= outer.origin.x
        && inner.origin.y >= outer.origin.y
        && inner.origin.x + inner.size.width <= outer.origin.x + outer.size.width
        && inner.origin.y + inner.size.height <= outer.origin.y + outer.size.height
}

#[test]
fn tab_reaches_every_row_below_the_fold_and_scrolls_it_into_view() {
    let mut h = harness(App::new(12));
    let view = h.rect_of(&sv()).unwrap();
    for i in 0..12 {
        h.press("Tab");
        assert_eq!(h.focused(), Some(row(i)));
        let r = h.rect_of(&row(i)).unwrap();
        assert!(within(r, view), "hàng {i}: {r:?} trong {view:?}");
    }
    h.press("Tab");
    assert_eq!(h.focused(), Some(WidgetId::from_keys(["after"])));
    // Quay vòng về hàng 0 đang nằm trên vùng nhìn, rồi lùi về nút sau, rồi hàng cuối đang nằm dưới vùng nhìn.
    h.press("Tab");
    assert_eq!((h.focused(), offset(&h)), (Some(row(0)), 0.0));
    h.press("Shift+Tab");
    h.press("Shift+Tab");
    assert_eq!(h.focused(), Some(row(11)));
    assert!(within(h.rect_of(&row(11)).unwrap(), view));
}

#[test]
fn a_focused_widget_keeps_the_focus_while_scrolled_out() {
    let mut h = harness(App::new(50));
    h.press("Tab");
    down(&mut h, 20.0);
    let away = offset(&h);
    assert!(away > ROW_H, "tiền đề: hàng 0 bị cắt hết");
    assert_eq!(h.focused(), Some(row(0)));
    assert_eq!(offset(&h), away, "giữ focus không kéo nội dung về");
    assert!(
        !h.interactive_ids().contains(&row(0)),
        "vẫn không phải đích của con trỏ"
    );
    // Tab đi tiếp từ chỗ focus đang đứng, không từ đầu vùng nhìn.
    h.press("Tab");
    assert_eq!(h.focused(), Some(row(1)));
    assert!(offset(&h) < away);
}

#[test]
fn tab_brings_back_the_only_focusable_widget_after_it_scrolled_out() {
    let tree = El::column(vec![
        El::scroll_view(vec![
            El::button("a", ())
                .with_key("a")
                .height(Length::Fixed(ROW_H)),
            filler(600.0).with_key("tail"),
        ])
        .with_key("sv")
        .width(Length::Fixed(200.0))
        .height(Length::Fixed(VIEW_H)),
    ]);
    let mut h = Harness::new(Tree(tree), VIEWPORT);
    let a = WidgetId::from_keys(["sv", "a"]);
    h.press("Tab");
    h.scroll_at(INSIDE, -20.0);
    let at = |h: &Harness<Tree>| h.ui_app().runtime().scroll_offset(&sv()).unwrap();
    assert!(at(&h) > ROW_H);
    assert_eq!(h.focused(), Some(a.clone()));
    h.press("Tab");
    assert_eq!(h.focused(), Some(a));
    assert_eq!(at(&h), 0.0);
}

/// Một nút trong `ScrollView`; thông điệp duy nhất gọi `act`.
struct Steer {
    act: fn(&mut UiCx<'_>),
}

fn only_button() -> WidgetId {
    WidgetId::from_keys(["sv", "a"])
}

impl Ui for Steer {
    type Msg = ();
    fn update(&mut self, _msg: ()) {}
    fn view(&self) -> El {
        El::column(vec![
            El::scroll_view(vec![
                El::button("a", ())
                    .with_key("a")
                    .height(Length::Fixed(ROW_H)),
                filler(600.0).with_key("tail"),
            ])
            .with_key("sv")
            .width(Length::Fixed(200.0))
            .height(Length::Fixed(VIEW_H)),
        ])
    }
    fn on_message(&mut self, _msg: (), cx: &mut UiCx<'_>) {
        (self.act)(cx);
    }
}

/// ui#95: focus không đổi nhưng widget đã cuộn khuất: `UiCx::focus*` cuộn nó về, như Tab.
#[test]
fn cx_focus_calls_bring_back_a_focused_widget_that_scrolled_out() {
    type Act = fn(&mut UiCx<'_>);
    let acts: [(&str, Act); 3] = [
        ("focus", |cx| assert!(cx.focus(&only_button()))),
        ("focus_next", |cx| cx.focus_next()),
        ("focus_prev", |cx| cx.focus_prev()),
    ];
    for (name, act) in acts {
        let mut h = Harness::new(Steer { act }, VIEWPORT);
        let at = |h: &Harness<Steer>| h.ui_app().runtime().scroll_offset(&sv()).unwrap();
        h.press("Tab");
        h.scroll_at(INSIDE, -20.0);
        assert!(at(&h) > ROW_H, "{name}: tiền đề: nút bị cắt hết");
        assert_eq!(h.focused(), Some(only_button()));
        h.post([()]);
        assert_eq!(h.focused(), Some(only_button()), "{name}");
        assert_eq!(at(&h), 0.0, "{name}");
    }
}

/// Focus lại widget đang focus mà vẫn thấy được không phải ý định cuộn: `scroll_into_view` gọi trước đó còn hiệu lực.
#[test]
fn refocusing_a_visible_widget_keeps_an_earlier_scroll_into_view() {
    let mut h = harness(App::new(50));
    h.press("Tab");
    h.post([Msg::Grow {
        rows: 50,
        focus: 0,
        reveal: 40,
        focus_first: false,
    }]);
    assert_eq!(h.focused(), Some(row(0)));
    assert_eq!(offset(&h), 41.0 * ROW_H - VIEW_H);
}

/// ui#95: `ScrollView` (cao 500) thò ra dưới cửa sổ (cao 300): Tab đưa hàng vào phần nằm trong cửa sổ. Hàng 15 trở đi ở dưới
/// đáy cửa sổ kể cả khi đã cuộn hết (độ lệch tối đa 300), nên vẫn không focus được.
#[test]
fn tab_scrolls_into_the_part_of_a_scroll_view_that_is_inside_the_window() {
    let mut app = App::new(20);
    app.view_h = 500.0;
    let mut h = harness(app);
    let window = Rect::new(pt(0.0, 0.0), VIEWPORT);
    for i in 0..15 {
        h.press("Tab");
        assert_eq!(h.focused(), Some(row(i)));
        let r = h.rect_of(&row(i)).unwrap();
        assert!(within(r, window), "hàng {i}: {r:?}");
    }
    assert_eq!(offset(&h), 300.0);
    h.press("Tab");
    assert_eq!((h.focused(), offset(&h)), (Some(row(0)), 0.0));
}

/// ui#100: `ScrollView` trong (cao 480) nằm trong `ScrollView` ngoài (cao 500, chỉ cuộn được 20) thò ra dưới cửa sổ (cao 300).
/// Vùng ngoài không đưa được đáy vùng trong vào cửa sổ, nên vùng trong phải cuộn hàng vào phần còn thấy của nó. Hàng 16 trở
/// đi ở dưới đáy cửa sổ kể cả khi cả hai đã cuộn hết.
#[test]
fn tab_scrolls_a_nested_scroll_view_into_its_part_inside_the_window() {
    let rows = (0..20)
        .map(|i| {
            El::button(format!("b{i}"), ())
                .with_key(format!("b{i}"))
                .height(Length::Fixed(ROW_H))
        })
        .collect();
    let tree = El::column(vec![
        El::scroll_view(vec![
            El::scroll_view(rows)
                .with_key("inner")
                .width(Length::Fixed(150.0))
                .height(Length::Fixed(480.0)),
            filler(40.0).with_key("tail"),
        ])
        .with_key("outer")
        .width(Length::Fixed(200.0))
        .height(Length::Fixed(500.0)),
    ]);
    let id =
        |i: usize| WidgetId::from_keys(["outer".to_owned(), "inner".to_owned(), format!("b{i}")]);
    let mut h = Harness::new(Tree(tree), VIEWPORT);
    let window = Rect::new(pt(0.0, 0.0), VIEWPORT);
    for i in 0..16 {
        h.press("Tab");
        assert_eq!(h.focused(), Some(id(i)));
        let r = h.rect_of(&id(i)).unwrap();
        assert!(within(r, window), "hàng {i}: {r:?}");
    }
    h.press("Tab");
    assert_eq!(h.focused(), Some(id(0)));
    assert!(within(h.rect_of(&id(0)).unwrap(), window));
}

/// Nút trong hai `ScrollView` lồng nhau: vùng cuộn trong cũng nằm dưới nếp gấp của vùng ngoài.
#[test]
fn tab_scrolls_every_ancestor_to_reach_a_widget_nested_below_two_folds() {
    let tree = El::column(vec![
        El::scroll_view(vec![
            filler(500.0).with_key("head"),
            El::scroll_view(vec![
                filler(300.0).with_key("gap"),
                El::button("b", ())
                    .with_key("b")
                    .height(Length::Fixed(ROW_H)),
            ])
            .with_key("inner")
            .width(Length::Fixed(150.0))
            .height(Length::Fixed(80.0)),
        ])
        .with_key("outer")
        .width(Length::Fixed(200.0))
        .height(Length::Fixed(200.0)),
    ]);
    let mut h = Harness::new(Tree(tree), VIEWPORT);
    h.press("Tab");
    let b = WidgetId::from_keys(["outer", "inner", "b"]);
    assert_eq!(h.focused(), Some(b.clone()));
    let b = h.rect_of(&b).unwrap();
    for view in [&["outer"][..], &["outer", "inner"]] {
        let view = h
            .rect_of(&WidgetId::from_keys(view.iter().copied()))
            .unwrap();
        assert!(within(b, view), "{b:?} trong {view:?}");
    }
}

/// Bị cắt vì lý do mà cuộn không chữa được: vẫn không focus được, kể cả khi đang ở dưới nếp gấp.
#[test]
fn a_widget_that_scrolling_cannot_reveal_stays_unfocusable() {
    let button = |key: &'static str, w: f32, h: f32| {
        El::button(key, ())
            .with_key(key)
            .width(Length::Fixed(w))
            .height(Length::Fixed(h))
    };
    let scroll = |key: &'static str, height: f32, children: Vec<El>| {
        El::scroll_view(children)
            .with_key(key)
            .width(Length::Fixed(200.0))
            .height(Length::Fixed(height))
    };
    let tree = El::column(vec![
        scroll(
            "sv",
            VIEW_H,
            vec![
                filler(300.0).with_key("gap"),
                // Lệch hẳn sang phải vùng nhìn: `ScrollView` chỉ cuộn dọc.
                El::row(vec![
                    El::column(vec![])
                        .with_key("push")
                        .width(Length::Fixed(250.0))
                        .height(Length::Fixed(ROW_H)),
                    button("right", 60.0, ROW_H),
                ])
                .with_key("line"),
                button("flat", 60.0, 0.0),
                button("ok", 60.0, ROW_H),
            ],
        ),
        // Vùng nhìn cao 0: cuộn cách nào cũng không thấy.
        scroll("shut", 0.0, vec![button("in", 60.0, ROW_H)]),
        filler(400.0).with_key("tall"),
        // Dưới đáy cửa sổ, và cửa sổ không cuộn.
        button("off", 60.0, ROW_H),
    ]);
    let mut h = Harness::new(Tree(tree), VIEWPORT);
    for step in ["Tab", "Tab", "Shift+Tab"] {
        h.press(step);
        assert_eq!(
            h.focused(),
            Some(WidgetId::from_keys(["sv", "ok"])),
            "{step}: chỉ `ok` cuộn tới được"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Đổi cỡ, đổi nội dung: kẹp lại
// ---------------------------------------------------------------------------------------------

#[test]
fn a_larger_viewport_or_fewer_rows_clamp_the_stored_offset_back() {
    let mut h = harness(App::new(50));
    down(&mut h, 10_000.0);
    assert_eq!(offset(&h), 1900.0);
    h.app_mut().view_h = 300.0; // nội dung 2000: tối đa 1700
    h.render();
    assert_eq!(offset(&h), 1700.0, "runtime được ghi lại giá trị đã kẹp");
    assert_eq!(applied(&h), 1700.0);
    h.app_mut().rows = 10; // nội dung 400: tối đa 100
    h.render();
    assert_eq!(offset(&h), 100.0);
    h.app_mut().rows = 3; // 120 < 300: không cuộn được
    h.render();
    assert_eq!(offset(&h), 0.0);
    assert_eq!(h.layout().get(&sv()).unwrap().scroll.unwrap().thumb, None);
    // Nội dung dài lại: độ lệch không tự trở lại.
    h.app_mut().rows = 50;
    h.render();
    assert_eq!(offset(&h), 0.0);
}

#[test]
fn a_viewport_resize_event_keeps_the_offset_valid() {
    let mut app = App::new(50);
    app.view_h = 250.0;
    let mut h = harness(app);
    down(&mut h, 10_000.0);
    assert_eq!(offset(&h), 2000.0 - 250.0);
    h.send(PlatformEvent::Resized {
        size: Size::new(300.0, 200.0),
        scale_factor: 1.0,
    });
    assert_eq!(
        offset(&h),
        1750.0,
        "ScrollView Fixed: không đổi theo cửa sổ"
    );
    h.app_mut().view_h = 150.0;
    h.render();
    assert_eq!(
        offset(&h),
        1750.0,
        "vùng nhìn nhỏ lại: tối đa lớn lên, độ lệch giữ"
    );
}

// ---------------------------------------------------------------------------------------------
// Layout trực tiếp: snap, NaN, vô cực
// ---------------------------------------------------------------------------------------------

fn boxes(n: usize, height: f32) -> Vec<El> {
    (0..n)
        .map(|i| {
            El::column(vec![])
                .with_key(format!("b{i}"))
                .width(Length::Fixed(50.0))
                .height(Length::Fixed(height))
        })
        .collect()
}

fn laid_out(root: &El, scale: f32, stored: f32) -> LayoutTree {
    let mut runtime = UiRuntime::new();
    runtime.reconcile(root).expect("reconcile");
    runtime.state_mut(&sv()).expect("sv").scroll_offset = stored;
    layout(
        root,
        &LayoutInput::new(Size::new(300.0, 200.0), scale, &Theme::light()),
        &mut FixedAdvanceMeasure::new(0.5),
        &runtime,
    )
    .expect("layout")
}

#[test]
fn layout_of_a_scroll_view_stays_on_the_pixel_grid_and_keeps_content_size_whatever_the_offset() {
    let root: El = El::column(vec![
        El::scroll_view(boxes(30, 37.3))
            .with_key("sv")
            .width(Length::Fixed(120.0))
            .height(Length::Fixed(101.7)),
    ]);
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let zero = laid_out(&root, scale, 0.0);
        let zero_node = zero.get(&sv()).unwrap();
        let max = zero_node.scroll.unwrap().max_offset;
        assert!(max > 0.0, "scale {scale}");
        let on_grid = |v: f32| ((v * scale).round() - v * scale).abs() < 1e-3;
        for stored in [
            0.0,
            0.3,
            123.4,
            1e9,
            -5.0,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            let tree = laid_out(&root, scale, stored);
            let node = tree.get(&sv()).unwrap();
            let info = node.scroll.unwrap();
            let want = if stored.is_nan() || stored <= 0.0 {
                0.0
            } else if stored >= max {
                max
            } else {
                stored.clamp(0.0, max)
            };
            assert!(
                (0.0..=max).contains(&info.offset),
                "scale {scale}, {stored}: {} ngoài [0, {max}]",
                info.offset
            );
            assert!(
                (info.offset - want).abs() <= 0.5 / scale + 1e-3,
                "scale {scale}, {stored}: {} xa {want}",
                info.offset
            );
            assert!(
                on_grid(info.offset),
                "scale {scale}, {stored}: độ lệch {} lệch lưới",
                info.offset
            );
            assert_eq!(
                node.content_size, zero_node.content_size,
                "scale {scale}, {stored}"
            );
            assert_eq!(info.max_offset, max);
            for n in tree.nodes() {
                let (x2, y2) = (
                    n.rect.origin.x + n.rect.size.width,
                    n.rect.origin.y + n.rect.size.height,
                );
                assert!(
                    [n.rect.origin.x, n.rect.origin.y, x2, y2]
                        .iter()
                        .all(|&v| on_grid(v)),
                    "scale {scale}, {stored}: {} lệch lưới: {:?}",
                    n.id,
                    n.rect
                );
            }
            let first = tree.get(&WidgetId::from_keys(["sv", "b0"])).unwrap();
            approx(
                first.rect.origin.y,
                zero.get(&WidgetId::from_keys(["sv", "b0"]))
                    .unwrap()
                    .rect
                    .origin
                    .y
                    - info.offset,
                1e-3,
                "con đầu dời đúng độ lệch đã áp",
            );
            if let Some(thumb) = info.thumb {
                assert!(
                    thumb.origin.y >= info.track.origin.y - 1e-3
                        && thumb.origin.y + thumb.size.height
                            <= info.track.origin.y + info.track.size.height + 1e-3,
                    "scale {scale}, {stored}: con trượt {thumb:?} ngoài dải {:?}",
                    info.track
                );
                assert!(
                    (info.track.size.height - thumb.size.height) * scale >= 1.0 - 1e-3,
                    "scale {scale}, {stored}: con trượt {thumb:?} phải còn ít nhất 1 px hành trình"
                );
            }
        }
    }
}

#[test]
fn scrolled_children_move_up_by_the_offset_but_keep_the_clip_of_the_view() {
    let root: El = El::column(vec![
        El::scroll_view(boxes(10, 40.0))
            .with_key("sv")
            .width(Length::Fixed(100.0))
            .height(Length::Fixed(100.0)),
    ]);
    let tree = laid_out(&root, 1.0, 130.0);
    let view = tree.get(&sv()).unwrap().rect;
    for i in 0..10 {
        let n = tree
            .get(&WidgetId::from_keys(["sv".to_owned(), format!("b{i}")]))
            .unwrap();
        assert_eq!(n.rect.origin.y, 40.0 * i as f32 - 130.0);
        assert_eq!(
            n.clip,
            Some(view),
            "clip luôn là rect của ScrollView, không trượt theo nội dung"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Vẽ: thanh cuộn, clip, golden
// ---------------------------------------------------------------------------------------------

fn paint_scene(
    root: &El,
    scale: f32,
    theme: &Theme,
    set: impl Fn(&mut UiRuntime),
) -> (LayoutTree, DisplayList) {
    let mut runtime = UiRuntime::new();
    runtime.reconcile(root).expect("reconcile");
    set(&mut runtime);
    let tree = layout(
        root,
        &LayoutInput::new(Size::new(260.0, 160.0), scale, theme),
        &mut FixedAdvanceMeasure::new(0.5),
        &runtime,
    )
    .expect("layout");
    let list = paint(root, &tree, &runtime, &PaintInput::new(theme, scale)).expect("paint");
    (tree, list)
}

fn clip_depth(list: &DisplayList) -> usize {
    list.iter()
        .map(|p| match p {
            Primitive::Clip(group) => 1 + clip_depth(group.content()),
            _ => 0,
        })
        .max()
        .unwrap_or(0)
}

fn rects_in(list: &DisplayList, out: &mut Vec<RectPrimitive>) {
    for p in list.iter() {
        match p {
            Primitive::Clip(group) => rects_in(group.content(), out),
            Primitive::Rect(r) => out.push(r.clone()),
            _ => {}
        }
    }
}

fn labels(n: usize) -> Vec<El> {
    (1..=n)
        .map(|i| El::label(format!("Hàng {i}")).with_key(format!("l{i}")))
        .collect()
}

fn list_tree() -> El {
    El::column(vec![
        El::label("Trước").with_key("before"),
        El::scroll_view(labels(12))
            .with_key("sv")
            .surface(SurfaceRole::Surface)
            .width(Length::Fixed(200.0))
            .height(Length::Fixed(100.0)),
    ])
    .padding(macon_ui::layouts::Insets::all(8.0))
}

fn sv_id() -> WidgetId {
    sv()
}

fn golden_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/scroll")
        .join(format!("{name}.txt"))
}

fn scrolled_to(offset: f32) -> impl Fn(&mut UiRuntime) {
    move |runtime| {
        runtime.state_mut(&sv_id()).unwrap().scroll_offset = offset;
    }
}

#[test]
fn golden_scroll_top_mid_end_and_dragging() {
    let light = Theme::light();
    let dark = Theme::dark();
    // 12 hàng nhãn trong vùng nhìn 100: nội dung dài hơn vùng nhìn (độ lệch 51 nằm giữa, 1e9 bị kẹp về cuối).
    type Setup = Box<dyn Fn(&mut UiRuntime)>;
    let cases: [(&str, &Theme, Setup); 4] = [
        ("top_light", &light, Box::new(scrolled_to(0.0))),
        ("mid_light", &light, Box::new(scrolled_to(51.0))),
        ("end_light", &light, Box::new(scrolled_to(1e9))),
        (
            "dragging_mid_dark",
            &dark,
            Box::new(|runtime: &mut UiRuntime| {
                let id = sv_id();
                runtime.state_mut(&id).unwrap().scroll_offset = 51.0;
                runtime.state_mut(&id).unwrap().pressed = true;
            }),
        ),
    ];
    for (name, theme, set) in cases {
        let (tree, list) = paint_scene(&list_tree(), 1.0, theme, set);
        assert_eq!(clip_depth(&list), 1, "{name}: clip phẳng");
        let node = tree.get(&sv_id()).unwrap();
        assert!(node.scroll.unwrap().thumb.is_some(), "{name}");
        assert_golden(golden_path(name), &dump_display_list(&list));
    }
}

#[test]
fn the_thumb_is_drawn_after_every_descendant_in_the_scroll_views_clip_with_the_theme_colour() {
    for theme in [Theme::light(), Theme::dark()] {
        let (tree, list) = paint_scene(&list_tree(), 1.0, &theme, scrolled_to(30.0));
        let node = tree.get(&sv_id()).unwrap();
        let thumb = node.scroll.unwrap().thumb.unwrap();
        let clip = node.clip.expect("ScrollView có clip");
        let group = list
            .iter()
            .find_map(|p| match p {
                Primitive::Clip(group) => Some(group),
                _ => None,
            })
            .expect("nhóm clip của ScrollView");
        let mut inside = Vec::new();
        rects_in(group.content(), &mut inside);
        let last = inside.last().expect("có rect trong nhóm");
        assert_eq!(
            last.rect, thumb,
            "con trượt là rect cuối của nhóm clip (vẽ sau mọi hậu duệ)"
        );
        assert_eq!(last.fill, theme.colors.outline);
        assert!(last.rect.size.height >= 24.0 && last.rect.size.width == 6.0);
        assert!(
            clip.origin.x <= thumb.origin.x
                && thumb.origin.x + thumb.size.width <= clip.origin.x + clip.size.width
        );
        // Đang nhấn: màu đậm hơn.
        let (_, pressed) = paint_scene(&list_tree(), 1.0, &theme, |rt| {
            rt.state_mut(&sv_id()).unwrap().pressed = true;
        });
        let mut all = Vec::new();
        rects_in(&pressed, &mut all);
        assert_eq!(
            all.iter()
                .filter(|r| r.fill == theme.colors.text_secondary)
                .count(),
            1
        );
    }
}

#[test]
fn a_scroll_view_without_overflow_paints_no_thumb() {
    let root: El = El::column(vec![
        El::scroll_view(labels(2))
            .with_key("sv")
            .width(Length::Fixed(200.0))
            .height(Length::Fixed(100.0)),
    ]);
    let theme = Theme::light();
    let (_, list) = paint_scene(&root, 1.0, &theme, |_| {});
    let mut all = Vec::new();
    rects_in(&list, &mut all);
    assert!(
        all.iter().all(|r| r.fill != theme.colors.outline),
        "{all:?}"
    );
}

#[test]
fn nested_scroll_views_keep_the_clip_flat_with_a_thumb_each() {
    let inner = El::scroll_view(labels(8))
        .with_key("inner")
        .width(Length::Fixed(160.0))
        .height(Length::Fixed(40.0));
    let root: El = El::column(vec![
        El::scroll_view(vec![
            El::label("a").with_key("a"),
            inner,
            El::label("b").with_key("b"),
            El::label("c").with_key("c"),
        ])
        .with_key("outer")
        .width(Length::Fixed(200.0))
        .height(Length::Fixed(70.0)),
    ]);
    let theme = Theme::light();
    let (tree, list) = paint_scene(&root, 1.0, &theme, |rt| {
        rt.state_mut(&WidgetId::from_keys(["outer"]))
            .unwrap()
            .scroll_offset = 12.0;
        rt.state_mut(&WidgetId::from_keys(["outer", "inner"]))
            .unwrap()
            .scroll_offset = 20.0;
    });
    let depth = clip_depth(&list);
    assert!(depth <= 2, "độ sâu clip {depth}");
    assert_eq!(depth, 1, "clip phẳng: không lồng");
    let mut all = Vec::new();
    rects_in(&list, &mut all);
    for id in [
        WidgetId::from_keys(["outer"]),
        WidgetId::from_keys(["outer", "inner"]),
    ] {
        let thumb = tree
            .get(&id)
            .unwrap()
            .scroll
            .unwrap()
            .thumb
            .expect("cả hai đều tràn");
        assert!(
            all.iter().any(|r| r.rect == thumb),
            "thiếu con trượt của {id}"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Mô hình tham chiếu
// ---------------------------------------------------------------------------------------------

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// Mô hình viết lại từ quy tắc: độ lệch (số nguyên dp nên chính xác), số cuộn chuyển tiếp cho app, số hàng, vùng nhìn.
struct Model {
    offset: f32,
    forwarded: usize,
    rows: usize,
    view_h: f32,
}

impl Model {
    fn max(&self) -> f32 {
        (self.rows as f32 * ROW_H - self.view_h).max(0.0)
    }

    fn clamp(&mut self) {
        self.offset = self.offset.clamp(0.0, self.max());
    }

    /// Có con trượt: tràn, và con trượt (`dải × vùng nhìn / (vùng nhìn + max)`, sàn `min_target`) còn ít nhất 1 px hành
    /// trình (scale 1).
    fn has_thumb(&self) -> bool {
        let len = self.view_h;
        let floor = Theme::light().controls.min_target.min(len);
        let thumb = (len * len / (len + self.max())).clamp(floor, len);
        self.max() > 0.0 && len - thumb >= 1.0
    }

    /// Cuộn thêm `change` dp (dương: xuống): chỉ khi còn cuộn được theo hướng đó; không thì chuyển tiếp.
    fn wheel(&mut self, change: f32) {
        let can = if change > 0.0 {
            self.offset < self.max()
        } else if change < 0.0 {
            self.offset > 0.0
        } else {
            false
        };
        if can {
            self.offset = (self.offset + change).clamp(0.0, self.max());
        } else {
            self.forwarded += 1;
        }
    }

    fn key(&mut self, key: NamedKey) {
        let page = (self.view_h - line()).max(line());
        self.offset = match key {
            NamedKey::ArrowUp => self.offset - line(),
            NamedKey::ArrowDown => self.offset + line(),
            NamedKey::PageUp => self.offset - page,
            NamedKey::PageDown => self.offset + page,
            NamedKey::Home => 0.0,
            NamedKey::End => self.max(),
            _ => self.offset,
        };
        self.clamp();
    }

    /// Hàng nằm ở toạ độ dọc `y` (trong vùng nhìn), nếu có.
    fn row_at(&self, y: f32) -> Option<usize> {
        let index = ((y + self.offset) / ROW_H).floor() as usize;
        (index < self.rows).then_some(index)
    }
}

fn run_scenario(seed: u64) {
    let mut rng = Rng(seed.wrapping_mul(0xD6E8_FEB8_6659_FD93).wrapping_add(1));
    let rows = 1 + rng.below(60);
    let mut app = App::new(rows);
    app.focusable = true;
    let mut h = harness(app);
    let mut model = Model {
        offset: 0.0,
        forwarded: 0,
        rows,
        view_h: VIEW_H,
    };
    let mut expected_clicks: Vec<Msg> = Vec::new();
    let keys = [
        NamedKey::ArrowUp,
        NamedKey::ArrowDown,
        NamedKey::PageUp,
        NamedKey::PageDown,
        NamedKey::Home,
        NamedKey::End,
    ];
    for step in 0..60 {
        let what: String;
        match rng.below(10) {
            0..=2 => {
                let k = rng.below(13) as i32 - 6; // -6..=6 dòng, kể cả 0
                what = format!("wheel {k} dòng");
                h.scroll_at(INSIDE, k as f32);
                model.wheel(-(k as f32) * line());
            }
            3 => {
                let p = rng.below(101) as i32 - 50; // -50..=50 dp
                what = format!("points {p}");
                h.send(PlatformEvent::Scroll {
                    delta: ScrollDelta::Points {
                        x: 0.0,
                        y: p as f32,
                    },
                    position: INSIDE,
                });
                model.wheel(-(p as f32));
            }
            4 | 5 => {
                let key = keys[rng.below(keys.len())];
                what = format!("phím {key:?}");
                h.post([Msg::FocusSv]);
                h.key(key);
                model.key(key);
            }
            6 => {
                let view_h = [60.0, 100.0, 140.0, 200.0][rng.below(4)];
                what = format!("vùng nhìn {view_h}");
                h.app_mut().view_h = view_h;
                h.render();
                model.view_h = view_h;
                model.clamp();
            }
            7 => {
                let rows = 1 + rng.below(60);
                what = format!("{rows} hàng");
                h.app_mut().rows = rows;
                h.render();
                model.rows = rows;
                model.clamp();
            }
            _ => {
                let x = rng.below(180) as f32 + 0.5;
                let y = rng.below(model.view_h as usize) as f32 + 0.5;
                what = format!("nhấp ({x}, {y})");
                h.click_at(pt(x, y));
                if let Some(i) = model.row_at(y) {
                    expected_clicks.push(Msg::Row(i));
                }
            }
        }
        let ctx = format!("hạt {seed}, bước {step}: {what}");
        assert_eq!(offset(&h), model.offset, "{ctx}: độ lệch runtime");
        assert_eq!(applied(&h), model.offset, "{ctx}: độ lệch đã áp");
        assert_eq!(
            h.app().forwarded,
            model.forwarded,
            "{ctx}: số cuộn chuyển cho app"
        );
        assert_eq!(
            h.app().clicked,
            expected_clicks,
            "{ctx}: hàng trúng khi nhấp"
        );
        let info = h.layout().get(&sv()).unwrap().scroll.unwrap();
        assert_eq!(info.max_offset, model.max(), "{ctx}: độ lệch tối đa");
        assert_eq!(info.thumb.is_some(), model.has_thumb(), "{ctx}: con trượt");
    }
}

#[test]
fn reference_model_over_random_wheel_key_resize_content_and_click_sequences() {
    for seed in 0..60 {
        run_scenario(seed);
    }
}

// ---------------------------------------------------------------------------------------------
// Codex u7-r1: trạng thái đã vẽ so với trạng thái dispatch đang dùng (bảng ở `changes/U7.md`)
// ---------------------------------------------------------------------------------------------

/// Độ lệch sau khi Tab tới hàng 2: `20 + RING`.
const TABBED: f32 = 20.0 + RING;

/// Hàng 2 (80..120) cuộn vào bằng Tab: độ lệch 22, đỉnh con trượt thật là `22 / 1900 × 76 = 0,88` dp nhưng được vẽ ở pixel 1.
fn scrolled_to_22() -> Harness<App> {
    let mut h = harness(App::new(50));
    for _ in 0..3 {
        h.press("Tab");
    }
    assert_eq!(offset(&h), TABBED);
    approx(thumb(&h).origin.y, 1.0, 0.01, "đỉnh con trượt đã snap");
    h
}

#[test]
fn pressing_a_rounded_thumb_does_not_move_the_content() {
    let mut h = scrolled_to_22();
    let p = pt(197.0, 5.0); // trong con trượt (1..25)
    h.hover(p);
    mouse(&mut h, ButtonState::Pressed, p);
    assert_eq!(offset(&h), TABBED, "nhấn trên con trượt");
    assert_eq!(applied(&h), TABBED);
    mouse(&mut h, ButtonState::Released, p);
    assert_eq!(offset(&h), TABBED, "nhả tại chỗ");
    assert!(h.app().clicked.is_empty());
}

#[test]
fn dragging_a_rounded_thumb_moves_by_the_pointer_delta_only() {
    let mut h = scrolled_to_22();
    let p = pt(197.0, 5.0);
    h.hover(p);
    mouse(&mut h, ButtonState::Pressed, p);
    h.hover(pt(197.0, 6.0));
    approx(offset(&h), TABBED + 1.0 / 76.0 * 1900.0, 0.01, "một dp kéo");
    h.hover(pt(197.0, 5.0));
    approx(
        offset(&h),
        TABBED,
        0.01,
        "về chỗ nhấn thì về đúng độ lệch lúc nhấn",
    );
    h.hover(pt(60.0, 5.0)); // ra ngoài dải theo chiều ngang: dy vẫn là 0
    approx(offset(&h), TABBED, 0.01, "chỉ chiều dọc");
    mouse(&mut h, ButtonState::Released, pt(60.0, 5.0));
}

/// Ngoài (200 x 200, nội dung 700) chứa [trong (cùng rộng 200, cao 100, nội dung 400), filler 600]: hai dải cùng mép phải, cùng
/// bắt đầu ở y = 0, nên hai con trượt chồng lên nhau ở (197, 10); con trượt ngoài vẽ sau.
fn nested_same_width() -> El {
    El::column(vec![
        El::scroll_view(vec![
            El::scroll_view(vec![filler(400.0).with_key("a")])
                .with_key("inner")
                .width(Length::Fixed(200.0))
                .height(Length::Fixed(100.0)),
            filler(600.0).with_key("tail"),
        ])
        .with_key("outer")
        .width(Length::Fixed(200.0))
        .height(Length::Fixed(200.0)),
    ])
}

#[test]
fn overlapping_scrollbars_of_nested_scroll_views_go_to_the_one_painted_last() {
    let mut h = Harness::new(Tree(nested_same_width()), VIEWPORT);
    let outer = WidgetId::from_keys(["outer"]);
    let inner = WidgetId::from_keys(["outer", "inner"]);
    let p = pt(197.0, 10.0);
    for id in [&inner, &outer] {
        let thumb = h
            .layout()
            .get(id)
            .and_then(|n| n.scroll)
            .and_then(|s| s.thumb);
        assert!(
            thumb.is_some_and(|t| t.contains(p)),
            "{id:?}: con trượt chồng tại {p:?}"
        );
    }
    h.hover(p);
    mouse_tree(&mut h, ButtonState::Pressed, p);
    assert_eq!(
        h.ui_app().runtime().capture().owner(),
        Some(&outer),
        "con trượt ngoài vẽ sau nên nhận nhấn"
    );
    h.hover(pt(197.0, 50.0));
    assert!(h.ui_app().runtime().scroll_offset(&outer).unwrap() > 0.0);
    assert_eq!(h.ui_app().runtime().scroll_offset(&inner), Some(0.0));
    mouse_tree(&mut h, ButtonState::Released, pt(197.0, 50.0));
}

/// Codex u7-r6: dải thanh cuộn của `ScrollView` ngoài vẽ đè lên `ScrollView` trong, nên con lăn trên dải đi tới ngoài
/// (đích `Scrollbar(outer)` của `pointer_target`), không tới trong dù trong còn cuộn được.
#[test]
fn the_wheel_on_an_outer_scroll_bar_scrolls_the_outer_view_not_the_inner_one_under_it() {
    let mut h = Harness::new(Tree(nested_same_width()), VIEWPORT);
    // Ngoài dải (x = 100, trên trong): trong nhận như thường.
    h.scroll_at(pt(100.0, 50.0), -5.0);
    assert_eq!(nested_offsets(&h), (100.0, 0.0), "ngoài dải: trong cuộn");
    let over_bar = pt(197.0, 10.0); // con trượt của cả hai chồng nhau (xem test trên)
    // Ngoài ở đầu, không cuộn lên được: không chuyển vào `ScrollView` trong đang bị dải che (trong cuộn lên được), mà đi
    // tiếp ra app.
    h.scroll_at(over_bar, 1.0);
    assert_eq!(
        nested_offsets(&h),
        (100.0, 0.0),
        "trên dải ngoài, ngoài hết chỗ cuộn: trong vẫn không nhận"
    );
    h.scroll_at(over_bar, -5.0);
    assert_eq!(
        nested_offsets(&h),
        (100.0, 100.0),
        "trên dải ngoài: ngoài cuộn dù trong còn cuộn được (200 dp nữa)"
    );
}

/// Đối chứng: `ScrollView` không focus được nằm trong vùng bấm được/có `cursor_icon` (đích con trỏ `Widget` là vùng ngoài)
/// vẫn nhận con lăn: điểm bắt đầu leo không được bỏ qua nút nằm giữa nút trên cùng và đích con trỏ.
#[test]
fn the_wheel_reaches_a_scroll_view_inside_a_cursor_region() {
    let tree = El::column(vec![
        El::column(vec![
            El::scroll_view(vec![filler(400.0)])
                .with_key("inner")
                .width(Length::Fixed(150.0))
                .height(Length::Fixed(100.0)),
        ])
        .with_key("region")
        .cursor_icon(CursorIcon::Pointer),
    ]);
    let mut h = Harness::new(Tree(tree), VIEWPORT);
    h.scroll_at(pt(50.0, 50.0), -5.0);
    let inner = WidgetId::from_keys(["region", "inner"]);
    assert_eq!(h.ui_app().runtime().scroll_offset(&inner), Some(100.0));
}

fn mouse_tree(h: &mut Harness<Tree>, state: ButtonState, position: Point) {
    h.send(PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state,
        position,
    });
}

fn arrow_down(h: &mut Harness<App>, state: ButtonState, repeat: bool) {
    h.send(PlatformEvent::key(
        Key::Named(NamedKey::ArrowDown),
        state,
        repeat,
        Modifiers::default(),
    ));
}

#[test]
fn a_held_key_stops_scrolling_once_the_scroll_view_is_disabled() {
    let mut h = focused_sv();
    arrow_down(&mut h, ButtonState::Pressed, false);
    assert_eq!(offset(&h), line());
    h.app_mut().disabled = true;
    h.render();
    assert_eq!(h.focused(), None, "vô hiệu thì mất focus");
    arrow_down(&mut h, ButtonState::Pressed, true);
    assert_eq!(offset(&h), line(), "lần lặp không cuộn widget đã vô hiệu");
    arrow_down(&mut h, ButtonState::Released, false);
}

#[test]
fn scroll_keys_do_not_rebuild_the_view() {
    let mut h = focused_sv();
    let (views, redraws) = (h.view_count(), h.redraw_count());
    h.key(NamedKey::ArrowDown);
    assert_eq!(offset(&h), line());
    assert!(h.redraw_count() > redraws, "cuộn xin khung");
    h.key(NamedKey::End);
    assert_eq!(offset(&h), 1900.0);
    arrow_down(&mut h, ButtonState::Pressed, false);
    h.key(NamedKey::ArrowUp);
    h.key(NamedKey::Home);
    assert_eq!(offset(&h), 0.0);
    assert_eq!(h.view_count(), views, "phím cuộn không gọi Ui::view");
    // Đối chứng: phím không phải của ScrollView vẫn theo hợp đồng U6 (mọi lần nhấn phím gọi `on_key`, dựng lại).
    h.press("Alt+ArrowDown"); // Continue, không ai dùng: không xin khung nhưng `view` đã bị đánh dấu
    h.render();
    assert_eq!(h.view_count(), views + 1);
}

#[test]
fn a_scroll_key_still_rebuilds_when_on_key_invalidates() {
    let mut app = App::new(50);
    app.focusable = true;
    app.invalidate_on_key = true;
    let mut h = harness(app);
    h.press("Tab");
    let views = h.view_count();
    h.key(NamedKey::ArrowDown);
    assert_eq!(offset(&h), line());
    assert_eq!(
        h.view_count(),
        views + 1,
        "app đã đánh dấu: `view` dựng lại"
    );
}

type Ui50 = UiApp<App>;

fn frame(app: &mut Ui50, host: &mut FakeHost) -> EventScope {
    app.handle(PlatformEvent::RedrawRequested, host)
}

/// Nhấn rồi nhả Tab; trả scope của lần nhả (cho `post` ngay sau).
fn tab(app: &mut Ui50, host: &mut FakeHost) -> EventScope {
    let [pressed, released] = [ButtonState::Pressed, ButtonState::Released].map(|state| {
        PlatformEvent::key(
            Key::Named(NamedKey::Tab),
            state,
            false,
            Modifiers::default(),
        )
    });
    app.handle(pressed, host);
    app.handle(released, host)
}

fn button(app: &mut Ui50, host: &mut FakeHost, state: ButtonState, position: Point) -> EventScope {
    app.handle(
        PlatformEvent::PointerButton {
            button: PointerButton::Primary,
            state,
            position,
        },
        host,
    )
}

/// Khởi động `UiApp` thẳng trên `FakeHost` (không `Harness`, vì `Harness::send` xả khung sau từng sự kiện), để nhiều thao
/// tác dồn vào trước **một** khung. Trả kèm scope của khung đầu (cho `post` ngay sau).
fn started(app: App) -> (Ui50, FakeHost, EventScope) {
    let mut app = UiApp::new(app);
    let mut host = FakeHost::new();
    app.handle(
        PlatformEvent::Resized {
            size: VIEWPORT,
            scale_factor: 1.0,
        },
        &mut host,
    );
    let scope = frame(&mut app, &mut host);
    (app, host, scope)
}

/// Như [`started`] với 50 hàng, rồi Tab tới hàng 1.
fn at_row_1() -> (Ui50, FakeHost, EventScope) {
    let (mut app, mut host, mut scope) = started(App::new(50));
    for _ in 0..2 {
        tab(&mut app, &mut host);
        scope = frame(&mut app, &mut host);
    }
    assert_eq!(app.runtime().focused(), Some(&row(1)));
    (app, host, scope)
}

#[test]
fn a_mouse_focus_cancels_the_pending_focus_scroll() {
    let (mut app, mut host, _) = at_row_1();
    tab(&mut app, &mut host); // hàng 2 (80..120): xin cuộn 20 dp, chưa có khung nào
    assert_eq!(app.runtime().focused(), Some(&row(2)));
    // Chuột chọn hàng 0 (0..40) trước khi khung đó được dựng.
    let p = pt(50.0, 30.0);
    app.handle(PlatformEvent::PointerMoved { position: p }, &mut host);
    button(&mut app, &mut host, ButtonState::Pressed, p);
    assert_eq!(app.runtime().focused(), Some(&row(0)));
    frame(&mut app, &mut host);
    assert_eq!(
        app.runtime().scroll_offset(&sv()),
        Some(0.0),
        "yêu cầu cuộn của Tab bị huỷ: hàng đang nhấn không bị dời khỏi con trỏ"
    );
    button(&mut app, &mut host, ButtonState::Released, p);
    assert_eq!(app.app().clicked, [Msg::Row(0)]);
}

#[test]
fn an_explicit_scroll_into_view_survives_a_mouse_focus() {
    let (mut app, mut host, scope) = at_row_1();
    app.post(scope, [Msg::Reveal(2)], &mut host); // app tự xin: cuộn hàng 2 vào, chưa có khung
    let p = pt(50.0, 30.0);
    app.handle(PlatformEvent::PointerMoved { position: p }, &mut host);
    button(&mut app, &mut host, ButtonState::Pressed, p);
    assert_eq!(app.runtime().focused(), Some(&row(0)));
    frame(&mut app, &mut host);
    assert_eq!(
        app.runtime().scroll_offset(&sv()),
        Some(20.0),
        "chỉ yêu cầu sinh từ focus bị huỷ, `UiCx::scroll_into_view` vẫn chạy"
    );
}

// ---------------------------------------------------------------------------------------------
// Codex u7-r2 (A): một lần kéo dùng một hình học (bảng ở `changes/U7.md`)
// ---------------------------------------------------------------------------------------------

/// Hành trình (dp) của con trượt trong khung đã vẽ.
fn span(h: &Harness<App>) -> f32 {
    let info = h.layout().get(&sv()).unwrap().scroll.unwrap();
    info.track.size.height - thumb(h).size.height
}

#[test]
fn a_drag_keeps_its_press_geometry_and_the_thumb_keeps_its_length_across_frames() {
    // Vùng nhìn 100, nội dung 6 × 20 = 120, scale 1: con trượt 83,33 dp, làm tròn **một lần** thành 83 (hành trình 17).
    let mut app = App::new(6);
    app.row_h = 20.0;
    let mut h = harness(app);
    assert_eq!(thumb(&h).size.height, 83.0);
    let grab = pt(197.0, 40.0);
    h.hover(grab);
    mouse(&mut h, ButtonState::Pressed, grab);
    let at = pt(197.0, 53.6);
    h.hover(at);
    approx(offset(&h), 13.6 / 17.0 * 20.0, 0.01, "13,6 dp kéo");
    // Ở offset 16, snap hai cạnh (cách cũ, r2) cho 13..97 = 84 dp; nay chiều dài không đổi theo độ lệch (r4 #2).
    assert_eq!(
        thumb(&h).size.height,
        83.0,
        "con trượt không đổi dài khi cuộn"
    );
    assert_eq!(span(&h), 17.0);
    let dragged = offset(&h);
    // Khung dựng lại (cả `view`) giữa lúc kéo, chuột đứng yên: độ lệch không đổi.
    h.app_mut();
    h.render();
    h.hover(at);
    assert_eq!(
        offset(&h),
        dragged,
        "cùng toạ độ con trỏ thì cùng độ lệch dù con trượt đã vẽ dài khác"
    );
    h.hover(grab);
    approx(
        offset(&h),
        0.0,
        0.01,
        "về điểm nhấn thì về độ lệch lúc nhấn",
    );
    mouse(&mut h, ButtonState::Released, grab);
}

#[test]
fn a_drag_re_anchors_where_the_pointer_is_when_the_content_changes() {
    let mut h = harness(App::new(50)); // hành trình 76 ứng với 1900
    let grab = pt(197.0, 12.0);
    h.hover(grab);
    mouse(&mut h, ButtonState::Pressed, grab);
    h.hover(pt(197.0, 50.0));
    approx(offset(&h), 950.0, 0.01, "kéo 38 dp");
    // Nội dung dài gấp đôi giữa lúc kéo (tối đa 3900, con trượt vẫn ở sàn 24 nên hành trình vẫn 76).
    h.app_mut().rows = 100;
    h.render();
    h.hover(pt(197.0, 50.0));
    approx(
        offset(&h),
        950.0,
        0.01,
        "chuột đứng yên: nội dung không nhảy",
    );
    h.hover(pt(197.0, 60.0));
    approx(
        offset(&h),
        950.0 + 10.0 / 76.0 * 3900.0,
        0.01,
        "từ đó kéo theo hình học mới",
    );
    // Nội dung co lại hết tràn: không còn con trượt, lần rê bị bỏ qua, capture giữ tới khi nhả.
    h.app_mut().rows = 2;
    h.render();
    assert!(
        h.layout()
            .get(&sv())
            .unwrap()
            .scroll
            .unwrap()
            .thumb
            .is_none()
    );
    h.hover(pt(197.0, 70.0));
    assert_eq!(offset(&h), 0.0);
    assert_eq!(h.ui_app().runtime().capture().owner(), Some(&sv()));
    // Tràn lại: neo lại ở lần rê trước (y = 70, độ lệch 0).
    h.app_mut().rows = 50;
    h.render();
    h.hover(pt(197.0, 70.0));
    assert_eq!(offset(&h), 0.0, "chuột đứng yên");
    h.hover(pt(197.0, 80.0));
    approx(offset(&h), 10.0 / 76.0 * 1900.0, 0.01, "kéo tiếp 10 dp");
    mouse(&mut h, ButtonState::Released, pt(197.0, 80.0));
    assert_eq!(h.ui_app().runtime().capture().owner(), None);
}

#[test]
fn a_track_without_one_pixel_of_travel_has_no_thumb_and_takes_no_press() {
    // Dải 20 dp < `min_target` 24: con trượt sẽ phủ kín dải, không có hành trình.
    let mut app = App::new(50);
    app.view_h = 20.0;
    let mut h = harness(app);
    let info = h.layout().get(&sv()).unwrap().scroll.unwrap();
    assert!(info.max_offset > 0.0, "nội dung vẫn tràn");
    assert_eq!(info.thumb, None, "không có con trượt");
    let p = pt(197.0, 10.0);
    h.hover(p);
    mouse(&mut h, ButtonState::Pressed, p);
    assert_eq!(
        h.ui_app().runtime().capture().owner(),
        None,
        "không bắt capture"
    );
    assert!(!h.ui_app().runtime().state(&sv()).unwrap().pressed);
    h.hover(pt(197.0, 15.0));
    mouse(&mut h, ButtonState::Released, pt(197.0, 15.0));
    assert_eq!(offset(&h), 0.0);
    h.scroll_at(pt(90.0, 10.0), -1.0);
    assert_eq!(offset(&h), line(), "con lăn vẫn cuộn");
    // Đối chứng: dải 25 dp, con trượt ở sàn 24: đúng 1 px hành trình, kéo được.
    let mut app = App::new(50);
    app.view_h = 25.0;
    let mut h = harness(app);
    assert_eq!(thumb(&h).size.height, 24.0);
    let grab = pt(197.0, 12.0);
    h.hover(grab);
    mouse(&mut h, ButtonState::Pressed, grab);
    assert_eq!(h.ui_app().runtime().capture().owner(), Some(&sv()));
    h.hover(pt(197.0, 13.0));
    assert_eq!(offset(&h), 2000.0 - 25.0, "1 dp kéo là cả hành trình");
    mouse(&mut h, ButtonState::Released, pt(197.0, 13.0));
}

// ---------------------------------------------------------------------------------------------
// Codex u7-r3: trạng thái đã lưu theo `WidgetId` sống qua việc widget bị thay (cùng id)
// ---------------------------------------------------------------------------------------------

#[test]
fn a_held_key_does_not_scroll_a_new_scroll_view_that_reuses_the_id() {
    let mut h = focused_sv();
    arrow_down(&mut h, ButtonState::Pressed, false);
    assert_eq!(offset(&h), line());
    // Giữ phím, app bỏ `ScrollView` rồi thêm lại cùng khoá ở một khung sau.
    h.app_mut().hidden = true;
    h.render();
    assert!(h.ui_app().runtime().scroll_offset(&sv()).is_none());
    h.app_mut().hidden = false;
    h.render();
    assert_eq!(offset(&h), 0.0, "widget mới, trạng thái mới");
    arrow_down(&mut h, ButtonState::Pressed, true);
    assert_eq!(
        offset(&h),
        0.0,
        "lần lặp thuộc lần nhấn của widget cũ, không cuộn widget mới"
    );
    arrow_down(&mut h, ButtonState::Released, false);
    // Lần nhấn mới trên widget mới (có focus lại) vẫn cuộn bình thường.
    h.press("Tab");
    assert_eq!(h.focused(), Some(sv()));
    h.key(NamedKey::ArrowDown);
    assert_eq!(offset(&h), line());
}

#[test]
fn a_drag_does_not_jump_back_when_the_thumb_reappears_without_a_pointer_move_between() {
    let mut h = harness(App::new(50)); // hành trình 76 ứng với 1900
    let grab = pt(197.0, 12.0);
    h.hover(grab);
    mouse(&mut h, ButtonState::Pressed, grab);
    h.hover(pt(197.0, 50.0));
    approx(offset(&h), 950.0, 0.01, "kéo 38 dp");
    // Hết tràn (offset kẹp về 0), rồi tràn lại với cùng `track_len`, `max_offset`: không có lần rê nào giữa các khung.
    h.app_mut().rows = 2;
    h.render();
    assert_eq!(offset(&h), 0.0);
    h.app_mut().rows = 50;
    h.render();
    assert_eq!(offset(&h), 0.0);
    h.hover(pt(197.0, 50.0));
    assert_eq!(
        offset(&h),
        0.0,
        "chuột đứng yên: nội dung không nhảy về 950"
    );
    h.hover(pt(197.0, 60.0));
    approx(offset(&h), 10.0 / 76.0 * 1900.0, 0.01, "kéo tiếp 10 dp");
    mouse(&mut h, ButtonState::Released, pt(197.0, 60.0));
}

fn track_of(view_h: f32, scale: f32) -> (f32, Option<Rect>) {
    let root: El = El::column(vec![
        El::scroll_view(boxes(30, 40.0))
            .with_key("sv")
            .width(Length::Fixed(120.0))
            .height(Length::Fixed(view_h)),
    ]);
    let info = laid_out(&root, scale, 0.0)
        .get(&sv())
        .and_then(|node| node.scroll)
        .expect("sv là ScrollView");
    assert!(info.max_offset > 0.0);
    (info.track.size.height * scale, info.thumb)
}

#[test]
fn a_track_with_exactly_one_physical_pixel_of_travel_keeps_its_thumb_at_every_scale() {
    // Con trượt có sàn `min_target` = 24 dp = `24 × scale` px; dải dài hơn sàn đúng một pixel vật lý.
    for scale in [1.0_f32, 1.25, 1.5, 2.0] {
        let floor_px = 24.0 * scale;
        for (extra_px, expect) in [(-1.0, false), (0.0, false), (1.0, true), (2.0, true)] {
            let (track_px, thumb) = track_of((floor_px + extra_px) / scale, scale);
            approx(track_px, floor_px + extra_px, 1e-3, "dải đúng số pixel");
            assert_eq!(
                thumb.is_some(),
                expect,
                "scale {scale}: dải {track_px} px, sàn {floor_px} px"
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Codex u7-r2 (B): vòng đời yêu cầu cuộn (bảng ở `changes/U7.md`)
// ---------------------------------------------------------------------------------------------

#[test]
fn blur_cancels_the_focus_scroll_but_not_an_explicit_one() {
    let (mut app, mut host, _) = at_row_1();
    let scope = tab(&mut app, &mut host); // hàng 2 (80..120): xin cuộn 20 dp, chưa có khung nào
    app.post(scope, [Msg::Blur], &mut host);
    frame(&mut app, &mut host);
    assert_eq!(app.runtime().focused(), None);
    assert_eq!(
        app.runtime().scroll_offset(&sv()),
        Some(0.0),
        "hàng đã mất focus: yêu cầu cuộn do focus bị huỷ"
    );
    let (mut app, mut host, scope) = at_row_1();
    app.post(scope, [Msg::Reveal(2)], &mut host);
    app.post(scope, [Msg::Blur], &mut host);
    frame(&mut app, &mut host);
    assert_eq!(
        app.runtime().scroll_offset(&sv()),
        Some(20.0),
        "`scroll_into_view` tường minh không bị `blur` huỷ"
    );
}

#[test]
fn a_focus_scroll_dies_with_the_focus_of_its_target() {
    let (mut app, mut host, _) = at_row_1();
    tab(&mut app, &mut host); // hàng 2: xin cuộn 20 dp
    app.app_mut().disabled_row = Some(2); // khung kế tiếp: hàng 2 còn đó nhưng vô hiệu nên mất focus
    frame(&mut app, &mut host);
    assert_eq!(app.runtime().focused(), None);
    assert_eq!(app.runtime().scroll_offset(&sv()), Some(0.0));
}

#[test]
fn a_present_focus_called_after_scroll_into_view_wins() {
    let mut h = harness(App::new(50));
    h.post([Msg::Grow {
        rows: 50,
        focus: 2,
        reveal: 40,
        focus_first: false,
    }]);
    assert_eq!(h.focused(), Some(row(2)));
    assert_eq!(
        offset(&h),
        TABBED,
        "focus(r2) gọi sau scroll_into_view(r40)"
    );
}

#[test]
fn scroll_into_view_called_after_a_pending_focus_wins() {
    // 2 hàng: r2 và r3 chưa có. Cùng thông điệp: thêm hàng, focus(r2) (chờ), rồi scroll_into_view(r3).
    let mut h = harness(App::new(2));
    h.post([Msg::Grow {
        rows: 50,
        focus: 2,
        reveal: 3,
        focus_first: true,
    }]);
    assert_eq!(
        h.focused(),
        Some(row(2)),
        "focus đang chờ vẫn được thực hiện"
    );
    assert_eq!(
        offset(&h),
        60.0,
        "r3 (120..160) sát đáy: yêu cầu tường minh gọi sau thắng yêu cầu do focus"
    );
}

#[test]
fn a_pending_focus_called_after_scroll_into_view_wins() {
    let (mut app, mut host, _) = started(App::new(2));
    let scope = tab(&mut app, &mut host); // r0: yêu cầu cuộn do focus (không cần cuộn), chưa có khung
    app.post(
        scope,
        [Msg::Grow {
            rows: 50,
            focus: 2,
            reveal: 3,
            focus_first: false,
        }],
        &mut host,
    );
    frame(&mut app, &mut host);
    assert_eq!(app.runtime().focused(), Some(&row(2)));
    assert_eq!(
        app.runtime().scroll_offset(&sv()),
        Some(TABBED),
        "focus(r2) gọi sau scroll_into_view(r3): vòng focus của r2 (78..122) sát đáy"
    );
}

// ---------------------------------------------------------------------------------------------
// Codex u7-r4 #1: thao tác trực tiếp trên thanh cuộn huỷ yêu cầu cuộn đang chờ (bộ phân xử, `widgets/scroll.rs`)
// ---------------------------------------------------------------------------------------------

fn moved(app: &mut Ui50, host: &mut FakeHost, position: Point) {
    app.handle(PlatformEvent::PointerMoved { position }, host);
}

#[test]
fn pressing_the_thumb_cancels_a_pending_focus_scroll_even_when_the_scroll_view_is_not_focusable() {
    let (mut app, mut host, _) = at_row_1(); // `ScrollView` mặc định: không focus được
    tab(&mut app, &mut host); // hàng 2: xin cuộn 22 dp, chưa có khung
    let grab = pt(197.0, 12.0); // con trượt 0..24 ở độ lệch 0
    moved(&mut app, &mut host, grab);
    button(&mut app, &mut host, ButtonState::Pressed, grab);
    assert_eq!(app.runtime().capture().owner(), Some(&sv()));
    frame(&mut app, &mut host);
    assert_eq!(
        app.runtime().scroll_offset(&sv()),
        Some(0.0),
        "yêu cầu của Tab bị huỷ trước khi lấy điểm neo: không nhảy lần một"
    );
    moved(&mut app, &mut host, grab);
    assert_eq!(
        app.runtime().scroll_offset(&sv()),
        Some(0.0),
        "chuột đứng yên: không nhảy lần hai"
    );
    moved(&mut app, &mut host, pt(197.0, 22.0));
    approx(
        app.runtime().scroll_offset(&sv()).unwrap(),
        10.0 / 76.0 * 1900.0,
        0.01,
        "kéo 10 dp từ độ lệch lúc nhấn",
    );
    button(&mut app, &mut host, ButtonState::Released, pt(197.0, 22.0));
}

#[test]
fn a_thumb_press_cancels_an_earlier_scroll_into_view_and_a_later_one_wins_without_a_jump() {
    // `scroll_into_view` gọi trước lần nhấn: lần nhấn (ý định sau cùng) huỷ nó.
    let (mut app, mut host, scope) = started(App::new(50));
    app.post(scope, [Msg::Reveal(40)], &mut host);
    let grab = pt(197.0, 12.0);
    moved(&mut app, &mut host, grab);
    button(&mut app, &mut host, ButtonState::Pressed, grab);
    frame(&mut app, &mut host);
    assert_eq!(app.runtime().scroll_offset(&sv()), Some(0.0));
    button(&mut app, &mut host, ButtonState::Released, grab);
    // Gọi sau lần nhấn (lúc đang kéo): nó thắng, rồi lần kéo neo lại tại chỗ con trỏ nên nội dung không nhảy về.
    let scope = button(&mut app, &mut host, ButtonState::Pressed, grab);
    app.post(scope, [Msg::Reveal(40)], &mut host);
    frame(&mut app, &mut host);
    let revealed = 41.0 * ROW_H - VIEW_H;
    assert_eq!(app.runtime().scroll_offset(&sv()), Some(revealed));
    moved(&mut app, &mut host, grab);
    assert_eq!(
        app.runtime().scroll_offset(&sv()),
        Some(revealed),
        "chuột đứng yên: lần kéo neo lại ở độ lệch mới"
    );
    moved(&mut app, &mut host, pt(197.0, 22.0));
    approx(
        app.runtime().scroll_offset(&sv()).unwrap(),
        revealed + 10.0 / 76.0 * 1900.0,
        0.01,
        "kéo tiếp 10 dp",
    );
    button(&mut app, &mut host, ButtonState::Released, pt(197.0, 22.0));
}

// ---------------------------------------------------------------------------------------------
// Codex u7-r4 #3: cuộn theo focus đưa cả vòng focus (đã vẽ) vào trong clip
// ---------------------------------------------------------------------------------------------

/// Vòng focus đã vẽ (rect có viền màu `ring`, duyệt từ cuối vì vòng vẽ sau cùng) và clip bao nó.
fn focus_ring_in(
    list: &DisplayList,
    clip: Option<Rect>,
    ring: Color,
) -> Option<(Rect, Option<Rect>)> {
    let primitives: Vec<&Primitive> = list.iter().collect();
    primitives.into_iter().rev().find_map(|p| match p {
        Primitive::Clip(group) => match group.shape() {
            ClipShape::Rect(r) => focus_ring_in(group.content(), Some(*r), ring),
            _ => None,
        },
        Primitive::Rect(r) if r.border.is_some_and(|b| b.color == ring) => Some((r.rect, clip)),
        _ => None,
    })
}

/// Hộp vòng focus **đã vẽ** của khung vừa present nằm trọn trong clip của nó (theo pixel vật lý).
fn assert_ring_inside_clip(h: &Harness<App>, scale: f32, what: &str) {
    let ring_colour = Theme::light().colors.focus_ring;
    let list = h.presented().expect("đã present");
    let (ring, clip) = focus_ring_in(list, None, ring_colour).expect("có vòng focus");
    let clip = clip.expect("vòng focus của hàng vẽ dưới clip của ScrollView");
    let px = |v: f32| (v * scale).round();
    assert!(
        px(ring.origin.y) >= px(clip.origin.y)
            && px(ring.origin.y + ring.size.height) <= px(clip.origin.y + clip.size.height),
        "{what}, scale {scale}: vòng {ring:?} bị clip {clip:?} cắt"
    );
}

#[test]
fn a_focus_scroll_brings_the_whole_painted_focus_ring_inside_the_clip() {
    for scale in [1.0_f32, 1.25, 1.5, 2.0] {
        // Cạnh dưới: Tab tới hàng 2 (80..120 trong vùng nhìn 100).
        let mut h = Harness::builder(App::new(50), VIEWPORT)
            .scale(scale)
            .start();
        for _ in 0..3 {
            h.press("Tab");
        }
        assert_eq!(h.focused(), Some(row(2)));
        h.render();
        assert_ring_inside_clip(&h, scale, "Tab tới hàng 2 (cạnh dưới)");
        // Cạnh trên: cuộn thêm 130 dp (độ lệch 152: hàng 3 ở -32..8, thấy một phần), rồi `UiCx::focus(r3)`.
        h.send(PlatformEvent::Scroll {
            delta: ScrollDelta::Points { x: 0.0, y: -130.0 },
            position: INSIDE,
        });
        h.post([Msg::FocusRow(3)]);
        assert_eq!(h.focused(), Some(row(3)));
        h.render();
        assert_ring_inside_clip(&h, scale, "`UiCx::focus(r3)` (cạnh trên)");
    }
}

// ---------------------------------------------------------------------------------------------
// Codex u7-r4 #4: `last_error` theo lần dựng khung gần nhất, kể cả khi chỉ layout lại
// ---------------------------------------------------------------------------------------------

#[test]
fn a_successful_relayout_clears_the_error_of_a_failed_rebuild() {
    let mut h = harness(App::new(50));
    h.app_mut().duplicate = true;
    h.render();
    assert!(
        matches!(h.ui_app().last_error(), Some(UiError::Reconcile(_))),
        "dựng lại lỗi: trùng khoá"
    );
    let views = h.view_count();
    down(&mut h, 1.0); // cây tốt cuối vẫn cuộn: chỉ layout lại, không gọi `view`
    assert_eq!(offset(&h), line());
    assert_eq!(applied(&h), line(), "khung layout lại đã dựng");
    assert_eq!(h.view_count(), views, "không dựng lại `view`");
    assert_eq!(
        h.ui_app().last_error(),
        None,
        "lần dựng khung gần nhất (layout lại) thành công"
    );
    // Lần dựng lại kế tiếp vẫn lỗi (app chưa sửa `view`), rồi sửa thì hết.
    h.app_mut();
    h.render();
    assert!(h.ui_app().last_error().is_some());
    h.app_mut().duplicate = false;
    h.render();
    assert_eq!(h.ui_app().last_error(), None);
}

// ---------------------------------------------------------------------------------------------
// Bench (R0-BENCH, cây 100 / 1.000 / 10.000 widget có ScrollView)
// ---------------------------------------------------------------------------------------------

fn percentile(sorted: &[Duration], p: f64) -> Duration {
    sorted[((sorted.len() - 1) as f64 * p).round() as usize]
}

fn summarize(label: &str, mut samples: Vec<Duration>) {
    samples.sort();
    let us = |d: Duration| d.as_secs_f64() * 1e6;
    println!(
        "  {label:<34} p50 {:>9.1} µs   p95 {:>9.1} µs   p99 {:>9.1} µs",
        us(percentile(&samples, 0.50)),
        us(percentile(&samples, 0.95)),
        us(percentile(&samples, 0.99)),
    );
}

fn time<T>(runs: usize, mut f: impl FnMut() -> T) -> Vec<Duration> {
    (0..runs)
        .map(|_| {
            let start = Instant::now();
            std::hint::black_box(f());
            start.elapsed()
        })
        .collect()
}

/// `cargo test --release -p macon-ui --test scroll -- --ignored --nocapture bench`: thời gian chỉ được in, không assert.
#[test]
#[ignore = "bench: chạy tay bằng --ignored --nocapture"]
fn bench_scroll_trees() {
    println!(
        "\nR0-BENCH U7: cây có ScrollView (cột [ScrollView(n nút), nút]), khung 400 x 300, vùng nhìn 300 dp"
    );
    for widgets in [100usize, 1_000, 10_000] {
        let rows = widgets - 3; // cột, ScrollView, nút `after` + n hàng ≈ `widgets` widget
        println!("\n{widgets} widget ({rows} hàng):");
        let mut app = App::new(rows);
        app.view_h = 300.0;
        let tree = app.view();
        let theme = Theme::light();
        let mut runtime = UiRuntime::new();
        runtime.reconcile(&tree).unwrap();
        let input = LayoutInput::new(Size::new(400.0, 300.0), 1.0, &theme);
        let mut layout_at = |stored: f32| {
            runtime.state_mut(&sv()).unwrap().scroll_offset = stored;
            layout(&tree, &input, &mut FixedAdvanceMeasure::new(0.5), &runtime).unwrap()
        };
        summarize("layout, độ lệch 0 (không dời)", time(60, || layout_at(0.0)));
        summarize(
            "layout, độ lệch giữa (dời hậu duệ)",
            time(60, || layout_at(rows as f32 * ROW_H / 2.0)),
        );
        let list_tree = layout_at(rows as f32 * ROW_H / 2.0);
        let mut rt2 = UiRuntime::new();
        rt2.reconcile(&tree).unwrap();
        rt2.state_mut(&sv()).unwrap().scroll_offset = rows as f32 * ROW_H / 2.0;
        summarize(
            "paint, độ lệch giữa (cắt theo clip)",
            time(60, || {
                paint(&tree, &list_tree, &rt2, &PaintInput::new(&theme, 1.0)).unwrap()
            }),
        );
        // Một nhịp con lăn đầu-cuối: sự kiện Scroll, layout lại, chỉ mục input, vẽ.
        let mut h = Harness::new(app, VIEWPORT);
        let views = h.view_count();
        for i in 0..20 {
            h.scroll_at(INSIDE, if i % 2 == 0 { -1.0 } else { 1.0 });
        }
        let mut sign = 1.0;
        let ticks = time(200, || {
            sign = -sign; // -1 (xuống) trước, rồi xen kẽ: luôn còn cuộn được nên không chuyển tiếp cho app
            h.scroll_at(INSIDE, sign * 3.0);
        });
        assert_eq!(h.view_count(), views, "cuộn không gọi view");
        summarize("nhịp con lăn (Scroll + khung)", ticks);
        // So sánh: khung dựng lại hoàn toàn (view + reconcile + layout + vẽ).
        let full = time(30, || {
            h.app_mut().rows = rows;
            h.render().len()
        });
        summarize("khung dựng lại hoàn toàn (đối chứng)", full);
    }
}
