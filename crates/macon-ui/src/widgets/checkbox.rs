//! `Checkbox` (experimental, U-CHECKBOX): a labeled check box.
//!
//! The app keeps the state: the widget shows [`Checkbox::state`] and emits `on_toggle`; the app changes state in
//! `update`.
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
//!     Element::checkbox(Checkbox::new("Autosave", autosave, Msg::ToggleAutosave)).with_key("autosave");
//! ```
//!
//! A single-line label, no wrapping; a `Fixed` width narrower than the label lets the label overflow to the right, like
//! a button.
//!
//! The hit area is **the whole node**, not just the box and label: a stretched box (`Align::Stretch`,
//! `.width(Length::Fill(1.0))`) also toggles when clicked in the empty space right of the label. For a hit area that
//! hugs the label, keep width `Hug` in a parent aligned `Align::Start`.
//!
//! # Painting
//!
//! A `controls.icon_size` square at the left edge of the content area, vertically centered; the default horizontal
//! padding `spacing.xs` keeps the focus ring off the box and label. The mark is a `✓` stroke ([`PathPrimitive`];
//! `Checked`) or a horizontal dash (`Mixed`), so the three states differ in shape, not only in color. Path edges are
//! only smooth when the window has MSAA enabled (`WindowConfig::with_msaa`; off by default).
//!
//! [`PathPrimitive`]: crate::engine::display_list::PathPrimitive
//!
//! | Part | Normal background | `Primary` background | `Selection` background |
//! |---|---|---|---|
//! | `Unchecked`: fill / border | `surface` / `outline` | none / `on_primary` | none / `on_surface` |
//! | `Checked`, `Mixed`: fill | `primary` | `on_primary` | `primary` |
//! | mark | `on_primary` | `primary` | `on_primary` |
//!
//! `Primary` and `Selection` have their own columns because `outline` does not reach 3:1 on them. Hover and press lay a
//! state layer over the box; when disabled all colors are faded and there is no such layer. `Element::color` changes
//! the label color, `Element::radius` changes the box's corners; `surface`, `border` and `tone` have no effect.

use std::cell::RefCell;

use crate::components::kinds::checkbox::box_slot;
use crate::components::{Element, ElementKind, SurfaceRole};
use crate::engine::display_list::{PathPrimitive, RectPrimitive, TextPrimitive};
use crate::engine::geometry::{Color, Point, Rect, Size};
use crate::engine::graphics::path::{LineCap, LineJoin, Path, PathBuilder, StrokeStyle};
use crate::painter::{NodeCtx, Painter, corner_radius, has_area, non_negative, scale_alpha};

pub use crate::components::kinds::checkbox::{CheckState, Checkbox};

impl<Msg> Element<Msg> {
    /// Experimental: A labeled check box (see [`crate::widgets::checkbox`]).
    #[must_use]
    pub fn checkbox(c: Checkbox<Msg>) -> Self {
        Self::new(ElementKind::Checkbox(c))
    }
}

/// Cạnh ô (dp) mà số đo của hai dấu dưới đây tính theo; ô cỡ khác thì dấu co theo.
const DESIGN: f32 = 16.0;

/// Ba đỉnh của `✓` trong ô cạnh [`DESIGN`]: hai nhánh 45°, hộp bao đối xứng quanh tâm ô.
const CHECK: [Point; 3] = [
    Point { x: 3.5, y: 8.0 },
    Point { x: 6.5, y: 11.0 },
    Point { x: 12.5, y: 5.0 },
];

/// Độ rộng (dp) nét của `✓` trong ô cạnh [`DESIGN`].
const CHECK_WIDTH: f32 = 2.0;

/// Cỡ (dp) của gạch ngang ở trạng thái `Mixed` trong ô cạnh [`DESIGN`].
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
    let (base, mark) = colors(
        painter,
        ctx.backdrop,
        checkbox.state != CheckState::Unchecked,
    );
    let mut rect = RectPrimitive::new(square, painter.fade(base.fill, disabled)).rounded(radius);
    if let Some(border) = base.border {
        let width = theme.controls.outline_width;
        rect = rect.bordered(width, painter.fade(border, disabled));
    }
    painter.rect(rect);

    if let Some(layer) = state_layer(painter, ctx) {
        painter.rect(RectPrimitive::new(square, layer).rounded(radius));
    }

    let mark = painter.fade(mark, disabled);
    match checkbox.state {
        CheckState::Unchecked => {}
        CheckState::Checked => paint_check(painter, square, mark),
        CheckState::Mixed => {
            let bar = bar(painter, square, BAR);
            painter.rect(RectPrimitive::new(bar, mark));
        }
    }
    paint_label(painter, ctx, &checkbox.label, box_slot(theme));
}

/// Lớp phủ lên hình của ô khi hover hay nhấn; `None` khi thường hoặc vô hiệu. Dùng chung với các widget biểu mẫu khác.
pub(super) fn state_layer(painter: &Painter<'_>, ctx: &NodeCtx<'_>) -> Option<Color> {
    let layers = painter.theme.colors.state_layers;
    let alpha = match (ctx.style.disabled, ctx.pressed, ctx.hovered) {
        (true, ..) | (false, false, false) => 0.0,
        (false, true, _) => layers.pressed,
        (false, false, true) => layers.hover,
    };
    (alpha > 0.0).then(|| scale_alpha(painter.on_color_over(ctx.backdrop), alpha))
}

/// Màu tô và màu viền của ô.
pub(super) struct BoxColors {
    pub(super) fill: Color,
    pub(super) border: Option<Color>,
}

/// Màu của ô (`filled`: đã chọn) và của dấu trên nền `backdrop` (bảng ở đầu module), chưa mờ. Dùng chung với các widget biểu
/// mẫu khác.
pub(super) fn colors(
    painter: &Painter<'_>,
    backdrop: SurfaceRole,
    filled: bool,
) -> (BoxColors, Color) {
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
    let (fill, border) = if filled {
        (accent, None)
    } else if strong {
        let clear = Color::new(0.0, 0.0, 0.0, 0.0);
        (clear, Some(painter.on_color_over(backdrop)))
    } else {
        (colors.surface, Some(colors.outline))
    };
    (BoxColors { fill, border }, mark)
}

/// Ô vuông ở mép trái của `content`, giữa theo chiều dọc; mọi cạnh trên lưới pixel vật lý.
pub(super) fn square(painter: &Painter<'_>, content: Rect) -> Rect {
    let side = painter.theme.controls.icon_size;
    let dy = ((content.size.height - side) / 2.0).max(0.0);
    let (x, y) = (content.origin.x, content.origin.y + dy);
    let (left, top) = (painter.snap(x), painter.snap(y));
    let size = Size::new(painter.snap(x + side) - left, painter.snap(y + side) - top);
    Rect::new(Point::new(left, top), size)
}

/// Dấu `✓` giữa ô. Path dựng quanh gốc `(0, 0)` và đặt bằng `offset`, để mọi ô cùng cỡ dùng chung một `Path`.
fn paint_check(painter: &mut Painter<'_>, square: Rect, color: Color) {
    let side = painter.theme.controls.icon_size;
    let Ok(mut stroke) = StrokeStyle::new(CHECK_WIDTH * side / DESIGN) else {
        return;
    };
    stroke.join = LineJoin::Round;
    stroke.cap = LineCap::Round;
    let Some(path) = check_path(side) else {
        return;
    };
    let offset = Point::new(
        square.origin.x + (square.size.width - side) / 2.0,
        square.origin.y + (square.size.height - side) / 2.0,
    );
    painter.path(PathPrimitive::stroke(path, stroke, color).with_offset(offset));
}

/// `Path` của `✓` cho ô cạnh `side`. Giữ lại bản gần nhất: engine giữ lưới theo số nhận dạng của `Path`, dựng mới mỗi
/// khung là tessellate lại mỗi khung. `None` nếu engine từ chối (`side` bằng 0 hay không hữu hạn).
fn check_path(side: f32) -> Option<Path> {
    thread_local! {
        static LAST: RefCell<Option<(u32, Path)>> = const { RefCell::new(None) };
    }
    LAST.with_borrow_mut(|last| match last {
        Some((bits, path)) if *bits == side.to_bits() => Some(path.clone()),
        _ => {
            let [a, b, c] = CHECK.map(|p| Point::new(p.x * side / DESIGN, p.y * side / DESIGN));
            let path = PathBuilder::new()
                .move_to(a)
                .line_to(b)
                .line_to(c)
                .finish()
                .ok()?;
            *last = Some((side.to_bits(), path.clone()));
            Some(path)
        }
    })
}

/// Hình cỡ `size` (dp, trong ô cạnh [`DESIGN`]) giữa ô. Tính bằng pixel vật lý: mỗi cạnh của nó chẵn lẻ như cạnh của ô, nên hai
/// lề bằng nhau.
pub(super) fn bar(painter: &Painter<'_>, square: Rect, size: Size) -> Rect {
    let scale = painter.scale;
    let factor = painter.theme.controls.icon_size / DESIGN;
    let axis = |origin: f32, outer: f32, length: f32| {
        let outer = (outer * scale).round();
        let parity = outer.rem_euclid(2.0);
        let least = if parity == 0.0 { 2.0 } else { 1.0 };
        let inner = (((length * factor * scale - parity) / 2.0).round() * 2.0 + parity).max(least);
        let start = (origin * scale).round() + (outer - inner) / 2.0;
        (start / scale, inner / scale)
    };
    let (x, width) = axis(square.origin.x, square.size.width, size.width);
    let (y, height) = axis(square.origin.y, square.size.height, size.height);
    Rect::new(Point::new(x, y), Size::new(width, height))
}

/// Nhãn sau chỗ của ô (`slot` dp), giữa theo chiều dọc. Dùng chung với các widget biểu mẫu khác.
pub(super) fn paint_label(painter: &mut Painter<'_>, ctx: &NodeCtx<'_>, label: &str, slot: f32) {
    if label.is_empty() {
        return;
    }
    let padding = non_negative(ctx.padding.top) + non_negative(ctx.padding.bottom);
    let height = (ctx.node.measured.height - padding).max(0.0);
    let content = ctx.node.content;
    let dy = ((content.size.height - height) / 2.0).max(0.0);
    let origin = Point::new(
        painter.snap(content.origin.x + slot),
        painter.snap(content.origin.y + dy),
    );
    let style = ctx.style.text_style(&painter.theme.typography);
    let color = painter.text_color(ctx);
    painter.text(TextPrimitive::new(origin, label, color, style));
}
