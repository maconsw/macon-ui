//! `Switch` (experimental, U-FORMS): an on/off switch with a label.
//!
//! The app keeps the state: the widget shows [`Switch::is_on`] and emits `on_toggle` on click or Space (Enter does
//! nothing, as with [`checkbox`](crate::widgets::checkbox)); the app changes the state in `update`.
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
//! Use `Switch` for things that take effect immediately, `Checkbox` for choices submitted with a form. The label is
//! one line, no wrapping. The hit area is the whole node, including the empty space right of the label when it is
//! stretched.
//!
//! # Painting
//!
//! A rounded track `2 × controls.icon_size` wide, `controls.icon_size` tall, at the left edge of the content area; a
//! round knob sits on the left when off, on the right when on, so the two states differ in shape, not only in color.
//! The knob jumps straight to the other side, with no animation.
//!
//! | Part | Normal background | `Primary` background | `Selection` background |
//! |---|---|---|---|
//! | off: track / border | `surface` / `outline` | none / `on_primary` | none / `on_surface` |
//! | off: knob | `text_secondary` | `on_primary` | `on_surface` |
//! | on: track | `primary` | `on_primary` | `primary` |
//! | on: knob | `on_primary` | `primary` | `on_primary` |
//!
//! The off knob does not use `outline` like the border: in the dark theme, while hovered, `outline` is only 2.8:1
//! against the track.
//!
//! Hover and press overlay a state layer on the track, under the knob; when disabled all colors are dimmed and that
//! layer is absent. `Element::color` changes the label color; `surface`, `border`, `radius` and `tone` have no effect.

use super::checkbox::{colors, paint_label, state_layer};
use crate::components::kinds::switch::{track_slot, track_width};
use crate::components::{Element, ElementKind, SurfaceRole};
use crate::engine::display_list::RectPrimitive;
use crate::engine::geometry::{Point, Rect, Size};
use crate::painter::{NodeCtx, Painter, has_area};

pub use crate::components::kinds::switch::Switch;

impl<Msg> Element<Msg> {
    /// Experimental: An on/off switch with a label (see [`crate::widgets::switch`]).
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
