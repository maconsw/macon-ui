//! Bố cục của đường dựng lại hiện tại (`UiApp::rebuild` "kiểm trước rồi áp", U-R1) so với **kết quả tính tay**, không so
//! với một đường dựng khác. Oracle "đường cũ" trong `src/retained_model.rs` dùng chung `reconcile`, `build_frame` và
//! `layout_resolved` với đường mới nên không bắt được lỗi chung của các phần đó; các ca ở đây thì có.
//!
//! Test tích hợp chỉ thấy API công khai, nên `UiApp` ở đây luôn chạy đường mới (oracle chỉ có khi `cfg(test)` của crate).
//! Cây chỉ gồm vùng chứa và lá rỗng có cỡ `Fixed`/`Fill` (không chữ, không nút: không phụ thuộc đo chữ hay sàn chiều
//! cao), tỉ lệ 1.0 và mọi số nguyên, nên snap vào pixel không làm đổi số nào. Mỗi rect kỳ vọng có phép tính ngay bên cạnh.

use macon_ui::app::UiApp;
use macon_ui::components::Element;
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::input::ScrollDelta;
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::{Key, WidgetId};
use macon_ui::layouts::{Align, Insets, Justify, LayoutNode, Length};
use macon_ui::runtime::Ui;
use macon_ui::testing::FakeHost;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Msg {}

/// App có cây cố định.
struct Fixed(fn() -> Element<Msg>);

impl Ui for Fixed {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match msg {}
    }

    fn view(&self) -> Element<Msg> {
        (self.0)()
    }
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::new(Point::new(x, y), Size::new(w, h))
}

/// Lá rỗng (`Stack` không con) có cỡ cố định.
fn leaf(key: &str, w: f32, h: f32) -> Element<Msg> {
    Element::stack(Vec::new())
        .width(Length::Fixed(w))
        .height(Length::Fixed(h))
        .with_key(key)
}

/// Id của con có khoá `key` của gốc.
fn child(key: &str) -> WidgetId {
    WidgetId::root().keyed_child(Key::new(key))
}

/// Khung đầu ở `width × height`, tỉ lệ 1.0: đúng một lần dựng lại thành công.
fn first_frame(view: fn() -> Element<Msg>, width: f32, height: f32) -> (UiApp<Fixed>, FakeHost) {
    let mut app = UiApp::new(Fixed(view));
    let mut host = FakeHost::new();
    app.handle(
        PlatformEvent::Resized {
            size: Size::new(width, height),
            scale_factor: 1.0,
        },
        &mut host,
    );
    app.handle(PlatformEvent::RedrawRequested, &mut host);
    assert!(app.last_error().is_none(), "{:?}", app.last_error());
    assert_eq!(app.frame_stats().rebuilds, 1, "khung đầu dựng lại một lần");
    (app, host)
}

fn node<'a>(app: &'a UiApp<Fixed>, id: &WidgetId) -> &'a LayoutNode {
    app.layout()
        .get(id)
        .unwrap_or_else(|| panic!("không có nút {id}"))
}

#[test]
fn column_with_padding_and_gap_places_children_by_hand() {
    // Cột 200 × 100, padding 10 bốn cạnh, gap 5, căn đầu.
    fn view() -> Element<Msg> {
        Element::column(vec![leaf("a", 50.0, 20.0), leaf("b", 30.0, 10.0)])
            .padding(Insets::all(10.0))
            .gap(5.0)
    }
    let (app, _host) = first_frame(view, 200.0, 100.0);
    let root = node(&app, &WidgetId::root());
    assert_eq!(root.rect, rect(0.0, 0.0, 200.0, 100.0), "gốc = viewport");
    // Nội dung: (10, 10), cỡ (200 - 20) × (100 - 20).
    assert_eq!(root.content, rect(10.0, 10.0, 180.0, 80.0));
    // a ở góc nội dung.
    assert_eq!(node(&app, &child("a")).rect, rect(10.0, 10.0, 50.0, 20.0));
    // b: y = 10 + 20 (a) + 5 (gap) = 35.
    assert_eq!(node(&app, &child("b")).rect, rect(10.0, 35.0, 30.0, 10.0));
    assert_eq!(app.layout().len(), 3);
}

#[test]
fn row_with_padding_gap_fill_and_center_align_by_hand() {
    // Hàng 300 × 50, padding ngang 8, gap 10, căn giữa trục phụ: [Fixed 100 × 20, Fill, Fixed 40 × 20].
    fn view() -> Element<Msg> {
        Element::row(vec![
            leaf("a", 100.0, 20.0),
            Element::stack(Vec::new()).fill().with_key("f"),
            leaf("c", 40.0, 20.0),
        ])
        .padding(Insets::symmetric(8.0, 0.0))
        .gap(10.0)
        .align(Align::Center)
    }
    let (app, _host) = first_frame(view, 300.0, 50.0);
    assert_eq!(
        node(&app, &WidgetId::root()).content,
        rect(8.0, 0.0, 284.0, 50.0),
        "nội dung: x 8, rộng 300 - 16"
    );
    // a: x = 8; căn giữa dọc: y = (50 - 20) / 2 = 15.
    assert_eq!(node(&app, &child("a")).rect, rect(8.0, 15.0, 100.0, 20.0));
    // Fill: rộng = 284 - 100 - 40 - 2 × 10 = 124, x = 8 + 100 + 10 = 118; trục phụ Fill đầy nội dung: y 0, cao 50.
    assert_eq!(node(&app, &child("f")).rect, rect(118.0, 0.0, 124.0, 50.0));
    // c: x = 118 + 124 + 10 = 252 (= 292 - 40, sát mép phải nội dung); y = 15.
    assert_eq!(node(&app, &child("c")).rect, rect(252.0, 15.0, 40.0, 20.0));
}

#[test]
fn column_splits_remaining_height_by_fill_weight_by_hand() {
    // Cột 120 × 400: đầu Fixed cao 40, rồi hai con Fill trọng số 1 và 3; mọi con rộng Fill.
    fn view() -> Element<Msg> {
        let filled = |key: &str, weight: f32| {
            Element::stack(Vec::new())
                .width(Length::Fill(1.0))
                .height(Length::Fill(weight))
                .with_key(key)
        };
        Element::column(vec![
            Element::stack(Vec::new())
                .width(Length::Fill(1.0))
                .height(Length::Fixed(40.0))
                .with_key("head"),
            filled("one", 1.0),
            filled("three", 3.0),
        ])
    }
    let (app, _host) = first_frame(view, 120.0, 400.0);
    assert_eq!(node(&app, &child("head")).rect, rect(0.0, 0.0, 120.0, 40.0));
    // Còn 400 - 40 = 360 chia 1 : 3 → 90 và 270.
    assert_eq!(node(&app, &child("one")).rect, rect(0.0, 40.0, 120.0, 90.0));
    assert_eq!(
        node(&app, &child("three")).rect,
        rect(0.0, 130.0, 120.0, 270.0),
        "y = 40 + 90"
    );
}

#[test]
fn stack_aligns_children_on_both_axes_by_hand() {
    // Stack 200 × 100, padding 10: `align` căn ngang, `justify` căn dọc; con Fixed 40 × 20 và con Fill.
    fn view() -> Element<Msg> {
        Element::stack(vec![
            leaf("a", 40.0, 20.0),
            Element::stack(Vec::new()).fill().with_key("f"),
        ])
        .padding(Insets::all(10.0))
        .align(Align::End)
        .justify(Justify::Center)
    }
    let (app, _host) = first_frame(view, 200.0, 100.0);
    // Nội dung (10, 10, 180, 80). a: x = 10 + 180 - 40 = 150; y = 10 + (80 - 20) / 2 = 40.
    assert_eq!(node(&app, &child("a")).rect, rect(150.0, 40.0, 40.0, 20.0));
    // Fill đầy nội dung trên cả hai trục.
    assert_eq!(node(&app, &child("f")).rect, rect(10.0, 10.0, 180.0, 80.0));
}

#[test]
fn scroll_view_offsets_and_clips_children_by_hand() {
    // Viewport 200 × 300; cột gốc chứa một ScrollView rộng Fill, cao Fixed 100, có 5 lá 50 × 40.
    fn view() -> Element<Msg> {
        let items = (0..5).map(|i| leaf(&format!("i{i}"), 50.0, 40.0)).collect();
        Element::column(vec![
            Element::scroll_view(items)
                .width(Length::Fill(1.0))
                .height(Length::Fixed(100.0))
                .with_key("sv"),
        ])
    }
    let item = |i: usize| child("sv").keyed_child(Key::new(format!("i{i}")));
    let (mut app, mut host) = first_frame(view, 200.0, 300.0);

    let sv = node(&app, &child("sv"));
    assert_eq!(sv.rect, rect(0.0, 0.0, 200.0, 100.0));
    assert_eq!(sv.clip, Some(sv.rect), "ScrollView cắt theo rect của nó");
    // Nội dung chưa cuộn: bao hộp của 5 lá = 50 × (5 × 40).
    assert_eq!(sv.content_size, Size::new(50.0, 200.0));
    let scroll = sv.scroll.expect("ScrollView có ScrollInfo");
    // max = 200 - 100.
    assert_eq!((scroll.offset, scroll.max_offset), (0.0, 100.0));
    // Dải: sát mép phải, rộng `controls.scrollbar_width` = 6 của theme mặc định, cao bằng rect.
    assert_eq!(scroll.track, rect(194.0, 0.0, 6.0, 100.0));
    // Con trượt: dài 100 × 100 / (100 + 100) = 50 (≥ min_target 24), ở đỉnh.
    assert_eq!(scroll.thumb, Some(rect(194.0, 0.0, 6.0, 50.0)));
    for i in 0..5 {
        let n = node(&app, &item(i));
        assert_eq!(n.rect, rect(0.0, 40.0 * i as f32, 50.0, 40.0), "lá {i}");
        assert_eq!(
            n.clip,
            Some(rect(0.0, 0.0, 200.0, 100.0)),
            "lá {i}: clip của ScrollView"
        );
    }

    // Con lăn 30 dp xuống (y âm = xem xuống cuối), trên ScrollView ngoài lá và ngoài dải: độ lệch 30.
    app.handle(
        PlatformEvent::Scroll {
            delta: ScrollDelta::Points { x: 0.0, y: -30.0 },
            position: Point::new(150.0, 50.0),
        },
        &mut host,
    );
    app.handle(PlatformEvent::RedrawRequested, &mut host);
    assert!(app.last_error().is_none(), "{:?}", app.last_error());
    let sv = node(&app, &child("sv"));
    assert_eq!(
        sv.rect,
        rect(0.0, 0.0, 200.0, 100.0),
        "ScrollView không tự dời"
    );
    assert_eq!(
        sv.content_size,
        Size::new(50.0, 200.0),
        "bao hộp chưa cuộn không đổi"
    );
    let scroll = sv.scroll.expect("ScrollView có ScrollInfo");
    assert_eq!((scroll.offset, scroll.max_offset), (30.0, 100.0));
    // Hành trình 100 - 50 = 50; đỉnh con trượt = round(50 × 30 / 100) = 15.
    assert_eq!(scroll.thumb, Some(rect(194.0, 15.0, 6.0, 50.0)));
    for i in 0..5 {
        // Mọi lá dời lên 30.
        let n = node(&app, &item(i));
        assert_eq!(
            n.rect,
            rect(0.0, 40.0 * i as f32 - 30.0, 50.0, 40.0),
            "lá {i} sau cuộn"
        );
        assert_eq!(
            n.clip,
            Some(rect(0.0, 0.0, 200.0, 100.0)),
            "lá {i}: clip không cuộn"
        );
    }
}
