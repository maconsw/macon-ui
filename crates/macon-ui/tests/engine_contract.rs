//! Kiểm tra hợp đồng với `macon-engine` đã ghim: nếu engine đổi API công khai mà lớp UI dựa vào,
//! test này vỡ trước. Chỉ dùng API công khai qua `macon_ui::engine`; không cần GPU, trừ các test
//! ở mục "Offscreen" (tự bỏ qua khi máy không có adapter).

use macon_ui::engine::geometry::{Color, Point, Rect, Size};

// ---------------------------------------------------------------------------------------------
// Hình học và màu
// ---------------------------------------------------------------------------------------------

#[test]
fn engine_geometry_contract() {
    let r = Rect::new(Point::new(0.0, 0.0), Size::new(10.0, 10.0));
    assert!(r.contains(Point::new(5.0, 5.0)));
    assert!(!r.contains(Point::new(15.0, 5.0)));
}

#[test]
fn engine_color_contract() {
    assert_eq!(Color::rgb(1.0, 1.0, 1.0), Color::WHITE);
    assert_eq!(Color::new(0.0, 0.0, 0.0, 1.0), Color::BLACK);
}

/// Bảo vệ: `Rect::contains` tính cạnh trên/trái, không tính cạnh dưới/phải (hit test của widget
/// dựa vào đây để hai hình kề nhau không cùng bắt một điểm).
#[test]
fn rect_contains_is_half_open() {
    let r = Rect::new(Point::new(10.0, 20.0), Size::new(30.0, 40.0));
    assert!(
        r.contains(Point::new(10.0, 20.0)),
        "góc trên-trái thuộc rect"
    );
    assert!(r.contains(Point::new(39.9, 59.9)));
    assert!(!r.contains(Point::new(40.0, 30.0)), "cạnh phải không thuộc");
    assert!(!r.contains(Point::new(20.0, 60.0)), "cạnh dưới không thuộc");
    assert!(!r.contains(Point::new(9.9, 30.0)));
    assert!(!r.contains(Point::new(20.0, 19.9)));
}

/// Bảo vệ: rect rỗng không chứa điểm nào, kể cả điểm trùng gốc.
#[test]
fn empty_rect_contains_nothing() {
    let r = Rect::new(Point::new(5.0, 5.0), Size::new(0.0, 0.0));
    assert!(!r.contains(Point::new(5.0, 5.0)));
}

/// Bảo vệ: trường công khai và `Default` (gốc toạ độ, kích thước 0) mà lớp UI dùng để dựng giá
/// trị khởi tạo.
#[test]
fn geometry_public_fields_and_defaults() {
    let p = Point::new(1.5, -2.0);
    assert_eq!((p.x, p.y), (1.5, -2.0));
    let s = Size::new(3.0, 4.0);
    assert_eq!((s.width, s.height), (3.0, 4.0));
    let r = Rect::new(p, s);
    assert_eq!(r.origin, p);
    assert_eq!(r.size, s);

    assert_eq!(Point::default(), Point::new(0.0, 0.0));
    assert_eq!(Size::default(), Size::new(0.0, 0.0));
    assert_eq!(
        Rect::default(),
        Rect::new(Point::new(0.0, 0.0), Size::new(0.0, 0.0))
    );
}

/// Bảo vệ: kiểu hình học là `Copy` (UI truyền theo giá trị, không clone).
#[test]
fn geometry_and_color_are_copy() {
    fn assert_copy<T: Copy>() {}
    assert_copy::<Point>();
    assert_copy::<Size>();
    assert_copy::<Rect>();
    assert_copy::<Color>();
}

/// Bảo vệ: `Color::rgb` luôn đục, `Color::new` giữ nguyên alpha, các kênh là trường công khai.
#[test]
fn color_channels_and_alpha() {
    let c = Color::rgb(0.1, 0.2, 0.3);
    assert_eq!((c.r, c.g, c.b, c.a), (0.1, 0.2, 0.3, 1.0));
    let t = Color::new(0.4, 0.5, 0.6, 0.25);
    assert_eq!((t.r, t.g, t.b, t.a), (0.4, 0.5, 0.6, 0.25));
    assert_eq!(Color::BLACK.a, 1.0);
    assert_eq!(Color::WHITE.a, 1.0);
    assert_ne!(Color::BLACK, Color::WHITE);
}
