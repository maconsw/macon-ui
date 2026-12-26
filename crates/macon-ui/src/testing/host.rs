//! [`FakeHost`]: môi trường giả cho [`UiHost`], dùng thời gian ảo.

use std::collections::HashMap;
use std::time::Duration;

use crate::app::UiHost;
use crate::engine::Error;
use crate::engine::clipboard::{ClipboardError, MAX_CLIPBOARD_TEXT_BYTES};
use crate::engine::display_list::DisplayList;
use crate::engine::geometry::{Rect, Size};
use crate::engine::input::CursorIcon;
use crate::engine::platform::{PlatformEvent, RedrawMode, SystemTheme};
use crate::engine::scheduler::{Proxy, Scheduler, TimerId};
use crate::engine::text::{FontFamily, FontId, TextStyle, TextSystem};
use crate::engine::time::Instant;
use crate::layouts::{FixedAdvanceMeasure, TextMeasure};
use crate::widgets::text_input::CaretMetrics;

/// Experimental: How [`FakeHost`]'s fake clipboard applies an accepted (`Ok`) write, so tests can simulate the
/// operating system ([`FakeHost::set_clipboard_write`]). The engine does not report OS write errors, so all three
/// return `Ok`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum FakeClipboardWrite {
    /// Writes every byte exactly (default).
    #[default]
    Store,
    /// The operating system refuses without saying: old content is kept, a read back sees the old content. If the old
    /// content equals the written string, the read back still matches (cut still deletes, the text is still in the
    /// clipboard): read back confirms the content at read time.
    Ignore,
    /// The operating system normalizes line breaks: each `\n` is stored as `\r\n`.
    CrLf,
}

/// Experimental: A timer that came due when [`FakeHost::advance`] ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum FiredTimer {
    /// A timer created with `set_timer_after`: the app receives `PlatformEvent::Timer(id)`.
    Notify(TimerId),
    /// A timer created with `request_redraw_after`: the app receives `PlatformEvent::RedrawRequested`.
    Redraw(TimerId),
}

/// Experimental: A fake UI environment. Measures text with a [`TextMeasure`] (default
/// [`FixedAdvanceMeasure`]), virtual time only advances when [`FakeHost::advance`] is called, records the commands the
/// UI sent (draw, cursor, IME area, redraw requests, exit, redraw mode).
///
/// An in-memory clipboard (starting empty) following the pinned `Context` rules, so input field rules can be tested
/// without touching the system clipboard:
/// - write ([`UiHost::set_clipboard_text`]): `Err(TooLarge)` over `MAX_CLIPBOARD_TEXT_BYTES`; when the window is not
///   focused the command is dropped yet still `Ok`, like the engine. Unlike the engine: a write takes effect
///   immediately (the engine applies it after the event; the last write wins in both), and
///   [`FakeHost::set_clipboard_available`]`(false)` gives `Err(Unavailable)` (a host with no clipboard).
///   [`FakeHost::set_clipboard_write`] simulates the OS dropping a write without saying, or normalizing line breaks;
/// - read ([`UiHost::request_clipboard_text`]): only allowed when the request is sent while handling a `Key` or
///   `PointerButton` that [`FakeHost::begin_event`] announced, and the window has focus (per the last `FocusChanged`
///   `begin_event` saw); otherwise
///   `Err(NotAllowed)`. Empty: `Err(NotText)`; off: `Err(Unavailable)`. Priority when several errors apply:
///   `NotAllowed` (judged at request time), then `Unavailable`, `TooLarge`, `NotText` (judged when the answer is
///   taken): a request outside a gesture or with an unfocused window is `Err(NotAllowed)` even when the clipboard is
///   off. Several requests in one event: one answer; a request
///   while handling `ClipboardText`: dropped. The answer is taken with [`FakeHost::take_clipboard_answer`];
///   [`Harness`](crate::testing::Harness) delivers it right after the requesting event, like the engine.
///
/// `Debug` prints only the clipboard's length, not its content.
///
/// Fonts ([`UiHost::load_font`], [`UiHost::set_generic`]) go to a real engine `TextSystem` without the fonts of the
/// machine: a broken file is an error, a good one gives a real `FontId` and changes the text generation. The text
/// measurer above does not use them, and [`UiHost::system_font`] always finds nothing.
///
/// All `TimerId`s are issued by the same real engine `Scheduler` so they are unique within a `FakeHost`. `proxy()`
/// is always `None` (the engine does not allow building a `Proxy` from outside).
pub struct FakeHost {
    measure: Box<dyn TextMeasure>,
    caret: Option<Box<dyn CaretMetrics>>,
    /// Thế hệ chữ trả ở [`UiHost::text_generation`]: tăng mỗi lần bản đo chữ hay bản đo con trỏ đổi.
    text_generation: u64,
    /// Phông app đã nạp; dựng ở lần nạp đầu.
    fonts: Option<TextSystem>,
    now: Instant,
    scheduler: Scheduler,
    kinds: HashMap<TimerId, bool>,
    pending_draw: Option<DisplayList>,
    cursor: CursorIcon,
    ime_area: Option<Rect>,
    /// Mọi lần gọi `set_ime_allowed`, theo thứ tự.
    ime_allowed: Vec<bool>,
    redraw_requested: bool,
    exited: bool,
    system_theme: Option<SystemTheme>,
    mode: RedrawMode,
    clipboard: FakeClipboard,
}

/// Clipboard trong bộ nhớ của [`FakeHost`] và cổng cử chỉ, focus của engine (luật ở tài liệu của `FakeHost`).
#[derive(Default)]
struct FakeClipboard {
    text: Option<String>,
    /// [`FakeHost::set_clipboard_available`]`(false)`.
    unavailable: bool,
    /// [`FakeHost::set_clipboard_write`].
    write: FakeClipboardWrite,
    /// Sự kiện đang xử lý là `Key` hay `PointerButton` (đặt ở `begin_event`, xoá ở `end_event`).
    gesture: bool,
    /// Sự kiện đang xử lý là `ClipboardText`: lần xin đọc bị bỏ.
    answering: bool,
    /// `FocusChanged(false)` là lần đổi focus cuối mà `begin_event` thấy.
    unfocused: bool,
    /// Đã xin đọc trong sự kiện này; giá trị: lần xin có được phép không (cử chỉ và cửa sổ có focus).
    read: Option<bool>,
}

impl FakeHost {
    /// Experimental: A fake host with the default text measurer ([`FixedAdvanceMeasure::default`]).
    pub fn new() -> Self {
        Self::with_measure(FixedAdvanceMeasure::default())
    }

    /// Experimental: A fake host with a chosen text measurer.
    pub fn with_measure(m: impl TextMeasure + 'static) -> Self {
        Self {
            measure: Box::new(m),
            caret: None,
            text_generation: 0,
            fonts: None,
            now: Instant::now(),
            scheduler: Scheduler::new(),
            kinds: HashMap::new(),
            pending_draw: None,
            cursor: CursorIcon::Default,
            ime_area: None,
            ime_allowed: Vec::new(),
            redraw_requested: false,
            exited: false,
            system_theme: None,
            mode: RedrawMode::OnDemand,
            clipboard: FakeClipboard::default(),
        }
    }

    /// Đổi bản đo chữ, giữ nguyên mọi trạng thái khác (hẹn giờ, vùng IME, con trỏ...). Thế hệ chữ tăng (kết quả đo
    /// có thể khác cho cùng chuỗi), như [`FakeHost::set_caret_metrics`].
    pub(crate) fn set_measure(&mut self, m: impl TextMeasure + 'static) {
        self.measure = Box::new(m);
        self.bump_text_generation();
    }

    /// Experimental: Sets the caret measurer the host returns from [`UiHost::caret_metrics`] (none by default: `UiApp`
    /// measures with [`MeasureCaret`](crate::widgets::text_input::MeasureCaret) over the host's text measurer). Can be
    /// set at any time: the host's text generation ([`UiHost::text_generation`]) increases, so `UiApp` does not reuse a
    /// caret position table measured with the old measurer (Codex u8b-r6 #2) and re-measures at the next frame.
    pub fn set_caret_metrics(&mut self, metrics: impl CaretMetrics + 'static) {
        self.caret = Some(Box::new(metrics));
        self.bump_text_generation();
    }

    /// Bản đo (chữ hay con trỏ) vừa đổi: mọi kết quả đo đã nhớ theo thế hệ chữ cũ hết hiệu lực.
    fn bump_text_generation(&mut self) {
        self.text_generation = self.text_generation.wrapping_add(1);
    }

    /// Experimental: The current virtual instant.
    pub fn now(&self) -> Instant {
        self.now
    }

    /// Experimental: Advances virtual time by `by` and returns the timers that came due, by deadline then creation
    /// order (removed from the queue). If `now + by` overflows `Instant`, virtual time is unchanged.
    pub fn advance(&mut self, by: Duration) -> Vec<FiredTimer> {
        let to = self.now.checked_add(by).unwrap_or(self.now);
        self.advance_to(to)
    }

    /// Experimental: The deadline of the earliest still-active timer (`None` if no timers remain).
    pub fn next_deadline(&mut self) -> Option<Instant> {
        self.scheduler.next_deadline()
    }

    /// Experimental: Moves virtual time to `to` (never backwards: if `to` is older than `now`, keeps `now`) and returns
    /// the timers that came due, like [`FakeHost::advance`]. [`Harness::advance`](crate::testing::Harness::advance)
    /// uses it to step to each deadline one at a time.
    pub fn advance_to(&mut self, to: Instant) -> Vec<FiredTimer> {
        self.now = self.now.max(to);
        self.scheduler
            .take_due(self.now)
            .into_iter()
            .map(|id| {
                if self.kinds.remove(&id).unwrap_or(false) {
                    FiredTimer::Redraw(id)
                } else {
                    FiredTimer::Notify(id)
                }
            })
            .collect()
    }

    /// Experimental: Whether there was a `request_redraw` since the last take; taking clears the flag.
    pub fn take_redraw_request(&mut self) -> bool {
        std::mem::take(&mut self.redraw_requested)
    }

    /// Experimental: The `DisplayList` to be applied: the latest `draw` not yet taken. Like the engine's
    /// `Context::draw`, each `draw` replaces the previous one (the last call wins), so of several `draw`s in the same
    /// event only the last command remains. The fake keeps no history of replaced `draw`s. This list is not yet
    /// presented: see [`FakeHost::end_event`].
    pub fn pending_draw(&self) -> Option<&DisplayList> {
        self.pending_draw.as_ref()
    }

    /// Experimental: Takes the pending `DisplayList` (see [`FakeHost::pending_draw`]) and clears it, regardless of the
    /// event kind. This is only raw access: the real engine does not present on every event, so to simulate presenting
    /// use [`FakeHost::end_event`].
    pub fn take_draw(&mut self) -> Option<DisplayList> {
        self.pending_draw.take()
    }

    /// Experimental: Simulates the engine's end-of-event boundary (the engine's `settle()`): call after
    /// feeding `event` into the UI. A `draw` command is only presented within `RedrawRequested`: there it returns
    /// the presented `DisplayList` (the last `draw`). In other events, the engine does not present but schedules a
    /// `RedrawRequested`: the list is discarded, the [`FakeHost::take_redraw_request`] flag is set and `None` returned.
    /// With no `draw` in the event it returns `None` (the engine keeps the previous frame). The fake does not simulate
    /// `Context::clear`.
    pub fn end_event(&mut self, event: &PlatformEvent) -> Option<DisplayList> {
        self.clipboard.gesture = false;
        self.clipboard.answering = false;
        let list = self.pending_draw.take()?;
        if matches!(event, PlatformEvent::RedrawRequested) {
            Some(list)
        } else {
            self.redraw_requested = true;
            None
        }
    }

    /// Experimental: Every call to [`UiHost::set_ime_allowed`], in order. The fake host only records them: it does not
    /// emit any IME event itself when IME is turned off.
    pub fn ime_allowed_calls(&self) -> &[bool] {
        &self.ime_allowed
    }

    /// Experimental: The most recently set IME area.
    pub fn ime_area(&self) -> Option<Rect> {
        self.ime_area
    }

    /// Experimental: The current cursor shape (default `CursorIcon::Default`).
    pub fn cursor(&self) -> CursorIcon {
        self.cursor
    }

    /// Experimental: Whether the UI has called `exit`.
    pub fn exited(&self) -> bool {
        self.exited
    }

    /// Experimental: Sets the value of [`UiHost::system_theme`] (default `None`). Emits no event.
    pub fn set_system_theme(&mut self, theme: Option<SystemTheme>) {
        self.system_theme = theme;
    }

    /// Experimental: The current redraw mode (default `RedrawMode::OnDemand`).
    pub fn redraw_mode(&self) -> RedrawMode {
        self.mode
    }

    /// Experimental: The number of pending timers.
    pub fn pending_timers(&self) -> usize {
        self.scheduler.len()
    }

    /// Experimental: Simulates the start of an engine event: call **before** feeding `event` into the UI (pairs with
    /// [`FakeHost::end_event`]). Clipboard part: `Key` and `PointerButton` are gestures (reads allowed until
    /// `end_event`), for `ClipboardText` a read request is dropped, `FocusChanged` sets the window focus. Without the
    /// call every read is `Err(NotAllowed)`, like the engine outside a gesture. Outside clipboard: `SystemThemeChanged`
    /// sets the value of [`UiHost::system_theme`], like the engine. [`Harness`](crate::testing::Harness) calls it
    /// before every event.
    pub fn begin_event(&mut self, event: &PlatformEvent) {
        let clipboard = &mut self.clipboard;
        clipboard.gesture = matches!(
            event,
            PlatformEvent::Key { .. } | PlatformEvent::PointerButton { .. }
        );
        clipboard.answering = matches!(event, PlatformEvent::ClipboardText(_));
        if let PlatformEvent::FocusChanged(focused) = event {
            clipboard.unfocused = !*focused;
        }
        if let PlatformEvent::SystemThemeChanged { theme } = event {
            self.system_theme = Some(*theme);
        }
    }

    /// Experimental: The answer to the pending clipboard read request (taking it clears it), computed from the
    /// clipboard **now**; `None` if there is no request. The engine delivers it as `PlatformEvent::ClipboardText` right
    /// after the requesting event. Errors in priority order: `Err(NotAllowed)` if the request was outside a gesture or
    /// with an unfocused window (the gate judged at request time), then `Err(Unavailable)` if the clipboard is off
    /// ([`set_clipboard_available`](Self::set_clipboard_available)), then `Err(TooLarge)` over
    /// `MAX_CLIPBOARD_TEXT_BYTES`, then `Err(NotText)` when empty.
    pub fn take_clipboard_answer(&mut self) -> Option<Result<String, ClipboardError>> {
        let clipboard = &mut self.clipboard;
        let allowed = clipboard.read.take()?;
        Some(if !allowed {
            Err(ClipboardError::NotAllowed)
        } else if clipboard.unavailable {
            Err(ClipboardError::Unavailable)
        } else {
            match &clipboard.text {
                Some(text) if text.len() > MAX_CLIPBOARD_TEXT_BYTES => {
                    Err(ClipboardError::TooLarge { len: text.len() })
                }
                Some(text) if !text.is_empty() => Ok(text.clone()),
                _ => Err(ClipboardError::NotText),
            }
        })
    }

    /// Experimental: The in-memory clipboard content (`None` when nothing yet).
    pub fn clipboard(&self) -> Option<&str> {
        self.clipboard.text.as_deref()
    }

    /// Experimental: Sets the clipboard content as if another program had just copied (passing no gate).
    pub fn put_clipboard(&mut self, text: impl Into<String>) {
        self.clipboard.text = Some(text.into());
    }

    /// Experimental: `false`: the host behaves as having no clipboard (content kept): writes `Err(Unavailable)`; reads
    /// `Err(Unavailable)` when the request passes the gesture and focus gate, while a request outside a gesture or with
    /// an unfocused window is still `Err(NotAllowed)` (order in
    /// [`take_clipboard_answer`](Self::take_clipboard_answer)). `true` (default): normal.
    pub fn set_clipboard_available(&mut self, available: bool) {
        self.clipboard.unavailable = !available;
    }

    /// Experimental: How writes accepted from now on are applied ([`FakeClipboardWrite`]; default `Store`). Does not
    /// change the synchronous errors (`Unavailable`, `TooLarge`) or the focus rule of writes.
    pub fn set_clipboard_write(&mut self, mode: FakeClipboardWrite) {
        self.clipboard.write = mode;
    }

    fn after(&mut self, delay: Duration, redraw: bool) -> Result<TimerId, Error> {
        let id = self.scheduler.after(self.now, delay)?;
        self.kinds.insert(id, redraw);
        Ok(id)
    }
}

impl Default for FakeHost {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for FakeHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FakeHost")
            .field("pending_timers", &self.scheduler.len())
            .field("pending_draw", &self.pending_draw.is_some())
            .field("cursor", &self.cursor)
            .field("caret_metrics", &self.caret.is_some())
            .field("ime_area", &self.ime_area)
            .field("redraw_requested", &self.redraw_requested)
            .field("exited", &self.exited)
            .field("mode", &self.mode)
            .field(
                "clipboard_bytes",
                &self.clipboard.text.as_ref().map(String::len),
            )
            .finish_non_exhaustive()
    }
}

impl TextMeasure for FakeHost {
    fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
        self.measure.measure(text, style)
    }
}

impl UiHost for FakeHost {
    fn measure_text(&mut self, text: &str, style: &TextStyle) -> Size {
        self.measure.measure(text, style)
    }

    fn request_redraw(&mut self) {
        self.redraw_requested = true;
    }

    fn request_redraw_after(&mut self, delay: Duration) -> Result<TimerId, Error> {
        self.after(delay, true)
    }

    fn set_timer_after(&mut self, delay: Duration) -> Result<TimerId, Error> {
        self.after(delay, false)
    }

    fn cancel_timer(&mut self, id: TimerId) -> bool {
        let removed = self.scheduler.cancel(id);
        if removed {
            self.kinds.remove(&id);
        }
        removed
    }

    fn set_redraw_mode(&mut self, mode: RedrawMode) {
        self.mode = mode;
    }

    fn draw(&mut self, list: DisplayList) {
        // Engine: `commands.list = Some(list)` — lần gọi sau ghi đè lần trước.
        self.pending_draw = Some(list);
    }

    fn set_cursor(&mut self, icon: CursorIcon) {
        self.cursor = icon;
    }

    fn set_ime_allowed(&mut self, allowed: bool) {
        self.ime_allowed.push(allowed);
    }

    fn set_ime_cursor_area(&mut self, area: Rect) -> Result<(), Error> {
        let finite = [
            area.origin.x,
            area.origin.y,
            area.size.width,
            area.size.height,
        ]
        .iter()
        .all(|v| v.is_finite());
        if !finite || area.size.width < 0.0 || area.size.height < 0.0 {
            return Err(Error::InvalidSize(format!(
                "IME cursor area must be finite with non-negative size: {area:?}"
            )));
        }
        self.ime_area = Some(area);
        Ok(())
    }

    fn proxy(&self) -> Option<Proxy> {
        None
    }

    fn exit(&mut self) {
        self.exited = true;
    }

    fn system_theme(&self) -> Option<SystemTheme> {
        self.system_theme
    }

    fn text_generation(&self) -> u64 {
        self.text_generation
    }

    fn load_font(&mut self, font_data: Vec<u8>) -> Result<FontId, Error> {
        let fonts = self.fonts.get_or_insert_with(TextSystem::deterministic);
        let font = fonts.load_font(font_data)?;
        self.bump_text_generation();
        Ok(font)
    }

    fn set_generic(&mut self, family: FontFamily, font: FontId) -> Result<(), Error> {
        let fonts = self.fonts.get_or_insert_with(TextSystem::deterministic);
        fonts.set_generic(family, font)?;
        self.bump_text_generation();
        Ok(())
    }

    fn caret_metrics(&mut self) -> Option<&mut dyn CaretMetrics> {
        match &mut self.caret {
            Some(metrics) => Some(metrics.as_mut() as &mut dyn CaretMetrics),
            None => None,
        }
    }

    fn set_clipboard_text(&mut self, text: String) -> Result<(), ClipboardError> {
        let clipboard = &mut self.clipboard;
        if clipboard.unavailable {
            return Err(ClipboardError::Unavailable);
        }
        if text.len() > MAX_CLIPBOARD_TEXT_BYTES {
            return Err(ClipboardError::TooLarge { len: text.len() });
        }
        // Engine: lệnh ghi bị bỏ khi cửa sổ không focus, và lời gọi vẫn `Ok`.
        if !clipboard.unfocused {
            match clipboard.write {
                FakeClipboardWrite::Store => clipboard.text = Some(text),
                FakeClipboardWrite::Ignore => {}
                FakeClipboardWrite::CrLf => clipboard.text = Some(text.replace('\n', "\r\n")),
            }
        }
        Ok(())
    }

    fn request_clipboard_text(&mut self) {
        let clipboard = &mut self.clipboard;
        if !clipboard.answering {
            clipboard.read = Some(clipboard.gesture && !clipboard.unfocused);
        }
    }
}
