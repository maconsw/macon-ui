//! `Checkbox` (experimental, U-CHECKBOX): ô đánh dấu có nhãn.
//!
//! App giữ trạng thái: widget hiện [`Checkbox::state`] và phát `on_toggle`; app đổi trạng thái trong `update`.
//!
//! ```
//! use macon_ui::components::Element;
//! use macon_ui::widgets::checkbox::Checkbox;
//!
//! #[derive(Debug, Clone, PartialEq)]
//! enum Msg {
//!     ToggleAutosave,
//! }
//!
//! let autosave = true;
//! let view: Element<Msg> =
//!     Element::checkbox(Checkbox::new("Tự lưu", autosave, Msg::ToggleAutosave)).with_key("autosave");
//! ```
//!
//! Nhãn một dòng, không xuống dòng; bề rộng `Fixed` hẹp hơn nhãn thì nhãn tràn ra phải, như nút.
//!
//! # Vẽ
//!
//! Ô vuông `controls.icon_size` ở mép trái, giữa theo chiều dọc. Dấu là `Icon::StatusDone` (`Checked`) hoặc một gạch ngang
//! (`Mixed`), nên ba trạng thái khác nhau về hình, không chỉ về màu.
//!
//! | Phần | Nền thường | Nền `Primary` | Nền `Selection` |
//! |---|---|---|---|
//! | `Unchecked`: tô / viền | `surface` / `outline` | không / `on_primary` | không / `on_surface` |
//! | `Checked`, `Mixed`: tô | `primary` | `on_primary` | `primary` |
//! | dấu | `on_primary` | `primary` | `on_primary` |
//!
//! `Primary` và `Selection` có cột riêng vì `outline` không đạt 3:1 trên chúng. Hover và nhấn phủ một lớp trạng thái lên ô;
//! vô hiệu thì mọi màu mờ đi và không có lớp đó. `Element::color` đổi màu nhãn, `Element::radius` đổi góc của ô;
//! `surface`, `border` và `tone` không có tác dụng.

use crate::components::kinds::checkbox::box_slot;
use crate::components::{Element, ElementKind, SurfaceRole};
use crate::engine::display_list::{RectPrimitive, TextPrimitive};
use crate::engine::geometry::{Color, Point, Rect, Size};
use crate::icons::Icon;
use crate::painter::{NodeCtx, Painter, corner_radius, has_area, non_negative, scale_alpha};
use crate::widgets::tabs;

pub use crate::components::kinds::checkbox::{CheckState, Checkbox};

impl<Msg> Element<Msg> {
    /// Experimental: Ô đánh dấu có nhãn (xem [`crate::widgets::checkbox`]).
    #[must_use]
    pub fn checkbox(c: Checkbox<Msg>) -> Self {
        Self::new(ElementKind::Checkbox(c))
    }
}

/// Cỡ (dp) của gạch ngang ở trạng thái `Mixed`.
const BAR: Size = Size {
    width: 8.0,
    height: 2.0,
};

/// Vẽ ô, lớp trạng thái, dấu, rồi nhãn.
pub(crate) fn paint<Msg>(painter: &mut Painter<'_>, ctx: &NodeCtx<'_>, checkbox: &Checkbox<Msg>) {
    let content = ctx.node.content;
    if !has_area(content) {
        return;
    }
    let theme = painter.theme;
    let disabled = ctx.style.disabled;
    let square = square(painter, content);
    let radius = corner_radius(ctx.style, theme.radius.small);
    let (base, mark) = colors(painter, ctx.backdrop, checkbox.state);
    let mut rect = RectPrimitive::new(square, painter.fade(base.fill, disabled)).rounded(radius);
    if let Some(border) = base.border {
        let width = theme.controls.outline_width;
        rect = rect.bordered(width, painter.fade(border, disabled));
    }
    painter.rect(rect);

    let layers = theme.colors.state_layers;
    let alpha = match (disabled, ctx.pressed, ctx.hovered) {
        (true, ..) | (false, false, false) => 0.0,
        (false, true, _) => layers.pressed,
        (false, false, true) => layers.hover,
    };
    if alpha > 0.0 {
        let layer = scale_alpha(painter.on_color_over(ctx.backdrop), alpha);
        painter.rect(RectPrimitive::new(square, layer).rounded(radius));
    }

    let mark = painter.fade(mark, disabled);
    match checkbox.state {
        CheckState::Unchecked => {}
        CheckState::Checked => tabs::paint_icon(painter, Icon::StatusDone, square, mark),
        CheckState::Mixed => {
            let bar = bar(painter, square);
            painter.rect(RectPrimitive::new(bar, mark));
        }
    }
    paint_label(painter, ctx, &checkbox.label);
}

/// Màu tô và màu viền của ô.
struct BoxColors {
    fill: Color,
    border: Option<Color>,
}

/// Màu của ô và của dấu trên nền `backdrop` (bảng ở đầu module), chưa mờ.
fn colors(painter: &Painter<'_>, backdrop: SurfaceRole, state: CheckState) -> (BoxColors, Color) {
    let colors = &painter.theme.colors;
    let strong = matches!(backdrop, SurfaceRole::Primary | SurfaceRole::Selection);
    let (accent, mark) = match backdrop {
        SurfaceRole::Primary => (colors.on_primary, colors.primary),
        SurfaceRole::None
        | SurfaceRole::Background
        | SurfaceRole::Surface
        | SurfaceRole::SurfaceVariant
        | SurfaceRole::Selection => (colors.primary, colors.on_primary),
    };
    let (fill, border) = match state {
        CheckState::Checked | CheckState::Mixed => (accent, None),
        CheckState::Unchecked if strong => (
            Color::new(0.0, 0.0, 0.0, 0.0),
            Some(painter.on_color_over(backdrop)),
        ),
        CheckState::Unchecked => (colors.surface, Some(colors.outline)),
    };
    (BoxColors { fill, border }, mark)
}

/// Ô vuông ở mép trái của `content`, giữa theo chiều dọc; mọi cạnh trên lưới pixel vật lý.
fn square(painter: &Painter<'_>, content: Rect) -> Rect {
    let side = painter.theme.controls.icon_size;
    let dy = ((content.size.height - side) / 2.0).max(0.0);
    let (x, y) = (content.origin.x, content.origin.y + dy);
    let (left, top) = (painter.snap(x), painter.snap(y));
    let size = Size::new(painter.snap(x + side) - left, painter.snap(y + side) - top);
    Rect::new(Point::new(left, top), size)
}

/// Gạch ngang giữa ô, trên lưới pixel, cao ít nhất một pixel vật lý.
fn bar(painter: &Painter<'_>, square: Rect) -> Rect {
    let left = square.origin.x + (square.size.width - BAR.width) / 2.0;
    let top = square.origin.y + (square.size.height - BAR.height) / 2.0;
    let (x, y) = (painter.snap(left), painter.snap(top));
    let height = painter.snap(BAR.height).max(1.0 / painter.scale);
    let width = painter.snap(left + BAR.width) - x;
    Rect::new(Point::new(x, y), Size::new(width, height))
}

/// Nhãn sau chỗ của ô, giữa theo chiều dọc.
fn paint_label(painter: &mut Painter<'_>, ctx: &NodeCtx<'_>, label: &str) {
    if label.is_empty() {
        return;
    }
    let padding = non_negative(ctx.padding.top) + non_negative(ctx.padding.bottom);
    let height = (ctx.node.measured.height - padding).max(0.0);
    let content = ctx.node.content;
    let dy = ((content.size.height - height) / 2.0).max(0.0);
    let origin = Point::new(
        painter.snap(content.origin.x + box_slot(painter.theme)),
        painter.snap(content.origin.y + dy),
    );
    let style = painter.theme.typography.style_for(ctx.style.text);
    let color = painter.text_color(ctx);
    painter.text(TextPrimitive::new(origin, label, color, style));
}
