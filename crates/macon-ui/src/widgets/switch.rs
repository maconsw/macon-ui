//! `Switch` (experimental, U-FORMS): công tắc bật/tắt có nhãn.
//!
//! App giữ trạng thái: widget hiện [`Switch::is_on`] và phát `on_toggle` khi nhấp hoặc nhấn Space (Enter không làm gì, như
//! [`checkbox`](crate::widgets::checkbox)); app đổi trạng thái trong `update`.
//!
//! ```
//! use macon_ui::components::Element;
//! use macon_ui::widgets::switch::Switch;
//!
//! #[derive(Debug, Clone, PartialEq)]
//! enum Msg {
//!     ToggleWifi,
//! }
//!
//! let wifi = true;
//! let view: Element<Msg> = Element::switch(Switch::new("Wi-Fi", wifi, Msg::ToggleWifi)).with_key("wifi");
//! ```
//!
//! Dùng `Switch` cho thứ có hiệu lực ngay, `Checkbox` cho lựa chọn được gửi cùng biểu mẫu. Nhãn một dòng, không xuống dòng. Vùng
//! bấm là cả node, kể cả phần trống bên phải nhãn khi nó bị kéo giãn.
//!
//! # Vẽ
//!
//! Rãnh bo tròn rộng `2 × controls.icon_size`, cao `controls.icon_size`, ở mép trái của vùng nội dung; núm tròn nằm bên trái khi
//! tắt, bên phải khi bật, nên hai trạng thái khác nhau về hình, không chỉ về màu. Núm nhảy ngay sang bên kia, không có hoạt hình.
//!
//! | Phần | Nền thường | Nền `Primary` | Nền `Selection` |
//! |---|---|---|---|
//! | tắt: rãnh / viền | `surface` / `outline` | không / `on_primary` | không / `on_surface` |
//! | tắt: núm | `text_secondary` | `on_primary` | `on_surface` |
//! | bật: rãnh | `primary` | `on_primary` | `primary` |
//! | bật: núm | `on_primary` | `primary` | `on_primary` |
//!
//! Núm khi tắt không dùng `outline` như viền: theme tối, đang hover, `outline` chỉ còn 2,8:1 so với rãnh.
//!
//! Hover và nhấn phủ một lớp trạng thái lên rãnh, dưới núm; vô hiệu thì mọi màu mờ đi và không có lớp đó. `Element::color` đổi màu
//! nhãn; `surface`, `border`, `radius` và `tone` không có tác dụng.

use super::checkbox::{colors, paint_label, state_layer};
use crate::components::kinds::switch::{track_slot, track_width};
use crate::components::{Element, ElementKind, SurfaceRole};
use crate::engine::display_list::RectPrimitive;
use crate::engine::geometry::{Point, Rect, Size};
use crate::painter::{NodeCtx, Painter, has_area};

pub use crate::components::kinds::switch::Switch;

impl<Msg> Element<Msg> {
    /// Experimental: Công tắc bật/tắt có nhãn (xem [`crate::widgets::switch`]).
    #[must_use]
    pub fn switch(s: Switch<Msg>) -> Self {
        Self::new(ElementKind::Switch(s))
    }
}

/// Lề giữa núm và mép rãnh, theo chiều cao của rãnh.
const INSET: f32 = 3.0 / 16.0;

/// Vẽ rãnh, lớp trạng thái, núm, rồi nhãn.
pub(crate) fn paint<Msg>(painter: &mut Painter<'_>, ctx: &NodeCtx<'_>, switch: &Switch<Msg>) {
    let content = ctx.node.content;
    if !has_area(content) {
        return;
    }
    let theme = painter.theme;
    let disabled = ctx.style.disabled;
    let (track, thumb) = shape(painter, content, switch.on);
    let radius = track.size.height / 2.0;
    let (base, mark) = colors(painter, ctx.backdrop, switch.on);
    let mut rect = RectPrimitive::new(track, painter.fade(base.fill, disabled)).rounded(radius);
    if let Some(border) = base.border {
        let width = theme.controls.outline_width;
        rect = rect.bordered(width, painter.fade(border, disabled));
    }
    painter.rect(rect);
    if let Some(layer) = state_layer(painter, ctx) {
        painter.rect(RectPrimitive::new(track, layer).rounded(radius));
    }
    let color = match (switch.on, ctx.backdrop) {
        (true, _) => mark,
        (false, SurfaceRole::Primary | SurfaceRole::Selection) => {
            painter.on_color_over(ctx.backdrop)
        }
        (false, _) => theme.colors.text_secondary,
    };
    let color = painter.fade(color, disabled);
    painter.rect(RectPrimitive::new(thumb, color).rounded(thumb.size.height / 2.0));
    paint_label(painter, ctx, &switch.label, track_slot(theme));
}

/// Rãnh ở mép trái của `content`, giữa theo chiều dọc, và núm trong nó. Tính bằng pixel vật lý, nên mọi cạnh nằm trên lưới và
/// lề của núm bằng nhau ở ba phía.
fn shape(painter: &Painter<'_>, content: Rect, on: bool) -> (Rect, Rect) {
    let (scale, theme) = (painter.scale, painter.theme);
    let side = theme.controls.icon_size;
    let dy = ((content.size.height - side) / 2.0).max(0.0);
    let left = (content.origin.x * scale).round();
    let top = ((content.origin.y + dy) * scale).round();
    let height = (side * scale).round();
    let width = (track_width(theme) * scale).round();
    let inset = (side * INSET * scale).round();
    let thumb = (height - 2.0 * inset).max(0.0);
    let x = if on {
        left + width - inset - thumb
    } else {
        left + inset
    };
    let rect = |x: f32, y: f32, w: f32, h: f32| {
        Rect::new(
            Point::new(x / scale, y / scale),
            Size::new(w / scale, h / scale),
        )
    };
    (
        rect(left, top, width, height),
        rect(x, top + inset, thumb, thumb),
    )
}
