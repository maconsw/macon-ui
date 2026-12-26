//! Text made of styled runs that the user can select and copy (U-RICH-TEXT, experimental): a chat reply, a help page.
//!
//! [`RichText`] is a list of [`TextRun`]s: bold, italic, inline code, a color, a weight. All runs of one element are one
//! flow: they wrap together, and a run may start or end in the middle of a word. `\n` starts a new line.
//!
//! ```
//! use macon_ui::components::Element;
//! use macon_ui::widgets::rich_text::{RichText, TextRun};
//!
//! let reply: Element<()> = Element::rich_text(RichText::new([
//!     TextRun::new("Run "),
//!     TextRun::new("cargo test").code(),
//!     TextRun::new(" before you "),
//!     TextRun::new("push").bold(),
//!     TextRun::new("."),
//! ]));
//! ```
//!
//! # Style
//!
//! `Element::text_role`, `font_weight`, `font_style` and `text_color` are the base style; a run changes only what it
//! sets. Inline code uses the font `Typography::mono` at the text size of the element, so every line has the same height.
//! The text always wraps to the width it gets (`Element::wrap` changes nothing).
//!
//! # Selecting
//!
//! | Input | Result |
//! |---|---|
//! | drag | selects by character, across runs and lines |
//! | double click, then drag | selects the word, then by word |
//! | triple click, then drag | selects the paragraph (up to `\n`), then by paragraph |
//! | Shift+click | extends the selection to the pointer |
//! | click | clears the selection |
//! | Ctrl+A | selects everything (with focus) |
//! | Ctrl+C, Ctrl+Insert | copies the selection (with focus) |
//!
//! - Copying writes plain text: the characters of [`RichText::text`], where `\n` is a line break of the text. Lines made
//!   by wrapping add nothing. With nothing selected the clipboard does not change.
//! - A click gives the element focus, and it is one Tab stop. `Element::focusable(false)` removes both; the mouse still
//!   selects, and the app copies with [`UiCx::selected_text`](crate::app::UiCx::selected_text).
//! - One element at a time has a selection: selecting in another one clears the first. Clicking elsewhere, opening a
//!   menu or moving focus keeps it.
//! - When `view` returns another text, the selection stays if the text up to its end is the same (a reply that is still
//!   growing); otherwise it is cleared.
//! - `RichText::selectable(false)`, a disabled element and an empty text take no input.
//!
//! # Context menu
//!
//! The menu is the app's: [`Element::on_context_menu`](crate::components::Element::on_context_menu) opens a
//! [`Menu`](crate::widgets::menu::Menu), and [`Ui::on_message`](crate::runtime::Ui::on_message) runs its items. The right
//! click and the menu keep the selection.
//!
//! ```
//! use macon_ui::app::UiCx;
//! use macon_ui::id::WidgetId;
//!
//! fn copy(cx: &mut UiCx<'_>, reply: &WidgetId) {
//!     if let Some(text) = cx.selected_text(reply) {
//!         // The clipboard may be unavailable; there is nothing else to do then.
//!         let _ = cx.set_clipboard_text(text);
//!     }
//! }
//!
//! fn select_all(cx: &mut UiCx<'_>, reply: &WidgetId) {
//!     cx.select_all_text(reply);
//! }
//! ```
//!
//! # Limits
//!
//! - A selection stays inside one element.
//! - Dragging past the edge of a scroll area does not scroll it.
//! - The keyboard selects everything or nothing: there is no caret to move with Shift and the arrows.
//! - Runs are not links and cannot be clicked. No text runs right to left.
//! - A tab is always one full tab stop wide.
//! - Each run is drawn on its own, so inline code can sit slightly higher or lower than the text beside it.

use crate::components::{Element, ElementKind, StyleProps, SurfaceRole};
use crate::engine::display_list::{RectPrimitive, TextPrimitive};
use crate::engine::geometry::{Point, Rect, Size};
use crate::painter::{NodeCtx, Painter, has_area, scale_alpha};
use crate::widget_state::WidgetState;
use crate::widget_state::rich_text::TextSelection;
use crate::widgets::panel;

pub use crate::components::kinds::rich_text::{RichText, TextRun};

impl<Msg> Element<Msg> {
    /// Experimental: Text made of styled runs that the user can select and copy (see [`crate::widgets::rich_text`]).
    #[must_use]
    pub fn rich_text(text: RichText) -> Self {
        Self::new(ElementKind::RichText(text))
    }
}

/// Vẽ nền (nếu có), vùng chọn rồi chữ, theo các dòng mà layout đã dựng; trả nền đã vẽ như `panel::paint_surface`. Chỉ các dòng
/// thấy được mới có lệnh vẽ.
pub(crate) fn paint(
    painter: &mut Painter<'_>,
    ctx: &NodeCtx<'_>,
    spec: &RichText,
    state: Option<&WidgetState>,
) -> Option<SurfaceRole> {
    let painted = panel::paint_surface(painter, ctx, 0.0);
    let content = ctx.node.content;
    let Some(layout) = ctx.node.rich.as_deref().filter(|_| has_area(content)) else {
        return painted;
    };
    let backdrop = painter.backdrop_over(painter.surface_of(ctx.style), ctx.backdrop);
    let origin = content.origin;
    let bottom = origin.y + layout.height();
    let (top, end) = ctx.node.clip.map_or((origin.y, bottom), |clip| {
        (clip.origin.y, clip.origin.y + clip.size.height)
    });
    let rows = layout.lines_between(top - origin.y, end - origin.y);
    let selection = state.and_then(|state| state.rich_text.as_ref());
    if let Some(range) = selection
        .map(TextSelection::range)
        .filter(|r| !r.is_empty())
    {
        let colors = &painter.theme.colors;
        // Màu vùng chọn chỉ đi với chữ màu thường; trên nền `primary` thì phủ một lớp của màu chữ, như ô nhập.
        let color = match backdrop {
            SurfaceRole::Primary | SurfaceRole::Selection => {
                scale_alpha(painter.on_color_over(backdrop), colors.state_layers.pressed)
            }
            SurfaceRole::None
            | SurfaceRole::Background
            | SurfaceRole::Surface
            | SurfaceRole::SurfaceVariant => colors.selection,
        };
        for row in rows.clone() {
            if let Some(mark) = layout.selection(row, &range) {
                // Mép ngang chung của hai dòng làm tròn như nhau: không hở, không chồng.
                let y = painter.snap(origin.y + mark.origin.y);
                let below = painter.snap(origin.y + mark.origin.y + mark.size.height);
                painter.rect(RectPrimitive::new(
                    Rect::new(
                        Point::new(origin.x + mark.origin.x, y),
                        Size::new(mark.size.width, below - y),
                    ),
                    color,
                ));
            }
        }
    }
    for row in rows {
        for fragment in layout.fragments(row) {
            let look = spec.runs.get(fragment.run).map(|run| run.look);
            let style = StyleProps {
                color: look.and_then(|look| look.color).or(ctx.style.color),
                ..*ctx.style
            };
            painter.text(TextPrimitive::new(
                Point::new(origin.x + fragment.origin.x, origin.y + fragment.origin.y),
                fragment.text,
                painter.text_color_over(backdrop, &style),
                fragment.style,
            ));
        }
    }
    painted
}
