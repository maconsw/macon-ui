//! `RadioGroup` (experimental, U-FORMS): exactly-one-choice group.
//!
//! The app holds the selected index: the widget shows [`RadioGroup::selected`] and emits `on_select(index)` when the
//! user picks another item; the app changes the index in `update`.
//!
//! ```
//! use macon_ui::components::Element;
//! use macon_ui::widgets::radio::RadioGroup;
//!
//! #[derive(Debug, Clone, PartialEq)]
//! enum Msg {
//!     Size(usize),
//! }
//!
//! let size = Some(1);
//! let view: Element<Msg> =
//!     Element::radio_group(RadioGroup::new(["Small", "Medium", "Large"], size, Msg::Size)).with_key("size");
//! ```
//!
//! Items are stacked vertically, each with a single-line label; `Element::gap` sets the spacing. The hit area of an
//! item is its whole row, as wide as the group. Clicking the selected item emits nothing.
//!
//! # Keyboard
//!
//! Follows the WAI-ARIA radio group pattern. The whole group is **one** Tab stop; the focus ring surrounds the
//! **current item**: the selected one, or the first if none. Keys without Ctrl, Alt or Logo:
//!
//! | Key | Action |
//! |---|---|
//! | ↓, → | select the item after the current one; at the end wraps to the start; keeps going while held |
//! | ↑, ← | select the previous item; at the start wraps to the end; keeps going while held |
//! | Space | select the current item if it is not yet selected |
//!
//! Tabbing into the group selects nothing. In a scroll area, the item just selected by keyboard is scrolled into view.
//! The focus ring is drawn per the `selected` of the latest `view`, so if the app refuses a choice it also stays on the
//! old item.
//!
//! Actions (keys or clicks) arriving before the next `view` count from the item just emitted: two presses of ↓ move two
//! items, choosing B then A emits both.
//!
//! # Painting
//!
//! Like [`checkbox`](crate::widgets::checkbox), same color table: a round `controls.icon_size` box then the label; the
//! selected item is filled and has a dot in the middle, so it differs from others in shape, not only color.
//! `Element::surface` and `Element::border` paint the group's background and border; `color`, `text_role`, `radius` and
//! `tone` set on the group have no effect on the items. `Element::disabled` disables every item; a single item cannot
//! yet be disabled.

use super::checkbox::{bar, colors, paint_label, square, state_layer};
use crate::components::kinds::checkbox::box_slot;
use crate::components::{Element, ElementKind};
use crate::engine::display_list::RectPrimitive;
use crate::engine::geometry::Size;
use crate::painter::{NodeCtx, Painter, has_area};

pub use crate::components::kinds::radio::{Radio, RadioGroup, RadioSpec};

impl<Msg> Element<Msg> {
    /// Experimental: Exactly-one-choice group (see [`crate::widgets::radio`]).
    #[must_use]
    pub fn radio_group(group: RadioGroup<Msg>) -> Self {
        let RadioGroup {
            options,
            selected,
            on_select,
        } = group;
        let mut node = Self::new(ElementKind::RadioGroup(RadioSpec {
            count: options.len(),
            selected,
            on_select,
        }));
        for (i, label) in options.into_iter().enumerate() {
            node = node.with_child(Self::new(ElementKind::Radio(Radio {
                label,
                selected: selected == Some(i),
            })));
        }
        node
    }
}

/// Cỡ (dp) của chấm trong ô cạnh 16 dp.
const DOT: Size = Size {
    width: 6.0,
    height: 6.0,
};

/// Vẽ ô tròn, lớp trạng thái, chấm, rồi nhãn của một mục.
pub(crate) fn paint(painter: &mut Painter<'_>, ctx: &NodeCtx<'_>, radio: &Radio) {
    let content = ctx.node.content;
    if !has_area(content) {
        return;
    }
    let theme = painter.theme;
    let disabled = ctx.style.disabled;
    let circle = square(painter, content);
    let radius = circle.size.height / 2.0;
    let (base, mark) = colors(painter, ctx.backdrop, radio.selected);
    let mut rect = RectPrimitive::new(circle, painter.fade(base.fill, disabled)).rounded(radius);
    if let Some(border) = base.border {
        let width = theme.controls.outline_width;
        rect = rect.bordered(width, painter.fade(border, disabled));
    }
    painter.rect(rect);
    if let Some(layer) = state_layer(painter, ctx) {
        painter.rect(RectPrimitive::new(circle, layer).rounded(radius));
    }
    if radio.selected {
        let dot = bar(painter, circle, DOT);
        let color = painter.fade(mark, disabled);
        painter.rect(RectPrimitive::new(dot, color).rounded(dot.size.height / 2.0));
    }
    paint_label(painter, ctx, &radio.label, box_slot(theme));
}
