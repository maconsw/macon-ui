//! `ProgressBar` (experimental, U-FORMS): determinate progress bar.
//!
//! The app holds the value and supplies a new one on each `view`; the widget only draws it: no focus, no mouse, no
//! messages.
//!
//! ```
//! use macon_ui::components::Element;
//! use macon_ui::widgets::progress::ProgressBar;
//!
//! let (done, total) = (3.0, 12.0);
//! let view: Element<()> = Element::progress_bar(ProgressBar::new(done / total));
//! ```
//!
//! The value is in `0.0..=1.0`: out of range is clamped, `NaN` is `0.0` ([`ProgressBar::new`]). Only the
//! **determinate** form exists, with no animation; work with an unknown total is shown as text. 160 dp wide and 8 dp
//! tall when the app does not set `Element::width` and `Element::height`.
//!
//! # Painting
//!
//! A rounded track filling the content area, then the filled part from the left edge, as wide as the value. The two
//! ends tell the truth: a value greater than 0 has at least one round dot (as wide as the bar is tall), less than 1
//! leaves at least one pixel open.
//!
//! | Part | Normal background | `Primary` background | `Selection` background |
//! |---|---|---|---|
//! | track / border | `surface` / `outline` | none / `on_primary` | none / `on_surface` |
//! | filled part | `primary` | `on_primary` | `primary` |
//!
//! When disabled all colors are dimmed. `surface`, `border`, `radius`, `color` and `tone` have no effect.

use super::checkbox::colors;
use crate::components::{Element, ElementKind};
use crate::engine::display_list::RectPrimitive;
use crate::engine::geometry::{Rect, Size};
use crate::painter::{NodeCtx, Painter, has_area};

pub use crate::components::kinds::progress::ProgressBar;

impl<Msg> Element<Msg> {
    /// Experimental: Determinate progress bar (see [`crate::widgets::progress`]).
    #[must_use]
    pub fn progress_bar(p: ProgressBar) -> Self {
        Self::new(ElementKind::ProgressBar(p))
    }
}

/// Vẽ rãnh rồi phần đã tô.
pub(crate) fn paint(painter: &mut Painter<'_>, ctx: &NodeCtx<'_>, progress: ProgressBar) {
    let track = ctx.node.content;
    if !has_area(track) {
        return;
    }
    let disabled = ctx.style.disabled;
    let radius = track.size.height.min(track.size.width) / 2.0;
    let (base, _) = colors(painter, ctx.backdrop, false);
    let mut rect = RectPrimitive::new(track, painter.fade(base.fill, disabled)).rounded(radius);
    if let Some(border) = base.border {
        let width = painter.theme.controls.outline_width;
        rect = rect.bordered(width, painter.fade(border, disabled));
    }
    painter.rect(rect);
    let width = filled(track.size, progress.value, painter.scale);
    if width > 0.0 {
        let fill = Rect::new(track.origin, Size::new(width, track.size.height));
        let (accent, _) = colors(painter, ctx.backdrop, true);
        let color = painter.fade(accent.fill, disabled);
        painter.rect(RectPrimitive::new(fill, color).rounded(radius));
    }
}

/// Bề rộng (dp) của phần đã tô trong rãnh cỡ `track`, chẵn pixel vật lý.
fn filled(track: Size, value: f32, scale: f32) -> f32 {
    if value <= 0.0 {
        return 0.0;
    }
    if value >= 1.0 {
        return track.width;
    }
    let full = (track.width * scale).round();
    let dot = (track.height * scale).round();
    let most = (full - 1.0).max(0.0);
    (full * value).round().max(dot).min(most) / scale
}
