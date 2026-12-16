//! Vẽ `Button`: nền theo sắc thái, lớp trạng thái hover/pressed, chữ căn giữa.
//!
//! | `Tone` | nền | chữ | lớp trạng thái |
//! |---|---|---|---|
//! | `Secondary` | `surface_variant` | `on_surface` | `on_surface` |
//! | `Primary` | `primary` | `on_primary` | `on_surface` |
//! | `Danger` | `error` | `on_error` | `on_surface` |
//! | `Ghost` | không | `primary` (hoặc màu "trên" nền nếu nền là `Primary`/`Selection`) | như màu chữ |
//!
//! Lớp trạng thái của nút có nền dùng `on_surface` chứ không dùng `on_primary`/`on_error`: `on_surface` đối nghịch
//! với chữ của nút ở cả hai theme (tối trên nền primary sáng-chữ-trắng, sáng trên nền primary tối-chữ-tối), nên
//! phủ lớp này chỉ làm tăng tương phản của chữ thay vì giảm (lớp `on_primary` đưa chữ trắng trên nền xanh của theme
//! sáng xuống 3,8:1 khi nhấn).
//!
//! Viền theo `StyleProps::border`; khi là `None`, nút `Secondary` có viền `Outline` còn các sắc thái khác không
//! viền (nút phụ cần viền `outline` ≥ 3:1 để nhận ra ranh giới, WCAG 1.4.11). Vô hiệu (`disabled`): mọi màu nhân
//! alpha `state_layers.disabled` (WCAG 1.4.3 miễn tương phản cho điều khiển vô hiệu) và không có lớp trạng thái.

use crate::components::{BorderRole, SurfaceRole, Tone};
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

    let border = painter.border_of(match (ctx.style.border, ctx.style.tone) {
        (BorderRole::None, Tone::Secondary) => BorderRole::Outline,
        (role, _) => role,
    });
    if fill.is_some() || border.is_some() {
        let fill = painter.fade(fill.unwrap_or(Color::new(0.0, 0.0, 0.0, 0.0)), disabled);
        let mut base = RectPrimitive::new(rect, fill).rounded(radius);
        if let Some((width, color)) = border {
            base = base.bordered(width, painter.fade(color, disabled));
        }
        painter.rect(base);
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
    let style = theme.typography.style_for(ctx.style.text);
    painter.text(TextPrimitive::new(
        origin,
        label,
        painter.fade(foreground, disabled),
        style,
    ));
}
