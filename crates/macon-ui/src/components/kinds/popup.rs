//! [`Anchor`]: neo của `Popup`, dữ liệu của `ElementKind::Popup`. Đường dẫn công khai là `widgets::popup`.

use crate::engine::geometry::Point;
use crate::id::Key;

/// Experimental: The place the content of a [`Popup`](crate::widgets::popup::Popup) is anchored to.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Anchor {
    /// The widget with this key that comes **before** the popup in the tree; if several widgets share the key, the
    /// last one (topmost paint layer) is used. The key should be unique in the whole tree.
    Widget(Key),
    /// A point of the window (dp), for example the pointer position.
    Point(Point),
}
