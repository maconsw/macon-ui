//! [`Slider`]: mô tả của thanh trượt, dữ liệu của `ElementKind::Slider`. Đường dẫn công khai là `macon_ui::widgets::slider::..`; phần vẽ
//! và hợp đồng với app ở đó. Mọi phép tính trên khoảng và bước ở đây ([`Slider::at`], [`Slider::after`]).

use crate::callback::Callback;
use crate::engine::input::{Key, NamedKey};

/// Bề rộng tự nhiên (dp) của vùng nội dung, khi app không đặt.
pub(crate) const NATURAL_WIDTH: f32 = 160.0;

/// Sai số nhỏ nhất (tính bằng bước) khi hỏi một giá trị có nằm trên nấc không: `0.3 / 0.1` là `2.9999999999999996`. Xem [`Slider::near`].
const NEAR: f64 = 1e-6;

/// Experimental: A slider that picks a number; pass it to [`Element::slider`](crate::components::Element::slider).
#[derive(Debug, Clone, PartialEq)]
pub struct Slider<Msg> {
    /// Đúng số app đưa; [`Slider::value`] mới là số đã kẹp (khoảng có thể đặt sau).
    pub(crate) value: f64,
    pub(crate) min: f64,
    pub(crate) max: f64,
    /// Hữu hạn và lớn hơn 0; `None`: liên tục. Bước thật sự dùng là [`Slider::grid`] (khoảng có thể đặt sau).
    pub(crate) step: Option<f64>,
    pub(crate) on_change: Callback<f64, Msg>,
}

impl<Msg> Slider<Msg> {
    /// Experimental: A slider currently at `value`, range `0.0..=1.0`, with no step. `on_change` receives the new value
    /// each time the user changes it, including **while dragging** (see [`crate::widgets::slider`]).
    #[must_use]
    pub fn new(value: f64, on_change: impl Fn(f64) -> Msg + Send + Sync + 'static) -> Self {
        Self {
            value,
            min: 0.0,
            max: 1.0,
            step: None,
            on_change: Callback::new(on_change),
        }
    }

    /// Experimental: The range `min..=max`; if `min > max` they are swapped. If a bound or the length is not finite,
    /// the call has no effect.
    #[must_use]
    pub fn range(mut self, min: f64, max: f64) -> Self {
        if min.is_finite() && max.is_finite() && (max - min).is_finite() {
            (self.min, self.max) = (min.min(max), min.max(max));
        }
        self
    }

    /// Experimental: The step, counted from `min`: the user can only pick `min`, `min + step`, … and `max` (always
    /// pickable, even when the range is not evenly divisible). Not finite, `<= 0`, or so small that `f64` cannot tell
    /// two notches apart within the range means no step. The value the app passes in is **not** rounded to the step.
    #[must_use]
    pub fn step(mut self, step: f64) -> Self {
        self.step = (step.is_finite() && step > 0.0).then_some(step);
        self
    }

    /// Experimental: The value being shown: the number the app passed, clamped to the range; `NaN` is `min`.
    #[must_use]
    pub fn value(&self) -> f64 {
        if self.value.is_nan() {
            self.min
        } else {
            self.value.clamp(self.min, self.max)
        }
    }

    /// Experimental: Lower bound.
    #[must_use]
    pub fn min(&self) -> f64 {
        self.min
    }

    /// Experimental: Upper bound.
    #[must_use]
    pub fn max(&self) -> f64 {
        self.max
    }

    /// Phần của khoảng mà `value` (trong khoảng) đã đi được, `0.0..=1.0`; khoảng rỗng là 0.
    pub(crate) fn fraction(&self, value: f64) -> f32 {
        let length = self.max - self.min;
        if length > 0.0 {
            ((value - self.min) / length) as f32
        } else {
            0.0
        }
    }

    /// Sai số (tính bằng bước) khi hỏi một giá trị có nằm trên nấc không. Nấc là `f64` nên bị làm tròn theo độ lớn của chính nó, không theo
    /// bước: ở 1.7e9 nó lệch tới 1.2e-7, với bước 0.001 là 1.2e-4 bước. Bốn epsilon phủ lần làm tròn đó và các phép tính quanh nó.
    fn near(&self, step: f64) -> f64 {
        NEAR + 4.0 * f64::EPSILON * self.min.abs().max(self.max.abs()) / step
    }

    /// Bước, nếu các nấc phân biệt được: sai số tới nửa bước (kể cả vô cực, khi số nấc tràn `f64`) thì coi như không có bước.
    fn grid(&self) -> Option<f64> {
        self.step.filter(|&step| self.near(step) < 0.5)
    }

    /// Giá trị chọn được gần nhất với phần `fraction` của khoảng (bị kẹp vào `0.0..=1.0`).
    pub(crate) fn at(&self, fraction: f64) -> f64 {
        let raw = self.min + (self.max - self.min) * fraction.clamp(0.0, 1.0);
        let raw = raw.clamp(self.min, self.max);
        let Some(step) = self.grid() else {
            return raw;
        };
        let last = ((self.max - self.min) / step + self.near(step)).floor();
        let notch = self.notch(((raw - self.min) / step).round().min(last), step);
        // `max` ngoài lưới cũng là một nấc.
        if self.max - raw < (raw - notch).abs() {
            self.max
        } else {
            notch
        }
    }

    /// Nấc thứ `n`, kẹp vào khoảng. Sát `max` thì là đúng `max`, để mười bước 0,1 tới 1,0 chứ không phải 0,999….
    fn notch(&self, n: f64, step: f64) -> f64 {
        let value = self.min + n.max(0.0) * step;
        if value >= self.max - self.near(step) * step {
            self.max
        } else {
            value
        }
    }

    /// Giá trị mà `key` đưa tới từ `value`; `None` nếu thanh trượt không dùng phím đó.
    pub(crate) fn after(&self, value: f64, key: &Key) -> Option<f64> {
        let Key::Named(key) = key else {
            return None;
        };
        match key {
            NamedKey::ArrowRight | NamedKey::ArrowUp => Some(self.moved(value, 0.01, true)),
            NamedKey::ArrowLeft | NamedKey::ArrowDown => Some(self.moved(value, 0.01, false)),
            NamedKey::PageUp => Some(self.moved(value, 0.1, true)),
            NamedKey::PageDown => Some(self.moved(value, 0.1, false)),
            NamedKey::Home => Some(self.min),
            NamedKey::End => Some(self.max),
            _ => None,
        }
    }

    /// Từ `value` đi `part` của khoảng. Có bước thì mũi tên (`part` 0,01) là đúng một nấc, trang là số nấc gần nhất với `part`,
    /// ít nhất một; giá trị đang lệch bước thì nấc đầu tiên là nấc kề nó theo hướng đi.
    fn moved(&self, value: f64, part: f64, up: bool) -> f64 {
        let length = self.max - self.min;
        let Some(step) = self.grid() else {
            let by = if up { length * part } else { -length * part };
            return (value + by).clamp(self.min, self.max);
        };
        let count = if part < 0.1 {
            1.0
        } else {
            (length * part / step).round().max(1.0)
        };
        let at = (value - self.min) / step;
        if up {
            self.notch((at + self.near(step)).floor() + count, step)
        } else {
            self.notch((at - self.near(step)).ceil() - count, step)
        }
    }
}
