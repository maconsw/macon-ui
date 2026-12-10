//! Kiểm tra hợp đồng tối thiểu với `macon-engine` đã ghim: nếu engine đổi API, test này vỡ trước.

use macon_ui::engine::geometry::{Point, Rect, Size, dp_to_physical};

#[test]
fn engine_geometry_contract() {
    let r = Rect::new(Point::new(0.0, 0.0), Size::new(10.0, 10.0));
    assert!(r.contains(Point::new(5.0, 5.0)));
    assert_eq!(dp_to_physical(10.0, 2.0), 20.0);
}
