//! `Modal`: focus-trapping overlay (confirmation box, command palette). U-OVERLAY.
//!
//! # Structure
//!
//! [`Element::modal`] builds a `modal` node with **exactly one child**, the content. Make it the **last** child of a
//! `Stack` (usually the root): paint order is preorder, so the modal is above all preceding siblings.
//!
//! - **Layout.** The `modal` node fills the content area of the parent `Stack` (`Length::Fill` on both axes) and places
//!   the content per [`Placement`]: `Center` centers on both axes, `TopCenter { offset }` centers horizontally and sits
//!   `offset` dp from the top edge (set with `align`, `justify` and `padding` on the `modal` node). The only special
//!   layout rule: the content is **clamped into the overlay area**, so an `offset` larger than the free space only
//!   takes the content down to the bottom edge, not outside; nor does the offset eat into the content's size: `Fill`
//!   height content is no shorter than its natural height. The content width is set with [`Modal::width`] (default: the
//!   content's own width). The `modal` node has no default padding: (`Fixed`) content wider or taller than the window
//!   sticks to the left/top edge and overflows right/down; its widgets lying entirely outside the window cannot be
//!   clicked or focused. `Fill` is the full width of the overlay area.
//! - **Painting** (at the node's position in the tree, after everything before it):
//!   1. the `scrim` dimming background over the whole overlay area (when [`Modal::scrim`] is `true`, the default);
//!   2. the content frame: `surface` background, `outline` border, `radius.large` corners; painted right below the
//!      content. Set `.surface(..)`, `.border(..)` or `.radius(..)` on the element returned from `Element::modal` to
//!      change.
//! - **Padding and clip.** Modal adds **no** padding to the content (there is no token for dialog padding, and padding
//!   belongs to the content): set `padding` on the content. Do not use `Panel` as the content root: it paints its own
//!   background with `radius.medium` and leaves gaps at the corners of the `radius.large` frame. The clip is square:
//!   the engine has no rounded clip yet (E5-CLIP-R), so content is not clipped to the rounded corners.
//! - **Id.** The content is a direct child of the `modal` node, with no wrapper layer, so the id path chains as for any
//!   parent and child: a modal with key `dialog`, content a `Column` with key `body`, a button in it with key `ok`,
//!   gives the button the id `WidgetId::from_keys(["dialog", "body", "ok"])` (not counting ancestors above the modal).
//!   Set `with_key` on the modal and on the parents of widgets the app wants to reference (focus, tests).
//!
//! # Behavior (implemented in `crate::dispatch` and `crate::runtime`)
//!
//! - **Blocks the layer below.** With a modal present, every hit-test (hover, press, click) considers only the subtree
//!   of the **topmost** modal (the last modal in preorder). Widgets underneath receive no hover, click, or focus,
//!   including `UiCx::focus`. Pressing and releasing on the scrim (the modal area outside the content) emits
//!   `on_dismiss`; clicking empty space in the content does nothing. This blocking does not depend on [`Modal::scrim`]:
//!   `scrim(false)` only removes the dimming background.
//! - **Focus scope.** Tab/Shift+Tab cycles only within the subtree of the topmost modal.
//! - **Open.** When a modal appears in a frame, the currently focused widget is **saved** (a stack in `UiRuntime`) and
//!   focus moves to [`Modal::initial_focus`], or if absent (or not found, or not focusable) to the first focusable
//!   widget in the modal; with no widget at all, nobody holds focus. Only the **topmost** modal (by tree, not by
//!   opening order) takes focus: a modal opened later but earlier in the tree is underneath and does not take focus
//!   from the upper modal; it receives focus when the upper modal closes.
//! - **The `modal` node takes no focus.** `.focusable(true)` on the element returned from `Element::modal` has no
//!   effect: a modal is a focus scope, not a Tab stop and not an initial focus target. Focus only goes to widgets in
//!   the content; if the modal has no focusable widget, nobody holds focus (it does not "take it itself").
//! - **Disabled** (`.disabled(true)` on the element returned from `Element::modal`): the modal still blocks what is
//!   underneath and keeps the focus scope, but emits `on_dismiss` by no path (scrim click, Esc; Esc is still
//!   swallowed). The scrim, background and frame border are dimmed by the disabled alpha like any widget
//!   (`crate::paint`). As with `Panel`, disabled does not propagate to the content: buttons in a disabled modal can
//!   still be clicked unless they are disabled themselves.
//! - **Close.** When the topmost modal disappears (or is reset) in a frame, focus **returns to** the layer right below
//!   it in the tree: the widget that last held focus when that layer was on top, if it is still focusable in the new
//!   scope; otherwise the initial widget of the modal right below, or nobody holds focus if what is below is the
//!   background. The return target goes by **layer**, not by modal: replacing a modal with another in the same frame,
//!   the new modal returns to the same place the old one would have; swapping two modals, the modal moved to the top
//!   gets back the focus it had. A target widget that leaves the tree is forgotten immediately (the same id coming back
//!   is not restored either); a disabled or hidden target widget is checked at restore time. A pending `UiCx::focus`
//!   beats the restored focus.
//! - **Esc** follows the normal key order: `Ui::on_key`, then the focused widget if it keeps Esc
//!   ([`KeyCapture::escape`](crate::components::KeyCapture)); only when nobody uses it does Esc emit `on_dismiss` of
//!   the topmost modal (and it is swallowed even if the modal has no `on_dismiss`, so Esc does not fall through to what
//!   is underneath).
//!
//!   **Requirement for U8b** (there is no `TextInput` in this crate yet): when U8b adds `TextInput`, it must declare
//!   `KeyCapture::escape` only when it really uses Esc (for example when there is a cancel handler set by the app), so
//!   that an input without a cancel handler does not swallow the Esc of the modal containing it.
//!
//! - **A modal with no reachable area** (empty rect after layout, for example `.width(Length::Fixed(0.0))` or
//!   `.height(Length::Fixed(0.0))` on the element returned from `Element::modal`; or lying entirely outside the window
//!   or fully clipped: its hit-test area is empty) **is still an input scope** and still blocks the background. Reason
//!   (safety first): the user must not interact with the background while there is an open modal they cannot see. **All
//!   its descendants** are cut by the input index to that empty area, including `Fixed` content overflowing the modal
//!   rect into the window (layout does not clip the modal's child, so such content is still **painted**): nobody takes
//!   focus (focus falls to nobody, Tab does not escape to the background), hit-test hits nothing, `interactive_ids` is
//!   empty; Esc still emits `on_dismiss` and closes it, then focus returns to the background. Do not force a modal to
//!   size 0 to "hide" it: remove it from the tree.
//! - **Wheel.** With a modal open, `ScrollView`s (and tab bars) underneath never receive the wheel or have their
//!   scrollbar dragged: the climb for a target stops at the `modal` node. A wheel no widget accepts (including a wheel
//!   over the background under the modal) is still forwarded to the app like any unhandled event, with no target; the
//!   modal does not swallow it.
//!
//! Not yet available: open/close animation, the engine has no rounded clip yet.

use crate::components::{BorderRole, Element, ElementKind, SurfaceRole};
use crate::engine::display_list::RectPrimitive;
use crate::id::Key;
use crate::layouts::{Align, Insets, Justify, LayoutNode, Length};
use crate::painter::{NodeCtx, Painter, corner_radius, has_area};

pub use crate::components::kinds::modal::Placement;

/// Experimental: Describes a focus-trapping overlay; build it with the builders then pass it to [`Element::modal`].
///
/// See the module documentation for structure and behavior.
#[derive(Debug, Clone, PartialEq)]
pub struct Modal<Msg> {
    content: Box<Element<Msg>>,
    on_dismiss: Option<Msg>,
    placement: Placement,
    width: Option<Length>,
    scrim: bool,
    initial_focus: Option<Key>,
}

impl<Msg> Modal<Msg> {
    /// Experimental: Modal with `content`: center of the overlay area, with scrim, no `on_dismiss`, width follows
    /// content.
    pub fn new(content: Element<Msg>) -> Self {
        Self {
            content: Box::new(content),
            on_dismiss: None,
            placement: Placement::Center,
            width: None,
            scrim: true,
            initial_focus: None,
        }
    }

    /// Experimental: Message emitted when the user clicks the scrim or presses Esc.
    #[must_use]
    pub fn on_dismiss(mut self, m: Msg) -> Self {
        self.on_dismiss = Some(m);
        self
    }

    /// Experimental: Position of the content (default [`Placement::Center`]).
    #[must_use]
    pub fn placement(mut self, p: Placement) -> Self {
        self.placement = p;
        self
    }

    /// Experimental: Width of the content. Calling this replaces the width the content sets itself; without it the
    /// content's width is kept (`Hug` if it sets none).
    #[must_use]
    pub fn width(mut self, w: Length) -> Self {
        self.width = Some(w);
        self
    }

    /// Experimental: Whether to paint the `scrim` dimming background (on by default). The overlay blocks what is
    /// underneath in both cases.
    #[must_use]
    pub fn scrim(mut self, yes: bool) -> Self {
        self.scrim = yes;
        self
    }

    /// Experimental: Key of the widget (in the content) that receives focus when the modal opens.
    ///
    /// The key is looked up **only in this modal's own subtree** (a widget with the same key in the background or in
    /// another modal never matches). Keys only need to be unique among children of the same parent, so a modal may have
    /// several focusable widgets with the same key; then the **shallowest** match (fewest ancestors) is chosen, and at
    /// equal depth the **earliest** in tree order. To target precisely, give it a key unique within the modal. With no
    /// match (or a match that is not focusable) focus goes to the first focusable widget of the modal.
    #[must_use]
    pub fn initial_focus(mut self, key: impl Into<Key>) -> Self {
        self.initial_focus = Some(key.into());
        self
    }
}

impl<Msg> Element<Msg> {
    /// Experimental: Focus-trapping overlay (see [`Modal`] and the documentation of module `widgets::modal`). Make it
    /// the **last** child of a `Stack` (usually the root).
    pub fn modal(m: Modal<Msg>) -> Self {
        let Modal {
            content,
            on_dismiss,
            placement,
            width,
            scrim,
            initial_focus,
        } = m;
        let content = match width {
            Some(w) => content.width(w),
            None => *content,
        };
        let overlay = Self::new(ElementKind::Modal {
            on_dismiss,
            placement,
            scrim,
            initial_focus,
        })
        .with_child(content)
        .fill()
        .align(Align::Center);
        match placement {
            Placement::Center => overlay.justify(Justify::Center),
            Placement::TopCenter { offset } => overlay
                .justify(Justify::Start)
                .padding(Insets::new(offset, 0.0, 0.0, 0.0)),
        }
    }
}

/// Vẽ lớp phủ (`Modal`, và `Popup` với `scrim` là `false`): scrim phủ `ctx.node.rect`, rồi khung của nội dung (`content`: nút
/// layout của con đầu, nếu có), bo `radius` khi phần tử không đặt bán kính.
/// Trả về vai trò nền của khung để làm nền gần nhất của nội dung (`None` nếu không vẽ khung). Vô hiệu: mọi màu
/// (scrim, nền, viền) mờ theo `Painter::fade`; vai trò nền trả về vẫn là vai trò gốc (như `panel::paint_surface`).
pub(crate) fn paint(
    painter: &mut Painter<'_>,
    ctx: &NodeCtx<'_>,
    scrim: bool,
    radius: f32,
    content: Option<&LayoutNode>,
) -> Option<SurfaceRole> {
    let theme = painter.theme;
    let disabled = ctx.style.disabled;
    if scrim && has_area(ctx.node.rect) {
        painter.rect(RectPrimitive::new(
            ctx.node.rect,
            painter.fade(theme.colors.scrim, disabled),
        ));
    }
    let content = content.filter(|c| has_area(c.rect))?;
    let surface = match painter.surface_of(ctx.style) {
        SurfaceRole::None => SurfaceRole::Surface,
        role => role,
    };
    let fill = painter.fade(painter.surface_color(surface)?, disabled);
    let border = painter
        .border_of(match painter.border_role(ctx.style) {
            BorderRole::None => BorderRole::Outline,
            role => role,
        })
        .map(|(width, color)| (width, painter.fade(color, disabled)));
    let mut frame =
        RectPrimitive::new(content.rect, fill).rounded(corner_radius(ctx.style, radius));
    if let Some((width, color)) = border {
        frame = frame.bordered(width, color);
    }
    painter.frame(ctx, frame);
    Some(surface)
}
