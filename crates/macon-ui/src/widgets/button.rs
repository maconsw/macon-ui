//! Paints `Button`: background by tone, hover/pressed state layer, centred text.
//!
//! | `Tone` | background | text | state layer |
//! |---|---|---|---|
//! | `Secondary` | `surface_variant` | `on_surface` | `on_surface` |
//! | `Primary` | `primary` | `on_primary` | `on_surface` |
//! | `Danger` | `error` | `on_error` | `on_surface` |
//! | `Ghost` | none | `primary` (or the background's "on" color if the background is `Primary`/`Selection`) | like text |
//!
//! The state layer of a button with a background uses `on_surface` rather than `on_primary`/`on_error`: `on_surface`
//! opposes the button's text in both themes (dark over the light theme's primary with white text, light over the dark
//! theme's primary with dark text), so overlaying it only raises the text contrast instead of lowering it (an
//! `on_primary` layer takes the light theme's white text on blue down to 3.8:1 when pressed).
//!
//! The border follows `StyleProps::border`; when `None`, a `Secondary` button has an `Outline` border and the other
//! tones have none (a secondary button needs an `outline` border ≥ 3:1 to make its boundary recognizable, WCAG
//! 1.4.11). [`Element::elevation`](crate::components::Element::elevation) adds shadows under the button, and its border
//! when there is none (the `Outline` border of a `Secondary` button stays); the background stays that of the tone. Disabled (`disabled`): every color is multiplied by the alpha `state_layers.disabled` (WCAG 1.4.3
//! exempts disabled controls from contrast) and there is no state layer.

use crate::components::{BorderRole, Elevation, SurfaceRole, Tone};
use crate::engine::display_list::{RectPrimitive, TextPrimitive};
use crate::engine::geometry::{Color, Point};
use crate::painter::{NodeCtx, Painter, corner_radius, has_area, non_negative, scale_alpha};

/// Vẽ nút với chữ `label`.
pub(crate) fn paint(painter: &mut Painter<'_>, ctx: &NodeCtx<'_>, label: &str) {
    let theme = painter.theme;
    let colors = &theme.colors;
    let disabled = ctx.style.disabled;
    let (fill, foreground, layer) = match ctx.style.tone {
        Tone::Secondary => (
            Some(colors.surface_variant),
            colors.on_surface,
            colors.on_surface,
        ),
        Tone::Primary => (Some(colors.primary), colors.on_primary, colors.on_surface),
        Tone::Danger => (Some(colors.error), colors.on_error, colors.on_surface),
        Tone::Ghost => {
            let ghost = match ctx.backdrop {
                SurfaceRole::Primary => colors.on_primary,
                SurfaceRole::Selection => colors.on_surface,
                SurfaceRole::None
                | SurfaceRole::Background
                | SurfaceRole::Surface
                | SurfaceRole::SurfaceVariant => colors.primary,
            };
            (None, ghost, ghost)
        }
    };
    let foreground = ctx.style.color.map_or(foreground, |role| colors.role(role));
    let rect = ctx.node.rect;
    let radius = corner_radius(ctx.style, theme.radius.small);

    let default_border = match ctx.style.tone {
        Tone::Secondary => BorderRole::Outline,
        Tone::Primary | Tone::Danger | Tone::Ghost => BorderRole::None,
    };
    let border = painter.border_of(painter.border_role(ctx.style, default_border));
    let raised = ctx.style.elevation != Elevation::None;
    if fill.is_some() || border.is_some() || raised {
        let fill = painter.fade(fill.unwrap_or(Color::new(0.0, 0.0, 0.0, 0.0)), disabled);
        let mut base = RectPrimitive::new(rect, fill).rounded(radius);
        if let Some((width, color)) = border {
            base = base.bordered(width, painter.fade(color, disabled));
        }
        painter.frame(ctx, base);
    }

    if !disabled {
        let alpha = if ctx.pressed {
            colors.state_layers.pressed
        } else if ctx.hovered {
            colors.state_layers.hover
        } else {
            0.0
        };
        if alpha > 0.0 {
            painter.rect(RectPrimitive::new(rect, scale_alpha(layer, alpha)).rounded(radius));
        }
    }

    // Chữ căn giữa vùng nội dung theo hộp chữ = `measured` trừ padding; hộp chữ rộng hơn vùng nội dung thì
    // bắt đầu ở mép trái/trên và tràn ra phải/dưới.
    let text_width = (ctx.node.measured.width
        - non_negative(ctx.padding.left)
        - non_negative(ctx.padding.right))
    .max(0.0);
    let text_height = (ctx.node.measured.height
        - non_negative(ctx.padding.top)
        - non_negative(ctx.padding.bottom))
    .max(0.0);
    let content = ctx.node.content;
    if label.is_empty() || !has_area(content) || !(text_width > 0.0 && text_height > 0.0) {
        return;
    }
    let dx = ((content.size.width - text_width) / 2.0).max(0.0);
    let dy = ((content.size.height - text_height) / 2.0).max(0.0);
    let origin = Point::new(
        painter.snap(content.origin.x + dx),
        painter.snap(content.origin.y + dy),
    );
    let style = ctx.style.text_style(&theme.typography);
    painter.text(TextPrimitive::new(
        origin,
        label,
        painter.fade(foreground, disabled),
        style,
    ));
}
