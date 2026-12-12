//! Closure có thể nhân bản và so sánh, để cây mô tả [`Element`](crate::components::Element) vẫn
//! `Clone + PartialEq + Debug + Send + Sync` khi widget cần mang theo một hàm (ví dụ `on_change`).

use std::fmt;
use std::sync::Arc;

/// Experimental: Closure `Fn(T) -> R` bọc trong `Arc`.
///
/// - `Clone`: nhân bản con trỏ `Arc` (không nhân bản closure).
/// - `PartialEq`: so sánh **địa chỉ** (`Arc::ptr_eq`). Hai `Callback` nhân bản từ nhau thì bằng nhau;
///   hai closure được tạo riêng bằng [`Callback::new`] luôn khác nhau, dù mã giống hệt. Vì vậy `view()`
///   dựng lại một closure mới ở mỗi khung sẽ cho cây "khác" cây cũ.
/// - `Debug`: chỉ in `Callback(..)`.
/// - `Send + Sync`: bắt buộc ở closure, nhờ đó `Element<Msg>` giữ được `Send + Sync`.
pub struct Callback<T, R>(Arc<dyn Fn(T) -> R + Send + Sync>);

impl<T, R> Callback<T, R> {
    /// Experimental: Bọc một closure.
    pub fn new(f: impl Fn(T) -> R + Send + Sync + 'static) -> Self {
        Self(Arc::new(f))
    }

    /// Experimental: Gọi closure.
    pub fn call(&self, value: T) -> R {
        (self.0)(value)
    }
}

impl<T, R> Clone for Callback<T, R> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T, R> PartialEq for Callback<T, R> {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl<T, R> fmt::Debug for Callback<T, R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Callback(..)")
    }
}
