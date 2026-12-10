//! Kiểm tra hợp đồng tối thiểu với `macon-engine` đã ghim: nếu engine đổi API, test này vỡ trước.
//! Chỉ dùng API công khai ổn định hiện có: `Point`, `Size`, `Rect`, `Color`.

use macon_ui::engine::geometry::{Color, Point, Rect, Size};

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
