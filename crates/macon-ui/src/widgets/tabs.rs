//! Tab bar ([`TabBar`], U-TABS): description, geometry, painting and pure event logic.
//!
//! `TabBar` is **one** leaf element of the tree ([`ElementKind::TabBar`]):
//! tabs are not separate `WidgetId`s but subregions computed by [`TabStrip`] from the bar's rectangle. The geometry
//! shared by painting and hit-test is therefore in **one** place ([`TabStrip::compute`]).
//!
//! # Geometry
//!
//! - As tall as `controls.tab_bar_height` (the layout height floor); default width `Length::Fill(1.0)` (set by
//!   [`Element::tab_bar`]). A `Hug` width gives a bar of width 0 because a leaf has no natural size: use `Fill` or
//!   `Fixed`.
//! - Each tab is `clamp(bar_width / tab_count, min_width, max_width)` wide. When `tab_count × min_width` exceeds the
//!   bar width, tabs keep `min_width` and the bar **scrolls horizontally**: two buttons ◂ / ▸
//!   (`controls.min_target` = 24 dp wide, as tall as the bar) sit at both ends, the middle is the tab strip; a bar
//!   narrower than `3 × min_target` has no scroll buttons (the tab strip is the whole bar, scrolled by wheel and
//!   keyboard). The scroll offset is the node's `WidgetState::scroll_offset` (dp, horizontal), always clamped to
//!   `[0, max_scroll]` when used.
//! - The selected tab is brought into view ([`TabStrip::reveal`]): visible **entirely** when the tab strip is at least
//!   one tab wide (an overflowing bar at least `min_width + 2 × min_target` wide, 144 dp with defaults); if the strip
//!   is narrower, the tab's left edge is aligned with the strip's left edge (the start shows: badge then label).
//! - Only tabs intersecting the tab strip are painted and searched on hit-test (O(number of visible tabs), not
//!   O(number of tabs)).
//! - Every tab edge lies on the pixel grid; two adjacent tabs share an edge (no gap, no overlap).
//!
//! # Painting
//!
//! | Part | Painting |
//! |---|---|
//! | bar background | `surface_variant` |
//! | selected tab | `surface` background **and** a 2 dp `primary` underline (not just a color difference); text `on_surface` |
//! | other tabs | transparent, text `text_secondary`; with an `on_surface` hover layer when reported hovered |
//! | status badge | icon (`StatusBadge::icon`) and short text (if any) in the same color `StatusBadge::color`; **clipped** to the tab's own badge area (from the tab's left edge to the close button's left edge, or the inner right margin if not closable; ∩ tab strip ∩ ancestor clip): a long badge or narrow tab is clipped, not shrunk, does not intrude into the next tab or the close button; an empty area paints nothing |
//! | close button | `Icon::Close`, shown only on the selected or hovered tab, when it lies entirely within the visible part of **that** tab (tab ∩ tab strip ∩ ancestor clip; a tab too narrow has no button, the button does not shrink) ([`TabBar::close_visible`], hit-test uses the same frame); the hit area is the whole button, ≥ 24×24 dp, not intersecting another tab's hit area |
//! | scroll buttons | glyph ◂ / ▸ `text_secondary`; a button at an end that cannot scroll further, or clipped by an ancestor's clip, is **not painted** and cannot be clicked |
//!
//! Labels have no "…" mark: paint has no text measurements, so a long label is **clipped** to the tab's label area
//! (clip). The vertical position of text and the width of the badge rely on nominal measurements
//! (`FixedAdvanceMeasure` 0.5 em, 1.25 em tall), which may be off by about 1 dp from real text; more accurate when
//! `PaintInput` carries a real `TextMeasure`.
//!
//! # Events
//!
//! Event logic is pure functions on [`TabBar`]: [`TabBar::hit_test`], [`TabBar::click`], [`TabBar::key`],
//! [`TabBar::wheel`]; the result is [`TabResponse`]. `UiApp` plugs them into U6's event flow (section "Thanh tab" in
//! the docs of `dispatch`): per-tab hover (`WidgetState::hover_part`), primary and middle button clicks, wheel,
//! keyboard when the bar has focus, and bringing the selected tab into view when the selection changes.
//!
//! # Painted frame
//!
//! Everything the pointer can click on the bar is read from **one** structure, `TabFrame` (crate-internal): each tab's
//! hit area clipped to the tab strip **and** the effective clip (both directions), the tab's key, the "close button
//! painted" flag, the two painted scroll buttons, the frame's hovered tab and selected tab. Painting builds it and
//! paints from it; `UiApp` keeps exactly the frame the last paint used and replaces it only when painting a new frame
//! (not when the pointer moves). Press, release, middle button and hovered tab in `dispatch` read **that very** frame,
//! so what the user clicks is always what is currently on screen (Codex tabs-r1 #1, tabs-r2 #3, tabs-r3 #1, #2). The
//! pure functions [`TabBar::hit_test`], [`TabBar::click`] and [`TabBar::close_visible`] build the same structure from
//! a [`TabStrip`] (a bar not clipped by ancestors).
//!
//! Keyboard (roving focus: the focused tab **is** the selected tab, so there is no separate focus state): ←/→ move to
//! the previous/next tab and select it immediately (wrapping, like the WAI-ARIA tablist pattern); Home/End; Delete
//! closes the selected tab if closable; Enter/Space selects the current tab. Chords with Ctrl/Alt/Logo are not handled
//! (reserved for application shortcuts, for example `Ctrl+Tab`).

use crate::components::kinds::tabs::{DEFAULT_MAX_WIDTH, DEFAULT_MIN_WIDTH};
use crate::components::{Element, ElementKind, TextRole};
use crate::engine::display_list::{DisplayList, Primitive, RectPrimitive, TextPrimitive};
use crate::engine::geometry::{Color, Point, Rect, Size};
use crate::engine::input::{Key, Modifiers, NamedKey, PointerButton, ScrollDelta};
use crate::engine::text::TextStyle;
use crate::icons::Icon;
use crate::id::Key as TabKey;
use crate::id::WidgetId;
use crate::layout_types::intersect;
use crate::layouts::{FixedAdvanceMeasure, Length, TextMeasure, snap_to_pixel};
use crate::painter::{NodeCtx, Painter, has_area, scale_alpha};
use crate::runtime::WidgetState;
use crate::themes::Theme;
use core::ops::Range;

pub use crate::components::kinds::tabs::{StatusBadge, Tab, TabBar};

/// Vùng bấm tối thiểu (dp) khi theme không hợp lệ (WCAG 2.5.8).
const FALLBACK_MIN_TARGET: f32 = 24.0;
/// Bề dày vạch dưới của tab đang chọn (dp).
const INDICATOR_DP: f32 = 2.0;
/// Số dp mỗi "dòng" của con lăn khi cuộn ngang.
const WHEEL_LINE_DP: f32 = 48.0;
/// Glyph nút cuộn sang trái (◂); `Icon` chưa có biến thể này.
const PREV_GLYPH: &str = "\u{25C2}";
/// Glyph dự phòng của nút cuộn sang phải (▸) nếu `Icon::ChevronRight` không có glyph.
const NEXT_GLYPH_FALLBACK: &str = "\u{25B8}";
/// Tỉ lệ cỡ chữ của glyph nút cuộn so với cạnh hộp (cùng tỉ lệ với `icons`).
const GLYPH_RATIO: f32 = 0.75;
/// Sai số so sánh vị trí cuộn (dp).
const SCROLL_EPS: f32 = 1.0e-3;

impl<Msg> TabBar<Msg> {
    /// Experimental: Whether the close button of tab `index` is **shown** (bar not clipped by ancestors): the tab is
    /// closable, selected or pointed at (`hovered`), and the button lies entirely within the visible part of **that**
    /// tab (tab ∩ tab strip of `strip`): a tab narrower than the button plus `spacing.xs` has no close button (the
    /// button does not shrink below `min_target`). It is the "close button painted" flag of the frame computed from
    /// `strip` (the same structure painting and hit-test use, see "Painted frame" at the top of the module): when the
    /// button is not shown, a primary click on its place is a click on the tab body (select). Closing with Delete
    /// (selected tab) and middle click do not depend on this condition.
    pub fn close_visible(&self, strip: &TabStrip, index: usize, hovered: Option<usize>) -> bool {
        TabFrame::from_strip(self, strip.clone(), None, strip.scroll, hovered)
            .tab(index)
            .is_some_and(|t| t.close.is_some())
    }

    /// Experimental: The bar's geometry when painted in `rect` with scroll offset `scroll_offset` (see
    /// [`TabStrip::compute`]).
    pub fn strip(&self, rect: Rect, scroll_offset: f32, theme: &Theme, scale: f32) -> TabStrip {
        TabStrip::compute(
            rect,
            self.tabs.len(),
            self.min_width,
            self.max_width,
            scroll_offset,
            theme,
            scale,
        )
    }
}

impl<Msg> Element<Msg> {
    /// Experimental: A tab bar. Default width `Length::Fill(1.0)`; height is
    /// `controls.tab_bar_height`.
    pub fn tab_bar(t: TabBar<Msg>) -> Self {
        Self::new(ElementKind::TabBar(t)).width(Length::Fill(1.0))
    }
}

/// Experimental: The clickable area of the tab bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum TabHit {
    /// Body of the `n`th tab (select).
    Tab(usize),
    /// Close button of the `n`th tab (only when the tab is closable).
    Close(usize),
    /// The ◂ button (only when it can scroll left).
    ScrollPrev,
    /// The ▸ button (only when it can scroll right).
    ScrollNext,
}

/// Đích của một lần nhấn nút chính trên thanh tab: như [`TabHit`] nhưng tab được nhận diện theo **khoá**
/// ([`Tab::key`]), không theo chỉ số. Giữa lần nhấn và lần nhả app có thể dựng lại thanh với tab chèn, xoá hay đổi
/// chỗ; khi đó chỉ số cũ trỏ sang một tab khác.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum TabTarget {
    /// Thân tab có khoá này.
    Tab(TabKey),
    /// Nút đóng của tab có khoá này.
    Close(TabKey),
    /// Nút ◂.
    ScrollPrev,
    /// Nút ▸.
    ScrollNext,
}

/// Experimental: The result of handling an event on the tab bar.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum TabResponse<Msg> {
    /// Not handled: the event goes on to other widgets.
    Ignored,
    /// Select tab `index`: the app receives `msg` (the tab's `on_select`). It should scroll to that tab with
    /// [`TabStrip::reveal`].
    Select {
        /// Tab index.
        index: usize,
        /// The emitted message.
        msg: Msg,
    },
    /// Close tab `index`: the app receives `msg` (the tab's `on_close`), not `on_select`.
    Close {
        /// Tab index.
        index: usize,
        /// The emitted message.
        msg: Msg,
    },
    /// Change the scroll offset to this value (dp, already clamped): write it into `WidgetState::scroll_offset`.
    Scroll(f32),
}

impl<Msg: Clone> TabBar<Msg> {
    /// Experimental: The hit area at `position` (dp, same coordinate system as `strip`). `None` if outside the bar, in
    /// empty space, or on an unusable scroll button. `hovered` is the tab being painted in the hover state (as in
    /// painting): [`TabHit::Close`] only when the close button is shown ([`TabBar::close_visible`]). Computed on the
    /// frame of `strip` (bar not clipped by ancestors), the same structure `UiApp` paints and hit-tests.
    pub fn hit_test(
        &self,
        strip: &TabStrip,
        position: Point,
        hovered: Option<usize>,
    ) -> Option<TabHit> {
        if !strip.bar.contains(position) {
            return None;
        }
        TabFrame::from_strip(self, strip.clone(), None, strip.scroll, hovered).hit(position)
    }

    /// Experimental: A complete click (press then release at the same position) with `button` at `position`;
    /// `hovered` as in [`TabBar::hit_test`].
    ///
    /// - Primary button: tab body → select; shown close button → close (no select); scroll button → scroll one tab.
    /// - Middle button: close the tab under the pointer if closable (even when pointing at the close button's place,
    ///   shown or not).
    /// - Other buttons: not handled.
    pub fn click(
        &self,
        strip: &TabStrip,
        position: Point,
        button: PointerButton,
        hovered: Option<usize>,
    ) -> TabResponse<Msg> {
        if !strip.bar.contains(position) {
            return TabResponse::Ignored;
        }
        let frame = TabFrame::from_strip(self, strip.clone(), None, strip.scroll, hovered);
        match button {
            PointerButton::Primary => frame
                .hit(position)
                .map_or(TabResponse::Ignored, |hit| self.respond(hit, strip)),
            PointerButton::Middle => frame
                .tab_at(position)
                .map_or(TabResponse::Ignored, |t| self.close(t.index)),
            _ => TabResponse::Ignored,
        }
    }

    /// Experimental: A key pressed while the bar has focus (see "Events" at the top of the module). Only use for press
    /// events (not for releases).
    pub fn key(&self, key: &Key, modifiers: &Modifiers) -> TabResponse<Msg> {
        if modifiers.ctrl || modifiers.alt || modifiers.logo || self.tabs.is_empty() {
            return TabResponse::Ignored;
        }
        let count = self.tabs.len();
        let current = self.selected_index();
        let target = match key {
            Key::Named(NamedKey::ArrowRight) => Some(current.map_or(0, |i| (i + 1) % count)),
            Key::Named(NamedKey::ArrowLeft) => {
                Some(current.map_or(count - 1, |i| (i + count - 1) % count))
            }
            Key::Named(NamedKey::Home) => Some(0),
            Key::Named(NamedKey::End) => Some(count - 1),
            Key::Named(NamedKey::Enter | NamedKey::Space) => return self.activate_current(current),
            Key::Character(s) if s == " " => return self.activate_current(current),
            Key::Named(NamedKey::Delete) => {
                return current.map_or(TabResponse::Ignored, |i| self.close(i));
            }
            _ => None,
        };
        target.map_or(TabResponse::Ignored, |i| self.select(i))
    }

    /// Experimental: The wheel over the bar. The horizontal axis (`x`) has the same direction as `scroll_row` (`x > 0`
    /// toward the start, per winit); the vertical wheel (`y`) also scrolls horizontally (`y < 0`, that is scrolling
    /// down, goes right). If it cannot scroll (no overflow, or already at an end) it is `Ignored` so the event goes on.
    pub fn wheel(&self, strip: &TabStrip, delta: ScrollDelta) -> TabResponse<Msg> {
        let (x, y, unit) = match delta {
            ScrollDelta::Lines { x, y } => (x, y, WHEEL_LINE_DP),
            ScrollDelta::Points { x, y } => (x, y, 1.0),
        };
        let amount = if x.is_finite() && x != 0.0 {
            -x
        } else if y.is_finite() {
            -y
        } else {
            0.0
        };
        if !strip.overflow || amount == 0.0 {
            return TabResponse::Ignored;
        }
        // f64: `f32::MAX × 48` không tràn thành vô cực (vô cực sẽ bị kẹp sai hướng).
        scroll_to(
            strip,
            f64::from(strip.scroll) + f64::from(amount) * f64::from(unit),
        )
    }

    /// Kết quả của cú nhấp nút chính vào vùng `hit` của một khung đã vẽ: chọn, đóng, hay cuộn một tab từ độ lệch của
    /// `strip` (độ lệch **hiện hành**, để hai cú nhấp ▸ trước một khung mới vẫn cộng dồn).
    pub(crate) fn respond(&self, hit: TabHit, strip: &TabStrip) -> TabResponse<Msg> {
        let step = f64::from(strip.tab_width);
        match hit {
            TabHit::Tab(index) => self.select(index),
            TabHit::Close(index) => self.close(index),
            TabHit::ScrollPrev => scroll_to(strip, f64::from(strip.scroll) - step),
            TabHit::ScrollNext => scroll_to(strip, f64::from(strip.scroll) + step),
        }
    }

    /// Thông điệp đóng của tab `index` nếu tab đó còn có khoá `key` (nút giữa).
    pub(crate) fn close_keyed(&self, index: usize, key: &TabKey) -> TabResponse<Msg> {
        if self.tabs.get(index).is_some_and(|t| t.key == *key) {
            self.close(index)
        } else {
            TabResponse::Ignored
        }
    }

    fn select(&self, index: usize) -> TabResponse<Msg> {
        self.tabs
            .get(index)
            .map_or(TabResponse::Ignored, |t| TabResponse::Select {
                index,
                msg: t.on_select.clone(),
            })
    }

    fn close(&self, index: usize) -> TabResponse<Msg> {
        self.tabs
            .get(index)
            .and_then(|t| t.on_close.clone())
            .map_or(TabResponse::Ignored, |msg| TabResponse::Close {
                index,
                msg,
            })
    }

    fn activate_current(&self, current: Option<usize>) -> TabResponse<Msg> {
        current.map_or(TabResponse::Ignored, |i| self.select(i))
    }
}

/// Tab đang được vẽ ở trạng thái hover theo state của thanh: `hover_part` khi thanh đang hover. `UiApp` ghi
/// `hover_part` **một lần mỗi khung**, ngay trước khi vẽ (`dispatch::commit_hover`), nên giá trị này là hover của khung
/// đang vẽ; dispatch không đọc nó mà đọc `TabFrame` đã vẽ.
pub(crate) fn painted_hover(state: Option<&WidgetState>) -> Option<usize> {
    state.filter(|s| s.hovered).and_then(|s| s.hover_part)
}

/// `Scroll(offset)` với `offset` kẹp vào `[0, max_scroll]`; `Ignored` nếu không đổi. `wanted` là f64 hữu hạn
/// (độ lệch f32 cộng một bước f32), kẹp **trước** khi đổi về f32 nên bước rất lớn vẫn đi đúng hướng.
fn scroll_to<Msg>(strip: &TabStrip, wanted: f64) -> TabResponse<Msg> {
    let max = f64::from(strip.max_scroll);
    let next = if wanted.is_nan() || wanted <= 0.0 {
        0.0
    } else if wanted >= max {
        strip.max_scroll
    } else {
        wanted as f32
    };
    if (next - strip.scroll).abs() <= SCROLL_EPS {
        TabResponse::Ignored
    } else {
        TabResponse::Scroll(next)
    }
}

fn finite(v: f32) -> f32 {
    if v.is_finite() { v } else { 0.0 }
}

/// Giá trị dương hữu hạn, ngược lại `fallback`.
fn positive_or(v: f32, fallback: f32) -> f32 {
    if v.is_finite() && v > 0.0 {
        v
    } else {
        fallback
    }
}

/// Đo danh nghĩa (0,5 em mỗi ký tự, cao 1,25 em): paint chưa có số đo chữ thật.
pub(crate) fn nominal(text: &str, style: &TextStyle) -> Size {
    FixedAdvanceMeasure::new(0.5).measure(text, style)
}

/// Experimental: The tab bar geometry in a given rectangle: the **only** source for painting and hit-test.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct TabStrip {
    bar: Rect,
    strip: Rect,
    tab_width: f32,
    scroll: f32,
    max_scroll: f32,
    overflow: bool,
    /// Có hai nút cuộn (tràn **và** đủ chỗ, xem [`TabStrip::compute`]).
    buttons: bool,
    count: usize,
    button_width: f32,
    pad: f32,
    gap: f32,
    icon: f32,
    close_side: f32,
    scale: f32,
    text: TextStyle,
}

/// Các ô bên trong một tab (toạ độ dp tuyệt đối).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TabSlots {
    pub(crate) icon: Option<Rect>,
    pub(crate) badge_text: Option<Point>,
    /// Vùng được vẽ của huy hiệu (icon và chữ): từ mép trái của **chính** tab tới mép trái nút đóng (hoặc tới lề
    /// phải trong của tab nếu không đóng được), cao bằng tab. Huy hiệu quá dài bị cắt ở đây, không lấn sang tab
    /// kế hay vùng nút đóng (Codex tabs-r5 #1).
    pub(crate) badge: Rect,
    pub(crate) label: Rect,
}

impl TabStrip {
    /// Experimental: Compute the geometry for `count` tabs in `bar` (the node's rectangle, dp), tab width within
    /// `[min_width, max_width]` and scroll offset `scroll_offset` (clamped). Does not panic on any input.
    ///
    /// On overflow, the two scroll buttons (each `min_target` wide) exist only if the bar is at least
    /// `3 × min_target` wide, that is a tab strip of at least `min_target` remains; so the two buttons never overlap.
    /// A narrower bar has no scroll buttons: the tab strip is the whole bar, scrolled by wheel and keyboard (selecting
    /// a tab brings it into view).
    pub fn compute(
        bar: Rect,
        count: usize,
        min_width: f32,
        max_width: f32,
        scroll_offset: f32,
        theme: &Theme,
        scale: f32,
    ) -> Self {
        let controls = &theme.controls;
        let min_target = positive_or(controls.min_target, FALLBACK_MIN_TARGET);
        let bar = Rect::new(
            Point::new(finite(bar.origin.x), finite(bar.origin.y)),
            Size::new(
                finite(bar.size.width).max(0.0),
                finite(bar.size.height).max(0.0),
            ),
        );
        let min_w = positive_or(min_width, DEFAULT_MIN_WIDTH).max(min_target);
        let max_w = positive_or(max_width, DEFAULT_MAX_WIDTH).max(min_w);
        let width = bar.size.width;
        let overflow = count as f32 * min_w > width + SCROLL_EPS;
        let buttons = overflow && width + SCROLL_EPS >= 3.0 * min_target;
        let (strip, tab_width, max_scroll) = if count == 0 {
            (bar, 0.0, 0.0)
        } else if overflow {
            let inset = if buttons { min_target } else { 0.0 };
            let strip_w = (width - 2.0 * inset).max(0.0);
            let strip = Rect::new(
                Point::new(bar.origin.x + inset, bar.origin.y),
                Size::new(strip_w, bar.size.height),
            );
            // Luôn hữu hạn (rất nhiều tab rất rộng cho tích vô cực): độ lệch cuộn đã kẹp cũng hữu hạn.
            let max_scroll = (count as f32 * min_w - strip_w).clamp(0.0, f32::MAX);
            (strip, min_w, max_scroll)
        } else {
            (bar, (width / count as f32).clamp(min_w, max_w), 0.0)
        };
        let close_side = positive_or(controls.tab_close_size, min_target)
            .max(min_target)
            .min(bar.size.height.max(min_target));
        let mut out = Self {
            bar,
            strip,
            tab_width,
            scroll: 0.0,
            max_scroll,
            overflow,
            buttons,
            count,
            button_width: min_target,
            pad: finite(theme.spacing.sm).max(0.0),
            gap: finite(theme.spacing.xs).max(0.0),
            icon: positive_or(controls.icon_size, 16.0),
            close_side,
            scale,
            text: theme.typography.style_for(TextRole::Body),
        };
        out.scroll = out.clamp_scroll(scroll_offset);
        out
    }

    /// Experimental: The rectangle of the whole bar.
    pub fn bar(&self) -> Rect {
        self.bar
    }

    /// Experimental: The strip holding the tabs (the bar minus the two scroll buttons on overflow).
    pub fn strip_rect(&self) -> Rect {
        self.strip
    }

    /// Experimental: Width of one tab (dp).
    pub fn tab_width(&self) -> f32 {
        self.tab_width
    }

    /// Experimental: The effective scroll offset (clamped).
    pub fn scroll(&self) -> f32 {
        self.scroll
    }

    /// Experimental: The maximum scroll offset.
    pub fn max_scroll(&self) -> f32 {
        self.max_scroll
    }

    /// Experimental: Whether the tabs overflow (must scroll, with ◂ ▸ buttons).
    pub fn overflow(&self) -> bool {
        self.overflow
    }

    /// Experimental: Whether there are two scroll buttons ◂ ▸: overflow **and** the bar is at least `3 × min_target`
    /// wide (see [`TabStrip::compute`]).
    pub fn has_scroll_buttons(&self) -> bool {
        self.buttons
    }

    /// Experimental: Number of tabs.
    pub fn count(&self) -> usize {
        self.count
    }

    /// Experimental: Clamp `offset` to `[0, max_scroll]` by direction: `+∞` becomes `max_scroll`, `-∞` becomes 0,
    /// `NaN` becomes 0.
    pub fn clamp_scroll(&self, offset: f32) -> f32 {
        if offset.is_nan() {
            0.0
        } else {
            offset.max(0.0).min(self.max_scroll)
        }
    }

    /// Experimental: Whether it can scroll left.
    pub fn can_scroll_prev(&self) -> bool {
        self.overflow && self.scroll > SCROLL_EPS
    }

    /// Experimental: Whether it can scroll right.
    pub fn can_scroll_next(&self) -> bool {
        self.overflow && self.scroll < self.max_scroll - SCROLL_EPS
    }

    /// Experimental: The ◂ button; empty (size 0, containing no point) when there are no scroll buttons
    /// ([`has_scroll_buttons`](Self::has_scroll_buttons)).
    pub fn prev_button(&self) -> Rect {
        if !self.buttons {
            return self.empty_rect();
        }
        Rect::new(
            self.bar.origin,
            Size::new(self.button_width, self.bar.size.height),
        )
    }

    /// Experimental: The ▸ button; empty when there are no scroll buttons.
    pub fn next_button(&self) -> Rect {
        if !self.buttons {
            return self.empty_rect();
        }
        let w = self.button_width;
        Rect::new(
            Point::new(
                self.bar.origin.x + self.bar.size.width - w,
                self.bar.origin.y,
            ),
            Size::new(w, self.bar.size.height),
        )
    }

    /// Hình chữ nhật rỗng ở đầu dải tab (kết quả của chỉ số ngoài phạm vi, nút không có).
    fn empty_rect(&self) -> Rect {
        Rect::new(
            Point::new(self.strip.origin.x, self.bar.origin.y),
            Size::new(0.0, 0.0),
        )
    }

    fn snap(&self, v: f32) -> f32 {
        snap_to_pixel(v, self.scale)
    }

    /// Experimental: The rectangle of tab `index` (may lie outside the tab strip while scrolled: the painter must clip
    /// to [`strip_rect`](Self::strip_rect)). `index >= count` (including `usize::MAX`) gives an **empty** rectangle
    /// (size 0, containing no point).
    pub fn tab_rect(&self, index: usize) -> Rect {
        if index >= self.count {
            return self.empty_rect();
        }
        // Tính trên f32 (không `index + 1` trên usize): chỉ số đã nhỏ hơn `count` nên không tràn.
        let i = index as f32;
        let left = self.strip.origin.x + i * self.tab_width - self.scroll;
        let right = self.strip.origin.x + (i + 1.0) * self.tab_width - self.scroll;
        let (x0, x1) = (self.snap(left), self.snap(right));
        Rect::new(
            Point::new(x0, self.bar.origin.y),
            Size::new((x1 - x0).max(0.0), self.bar.size.height),
        )
    }

    /// Experimental: Index of the tab whose body contains `position`, considering only **within the tab strip** (tab
    /// parts scrolled out of the strip or under a scroll button do not receive clicks). `None` on a scroll button,
    /// empty space or outside the bar. O(1).
    pub fn tab_at(&self, position: Point) -> Option<usize> {
        if !self.strip.contains(position) || self.tab_width <= 0.0 || self.count == 0 {
            return None;
        }
        let guess = ((position.x - self.strip.origin.x + self.scroll) / self.tab_width).floor();
        let guess = if guess.is_finite() && guess >= 0.0 {
            (guess as usize).min(self.count - 1)
        } else {
            0
        };
        // Cạnh tab đã snap có thể lệch khỏi phép chia thuần tới 1 pixel: xét cả hai lân cận.
        [Some(guess), guess.checked_sub(1), guess.checked_add(1)]
            .into_iter()
            .flatten()
            .filter(|&i| i < self.count)
            .find(|&i| self.tab_rect(i).contains(position))
    }

    /// Cùng hình học với độ lệch cuộn `offset` (được kẹp): dùng khi độ lệch của state đã đổi sau khung đã vẽ
    /// (con lăn, nút cuộn) để các bước cuộn liên tiếp trước khung kế tiếp vẫn cộng dồn.
    pub(crate) fn rescrolled(&self, offset: f32) -> Self {
        let mut out = self.clone();
        out.scroll = out.clamp_scroll(offset);
        out
    }

    /// Experimental: Close button of tab `index`: a square of side `controls.tab_close_size` (no smaller than
    /// `min_target`), against the tab's right edge, vertically centred. Empty if `index >= count`.
    ///
    /// This is where the button is **placed**, not yet a hit area: a tab narrower than the button side plus
    /// `spacing.xs` (for example `tab_width(24, 24)` with a 28 dp button) gives a rectangle spilling out of the tab.
    /// The button is only shown and clickable when it lies entirely within the visible part of that tab
    /// ([`TabBar::close_visible`]).
    pub fn close_rect(&self, index: usize) -> Rect {
        if index >= self.count {
            return self.empty_rect();
        }
        let tab = self.tab_rect(index);
        let side = self.close_side;
        let x1 = self.snap(tab.origin.x + tab.size.width - self.gap);
        let x0 = self.snap(x1 - side);
        let y0 = self.snap(tab.origin.y + (tab.size.height - side) / 2.0);
        let y1 = self.snap(tab.origin.y + (tab.size.height + side) / 2.0);
        Rect::new(
            Point::new(x0, y0),
            Size::new((x1 - x0).max(0.0), (y1 - y0).max(0.0)),
        )
    }

    /// Experimental: Indices of the tabs intersecting the tab strip (only these are painted).
    pub fn visible_range(&self) -> Range<usize> {
        if self.count == 0 || self.tab_width <= 0.0 || self.strip.size.width <= 0.0 {
            return 0..0;
        }
        let first = (self.scroll / self.tab_width).floor().max(0.0) as usize;
        let last = ((self.scroll + self.strip.size.width) / self.tab_width)
            .ceil()
            .max(0.0) as usize;
        first.min(self.count)..last.saturating_add(1).min(self.count)
    }

    /// Experimental: The scroll offset that brings tab `index` into view. Call after selecting a tab by keyboard or
    /// when the app changes the selected tab.
    ///
    /// - Tab strip at least one tab wide: the **smallest** offset that brings the tab entirely into the strip
    ///   (unchanged if already fully visible). On overflow this needs a bar at least `min_width + 2 × min_target` wide
    ///   (144 dp with defaults) when there are scroll buttons.
    /// - Tab strip narrower than one tab (bar narrower than the above): no position shows the whole tab, so the tab's
    ///   left edge is aligned with the strip's left edge: the start of the tab (inner padding, badge then label)
    ///   shows. The value does not depend on the current offset.
    ///
    /// Always idempotent: applying the result and calling again for the same tab changes nothing
    /// (`reveal(reveal(x)) == reveal(x)`).
    pub fn reveal(&self, index: usize) -> f32 {
        if !self.overflow || index >= self.count {
            return self.scroll;
        }
        let left = index as f32 * self.tab_width;
        let right = left + self.tab_width;
        let view = self.strip.size.width;
        let wanted = if self.tab_width > view + SCROLL_EPS || left < self.scroll - SCROLL_EPS {
            left
        } else if right > self.scroll + view + SCROLL_EPS {
            right - view
        } else {
            self.scroll
        };
        self.clamp_scroll(wanted)
    }

    /// Các ô bên trong tab `index` có nhãn/huy hiệu như `tab`.
    pub(crate) fn slots<Msg>(&self, index: usize, tab: &Tab<Msg>) -> TabSlots {
        let rect = self.tab_rect(index);
        let mut cursor = rect.origin.x + self.pad;
        let mut icon = None;
        let mut badge_text = None;
        if let Some(status) = &tab.status {
            let top = self.snap(rect.origin.y + (rect.size.height - self.icon) / 2.0);
            let left = self.snap(cursor);
            icon = Some(Rect::new(
                Point::new(left, top),
                Size::new(self.icon, self.icon),
            ));
            cursor = left + self.icon + self.gap;
            if let Some(text) = &status.text {
                let measured = nominal(text, &self.text);
                badge_text = Some(Point::new(
                    self.snap(cursor),
                    self.snap(rect.origin.y + (rect.size.height - measured.height) / 2.0),
                ));
                cursor += measured.width + self.gap;
            }
        }
        let close = tab.on_close.is_some().then(|| self.close_rect(index));
        let right = close.map_or(rect.origin.x + rect.size.width - self.pad, |c| {
            c.origin.x - self.gap
        });
        let left = self.snap(cursor);
        let label = Rect::new(
            Point::new(left, rect.origin.y),
            Size::new((self.snap(right) - left).max(0.0), rect.size.height),
        );
        let badge_left = rect.origin.x;
        let badge = Rect::new(
            Point::new(badge_left, rect.origin.y),
            Size::new((self.snap(right) - badge_left).max(0.0), rect.size.height),
        );
        TabSlots {
            icon,
            badge_text,
            badge,
            label,
        }
    }
}

/// Một tab của `TabFrame`: khoá, phần thân thấy được và nút đóng **đã vẽ**.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FrameTab {
    /// Chỉ số trong `TabBar::tabs` của **cùng** cây đã vẽ.
    pub(crate) index: usize,
    /// Khoá của tab ([`Tab::key`]): đích của lần nhấn được nhận diện bằng nó, không bằng chỉ số.
    pub(crate) key: TabKey,
    /// Phần thân thấy được: tab ∩ dải tab ∩ clip hiệu lực (cả hai chiều). Có thể rỗng (tab ở mép
    /// `visible_range`): khi đó không chứa điểm nào.
    pub(crate) body: Rect,
    /// Nút đóng **đã vẽ**, cũng là vùng bấm của nó: `Some` khi và chỉ khi tab đóng được, đang chọn hoặc đang hover
    /// ở khung này, và nút nằm **trọn** trong `body` của chính tab này (nên trong dải tab ∩ clip hiệu lực, cả chiều
    /// dọc: Codex tabs-r3 #2; không lấn sang tab khác: Codex tabs-r4). Luôn ⊆ `body`.
    pub(crate) close: Option<Rect>,
    /// Tab đóng được (đích của nút giữa).
    pub(crate) closable: bool,
}

/// Khung đã vẽ của **một** thanh tab: vùng bấm đã cắt theo dải tab và clip hiệu lực, khoá của từng tab, cờ "nút đóng
/// đã vẽ", hai nút cuộn đã vẽ, tab hover và tab chọn của khung. Là nguồn **duy nhất** cho:
///
/// - vẽ: `paint` vẽ nút đóng, lớp hover và nút cuộn **từ** cấu trúc này;
/// - mọi quyết định của con trỏ ở `dispatch`: lần nhấn, lần nhả, nút giữa, yêu cầu vẽ lại khi tab hover đổi, và
///   điều kiện huỷ lần nhấn khi khung mới được chốt.
///
/// `UiApp` lưu đúng các khung mà lần vẽ cuối đã dùng (`paint::paint_frames`) và chỉ thay chúng khi vẽ khung mới,
/// không phải khi `PointerMoved` (Codex tabs-r3 #1). Tính trong O(số tab thấy được).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TabFrame {
    /// Hình học (độ lệch đã kẹp) của khung.
    pub(crate) strip: TabStrip,
    /// `WidgetState::scroll_offset` (chưa kẹp) mà khung được vẽ với: `dispatch::settle_tabs` so nó với state lúc
    /// dựng khung sau để biết người dùng đã cuộn sau lần vẽ chưa.
    pub(crate) scroll_input: f32,
    /// Các tab của `strip.visible_range()`, theo thứ tự chỉ số.
    pub(crate) tabs: Vec<FrameTab>,
    /// Nút ◂ đã vẽ (dùng được và nằm trọn trong clip hiệu lực), cũng là vùng bấm của nó.
    pub(crate) prev: Option<Rect>,
    /// Nút ▸ đã vẽ.
    pub(crate) next: Option<Rect>,
    /// Tab vẽ ở trạng thái hover.
    pub(crate) hovered: Option<usize>,
    /// Chỉ số tab chọn ([`TabBar::selected_index`]).
    pub(crate) selected: Option<usize>,
    /// Khoá tab chọn ([`TabBar::selected_key`]).
    pub(crate) selected_key: Option<TabKey>,
    /// Tab chọn nằm ở chỗ [`TabStrip::reveal`] đặt nó (trong dải đã vẽ: trọn tab, hay mép trái khi dải hẹp hơn tab).
    pub(crate) selected_revealed: bool,
}

impl TabFrame {
    /// Khung của `bar` trong `rect` (layout) cắt theo `clip` (`LayoutNode::clip`, đã giao mọi tổ tiên), với độ lệch
    /// `scroll_offset` (state) và tab hover `hovered`.
    pub(crate) fn compute<Msg>(
        bar: &TabBar<Msg>,
        rect: Rect,
        clip: Option<Rect>,
        scroll_offset: f32,
        hovered: Option<usize>,
        theme: &Theme,
        scale: f32,
    ) -> Self {
        let strip = bar.strip(rect, scroll_offset, theme, scale);
        Self::from_strip(bar, strip, clip, scroll_offset, hovered)
    }

    /// Khung từ hình học `strip` đã tính.
    pub(crate) fn from_strip<Msg>(
        bar: &TabBar<Msg>,
        strip: TabStrip,
        clip: Option<Rect>,
        scroll_input: f32,
        hovered: Option<usize>,
    ) -> Self {
        // Clip hiệu lực: clip của node (đã giao mọi tổ tiên) giao thanh; dải tab cắt thêm hai nút cuộn.
        let clip = clip_to(clip, strip.bar);
        let view = intersect(strip.strip, clip);
        let selected = bar.selected_index;
        let tabs = strip
            .visible_range()
            .map_while(|index| {
                let tab = bar.tabs.get(index)?;
                let closable = tab.on_close.is_some();
                let body = intersect(strip.tab_rect(index), view);
                let close = strip.close_rect(index);
                // × chỉ hiện khi nằm trọn trong thân thấy được của **chính** tab này (tab ∩ dải ∩ clip), không chỉ
                // trong dải: tab hẹp hơn `close_side + gap` (vd. `tab_width(24, 24)`) có `close_rect` tràn sang tab
                // trước (Codex tabs-r4). Không co nút để giữ vùng bấm ≥ `min_target`. Vùng lưu là `close ∩ body`
                // nên nằm trong thân tab **chính xác** (không chỉ trong sai số của `inside`).
                let shown = closable
                    && (selected == Some(index) || hovered == Some(index))
                    && has_area(close)
                    && inside(close, body);
                Some(FrameTab {
                    index,
                    key: tab.key.clone(),
                    body,
                    close: shown.then(|| intersect(close, body)),
                    closable,
                })
            })
            .collect();
        let button = |rect: Rect, usable: bool| {
            (strip.buttons && usable && has_area(rect) && inside(rect, clip)).then_some(rect)
        };
        let prev = button(strip.prev_button(), strip.can_scroll_prev());
        let next = button(strip.next_button(), strip.can_scroll_next());
        let selected_revealed =
            selected.is_some_and(|s| (strip.reveal(s) - strip.scroll).abs() <= SCROLL_EPS);
        Self {
            tabs,
            prev,
            next,
            hovered,
            selected,
            selected_key: bar.selected_key().cloned(),
            selected_revealed,
            scroll_input,
            strip,
        }
    }

    /// Tab `index` nếu nó thuộc khung (giao dải tab).
    pub(crate) fn tab(&self, index: usize) -> Option<&FrameTab> {
        let first = self.tabs.first()?.index;
        self.tabs
            .get(index.checked_sub(first)?)
            .filter(|t| t.index == index)
    }

    /// Tab có phần thân thấy được chứa `p` (tab hover của khung kế tiếp, đích của nút giữa).
    pub(crate) fn tab_at(&self, p: Point) -> Option<&FrameTab> {
        self.tabs.iter().find(|t| t.body.contains(p))
    }

    /// Vùng bấm của khung tại `p`: nút cuộn đã vẽ, rồi nút đóng đã vẽ, rồi thân tab.
    pub(crate) fn hit(&self, p: Point) -> Option<TabHit> {
        if self.prev.is_some_and(|r| r.contains(p)) {
            return Some(TabHit::ScrollPrev);
        }
        if self.next.is_some_and(|r| r.contains(p)) {
            return Some(TabHit::ScrollNext);
        }
        if let Some(t) = self
            .tabs
            .iter()
            .find(|t| t.close.is_some_and(|c| c.contains(p)))
        {
            return Some(TabHit::Close(t.index));
        }
        self.tab_at(p).map(|t| TabHit::Tab(t.index))
    }

    /// Đích (loại vùng, **khoá** tab) của lần nhấn nút chính tại `p`.
    pub(crate) fn target_at(&self, p: Point) -> Option<TabTarget> {
        let key = |i: usize| self.tab(i).map(|t| t.key.clone());
        match self.hit(p)? {
            TabHit::Tab(i) => key(i).map(TabTarget::Tab),
            TabHit::Close(i) => key(i).map(TabTarget::Close),
            TabHit::ScrollPrev => Some(TabTarget::ScrollPrev),
            TabHit::ScrollNext => Some(TabTarget::ScrollNext),
        }
    }

    /// Khoá của tab **đóng được** có thân chứa `p` (đích của lần nhấn nút giữa).
    pub(crate) fn middle_target(&self, p: Point) -> Option<TabKey> {
        self.tab_at(p).filter(|t| t.closable).map(|t| t.key.clone())
    }

    /// Khung này còn vùng của đích `target` (cùng loại, cùng khoá, có diện tích) không. Không còn thì lần nhấn có đích
    /// đó bị huỷ khi khung được chốt.
    pub(crate) fn has(&self, target: &TabTarget) -> bool {
        match target {
            TabTarget::Tab(key) => self.tabs.iter().any(|t| t.key == *key && has_area(t.body)),
            TabTarget::Close(key) => self.tabs.iter().any(|t| t.key == *key && t.close.is_some()),
            TabTarget::ScrollPrev => self.prev.is_some(),
            TabTarget::ScrollNext => self.next.is_some(),
        }
    }

    /// Vùng của đích `target` (cùng loại, cùng khoá) chứa `p` trong khung này, nếu có: lần nhả tại `p` là cú nhấp vào
    /// vùng đó. Đích thân tab nhận cả chỗ của nút đóng của chính tab đó.
    pub(crate) fn release_at(&self, target: &TabTarget, p: Point) -> Option<TabHit> {
        match target {
            TabTarget::Tab(key) => self
                .tabs
                .iter()
                .find(|t| t.key == *key && t.body.contains(p))
                .map(|t| TabHit::Tab(t.index)),
            TabTarget::Close(key) => self
                .tabs
                .iter()
                .find(|t| t.key == *key && t.close.is_some_and(|c| c.contains(p)))
                .map(|t| TabHit::Close(t.index)),
            TabTarget::ScrollPrev => self
                .prev
                .filter(|r| r.contains(p))
                .map(|_| TabHit::ScrollPrev),
            TabTarget::ScrollNext => self
                .next
                .filter(|r| r.contains(p))
                .map(|_| TabHit::ScrollNext),
        }
    }
}

/// Các `TabFrame` của một lần vẽ, theo `WidgetId` của thanh (thường rất ít thanh: tra tuyến tính).
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct TabFrames {
    frames: Vec<(WidgetId, TabFrame)>,
}

impl TabFrames {
    /// Khung của thanh `id` ở lần vẽ này (`None` nếu thanh không được vẽ: không có trong cây, vùng rỗng).
    pub(crate) fn get(&self, id: &WidgetId) -> Option<&TabFrame> {
        self.frames.iter().find(|(i, _)| i == id).map(|(_, f)| f)
    }

    pub(crate) fn push(&mut self, id: WidgetId, frame: TabFrame) {
        self.frames.push((id, frame));
    }
}

/// `a` nằm trọn trong `b` (sai số `SCROLL_EPS`), cả hai chiều.
fn inside(a: Rect, b: Rect) -> bool {
    a.origin.x >= b.origin.x - SCROLL_EPS
        && a.origin.y >= b.origin.y - SCROLL_EPS
        && a.origin.x + a.size.width <= b.origin.x + b.size.width + SCROLL_EPS
        && a.origin.y + a.size.height <= b.origin.y + b.size.height + SCROLL_EPS
}

/// Vùng clip hiệu lực: giao của clip của node (nếu có) với `region`.
fn clip_to(node_clip: Option<Rect>, region: Rect) -> Rect {
    node_clip.map_or(region, |c| intersect(c, region))
}

/// Vẽ `icon` vào `rect` (hình vuông). Dùng `Icon::paint_scaled` với số đo danh nghĩa để canh giữa.
pub(crate) fn paint_icon(painter: &mut Painter<'_>, icon: Icon, rect: Rect, color: Color) {
    let theme = painter.theme;
    let scale = painter.scale;
    let mut out = DisplayList::new();
    icon.paint_scaled(
        rect,
        color,
        theme,
        scale,
        &mut FixedAdvanceMeasure::new(0.5),
        &mut out,
    );
    for primitive in out.iter() {
        match primitive {
            Primitive::Rect(r) => painter.rect(r.clone()),
            Primitive::Text(t) => painter.text(t.clone()),
            _ => {}
        }
    }
}

/// Vẽ một glyph chữ canh giữa hình vuông cạnh `side` ở giữa `bounds` (cùng cách canh của `Icon`).
fn paint_glyph(painter: &mut Painter<'_>, glyph: &str, bounds: Rect, side: f32, color: Color) {
    let theme = painter.theme;
    let size = side * GLYPH_RATIO;
    let style = TextStyle::new(size).family(theme.typography.family);
    let measured = nominal(glyph, &style);
    let cx = bounds.origin.x + bounds.size.width / 2.0;
    let cy = bounds.origin.y + bounds.size.height / 2.0;
    let origin = Point::new(
        painter.snap(cx - measured.width / 2.0),
        painter.snap(cy - measured.height / 2.0),
    );
    painter.text(TextPrimitive::new(origin, glyph, color, style));
}

/// Vẽ thanh tab của `ctx.node` theo khung `frame` (`TabFrame::compute` từ chính node này): lớp hover, nút đóng và
/// nút cuộn được vẽ **đúng** theo các cờ của `frame`, nên cái được vẽ và cái bấm được là một.
pub(crate) fn paint<Msg>(
    painter: &mut Painter<'_>,
    ctx: &NodeCtx<'_>,
    bar: &TabBar<Msg>,
    frame: &TabFrame,
) {
    let theme = painter.theme;
    let colors = &theme.colors;
    let disabled = ctx.style.disabled;
    let rect = ctx.node.rect;
    if !has_area(rect) {
        return;
    }
    let fade = |p: &Painter<'_>, c: Color| p.fade(c, disabled);
    let fill = fade(painter, colors.surface_variant);
    painter.rect(RectPrimitive::new(rect, fill));

    let strip = &frame.strip;
    let selected = frame.selected;
    let indicator = INDICATOR_DP;

    // Lượt 1: nền, vạch dưới, huy hiệu, nút đóng; cắt theo dải tab. `frame.tabs` là `visible_range()`.
    let strip_clip = clip_to(ctx.node.clip, strip.strip_rect());
    painter.set_clip(Some(strip_clip));
    for shown in &frame.tabs {
        let index = shown.index;
        let Some(tab) = bar.tabs.get(index) else {
            break;
        };
        let tab_rect = strip.tab_rect(index);
        let is_selected = selected == Some(index);
        let is_hovered = frame.hovered == Some(index);
        if is_selected {
            let surface = fade(painter, colors.surface);
            painter.rect(RectPrimitive::new(tab_rect, surface));
            let top = painter.snap(tab_rect.origin.y + tab_rect.size.height - indicator);
            let line = Rect::new(
                Point::new(tab_rect.origin.x, top),
                Size::new(
                    tab_rect.size.width,
                    (tab_rect.origin.y + tab_rect.size.height - top).max(0.0),
                ),
            );
            let primary = fade(painter, colors.primary);
            painter.rect(RectPrimitive::new(line, primary));
        } else if is_hovered && !disabled {
            painter.rect(RectPrimitive::new(
                tab_rect,
                scale_alpha(colors.on_surface, colors.state_layers.hover),
            ));
        }
        let slots = strip.slots(index, tab);
        if let (Some(status), Some(icon_rect)) = (&tab.status, slots.icon) {
            // Huy hiệu cắt theo vùng huy hiệu của chính tab (∩ dải tab ∩ clip tổ tiên); không có chỗ thì không vẽ.
            let region = clip_to(ctx.node.clip, intersect(strip.strip_rect(), slots.badge));
            if has_area(region) {
                painter.set_clip(Some(region));
                let color = fade(painter, colors.role(status.color));
                paint_icon(painter, status.icon, icon_rect, color);
                if let (Some(text), Some(origin)) = (&status.text, slots.badge_text) {
                    painter.text(TextPrimitive::new(origin, text.as_str(), color, strip.text));
                }
                painter.set_clip(Some(strip_clip));
            }
        }
        // Nút đóng: đúng khi khung có nó (`FrameTab::close`), cũng là vùng bấm của nó.
        if let Some(close) = shown.close {
            let color = fade(painter, colors.on_surface);
            let side = strip.icon.min(close.size.width).min(close.size.height);
            let center = Point::new(
                close.origin.x + close.size.width / 2.0,
                close.origin.y + close.size.height / 2.0,
            );
            let glyph_box = Rect::new(
                Point::new(
                    painter.snap(center.x - side / 2.0),
                    painter.snap(center.y - side / 2.0),
                ),
                Size::new(side, side),
            );
            paint_icon(painter, Icon::Close, glyph_box, color);
        }
    }

    // Lượt 2: nhãn, mỗi nhãn cắt theo vùng nhãn của tab (không có "…": xem tài liệu module).
    for index in frame.tabs.iter().map(|t| t.index) {
        let Some(tab) = bar.tabs.get(index) else {
            break;
        };
        let slots = strip.slots(index, tab);
        let region = clip_to(ctx.node.clip, intersect(strip.strip_rect(), slots.label));
        if !has_area(region) || tab.label.is_empty() {
            continue;
        }
        let tab_rect = strip.tab_rect(index);
        let measured = nominal(&tab.label, &strip.text);
        let color = fade(
            painter,
            if selected == Some(index) {
                colors.on_surface
            } else {
                colors.text_secondary
            },
        );
        let origin = Point::new(
            slots.label.origin.x,
            painter.snap(tab_rect.origin.y + (tab_rect.size.height - measured.height) / 2.0),
        );
        painter.set_clip(Some(region));
        painter.text(TextPrimitive::new(
            origin,
            tab.label.as_str(),
            color,
            strip.text,
        ));
    }

    // Lượt 3: nút cuộn, đúng các nút của khung (nút không dùng được hay bị clip cắt thì không vẽ, không bấm được).
    painter.set_clip(ctx.node.clip);
    let color = fade(painter, colors.text_secondary);
    let side = strip.icon;
    if let Some(prev) = frame.prev {
        paint_glyph(painter, PREV_GLYPH, prev, side, color);
    }
    if let Some(next) = frame.next {
        let next_glyph = Icon::ChevronRight.glyph().unwrap_or(NEXT_GLYPH_FALLBACK);
        paint_glyph(painter, next_glyph, next, side, color);
    }
}

#[cfg(test)]
mod frame_tests;

#[cfg(test)]
mod model_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::{Element, ElementKind};
    use crate::layouts::{LayoutInput, layout};
    use crate::paint::PaintInput;
    use crate::runtime::UiRuntime;
    use crate::themes::Theme;

    #[derive(Debug, Clone, PartialEq)]
    enum Msg {
        Select(usize),
        Close(usize),
    }

    fn bar(n: usize) -> TabBar<Msg> {
        TabBar::new(
            (0..n)
                .map(|i| {
                    Tab::new(format!("t{i}"), format!("Tab {i}"), Msg::Select(i))
                        .closable(Msg::Close(i))
                })
                .collect(),
        )
    }

    fn rect(w: f32) -> Rect {
        Rect::new(Point::new(0.0, 0.0), Size::new(w, 36.0))
    }

    /// Số primitive (đi vào cả nhóm clip).
    fn primitives(list: &DisplayList) -> usize {
        list.iter()
            .map(|p| match p {
                Primitive::Clip(group) => primitives(group.content()),
                _ => 1,
            })
            .sum()
    }

    #[test]
    fn tab_width_grows_to_max_and_shrinks_to_min_before_overflow() {
        let theme = Theme::light();
        let wide = TabStrip::compute(rect(1000.0), 3, 96.0, 220.0, 0.0, &theme, 1.0);
        assert!(!wide.overflow());
        assert_eq!(wide.tab_width(), 220.0);
        let tight = TabStrip::compute(rect(300.0), 3, 96.0, 220.0, 0.0, &theme, 1.0);
        assert!(!tight.overflow());
        assert_eq!(tight.tab_width(), 100.0);
        let over = TabStrip::compute(rect(300.0), 4, 96.0, 220.0, 0.0, &theme, 1.0);
        assert!(over.overflow());
        assert_eq!(over.tab_width(), 96.0);
    }

    #[test]
    fn hostile_inputs_never_panic() {
        let theme = Theme::light();
        let nan = f32::NAN;
        let inf = f32::INFINITY;
        for count in [0usize, 1, 5] {
            for w in [nan, inf, -5.0, 0.0, 10.0] {
                for (lo, hi) in [(nan, nan), (inf, -inf), (0.0, 0.0), (-1.0, 1.0)] {
                    for scroll in [nan, inf, -inf, 1e30] {
                        let strip = TabStrip::compute(rect(w), count, lo, hi, scroll, &theme, nan);
                        let _ = strip.visible_range();
                        for index in [count, usize::MAX] {
                            assert_eq!(strip.tab_rect(index).size, Size::new(0.0, 0.0));
                            assert_eq!(strip.close_rect(index).size, Size::new(0.0, 0.0));
                            let _ = strip.reveal(index);
                        }
                        assert!(strip.scroll().is_finite() && strip.max_scroll().is_finite());
                        let b = bar(count);
                        let _ = b.hit_test(&strip, Point::new(nan, nan), Some(usize::MAX));
                        let _ = b.close_visible(&strip, usize::MAX, Some(usize::MAX));
                    }
                }
            }
        }
    }

    #[test]
    fn huge_tab_counts_and_widths_keep_the_scroll_finite() {
        let theme = Theme::light();
        let strip = TabStrip::compute(
            rect(600.0),
            usize::MAX,
            1.0e38,
            1.0e38,
            f32::INFINITY,
            &theme,
            1.0,
        );
        assert!(strip.overflow());
        assert_eq!(strip.max_scroll(), f32::MAX);
        assert_eq!(strip.scroll(), f32::MAX, "+∞ kẹp theo hướng về cuối");
        // Không panic (toạ độ có thể không hữu hạn ở cỡ này).
        let _ = strip.tab_rect(usize::MAX - 1);
        let _ = strip.close_rect(usize::MAX - 1);
        let _ = strip.visible_range();
    }

    #[test]
    fn hovered_unselected_tab_shows_its_close_button_and_keeps_aa_contrast() {
        for theme in [Theme::light(), Theme::dark()] {
            let root: Element<Msg> = Element::column(vec![Element::tab_bar(bar(3).selected("t0"))]);
            let mut runtime = UiRuntime::new();
            runtime.reconcile(&root).unwrap();
            let tree = layout(
                &root,
                &LayoutInput::new(Size::new(600.0, 100.0), 1.0, &theme),
                &mut FixedAdvanceMeasure::new(0.5),
                &runtime,
            )
            .unwrap();
            let node = &tree.nodes()[1];
            let input = PaintInput::new(&theme, 1.0);
            let ElementKind::TabBar(tab_bar) = root.children()[0].kind() else {
                panic!("không phải TabBar");
            };
            let count = |hovered: Option<usize>| {
                let mut painter = Painter::new(input.theme, input.scale_factor);
                let ctx = NodeCtx {
                    node,
                    style: root.children()[0].style_props(),
                    padding: crate::layouts::Insets::ZERO,
                    hovered: false,
                    pressed: false,
                    backdrop: crate::components::SurfaceRole::Background,
                    outer_clip: None,
                };
                painter.set_clip(node.clip);
                let frame =
                    TabFrame::compute(tab_bar, node.rect, node.clip, 0.0, hovered, &theme, 1.0);
                paint(&mut painter, &ctx, tab_bar, &frame);
                painter.finish().unwrap()
            };
            let plain = count(None);
            let hover = count(Some(1));
            assert_eq!(
                primitives(&hover),
                primitives(&plain) + 2,
                "hover thêm đúng lớp trạng thái và nút đóng"
            );
            let issues = crate::styles::audit_text_contrast(&hover, theme.colors.background);
            assert!(issues.is_empty(), "{issues:?}");
        }
    }
}
