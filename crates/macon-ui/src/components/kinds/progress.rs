//! [`ProgressBar`]: mô tả của thanh tiến độ, dữ liệu của `ElementKind::ProgressBar`. Đường dẫn công khai là
//! `macon_ui::widgets::progress::..`; phần vẽ và hợp đồng với app ở đó.

/// Bề rộng tự nhiên (dp), khi app không đặt.
pub(crate) const NATURAL_WIDTH: f32 = 160.0;

/// Chiều cao tự nhiên (dp).
pub(crate) const HEIGHT: f32 = 8.0;

/// Experimental: Thanh tiến độ xác định; đưa vào [`Element::progress_bar`](crate::components::Element::progress_bar).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProgressBar {
    pub(crate) value: f32,
}

impl ProgressBar {
    /// Experimental: Thanh đã xong `value` phần, `0.0..=1.0`. Giá trị ngoài khoảng (kể cả vô cực) bị kẹp vào khoảng; `NaN` (ví
    /// dụ `0.0 / 0.0` khi chưa biết tổng) là `0.0`.
    #[must_use]
    pub fn new(value: f32) -> Self {
        let value = if value.is_nan() { 0.0 } else { value };
        Self {
            value: value.clamp(0.0, 1.0),
        }
    }

    /// Experimental: Phần đã xong, luôn trong `0.0..=1.0`.
    #[must_use]
    pub fn value(&self) -> f32 {
        self.value
    }
}
