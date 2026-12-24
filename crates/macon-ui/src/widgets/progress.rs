//! `ProgressBar` (experimental, U-FORMS): thanh tiến độ xác định.
//!
//! App giữ giá trị và đưa giá trị mới ở mỗi lần `view`; widget chỉ vẽ nó: không focus, không nhận chuột, không phát thông điệp.
//!
//! ```
//! use macon_ui::components::Element;
//! use macon_ui::widgets::progress::ProgressBar;
//!
//! let (done, total) = (3.0, 12.0);
//! let view: Element<()> = Element::progress_bar(ProgressBar::new(done / total));
//! ```
//!
//! Giá trị trong `0.0..=1.0`: ngoài khoảng thì bị kẹp, `NaN` là `0.0` ([`ProgressBar::new`]). Chỉ có dạng **xác định**, không có hoạt
//! hình; việc chưa biết tổng thì hiện bằng chữ. Rộng 160 dp và cao 8 dp khi app không đặt `Element::width` và `Element::height`.
//!
//! # Vẽ
//!
//! Rãnh bo tròn đầy vùng nội dung, rồi phần đã tô từ mép trái, rộng theo giá trị. Hai đầu mút nói thật: giá trị lớn hơn 0 thì có ít
//! nhất một chấm tròn (rộng bằng chiều cao của thanh), nhỏ hơn 1 thì còn hở ít nhất một pixel.
//!
//! | Phần | Nền thường | Nền `Primary` | Nền `Selection` |
//! |---|---|---|---|
//! | rãnh / viền | `surface` / `outline` | không / `on_primary` | không / `on_surface` |
//! | phần đã tô | `primary` | `on_primary` | `primary` |
//!
//! Vô hiệu thì mọi màu mờ đi. `surface`, `border`, `radius`, `color` và `tone` không có tác dụng.

use super::checkbox::colors;
use crate::components::{Element, ElementKind};
use crate::engine::display_list::RectPrimitive;
use crate::engine::geometry::{Rect, Size};
use crate::painter::{NodeCtx, Painter, has_area};

pub use crate::components::kinds::progress::ProgressBar;

impl<Msg> Element<Msg> {
    /// Experimental: Thanh tiến độ xác định (xem [`crate::widgets::progress`]).
    #[must_use]
    pub fn progress_bar(p: ProgressBar) -> Self {
        Self::new(ElementKind::ProgressBar(p))
    }
}

/// Vẽ rãnh rồi phần đã tô.
pub(crate) fn paint(painter: &mut Painter<'_>, ctx: &NodeCtx<'_>, progress: ProgressBar) {
    let track = ctx.node.content;
    if !has_area(track) {
        return;
    }
    let disabled = ctx.style.disabled;
    let radius = track.size.height.min(track.size.width) / 2.0;
    let (base, _) = colors(painter, ctx.backdrop, false);
    let mut rect = RectPrimitive::new(track, painter.fade(base.fill, disabled)).rounded(radius);
    if let Some(border) = base.border {
        let width = painter.theme.controls.outline_width;
        rect = rect.bordered(width, painter.fade(border, disabled));
    }
    painter.rect(rect);
    let width = filled(track.size, progress.value, painter.scale);
    if width > 0.0 {
        let fill = Rect::new(track.origin, Size::new(width, track.size.height));
        let (accent, _) = colors(painter, ctx.backdrop, true);
        let color = painter.fade(accent.fill, disabled);
        painter.rect(RectPrimitive::new(fill, color).rounded(radius));
    }
}

/// Bề rộng (dp) của phần đã tô trong rãnh cỡ `track`, chẵn pixel vật lý.
fn filled(track: Size, value: f32, scale: f32) -> f32 {
    if value <= 0.0 {
        return 0.0;
    }
    if value >= 1.0 {
        return track.width;
    }
    let full = (track.width * scale).round();
    let dot = (track.height * scale).round();
    let most = (full - 1.0).max(0.0);
    (full * value).round().max(dot).min(most) / scale
}
