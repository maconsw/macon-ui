//! [`ProgressBar`]: mô tả của thanh tiến độ, dữ liệu của `ElementKind::ProgressBar`. Đường dẫn công khai là
//! `macon_ui::widgets::progress::..`; phần vẽ và hợp đồng với app ở đó.

/// Natural width (dp), when the app does not set one.
pub(crate) const NATURAL_WIDTH: f32 = 160.0;

/// Natural height (dp).
pub(crate) const HEIGHT: f32 = 8.0;

/// Experimental: A determinate progress bar; pass it to
/// [`Element::progress_bar`](crate::components::Element::progress_bar).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProgressBar {
    pub(crate) value: f32,
}

impl ProgressBar {
    /// Experimental: A bar with the `value` fraction done, `0.0..=1.0`. Values outside the range (including infinity)
    /// are clamped into it; `NaN` (for example `0.0 / 0.0` when the total is not yet known) is `0.0`.
    #[must_use]
    pub fn new(value: f32) -> Self {
        let value = if value.is_nan() { 0.0 } else { value };
        Self {
            value: value.clamp(0.0, 1.0),
        }
    }

    /// Experimental: The fraction done, always within `0.0..=1.0`.
    #[must_use]
    pub fn value(&self) -> f32 {
        self.value
    }
}
