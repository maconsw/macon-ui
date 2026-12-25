//! `Slider` (experimental, U-FORMS): a slider that picks a number within a range.
//!
//! The app keeps the value and passes the new value on every `view`; the knob is always painted from that value,
//! including while dragging.
//!
//! ```
//! use macon_ui::components::Element;
//! use macon_ui::widgets::slider::Slider;
//!
//! #[derive(Clone)]
//! enum Msg {
//!     Volume(f64),
//! }
//!
//! let volume = 40.0;
//! let view: Element<Msg> =
//!     Element::slider(Slider::new(volume, Msg::Volume).range(0.0, 100.0).step(5.0));
//! ```
//!
//! # `on_change` fires while dragging
//!
//! Each time the pointer reaches a new value it fires once immediately, without waiting for the release; the release
//! only fires if the release position itself changes the value. Reason: the app keeps the value, so the knob only
//! moves when the app receives the new number, and the app can show the number next to the slider while dragging.
//! Firing on release would require the widget to keep a temporary value the app cannot see. For heavy work (disk
//! writes, network calls) the app defers it itself; set [`Slider::step`] to fire fewer times.
//!
//! Within one drag, and between two `view`s, a value just emitted is not emitted again. Actions arriving before the
//! next `view` count from the value just emitted: two presses of → take two steps, End then Home returns to `min`.
//! If the app ignores the value, the knob stays where it was, and after that `view` new actions count from the app's
//! value again, so the same value may be emitted once more.
//!
//! # Mouse and keys
//!
//! | Action | Result |
//! |---|---|
//! | press on the knob | value unchanged; dragging keeps the offset between pointer and knob |
//! | press on the track | the knob jumps to the pointer, fires immediately, and dragging can continue |
//! | drag outside the widget | still dragging (capture), clamped at both ends |
//! | window loses focus, widget disabled or covered by a modal | dragging stops, the last emitted value is kept |
//! | widget scrolled completely out of view while dragging | as above, even if it reappears before the release; if only partly hidden, dragging continues |
//! | wheel | value unchanged; scrolls the enclosing scroll region |
//! | →, ↑ / ←, ↓ | one step; with no step, 1 % of the range |
//! | PageUp / PageDown | 10 % of the range, rounded to the step, at least one step |
//! | Home / End | `min` / `max` |
//!
//! Holding a key keeps going. Keys are swallowed during a drag.
//!
//! # Painting
//!
//! A horizontal track, the filled part from the left edge to the knob, then a 16 dp round knob. 160 dp wide (not
//! counting padding) and `controls.control_height` tall when the app sets no size.
//!
//! | Part | Normal background | `Primary` background | `Selection` background |
//! |---|---|---|---|
//! | track | `outline` | `on_primary` | `on_surface` |
//! | filled part, knob | `primary` | `on_primary` | `primary` |
//!
//! Hover and press overlay a state layer on the knob; when disabled all colors are dimmed. `surface`, `border`,
//! `radius`, `color` and `tone` have no effect.

use super::checkbox::{colors, state_layer};
use crate::components::{Element, ElementKind};
use crate::engine::display_list::RectPrimitive;
use crate::engine::geometry::{Point, Rect, Size};
use crate::painter::{NodeCtx, Painter, has_area};

pub use crate::components::kinds::slider::Slider;

/// Đường kính của núm (dp).
const THUMB: f32 = 16.0;

/// Bề dày của rãnh (dp).
const TRACK: f32 = 4.0;

impl<Msg> Element<Msg> {
    /// Experimental: A slider that picks a number within a range (see [`crate::widgets::slider`]).
    #[must_use]
    pub fn slider(s: Slider<Msg>) -> Self {
        Self::new(ElementKind::Slider(s))
    }
}

/// Đường đi của tâm núm trong vùng nội dung: hoành độ đầu (tính từ mép trái của vùng) và độ dài. Dùng chung cho vẽ và input.
pub(crate) fn travel(width: f32) -> (f32, f32) {
    (THUMB / 2.0, (width - THUMB).max(0.0))
}

/// `x` (từ mép trái của vùng nội dung) có trên núm đang có tâm ở `centre` không.
pub(crate) fn on_thumb(x: f32, centre: f32) -> bool {
    (x - centre).abs() <= THUMB / 2.0
}

/// Vẽ rãnh, phần đã tô, núm và lớp trạng thái của núm.
pub(crate) fn paint<Msg>(painter: &mut Painter<'_>, ctx: &NodeCtx<'_>, slider: &Slider<Msg>) {
    let content = ctx.node.content;
    if !has_area(content) {
        return;
    }
    let scale = painter.scale;
    let px = |dp: f32| (dp * scale).round();
    // Tính bằng pixel vật lý. Rãnh cùng chẵn lẻ với núm thì hai tâm trùng nhau mà mọi cạnh vẫn trên lưới.
    let thumb = px(THUMB);
    let mut track = px(TRACK).max(1.0);
    if (thumb - track) % 2.0 != 0.0 {
        track += 1.0;
    }
    let (left, width) = (px(content.origin.x), px(content.size.width));
    let middle = (content.origin.y + content.size.height / 2.0) * scale;
    let top = (middle - thumb / 2.0).round();
    let (start, length) = travel(content.size.width);
    let centre = (start + length * slider.fraction(slider.value())) * scale;
    let at = (centre - thumb / 2.0).round();
    let rect = |x: f32, y: f32, w: f32, h: f32| {
        Rect::new(
            Point::new(x / scale, y / scale),
            Size::new(w / scale, h / scale),
        )
    };

    let disabled = ctx.style.disabled;
    let (base, _) = colors(painter, ctx.backdrop, false);
    let (accent, _) = colors(painter, ctx.backdrop, true);
    let rest = painter.fade(base.border.unwrap_or(base.fill), disabled);
    let accent = painter.fade(accent.fill, disabled);
    let line = top + (thumb - track) / 2.0;
    let radius = track / scale / 2.0;
    painter.rect(RectPrimitive::new(rect(left, line, width, track), rest).rounded(radius));
    let done = rect(left, line, (at + thumb / 2.0).min(width), track);
    painter.rect(RectPrimitive::new(done, accent).rounded(radius));
    let knob = rect(left + at, top, thumb, thumb);
    let radius = thumb / scale / 2.0;
    painter.rect(RectPrimitive::new(knob, accent).rounded(radius));
    if let Some(layer) = state_layer(painter, ctx) {
        painter.rect(RectPrimitive::new(knob, layer).rounded(radius));
    }
}
