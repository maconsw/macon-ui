//! Paints the background and border of containers (`Panel`, `Row`, `Column`, `Stack`, `ScrollView`) and of a `Label`
//! with a background.
//!
//! A panel from `Element::panel` comes with a `surface` background; other containers are transparent until given
//! `.surface(..)` or `.border(..)`.
//!
//! [`Element::elevation`](crate::components::Element::elevation) adds shadows and can change the background and border.
//!
//! Disabled (`disabled`): background, border and shadows have alpha multiplied by `state_layers.disabled` like text (see
//! `Painter::fade`); the background role returned to children is still the original role so children's text color does
//! not change with it.

use crate::components::{BorderRole, SurfaceRole};
use crate::engine::display_list::RectPrimitive;
use crate::engine::geometry::Color;
use crate::painter::{NodeCtx, Painter, corner_radius};

/// Vẽ rect nền/viền của `ctx`, bo góc `style.radius` hoặc `default_radius`. Không vẽ gì khi cả nền lẫn viền
/// đều không có. Trả về vai trò nền đã vẽ (để làm nền gần nhất cho các con), `None` nếu không có nền.
pub(crate) fn paint_surface(
    painter: &mut Painter<'_>,
    ctx: &NodeCtx<'_>,
    default_radius: f32,
) -> Option<SurfaceRole> {
    let disabled = ctx.style.disabled;
    let surface = painter.surface_of(ctx.style);
    let fill = painter
        .surface_color(surface)
        .map(|c| painter.fade(c, disabled));
    let border = painter
        .border_of(painter.border_role(ctx.style, BorderRole::None))
        .map(|(width, color)| (width, painter.fade(color, disabled)));
    let level = painter.theme.elevation.level(ctx.style.elevation);
    let shadows = level.shadow.is_some() || level.inner_shadow.is_some();
    if fill.is_none() && border.is_none() && !shadows {
        return None;
    }
    let radius = corner_radius(ctx.style, default_radius);
    let mut rect = RectPrimitive::new(
        ctx.node.rect,
        fill.unwrap_or(Color::new(0.0, 0.0, 0.0, 0.0)),
    )
    .rounded(radius);
    if let Some((width, color)) = border {
        rect = rect.bordered(width, color);
    }
    painter.frame(ctx, rect);
    fill.map(|_| surface)
}
