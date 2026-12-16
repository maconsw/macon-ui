//! Vẽ nền và viền của vùng chứa (`Panel`, `Row`, `Column`, `Stack`, `ScrollView`) và của `Label` có nền.
//!
//! Panel do `Element::panel` đặt sẵn nền `surface`; các vùng chứa khác trong suốt cho tới khi có
//! `.surface(..)` hoặc `.border(..)`.
//!
//! Vô hiệu (`disabled`): nền và viền nhân alpha `state_layers.disabled` như chữ (xem `Painter::fade`); vai trò
//! nền trả về cho các con vẫn là vai trò gốc nên màu chữ của con không đổi theo.

use crate::components::SurfaceRole;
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
    let fill = painter
        .surface_color(ctx.style.surface)
        .map(|c| painter.fade(c, disabled));
    let border = painter
        .border_of(ctx.style.border)
        .map(|(width, color)| (width, painter.fade(color, disabled)));
    if fill.is_none() && border.is_none() {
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
    painter.rect(rect);
    fill.map(|_| ctx.style.surface)
}
