//! Cổng ra môi trường chạy: [`UiHost`] (đo chữ, hẹn giờ, vẽ, con trỏ, IME, clipboard) cùng hai trait đo chữ nó cần
//! ([`TextMeasure`], [`CaretMetrics`]), và cài đặt cho `Context`, `TextSystem` của engine. Module lá: chỉ phụ thuộc engine.
//!
//! Đường dẫn công khai giữ ở nơi re-export: `macon_ui::app::UiHost`, `macon_ui::layouts::TextMeasure`,
//! `macon_ui::widgets::text_input::CaretMetrics`.

use std::time::Duration;

use crate::engine::Error;
use crate::engine::clipboard::ClipboardError;
use crate::engine::display_list::DisplayList;
use crate::engine::geometry::{Rect, Size};
use crate::engine::graphics::image::DecodedImage;
use crate::engine::graphics::texture::TextureHandle;
use crate::engine::input::CursorIcon;
use crate::engine::platform::{Context, RedrawMode, SystemTheme, WindowCommand};
use crate::engine::scheduler::{Proxy, TimerId};
use crate::engine::text::{FontFamily, FontId, TextStyle, TextSystem};

/// Experimental: Measures text size (dp). Layout depends only on this trait so it can be tested without fonts: the
/// real implementation wraps the engine's `TextSystem::measure`/`Context::measure_text`, the test one uses
/// [`FixedAdvanceMeasure`](crate::layouts::FixedAdvanceMeasure).
pub trait TextMeasure {
    /// The size of `text` when laid out with `style` (honoring `style.max_width` if set).
    fn measure(&mut self, text: &str, style: &TextStyle) -> Size;
}

/// Experimental: Caret geometry on one line of text, in **local** coordinates (origin at the line start, `x` increasing
/// rightward).
///
/// One method: the x coordinate at **every** grapheme boundary of a string, computed once for the whole string
/// (implementations should build **one** text layout and read caret positions from it). `UiApp` calls it when a field's
/// painted text changes (not every frame, not on hit-test) and keeps the result as a table; mouse hit-test, caret
/// position, selection and preedit underline all look up that table.
pub trait CaretMetrics {
    /// Experimental: The x coordinate of the caret before each byte in `stops`, in the same order. `stops` is **every**
    /// grapheme boundary of `text`, ascending, including 0 and `text.len()` (the caller builds it). Results should be
    /// non-decreasing (left-to-right text; bidirectional text not yet supported); the caller sanitizes them: missing
    /// elements take the last value, non-finite values take the previous value (0 at the start), values smaller than
    /// the previous one (including negative at the start) are raised to it. Implementations should not panic on wrong
    /// `stops` (direct calls); [`MeasureCaret`](crate::widgets::text_input::MeasureCaret) then returns an empty `Vec`.
    fn caret_positions(&mut self, text: &str, style: &TextStyle, stops: &[usize]) -> Vec<f32>;
}

/// Experimental: The environment the UI runs in. The engine's `Context` implements this trait (each function a one-line
/// delegation); [`FakeHost`](crate::testing::FakeHost) is the fake for tests.
///
/// This trait is **not sealed** (outside crates may implement it), so methods added later must have default
/// implementations, or they break every existing `impl`.
pub trait UiHost {
    /// The size (dp) of `text` when laid out with `style`.
    fn measure_text(&mut self, text: &str, style: &TextStyle) -> Size;
    /// Requests one more `RedrawRequested` frame.
    fn request_redraw(&mut self);
    /// Schedules a `RedrawRequested` frame after `delay`. `Error::Budget` if the deadline overflows or there are too
    /// many timers.
    fn request_redraw_after(&mut self, delay: Duration) -> Result<TimerId, Error>;
    /// Schedules a `PlatformEvent::Timer(id)` after `delay` (once).
    fn set_timer_after(&mut self, delay: Duration) -> Result<TimerId, Error>;
    /// Cancels a timer that has not fired; `false` if the id is unknown, already fired or cancelled.
    ///
    /// The contract `UiApp` relies on (as in the pinned engine `Context`): `TimerId` is not reused within a host, and
    /// for a **reporting** timer issued by this host and never cancelled, `false` means the timer has fired and its
    /// `PlatformEvent::Timer(id)` **will** be delivered exactly once (unless the loop ends first). The engine takes the
    /// whole batch of due timers off the queue before delivering each `Timer`, so cancelling a timer of the same batch
    /// while handling an event before it returns `false`. `UiApp` remembers an internal timer it cancelled without
    /// confirmation until that event arrives, so as to consume it (not reaching the app).
    fn cancel_timer(&mut self, id: TimerId) -> bool;
    /// Changes the redraw mode.
    fn set_redraw_mode(&mut self, mode: RedrawMode);
    /// Sets the display list for the current frame.
    fn draw(&mut self, list: DisplayList);
    /// Sets the mouse cursor shape.
    fn set_cursor(&mut self, icon: CursorIcon);
    /// Reports the area (dp) of the input caret for the IME candidate window. Error if the area is not finite or the
    /// size is negative.
    fn set_ime_cursor_area(&mut self, area: Rect) -> Result<(), Error>;
    /// A handle for background threads to wake the loop. `Context`: `Some`; `FakeHost`: `None`.
    fn proxy(&self) -> Option<Proxy>;
    /// Exits the loop.
    fn exit(&mut self);
    /// The host's text generation (the engine's `Context::text_generation`): an **opaque** value, only for equality
    /// comparison with the previous read from the same host; a change means fonts or generic families changed. `UiApp`
    /// reads it once per event ([`UiApp::handle`](crate::app::UiApp::handle)) and puts it into the canvas key (K6,
    /// [`PaintInput::text_generation`](crate::paint::PaintInput::text_generation)). Default 0 (a host that cannot
    /// change fonts). A host whose text or caret measurement results ([`UiHost::measure_text`],
    /// [`UiHost::caret_metrics`]) can change for the same string and text style **must** change this value then:
    /// `UiApp` only re-measures based on it (a field's caret position table is reused while text, text style and text
    /// generation are unchanged). `FakeHost` increments it each time the measurer is changed.
    fn text_generation(&self) -> u64 {
        0
    }
    /// Measures the caret positions of a text input field ([`TextInput`](crate::widgets::text_input::TextInput)) using
    /// the host's own text layout (one layout per string, reading caret positions at every grapheme boundary). Default
    /// `None`: `UiApp` measures by segment like [`MeasureCaret`](crate::widgets::text_input::MeasureCaret) over
    /// [`UiHost::measure_text`], remembering measured segment widths. The pinned engine `Context` uses the default
    /// (`Context` has no text layout API yet). The result is reused across frames while text, text style and
    /// [`UiHost::text_generation`] are unchanged: changing the measurer means changing the text generation too.
    fn caret_metrics(&mut self) -> Option<&mut dyn CaretMetrics> {
        None
    }
    /// Writes `text` to the clipboard (the engine's `Context::set_clipboard_text`). Default
    /// `Err(ClipboardError::Unavailable)`: the host has no clipboard, so a field's `Ctrl+X` deletes nothing.
    ///
    /// `Ok` only means the host **accepted** the command. The pinned engine `Context` applies the command after the
    /// event, drops it while still returning `Ok` when the window is not focused, and does not report operating system
    /// write errors. So `Ctrl+X` does not delete the selection on `Ok`: `UiApp` requests a read back
    /// ([`UiHost::request_clipboard_text`]) **in the same event** and only deletes when the answer matches the written
    /// string byte for byte. A custom host must implement **both** methods like `Context`: the write is applied before
    /// the read of the same event. The read back confirms the clipboard content **at read time**, not the write itself:
    /// a match means the clipboard holds exactly the written string (due to this write, or because it already held it
    /// when the write was dropped), so deleting loses no text. A host that can write but never answers the read makes
    /// cut never delete (only copy). `Context`'s only synchronous error: `TooLarge` (over `MAX_CLIPBOARD_TEXT_BYTES`).
    /// Implementations must not log `text`.
    fn set_clipboard_text(&mut self, text: String) -> Result<(), ClipboardError> {
        let _ = text;
        Err(ClipboardError::Unavailable)
    }
    /// Requests a clipboard read (the engine's `Context::request_clipboard_text`): the answer arrives as
    /// `PlatformEvent::ClipboardText` right after the current event. Does nothing by default (no answer): input fields
    /// cannot paste, and cut never deletes.
    ///
    /// The contract `UiApp` relies on (the answer carries no request id), as in `Context`: each event that requested
    /// gets **exactly one** answer however many times it requested, and it arrives **right after** that event, before
    /// any following input, timer, focus change or IME event; a request made while handling `ClipboardText` is dropped,
    /// with no answer. One event is one `UiApp::handle` call together with the `UiApp::post`s with the `EventScope`
    /// that `handle` returned: with `Context` it is one `App::event` (a custom `App` around `UiApp` calls `handle` then
    /// `post` within the same `App::event`; the engine merges its requests). A request in a `post` with a stale scope
    /// still reaches the host but `UiApp` does not wait for its answer. The answer is computed after all commands of
    /// the event (the writes of `handle` and of `post` apply before the read). An answer arriving **after** another
    /// event is late: `UiApp` drops it (no paste, cut does not delete, nothing reaches the app); `UiApp` does not
    /// support a host that answers late. `UiApp` treats outstanding late answers (of expired requests with no answer
    /// yet) as arriving first, in request order; if a host **skips** one request (never answers it) but still answers
    /// later ones, all later answers are considered late and dropped, until the host changes (safe: no text is lost).
    fn request_clipboard_text(&mut self) {}
    /// Turns IME on or off for the window (the engine's `Context::set_ime_allowed`). `UiApp` turns it off when a
    /// field's composing session is interrupted (focus change, mouse click, field removed) so the operating system
    /// drops that session, then turns it back on at the **next** event: the engine merges one event's commands (the
    /// last call wins), so off then on within the same event has no effect. Does nothing by default: the operating
    /// system's composing session may carry on in the new field. `UiApp` also keeps IME off while a masked field
    /// (`TextInput::masked`) has focus.
    fn set_ime_allowed(&mut self, allowed: bool) {
        let _ = allowed;
    }
    /// Experimental: Sends a window command (drag, minimize, maximize, open menu) like the engine's
    /// `Context::window_command`: applied after the current event, the last call within an event wins. Does nothing by
    /// default (a host with no window).
    fn window_command(&mut self, command: WindowCommand) {
        let _ = command;
    }
    /// Experimental: The operating system's light or dark mode, like the engine's `Context::system_theme`; `None` means
    /// unknown. Default `None`.
    fn system_theme(&self) -> Option<SystemTheme> {
        None
    }
    /// Experimental: Loads a font file (TTF, OTF, TTC) from memory like the engine's `Context::load_font`: takes effect
    /// immediately, and [`UiHost::text_generation`] changes. The id is that of the first face of a TTC. Default `Err(Error::Font(..))`: the host loads no fonts.
    fn load_font(&mut self, font_data: Vec<u8>) -> Result<FontId, Error> {
        let _ = font_data;
        Err(no_fonts())
    }
    /// Experimental: The font of the operating system with exactly this family name (the engine's
    /// `Context::system_font`). Default `None`.
    fn system_font(&mut self, family_name: &str) -> Option<FontId> {
        let _ = family_name;
        None
    }
    /// Experimental: Makes `font` the generic family `family` (the engine's `Context::set_generic`);
    /// [`UiHost::text_generation`] changes. Default `Err(Error::Font(..))`.
    fn set_generic(&mut self, family: FontFamily, font: FontId) -> Result<(), Error> {
        let _ = (family, font);
        Err(no_fonts())
    }
    /// Experimental: Creates a texture from `image` like the engine's `Context::create_texture`: takes effect
    /// immediately, the GPU result arrives later as `PlatformEvent::TextureStatus`. Default `Err(Error::Device(..))`:
    /// the host has no renderer.
    fn create_texture(&mut self, image: &DecodedImage) -> Result<TextureHandle, Error> {
        let _ = image;
        Err(no_textures())
    }
    /// Experimental: Replaces the region of size `image` at `origin` (pixels) of `texture` (the engine's
    /// `Context::update_texture`). Default `Err(Error::Device(..))`.
    fn update_texture(
        &mut self,
        texture: TextureHandle,
        origin: (u32, u32),
        image: &DecodedImage,
    ) -> Result<(), Error> {
        let _ = (texture, origin, image);
        Err(no_textures())
    }
    /// Experimental: Destroys `texture` (the engine's `Context::destroy_texture`). Default `Err(Error::Device(..))`.
    fn destroy_texture(&mut self, texture: TextureHandle) -> Result<(), Error> {
        let _ = texture;
        Err(no_textures())
    }
    /// Experimental: The largest side (pixels) of a texture; `None` when there is no renderer yet (default).
    fn max_texture_dimension(&self) -> Option<u32> {
        None
    }
}

/// Lỗi của các hàm texture mặc định của [`UiHost`].
fn no_textures() -> Error {
    Error::Device("this UI host has no GPU renderer".into())
}

/// Lỗi của các hàm phông mặc định của [`UiHost`].
fn no_fonts() -> Error {
    Error::Font("this UI host cannot load fonts".into())
}

impl UiHost for Context<'_> {
    fn measure_text(&mut self, text: &str, style: &TextStyle) -> Size {
        Context::measure_text(self, text, style)
    }
    fn request_redraw(&mut self) {
        Context::request_redraw(self);
    }
    fn request_redraw_after(&mut self, delay: Duration) -> Result<TimerId, Error> {
        Context::request_redraw_after(self, delay)
    }
    fn set_timer_after(&mut self, delay: Duration) -> Result<TimerId, Error> {
        Context::set_timer_after(self, delay)
    }
    fn cancel_timer(&mut self, id: TimerId) -> bool {
        Context::cancel_timer(self, id)
    }
    fn set_redraw_mode(&mut self, mode: RedrawMode) {
        Context::set_redraw_mode(self, mode);
    }
    fn draw(&mut self, list: DisplayList) {
        Context::draw(self, list);
    }
    fn set_cursor(&mut self, icon: CursorIcon) {
        Context::set_cursor(self, icon);
    }
    fn set_ime_cursor_area(&mut self, area: Rect) -> Result<(), Error> {
        Context::set_ime_cursor_area(self, area)
    }
    fn proxy(&self) -> Option<Proxy> {
        Some(Context::proxy(self))
    }
    fn exit(&mut self) {
        Context::exit(self);
    }
    fn text_generation(&self) -> u64 {
        Context::text_generation(self)
    }
    fn set_clipboard_text(&mut self, text: String) -> Result<(), ClipboardError> {
        Context::set_clipboard_text(self, text)
    }
    fn request_clipboard_text(&mut self) {
        Context::request_clipboard_text(self);
    }
    fn set_ime_allowed(&mut self, allowed: bool) {
        Context::set_ime_allowed(self, allowed);
    }
    fn window_command(&mut self, command: WindowCommand) {
        Context::window_command(self, command);
    }
    fn system_theme(&self) -> Option<SystemTheme> {
        Context::system_theme(self)
    }
    fn load_font(&mut self, font_data: Vec<u8>) -> Result<FontId, Error> {
        Context::load_font(self, font_data)
    }
    fn system_font(&mut self, family_name: &str) -> Option<FontId> {
        Context::system_font(self, family_name)
    }
    fn set_generic(&mut self, family: FontFamily, font: FontId) -> Result<(), Error> {
        Context::set_generic(self, family, font)
    }
    fn create_texture(&mut self, image: &DecodedImage) -> Result<TextureHandle, Error> {
        Context::create_texture(self, image)
    }
    fn update_texture(
        &mut self,
        texture: TextureHandle,
        origin: (u32, u32),
        image: &DecodedImage,
    ) -> Result<(), Error> {
        Context::update_texture(self, texture, origin, image)
    }
    fn destroy_texture(&mut self, texture: TextureHandle) -> Result<(), Error> {
        Context::destroy_texture(self, texture)
    }
    fn max_texture_dimension(&self) -> Option<u32> {
        Context::max_texture_dimension(self)
    }
}

impl TextMeasure for Context<'_> {
    fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
        self.measure_text(text, style)
    }
}

/// Lets `&mut dyn UiHost` be passed straight to [`layout`](crate::layouts::layout), without knowing whether the host is
/// real or fake.
impl TextMeasure for dyn UiHost + '_ {
    fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
        self.measure_text(text, style)
    }
}

impl TextMeasure for TextSystem {
    fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
        TextSystem::measure(self, text, style)
    }
}
