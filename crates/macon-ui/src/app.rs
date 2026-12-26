//! The bridge between the UI layer and the engine loop.
//!
//! [`UiHost`] gathers everything the UI needs from its runtime environment (text measurement, timers, drawing, cursor,
//! IME, clipboard). Why it exists: the engine's `Context` **cannot be constructed** outside the engine, so UI logic
//! takes `&mut dyn UiHost` instead of `&mut Context`. As a result layout, painting, events and focus are all testable
//! on the CPU with [`FakeHost`](crate::testing::FakeHost), with no font or GPU.
//!
//! [`UiApp`] implements `engine::platform::App` for a [`Ui`] and is the core of the UI loop; [`run`] opens the window
//! and runs it. Each frame goes through the `view → reconcile → layout → paint → draw` pipeline:
//! - `view` runs only **lazily**, at `RedrawRequested` when something changed (`dirty`), at most once per frame;
//! - when a scroll offset changes (wheel, scrollbar, keys, `UiCx::scroll_into_view`) the next frame only **relays out**
//!   the already built tree (`UiRuntime::needs_relayout`), without calling `view`; virtual list rows
//!   ([`crate::widgets::virtual_list`]) that scrolling brings into the viewport are built from its closure and applied
//!   to that tree;
//! - `RedrawRequested` calls `draw` every frame when [`UiApp::with_draw`] is `true` (the default), even if the draw
//!   list is unchanged from the previous frame (the project owner has not yet allowed the skip-`draw` optimization);
//!   `with_draw(false)` removes that call (view, layout and paint still run);
//! - the app's `Woken`, `Frame` and `Timer` do not request a new frame by themselves: the app schedules one via
//!   [`UiCx`].
//!
//! Input events (pointer, keys, text, IME) go into the widget tree first (hit-test, hover, click, focus, shortcuts;
//! the full order is at `dispatch`); only what widgets do not take is forwarded to [`Ui::on_platform_event`]. A canvas
//! receives its share through its own receiver (`Canvas::on_event`), not through `on_platform_event`.
//! The window title is only set at open time ([`run`]): the engine has `Context::set_title` but `UiHost` and `UiCx` do
//! not wire it up (see [`run`]).

use std::fmt;
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use crate::components::Element;
use crate::components::kinds::list::LIST_TAG;
use crate::components::kinds::split::SplitAxis;
use crate::components::kinds::virtual_list::VIRTUAL_TAG;
use crate::dispatch::{
    self, CanvasInput, Env, InputIndex, InputState, PendingSizes, Routed, UiTimers,
};
use crate::engine::Error;
use crate::engine::clipboard::ClipboardError;
use crate::engine::display_list::DisplayList;
use crate::engine::geometry::{Point, Rect, Size};
use crate::engine::graphics::image::DecodedImage;
use crate::engine::graphics::texture::TextureHandle;
use crate::engine::input::ButtonState;
use crate::engine::platform::{
    self, App, Context, PlatformEvent, SystemTheme, WindowCommand, WindowConfig,
};
use crate::engine::scheduler::{Proxy, TimerId};
use crate::engine::text::{FontFamily, FontId, TextStyle};
use crate::id::{Key as WidgetKey, WidgetId};
use crate::invalidation::{EnvChange, FRESH, Invalidation, InvalidationCounts, classify_env};
use crate::layouts::rich::LayoutText;
use crate::layouts::{
    CheckedLayoutInput, LayoutError, LayoutInput, LayoutTree, TextMeasure, check_layout_input,
    layout_resolved,
};
use crate::paint::{PaintError, PaintInput, paint_measured};
use crate::runtime::{
    EventFlow, KeyPress, OldRows, ReconcileError, ReconcileReport, ResolvedIds, ResolvedTree,
    RowSpan, Ui, UiRuntime,
};
use crate::shortcuts::KeyChord;
use crate::themes::Theme;
use crate::widget_state::canvas::{ClickStep, Life, NoTimers};
use crate::widget_state::scroll::ScrollIntent;
use crate::widget_state::virtual_list::VirtualCalls;
use crate::widgets::list::{self, RowTexts};
use crate::widgets::scroll;
use crate::widgets::tabs::TabFrames;
use crate::widgets::text_area::{self, AreaFrame, AreaFrames};
use crate::widgets::text_input::{
    self, CachedMeasureCaret, CaretBlink, CaretMetrics, CaretStops, ClipboardRequest, FrameInput,
    SegmentWidths, TextEvent, TextFrames, single_line,
};
use crate::widgets::tooltip::TooltipFrame;
use crate::widgets::virtual_list::{self, VirtualListError, Window};

pub use crate::host::UiHost;
pub use crate::runtime::cx::UiCx;

// ---------------------------------------------------------------------------------------------
// UiCx
// ---------------------------------------------------------------------------------------------

impl UiCx<'_> {
    /// Experimental: Marks that `view` must be rebuilt and requests a frame. Several calls within the same event
    /// still produce only one frame.
    pub fn request_redraw(&mut self) {
        *self.dirty = true;
        self.host.request_redraw();
    }

    /// Experimental: Marks that `view` must be rebuilt and schedules a frame after `delay`. `Error::Budget` if the
    /// deadline overflows or there are too many timers. Used to coalesce frames (e.g. many queued `Woken` into one).
    pub fn request_redraw_after(&mut self, delay: Duration) -> Result<TimerId, Error> {
        *self.dirty = true;
        self.host.request_redraw_after(delay)
    }

    /// Experimental: Schedules `PlatformEvent::Timer(id)` to `Ui::on_platform_event` after `delay` (once).
    pub fn set_timer_after(&mut self, delay: Duration) -> Result<TimerId, Error> {
        self.host.set_timer_after(delay)
    }

    /// Experimental: Cancels a timer that has not fired; `false` if the id is unknown, already fired or cancelled.
    pub fn cancel_timer(&mut self, id: TimerId) -> bool {
        self.host.cancel_timer(id)
    }

    /// Experimental: Marks that `view` must be rebuilt at the next frame, WITHOUT requesting a frame.
    pub fn invalidate(&mut self) {
        *self.dirty = true;
    }

    /// Experimental: A handle for background threads to wake the loop (`Some` when running on the real engine).
    pub fn proxy(&self) -> Option<Proxy> {
        self.host.proxy()
    }

    /// Experimental: Exits the loop immediately, **without** emitting `PlatformEvent::CloseRequested`. An app's
    /// self-drawn close button that asks "unsaved changes" must call the same function as `CloseRequested` before
    /// calling `exit`, otherwise the question is skipped (e.g. `examples/custom_header.rs`).
    pub fn exit(&mut self) {
        self.host.exit();
        *self.exited = true;
    }

    /// Experimental: Sends a window command (drag, minimize, maximize, open menu) for an app that draws its own title
    /// bar (`WindowConfig::with_frame(WindowFrame::Custom)`). Applied after the current event; the last call within an
    /// event wins. `Drag` only has effect while the left button is held. Full example: `examples/custom_header.rs`.
    pub fn window_command(&mut self, command: WindowCommand) {
        self.host.window_command(command);
    }

    /// Experimental: The light or dark mode the user set for the operating system; `None` means the system does not say
    /// (not "light"), in which case the app chooses. On the real engine a value exists from the very first event, so an
    /// app run with [`run`] reads it at the first `Resized` in [`Ui::on_platform_event`] to pick the opening `Theme`
    /// (then calls [`UiCx::request_redraw`]); later changes arrive as `PlatformEvent::SystemThemeChanged`. macon-ui
    /// does not change `Theme` by itself. Linux, Android and iOS are always `None` (engine).
    pub fn system_theme(&self) -> Option<SystemTheme> {
        self.host.system_theme()
    }

    /// Experimental: Loads a font file (TTF, OTF, TTC) that the app ships, and returns its id. It can be used at once, on
    /// every later frame until the app ends; there is no way to unload it. Marks that `view` must be rebuilt and requests
    /// a frame, since other text may change too.
    ///
    /// Load fonts at the first `Resized` in [`Ui::on_platform_event`], before the first frame, and put the id in the
    /// theme: [`Typography::family`](crate::themes::Typography::family) for the text of the UI,
    /// [`Typography::mono`](crate::themes::Typography::mono) for monospace text. A TTF or OTF file holds one face: load the bold
    /// and italic files of the family as well, and the engine picks the face from the family name, weight and slant.
    /// A TTC file can hold several faces. All of them are loaded, but the id is that of the first one: the others are
    /// reached only as weights and slants of its family, and a face of another family has no id.
    ///
    /// `Error::Font` when the data holds no usable face, `Error::Budget` over the engine's limit on fonts. The theme is
    /// then unchanged, so the app keeps its text.
    ///
    /// ```no_run
    /// use macon_ui::app::UiCx;
    /// use macon_ui::components::Element;
    /// use macon_ui::engine::platform::PlatformEvent;
    /// use macon_ui::engine::text::FontFamily;
    /// use macon_ui::runtime::{EventFlow, Ui};
    /// use macon_ui::themes::Theme;
    ///
    /// struct App {
    ///     theme: Theme,
    ///     fonts_loaded: bool,
    /// }
    ///
    /// impl Ui for App {
    ///     type Msg = ();
    ///     fn update(&mut self, _msg: ()) {}
    ///     fn view(&self) -> Element<()> {
    ///         Element::label("Hello")
    ///     }
    ///     fn theme(&self) -> Theme {
    ///         self.theme
    ///     }
    ///     fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
    ///         if matches!(event, PlatformEvent::Resized { .. }) && !self.fonts_loaded {
    ///             self.fonts_loaded = true;
    ///             match std::fs::read("assets/MyFont-Regular.ttf").map(|data| cx.load_font(data)) {
    ///                 Ok(Ok(font)) => self.theme.typography.family = FontFamily::Font(font),
    ///                 Ok(Err(error)) => eprintln!("font: {error}"),
    ///                 Err(error) => eprintln!("font file: {error}"),
    ///             }
    ///             // A font of the operating system, when the machine has it.
    ///             if let Some(font) = cx.system_font("Cascadia Mono") {
    ///                 self.theme.typography.mono = FontFamily::Font(font);
    ///             }
    ///         }
    ///         EventFlow::Continue
    ///     }
    /// }
    /// ```
    pub fn load_font(&mut self, font_data: Vec<u8>) -> Result<FontId, Error> {
        let font = self.host.load_font(font_data)?;
        self.request_redraw();
        Ok(font)
    }

    /// Experimental: Finds a font of the operating system by its exact family name, for example `"Consolas"`; `None` when
    /// the machine does not have it. Fonts loaded with [`UiCx::load_font`] are not searched. Changes no text by itself, so
    /// it requests no frame. See the example at [`UiCx::load_font`].
    pub fn system_font(&mut self, family_name: &str) -> Option<FontId> {
        self.host.system_font(family_name)
    }

    /// Experimental: Makes `font` the generic family `family` (`SansSerif`, `Serif` or `Monospace`): all text of that
    /// family changes, including text that does not follow the theme, such as that of a canvas. Marks that `view` must be
    /// rebuilt and requests a frame. `Error::Font` when `family` is not generic or `font` is unknown.
    pub fn set_generic(&mut self, family: FontFamily, font: FontId) -> Result<(), Error> {
        self.host.set_generic(family, font)?;
        self.request_redraw();
        Ok(())
    }

    /// Experimental: Creates a texture from `image`; the app keeps the handle and destroys it itself with
    /// [`UiCx::destroy_texture`] (the UI never destroys it). Takes effect immediately and can be drawn immediately; the
    /// GPU result (`Ready`, `Failed`) arrives at [`Ui::on_platform_event`] as `PlatformEvent::TextureStatus`. Does not
    /// request a frame. To show it, build [`ImageSource::new`](crate::widgets::image::ImageSource::new) from the handle
    /// and the size of `image`.
    ///
    /// `Failed` does not request a frame either: on receiving it the app changes state (e.g. to
    /// `ImageSource::placeholder` or an error message) **and** calls [`UiCx::request_redraw`].
    ///
    /// When the window loses the GPU and gets it back, `PlatformEvent::GpuRestored` is emitted: every handle created
    /// before that is dead (`Error::InvalidHandle`), and the app recreates textures right there (the engine requests a
    /// frame itself).
    ///
    /// The call premultiplies alpha on the UI thread: decode on a background thread and then call [`Proxy::wake`].
    /// Host errors are returned as is: `InvalidSize` when a side exceeds [`UiCx::max_texture_dimension`], `Budget` when
    /// the budget is insufficient, `DeviceLost` when the device is lost, `NoAdapter` when the machine has no adapter
    /// (headless), `Device` when the host has no renderer.
    pub fn create_texture(&mut self, image: &DecodedImage) -> Result<TextureHandle, Error> {
        self.host.create_texture(image)
    }

    /// Experimental: Replaces the region of size `image` at `origin` (pixels) of `texture`. Does **not** request a
    /// frame: call [`UiCx::request_redraw`] to see the new content; `view` need not change since the handle is kept.
    pub fn update_texture(
        &mut self,
        texture: TextureHandle,
        origin: (u32, u32),
        image: &DecodedImage,
    ) -> Result<(), Error> {
        self.host.update_texture(texture, origin, image)
    }

    /// Experimental: Destroys `texture`; the handle is dead immediately. Image elements still using it only paint the
    /// `surface` background, and the frame does not fail.
    ///
    /// A visible element only changes at the next frame, and this call does **not** request a frame. Per the engine
    /// documentation, the texture's bytes are only returned when the GPU is done and the engine knows it: in a window
    /// that needs at least two more frames after the destroy (an idle window holds the bytes until there are more
    /// frames or until a creation runs short of space).
    pub fn destroy_texture(&mut self, texture: TextureHandle) -> Result<(), Error> {
        self.host.destroy_texture(texture)
    }

    /// Experimental: The largest side (pixels) of a texture; `None` when there is no renderer yet.
    pub fn max_texture_dimension(&self) -> Option<u32> {
        self.host.max_texture_dimension()
    }

    /// Experimental: The current scale factor (physical pixels per dp); 1.0 until a `Resized` arrives.
    pub fn scale_factor(&self) -> f32 {
        self.scale_factor
    }

    /// Experimental: The size of the drawing area (dp) from the latest `Resized`; `0 x 0` until one arrives.
    pub fn viewport(&self) -> Size {
        self.viewport
    }

    /// Experimental: The widget holding keyboard focus (`None` if none), right now. To find which widget a key,
    /// `TextInput` or `Ime*` just received by `on_platform_event` was sent to, use
    /// [`UiCx::event_target`], not this function: the two values differ when focus has changed between press and
    /// release, or because of the very message the press emitted.
    pub fn focused(&self) -> Option<&WidgetId> {
        self.runtime.focused()
    }

    /// Experimental: The widget that the event being handled in `Ui::on_platform_event` was sent to: a key press,
    /// repeat, release, `TextInput` and `Ime*` forwarded by an "app-played" widget (focusable, with no behavior of its
    /// own). An app playing a widget uses this to know the target. Rules: press, repeat and release of a key share the
    /// target, the widget that received the press (even if focus changed midway; if the widget is removed while held,
    /// the release is dropped); a `TextInput` accompanying a press goes to the same target as that press; `Ime*` and
    /// text not accompanying a key go to the focused widget. `None` for all other events, and outside
    /// `on_platform_event`.
    pub fn event_target(&self) -> Option<&WidgetId> {
        self.target
    }

    /// Experimental: Moves keyboard focus to widget `id` (requests a frame to draw the focus ring). `true` if `id`
    /// is in the current frame's tree, is focusable and is within the focus scope; then `WidgetState::focused`
    /// and [`UiRuntime::focused`] change immediately.
    ///
    /// The focus ring follows the last input of the user: it is drawn after a key press, and not after a mouse click or a
    /// touch (text inputs always show it; see [`Element::focusable`](crate::components::Element::focusable)).
    ///
    /// Before any input, for example when the application sets the focus at startup, the ring is drawn, and it stays
    /// until the first press of a mouse button or a touch. This is on purpose: Enter or Space may already act on that
    /// widget, and a keyboard user has no other sign of where the focus is. An application that does not want a ring at
    /// startup should not set the focus there; Tab then starts at the first focusable widget.
    ///
    /// A widget scrolled out of a `ScrollView`'s viewport is still focusable and is scrolled into view, even if it
    /// already holds focus (`focus_next` and `focus_prev` do the same).
    ///
    /// If `id` **is** in the current tree but not focusable (disabled, `focusable(false)`, no visible area that
    /// scrolling could reveal either, or outside the focus scope), the call is **rejected immediately**: it returns
    /// `false`, focus does not change, NOTHING is remembered (if the widget qualifies at the next frame it does not
    /// receive focus by itself), and the pending request of an earlier call (if any) is cancelled: the last call
    /// decides. To focus a widget just enabled in the same message, call `focus` at an event after that frame.
    ///
    /// Only when `id` is **not yet** in the current tree (e.g. a widget just added by the very message being
    /// handled, so it has to wait for `view` to rebuild) does the call return `false` but remember the request until
    /// the next frame build: if the widget then appears and is focusable it receives focus, otherwise the request is
    /// dropped. Every other focus change path arriving before that frame cancels the request (focus does not jump by
    /// itself to the widget of an old request): the user clicking a focusable widget, Tab/Shift+Tab, the focus-escape
    /// key combination, losing window focus, and `focus` (successful or rejected), `focus_next`, `focus_prev`,
    /// `blur`. Calling `focus` again for a widget not yet present makes the new request replace the old one.
    pub fn focus(&mut self, id: &WidgetId) -> bool {
        if self.focus.contains(id) {
            self.pending_focus.cancel();
            dispatch::apply_focus_visible(self.focus, self.runtime, self.host, Some(id.clone()));
            true
        } else if self.runtime.contains(id) {
            // Runtime và chỉ mục focus được chốt cùng một khung: có trong runtime mà không có trong chỉ mục
            // nghĩa là widget tồn tại nhưng không đủ điều kiện nhận focus.
            self.pending_focus.cancel();
            false
        } else {
            self.pending_focus.request(id.clone());
            // Quyền cuộn của focus đang chờ tính từ lúc gọi (bộ phân xử, `crate::widgets::scroll`): chỉ thực hiện nếu
            // widget nhận được focus ở khung kế tiếp và không có ý định cuộn nào đến sau.
            self.runtime
                .scroll_intent(ScrollIntent::KeyboardFocus(id.clone()));
            false
        }
    }

    /// Experimental: Focuses the next widget in tree order within the focus scope, wrapping around (like Tab). Changes
    /// nothing if there is no focusable widget.
    pub fn focus_next(&mut self) {
        self.step_focus(false);
    }

    /// Experimental: Focuses the previous widget in tree order, wrapping around (like Shift+Tab).
    pub fn focus_prev(&mut self) {
        self.step_focus(true);
    }

    fn step_focus(&mut self, backwards: bool) {
        self.pending_focus.cancel();
        let runtime = &*self.runtime;
        let active = |list: &WidgetId, row: &WidgetKey| dispatch::is_active_row(runtime, list, row);
        let next = self.focus.step(runtime.focused(), backwards, active);
        let next = next.cloned();
        if next.is_some() {
            dispatch::apply_focus_visible(self.focus, self.runtime, self.host, next);
        }
    }

    /// Experimental: Scrolls so that widget `id` is visible in all of its ancestor `ScrollView`s at the next frame
    /// (scrolling as little as possible; a target taller than the viewport is top-aligned), and requests that frame
    /// (relayout only, `view` is not rebuilt unless the app already marked it). Use it after adding a new item to a
    /// list to bring it into view: a widget just added by the very message being handled is scrolled to at the frame
    /// built right after.
    ///
    /// A frame performs only the **last request**; if `id` is not in that frame the request is dropped (no waiting). A
    /// widget inside no `ScrollView` has nothing to scroll. Focusing with Tab or `focus*` requests this itself; between
    /// this explicit request and a focus-generated one, the **last call** wins in API call order: called after a
    /// `focus` for a widget not yet present (focus request pending), the focus is still performed at the next frame but
    /// that widget is not scrolled to; called before `focus`/`focus_next`/`focus_prev`, the focus scroll wins. The
    /// explicit request is not cancelled by focus changes (mouse, `blur`), but is cancelled by a direct user scroll
    /// action arriving after it and before that frame (pressing or dragging a scrollbar, a wheel or key that a
    /// `ScrollView` takes): the user has just chosen where to look.
    pub fn scroll_into_view(&mut self, id: &WidgetId) {
        self.runtime
            .scroll_intent(ScrollIntent::ScrollIntoView(id.clone()));
        self.host.request_redraw();
    }

    /// Experimental: Scrolls the scroll area `id` (a `scroll_view` or `scroll_row`) to its end at the next frame, and
    /// requests that frame. The end is that of the next frame, so content added by the very message being handled counts.
    /// With [`Element::follow_end`](crate::components::Element::follow_end) the area then follows its end again: call it
    /// from a "jump to latest" button, or when the user sends a message.
    ///
    /// Returns `false`, and does nothing, if `id` is not a scroll area of the current frame. It replaces a pending
    /// [`scroll_into_view`](Self::scroll_into_view) or focus scroll, and one of those called after it wins.
    pub fn scroll_to_end(&mut self, id: &WidgetId) -> bool {
        let found = self.runtime.scroll_to_end(id);
        if found {
            self.host.request_redraw();
        }
        found
    }

    /// Experimental: Removes focus (no widget holds focus); keys only reach `Ui::on_key`. A pending focus-driven scroll
    /// request (earlier Tab, `focus*`, no frame yet) is cancelled with focus; an explicit `scroll_into_view` is kept.
    pub fn blur(&mut self) {
        self.pending_focus.cancel();
        self.runtime.scroll_intent(ScrollIntent::Blur);
        dispatch::apply_focus(self.runtime, self.host, None);
    }

    /// Experimental: Reports the area (dp) of the input caret for the IME candidate window. It is passed down to the
    /// host only when it differs from the area **last actually sent to the host**, whether sent by the app or by the
    /// focused canvas (one shared state); errors (a non-finite area or negative size) are not remembered.
    pub fn set_ime_cursor_area(&mut self, area: Rect) -> Result<(), Error> {
        dispatch::report_ime_area(self.ime_area, self.host, area)
    }

    /// Experimental: Writes `text` to the clipboard ([`UiHost::set_clipboard_text`]), e.g. from an app's "Copy" button.
    /// Host errors are returned as is: `TooLarge` when longer than `MAX_CLIPBOARD_TEXT_BYTES` (engine), `Unavailable`
    /// when the host has no clipboard (the trait default). `Ok` only means the host accepted the command: the engine's
    /// `Context` applies it after the event, drops it when the window is not focused, and does not report operating
    /// system write errors. Do not log `text`.
    pub fn set_clipboard_text(&mut self, text: impl Into<String>) -> Result<(), ClipboardError> {
        self.host.set_clipboard_text(text.into())
    }

    /// Experimental: The text the user has selected in the [`RichText`](crate::widgets::rich_text::RichText) element
    /// `id`; `None` when nothing is selected or `id` is not such an element. For the "Copy" item of the app's context
    /// menu, with [`UiCx::set_clipboard_text`]. Do not log the text.
    pub fn selected_text(&self, id: &WidgetId) -> Option<String> {
        let selection = self.runtime.state(id)?.rich_text.as_ref()?;
        selection.selected().map(str::to_owned)
    }

    /// Experimental: Selects the whole text of the [`RichText`](crate::widgets::rich_text::RichText) element `id` and
    /// requests a frame. `false`: `id` is not a selectable text with content in the current tree. Focus does not change.
    pub fn select_all_text(&mut self, id: &WidgetId) -> bool {
        let selected = self.runtime.select_all_text(id);
        if selected {
            self.host.request_redraw();
        }
        selected
    }

    /// Experimental: Requests a clipboard read ([`UiHost::request_clipboard_text`]). The answer arrives at
    /// [`Ui::on_platform_event`] as `PlatformEvent::ClipboardText` right after the current event; if the host answers
    /// later (after another event) the answer is dropped and does not reach the app. If called in an event that has
    /// `exit`, no answer reaches the app. The engine only reads when the request is sent while handling a key or mouse
    /// button (including the `on_message` of a just-clicked button) and the window has focus; otherwise the answer is
    /// `Err(NotAllowed)`. Exception: if called while handling `ClipboardText` itself (e.g. in `on_platform_event` on
    /// receiving the answer, in an `on_message` caused by the answer or of a canvas callback run at the start of that
    /// pass, or in [`UiApp::post`] with that `handle`'s scope), the request is dropped with no answer (engine, and
    /// [`FakeHost`](crate::testing::FakeHost) too). In [`UiApp::post`] with a stale scope (not from the latest
    /// `handle`), the request still reaches the host but the answer does not reach the app. If an input field also
    /// requests in the same event (`Ctrl+V`, or the confirmation read of `Ctrl+X`), both the field and the app get the
    /// same answer (the engine sends only one). A host with no clipboard (the trait default) does not answer.
    pub fn request_clipboard_text(&mut self) {
        *self.clipboard_asked = true;
        self.host.request_clipboard_text();
    }
}

// ---------------------------------------------------------------------------------------------
// UiError
// ---------------------------------------------------------------------------------------------

/// Experimental: An error while building a frame (see [`UiApp::last_error`]), or when syncing canvas state transitions
/// does not finish within an event (see [`UiApp::settle_error`]).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum UiError {
    /// The `view` tree is invalid (e.g. duplicate keys under the same parent).
    Reconcile(ReconcileError),
    /// Layout refused (e.g. a non-finite viewport).
    Layout(LayoutError),
    /// Painting failed (invalid clip group).
    Paint(PaintError),
    /// Canvas state transitions caused by `Ui::on_message` nested more than `limit` levels deep in one event: the app
    /// keeps changing focus (e.g. each `FocusGained` calls `UiCx::focus` on another canvas, in a cycle). The UI stops
    /// syncing instead of hanging; what was not reported is reported at the next event, and meanwhile keys, text and
    /// IME do not reach a canvas that has not received `FocusGained`.
    SettleLimit {
        /// The maximum number of levels (`MAX_SETTLE_DEPTH`).
        limit: usize,
    },
    /// A virtual list describes its rows wrongly (see [`VirtualListError`]).
    VirtualList(VirtualListError),
}

impl fmt::Display for UiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Reconcile(e) => write!(f, "invalid view tree: {e}"),
            Self::Layout(e) => write!(f, "layout error: {e}"),
            Self::Paint(e) => write!(f, "paint error: {e}"),
            Self::SettleLimit { limit } => write!(
                f,
                "canvas state transitions caused by on_message nested more than {limit} levels in one event \
                 (app keeps moving focus?)"
            ),
            Self::VirtualList(e) => write!(f, "invalid virtual list: {e}"),
        }
    }
}

impl std::error::Error for UiError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Reconcile(e) => Some(e),
            Self::Layout(e) => Some(e),
            Self::Paint(e) => Some(e),
            Self::SettleLimit { .. } => None,
            Self::VirtualList(e) => Some(e),
        }
    }
}

impl From<ReconcileError> for UiError {
    fn from(e: ReconcileError) -> Self {
        Self::Reconcile(e)
    }
}

impl From<LayoutError> for UiError {
    fn from(e: LayoutError) -> Self {
        Self::Layout(e)
    }
}

impl From<PaintError> for UiError {
    fn from(e: PaintError) -> Self {
        Self::Paint(e)
    }
}

impl From<VirtualListError> for UiError {
    fn from(e: VirtualListError) -> Self {
        Self::VirtualList(e)
    }
}

/// Experimental: Deterministic counters of **one** frame: the latest `RedrawRequested` of [`UiApp`] (read through
/// [`UiApp::frame_stats`]). Every field is a count of work (not time), so two runs of the same event sequence
/// give the same values; usable as gates in tests. New fields may be added (`#[non_exhaustive]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct UiFrameStats {
    /// How many times `Ui::view` ran in the frame (0 or 1).
    pub view_calls: u64,
    /// Number of **successful** rebuilds (`view → reconcile → layout` committed) in the frame (0 or 1). A failed build
    /// (duplicate key, broken viewport) has `view_calls = 1` but `rebuilds = 0`. A failing second virtual list apply
    /// (E3, see [`UiApp::last_error`]) is still 1: the frame is committed on the first apply.
    pub rebuilds: u64,
    /// Number of tree widgets that `reconcile` applied, summed over **every apply** of the frame (`applies`): the
    /// rebuild's apply covers the whole tree; the apply a virtual list needs to build new rows, even in a scroll-only
    /// frame that does not call `view`, covers only the lists whose rows changed and everything inside their new rows
    /// (dragging the thumb far: `applies` 1, `view_calls` 0, and widgets outside the list are not counted). 0 when the
    /// frame applied nothing: repaint only, relayout only where existing rows still cover the viewport, or an error before
    /// apply (E1, E2). The next three fields also count per apply like this.
    pub nodes_reconciled: u64,
    /// Number of **newly allocated** nodes in the frame's applies: each widget that newly appears or is reset (changed
    /// kind, or an ancestor changed kind) counts as one, including a virtual list row newly in the built range. 0 when
    /// the tree is unchanged (the runtime is not copied, remaining widgets keep their nodes).
    pub node_allocs: u64,
    /// Number of **surviving** nodes for which the frame's applies compared old and new elements to produce
    /// invalidation bits (ADR 0017 QĐ-2). New or reset nodes are not compared (they get
    /// `STRUCTURE | LAYOUT | PAINT`). 0 when the frame applied nothing.
    pub nodes_classified: u64,
    /// Number of node lifetimes ended in the frame's applies: removed widgets (including virtual list rows leaving the
    /// built range on scroll), plus reset widgets (their old lifetime). 0 when the frame applied nothing.
    pub nodes_removed: u64,
    /// Number of tree nodes carrying each invalidation bit in the frame (fixed right before painting). Bit sources: the
    /// frame's rebuild; and, compared with the latest successful paint:
    /// - widget state (`WidgetState`);
    /// - the text frame of `TextInput` (horizontal scroll, blink phase) and the region frame of `TextArea` (horizontal
    ///   and vertical scroll, blink phase), including when a field starts or stops having a frame;
    /// - environment, on every node: theme, viewport, scale, text generation;
    /// - window focus, on the focused node and every canvas.
    ///
    /// With no paint to compare against (first frame, after a failed paint, or a frame painted on an old layout because
    /// the frame build failed), every node carries all bits. **Not yet** used to skip work: each `RedrawRequested`
    /// still paints the whole tree, and whole-tree layout runs on rebuild or when there is a relayout request (scroll),
    /// as before U-R2.
    pub bit_counts: InvalidationCounts,
    /// Number of whole-tree layout passes in the frame: at most 2 (a second when a scroll-into-view request changes an
    /// offset, or when a virtual list must build more rows after the first pass); 0 when the frame only repaints or
    /// the build failed.
    pub layout_passes: u64,
    /// Number of times the tree, or only the new rows of its virtual lists, was applied to the runtime in the frame: at
    /// most 2. Without a virtual list it is 1 on rebuild, 0 otherwise; a virtual list adds one when it must build other rows (scroll, or a
    /// viewport different from the predicted one).
    pub applies: u64,
    /// Number of virtual list `row` closure calls since the previous frame (including key handling between frames).
    pub row_calls: u64,
    /// Number of virtual list `key_of` closure calls since the previous frame, including during scans.
    pub key_of_calls: u64,
    /// Number of `key_of` scans to find a virtual list's active item again since the previous frame.
    pub virtual_key_scans: u64,
}

/// Đầu vào môi trường của layout **đã áp** (`UiApp::layout`): viewport và tỉ lệ của đầu vào đã kiểm
/// (`CheckedLayoutInput`), thế hệ chữ của bản đo lúc đó. Chỉ ghi cùng lúc với `UiApp::layout` (dựng lại hay layout lại
/// thành công), nên đầu vào mà lần dựng vừa từ chối (viewport hỏng, `view` hỏng) không bao giờ vào đây.
#[derive(Debug, Clone, Copy)]
struct LaidOutEnv {
    viewport: Size,
    scale: f32,
    text_generation: u64,
}

impl LaidOutEnv {
    /// Môi trường của layout dựng từ `checked` với bản đo của thế hệ chữ `text_generation`.
    fn of(checked: &CheckedLayoutInput<'_>, text_generation: u64) -> Self {
        let input = checked.get();
        Self {
            viewport: input.viewport,
            scale: input.scale_factor,
            text_generation,
        }
    }

    /// Số đo chữ của layout `self` còn đúng cho layout `now`.
    fn same_text(&self, now: &Self) -> bool {
        self.text_generation == now.text_generation && self.scale.to_bits() == now.scale.to_bits()
    }

    /// Bit của layout đã áp đổi từ `self` sang `now` (số thực so theo bit, như các setter của runtime).
    fn diff(&self, now: &Self) -> Invalidation {
        let mut bits = Invalidation::NONE;
        if self.viewport.width.to_bits() != now.viewport.width.to_bits()
            || self.viewport.height.to_bits() != now.viewport.height.to_bits()
        {
            bits |= classify_env(EnvChange::Viewport);
        }
        if self.scale.to_bits() != now.scale.to_bits() {
            bits |= classify_env(EnvChange::ScaleFactor);
        }
        if self.text_generation != now.text_generation {
            bits |= classify_env(EnvChange::TextGeneration);
        }
        bits
    }
}

/// Môi trường của một lần vẽ thành công (mốc so của bit môi trường ở các khung sau, `UiApp::seal_invalidation`). Mọi
/// trường là **đúng giá trị mà lần vẽ đó đọc**, từ trạng thái đã chốt: không trường nào lấy từ đầu vào mà lần dựng khung
/// đã từ chối (`changes/U-R2.md`, bảng "Trường mốc").
#[derive(Debug, Clone, Copy)]
struct PaintedEnv {
    /// Theme của cây đã dựng (`UiApp::theme`: chỉ đổi cùng lần dựng thành công; layout và vẽ cùng đọc).
    theme: Theme,
    /// Đầu vào của layout đã áp (`UiApp::laid_out`); `None` khi chưa có layout nào được áp.
    layout: Option<LaidOutEnv>,
    /// Tỉ lệ của painter (`UiApp::scale`, đã lọc ở `Resized`): khác tỉ lệ của layout khi lần dựng từ chối viewport đi
    /// kèm tỉ lệ mới. Chỉ vẽ đọc nó trên layout cũ.
    paint_scale: f32,
    /// Thế hệ chữ của lần vẽ (khoá canvas K6, chữ do host vẽ): khác thế hệ của layout khi font đổi mà lần dựng lỗi.
    paint_text_generation: u64,
    /// Focus của cửa sổ, vẽ đọc thẳng: vòng focus của nút đang focus và painter của mọi canvas.
    window_focused: bool,
}

impl PaintedEnv {
    /// Bit môi trường (toàn cây) từ `self` (khung trước) sang `now`, và focus của cửa sổ có đổi không (cho `PAINT` trên
    /// nút đang focus và mọi canvas, `UiRuntime::seal_frame_bits`). Đầu vào của layout đã áp cho bit của
    /// `classify_env`; tỉ lệ hay thế hệ chữ chỉ painter đọc (layout giữ đầu vào cũ) cho `PAINT`.
    fn diff(&self, now: &Self) -> (Invalidation, bool) {
        let mut bits = Invalidation::NONE;
        if self.theme != now.theme {
            bits |= classify_env(EnvChange::Theme);
        }
        bits |= match (&self.layout, &now.layout) {
            (Some(before), Some(after)) => before.diff(after),
            (None, None) => Invalidation::NONE,
            _ => {
                classify_env(EnvChange::Viewport)
                    | classify_env(EnvChange::ScaleFactor)
                    | classify_env(EnvChange::TextGeneration)
            }
        };
        if self.paint_scale.to_bits() != now.paint_scale.to_bits()
            || self.paint_text_generation != now.paint_text_generation
        {
            bits |= Invalidation::PAINT;
        }
        (bits, self.window_focused != now.window_focused)
    }
}

// ---------------------------------------------------------------------------------------------
// UiApp
// ---------------------------------------------------------------------------------------------

/// Số tầng chuyển trạng thái lồng nhau tối đa trong một lần settle (chặn vòng vô hạn khi app đổi focus qua lại ở mỗi
/// `FocusGained`). Settle bắt đầu ở tầng 1; mỗi `on_message` của một chuyển trạng thái mà **đổi focus** (thứ duy nhất
/// `UiCx` đổi được và sinh ra chuyển trạng thái mới) đưa phần còn lại xuống một tầng. Một `on_message` ở tầng này mà còn
/// đổi focus thì UI dừng settle (`UiError::SettleLimit` nếu còn việc). Việc không do `on_message` sinh ra (`Resized` của
/// nhiều canvas, nhiều thông báo mất trạng thái) không tốn tầng: chúng hữu hạn.
const MAX_SETTLE_DEPTH: usize = 8;

/// Bản đo chữ bọc một `&mut dyn UiHost` (không upcast được `dyn UiHost` sang `dyn TextMeasure`).
struct HostMeasure<'a>(&'a mut dyn UiHost);

impl TextMeasure for HostMeasure<'_> {
    fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
        self.0.measure_text(text, style)
    }
}

/// Chạy `f` với `CaretMetrics` của host ([`UiHost::caret_metrics`]), không có thì với bản đo theo đoạn trên
/// `measure_text` của host, nhớ bề rộng đoạn trong `cache` (thế hệ chữ `generation`). Chỗ duy nhất chọn bản đo con trỏ;
/// chỉ việc dựng khung đã vẽ đo chữ (hit-test chuột tra bảng của khung, không đo).
fn with_caret_metrics<R>(
    host: &mut dyn UiHost,
    cache: &mut SegmentWidths,
    generation: u64,
    f: impl FnOnce(&mut dyn CaretMetrics) -> R,
) -> R {
    if let Some(metrics) = host.caret_metrics() {
        return f(metrics);
    }
    f(&mut CachedMeasureCaret {
        measure: HostMeasure(host),
        cache,
        generation,
    })
}

/// Nguồn số đo trên host của layout ([`LayoutText`]) và của hàng danh sách ([`list::RowHost`], quy tắc duy nhất ở đó): bề
/// rộng **liền chuỗi** từ [`UiHost::measure_text`] của chính chuỗi; bảng vị trí con trỏ qua [`with_caret_metrics`] (cùng bản
/// đo và bộ nhớ đoạn với ô nhập). Hàng danh sách chỉ dùng bảng để đề xuất chỗ cắt.
struct HostText<'a> {
    host: &'a mut dyn UiHost,
    cache: &'a mut SegmentWidths,
    generation: u64,
}

impl TextMeasure for HostText<'_> {
    fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
        self.host.measure_text(text, style)
    }
}

impl LayoutText for HostText<'_> {
    fn caret_stops(&mut self, text: &str, style: &TextStyle) -> CaretStops {
        list::RowHost::caret_stops(self, text, style)
    }
}

impl list::RowHost for HostText<'_> {
    fn caret_stops(&mut self, text: &str, style: &TextStyle) -> CaretStops {
        with_caret_metrics(&mut *self.host, self.cache, self.generation, |metrics| {
            CaretStops::measure(metrics, text, style)
        })
    }

    fn text_width(&mut self, text: &str, style: &TextStyle) -> f32 {
        self.host.measure_text(text, &single_line(style)).width
    }
}

/// Layout `tree`, chốt state phụ thuộc layout và dựng chỉ mục input của **một** khung: dùng chung cho `rebuild` (cây
/// mới) và `relayout` (cùng cây, chỉ độ lệch cuộn đổi). Không có đường lỗi: nơi gọi đã kiểm cây (`ResolvedTree`, trùng
/// khoá) và đầu vào layout (`CheckedLayoutInput`, viewport) **trước** khi đổi `runtime`/`input` (kiểm trước rồi áp).
///
/// Thứ tự: layout (đọc độ lệch cuộn trong `runtime`) → ghi độ lệch đã kẹp về `runtime` → chỉ mục input → ngăn xếp
/// modal (focus vào modal vừa mở, trả về khi modal đóng: `dispatch::settle_overlays`) → focus đang chờ, capture → focus
/// do modal đặt mà còn giữ được thì xin cuộn vào tầm nhìn (`ScrollIntent::ModalFocus`) → thực hiện yêu cầu cuộn vào tầm
/// nhìn (`scroll_into_view`, focus bằng phím, focus do modal); nếu có độ lệch đổi thì layout và chỉ mục tính lại một lần
/// với độ lệch mới (rồi focus/capture chốt lại); danh sách ảo còn thiếu hàng thấy được thì hàng được dựng và cây được áp lần
/// thứ hai ngay trước lượt tính lại đó → quên phím của widget đã mất hay ra ngoài phạm vi focus → hover/con trỏ.
///
/// Riêng hàm này là lượt `layout` với bản đo chữ của `host`; các bước trên nằm ở [`build_frame`].
fn layout_pass<Msg>(
    tree: &ResolvedTree<'_, Msg>,
    input: &CheckedLayoutInput<'_>,
    runtime: &UiRuntime,
    texts: &mut TextSource<'_>,
    previous: Option<&LayoutTree>,
    host: &mut dyn UiHost,
) -> LayoutTree {
    let mut measure = HostText {
        host,
        cache: texts.cache,
        generation: texts.generation,
    };
    layout_resolved(tree, input, &mut measure, runtime, previous)
}

/// Bộ nhớ số đo chữ mà layout của một khung dùng.
struct TextSource<'a> {
    cache: &'a mut SegmentWidths,
    generation: u64,
}

/// Những gì một lần dựng khung ([`build_frame`]) cần biết về khung trước và về lần `reconcile` của nó.
struct FrameDelta<'a> {
    /// Khung đã vẽ của các thanh tab ở lần vẽ cuối (`UiApp::frames`): `settle_tabs` và `sync_pointer` đọc nó.
    painted: &'a TabFrames,
    /// Widget bị gỡ hoặc reset, và widget mới hoặc bị reset, ở lần áp vừa rồi (rỗng khi chỉ layout lại).
    lives: Lives,
    texts: TextSource<'a>,
    /// Layout đang giữ, khi số đo chữ của nó còn đúng ([`LaidOutEnv::same_text`]): `RichText` không đổi thì không đo lại.
    previous: Option<&'a LayoutTree>,
}

/// Các đời widget mà những lần áp của một khung kết thúc và bắt đầu.
#[derive(Debug, Default)]
struct Lives {
    /// Bị gỡ hoặc reset: `Keyboard::frame_committed`, `settle_overlays`, `dispatch::frame_committed`.
    gone: Vec<WidgetId>,
    /// Mới hoặc bị reset: `settle_tabs`.
    fresh: Vec<WidgetId>,
}

impl Lives {
    fn of(report: &ReconcileReport) -> Self {
        let added = report.added.iter().chain(&report.reset);
        let removed = report.removed.iter().chain(&report.reset);
        Self {
            gone: removed.cloned().collect(),
            fresh: added.cloned().collect(),
        }
    }
}

/// Kết quả của một lần dựng khung.
struct Built<Msg> {
    layout: LayoutTree,
    index: InputIndex<Msg>,
    /// Danh sách ảo phải dựng thêm hàng: cây đã đưa vào có hàng mới, và đã được áp thêm.
    grown: bool,
    /// Widget bị gỡ hoặc reset trong khung.
    gone: Vec<WidgetId>,
    /// Lỗi không huỷ khung: của lần áp thứ hai, khung chốt trên lần áp đầu (hợp đồng E3); hoặc có danh sách ảo lồng.
    error: Option<UiError>,
}

/// Áp `tree` (đã kiểm) vào `runtime` bằng `apply` ([`UiRuntime::apply`] hay [`UiRuntime::apply_rows`]), ghi dải hàng `windows` mà nó mang, và cộng bộ đếm.
fn apply_tree<Msg>(
    runtime: &mut UiRuntime,
    tree: &ResolvedTree<'_, Msg>,
    apply: impl FnOnce(&mut UiRuntime) -> ReconcileReport,
    windows: &[Window],
    stats: &mut UiFrameStats,
) -> Lives {
    let allocs_before = runtime.node_allocs();
    let report = apply(runtime);
    // Widget trong ô mất cùng hàng của nó (hàng cuộn ra khỏi dải dựng, hay bị xoá): danh sách nhận focus, không để rơi mất.
    if let Some(lost) = &report.focus_cleared {
        let mut lists = tree
            .widgets()
            .iter()
            .filter(|widget| widget.tag == LIST_TAG || widget.tag == VIRTUAL_TAG);
        if let Some(list) = lists.find(|widget| lost.is_descendant_of(&widget.id)) {
            runtime.set_focus(Some(list.id.clone()));
        }
    }
    for window in windows {
        let rows = window.rows.clone();
        runtime.materialized(&window.id, rows, window.grid.clone(), window.shift);
    }
    stats.applies += 1;
    stats.node_allocs += runtime.node_allocs() - allocs_before;
    stats.nodes_reconciled += runtime.reconciled();
    stats.nodes_classified += runtime.classified();
    stats.nodes_removed += (report.removed.len() + report.reset.len()) as u64;
    Lives::of(&report)
}

/// Dựng hàng của `windows` ngay trên `tree` và đưa `ids` về cây mới; trả các hàng cũ và đoạn của chúng. Không chép, cũng không gán
/// lại id cho phần còn lại của cây. Lỗi thì `tree` và `ids` như cũ; không đổi gì khác ngoài bộ đếm lời gọi closure.
fn fill_rows<Msg>(
    tree: &mut Element<Msg>,
    ids: &mut ResolvedIds,
    windows: &[Window],
    runtime: &mut UiRuntime,
) -> Result<(OldRows<Msg>, Vec<RowSpan>), UiError> {
    let mut calls = VirtualCalls::default();
    let filled = virtual_list::fill(tree, windows, &mut calls);
    runtime.count_virtual_calls(calls);
    let old = filled?;
    match ids.refill(tree, &old) {
        Ok(spans) => Ok((old, spans)),
        Err(e) => {
            old.restore(tree);
            Err(e.into())
        }
    }
}

/// `tree` (với id `ids`) đã được áp; khi trả về nó là cây của lần áp cuối, có thể thêm hàng (`Built::grown`).
fn build_frame<Msg: Clone>(
    (tree, ids): (&mut Element<Msg>, ResolvedIds),
    checked: &CheckedLayoutInput<'_>,
    runtime: &mut UiRuntime,
    input: &mut InputState,
    delta: FrameDelta<'_>,
    stats: &mut UiFrameStats,
    host: &mut dyn UiHost,
) -> Built<Msg> {
    let mut resolved = ids.of(tree);
    let theme = checked.get().theme;
    let scale = checked.get().scale_factor;
    let Lives { mut gone, fresh } = delta.lives;
    let (mut texts, previous) = (delta.texts, delta.previous);
    let mut tree_layout = layout_pass(&resolved, checked, runtime, &mut texts, previous, host);
    stats.layout_passes += 1;
    // Danh sách ảo đo chiều cao hàng: mỗi lượt layout có thể cho số đo mới, nên khung có thể cần thêm vài lượt.
    let measures = !tree_layout.row_grids().is_empty();
    commit_layout(runtime, &tree_layout, scale);
    if !measures {
        scroll::settle_ends(runtime, &tree_layout);
    }
    // Chỉ mục input, focus đang chờ và hover được chốt cùng khung.
    let mut index = InputIndex::build(resolved.root(), &tree_layout, runtime);
    // Hàng hoạt động của mọi danh sách trỏ vào một hàng đang có (mục bị xoá, nhóm thu...) trước khi focus, cuộn và vẽ đọc nó.
    dispatch::settle_active(&index, runtime);
    // Tab chọn nằm trong dải đã vẽ (reset, chèn tab, tab chọn đổi...), trừ độ lệch người dùng đã chọn. Cuộn của
    // `ScrollView` (kể cả lần layout lại do `scroll::reveal` dưới đây) chỉ dời thanh theo chiều dọc, không đổi hình học
    // của dải, nên một lần là đủ.
    dispatch::settle_tabs(delta.painted, &index, runtime, &fresh, theme, scale);
    // Modal mở/đóng đổi focus (vào modal, trả về) trước khi `UiCx::focus` đang chờ và phạm vi focus được áp. Chỉ layout
    // lại (`gone` rỗng, cùng cây) thì ngăn xếp không đổi và focus không đổi.
    let modal_focus = dispatch::settle_overlays(&index, runtime, &gone);
    // Thanh tab đang focus mất cùng bảng cuối của nó: focus theo bảng, trừ khi app đã xin chỗ khác.
    let follow = dispatch::dock::follow_focus(&index, runtime, input);
    let wanted = input.keyboard.pending_focus.take().or(follow);
    dispatch::settle_focus(&index.focus, runtime, wanted);
    dispatch::settle_capture(&index, runtime);
    // Widget ban đầu của modal (hay đích trả về) nằm trong `ScrollView` phải hiện ra như focus bằng phím. Báo SAU
    // `settle_focus`: `UiCx::focus` đang chờ thắng focus của modal, và khi đó yêu cầu cuộn của chính nó còn nguyên.
    if let Some(target) = modal_focus.filter(|target| runtime.focused() == Some(target)) {
        runtime.scroll_intent(ScrollIntent::ModalFocus(target));
    }
    let shown = runtime.take_scroll_request();
    let reveal = |runtime: &mut UiRuntime, layout: &LayoutTree| {
        let target = shown.as_ref();
        target.is_some_and(|target| scroll::reveal(runtime, layout, target, theme, scale))
    };
    let mut moved = reveal(runtime, &tree_layout);
    // Danh sách ảo: độ lệch cuộn của khung nay đã cố định, nên dải hàng thấy được tính từ layout đầu là dải của layout cuối
    // (`virtual_list::visible`). Còn thiếu hàng thì dựng ngay trên cây và áp lần hai; không có lần thứ ba, trừ khi có danh
    // sách đo chiều cao hàng: hàng vừa đo thấp hơn ước lượng thì vùng nhìn còn hở, và đích cuộn tới có thể đã dời.
    let mut grown = false;
    let mut error = None;
    for round in 0..MAX_MEASURE_ROUNDS {
        let windows = virtual_list::missing(&resolved, &tree_layout, runtime, checked.get(), round);
        if windows.is_empty() && !moved {
            break;
        }
        if moved {
            // Chỗ vừa cuộn tới thay chỗ đang đọc lúc đầu khung.
            let target = shown.as_ref();
            let holds = virtual_list::holds(&tree_layout, runtime, checked.get(), target);
            runtime.set_holds(holds);
        }
        if windows.is_empty() {
            // Cùng cây và cùng đầu vào đã kiểm với lần layout đầu: layout lại với độ lệch mới.
            (tree_layout, index) = layout_again(
                &resolved,
                checked,
                runtime,
                (&mut texts, &tree_layout),
                stats,
                host,
            );
        } else {
            let mut ids = resolved.into_ids();
            match fill_rows(tree, &mut ids, &windows, runtime) {
                Ok((rows, spans)) => {
                    resolved = ids.of(tree);
                    let apply =
                        |runtime: &mut UiRuntime| runtime.apply_rows(&resolved, &rows, &spans);
                    let lives = apply_tree(runtime, &resolved, apply, &windows, stats);
                    gone.extend(lives.gone);
                    (tree_layout, index) = layout_again(
                        &resolved,
                        checked,
                        runtime,
                        (&mut texts, &tree_layout),
                        stats,
                        host,
                    );
                    grown = true;
                }
                // E3: chốt khung trên lần áp trước đó. Độ lệch mà `scroll::reveal` vừa ghi được trả về đúng độ lệch của layout
                // đó, và yêu cầu cuộn (đã lấy ra) bị bỏ.
                Err(e) => {
                    resolved = ids.of(tree);
                    scroll::restore_offsets(runtime, &tree_layout, scale);
                    error = Some(e);
                    break;
                }
            }
        }
        if !measures {
            break;
        }
        commit_layout(runtime, &tree_layout, scale);
        moved = round < MAX_REVEALS && reveal(runtime, &tree_layout);
    }
    runtime.set_holds(Vec::new());
    if measures {
        scroll::settle_ends(runtime, &tree_layout);
    }
    // Phím đang giữ mà đích bị xoá, đặt lại hoặc ra ngoài phạm vi focus mới (modal vừa mở phía trên nó) bị quên, dù
    // đích đó chuyển tiếp hay là `ScrollView` đang cuộn theo lần lặp.
    input
        .keyboard
        .frame_committed(&gone, |id| dispatch::key_target_in_scope(&index, id));
    dispatch::rich_text::sync(&index, runtime);
    dispatch::sync_pointer(&index, runtime, input, host, delta.painted, false);
    // Danh sách lồng không có hàng: khung vẫn dùng được nên không từ chối, chỉ báo.
    let error = error.or_else(|| virtual_list::nested(&resolved).map(UiError::from));
    runtime.clear_relayout();
    Built {
        layout: tree_layout,
        index,
        grown,
        gone,
        error,
    }
}

/// Số lần nhiều nhất một khung dựng thêm hàng và layout lại cho các danh sách ảo đo chiều cao hàng. Mỗi lần nới dải gấp đôi, nên vài
/// lần là đủ cả khi ước lượng cao gấp trăm lần hàng thật; con số này chỉ chặn vòng lặp vô hạn.
const MAX_MEASURE_ROUNDS: u32 = 32;
/// Số lần nhiều nhất trong đó đích của yêu cầu cuộn vào tầm nhìn được chỉnh lại theo số đo mới.
const MAX_REVEALS: u32 = 4;

/// Ghi vào `runtime` những gì một lượt layout quyết định: chiều cao hàng đo được, và độ lệch cuộn.
fn commit_layout(runtime: &mut UiRuntime, layout: &LayoutTree, scale: f32) {
    for (list, grid) in layout.row_grids() {
        runtime.set_row_grid(list, grid);
    }
    scroll::sync_offsets(runtime, layout, scale);
}

/// Một lượt layout sau lượt đầu của khung (`last`: lượt ngay trước), với độ lệch cuộn và cây mới nhất; focus và capture chốt lại trên
/// nó.
fn layout_again<Msg: Clone>(
    resolved: &ResolvedTree<'_, Msg>,
    checked: &CheckedLayoutInput<'_>,
    runtime: &mut UiRuntime,
    (texts, last): (&mut TextSource<'_>, &LayoutTree),
    stats: &mut UiFrameStats,
    host: &mut dyn UiHost,
) -> (LayoutTree, InputIndex<Msg>) {
    let tree_layout = layout_pass(resolved, checked, runtime, texts, Some(last), host);
    stats.layout_passes += 1;
    let index = InputIndex::build(resolved.root(), &tree_layout, runtime);
    dispatch::settle_focus(&index.focus, runtime, None);
    dispatch::settle_capture(&index, runtime);
    (tree_layout, index)
}

/// Một khung đã chốt (dựng lại hay layout lại).
#[derive(Debug, Default)]
struct Committed {
    /// Widget bị gỡ hoặc reset trong khung.
    gone: Vec<WidgetId>,
    /// Lỗi không huỷ khung (`Built::error`).
    error: Option<UiError>,
}

/// Experimental: The engine event that a [`UiApp::handle`] call processed, returned by that very `handle` (a new value
/// per `handle`). [`UiApp::post`] takes it to know which event a message belongs to: the app's clipboard read request
/// in `post` is only recorded when the scope is from the **latest** `handle` of **that same** `UiApp` (see
/// [`UiApp::post`]): a scope carries the identity of the `UiApp` that returned it, so another `UiApp`'s scope is never
/// accepted, even with the same event number.
///
/// There is no public constructor, so `post` can only be called with a scope that a `handle` returned:
///
/// ```compile_fail,E0451
/// let _ = macon_ui::app::EventScope { instance: 0, event: 0 };
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventScope {
    /// Định danh của `UiApp` đã trả scope (`NEXT_APP`).
    instance: u64,
    /// Số của lần `handle` đã trả scope, trong `UiApp` đó.
    event: u64,
}

/// Định danh kế tiếp cho một `UiApp` mới ([`UiApp::new`]): mỗi `UiApp` một giá trị, không cấp lại (bộ đếm 64 bit chỉ quay
/// vòng sau 2^64 lần tạo). `Relaxed` đủ: chỉ cần mỗi lần lấy một giá trị khác, không cần thứ tự với bộ nhớ khác.
static NEXT_APP: AtomicU64 = AtomicU64::new(0);

/// Experimental: Runs a [`Ui`] on the engine loop: implements `engine::platform::App`.
///
/// The core is [`UiApp::handle`], which takes `&mut dyn UiHost` and so is testable with
/// [`FakeHost`](crate::testing::FakeHost) without a window, font or GPU. Rules:
/// - `Resized` stores the size and scale factor (a non-finite or non-positive scale is discarded, keeping the old one),
///   marks for rebuild, requests **one** frame (then forwards to
///   [`Ui::on_platform_event`] so the app knows when things start, e.g. to get a `Proxy`). A size with a zero dimension
///   (minimized window) reaches the app unchanged, but layout keeps the last non-empty viewport: focus, composing
///   text and scroll positions are preserved and canvases do not get a size-0 `Resized` because of minimizing;
/// - widget messages go through [`Ui::on_message`]: a whole batch in one event produces only **one** frame;
/// - input (pointer, keys, text, IME) goes into the widget tree first, in the order at `dispatch`; messages widgets
///   emit go through `on_message`; app-level shortcuts through [`Ui::on_key`]; only what widgets do not take reaches
///   `on_platform_event`. Hover, press and focus changes request a frame without rebuilding `view`, except keys: every
///   key press calls `on_key` (needs `&mut self`) and so marks for rebuild, even a Tab that only changes focus; if
///   `on_key` returns [`EventFlow::Handled`] the UI requests **one** frame (shortcuts usually change state), if it
///   returns `Continue` it does not (the key proceeds in the order at `dispatch`; the app requests a frame itself if
///   it changed state); the only exception: a key that a
///   `ScrollView` uses (arrows, PageUp/PageDown, Home/End) only requests a layout/paint frame, without rebuilding
///   `view`, unless `on_key` marked it itself (`UiCx::invalidate`, `request_redraw*`) or the rebuild flag was already
///   set;
/// - `Woken` and `Frame` only reach `on_platform_event` and do NOT request a frame; `FocusChanged` goes there too, and
///   the UI remembers the window focus state (requests a frame on change, since the focus ring is drawn differently),
///   and cancels capture on focus loss;
/// - a canvas gets its events through `Canvas::on_event` (section "Canvas" at `dispatch`): messages it returns go
///   through `on_message` like other widget messages. Every call to a canvas receiver goes through **one** gate (the
///   order table in `changes/U-CANVAS.md`): the receiver is called for **one** event, then the `on_message` of the
///   message it returned runs immediately, before any receiver is called again. Canvas state transitions (focus,
///   hover, capture) are reported within the event causing them, one by one, including changes made by `on_message`
///   (after **each** `on_message` the UI syncs at once, before the next message in the batch; at most
///   `MAX_SETTLE_DEPTH` nesting levels, beyond that [`UiApp::settle_error`]); keys, text, IME, pointer events and
///   canvas `WindowFocus` are delivered **after** all pending state transitions have been delivered and their
///   `on_message` has run, to the target computed at delivery time (keys, text, IME: by focus; pointer: capture owner,
///   hover or point target, not by focus); a frame's `Resized` and state transitions caused by committing that frame
///   are reported **after** the frame is drawn (`paint` then `draw`) and before `handle` returns, i.e. before the next
///   frame;
/// - `Timer(id)` reaches the app only when `id` is not an internal UI timer (double-click deadline, text field caret
///   blink, including a cancelled blink timer the host reports as fired: its late event is dropped);
/// - text input fields (`TextInput`, U8b): keys, text, IME, mouse press and drag to them go through the same delivery
///   gate as canvases (they do not reach `on_platform_event`); `on_change` only fires when the committed string
///   changes. Before each paint `UiApp` builds the painted frames of the fields (one measurement with
///   `UiHost::caret_metrics`); after painting, the caret box of the focused field (clipped to the visible area) is
///   reported as the IME area when it changes. At the end of each `handle`/`post`, the caret blink is synced: **one**
///   internal timer if and only if a field is focused and the window has focus (the old timer is cancelled before a
///   new one is created); when a field loses focus while IME is composing, the unfinished text is committed into that
///   same field and the IME session ends ([`UiHost::set_ime_allowed`]); if app code has run since the latest `view`
///   was built, the text is committed after the rebuild (inserted into the new value), without overwriting the value
///   the app just set;
/// - `CloseRequested` exits unless `on_platform_event` returns [`EventFlow::Handled`];
/// - every event forwarded to the app marks `view` for rebuild at the next frame (the app has `&mut self` so it
///   may have changed state);
/// - scroll (`PlatformEvent::Scroll`) on a tab bar or a `ScrollView` that can still scroll is handled by the UI (see
///   `dispatch`) and does not reach the app; a scroll offset change only makes the next frame relay out, without
///   rebuilding `view` (virtual list: new rows entering the viewport are built from its `row` closure);
/// - `RedrawRequested` rebuilds (`view`, `reconcile`, `layout`) when marked, always `paint`s and, when
///   [`with_draw`](Self::with_draw) is `true` (the default), `draw`s exactly once. If the build fails, the frame keeps
///   the tree, layout and runtime state (including capture) of the last good frame (or empty) and the error is in
///   [`UiApp::last_error`]. The only exception (E3): when the **second** apply a virtual list needs after the
///   scroll-into-view step is rejected, the frame does not keep the previous good frame but is **committed** on its
///   own first apply (see [`last_error`](Self::last_error)). A paint error (`UiError::Paint`) lives only until the
///   next successfully painted frame;
/// - at the start of each `handle`, `UiApp` reads [`UiHost::text_generation`] once: a value different from the previous
///   read (the engine's fonts or generic families changed) marks for rebuild and requests a frame, then passes the
///   text generation into [`PaintInput::text_generation`] (row K6 of the canvas cache key). It is only read here, so a
///   font change is seen **at the next `handle`** (any event). The engine's font change path
///   (`Context::set_font_config`, `load_font`, `set_generic`) exists only in `App::event`, i.e. always inside an
///   event: changed BEFORE that event's `handle` call it is seen at that very event;
///   changed AFTER `handle`, the app calls `Context::request_redraw` itself to get a frame right away
///   (`RedrawRequested` also goes through `handle`), otherwise it is seen at whatever event comes next.
///
/// - copy, cut, paste in input fields (`Ctrl+C`/`X`/`V`, `Ctrl+Insert`, `Shift+Insert`, `Shift+Delete`): `UiApp` does
///   what the field asks on the host ([`UiHost::set_clipboard_text`], [`UiHost::request_clipboard_text`]). The
///   `ClipboardText` answer to a read request must arrive **right after** the requesting event (one `handle` call plus
///   the [`post`](Self::post)s with the scope it returned are one event, like one `App::event`), before any other
///   event, as in the engine; if it arrives after another event (input, timer, focus change, IME...) it is
///   **dropped**: no paste, cut does not delete (cut is just copy), nothing reaches the app. `UiApp` does not support
///   a host that answers late. Changing host (rerunning on a new engine) and `exit` drop the pending request. Paste:
///   the answer reaches the requesting field as committed text (same gate as IME commit: exactly the field **lifetime**
///   that asked, field still focused, not disabled, window has focus). Cut: writes then requests a read back in the
///   same event; the selection is only deleted when the answer is `Ok` and matches the written string byte for byte
///   (the field still passes that gate, selection unchanged), otherwise cut is just copy. The answer reaches
///   `on_platform_event` only when the app requested in that event via
///   [`UiCx::request_clipboard_text`]. The full rules are in the "Clipboard" section of
///   [`crate::widgets::text_input`].
///
/// Does not change the window title after opening (see [`run`]).
pub struct UiApp<A: Ui> {
    app: A,
    runtime: UiRuntime,
    layout: LayoutTree,
    tree: Option<Element<A::Msg>>,
    theme: Theme,
    size: Size,
    scale: f32,
    /// Giá trị `UiHost::text_generation` thấy ở lần đọc gần nhất (`None`: chưa đọc, hoặc engine vừa đổi ở lượt chạy lại).
    host_text_generation: Option<u64>,
    /// Thế hệ chữ của **UI**: tăng mỗi lần giá trị của host đổi (và khi chạy lại trên engine mới, nơi giá trị của hai
    /// engine không so được với nhau). Đây là giá trị đi vào `PaintInput::text_generation`; chỉ so bằng/khác.
    text_generation: u64,
    window_focused: bool,
    dirty: bool,
    /// Hẹn giờ nội bộ của UI (nhấp đúp, và hẹn nội bộ đã huỷ chưa giao): đường huỷ duy nhất `UiTimers::cancel`.
    ui_timers: UiTimers,
    index: InputIndex<A::Msg>,
    /// Các chỉ mục đã bị thay, cũ trước, giữ từ lúc chốt khung tới khi mọi thông báo mất trạng thái của các đời vừa kết thúc
    /// đã giao cho bộ nhận của chúng. Nhiều hơn một khi một khung vừa dựng lại vừa layout lại (`reveal_caret`): mỗi lần có thể
    /// kết thúc đời của các canvas khác nhau.
    retired: Vec<InputIndex<A::Msg>>,
    input: InputState,
    /// Khung đã vẽ của các thanh tab ở lần vẽ cuối (nguồn duy nhất cho hit-test của thanh tab, `dispatch`).
    frames: TabFrames,
    present: bool,
    view_count: usize,
    last_error: Option<UiError>,
    /// `UiError::SettleLimit` của lần `handle`/`post` gần nhất (xem [`UiApp::settle_error`]).
    settle_error: Option<UiError>,
    /// Khung đã vẽ của các ô nhập văn bản ở lần vẽ **thành công** cuối (rỗng sau một lần vẽ lỗi): nguồn duy nhất của
    /// hit-test và kéo chọn chuột, vị trí con trỏ, vùng chọn và vùng IME của ô.
    text_frames: TextFrames,
    /// Khung đã vẽ của các ô nhiều dòng (`TextArea`) ở lần vẽ thành công cuối (như `text_frames`).
    area_frames: AreaFrames,
    /// Chú thích trên khung vẽ thành công cuối.
    tooltip: Option<TooltipFrame>,
    /// Bề rộng đoạn chữ đã đo của bản đo con trỏ mặc định (khi host không có `UiHost::caret_metrics`).
    segment_widths: SegmentWidths,
    /// Số đo chữ thật của các hàng danh sách (`list::RowTexts`): điền ngay trước mỗi lần vẽ, chỉ đo chuỗi chưa có. Bề rộng
    /// quyết định từ `UiHost::measure_text`, bảng vị trí con trỏ chỉ đề xuất chỗ cắt (`HostRows`).
    row_texts: RowTexts,
    /// Con trỏ nhấp nháy của ô nhập đang focus (`widgets::text_input::CaretBlink`).
    blink: CaretBlink,
    /// Một ô nhập vừa đổi chuỗi, con trỏ hay preedit trong sự kiện này: nhấp nháy bắt đầu lại ở pha "hiện".
    caret_reset: bool,
    /// Phiên soạn của IME bị ngắt giữa chừng, chờ hệ điều hành kết thúc nó.
    composition: composition::Composition,
    /// Chữ dở của các phiên bị ngắt chưa chốt được (ô theo đời), theo thứ tự ([`UiApp::commit_interrupted`]).
    interrupted: Vec<(Life, String)>,
    /// Code app đã chạy (`on_message`, `on_key`, `on_platform_event`, [`UiApp::app_mut`]) sau lần `view` được dựng gần
    /// nhất: chuỗi trong state có thể cũ hơn giá trị của app.
    view_stale: bool,
    /// Lần xin đọc clipboard của sự kiện vừa xử lý, chờ câu trả lời ngay sau nó (`UiApp::clipboard_answer`).
    clipboard: ClipboardWait,
    /// Định danh của `UiApp` này (`NEXT_APP`), ghi vào mọi [`EventScope`] nó trả: scope của `UiApp` khác không trùng.
    instance: u64,
    /// Số của lần `handle` gần nhất: [`EventScope`] mà nó trả. Không đặt lại (kể cả khi đổi host), nên scope cũ không bao giờ
    /// trùng scope mới.
    scope: u64,
    /// App vừa xin đọc clipboard qua `UiCx`: gom vào `clipboard` ngay sau lời gọi app (`UiApp::note_app_clipboard`).
    app_asked_clipboard: bool,
    /// App đã thoát (`UiCx::exit`, hay `CloseRequested` không bị chặn): engine không giao sự kiện nào nữa, nên lần xin
    /// đọc clipboard không được chờ. Đặt lại khi đổi host.
    exited: bool,
    /// Bộ đếm của lần `RedrawRequested` gần nhất ([`UiApp::frame_stats`]).
    stats: UiFrameStats,
    /// Môi trường của lần vẽ **thành công** gần nhất trên layout **hiện hành** (`layout_stale` tắt): mốc so của bit môi
    /// trường. `None` trước lần vẽ đó, sau một lần vẽ lỗi, và sau một khung vẽ trên layout cũ (khung kế coi mọi nút như
    /// chưa từng vẽ).
    painted_env: Option<PaintedEnv>,
    /// Đầu vào môi trường của `layout` (layout đã áp), ghi cùng lúc với nó; `None` trước layout đầu tiên.
    laid_out: Option<LaidOutEnv>,
    /// Lần dựng khung gần nhất (`rebuild` hay `relayout`) **lỗi**: `layout` là layout cũ, không phản ánh đầu vào hiện tại
    /// (viewport, tỉ lệ, cây, độ lệch cuộn). Bật ở `redraw` khi một trong hai lỗi; chỉ tắt ở nơi ghi `laid_out` (layout áp
    /// thành công). Khung vẽ khi cờ bật **không chốt mốc nào** (`painted_env = None`, `discard_painted`), nên mọi khung sau
    /// nó mang `FRESH` tới khung đầu tiên vừa áp được layout vừa vẽ thành công (Codex u-r2-r4 #1).
    layout_stale: bool,
    /// Test: dựng lại bằng đường cũ (sao chép runtime) để làm oracle cho đường "kiểm trước rồi áp".
    #[cfg(test)]
    legacy_rebuild: bool,
}

/// Builds an [`Env`] from the separate fields of `UiApp` (borrowed separately so `self.app` stays usable).
macro_rules! env {
    ($app:expr, $host:expr) => {
        Env {
            index: &$app.index,
            runtime: &mut $app.runtime,
            input: &mut $app.input,
            host: &mut *$host,
            ui_timers: &mut $app.ui_timers,
            scroll_line: $app.theme.typography.scroll_line_height,
            focus_ring_always: $app.theme.controls.focus_ring_always,
            frames: &$app.frames,
            area_frames: &$app.area_frames,
        }
    };
}

impl<A: Ui> fmt::Debug for UiApp<A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UiApp")
            .field("size", &self.size)
            .field("scale", &self.scale)
            .field("dirty", &self.dirty)
            .field("present", &self.present)
            .field("view_count", &self.view_count)
            .field("last_error", &self.last_error)
            .field("settle_error", &self.settle_error)
            .finish_non_exhaustive()
    }
}

impl<A: Ui> UiApp<A>
where
    A::Msg: Clone + 'static,
{
    /// Experimental: Wraps `app`. The initial size is `0 x 0`, scale 1; the first frame is built at the first
    /// `RedrawRequested`.
    pub fn new(app: A) -> Self {
        Self {
            app,
            runtime: UiRuntime::new(),
            layout: LayoutTree::default(),
            tree: None,
            theme: Theme::light(),
            size: Size::new(0.0, 0.0),
            scale: 1.0,
            host_text_generation: None,
            text_generation: 0,
            window_focused: true,
            dirty: true,
            ui_timers: UiTimers::default(),
            index: InputIndex::default(),
            retired: Vec::new(),
            input: InputState::default(),
            frames: TabFrames::default(),
            present: true,
            view_count: 0,
            last_error: None,
            settle_error: None,
            text_frames: TextFrames::default(),
            area_frames: AreaFrames::default(),
            tooltip: None,
            segment_widths: SegmentWidths::default(),
            row_texts: RowTexts::default(),
            blink: CaretBlink::default(),
            caret_reset: false,
            composition: composition::Composition::default(),
            interrupted: Vec::new(),
            view_stale: false,
            clipboard: ClipboardWait::default(),
            instance: NEXT_APP.fetch_add(1, Ordering::Relaxed),
            scope: 0,
            app_asked_clipboard: false,
            exited: false,
            stats: UiFrameStats::default(),
            painted_env: None,
            laid_out: None,
            layout_stale: false,
            #[cfg(test)]
            legacy_rebuild: false,
        }
    }

    /// Experimental: `false`: only skips calling `host.draw`, i.e. the `DisplayList` is not sent to the renderer;
    /// `view`, `layout` and `paint` still run (the list is still built then discarded). Used for truly headless tests
    /// that need no GPU. Default `true`.
    #[must_use]
    pub fn with_draw(mut self, present: bool) -> Self {
        self.present = present;
        self
    }

    /// Experimental: Changes the focus-escape key combination (default `Ctrl+Shift+F6`): moves focus to the next
    /// focusable widget outside the subtree of the focused widget, or removes focus if there is none left. It is the
    /// way out when a widget keeps Tab (WCAG 2.1.2). `None` turns this combination off (the app should have another
    /// way out).
    #[must_use]
    pub fn with_focus_escape(mut self, chord: Option<KeyChord>) -> Self {
        self.input.focus_escape = chord;
        self
    }

    /// Experimental: The inner application.
    pub fn app(&self) -> &A {
        &self.app
    }

    /// Experimental: The inner application, mutable. State is assumed to be about to change: `view` is rebuilt at
    /// the next frame (no frame is requested yet).
    pub fn app_mut(&mut self) -> &mut A {
        self.dirty = true;
        self.view_stale = true;
        &mut self.app
    }

    /// Chuẩn bị chạy lại trên một engine mới ([`run_scripted_app`](crate::testing::run_scripted_app)): bỏ hẹn giờ
    /// nội bộ của UI (hạn nhấp đúp) và chuỗi nhấp gắn với chúng. Hẹn giờ thuộc engine của lượt trước và đã mất cùng
    /// nó, trong khi `TimerId` đếm lại từ đầu ở engine mới: giữ lại thì id cũ trùng id hẹn giờ của app và UI
    /// nuốt `Timer` của app (hoặc huỷ nhầm hẹn giờ đó khi nhấp). Layout, chỉ mục input, state widget và trạng
    /// thái app được giữ. Trạng thái "đã gửi cho host" (vùng IME, hình con trỏ) về trạng thái của host mới
    /// (`dispatch::host_replaced`). Clipboard: không chờ câu trả lời nào (câu của host cũ không bao giờ tới, câu của host
    /// mới chỉ là của lần xin mới; Codex uclip-r2), và chưa thoát.
    pub(crate) fn begin_rerun(&mut self) {
        self.ui_timers.clear();
        self.input.tooltip = dispatch::tooltip::Tooltip::default();
        // Phiên IME thuộc cửa sổ cũ; engine mới bắt đầu với IME bật.
        self.composition = composition::Composition::default();
        self.interrupted.clear();
        // Lần xin đang chờ, số câu muộn còn nợ (bảng trạng thái ở mục 8 của `changes/U-CLIPBOARD.md`).
        self.clipboard = ClipboardWait::default();
        self.app_asked_clipboard = false;
        self.exited = false;
        // Thế hệ chữ của engine mới không so được với của engine cũ (cùng giá trị chưa chắc cùng bộ font): coi là đã đổi.
        self.host_text_generation = None;
        self.text_generation = self.text_generation.saturating_add(1);
        // Hẹn giờ của chuỗi thuộc engine cũ: không huỷ ở host mới.
        let _ = self
            .runtime
            .canvas_life_mut()
            .click_step(ClickStep::Cut, &mut NoTimers);
        // Hẹn nhấp nháy cũng vậy: lần đồng bộ kế tiếp hẹn lại trên engine mới.
        self.blink.forget_timer();
        // Host mới chưa nhận vùng IME hay hình con trỏ nào (Codex u8b-r6 #3).
        dispatch::host_replaced(&mut self.runtime, &mut self.input);
    }

    /// Experimental: Returns the inner application, discarding the rest of `UiApp` (runtime, layout, built tree). Used
    /// to get the app state back after a test run (see [`run_scripted`](crate::testing::run_scripted)).
    pub fn into_app(self) -> A {
        self.app
    }

    /// Experimental: The runtime holding widget state.
    pub fn runtime(&self) -> &UiRuntime {
        &self.runtime
    }

    /// Experimental: The layout of the most recently built frame (empty before the first frame).
    pub fn layout(&self) -> &LayoutTree {
        &self.layout
    }

    /// Experimental: The consecutive click count of the latest primary button press (see `dispatch`: 500 ms timer);
    /// 0 if never pressed.
    pub fn click_count(&self) -> u32 {
        self.runtime.canvas_life().click_count()
    }

    /// Experimental: Widgets the user can reach in the most recently built frame: taking click or focus, not disabled,
    /// with a non-empty visible area (box intersected with clip and with the **window**: a widget entirely outside the
    /// window is absent, modal or not), and within the **modal scope** (with a modal: only the topmost modal's subtree;
    /// widgets below the modal are absent), in tree order. Used with [`audit_targets`](crate::testing::audit_targets).
    pub fn interactive_ids(&self) -> Vec<WidgetId> {
        self.index.interactive_ids()
    }

    /// Vùng hit-test của widget `id` ở khung đã dựng gần nhất: đúng hàm mà hit-test dùng
    /// (`InputIndex::effective_hit_rect`: `rect` giao clip của chỉ mục input, clip đó đã cắt theo tổ tiên, cửa sổ và
    /// modal không có vùng với tới được). `None` nếu `id` không có trong chỉ mục. Có thể rỗng (rộng hoặc cao 0).
    pub(crate) fn effective_hit_rect(&self, id: &WidgetId) -> Option<Rect> {
        self.index.effective_hit_rect(id)
    }

    /// Trục của vạch `id` của một `split_pane`; `None` với widget khác (cho `testing::audit_targets`).
    pub(crate) fn splitter_axis(&self, id: &WidgetId) -> Option<SplitAxis> {
        self.index.splitter_axis(id)
    }

    /// Experimental: How many times `Ui::view` has been called.
    pub fn view_count(&self) -> usize {
        self.view_count
    }

    /// Experimental: Counters of the latest `RedrawRequested` (all 0 by default before the first frame). Each
    /// `RedrawRequested` resets them before building the frame.
    pub fn frame_stats(&self) -> UiFrameStats {
        self.stats
    }

    /// Test: dựng lại bằng đường cũ (sao chép runtime), làm oracle.
    #[cfg(test)]
    pub(crate) fn with_legacy_rebuild(mut self) -> Self {
        self.legacy_rebuild = true;
        self
    }

    /// Test: scope của lần `handle` gần nhất, cho test trong crate gọi `post` như trong `App::event` của `handle` đó.
    #[cfg(test)]
    pub(crate) fn last_scope(&self) -> EventScope {
        self.current_scope()
    }

    /// Scope của lần `handle` gần nhất của `UiApp` này: định danh của nó và số sự kiện.
    fn current_scope(&self) -> EventScope {
        EventScope {
            instance: self.instance,
            event: self.scope,
        }
    }

    /// Test: cây của khung đã dựng gần nhất.
    #[cfg(test)]
    pub(crate) fn built_tree(&self) -> Option<&Element<A::Msg>> {
        self.tree.as_ref()
    }

    /// Test: vẽ lại khung hiện tại với **đúng** đầu vào của lần vẽ trong `redraw` (chung `paint_input`: cây, layout, runtime,
    /// theme, tỉ lệ, focus, focus cửa sổ, thế hệ chữ, khung đã chốt của ô nhập và ô nhiều dòng, số đo chữ của hàng danh
    /// sách), kèm chủ của từng lệnh (`paint::paint_traced`). Chỉ đúng bằng lần vẽ thật khi không có gì đổi giữa lần vẽ đó và lời gọi này (không canvas,
    /// không ô nhập): nơi gọi so danh sách trả về với danh sách đã gửi tới host.
    #[cfg(test)]
    pub(crate) fn paint_trace(
        &self,
    ) -> Result<(DisplayList, Vec<crate::painter::TracedCommand>), PaintError> {
        let Some(tree) = &self.tree else {
            return Ok((DisplayList::new(), Vec::new()));
        };
        let input = self.paint_input(&self.text_frames, &self.area_frames, self.tooltip.as_ref());
        crate::paint::paint_traced(tree, &self.layout, &self.runtime, &input)
    }

    /// Experimental: The error of the frame just painted (`None` if that frame built and painted successfully). Frame
    /// build errors (`Reconcile`, `Layout`) persist until the next successful frame build (meanwhile frames paint the
    /// fallback tree): rebuilding `view`, or only relaying out the fallback tree when a scroll offset changes (U7); a
    /// frame that builds nothing (hover change only) does not clear it. A paint error (`Paint`) goes away as soon as a
    /// frame paints successfully, even one that does not rebuild `view` (e.g. only a hover change).
    ///
    /// Virtual list errors ([`crate::widgets::virtual_list`]: duplicate keys among the just-built rows,
    /// `UiError::Reconcile`, or `key_of` disagreeing with `row`, [`UiError::VirtualList`]) are frame build errors as
    /// above, with three cases:
    /// - E1, E2: the rows are rejected when checked before the first apply, in a rebuild frame (E1) or a scroll-only
    ///   frame (E2): no apply runs, the frame keeps the tree, layout, input index and runtime of the previous good
    ///   frame, like any build error.
    /// - E3: the first apply succeeded, then after layout and the scroll-into-view step (End, thumb drag,
    ///   `scroll_into_view`) the list needs to build more rows and the **second** apply is rejected. The frame **is
    ///   committed** on the first apply: that apply's expanded tree, its first layout and index; the scroll offset the
    ///   scroll step just wrote is reverted to that layout's offset, and the scroll request is dropped. The error still
    ///   stays here although the frame was committed (a rebuild frame hitting E3 still counts in
    ///   [`UiFrameStats::rebuilds`]), and visible rows outside the range of the first apply are left empty. The next
    ///   frame runs the normal path: if it needs the faulty range again it errors E1/E2, otherwise the error clears.
    ///
    /// A virtual list or table inside a row of another virtual list has no rows. Every frame build that has one reports
    /// [`VirtualListError::Nested`]; the frame is committed and shown as usual.
    pub fn last_error(&self) -> Option<&UiError> {
        self.last_error.as_ref()
    }

    /// Experimental: The sync error of the latest [`handle`](Self::handle) or [`post`](Self::post):
    /// [`UiError::SettleLimit`] if canvas state transitions caused by `on_message` nested past the limit and work
    /// remains unreported (the app keeps changing focus); `None` if that call finished syncing. Unlike
    /// [`last_error`](Self::last_error) (about frames): each `handle`/`post` resets this value.
    pub fn settle_error(&self) -> Option<&UiError> {
        self.settle_error.as_ref()
    }

    /// Experimental: Handles one platform event (rules in the type's documentation). `host` is the engine's
    /// [`Context`] or [`FakeHost`](crate::testing::FakeHost) in tests. Returns the scope of this event, for the
    /// [`post`](Self::post) calls in the same `App::event`.
    pub fn handle(&mut self, event: PlatformEvent, host: &mut dyn UiHost) -> EventScope {
        // Clipboard: ranh giới sự kiện, TRƯỚC mọi callback (mục 10 của `U-CLIPBOARD.md`): `ClipboardText` chốt lần xin mà
        // nó trả lời, mọi sự kiện khác làm lần xin của sự kiện trước hết hạn. Scope mới: mọi scope trước đó thành cũ.
        self.scope = self.scope.wrapping_add(1);
        self.clipboard
            .begin_event(matches!(event, PlatformEvent::ClipboardText(_)));
        self.composition.begin_event(&event, host);
        self.observe_text_generation(host);
        // Máy trạng thái thứ tự (bảng ở `changes/U-CANVAS.md`): một cổng giao duy nhất (`settle`, `deliver_input`).
        // Trạng thái đã báo của canvas khớp runtime TRƯỚC khi sự kiện được định tuyến (chỉ còn lệch nếu lần trước chạm
        // giới hạn) và SAU khi nó xử lý xong (đổi do `on_platform_event`, Tab...); trong lúc xử lý, sau mỗi `on_message`.
        self.settle_error = None;
        self.settle(host);
        dispatch::tooltip::observe(&mut self.input, &event);
        self.route(event, host);
        self.settle(host);
        self.interrupt_masked(host);
        dispatch::dock::follow(&mut env!(self, host));
        dispatch::tooltip::sync(&mut env!(self, host));
        self.sync_caret(host);
        self.clipboard.end_event(self.exited);
        self.current_scope()
    }

    /// Ô đang focus là ô che chữ (theo cây đã dựng gần nhất).
    fn focus_is_masked(&self) -> bool {
        self.runtime
            .focused()
            .and_then(|id| dispatch::text_input_of(&self.index, id))
            .is_some_and(|spec| spec.masked)
    }

    /// Ô đang focus vừa chuyển sang che (khung vừa dựng lại) mà IME đang soạn: IME sắp bị tắt (`sync_caret`), nên phiên bị
    /// ngắt như khi ô mất focus và chữ dở được chốt vào ô ([`commit_interrupted`](Self::commit_interrupted)). Không đợi
    /// engine phát `ImeDisabled`: nó chỉ huỷ preedit. Preedit tới sau khi ô đã che thì không bị ngắt.
    fn interrupt_masked(&mut self, host: &mut dyn UiHost) {
        if self.composition.is_masked() || !self.focus_is_masked() {
            return;
        }
        if let Some(id) = self.runtime.focused().cloned() {
            self.runtime.interrupt_composition(&id);
            self.settle(host);
        }
    }

    /// Cuối mỗi `handle`/`post`: đồng bộ con trỏ nhấp nháy với ô nhập đang focus và focus của cửa sổ
    /// (`CaretBlink::sync`): hẹn cũ bị huỷ ở host **trước** khi hẹn mới được tạo, nên không bao giờ có quá một hẹn nhấp
    /// nháy; chu kỳ đọc từ theme của khung đã dựng, và hẹn đang chờ theo chu kỳ khác được hẹn lại (Codex u8b-r5 #3). (Preedit của ô mất focus rời ô ngay lúc focus đổi, ở `UiRuntime::set_focus`, và được chốt ở
    /// [`commit_interrupted`](Self::commit_interrupted), không ở đây.)
    /// Pha đổi thì xin một khung.
    ///
    /// Cũng là chỗ tắt IME của cửa sổ khi ô đang focus che chữ (`Composition::sync_masked`).
    fn sync_caret(&mut self, host: &mut dyn UiHost) {
        let masked = self.focus_is_masked();
        self.composition.sync_masked(masked, host);
        if self.sync_blink(host) {
            host.request_redraw();
        }
    }

    /// Pha con trỏ của khung **đang dựng**: hàm duy nhất cho `FrameInput::caret_on` (`compute_text_frames`). Nhấp nháy
    /// thuộc chủ của nó (ô đang focus) nên được đồng bộ với chủ **hiện tại**, tức ô đang focus sau khi khung này đã dựng
    /// (modal vừa mở đặt focus vào ô của nó, `UiCx::focus` đang chờ được áp...), **trước** khi pha được đọc: ô vừa nhận
    /// focus luôn vẽ con trỏ ở khung đầu của nó, dù pha của chủ cũ đang ẩn (Codex u8b-r8 #1). Khung này vẽ đúng pha vừa
    /// đồng bộ nên không xin thêm khung.
    fn caret_phase(&mut self, host: &mut dyn UiHost) -> bool {
        let _ = self.sync_blink(host);
        self.window_focused && self.blink.visible()
    }

    /// Đồng bộ nhấp nháy với ô đang focus, focus của cửa sổ và chu kỳ của theme (`CaretBlink::sync`), huỷ và xin hẹn ở
    /// host. `true` nếu pha đổi (cần vẽ lại).
    fn sync_blink(&mut self, host: &mut dyn UiHost) -> bool {
        let focused = dispatch::blinking_text_input(&self.index, &self.runtime);
        let reset = std::mem::take(&mut self.caret_reset);
        let period = self.theme.motion.caret_blink;
        let sync = self.blink.sync(focused, self.window_focused, period, reset);
        let mut repaint = sync.repaint;
        // Đường huỷ duy nhất của hẹn nội bộ: huỷ không được xác nhận (hẹn đã bắn, sự kiện còn chờ giao trong lô của engine)
        // được ghi lại, và sự kiện muộn được tiêu thụ ở nhánh `Timer` của `route`, không tới app (Codex u8b-r8 #2, r9 #1).
        if let Some(timer) = sync.cancel {
            self.ui_timers.cancel(host, timer);
        }
        if sync.schedule {
            let timer = host.set_timer_after(period).ok();
            repaint |= self.blink.scheduled(timer);
        }
        repaint
    }

    /// Đọc thế hệ chữ của host: **chỗ duy nhất** `UiApp` đọc nó (như `scale` chỉ đổi ở `Resized`), một phép đọc `u64`, không
    /// cấp phát. Giá trị khác lần đọc trước thì font hoặc họ generic đã đổi: kết quả đo chữ (layout) và vẽ chữ có thể đã
    /// đổi, nên `view`/layout/paint chạy lại ở khung kế (`EnvChange::TextGeneration` = `LAYOUT | PAINT` toàn cây, như
    /// `ScaleFactor`) và khoá của canvas (K6) khác đi. Lần đọc đầu không phải thay đổi. Chỉ chạy khi có lời gọi `handle`:
    /// không có đường báo đổi độc lập với sự kiện (`Context` chỉ tồn tại trong `App::event`).
    fn observe_text_generation(&mut self, host: &mut dyn UiHost) {
        let now = host.text_generation();
        if let Some(before) = self.host_text_generation.replace(now)
            && before != now
        {
            self.text_generation = self.text_generation.saturating_add(1);
            self.dirty = true;
            host.request_redraw();
        }
    }

    /// Bước (a) của cổng giao: giao **từng** việc đang chờ cho canvas (`Resized` của khung vừa vẽ, mất trạng thái, đổi
    /// capture, hover, focus; mỗi lần đổi đúng một lần, `dispatch::next_transition`), và sau mỗi việc chạy **ngay**
    /// `on_message` của thông điệp bộ nhận trả về, rồi mới tính việc kế từ trạng thái lúc đó; tới khi không còn việc
    /// (hoặc chạm giới hạn tầng, `MAX_SETTLE_DEPTH`).
    ///
    /// Trước mỗi việc, chữ mà IME đang soạn dở ở ô vừa mất focus được chốt vào ô đó
    /// ([`commit_interrupted`](Self::commit_interrupted)): `on_change` của ô cũ chạy trước mọi thông báo và sự kiện của
    /// đích mới. Ngoại lệ: chữ phải đợi `view` dựng lại (xem hàm đó) thì tới sau.
    fn settle(&mut self, host: &mut dyn UiHost) {
        let mut depth = 1;
        loop {
            self.commit_interrupted(host);
            let Some(delivered) = dispatch::next_transition(
                &self.index,
                &self.retired,
                &mut self.runtime,
                &mut self.input,
                host,
            ) else {
                break;
            };
            let Some(message) = delivered else {
                continue;
            };
            let before = self.runtime.focused().cloned();
            self.respond(message, host);
            if self.runtime.focused() != before.as_ref() {
                if depth >= MAX_SETTLE_DEPTH {
                    if dispatch::transitions_pending(&self.index, &self.runtime, &self.input) {
                        self.settle_error = Some(UiError::SettleLimit {
                            limit: MAX_SETTLE_DEPTH,
                        });
                    }
                    break;
                }
                depth += 1;
            }
        }
        // Chỉ mục của khung trước chỉ còn cần cho thông báo mất trạng thái chưa giao (của các đời vừa kết thúc).
        if !self.runtime.canvas_life().has_farewells() {
            self.retired.clear();
        }
    }

    /// Cổng giao **duy nhất** của sự kiện đầu vào tới canvas (con trỏ, phím, chữ, IME, `WindowFocus`): (a) giao mọi
    /// chuyển trạng thái đang chờ, mỗi cái rồi `on_message` của nó, tới khi ổn định ([`settle`](Self::settle)); (b) tính
    /// lại đích theo trạng thái **lúc này**; (c) gọi bộ nhận một lần rồi chạy `on_message` của thông điệp nó trả (và
    /// settle sau đó). Bước định tuyến (`dispatch`) không bao giờ gọi bộ nhận; chuyển trạng thái chỉ được giao ở (a).
    fn deliver_input(&mut self, input: CanvasInput, host: &mut dyn UiHost) {
        self.settle(host);
        // Ô nhập văn bản: cùng cổng, cùng thời điểm tính đích (sau settle), cùng vị từ phạm vi với canvas.
        if let Some((id, event)) =
            dispatch::text_input_event(&self.index, &self.runtime, &self.input, &input)
        {
            self.respond_text(id, event, host);
            return;
        }
        let message = dispatch::deliver_input(&self.index, &self.runtime, &self.input, &input);
        self.run_messages(message.into_iter().collect(), host);
    }

    /// Chốt chữ dở của các phiên soạn vừa bị ngắt ([`UiRuntime::take_interrupted`]) vào đúng **đời** ô đang soạn, như
    /// IME chốt (`max_len`, `max_bytes`, `on_change`), và kết thúc phiên của hệ điều hành. Ô đã bị gỡ, đặt lại hay vô
    /// hiệu thì chữ bị bỏ (không còn chỗ nhận), phiên vẫn kết thúc.
    ///
    /// Phiên của hệ điều hành kết thúc ngay. Chữ thì chỉ được chốt khi state khớp giá trị của app: nếu code app đã chạy
    /// sau lần `view` được dựng gần nhất (`view_stale`, ví dụ `on_message` vừa đặt lại giá trị của ô rồi chuyển focus),
    /// chốt ngay sẽ phát `on_change` với chuỗi cũ và đè giá trị mới. Khi đó chữ chờ tới sau lần dựng lại, rồi chèn vào
    /// chuỗi mới.
    fn commit_interrupted(&mut self, host: &mut dyn UiHost) {
        while let Some(interrupted) = self.runtime.take_interrupted() {
            self.composition.interrupt(host);
            self.interrupted.push(interrupted);
        }
        // Xét lại mỗi vòng: `on_change` của lần chốt trước cũng là code app.
        while !self.view_stale && !self.interrupted.is_empty() {
            let (life, text) = self.interrupted.remove(0);
            let alive = self.runtime.generation(&life.id) == Some(life.generation)
                && self.index.node(&life.id).is_some_and(|n| !n.disabled);
            if alive {
                self.respond_text(life.id, TextEvent::Commit(text), host);
            }
        }
    }

    /// Bước (c) của cổng giao cho ô nhập `id`: áp sự kiện (`widgets::text_input::respond`: hit-test chuột tra khung đã
    /// chốt của ô, không đo chữ; lần sửa chuỗi được ghi vào khung đó), xin khung nếu state đổi, rồi chạy `on_message` của
    /// thông điệp ô phát (`on_change`, `on_submit`, `on_cancel`), mỗi cái rồi settle.
    ///
    /// Nhấn (hay kéo chọn) chuột trong ô đang soạn: chữ dở được chốt trước (như khi nhấp chỗ khác), rồi chuột mới đặt con
    /// trỏ.
    ///
    /// Chữ, preedit hay phím vừa đổi state của ô đang focus thì dòng con trỏ được giữ trong tầm nhìn (ui#95, ui#100;
    /// [`reveal_caret`](Self::reveal_caret)). Xin trước khi chạy thông điệp: `scroll_into_view` của app trong `on_change` tới
    /// sau nên thắng.
    fn respond_text(&mut self, owned: WidgetId, event: TextEvent, host: &mut dyn UiHost) {
        let typed = match event {
            TextEvent::Key { .. }
            | TextEvent::Commit(_)
            | TextEvent::Paste(_)
            | TextEvent::Preedit(_)
            | TextEvent::CutAccepted => true,
            TextEvent::ImeEnded | TextEvent::Press { .. } | TextEvent::Drag { .. } => false,
        };
        let id = &owned;
        let places_caret = match event {
            TextEvent::Press { .. } => true,
            TextEvent::Drag { .. } => self.input.text_drag.as_ref() == Some(id),
            _ => false,
        };
        if places_caret && let Some(text) = self.runtime.composing_text(id) {
            self.composition.interrupt(host);
            self.respond_text(id.clone(), TextEvent::Commit(text), host);
            // `on_change` có thể đã chuyển focus: chuột không còn đích.
            if self.runtime.focused() != Some(id) {
                return;
            }
        }
        let response = if let Some(spec) = dispatch::text_input_of(&self.index, id) {
            text_input::respond(
                spec,
                id,
                &mut self.runtime,
                &mut self.text_frames,
                &mut self.input.text_drag,
                event,
            )
        } else if let Some(spec) = dispatch::text_area_of(&self.index, id) {
            text_area::respond(
                spec,
                id,
                &mut self.runtime,
                &mut self.area_frames,
                &mut self.input.text_drag,
                event,
            )
        } else {
            return;
        };
        if response.repaint {
            host.request_redraw();
        }
        if response.edited {
            self.caret_reset = true;
        }
        if let Some(request) = response.clipboard {
            self.clipboard_request(id, request, host);
        }
        // Chữ chốt vào ô vừa mất focus (`commit_interrupted`) không kéo ô đó về. Yêu cầu giữ luôn id của sự kiện: sao
        // chép đường dẫn tốn một cấp phát cho mỗi khoá (ui#108).
        if response.repaint && typed && self.runtime.focused() == Some(id) {
            self.runtime.scroll_intent(ScrollIntent::Typed(owned));
        }
        self.run_messages(response.messages, host);
    }

    /// Làm việc clipboard mà phím của ô `id` xin (`text_input::clipboard_request`). Chép: lỗi của host bị bỏ qua (không
    /// có gì để hoàn tác). Cắt: xem [`cut`](Self::cut). Dán: ghi đời của ô vào lần xin của sự kiện này rồi xin đọc; câu trả
    /// lời (phải tới ngay sau sự kiện này) được xử lý ở [`clipboard_answer`](Self::clipboard_answer).
    fn clipboard_request(
        &mut self,
        id: &WidgetId,
        request: ClipboardRequest,
        host: &mut dyn UiHost,
    ) {
        match request {
            ClipboardRequest::Copy(text) => {
                let _ = host.set_clipboard_text(text);
            }
            ClipboardRequest::Cut(text) => self.cut(id, text, host),
            ClipboardRequest::Paste => {
                // Đích là **đời** của ô lúc xin: ô mới cùng id (gỡ rồi thêm lại, hay đặt lại) là ô khác.
                if let Some(life) = self.runtime.life(id) {
                    if let Some(wait) = self.clipboard.ask() {
                        wait.field = Some(FieldWait::Paste(life));
                    }
                    host.request_clipboard_text();
                }
            }
        }
    }

    /// Cắt (luật L1): ghi vùng chọn, rồi xin đọc lại **trong cùng sự kiện**. Engine áp lệnh ghi trước lệnh đọc
    /// (`Context::set_clipboard_text`), nên câu trả lời là nội dung clipboard sau lần ghi: chuỗi vừa ghi nếu hệ điều hành ghi
    /// được, nội dung cũ nếu lệnh ghi bị bỏ (khớp chỉ khi nội dung cũ đúng bằng chuỗi đó: chữ vẫn có trong clipboard). Vùng
    /// chọn chỉ bị xoá khi câu trả lời xác nhận ([`confirm_cut`](Self::confirm_cut)); host từ chối ghi (`Err`) thì không xin
    /// đọc, không xoá.
    fn cut(&mut self, id: &WidgetId, text: String, host: &mut dyn UiHost) {
        let Some(selection) = self
            .runtime
            .state(id)
            .and_then(|s| s.edit.as_ref())
            .map(|edit| edit.selection())
        else {
            return;
        };
        let Some(life) = self.runtime.life(id) else {
            return;
        };
        if host.set_clipboard_text(text.clone()).is_err() {
            return;
        }
        if let Some(wait) = self.clipboard.ask() {
            wait.field = Some(FieldWait::Cut(CutWait {
                life,
                written: text,
                selection,
            }));
        }
        host.request_clipboard_text();
    }

    /// Câu trả lời của lần đọc xác nhận một lần cắt: xoá vùng chọn (qua `respond` của ô, nên `on_change` như phím Delete)
    /// **chỉ khi** câu trả lời là `Ok` và khớp từng byte với chuỗi đã ghi, ô vẫn qua cổng lúc giao
    /// ([`answer_gate`](Self::answer_gate): cùng đời, focus, không vô hiệu, cửa sổ có focus), và vùng chọn chưa đổi (cùng
    /// khoảng, cùng chuỗi, không có preedit). Mọi trường hợp khác: không xoá, cắt chỉ còn là chép. Chuỗi đọc được chỉ dùng
    /// để so. Câu trả lời đúng hạn tới ngay sau sự kiện cắt nên ô, focus và vùng chọn không thể đổi giữa chừng: các điều kiện
    /// sau phép so là lớp thứ hai.
    fn confirm_cut(
        &mut self,
        cut: CutWait,
        answer: &Result<String, ClipboardError>,
        host: &mut dyn UiHost,
    ) {
        let CutWait {
            life,
            written,
            selection,
        } = cut;
        let confirmed = match answer {
            Ok(read) => *read == written,
            Err(_) => false,
        };
        if !confirmed || self.answer_gate(&life).is_none() {
            return;
        }
        let unchanged = self
            .runtime
            .state(&life.id)
            .and_then(|s| s.edit.as_ref())
            .is_some_and(|edit| {
                edit.preedit().is_none()
                    && edit.selection() == selection
                    && edit.selected_text() == written
            });
        if unchanged {
            self.respond_text(life.id, TextEvent::CutAccepted, host);
        }
    }

    /// Cổng lúc giao của câu trả lời clipboard cho đời ô `target` (chung cho dán và xác nhận cắt): đời đó phải **còn sống**
    /// (cùng id, cùng thế hệ: ô đã bị gỡ rồi thêm lại, hay bị đặt lại, là ô khác dù cùng id), rồi cổng của văn bản độc lập
    /// (`dispatch::text_input_event` với `focused_only`: ô phải vẫn đang focus, không vô hiệu, có vùng, trong phạm vi modal), và
    /// cửa sổ phải có focus (Codex uclip-r3). Trả ô khi qua. Câu trả lời đúng hạn
    /// tới ngay sau sự kiện đã xin, nên không điều kiện nào đổi được giữa chừng; cổng là lớp thứ hai, sau luật hết hạn của
    /// [`ClipboardWait`].
    fn answer_gate(&self, target: &Life) -> Option<WidgetId> {
        if !self.window_focused || self.runtime.generation(&target.id) != Some(target.generation) {
            return None;
        }
        let input = CanvasInput::Keyboard {
            event: PlatformEvent::TextInput(String::new()),
            target: target.id.clone(),
            focused_only: true,
        };
        dispatch::text_input_event(&self.index, &self.runtime, &self.input, &input)
            .map(|(id, _)| id)
    }

    /// `ClipboardText`: câu trả lời của lần xin của sự kiện vừa xử lý ([`ClipboardWait::answered`]); câu muộn (tới sau một
    /// sự kiện khác) hay không ai xin thì bỏ. Lần xin đó không đổi được từ đầu `handle` tới đây: lượt `ClipboardText` không
    /// ghi nhận lần xin nào, kể cả của callback canvas chạy đầu lượt ([`ClipboardWait::begin_event`]). Dán: tới ô đã xin như
    /// chữ đã chốt, qua [`answer_gate`](Self::answer_gate), rồi `respond` của ô (`TextEvent::Paste`: bộ lọc và giới hạn của
    /// đường gõ, `on_change`); câu trả lời lỗi hay ô không còn nhận: bỏ. Cắt: [`confirm_cut`](Self::confirm_cut). Tới
    /// `on_platform_event` chỉ khi app đã xin trong sự kiện đó (không tính lần xin trong chính lượt này: engine bỏ nó).
    fn clipboard_answer(
        &mut self,
        event: &PlatformEvent,
        answer: &Result<String, ClipboardError>,
        host: &mut dyn UiHost,
    ) {
        let Some(Awaiting {
            field,
            app: app_asked,
        }) = self.clipboard.answered()
        else {
            return;
        };
        match field {
            Some(FieldWait::Paste(target)) => {
                if let Ok(text) = answer {
                    self.settle(host);
                    if let Some(id) = self.answer_gate(&target) {
                        self.respond_text(id, TextEvent::Paste(text.clone()), host);
                    }
                }
            }
            Some(FieldWait::Cut(cut)) => {
                self.settle(host);
                self.confirm_cut(cut, answer, host);
            }
            None => {}
        }
        if app_asked {
            self.forward(event, None, host);
        }
    }

    /// Gom lần xin đọc của app qua `UiCx` (nếu có) vào lần xin của sự kiện này: gọi ngay sau mỗi lời gọi app có `UiCx`.
    fn note_app_clipboard(&mut self) {
        if std::mem::take(&mut self.app_asked_clipboard)
            && let Some(wait) = self.clipboard.ask()
        {
            wait.app = true;
        }
    }

    fn route(&mut self, event: PlatformEvent, host: &mut dyn UiHost) {
        dispatch::event_started(&mut self.input, &event);
        dispatch::sync_pointer_position(&mut env!(self, host), &event);
        if self
            .composition
            .swallows(&event, self.input.keyboard.has_text())
        {
            return;
        }
        dispatch::note_input_method(&mut env!(self, host), &event);
        match &event {
            PlatformEvent::RedrawRequested => self.redraw(host),
            PlatformEvent::Resized { size, scale_factor } => {
                self.size = *size;
                // Tỉ lệ không hữu hạn hoặc không dương là dữ liệu hỏng của host: bỏ, giữ tỉ lệ cũ (nếu không,
                // `NaN` làm mọi so sánh "đã đổi chưa" luôn sai và khung nào cũng xin thêm khung).
                if scale_factor.is_finite() && *scale_factor > 0.0 {
                    self.scale = *scale_factor;
                }
                self.dirty = true;
                host.request_redraw();
                self.forward(&event, None, host);
            }
            PlatformEvent::Timer(id) => {
                if self.blink.owns_timer(*id) {
                    // Hẹn nhấp nháy của UI: đổi pha, vẽ lại (không dựng lại `view`); hẹn kế ở `sync_caret`.
                    self.blink.fired();
                    host.request_redraw();
                } else if self.ui_timers.take_cancelled(*id) {
                    // Hẹn nội bộ (nhấp nháy, nhấp đúp) đã huỷ nhưng đã bắn cùng lô với sự kiện huỷ nó: bỏ (không tới app,
                    // không đổi pha, hẹn hay chuỗi nhấp hiện tại).
                } else if self.ui_timers.take_click(*id) {
                    // Hẹn giờ nội bộ của UI (hạn nhấp đúp): không tới app.
                    self.runtime
                        .canvas_life_mut()
                        .click_step(ClickStep::Expire(*id), &mut NoTimers);
                } else if self.ui_timers.take_tab_scroll(*id) {
                    // Tab đang kéo ở đầu một thanh tràn: cuộn một bước; hẹn kế ở `dock::follow`.
                    dispatch::dock::scroll_tick(&mut env!(self, host));
                } else if self.ui_timers.take_tooltip(*id) {
                    // Chú thích tới lúc hiện: `tooltip::sync` ở cuối sự kiện xin khung vẽ.
                    self.input.tooltip.fired();
                } else {
                    self.forward(&event, None, host);
                }
            }
            PlatformEvent::CloseRequested => {
                if self.forward(&event, None, host) == EventFlow::Continue {
                    host.exit();
                    self.exited = true;
                }
            }
            PlatformEvent::FocusChanged(focused) => {
                let changed = self.window_focused != *focused;
                self.window_focused = *focused;
                if !*focused {
                    dispatch::window_focus_lost(&mut env!(self, host));
                }
                // Vòng focus vẽ khác theo trạng thái cửa sổ; mất focus còn có thể vừa nhả trạng thái nhấn.
                if changed || !*focused {
                    host.request_redraw();
                }
                // Cổng: `CaptureLost` (capture vừa bị huỷ) qua settle, rồi `WindowFocus` cho canvas đang focus.
                self.deliver_input(CanvasInput::WindowFocus(*focused), host);
                self.forward(&event, None, host);
            }
            PlatformEvent::ModifiersChanged(modifiers) => {
                self.input.modifiers_changed(*modifiers);
                self.forward(&event, None, host);
            }
            PlatformEvent::PointerMoved { position } => {
                let routed = dispatch::pointer_moved(&mut env!(self, host), &event, *position);
                self.finish(routed, &event, host);
            }
            PlatformEvent::Scroll { delta, position } => {
                let routed = dispatch::scroll(&mut env!(self, host), &event, *delta, *position);
                self.finish(routed, &event, host);
            }
            PlatformEvent::PointerLeft => {
                let routed = dispatch::pointer_left(&mut env!(self, host));
                self.finish(routed, &event, host);
            }
            PlatformEvent::PointerButton {
                button,
                state,
                position,
            } => {
                let routed = dispatch::pointer_button(
                    &mut env!(self, host),
                    &event,
                    *button,
                    *state,
                    *position,
                );
                self.finish(routed, &event, host);
            }
            PlatformEvent::Key {
                key,
                physical,
                state,
                repeat,
                modifiers,
                ..
            } => {
                // Nhấn, lặp và nhả của cùng một phím được ghép bằng `physical` (`crate::keyboard`).
                let routed = match state {
                    ButtonState::Pressed => {
                        // Esc giữa lần kéo tab chỉ bỏ lần kéo: phím tắt của app không thấy nó.
                        if dispatch::dock::escape(
                            &mut env!(self, host),
                            key,
                            *physical,
                            *modifiers,
                            *repeat,
                        ) {
                            return;
                        }
                        let press = KeyPress::new(key.clone(), *modifiers, *repeat);
                        let (flow, rebuild_unless_scrolled) = self.run_on_key(&press, host);
                        if flow == EventFlow::Handled {
                            dispatch::key_handled_by_app(
                                &mut env!(self, host),
                                key,
                                *physical,
                                *modifiers,
                                *repeat,
                            );
                            // Phím tắt đã dùng phím: coi như trạng thái app đã đổi, xin khung để nó hiện ra.
                            host.request_redraw();
                            return;
                        }
                        // `on_key` có thể đã đổi focus (`UiCx::focus`) rồi trả `Continue`. Settle TRƯỚC khi chọn đích:
                        // canvas nhận `FocusLost`/`FocusGained` và `on_message` của chúng chạy xong (có thể đổi focus
                        // tiếp, ví dụ `FocusGained` của A chuyển sang B), rồi phím mới được định tuyến theo focus lúc
                        // đó (vòng đời L7, Codex canvas-r5).
                        // Thông điệp mà lần settle này chạy (`on_message`) là đổi trạng thái app: `view` phải dựng lại
                        // kể cả khi phím sau đó chỉ làm một `ScrollView` cuộn (U7), nên nó cộng vào cờ dựng lại.
                        let marked = std::mem::replace(&mut self.dirty, false);
                        self.settle(host);
                        let rebuild_unless_scrolled = rebuild_unless_scrolled || self.dirty;
                        self.dirty |= marked;
                        let routed = dispatch::key_pressed(
                            &mut env!(self, host),
                            key,
                            *physical,
                            *modifiers,
                            *repeat,
                        );
                        // Phím mà `ScrollView` đã dùng chỉ đổi độ lệch cuộn (layout/paint): không dựng lại `view` trừ khi
                        // `on_key` đã đánh dấu (app đã đổi trạng thái và tự báo).
                        if std::mem::take(&mut self.input.scrolled_by_key) {
                            self.dirty = rebuild_unless_scrolled;
                        }
                        routed
                    }
                    ButtonState::Released => {
                        dispatch::key_released(&mut env!(self, host), key, *physical)
                    }
                };
                self.finish(routed, &event, host);
            }
            PlatformEvent::TextInput(_) => {
                let routed = dispatch::text_input(&mut env!(self, host));
                self.finish(routed, &event, host);
            }
            PlatformEvent::ImeEnabled
            | PlatformEvent::ImeDisabled
            | PlatformEvent::ImePreedit { .. } => {
                let routed = dispatch::ime_to_focused(&mut env!(self, host));
                self.finish(routed, &event, host);
            }
            PlatformEvent::ClipboardText(answer) => self.clipboard_answer(&event, answer, host),
            _ => {
                self.forward(&event, None, host);
            }
        }
    }

    /// Experimental: Passes widget messages to [`Ui::on_message`], in order, as if they all came from **one** event:
    /// with at least one message, it marks for rebuild and requests a frame.
    /// U6 uses it when emitting widget events; [`Harness::post`](crate::testing::Harness::post) uses it in tests.
    ///
    /// After **each** `on_message` (not after the whole batch), the focus, hover or capture changes it caused (e.g.
    /// `UiCx::focus` on receiving `FocusGained`) are reported to canvases immediately (`FocusLost`, `FocusGained`...,
    /// each followed by its `on_message`), **before** the next message in the batch: two messages moving focus to A
    /// then B make A receive `FocusGained` then `FocusLost`. Nesting past `MAX_SETTLE_DEPTH` levels (the app keeps
    /// flipping focus) stops syncing: the rest is reported at the next event, [`settle_error`](Self::settle_error) is
    /// [`UiError::SettleLimit`], and meanwhile keys, text and IME do not reach a canvas that has not received
    /// `FocusGained`.
    ///
    /// Clipboard: `scope` is the [`EventScope`] that [`handle`](Self::handle) of **this very** `App::event` returned (a
    /// custom `App` around `UiApp` calls `handle` then `post` with that scope). `post` does not open a new event: just
    /// as the engine merges all requests of one `App::event`, the app's read request in `post`
    /// (`UiCx::request_clipboard_text`) is added to the request of `scope`'s event, and **one** answer arrives right
    /// after, for both the field that asked in `handle` and the app. After `handle(ClipboardText)`, a request in `post`
    /// is dropped like a request in that `handle` (the engine drops requests sent in the answer's `App::event`). The
    /// request is only recorded when `scope` is from the **latest** `handle` of **this very** `UiApp`: with a stale
    /// scope (of a past event) or another `UiApp`'s, the message still runs but the request is dropped (the app gets no
    /// answer for it) and the pending request is unchanged. `post` does not expire any
    /// request. Without a scope `post` cannot be called, so a `post` before the `handle` of the same `App::event`
    /// cannot be written, unless the `App` keeps the scope of an earlier `App::event`: that breaks the contract in a
    /// way `UiApp` cannot detect (that scope is still from the latest `handle`, so the request is recorded into the
    /// previous event). A read request in `post` in an `App::event` that does not call `handle` (it has no scope) is
    /// not supported. `impl App for UiApp` only calls `handle`.
    pub fn post(
        &mut self,
        scope: EventScope,
        messages: impl IntoIterator<Item = A::Msg>,
        host: &mut dyn UiHost,
    ) {
        // Clipboard: cùng sự kiện với `handle` đã trả `scope`; ghi nhận lần xin chỉ khi đó là lần `handle` gần nhất của
        // chính `UiApp` này (định danh lẫn số sự kiện).
        self.clipboard.begin_post(scope == self.current_scope());
        self.settle_error = None;
        self.run_messages(messages.into_iter().collect(), host);
        dispatch::tooltip::sync(&mut env!(self, host));
        self.sync_caret(host);
        self.clipboard.end_event(self.exited);
    }

    /// Thông điệp của một sự kiện (widget, `post`, hay thông điệp bộ nhận canvas trả ở cổng), theo thứ tự: mỗi cái qua
    /// `on_message` rồi settle ngay (bảng thứ tự ở `changes/U-CANVAS.md`), trước thông điệp kế.
    fn run_messages(&mut self, messages: Vec<A::Msg>, host: &mut dyn UiHost) {
        for message in messages {
            self.respond(message, host);
            self.settle(host);
        }
    }

    /// Một `on_message`; thông điệp nào cũng đánh dấu dựng lại `view` và xin khung.
    fn respond(&mut self, message: A::Msg, host: &mut dyn UiHost) {
        self.on_message(message, host);
        self.dirty = true;
        host.request_redraw();
    }

    /// Một `on_message`.
    fn on_message(&mut self, message: A::Msg, host: &mut dyn UiHost) {
        self.view_stale = true;
        let mut cx = UiCx {
            host,
            dirty: &mut self.dirty,
            ime_area: &mut self.input.ime_area,
            viewport: self.size,
            scale_factor: self.scale,
            runtime: &mut self.runtime,
            focus: &self.index.focus,
            pending_focus: &mut self.input.keyboard.pending_focus,
            target: None,
            clipboard_asked: &mut self.app_asked_clipboard,
            exited: &mut self.exited,
        };
        self.app.on_message(message, &mut cx);
        self.note_app_clipboard();
    }

    /// Chuyển một sự kiện cho `Ui::on_platform_event` và đánh dấu dựng lại. `target`: widget mà sự kiện được
    /// gửi tới (`UiCx::event_target`).
    fn forward(
        &mut self,
        event: &PlatformEvent,
        target: Option<&WidgetId>,
        host: &mut dyn UiHost,
    ) -> EventFlow {
        self.dirty = true;
        self.view_stale = true;
        let mut cx = UiCx {
            host,
            dirty: &mut self.dirty,
            ime_area: &mut self.input.ime_area,
            viewport: self.size,
            scale_factor: self.scale,
            runtime: &mut self.runtime,
            focus: &self.index.focus,
            pending_focus: &mut self.input.keyboard.pending_focus,
            target,
            clipboard_asked: &mut self.app_asked_clipboard,
            exited: &mut self.exited,
        };
        let flow = self.app.on_platform_event(event, &mut cx);
        self.note_app_clipboard();
        flow
    }

    /// Bước 1.1 (và 2) của thứ tự phím: phím tắt cấp app. Như mọi chỗ app có `&mut self`, đánh dấu dựng lại
    /// `view`; xin khung khi `Handled` là việc của `handle`. Trả thêm giá trị `dirty` mà khung kế tiếp cần nếu phím
    /// cuối cùng chỉ làm một `ScrollView` cuộn: cờ có sẵn từ trước, hoặc do chính `on_key` đánh dấu (`UiCx::invalidate`,
    /// `request_redraw*`); việc đánh dấu mặc định của lời gọi này thì không tính.
    fn run_on_key(&mut self, press: &KeyPress, host: &mut dyn UiHost) -> (EventFlow, bool) {
        let before = std::mem::replace(&mut self.dirty, false);
        self.view_stale = true;
        let mut cx = UiCx {
            host,
            dirty: &mut self.dirty,
            ime_area: &mut self.input.ime_area,
            viewport: self.size,
            scale_factor: self.scale,
            runtime: &mut self.runtime,
            focus: &self.index.focus,
            pending_focus: &mut self.input.keyboard.pending_focus,
            target: None,
            clipboard_asked: &mut self.app_asked_clipboard,
            exited: &mut self.exited,
        };
        let flow = self.app.on_key(press, &mut cx);
        self.note_app_clipboard();
        let by_app = self.dirty;
        self.dirty = true;
        (flow, before || by_app)
    }

    /// Áp kết quả một bước input, theo thứ tự: chuyển trạng thái mà bước đó gây ra (settle), thông điệp widget (nút,
    /// thanh tab), sự kiện chờ giao cho canvas qua cổng [`deliver_input`](Self::deliver_input), rồi, nếu không widget
    /// nào nhận, sự kiện gốc cho `on_platform_event`. Sự kiện mà bước phím chuyển tiếp tới một canvas đi qua cổng thay vì
    /// tới app.
    ///
    /// Phím, chữ, IME được định tuyến khi trạng thái đã settle (đầu `handle`, và sau `on_key` ở lần nhấn phím), nên bước
    /// (a) của cổng không còn gì; đích độc lập vẫn được kiểm lại lúc giao. Sự kiện con trỏ: bước định tuyến chỉ ghi quy
    /// tắc chọn đích (`dispatch::PointerTo`); cổng giao xong mọi chuyển trạng thái của bước đó (mỗi cái rồi `on_message`
    /// của nó, kể cả đổi focus tiếp theo) rồi mới chọn canvas và gọi bộ nhận.
    fn finish(&mut self, mut routed: Routed<A::Msg>, event: &PlatformEvent, host: &mut dyn UiHost) {
        let canvas = dispatch::take_canvas_input(&self.index, &mut routed, event);
        self.settle(host);
        self.run_messages(std::mem::take(&mut routed.messages), host);
        if let Some(input) = canvas {
            self.deliver_input(input, host);
        }
        if routed.forward {
            self.forward(event, routed.target.as_ref(), host);
        }
    }

    /// Một khung: dựng lại nếu có đánh dấu, không thì layout lại nếu cuộn (U7) hay cỡ tạm của `split_pane` đã đổi, ghi tab hover của khung
    /// (`dispatch::commit_hover`), vẽ, rồi **chốt** khung: khung đã vẽ của các thanh tab thay khung cũ và lần nhấn đang
    /// giữ được đối chiếu với nó (`dispatch::frame_committed`; khi chỉ layout lại, `gone` chỉ có hàng của danh sách ảo). Sau khi vẽ (`paint` rồi
    /// `draw`), trước khi trả về (tức trước khung kế): `Resized` của khung vừa dựng hay vừa layout lại (kéo vạch của
    /// `split_pane` đổi cỡ canvas; cuộn thì không, và khi đó không có gì để giao) rồi chuyển trạng thái do chốt khung (kể cả hover đổi vì cuộn dời canvas dưới con
    /// trỏ), qua cổng giao (settle).
    fn redraw(&mut self, host: &mut dyn UiHost) {
        // Mỗi lần dựng khung (dựng lại hay chỉ layout lại) ghi kết quả của nó vào `last_error`: thành công thì xoá lỗi của
        // lần trước (Codex u7-r4 #4: sau một lần dựng lại lỗi, cây tốt cuối vẫn cuộn và layout lại được).
        let mut gone = Vec::new();
        let mut laid_out = false;
        self.stats = UiFrameStats::default();
        // Khung bit mới: bit của khung trước không còn (ADR 0017 QĐ-2; chốt ở `seal_invalidation` ngay trước khi vẽ).
        self.runtime.begin_frame_bits();
        // Chữ dở đang chờ cần một lần dựng lại, kể cả khi phím vừa rồi chỉ cuộn (`dirty` tắt).
        if self.dirty || !self.interrupted.is_empty() {
            self.dirty = false;
            match self.rebuild(host) {
                // `error`: lỗi của lần áp thứ hai (danh sách ảo); khung vẫn được chốt trên lần áp đầu.
                Ok(committed) => {
                    gone = committed.gone;
                    laid_out = true;
                    self.view_stale = false;
                    self.last_error = committed.error;
                }
                Err(e) => {
                    self.layout_stale = true;
                    self.last_error = Some(e);
                }
            }
        } else if self.runtime.needs_relayout() {
            match self.relayout(host) {
                Ok(committed) => {
                    gone = committed.gone;
                    laid_out = true;
                    self.last_error = committed.error;
                }
                Err(e) => {
                    self.layout_stale = true;
                    self.last_error = Some(e);
                }
            }
        }
        let revealed = self.reveal_caret(host, &mut gone, &mut laid_out);
        let calls = self.runtime.take_virtual_calls();
        self.stats.row_calls = calls.row;
        self.stats.key_of_calls = calls.key_of;
        self.stats.virtual_key_scans = calls.scans;
        dispatch::commit_hover(
            &self.index,
            &mut self.runtime,
            &self.input,
            &self.theme,
            self.scale,
        );
        // Khung đã vẽ của ô nhập được dựng cho lần vẽ này và chỉ được chốt cùng kết quả của nó: vẽ lỗi (danh sách rỗng
        // gửi xuống host) thì không còn khung nào, nên không có click hay vùng IME theo chữ vắng mặt trên màn hình.
        self.measure_list_rows(host);
        // Khung chữ đã đo ở `reveal_caret` thì chỉ vị trí của ô có thể đã đổi: không đo lại chữ nào.
        let (pending, pending_areas) = self.compute_text_frames(host, revealed.as_ref());
        let tooltip = self.place_tooltip(host);
        let env = self.seal_invalidation(&pending, &pending_areas, tooltip.as_ref());
        let painted = self.paint_tree(host, &pending, &pending_areas, tooltip.as_ref());
        let ok = painted.is_ok();
        let (text_frames, area_frames) = if ok {
            (pending, pending_areas)
        } else {
            (TextFrames::default(), AreaFrames::default())
        };
        let (list, frames) = self.list_or_empty(painted);
        self.frames = frames;
        self.tooltip = tooltip.filter(|_| ok);
        self.commit_text_frames(text_frames, area_frames);
        // Mốc "đã vẽ" của bit invalidation chỉ chốt cùng kết quả vẽ (sau khi độ lệch cuộn chữ đã vẽ vào state), và chỉ khi
        // layout hiện hành. Vẽ lỗi thì màn hình là danh sách rỗng (Codex u-r2-r1 #1); vẽ trên layout cũ thì state đã vẽ
        // (độ lệch cuộn chưa áp, ...) không khớp hình học trên màn hình (Codex u-r2-r4 #1). Cả hai: không chốt gì, bỏ mốc
        // môi trường, nên khung kế coi mọi nút như chưa từng vẽ. Không chốt mà vẫn giữ mốc cũ thì sai: thay đổi bật ở một
        // khung dự phòng rồi tắt ở khung sau (hover) sẽ bằng mốc cũ và mất `PAINT`.
        if ok && !self.layout_stale {
            self.painted_env = Some(env);
            self.runtime.commit_painted();
        } else {
            self.painted_env = None;
            self.runtime.discard_painted();
        }
        dispatch::frame_committed(
            &self.index,
            &self.frames,
            &self.runtime,
            &mut self.input,
            &gone,
        );
        // Vạch đang kéo vừa mất capture ở khung này: cỡ cũ hiện lại ở khung kế.
        if dispatch::split::abandon(&mut self.runtime, &mut self.input) {
            host.request_redraw();
        }
        // Tab đang kéo cũng vậy: thanh của nó hay chính nó vừa biến mất.
        if dispatch::dock::settle(&mut self.runtime, &mut self.input) {
            host.request_redraw();
        }
        if self.present {
            host.draw(list);
        }
        self.report_text_ime(host);
        // Chỉ từ đây (khung đã vẽ) `Resized` của khung vừa dựng mới được giao; chuyển trạng thái do chốt khung (focus đang
        // chờ được áp, đời kết thúc...) đã chờ sẵn từ `rebuild`. Thông điệp của chúng xin một khung mới.
        if laid_out {
            self.input.sizes = Some(PendingSizes::new(self.scale));
        }
        self.settle(host);
        let ends = dispatch::end_changes(&self.index, &mut self.runtime);
        self.run_messages(ends, host);
    }

    /// Chú thích của khung sắp vẽ, trên chỉ mục và layout của chính khung đó (modal vừa mở hay phần tử vừa mất thì không còn).
    fn place_tooltip(&mut self, host: &mut dyn UiHost) -> Option<TooltipFrame> {
        dispatch::tooltip::update(&mut env!(self, host));
        let tip = dispatch::tooltip::to_draw(&self.index, &mut self.input)?;
        let window = self.layout.nodes().first()?.rect;
        TooltipFrame::place(tip, window, &self.theme, self.scale, host)
    }

    /// Ngay trước khi vẽ: chốt bit invalidation của khung (`UiRuntime::seal_frame_bits`) và ghi số nút mang từng bit
    /// vào bộ đếm. Mốc so là lần vẽ **thành công** gần nhất: thay đổi môi trường (theme của cây đã dựng; viewport, tỉ
    /// lệ, thế hệ chữ của **layout đã áp**; tỉ lệ và thế hệ chữ của painter) và focus của cửa sổ so với môi trường của lần
    /// vẽ đó; chưa có mốc (khung đầu, lần vẽ trước lỗi: màn hình là danh sách rỗng, hay khung trước vẽ trên layout cũ:
    /// `layout_stale`) thì mọi nút nhận `FRESH`. Khung chữ của ô nhập (`pending`, đúng khung mà lần vẽ này dùng) khác khung
    /// đã vẽ ở đầu vào ngoài state (`TextFrame::differs_outside_state`: độ lệch cuộn ngang, pha nhấp nháy) thì ô nhận
    /// `PAINT`; ô có khung ở một bên mà không có ở bên kia cũng vậy. Ô nhiều dòng theo cùng quy tắc với khung vùng của nó
    /// (`pending_areas`, `AreaFrame::differs_outside_state`: độ lệch cuộn ngang và dọc mà khung chọn, pha nhấp nháy). Chú thích
    /// (`tooltip`) khác chú thích đã vẽ thì phần tử cũ và phần tử mới của nó nhận `PAINT`.
    ///
    /// Môi trường của khung là đúng đầu vào mà `paint_tree` đọc: lần dựng khung lỗi (viewport hay `view` hỏng) để lại
    /// layout, cây và theme đã chốt, nên kích thước vừa bị từ chối (`self.size`) không phải mốc (Codex u-r2-r2 #1).
    /// Trả môi trường đó: `redraw` chỉ lấy nó làm mốc khi vẽ thành công. Không đổi gì mà vẽ đọc.
    fn seal_invalidation(
        &mut self,
        pending: &TextFrames,
        pending_areas: &AreaFrames,
        tooltip: Option<&TooltipFrame>,
    ) -> PaintedEnv {
        let now = PaintedEnv {
            theme: self.theme,
            layout: self.laid_out,
            paint_scale: self.scale,
            paint_text_generation: self.text_generation,
            window_focused: self.window_focused,
        };
        let (env, focus_ring) = match &self.painted_env {
            Some(before) => before.diff(&now),
            None => (FRESH, true),
        };
        for (id, frame) in pending.iter() {
            let changed = self
                .text_frames
                .get(id)
                .is_none_or(|painted| frame.differs_outside_state(painted));
            if changed {
                self.runtime.mark_paint(id);
            }
        }
        for (id, _) in self.text_frames.iter() {
            if pending.get(id).is_none() {
                self.runtime.mark_paint(id);
            }
        }
        for (id, frame) in pending_areas.iter() {
            let area_changed = self
                .area_frames
                .get(id)
                .is_none_or(|painted| frame.differs_outside_state(painted));
            if area_changed {
                self.runtime.mark_paint(id);
            }
        }
        for (id, _) in self.area_frames.iter() {
            if pending_areas.get(id).is_none() {
                self.runtime.mark_paint(id);
            }
        }
        if self.tooltip.as_ref() != tooltip {
            for frame in self.tooltip.iter().chain(tooltip) {
                self.runtime.mark_paint(&frame.owner);
            }
        }
        self.stats.bit_counts = self.runtime.seal_frame_bits(env, focus_ring);
        now
    }

    /// Sau khi khung đã dựng (chữ của `view` đã vào ô, độ lệch cuộn đã áp), trước khi vẽ: ô vừa gõ mà dòng con trỏ bị cắt thì
    /// các `ScrollView` chứa nó cuộn và khung được layout lại (quy tắc 2b của `widgets::scroll`, ui#100). Trả các khung chữ
    /// đã đo cho việc đó (để lần vẽ không đo lại), `None` khi không có gì phải xét. Layout đang giữ đã cũ (dựng khung lỗi) thì
    /// yêu cầu chờ khung sau.
    fn reveal_caret(
        &mut self,
        host: &mut dyn UiHost,
        gone: &mut Vec<WidgetId>,
        laid_out: &mut bool,
    ) -> Option<(TextFrames, AreaFrames)> {
        if self.layout_stale {
            return None;
        }
        let (target, refocus) = self.runtime.take_caret_request()?;
        if !scroll::has_scroller(&self.layout, &target) {
            return None;
        }
        let frames = self.compute_text_frames(host, None);
        let caret = match frames.0.get(&target) {
            Some(frame) => frame.caret(),
            None => frames.1.get(&target).and_then(AreaFrame::caret),
        };
        let moved = scroll::reveal_caret(
            &mut self.runtime,
            &self.layout,
            (&self.theme, self.scale),
            (&target, caret),
            refocus,
        );
        if moved {
            match self.relayout(host) {
                Ok(committed) => {
                    gone.extend(committed.gone);
                    *laid_out = true;
                    if committed.error.is_some() {
                        self.last_error = committed.error;
                    }
                }
                // Hàng mới của danh sách ảo trùng khoá: chưa áp gì, nên khung giữ layout và độ lệch vừa dựng.
                Err(e) => {
                    scroll::restore_offsets(&mut self.runtime, &self.layout, self.scale);
                    self.runtime.clear_relayout();
                    self.last_error = Some(e);
                }
            }
        }
        Some(frames)
    }

    /// Ngay trước khi vẽ: khung đã vẽ (chưa chốt) của mọi ô nhập văn bản, kể cả độ lệch cuộn ngang giữ con trỏ trong
    /// vùng nhìn. Chỉ ô có chữ đã vẽ đổi mới được đo (một lời gọi `CaretMetrics::caret_positions` mỗi ô); ô khác dùng lại
    /// bảng của `measured` (khung vừa đo ở `reveal_caret`), không có thì của khung đã chốt. Không đổi runtime. Pha con trỏ lấy
    /// từ [`caret_phase`](Self::caret_phase) (nhấp nháy đồng bộ với ô đang focus của chính khung này).
    fn compute_text_frames(
        &mut self,
        host: &mut dyn UiHost,
        measured: Option<&(TextFrames, AreaFrames)>,
    ) -> (TextFrames, AreaFrames) {
        let caret_on = self.caret_phase(host);
        let input = FrameInput {
            theme: &self.theme,
            scale: self.scale,
            window: Rect::new(Point::new(0.0, 0.0), self.layout_viewport()),
            caret_on,
            generation: self.text_generation,
        };
        let (index, layout, runtime) = (&self.index, &self.layout, &self.runtime);
        let (previous, previous_areas) = match measured {
            Some((texts, areas)) => (texts, areas),
            None => (&self.text_frames, &self.area_frames),
        };
        with_caret_metrics(
            host,
            &mut self.segment_widths,
            self.text_generation,
            |metrics| {
                (
                    dispatch::text_frames(index, layout, runtime, previous, metrics, &input),
                    dispatch::area_frames(index, layout, runtime, previous_areas, metrics, &input),
                )
            },
        )
    }

    /// Ngay trước khi vẽ: hình học của mọi hàng danh sách thấy được (`list::measure_rows`), cùng scale với lần vẽ, đo mọi
    /// chuỗi nó cần bằng host ([`HostText`]: bề rộng liền chuỗi từ `UiHost::measure_text`, bảng vị trí con trỏ từ **cùng**
    /// bản đo con trỏ với ô nhập), khoá theo thế hệ chữ và scale của UI. Chuỗi đã có không được đo lại; vẽ dùng đúng hình
    /// học này.
    pub(crate) fn measure_list_rows(&mut self, host: &mut dyn UiHost) {
        let Some(tree) = &self.tree else {
            return;
        };
        let (layout, theme, texts) = (&self.layout, &self.theme, &mut self.row_texts);
        let scale = self.scale;
        texts.begin(self.text_generation, scale);
        // Các hàng thấy được của cây được ghi khi dựng chỉ mục (`InputIndex::list_rows`, cùng layout): không duyệt cây,
        // lấy thẳng từng hàng theo đường từ gốc (Codex list-measure-r3 #3, r5 #3: lượt duyệt cả cây là 3,5–6,1 % một
        // khung vẽ lại cây 10.001 nhãn, 16–28 % khi chúng trong `ScrollView`, 27 % với cây 6.005 node có danh sách 1.000
        // hàng; số đo ở `changes/U-LIST-MEASURE.md`). Lần chuẩn bị rỗng vẫn kết thúc (Codex list-measure-r4 #3): cùng
        // scale và thế hệ chữ thì `begin` giữ số đo, nên chỉ `finish` dọn được bộ nhớ đã quá giới hạn của khung trước.
        let index = &self.index;
        if index.list_rows().is_empty() {
            texts.finish();
            return;
        }
        let mut rows = HostText {
            host,
            cache: &mut self.segment_widths,
            generation: self.text_generation,
        };
        let rows_of_tree = list::RowIndex {
            rows: index.list_rows(),
            up: |i| index.parent_slot(i),
        };
        list::measure_rows(tree, layout, rows_of_tree, (theme, scale), texts, &mut rows);
        texts.finish();
    }

    /// Số đo chữ của các hàng danh sách (test trong crate).
    #[cfg(test)]
    pub(crate) fn row_texts(&self) -> &RowTexts {
        &self.row_texts
    }

    /// Chốt khung đã vẽ của các ô nhập và ô nhiều dòng sau một lần vẽ (rỗng nếu vẽ lỗi): độ lệch cuộn ngang của khung ô
    /// nhập, độ lệch cuộn ngang/dọc và khoá con trỏ đã đưa vào tầm nhìn của khung ô nhiều dòng vào runtime (setter
    /// `set_text_scroll_x`, `set_text_scroll_y`, `set_area_caret`: mỗi setter ghi nút đổi vào mốc "đã vẽ" chờ chốt, nên
    /// giá trị lần vẽ này đã dùng không thành thay đổi "mới" ở khung sau), rồi khung thay khung cũ (các lần sửa ghi sau
    /// khung cũ bị bỏ cùng nó).
    fn commit_text_frames(&mut self, frames: TextFrames, areas: AreaFrames) {
        for (id, frame) in frames.iter() {
            self.runtime.set_text_scroll_x(id, frame.scroll());
        }
        self.text_frames = frames;
        // Ô nhiều dòng: độ lệch cuộn dọc/ngang và khoá con trỏ đã đưa vào tầm nhìn của khung vào runtime.
        for (id, frame) in areas.iter() {
            let (x, y) = frame.scroll();
            self.runtime.set_text_scroll_x(id, x);
            self.runtime.set_text_scroll_y(id, y);
            if let (Some(key), Some(state)) = (frame.reveal(), self.runtime.state(id)) {
                let caret = state.area_caret.with_revealed(key);
                self.runtime.set_area_caret(id, caret);
            }
        }
        self.area_frames = areas;
    }

    /// Sau khi vẽ: hộp con trỏ của ô nhập đang focus ở khung vừa vẽ, cắt vào vùng thấy được của chữ (luôn hữu hạn, trong
    /// cửa sổ; `TextFrame::ime_area`), được báo làm vùng IME khi khác vùng host đang giữ (trạng thái chung với app và
    /// canvas, `dispatch::report_ime_area`).
    fn report_text_ime(&mut self, host: &mut dyn UiHost) {
        let Some(id) = dispatch::focused_text_input(&self.index, &self.runtime) else {
            return;
        };
        let area = match self.text_frames.get(&id) {
            Some(frame) => frame.ime_area(),
            None => self.area_frames.get(&id).and_then(AreaFrame::ime_area),
        };
        if let Some(area) = area {
            // Vùng luôn hữu hạn, kích thước không âm: host không có lý do từ chối; nếu vẫn từ chối thì lần vẽ sau báo lại.
            let _ = dispatch::report_ime_area(&mut self.input.ime_area, host, area);
        }
    }

    /// Khung đã vẽ của các thanh tab ở lần vẽ cuối (test trong crate).
    #[cfg(test)]
    pub(crate) fn tab_frames(&self) -> &TabFrames {
        &self.frames
    }

    /// Khung đã vẽ (đã chốt) của các ô nhập văn bản (test).
    #[cfg(test)]
    pub(crate) fn text_frames(&self) -> &TextFrames {
        &self.text_frames
    }

    /// Khung đã chốt của các ô nhiều dòng ở lần vẽ cuối (test trong crate).
    #[cfg(test)]
    pub(crate) fn area_frames(&self) -> &AreaFrames {
        &self.area_frames
    }

    /// Kết quả `paint` thành danh sách để `draw`. Lỗi `paint` ghi vào `last_error` và cho **danh sách rỗng**:
    /// không có danh sách tốt cuối để giữ, vì `rebuild` đã chốt cây và runtime mới trước khi `paint` chạy (khác
    /// lỗi ở `view`/`reconcile`/`layout`, nơi `rebuild` giữ nguyên trạng thái tốt). Chạm tới qua API công khai: painter
    /// của một canvas trả danh sách có clip lồng đã ở độ sâu `MAX_CLIP_DEPTH`, nên bọc thêm `ClipGroup` của canvas
    /// thì `paint` trả `PaintError::Clip`.
    ///
    /// `last_error` luôn nói về khung **vừa vẽ**: lần vẽ thành công xoá lỗi `Paint` cũ (canvas trả clip quá sâu khi
    /// được hover rồi trả danh sách hợp lệ khi con trỏ rời đi: khung hover không dựng lại `view`, nên chỉ ở đây mới
    /// biết lỗi đã hết). Lỗi dựng khung (`Reconcile`, `Layout`) giữ nguyên chừng nào khung còn vẽ cây dự phòng, kể cả
    /// khi cây đó vẽ lỗi: nó là nguyên nhân gốc, và chỉ lần dựng khung thành công kế tiếp (dựng lại, hay layout lại do
    /// cuộn ở `redraw`, Codex u7-r4 #4) mới xoá nó.
    ///
    /// Không vẽ gì thì cũng không có khung thanh tab nào (không gì bấm được).
    fn list_or_empty(
        &mut self,
        painted: Result<(DisplayList, TabFrames), PaintError>,
    ) -> (DisplayList, TabFrames) {
        let building_failed = matches!(
            self.last_error,
            Some(UiError::Reconcile(_) | UiError::Layout(_) | UiError::VirtualList(_))
        );
        match painted {
            Ok(painted) => {
                if !building_failed {
                    self.last_error = None;
                }
                painted
            }
            Err(e) => {
                if !building_failed {
                    self.last_error = Some(e.into());
                }
                (DisplayList::new(), TabFrames::default())
            }
        }
    }

    /// Vùng nhìn của layout: `size`, trừ khi nó có chiều bằng 0 (cửa sổ thu nhỏ: winit trên Windows gửi `Resized` 0x0 và vẫn
    /// có thể giao một khung) mà đã có layout trên vùng nhìn khác rỗng: khi đó là vùng nhìn của layout ấy. Layout ở cỡ 0 làm
    /// mọi widget rỗng, nên khung đó bỏ focus và huỷ preedit, không gì trả lại khi cửa sổ mở (issue #65). Cỡ hỏng (NaN, âm,
    /// quá lớn) không được che: nó vẫn là lỗi của `check_layout_input`.
    fn layout_viewport(&self) -> Size {
        let empty = |size: Size| size.width == 0.0 || size.height == 0.0;
        match self.laid_out {
            Some(last)
                if empty(self.size)
                    && !empty(last.viewport)
                    && check_layout_input(LayoutInput::new(self.size, self.scale, &self.theme))
                        .is_ok() =>
            {
                last.viewport
            }
            _ => self.size,
        }
    }

    /// `view → reconcile → layout`. Giao dịch: lỗi giữ nguyên cây, layout, chỉ mục input, theme VÀ runtime
    /// (state widget, pointer capture, focus) của khung trước. **Kiểm trước rồi áp**, không sao chép runtime: mọi điều kiện
    /// lỗi của lần dựng được kiểm trước khi đổi bất cứ gì (trùng khoá: `ResolvedTree::resolve`; viewport hỏng:
    /// `check_layout_input`, cùng hàm mà `layout` dùng), theo đúng thứ tự lỗi của đường ống (`Reconcile` trước `Layout`);
    /// sau đó mọi bước (áp `reconcile`, layout, chỉ mục, chốt focus...) đều không có kiểu lỗi trong chữ ký, nên không thể
    /// dừng giữa chừng để lại trạng thái nửa vời. Layout vẫn chạy **sau** khi áp (nó đọc state đã reconcile).
    ///
    /// Danh sách ảo ([`crate::widgets::virtual_list`]): cây của `view` được dựng hàng (`predict`, `fill`) trước bước kiểm, nên
    /// khoá trùng trong các hàng đó cũng là lỗi trước khi áp. `build_frame` có thể áp lần thứ hai; lỗi của lần đó không huỷ
    /// khung (`Committed::error`).
    ///
    /// Trả các widget bị gỡ hoặc reset (cho `dispatch::frame_committed`). Không gọi bộ nhận canvas nào: `Resized` và
    /// chuyển trạng thái do chốt khung chờ tới khi `redraw` đã vẽ khung (chỉ mục khung trước được giữ ở `retired` cho
    /// thông báo mất trạng thái của các đời vừa kết thúc).
    fn rebuild(&mut self, host: &mut dyn UiHost) -> Result<Committed, UiError> {
        #[cfg(test)]
        if self.legacy_rebuild {
            return self.rebuild_by_clone(host);
        }
        let theme = self.app.theme();
        let mut tree = self.app.view();
        self.view_count += 1;
        self.stats.view_calls += 1;
        // Kiểm: không đổi gì (trừ bộ đếm lời gọi closure của danh sách ảo).
        let resolved = ResolvedTree::resolve(&tree)?;
        let checked =
            check_layout_input(LayoutInput::new(self.layout_viewport(), self.scale, &theme))?;
        let areas = scroll::reading_areas(&resolved, &self.runtime);
        let areas: Vec<WidgetId> = areas.into_iter().cloned().collect();
        let plan = virtual_list::predict(
            &resolved,
            &areas,
            &self.layout,
            &self.runtime,
            checked.get(),
        );
        self.runtime.count_virtual_calls(plan.calls);
        let (windows, mut holds) = (plan.windows, plan.holds);
        let mut ids = resolved.into_ids();
        if !windows.is_empty() {
            fill_rows(&mut tree, &mut ids, &windows, &mut self.runtime)?;
        }
        let resolved = ids.of(&tree);
        scroll::hold_content(
            &resolved,
            &areas,
            &self.layout,
            &self.runtime,
            self.scale,
            &mut holds,
        );
        let laid_out = LaidOutEnv::of(&checked, self.text_generation);
        // Áp: từ đây không còn đường lỗi. Bit invalidation của mỗi nút giữ đời so với cây đã dựng (và đã vẽ) lần trước.
        let lives = apply_tree(
            &mut self.runtime,
            &resolved,
            |runtime| runtime.apply(&resolved, self.tree.as_ref()),
            &windows,
            &mut self.stats,
        );
        self.runtime.set_holds(holds);
        dispatch::split::settle(&resolved, &lives.gone, &mut self.runtime, &mut self.input);
        self.input.view_applied();
        let ids = resolved.into_ids();
        let built = build_frame(
            (&mut tree, ids),
            &checked,
            &mut self.runtime,
            &mut self.input,
            FrameDelta {
                painted: &self.frames,
                lives,
                texts: TextSource {
                    cache: &mut self.segment_widths,
                    generation: self.text_generation,
                },
                previous: (self.laid_out)
                    .filter(|old| old.same_text(&laid_out))
                    .map(|_| &self.layout),
            },
            &mut self.stats,
            host,
        );
        // Ô nhập văn bản: `value` của cây mới vào state soạn thảo (trùng thì không đổi gì, khác thì con trỏ được kẹp).
        dispatch::sync_text_values(&built.index, &mut self.runtime);
        self.cancel_retired_timers(host);
        // Canvas: mất trạng thái của các đời vừa kết thúc tới bộ nhận của khung trước, nên giữ chỉ mục đó tới khi chúng
        // đã giao (`settle`). Một khung mới tới khi thông báo của khung trước nữa còn chờ (chỉ khi lần settle đó chạm giới
        // hạn) thì các thông báo đó không còn bộ nhận: chúng bị bỏ (trạng thái đã xoá).
        self.retired = vec![std::mem::replace(&mut self.index, built.index)];
        self.laid_out = Some(laid_out);
        self.layout_stale = false;
        self.theme = theme;
        self.layout = built.layout;
        self.tree = Some(tree);
        self.stats.rebuilds += 1;
        Ok(Committed {
            gone: built.gone,
            error: built.error,
        })
    }

    /// Đường phím của widget bị gỡ hoặc đặt lại đã bị quên trong `build_frame` (máy trạng thái bàn phím,
    /// `crate::keyboard`), và mọi trạng thái canvas của chúng đã kết thúc ở bước áp (`CanvasLife::retire`); hẹn giờ nhấp đúp
    /// của chuỗi bị huỷ ở đó được huỷ ở host ngay khi khung chốt.
    fn cancel_retired_timers(&mut self, host: &mut dyn UiHost) {
        for timer in self.runtime.canvas_life_mut().take_retired_timers() {
            self.ui_timers.cancel_click(host, timer);
        }
    }

    /// Đường dựng lại **cũ** (trước khi có "kiểm trước rồi áp"), giữ làm oracle cho test: `reconcile` trên bản sao của
    /// runtime, bản sao chỉ thay bản cũ khi mọi bước đã thành công. Kết quả ngoài phải giống hệt [`rebuild`](Self::rebuild).
    ///
    /// **Giới hạn**: oracle này chỉ khác đường mới ở **thứ tự kiểm/áp và cách giao dịch** (sao chép rồi thay, so với kiểm
    /// trước rồi áp). Nó vẫn gọi `UiRuntime::reconcile_from` hiện tại (bản dùng arena) và dùng chung `build_frame`,
    /// `layout_resolved` với đường mới, nên **không** phát hiện lỗi chung của các phần đó. Thuật toán `reconcile` được
    /// kiểm riêng với mô hình `Legacy` (bản chép thuật toán cũ, `retained_model`); bố cục được kiểm với kết quả tính tay
    /// trong `tests/rebuild_layout.rs`.
    #[cfg(test)]
    fn rebuild_by_clone(&mut self, host: &mut dyn UiHost) -> Result<Committed, UiError> {
        let theme = self.app.theme();
        let mut tree = self.app.view();
        self.view_count += 1;
        self.stats.view_calls += 1;
        // Danh sách ảo: cùng bước dự đoán và dựng hàng với đường mới (oracle này không kiểm chúng).
        let resolved = ResolvedTree::resolve(&tree)?;
        let checked =
            check_layout_input(LayoutInput::new(self.layout_viewport(), self.scale, &theme))?;
        let areas = scroll::reading_areas(&resolved, &self.runtime);
        let areas: Vec<WidgetId> = areas.into_iter().cloned().collect();
        let plan = virtual_list::predict(
            &resolved,
            &areas,
            &self.layout,
            &self.runtime,
            checked.get(),
        );
        self.runtime.count_virtual_calls(plan.calls);
        let (windows, mut holds) = (plan.windows, plan.holds);
        let mut ids = resolved.into_ids();
        if !windows.is_empty() {
            fill_rows(&mut tree, &mut ids, &windows, &mut self.runtime)?;
        }
        let filled = ResolvedTree::resolve(&tree)?;
        scroll::hold_content(
            &filled,
            &areas,
            &self.layout,
            &self.runtime,
            self.scale,
            &mut holds,
        );
        let mut runtime = self.runtime.clone();
        let allocs_before = runtime.node_allocs();
        let report = runtime.reconcile_from(&tree, self.tree.as_ref())?;
        for window in &windows {
            let rows = window.rows.clone();
            runtime.materialized(&window.id, rows, window.grid.clone(), window.shift);
        }
        runtime.set_holds(holds);
        let laid_out = LaidOutEnv::of(&checked, self.text_generation);
        let resolved = ResolvedTree::resolve(&tree).map_err(LayoutError::from)?;
        self.stats.applies += 1;
        self.stats.node_allocs += runtime.node_allocs() - allocs_before;
        self.stats.nodes_reconciled += resolved.widgets().len() as u64;
        self.stats.nodes_classified += runtime.classified();
        self.stats.nodes_removed += (report.removed.len() + report.reset.len()) as u64;
        let lives = Lives::of(&report);
        dispatch::split::settle(&resolved, &lives.gone, &mut runtime, &mut self.input);
        self.input.view_applied();
        let ids = resolved.into_ids();
        let built = build_frame(
            (&mut tree, ids),
            &checked,
            &mut runtime,
            &mut self.input,
            FrameDelta {
                painted: &self.frames,
                lives,
                texts: TextSource {
                    cache: &mut self.segment_widths,
                    generation: self.text_generation,
                },
                previous: (self.laid_out)
                    .filter(|old| old.same_text(&laid_out))
                    .map(|_| &self.layout),
            },
            &mut self.stats,
            host,
        );
        dispatch::sync_text_values(&built.index, &mut runtime);
        self.runtime = runtime;
        self.cancel_retired_timers(host);
        self.retired = vec![std::mem::replace(&mut self.index, built.index)];
        self.laid_out = Some(laid_out);
        self.layout_stale = false;
        self.theme = theme;
        self.layout = built.layout;
        self.tree = Some(tree);
        self.stats.rebuilds += 1;
        Ok(Committed {
            gone: built.gone,
            error: built.error,
        })
    }

    /// Chỉ layout lại (không `view`, không `reconcile`) trên cây của khung đã dựng, khi chỉ có độ lệch cuộn hay cỡ tạm của `split_pane` đổi
    /// (`UiRuntime::needs_relayout`): con lăn, thanh cuộn, phím cuộn, `scroll_into_view`, cuộn dải tab. Từ U-VIRTUAL-LIST:
    /// khi độ lệch đưa hàng chưa vật chất hoá của một danh sách ảo vào vùng nhìn thì hàng được thay ngay trên cây và
    /// chỉ chúng được áp (`apply_rows`, vẫn không `view`); phần còn lại của cây không bị chép hay áp lại.
    ///
    /// Đầu vào là viewport, tỉ lệ và bản đo **hiện tại**, không phải của layout đang giữ: sau một lần dựng bị từ chối
    /// (`Resized` hỏng, hay `view` hỏng sau một `Resized` hoặc đổi font) chúng có thể chưa từng được áp. Viewport hay tỉ lệ
    /// không hợp lệ thì trả `UiError::Layout`, giữ nguyên khung trước và yêu cầu layout lại; hợp lệ thì áp đầu vào mới trên
    /// cây đã dựng. Cây không đổi thì không trùng khoá: nó đã qua kiểm khi dựng. Từ U-VIRTUAL-LIST: hàng vừa vật chất hoá
    /// thì có thể trùng khoá, và lỗi đó giữ nguyên khung trước như lỗi viewport.
    fn relayout(&mut self, host: &mut dyn UiHost) -> Result<Committed, UiError> {
        let Some(mut tree) = self.tree.take() else {
            self.runtime.clear_relayout();
            return Ok(Committed::default());
        };
        let committed = self.relayout_tree(&mut tree, host);
        self.tree = Some(tree);
        committed
    }

    /// Thân của [`relayout`](Self::relayout) trên `tree`, cây của khung đã dựng; lỗi thì `tree` như cũ.
    fn relayout_tree(
        &mut self,
        tree: &mut Element<A::Msg>,
        host: &mut dyn UiHost,
    ) -> Result<Committed, UiError> {
        // Kiểm trước (cùng thứ tự lỗi với `layout`: viewport rồi trùng khoá), rồi áp.
        let checked = check_layout_input(LayoutInput::new(
            self.layout_viewport(),
            self.scale,
            &self.theme,
        ))?;
        let laid_out = LaidOutEnv::of(&checked, self.text_generation);
        let resolved = ResolvedTree::resolve(tree).map_err(LayoutError::from)?;
        let windows =
            virtual_list::missing(&resolved, &self.layout, &self.runtime, checked.get(), 0);
        let holds = virtual_list::holds(&self.layout, &self.runtime, checked.get(), None);
        let mut ids = resolved.into_ids();
        let mut lives = Lives::default();
        if !windows.is_empty() {
            let (rows, spans) = fill_rows(tree, &mut ids, &windows, &mut self.runtime)?;
            let filled = ids.of(tree);
            lives = apply_tree(
                &mut self.runtime,
                &filled,
                |runtime| runtime.apply_rows(&filled, &rows, &spans),
                &windows,
                &mut self.stats,
            );
            ids = filled.into_ids();
        }
        self.runtime.set_holds(holds);
        let built = build_frame(
            (tree, ids),
            &checked,
            &mut self.runtime,
            &mut self.input,
            FrameDelta {
                painted: &self.frames,
                lives,
                texts: TextSource {
                    cache: &mut self.segment_widths,
                    generation: self.text_generation,
                },
                previous: (self.laid_out)
                    .filter(|old| old.same_text(&laid_out))
                    .map(|_| &self.layout),
            },
            &mut self.stats,
            host,
        );
        self.cancel_retired_timers(host);
        if !windows.is_empty() || built.grown {
            // Hàng vừa dựng (ở đây hay trong `build_frame`) có thể chứa ô nhập mới: ô nhận `value` ngay ở khung này, không đợi
            // lần `view` kế tiếp, nếu không nó trống và bỏ phím đầu.
            dispatch::init_text_values(&built.index, &mut self.runtime);
            // Hàng vừa bỏ có thể chứa canvas: giữ bộ nhận của nó cho thông báo mất trạng thái, như ở `rebuild`. Thêm vào chứ
            // không thay: thông báo mà `rebuild` của chính khung này vừa xếp (`reveal_caret`) còn chờ bộ nhận ở chỉ mục trước.
            self.retired
                .push(std::mem::replace(&mut self.index, built.index));
        } else {
            // Không đời nào kết thúc. `retired` để nguyên: nó có thể còn thông báo của khung trước chưa giao.
            self.index = built.index;
        }
        // Layout lại áp đầu vào **hiện tại** (viewport, tỉ lệ, bản đo) trên cây đã dựng: có thể khác layout trước nếu lần
        // dựng lại trước đó bị từ chối (`view` hỏng) sau một `Resized` hay đổi font.
        self.laid_out = Some(laid_out);
        self.layout_stale = false;
        self.layout = built.layout;
        Ok(Committed {
            gone: built.gone,
            error: built.error,
        })
    }

    /// Vẽ khung hiện tại; `host` chỉ để painter của canvas đo chữ (`CanvasPaint::text_size`).
    fn paint_tree(
        &self,
        host: &mut dyn UiHost,
        text_frames: &TextFrames,
        area_frames: &AreaFrames,
        tooltip: Option<&TooltipFrame>,
    ) -> Result<(DisplayList, TabFrames), PaintError> {
        let Some(tree) = &self.tree else {
            return Ok((DisplayList::new(), TabFrames::default()));
        };
        let input = self.paint_input(text_frames, area_frames, tooltip);
        paint_measured(
            tree,
            &self.layout,
            &self.runtime,
            &input,
            &mut HostMeasure(host),
        )
    }

    /// Đầu vào vẽ của khung hiện tại: **chỗ duy nhất** dựng `PaintInput` của `UiApp`, cho lần vẽ thật (`paint_tree`, với
    /// khung chờ chốt của ô nhập và ô nhiều dòng) lẫn vết vẽ của oracle (`paint_trace`, với khung đã chốt). Nguồn vẽ mới
    /// thêm ở đây tới cả hai.
    fn paint_input<'a>(
        &'a self,
        text_frames: &'a TextFrames,
        area_frames: &'a AreaFrames,
        tooltip: Option<&'a TooltipFrame>,
    ) -> PaintInput<'a> {
        PaintInput::new(&self.theme, self.scale)
            .with_focused(self.runtime.focused())
            .with_focus_visible(self.runtime.focus_visible())
            .with_window_focused(self.window_focused)
            .with_text_generation(self.text_generation)
            .with_text_frames(text_frames)
            .with_row_texts(&self.row_texts)
            .with_area_frames(area_frames)
            .with_tooltip(tooltip)
    }
}

impl<A: Ui> App for UiApp<A>
where
    A::Msg: Clone + 'static,
{
    fn event(&mut self, event: PlatformEvent, ctx: &mut Context) {
        self.handle(event, ctx);
    }
}

/// Lần xin đọc clipboard chờ câu trả lời của `UiApp` (bảng trạng thái ở mục 8 và 10 của `changes/U-CLIPBOARD.md`). Hợp
/// đồng (`UiHost::request_clipboard_text`, như engine): câu trả lời của một sự kiện có xin tới **ngay sau** sự kiện đó, trước
/// mọi sự kiện khác; câu tới sau một sự kiện khác là **muộn** và bị bỏ (không tới ô, không tới app). Một sự kiện là một lời
/// gọi `UiApp::handle` cùng các `UiApp::post` với scope nó trả (một `App::event`): chỉ `handle` đặt ranh giới
/// ([`begin_event`]); `post` với scope cũ không ghi nhận lần xin ([`begin_post`]).
/// Câu trả lời không mang mã yêu cầu, nên `UiApp` chỉ dựa vào vị trí của nó: lần xin của sự kiện vừa xử lý (`awaiting`)
/// hết hạn ở đầu sự kiện kế tiếp, và host trả lời đúng thứ tự nên câu của lần xin đã hết hạn (`late`) tới trước mọi câu
/// sau. Không có `Debug`: lần cắt giữ chuỗi đã ghi.
///
/// [`begin_event`]: ClipboardWait::begin_event
/// [`begin_post`]: ClipboardWait::begin_post
#[derive(Default)]
struct ClipboardWait {
    /// Lần xin của sự kiện vừa xử lý: đặt trong sự kiện đó, chốt bởi `ClipboardText` ngay sau nó.
    awaiting: Option<Awaiting>,
    /// Số lần xin đã hết hạn mà câu trả lời chưa tới: `late` câu kế tiếp là của chúng, muộn. Với host đúng hợp đồng luôn 0.
    late: usize,
    /// Sự kiện đang chạy (lần `handle` gần nhất) là `ClipboardText`: lần xin trong đó bị engine bỏ.
    answering: bool,
    /// Lời gọi đang chạy (`handle`, hay `post`) ghi nhận lần xin: không trong sự kiện `ClipboardText`, và với `post` thì
    /// scope là của lần `handle` gần nhất.
    recording: bool,
}

/// Các lần xin đọc của một sự kiện (engine trả **một** câu cho cả sự kiện, dù xin nhiều lần).
#[derive(Default)]
struct Awaiting {
    /// Việc của ô nhập (dán, hay xác nhận một lần cắt).
    field: Option<FieldWait>,
    /// App cũng đã xin qua `UiCx`: câu trả lời tới cả `on_platform_event`.
    app: bool,
}

/// Việc của ô nhập đang chờ câu trả lời clipboard. Đích là **đời** ô (id và thế hệ) lúc xin, không chỉ id.
enum FieldWait {
    /// `Ctrl+V`: dán câu trả lời vào đời ô này.
    Paste(Life),
    /// `Ctrl+X`: câu trả lời là lần đọc xác nhận của lần cắt này.
    Cut(CutWait),
}

/// Lần cắt chờ xác nhận (`UiApp::confirm_cut`): đời ô, chuỗi đã ghi, vùng chọn lúc cắt.
struct CutWait {
    life: Life,
    written: String,
    selection: Range<usize>,
}

impl ClipboardWait {
    /// Đầu mỗi `UiApp::handle`, **trước** mọi callback (`settle`, định tuyến). `ClipboardText` (`answering`): lượt này không
    /// ghi nhận lần xin nào (engine bỏ chúng), nên lần xin do callback của chính lượt này (kể cả callback canvas còn chờ từ
    /// lần `settle` chạm giới hạn, Codex uclip-r4) không thể nhận câu trả lời ([`answered`](Self::answered), ở
    /// `UiApp::clipboard_answer`). Sự kiện khác: lần xin của sự kiện trước hết hạn.
    fn begin_event(&mut self, answering: bool) {
        self.answering = answering;
        self.recording = !answering;
        if !answering {
            self.expire();
        }
    }

    /// Lần xin của sự kiện trước, nếu chưa có câu trả lời, hết hạn; câu của nó, nếu tới, là muộn.
    fn expire(&mut self) {
        if self.awaiting.take().is_some() {
            self.late = self.late.saturating_add(1);
        }
    }

    /// Đầu mỗi `UiApp::post`. `current`: scope của `post` là của lần `handle` gần nhất của chính `UiApp` đó. Lần xin trong
    /// `post` được ghi nhận khi và chỉ khi `current` và sự kiện của lần `handle` đó không phải `ClipboardText`.
    fn begin_post(&mut self, current: bool) {
        self.recording = current && !self.answering;
    }

    /// Lần xin của sự kiện đang xử lý (tạo nếu chưa có): việc của ô sau thay việc trước, cờ app cộng dồn. `None` khi lời gọi
    /// đang chạy không ghi nhận lần xin (`recording`): lần xin đó không được chờ.
    fn ask(&mut self) -> Option<&mut Awaiting> {
        if !self.recording {
            return None;
        }
        Some(self.awaiting.get_or_insert_with(Awaiting::default))
    }

    /// Một câu trả lời vừa tới: lần xin của nó nếu nó đúng hạn; `None` nếu nó muộn hay không ai xin.
    fn answered(&mut self) -> Option<Awaiting> {
        if self.late == 0 {
            return self.awaiting.take();
        }
        self.late -= 1;
        // Câu muộn này tới ngay sau sự kiện vừa xử lý: câu của lần xin trong sự kiện đó không còn tới ngay sau nó.
        self.expire();
        None
    }

    /// Cuối mỗi `UiApp::handle` và `UiApp::post`: sau `exit` engine không giao gì nữa, quên hết.
    fn end_event(&mut self, exited: bool) {
        if exited {
            *self = Self::default();
        }
    }
}

/// Experimental: Opens a window and runs `app` until exit. Equivalent to `platform::run(config, UiApp::new(app))`.
///
/// The window title is `config.title` and cannot be changed through [`UiCx`] after opening: the engine has
/// `Context::set_title`, but `UiHost` and `UiCx` do not wire it up (SDK P2, question 8: not added). An app that needs
/// to change the title implements the engine's `App` around [`UiApp`] itself and calls `Context::set_title` in
/// `App::event`.
pub fn run<A: Ui + 'static>(config: WindowConfig, app: A) -> Result<(), Error>
where
    A::Msg: Clone + 'static,
{
    platform::run(config, UiApp::new(app))
}

mod composition;

#[cfg(test)]
mod clipboard_model;

#[cfg(test)]
mod timer_model;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::input::CursorIcon;
    use crate::testing::FakeHost;

    struct Silent {
        seen: Vec<PlatformEvent>,
    }

    impl Ui for Silent {
        type Msg = ();
        fn update(&mut self, _: ()) {}
        fn view(&self) -> Element<()> {
            Element::label("x")
        }
        fn on_platform_event(&mut self, event: &PlatformEvent, _cx: &mut UiCx<'_>) -> EventFlow {
            self.seen.push(event.clone());
            EventFlow::Continue
        }
    }

    #[test]
    fn list_or_empty_swaps_a_paint_error_for_an_empty_list_and_records_it() {
        let mut app = UiApp::new(Silent { seen: Vec::new() });
        assert_eq!(
            app.list_or_empty(Ok((DisplayList::new(), TabFrames::default()))),
            (DisplayList::new(), TabFrames::default())
        );
        assert!(app.last_error().is_none());
        let (list, frames) = app.list_or_empty(Err(PaintError::Clip("hỏng".into())));
        assert_eq!(list, DisplayList::new());
        assert_eq!(
            frames,
            TabFrames::default(),
            "không vẽ gì thì không có vùng bấm"
        );
        assert!(matches!(app.last_error(), Some(UiError::Paint(_))));
    }

    /// Codex canvas-r3: lần vẽ thành công xoá lỗi vẽ cũ; lỗi dựng khung giữ nguyên dù cây dự phòng vẽ được hay vẽ lỗi.
    #[test]
    fn a_good_paint_clears_an_old_paint_error_but_never_a_build_error() {
        let mut app = UiApp::new(Silent { seen: Vec::new() });
        app.list_or_empty(Err(PaintError::Clip("hỏng".into())));
        app.list_or_empty(Ok((DisplayList::new(), TabFrames::default())));
        assert!(app.last_error().is_none(), "lỗi vẽ cũ bị xoá");

        // Viewport âm (không dùng NaN: NaN khác chính nó nên `assert_eq!` luôn trượt).
        let layout_error: UiError = LayoutError::InvalidViewport(Size::new(-1.0, 0.0)).into();
        app.last_error = Some(layout_error.clone());
        app.list_or_empty(Ok((DisplayList::new(), TabFrames::default())));
        assert_eq!(
            app.last_error(),
            Some(&layout_error),
            "cây dự phòng vẽ được"
        );
        app.list_or_empty(Err(PaintError::Clip("hỏng".into())));
        assert_eq!(app.last_error(), Some(&layout_error), "cây dự phòng vẽ lỗi");
    }

    /// Một ô nhập có khoá.
    struct OneField;

    impl Ui for OneField {
        type Msg = ();
        fn update(&mut self, _: ()) {}
        fn view(&self) -> Element<()> {
            let input = crate::widgets::text_input::TextInput::new(String::new(), |_| ());
            Element::column(vec![Element::text_input(input).with_key("name")])
        }
    }

    fn one_field() -> (UiApp<OneField>, FakeHost) {
        let mut app = UiApp::new(OneField);
        let mut host = FakeHost::new();
        let size = Size::new(200.0, 100.0);
        app.handle(
            PlatformEvent::Resized {
                size,
                scale_factor: 1.0,
            },
            &mut host,
        );
        app.handle(PlatformEvent::RedrawRequested, &mut host);
        (app, host)
    }

    /// ui#108: không widget nào khuất thì chỉ mục focus không cấp phát gì cho việc đánh dấu khuất.
    #[test]
    fn a_frame_without_hidden_widgets_allocates_no_hidden_marks() {
        let (app, _) = one_field();
        assert_eq!(app.index.focus.order().len(), 1);
        assert_eq!(app.index.focus.hidden_capacity(), 0);
    }

    /// ui#108: yêu cầu giữ con trỏ sau khi gõ dùng chính id của sự kiện, không sao chép đường dẫn.
    #[test]
    fn typing_moves_the_id_into_the_caret_request() {
        let (mut app, mut host) = one_field();
        let id = WidgetId::from_keys(["name"]);
        assert!(app.index.focus.contains(&id));
        dispatch::apply_focus(&mut app.runtime, &mut host, Some(id.clone()));
        app.handle(PlatformEvent::RedrawRequested, &mut host);

        let path = id.path().as_ptr();
        app.respond_text(id, TextEvent::Commit("a".into()), &mut host);
        let (target, _) = app
            .runtime
            .take_caret_request()
            .expect("gõ xin giữ con trỏ");
        assert_eq!(target.path().as_ptr(), path);
    }

    /// `view` có hoặc không có nhãn thứ hai.
    struct Toggle {
        two: bool,
    }

    impl Ui for Toggle {
        type Msg = ();
        fn update(&mut self, _: ()) {}
        fn view(&self) -> Element<()> {
            let mut children = vec![Element::label("a")];
            if self.two {
                children.push(Element::label("b"));
            }
            Element::column(children)
        }
    }

    fn resized(app: &mut UiApp<Toggle>, host: &mut FakeHost, size: Size) {
        app.handle(
            PlatformEvent::Resized {
                size,
                scale_factor: 1.0,
            },
            host,
        );
        app.handle(PlatformEvent::RedrawRequested, host);
    }

    #[test]
    fn a_failed_rebuild_leaves_runtime_state_and_capture_untouched() {
        let mut app = UiApp::new(Toggle { two: true });
        let mut host = FakeHost::new();
        resized(&mut app, &mut host, Size::new(200.0, 100.0));
        assert!(app.last_error().is_none());
        let b = crate::id::WidgetId::root().positional_child(1);
        app.runtime.state_mut(&b).unwrap().hovered = true;
        app.runtime.capture_mut().begin(b.clone()).unwrap();

        // View bỏ nhãn `b` nhưng viewport không hợp lệ: layout lỗi nên cả khung không được áp dụng.
        app.app_mut().two = false;
        resized(&mut app, &mut host, Size::new(f32::NAN, 10.0));
        assert!(matches!(app.last_error(), Some(UiError::Layout(_))));
        assert!(app.runtime().contains(&b), "state không được dọn khi lỗi");
        assert!(app.runtime().state(&b).unwrap().hovered);
        assert_eq!(app.runtime().capture().owner(), Some(&b));
        assert_eq!(app.layout().len(), 3, "layout khung tốt cuối được giữ");

        // Viewport hợp lệ lại: khung được dựng, `b` mới bị dọn và capture của nó bị huỷ.
        resized(&mut app, &mut host, Size::new(200.0, 100.0));
        assert!(app.last_error().is_none());
        assert!(!app.runtime().contains(&b));
        assert_eq!(app.runtime().capture().owner(), None);
        assert_eq!(app.layout().len(), 2);
    }

    #[test]
    fn an_invalid_viewport_then_a_valid_one_keeps_widget_state_for_a_stable_tree() {
        let mut app = UiApp::new(Toggle { two: true });
        let mut host = FakeHost::new();
        resized(&mut app, &mut host, Size::new(200.0, 100.0));
        let b = crate::id::WidgetId::root().positional_child(1);
        app.runtime.state_mut(&b).unwrap().pressed = true;
        app.runtime.capture_mut().begin(b.clone()).unwrap();
        resized(&mut app, &mut host, Size::new(-1.0, 10.0));
        assert!(matches!(app.last_error(), Some(UiError::Layout(_))));
        resized(&mut app, &mut host, Size::new(200.0, 100.0));
        assert!(app.last_error().is_none());
        assert!(app.runtime().state(&b).unwrap().pressed);
        assert_eq!(app.runtime().capture().owner(), Some(&b));
    }

    /// Một nút "inc" duy nhất: đủ để một cú nhấp đặt hẹn giờ nhấp đúp nội bộ của UI.
    struct OneButton;

    impl Ui for OneButton {
        type Msg = u8;
        fn update(&mut self, _: u8) {}
        fn view(&self) -> Element<u8> {
            Element::column(vec![Element::button("+1", 1).with_key("inc")])
        }
    }

    /// Nhấp vào giữa nút "inc" (rê tới, nhấn, nhả) qua `FakeHost`.
    fn click_inc(app: &mut UiApp<OneButton>, host: &mut FakeHost) {
        let rect = app
            .layout()
            .get(&crate::id::WidgetId::from_keys(["inc"]))
            .expect("nút inc có trong layout")
            .rect;
        let position = crate::engine::geometry::Point::new(
            rect.origin.x + rect.size.width / 2.0,
            rect.origin.y + rect.size.height / 2.0,
        );
        app.handle(PlatformEvent::PointerMoved { position }, host);
        for state in [ButtonState::Pressed, ButtonState::Released] {
            app.handle(
                PlatformEvent::PointerButton {
                    button: crate::engine::input::PointerButton::Primary,
                    state,
                    position,
                },
                host,
            );
        }
    }

    #[test]
    fn a_scripted_run_that_fails_before_the_first_event_leaves_the_ui_timers_and_click_chain() {
        let mut app = UiApp::new(OneButton).with_draw(false);
        let mut host = FakeHost::new();
        app.handle(
            PlatformEvent::Resized {
                size: Size::new(200.0, 100.0),
                scale_factor: 1.0,
            },
            &mut host,
        );
        app.handle(PlatformEvent::RedrawRequested, &mut host);
        click_inc(&mut app, &mut host);
        assert_eq!(app.click_count(), 1);
        assert_eq!(app.ui_timers.click_len(), 1, "hẹn giờ nhấp đúp đang treo");

        // `duration` tràn `Instant`: engine trả `Error::Budget` trước khi giao sự kiện đầu tiên (và trước cả
        // khi nạp font), nên không cần font hệ thống cho test này.
        let err = crate::testing::run_scripted_app(
            &mut app,
            Size::new(200.0, 100.0),
            Vec::new(),
            Duration::MAX,
        )
        .expect_err("duration tràn Instant");
        assert!(matches!(err, Error::Budget(_)), "{err:?}");
        assert_eq!(
            app.ui_timers.click_len(),
            1,
            "lỗi khởi tạo không được bỏ hẹn giờ"
        );

        // Chuỗi nhấp cũng còn: nhấp lần hai (cùng chỗ, chưa hết 500 ms) là lần nhấp thứ hai.
        click_inc(&mut app, &mut host);
        assert_eq!(app.click_count(), 2, "chuỗi nhấp không bị quên");
    }

    /// Ô nhập hay canvas (có vùng IME cục bộ) khoá `owner`, focus được bằng Tab.
    struct ImeOwner {
        canvas: bool,
    }

    impl Ui for ImeOwner {
        type Msg = ();
        fn update(&mut self, _: ()) {}
        fn view(&self) -> Element<()> {
            let owner = if self.canvas {
                Element::canvas(
                    crate::widgets::canvas::Canvas::new(|_| DisplayList::new())
                        .on_event(|_| None)
                        .ime_cursor_area(Rect::new(Point::new(3.0, 4.0), Size::new(1.0, 10.0))),
                )
                .width(crate::layouts::Length::Fixed(120.0))
                .height(crate::layouts::Length::Fixed(40.0))
            } else {
                Element::text_input(crate::widgets::text_input::TextInput::new("abc", |_| ()))
            };
            Element::column(vec![owner.with_key("owner")])
        }
    }

    /// Một sự kiện rồi một khung.
    fn framed<A: Ui<Msg = ()>>(app: &mut UiApp<A>, host: &mut FakeHost, event: PlatformEvent) {
        app.handle(event, host);
        app.handle(PlatformEvent::RedrawRequested, host);
    }

    /// Codex u8b-r6 #3: chạy lại trên engine mới với cùng ô (hay canvas) đang focus, cùng toạ độ: host mới nhận vùng IME
    /// của lượt mình dù hình chữ nhật trùng vùng host cũ đã nhận; hình con trỏ (cùng loại trạng thái "đã gửi cho host")
    /// cũng vậy.
    #[test]
    fn a_rerun_reports_the_same_ime_area_and_cursor_to_the_new_host() {
        use crate::engine::input::{Key, Modifiers, NamedKey};
        for canvas in [false, true] {
            let mut app = UiApp::new(ImeOwner { canvas }).with_draw(false);
            let mut old = FakeHost::new();
            let resized = || PlatformEvent::Resized {
                size: Size::new(200.0, 100.0),
                scale_factor: 1.0,
            };
            framed(&mut app, &mut old, resized());
            for state in [ButtonState::Pressed, ButtonState::Released] {
                let tab = PlatformEvent::key(
                    Key::Named(NamedKey::Tab),
                    state,
                    false,
                    Modifiers::default(),
                );
                framed(&mut app, &mut old, tab);
            }
            let owner = crate::id::WidgetId::from_keys(["owner"]);
            assert_eq!(app.runtime().focused(), Some(&owner), "canvas {canvas}");
            let rect = app.layout().get(&owner).expect("có trong layout").rect;
            let inside = Point::new(rect.origin.x + 5.0, rect.origin.y + 5.0);
            framed(
                &mut app,
                &mut old,
                PlatformEvent::PointerMoved { position: inside },
            );
            let area = old.ime_area().expect("host cũ nhận vùng IME");
            let cursor = old.cursor();
            assert_eq!(
                cursor,
                if canvas {
                    CursorIcon::Default
                } else {
                    CursorIcon::Text
                }
            );

            app.begin_rerun();
            let mut new = FakeHost::new();
            framed(&mut app, &mut new, resized());
            framed(
                &mut app,
                &mut new,
                PlatformEvent::PointerMoved { position: inside },
            );
            assert_eq!(
                new.ime_area(),
                Some(area),
                "canvas {canvas}: host mới nhận vùng IME"
            );
            assert_eq!(
                new.cursor(),
                cursor,
                "canvas {canvas}: host mới nhận hình con trỏ"
            );
        }
    }

    #[test]
    fn ui_error_display_and_source_are_set() {
        let err: UiError = LayoutError::InvalidViewport(Size::new(f32::NAN, 0.0)).into();
        assert!(err.to_string().contains("layout"));
        assert!(std::error::Error::source(&err).is_some());
    }
}
