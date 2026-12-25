//! The tooltip of an element ([`Element::tooltip`](crate::components::Element::tooltip)): short text shown next to it,
//! above everything else.
//!
//! # When it shows
//! - The pointer has been over the element for 500 ms (moving within it does not restart), or the element received
//!   focus via Tab, Shift+Tab or the focus escape chord and 500 ms have passed. Focus from a mouse click or set by the
//!   app (`UiCx::focus`) does not count.
//! - Nested elements: the **innermost** element with a tooltip. A disabled element still has one. For the keyboard only
//!   the focused widget itself is considered, not ancestors.
//! - Only one tooltip at a time: that of the device used last.
//!
//! # When it hides
//! The pointer leaves the element, focus goes elsewhere, any mouse button is pressed, scrolling, any key press, the
//! window loses focus, or a `Modal` or `Popup` opens on top. After hiding due to a press, scroll or key, the tooltip
//! only shows again after the pointer or focus leaves the element and comes back. Esc hides the tooltip **and** still
//! does its job (closes a modal, reaches the app).
//!
//! # Touches nothing else
//! The tooltip takes no focus, does not block clicks or scrolling, is not in the tree and has no id. Showing and
//! hiding only repaint one frame, without calling `view`; at rest there are no frames or timers. The app receives no
//! message about it, so information found only in a tooltip is information touchscreen users do not see: do not put
//! anything essential there.
//!
//! # Painting
//! `caption` text, wrapping at 320 dp (or the window width, if narrower), `surface` background, border. It sits below
//! the element with left edges aligned; if there is not enough room it flips above, then is clamped to the window
//! (same rule as [`Popup`](crate::widgets::popup::Popup)). A tooltip taller than the window is cut at the bottom.
//!
//! # Limitations
//! Text only, one style; fixed delay. Rows of `ListView`, `VirtualList` and `Table` have no tooltip of their own
//! (widgets in cells do).

use std::sync::Arc;

use crate::engine::display_list::{RectPrimitive, TextPrimitive};
use crate::engine::geometry::{Point, Rect, Size};
use crate::host::UiHost;
use crate::id::WidgetId;
use crate::layouts::popup_origin;
use crate::painter::{Painter, has_area};
use crate::themes::Theme;

/// Bề rộng tối đa của chữ, dp.
const MAX_TEXT_WIDTH: f32 = 320.0;

/// Chú thích đã đặt chỗ của một khung.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TooltipFrame {
    /// Phần tử mang chú thích.
    pub(crate) owner: WidgetId,
    rect: Rect,
    /// Góc trên trái của chữ.
    text_at: Point,
    text: Arc<str>,
    wrap_width: f32,
}

impl TooltipFrame {
    /// Đo chữ bằng `host` rồi đặt khung cạnh `anchor` (phần thấy được của `owner`) trong cửa sổ `window`. `None` khi không có chỗ
    /// cho chữ nào.
    pub(crate) fn place(
        (owner, anchor, text): (&WidgetId, Rect, &Arc<str>),
        window: Rect,
        theme: &Theme,
        scale: f32,
        host: &mut dyn UiHost,
    ) -> Option<Self> {
        let (across, down) = (theme.spacing.sm, theme.spacing.xs);
        let wrap_width = (window.size.width - 2.0 * across).min(MAX_TEXT_WIDTH);
        if wrap_width <= 0.0 {
            return None;
        }
        let style = theme.typography.caption_style().with_max_width(wrap_width);
        let measured = host.measure_text(text, &style);
        // Làm tròn lên pixel để viền phải và dưới nằm trên lưới.
        let up = |v: f32| (v * scale).ceil() / scale;
        let size = Size::new(
            up(measured.width + 2.0 * across).min(window.size.width),
            up(measured.height + 2.0 * down).min(window.size.height),
        );
        let origin = popup_origin(window, size, Some(anchor), down, scale);
        let rect = Rect::new(origin, size);
        has_area(rect).then(|| Self {
            owner: owner.clone(),
            rect,
            text_at: Point::new(origin.x + across, origin.y + down),
            text: Arc::clone(text),
            wrap_width,
        })
    }
}

/// Vẽ chú thích: khung rồi chữ, không cắt theo tổ tiên nào của phần tử.
pub(crate) fn paint(painter: &mut Painter<'_>, frame: &TooltipFrame) {
    let theme = painter.theme;
    painter.set_clip(None);
    painter.rect(
        RectPrimitive::new(frame.rect, theme.colors.surface)
            .rounded(theme.radius.small)
            .bordered(theme.controls.outline_width, theme.colors.outline),
    );
    let style = theme
        .typography
        .caption_style()
        .with_max_width(frame.wrap_width);
    let at = Point::new(painter.snap(frame.text_at.x), painter.snap(frame.text_at.y));
    painter.text(TextPrimitive::new(
        at,
        &*frame.text,
        theme.colors.on_surface,
        style,
    ));
}
