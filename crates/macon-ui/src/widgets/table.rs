//! Bảng nhiều cột (U-TABLE). Hiện mới có hàng nhiều ô ([`TableRow`]): dùng làm `VirtualRow::Cells` trong
//! [`VirtualList`](crate::widgets::virtual_list::VirtualList). Hàng được dựng, vẽ và nhận input như mọi hàng của danh sách
//! ([`crate::widgets::list`]); tiêu đề cột và `Element::table` chưa có.

pub use crate::components::kinds::table::{TableCell, TableRow};
