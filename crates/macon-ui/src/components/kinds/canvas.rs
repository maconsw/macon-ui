//! [`Canvas`], [`CanvasPaint`], [`CanvasEvent`]: mô tả của canvas, đầu vào của painter và sự kiện tới bộ nhận. [`Canvas`] là
//! dữ liệu của `ElementKind::Canvas`. Đường dẫn công khai là `macon_ui::widgets::canvas::..`; hợp đồng của painter và đường
//! đi của sự kiện ở tài liệu module đó.

use std::fmt;
use std::sync::Arc;

use crate::callback::Callback;
use crate::components::KeyCapture;
use crate::engine::display_list::DisplayList;
use crate::engine::geometry::{Point, Rect, Size};
use crate::engine::input::{ButtonState, CursorIcon, Key, Modifiers, PointerButton, ScrollDelta};
use crate::engine::text::TextStyle;
use crate::layout_types::sane;
use crate::themes::Theme;

/// Experimental: Input of the painter. Read-only; see the "painter is not called every frame" contract in the
/// [`canvas`](crate::widgets::canvas) module documentation.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct CanvasPaint<'a> {
    /// The canvas rectangle, in **absolute** dp coordinates in the window, snapped to physical pixels. The painter
    /// emits primitives directly in these coordinates.
    pub rect: Rect,
    /// Physical pixels per dp.
    pub scale_factor: f32,
    /// The current theme.
    pub theme: &'a Theme,
    /// The canvas holds focus.
    pub focused: bool,
    /// The pointer is over the canvas.
    pub hovered: bool,
    /// The window has focus.
    pub window_focused: bool,
    /// Bản đo chữ của [`CanvasPaint::text_size`].
    pub(crate) meter: TextMeter<'a>,
}

impl CanvasPaint<'_> {
    /// Experimental: Width and height (dp) of `text` when laid out with `style`, for centering or right-aligning text
    /// that the painter is about to draw with a `TextPrimitive` having the same `text` and `style`:
    ///
    /// ```
    /// use macon_ui::components::TextRole;
    /// use macon_ui::engine::display_list::{DisplayList, TextPrimitive};
    /// use macon_ui::engine::geometry::Point;
    /// use macon_ui::widgets::canvas::Canvas;
    ///
    /// let canvas = Canvas::<()>::new(|p| {
    ///     let style = p.theme.typography.style_for(TextRole::Body);
    ///     let size = p.text_size("42 %", &style);
    ///     let origin = Point::new(
    ///         p.rect.origin.x + (p.rect.size.width - size.width) / 2.0,
    ///         p.rect.origin.y + (p.rect.size.height - size.height) / 2.0,
    ///     );
    ///     let mut list = DisplayList::new();
    ///     list.push_text(TextPrimitive::new(origin, "42 %", p.theme.colors.on_surface, style));
    ///     list
    /// });
    /// ```
    ///
    /// - Same measure as label layout (the host's [`UiHost::measure_text`](crate::app::UiHost::measure_text)), so the
    ///   same text and type style give the same numbers. `style.max_width` has an effect (text wraps). The result is
    ///   not yet snapped to physical pixels.
    /// - Invalid numbers from the host are sanitized as for labels: NaN, infinity and negatives become 0, numbers that
    ///   are too large are clamped.
    /// - Each call is one measurement, and only while the painter runs: a frame that reuses old draw commands measures
    ///   nothing. When the font changes the painter runs again (row K6 in the [`canvas`](crate::widgets::canvas) module
    ///   documentation) so the numbers do not go stale.
    /// - Calling [`paint`](crate::paint::paint) directly has no host: the numbers are nominal (the default
    ///   [`FixedAdvanceMeasure`](crate::layouts::FixedAdvanceMeasure)).
    pub fn text_size(&self, text: &str, style: &TextStyle) -> Size {
        let size = (self.meter.measure)(text, style);
        Size::new(sane(size.width), sane(size.height))
    }
}

/// Bản đo chữ mà một lượt vẽ cho painter của canvas mượn (chưa làm sạch số đo). Là `Fn` chứ không phải `&mut dyn
/// TextMeasure` vì painter chỉ có `&CanvasPaint`; `CanvasPaint` nhờ vậy vẫn `Copy` và hiệp biến theo `'a`.
#[derive(Clone, Copy)]
pub(crate) struct TextMeter<'a> {
    pub(crate) measure: &'a dyn Fn(&str, &TextStyle) -> Size,
    /// Số đo danh nghĩa (lượt vẽ không có host), không phải của host. Vào khoá bộ nhớ đệm lệnh vẽ của canvas.
    pub(crate) nominal: bool,
}

impl fmt::Debug for TextMeter<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("TextMeter(..)")
    }
}

/// Experimental: Event sent to the canvas handler. Coordinates are local (origin at the canvas's top-left corner).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum CanvasEvent {
    /// The pointer moved (including while holding capture with the pointer already outside the canvas).
    PointerMoved {
        /// Local position.
        position: Point,
        /// Modifier keys held.
        modifiers: Modifiers,
    },
    /// A mouse button was pressed or released.
    PointerButton {
        /// Button.
        button: PointerButton,
        /// Press or release.
        state: ButtonState,
        /// Local position.
        position: Point,
        /// Number of consecutive presses (1, 2, 3...).
        click_count: u8,
        /// Modifier keys held.
        modifiers: Modifiers,
    },
    /// The pointer left the canvas.
    PointerLeft,
    /// The canvas lost capture without the user releasing (window lost focus, widget removed, a new press when the
    /// previous release was lost: emitted before that press, even when the new press captures this same canvas again).
    CaptureLost,
    /// Scroll.
    Scroll {
        /// Scroll amount.
        delta: ScrollDelta,
        /// Local position.
        position: Point,
        /// Modifier keys held.
        modifiers: Modifiers,
    },
    /// Key. A press only reaches the focused canvas; repeats and the release follow the target of the matching press,
    /// even when focus has changed in between.
    Key {
        /// Logical key.
        key: Key,
        /// Press or release.
        state: ButtonState,
        /// Caused by key repeat while held.
        repeat: bool,
        /// Modifier keys held.
        modifiers: Modifiers,
    },
    /// Typed text or an IME commit. Standalone text (paste, IME commit) only reaches the focused canvas; text that
    /// accompanies a press follows the target of that press.
    Text(String),
    /// Text the IME is composing (only when the canvas has focus); an empty `text` means composition ended.
    ImePreedit {
        /// Text being composed.
        text: String,
        /// Byte range of the cursor within `text`.
        cursor: Option<(usize, usize)>,
    },
    /// IME enabled (only when the canvas has focus).
    ImeEnabled,
    /// IME disabled (only when the canvas has focus).
    ImeDisabled,
    /// The canvas received focus.
    FocusGained,
    /// The canvas lost focus.
    FocusLost,
    /// The window gained or lost focus (only reaches the focused canvas).
    WindowFocus(bool),
    /// The size layout gave the canvas differs from last time (emitted the first time the canvas is seen and whenever
    /// the size or `scale_factor` changes).
    Resized {
        /// New size (dp).
        size: Size,
        /// Physical pixels per dp.
        scale_factor: f32,
    },
}

/// Painter: closure `for<'a> Fn(&CanvasPaint<'a>) -> DisplayList`. `PartialEq` so **địa chỉ** như
/// [`Callback`] (hai closure tạo riêng luôn khác nhau); khác nhau ở đây không kích hoạt vẽ lại (QĐ-6.1).
#[derive(Clone)]
pub(crate) struct PaintFn(
    pub(crate) Arc<dyn for<'a> Fn(&CanvasPaint<'a>) -> DisplayList + Send + Sync>,
);

impl PartialEq for PaintFn {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl fmt::Debug for PaintFn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PaintFn(..)")
    }
}

/// Experimental: Describes a canvas (painter, event handler, focus, kept keys, cursor, IME area). Build it with
/// [`Canvas::new`] then pass it to [`Element::canvas`](crate::components::Element::canvas). See the
/// [`canvas`](crate::widgets::canvas) module documentation for the painter contract and the event path.
///
/// `focusable`, `key_capture` and `cursor` here are the **canvas's** defaults; the element-level builders of the same
/// name ([`Element::focusable`](crate::components::Element::focusable),
/// [`Element::key_capture`](crate::components::Element::key_capture),
/// [`Element::cursor_icon`](crate::components::Element::cursor_icon)) still work: `focusable` and `cursor_icon` set on
/// the element win, while the `key_capture` of both places is **unioned**.
#[derive(Debug, Clone, PartialEq)]
pub struct Canvas<Msg> {
    pub(crate) painter: PaintFn,
    pub(crate) on_event: Option<Callback<CanvasEvent, Option<Msg>>>,
    /// `None`: theo mặc định (có `on_event` thì nhận focus).
    pub(crate) focusable: Option<bool>,
    /// Nhóm phím điều hướng canvas giữ khi đang focus.
    pub(crate) key_capture: KeyCapture,
    /// Vùng con trỏ nhập (cục bộ) cho cửa sổ gợi ý của IME.
    pub(crate) ime_area: Option<Rect>,
    pub(crate) cursor: CursorIcon,
    pub(crate) paint_key: u64,
}

impl<Msg> Canvas<Msg> {
    /// Experimental: Canvas with `painter`. The painter must be a pure function (H8) and is **not** called every frame:
    /// see the [`canvas`](crate::widgets::canvas) module documentation.
    pub fn new(painter: impl Fn(&CanvasPaint<'_>) -> DisplayList + Send + Sync + 'static) -> Self {
        Self {
            painter: PaintFn(Arc::new(painter)),
            on_event: None,
            focusable: None,
            key_capture: KeyCapture::NONE,
            ime_area: None,
            cursor: CursorIcon::Default,
            paint_key: 0,
        }
    }

    /// Experimental: Event handler; return `Some(msg)` to emit a message to `Ui::on_message`. With a handler the canvas
    /// takes focus by default (see [`Canvas::focusable`]).
    ///
    /// For a context menu, set [`Element::on_context_menu`](crate::components::Element::on_context_menu) on the
    /// canvas element: it receives the point in window coordinates, and the handler no longer sees the secondary
    /// button and the context menu keys.
    #[must_use]
    pub fn on_event(
        mut self,
        f: impl Fn(CanvasEvent) -> Option<Msg> + Send + Sync + 'static,
    ) -> Self {
        self.on_event = Some(Callback::new(f));
        self
    }

    /// Experimental: Whether the canvas may take focus (Tab, mouse click). Defaults to `true` when there is
    /// [`Canvas::on_event`], otherwise `false`.
    #[must_use]
    pub fn focusable(mut self, yes: bool) -> Self {
        self.focusable = Some(yes);
        self
    }

    /// Experimental: The navigation key groups the canvas keeps for itself while focused (default [`KeyCapture::NONE`];
    /// terminal: [`KeyCapture::ALL`], so that Tab, Escape, arrows... reach the program running inside). App-level
    /// shortcuts and the focus-escape chord (default `Ctrl+Shift+F6`) still run first, so the user is not trapped.
    #[must_use]
    pub fn key_capture(mut self, k: KeyCapture) -> Self {
        self.key_capture = k;
        self
    }

    /// Experimental: Text cursor area, in **local** coordinates. The UI converts it to absolute coordinates and reports
    /// it to the IME when the canvas has focus and the value changes.
    #[must_use]
    pub fn ime_cursor_area(mut self, local: Rect) -> Self {
        self.ime_area = Some(local);
        self
    }

    /// Experimental: Cursor shape while the pointer is over the canvas (terminal: `CursorIcon::Text`). A non-default
    /// shape also makes a canvas without a handler a pointer (hover) target.
    #[must_use]
    pub fn cursor(mut self, c: CursorIcon) -> Self {
        self.cursor = c;
        self
    }

    /// Experimental: Repaint key (default 0). The painter runs again when the key differs from the last run; this is
    /// the **only** way for the app to force the painter to run again. Set the key from everything the painter reads
    /// from app state (for example `hash(grid_generation, cursor_on)`).
    #[must_use]
    pub fn paint_key(mut self, key: u64) -> Self {
        self.paint_key = key;
        self
    }

    /// Canvas có nhận focus không (mặc định theo có `on_event` hay không).
    pub(crate) fn is_focusable(&self) -> bool {
        self.focusable.unwrap_or(self.on_event.is_some())
    }

    /// Canvas có bộ nhận không: sự kiện chỉ **được giao** khi có, và chỉ điều đã giao mới được ghi là "đã báo" (quy
    /// tắc ghi-sau-khi-giao của `CanvasLife`).
    pub(crate) fn listens(&self) -> bool {
        self.on_event.is_some()
    }

    /// Gọi bộ nhận sự kiện (nếu có).
    pub(crate) fn emit(&self, event: CanvasEvent) -> Option<Msg> {
        self.on_event.as_ref().and_then(|f| f.call(event))
    }
}
