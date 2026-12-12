//! Chuyển sự kiện input vào cây widget (hit-test, hover/press, focus, phím tắt).
//!
//! Khung rỗng của U-SKEL: U6 điền. Mô-đun là riêng tư của crate (`pub(crate)` theo quy tắc điểm nối): mỗi
//! widget mới thêm đúng một nhánh `match` ở đây, theo `crate::widgets`. Quy ước cho U6:
//! - hit-test dùng [`LayoutTree`](crate::layouts::LayoutTree) của khung đã vẽ (đúng cái người dùng thấy);
//! - mọi `match` trên `Key`, `NamedKey`, `PlatformEvent` đều có nhánh `_`;
//! - không dựng `Modifiers { .. }` bằng literal.
