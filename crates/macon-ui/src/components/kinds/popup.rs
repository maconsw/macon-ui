//! [`Anchor`]: neo của `Popup`, dữ liệu của `ElementKind::Popup`. Đường dẫn công khai là `widgets::popup`.

use crate::engine::geometry::Point;
use crate::id::Key;

/// Experimental: Chỗ mà nội dung của một [`Popup`](crate::widgets::popup::Popup) bám vào.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Anchor {
    /// Widget có khoá này đứng **trước** popup trong cây; nhiều widget cùng khoá thì lấy widget đứng sau cùng (tầng vẽ trên
    /// cùng). Khoá nên là duy nhất trong cả cây.
    Widget(Key),
    /// Một điểm của cửa sổ (dp), ví dụ chỗ con trỏ.
    Point(Point),
}
