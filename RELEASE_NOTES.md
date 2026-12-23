# Release notes

macon-ui is a developer preview (`0.0.1`, not published); its API changes without notice. This file lists what an application can see. The full note of each piece of work is in [`changes/`](changes).

## Unreleased

### Added

- **`SplitPane`** (`widgets::split`, experimental): columns or rows separated by splitters. Build it with `Element::split_pane(SplitPane::row(panes, on_resize))`, or `SplitPane::column` for rows; each `Pane` is `fixed` (dp) or `fill` (weight) and has a minimum size. The application keeps the sizes and gets the current size of every pane in one message: when the splitter is released, or on every change with `.live(true)`. Dragging does not call `view` unless `.live(true)` is set.
- A splitter is a Tab stop: the arrow keys move it by 16 dp, Home and End move it to the ends. `splitter_key` gives the key to focus it with `UiCx::focus`.
- `Theme::controls.splitter_size` (8 dp).
- The example `split`: `cargo run -p macon-ui --example split`.
- `UiHost::set_ime_allowed`, with a default that does nothing. `UiApp` uses it to end an interrupted IME composition.
- **Title bar drawn by the application** (experimental): open the window with `WindowConfig::with_frame(WindowFrame::Custom)` and call `UiCx::window_command(WindowCommand)` to drag, minimize, maximize or restore the window, or to open the system menu. The command runs after the current event, and the last call in one event wins. `PlatformEvent::MaximizedChanged(bool)` reaches `Ui::on_platform_event`. There is no ready-made title bar widget yet. Not checked on a real window.
  - `UiCx::exit` does not send `CloseRequested`. A close button that calls it directly skips the application's "unsaved changes" question: let the button and `CloseRequested` call the same function.
  - On Windows and Linux the engine keeps a 4 dp strip along the window edges for resizing. Leave a margin of at least 4 dp beside a `ScrollView` at the right edge, or its scroll bar is partly covered.
  - A `Modal` that covers the window also covers the title bar.
- `UiHost::window_command`, with a default that does nothing: existing hosts still compile.
- The example `custom_header`: `cargo run -p macon-ui --example custom_header`.
- **Multi-cell rows** (`widgets::table::{TableCell, TableRow}`, experimental): a `VirtualList` row closure can return `VirtualRow::Cells`. There is no `Table` widget yet, so only the first cell of such a row is drawn.
- **Multi-cell rows** (`widgets::table::{TableCell, TableRow}`, experimental): a `VirtualList` row closure can return `VirtualRow::Cells`. Outside a table only the first cell of such a row is drawn.
- **`Table`** (`widgets::table::{Table, TableColumn, table_rows_id}`, experimental): a fixed header over a virtualised list of multi-cell rows, with columns resized by dragging the splitters of the header or with the arrow keys. Build it with `Element::table(Table::new(columns, rows, on_resize))`. The application keeps the column widths and gets all of them in one message on release; while dragging, header and rows move together and `view` does not run. `table_rows_id` gives the id to focus the rows. Not included yet: horizontal scrolling and widgets inside cells.
  - `TableColumn::align_end()` aligns the title and the cells of a column to the right.
  - `TableColumn::sort(order)` with `Table::on_sort` makes a title a button that sends the column index; `order` is the current `SortOrder` of that column, shown as ▴ or ▾, or `None`. The table does not sort: the application sorts its data. Not checked on a real window.
- The example `table`: `cargo run -p macon-ui --example table`.
- **`Image`** (`widgets::image::{Image, ImageSource, ImageFit}`, experimental): draws a texture in the element tree. Build it with `Element::image(Image::new(ImageSource::new(texture, width, height)))`; `fit` is `Contain` (default), `Cover`, `Fill` or `None`, and `region`, `density`, `sampling` and `opacity` are optional. A `Hug` axis follows the aspect ratio. `ImageSource::placeholder(width, height)` keeps the space while the image loads. A placeholder, a destroyed texture and a failed texture show only the element's `surface`.
- Textures from the UI: `UiCx::{create_texture, update_texture, destroy_texture, max_texture_dimension}`. The application owns the texture; the UI never destroys it. The GPU result arrives in `Ui::on_platform_event` as `PlatformEvent::TextureStatus`. After `update_texture`, after `destroy_texture`, and on a `Failed` status, call `request_redraw` to see the change: none of them asks for a frame. After `destroy_texture`, a window needs at least two more frames before the memory is released.
- `UiHost` has the same four texture methods with defaults that return `Error::Device` (or `None`): existing hosts still compile.
- The example `image`: `cargo run -p macon-ui --example image`. Not checked on a real window.
- **`Dock`** (`widgets::dock`, experimental): nested splits whose cells are groups of tabs. Build it with `Element::dock(Dock::new(&tree, tab, content, on_action))`. The application keeps a `DockTree` and passes each `DockAction` it receives to `DockTree::apply`, or ignores it to refuse. Splitting a group or moving a panel keeps the widget state of every panel that stays visible. `DockTree::to_spec` and `from_spec` convert the layout to and from plain data for saving.
  - Tabs cannot be dragged yet: move a panel by applying `DockAction::Move`.
  - A splitter sends one `DockAction::Resize` when it is released, and one for every key press. `dock_tabs_key` and `dock_panel_key` give the keys for `UiCx::focus`.
- The example `dock`: `cargo run -p macon-ui --example dock`.
- **`Checkbox`** (`widgets::checkbox::{Checkbox, CheckState}`, experimental): a box with a one-line label that is unchecked, checked or mixed. Build it with `Element::checkbox(Checkbox::new(label, state, on_toggle))`; `state` is a `CheckState` or a `bool`. A click or Space sends `on_toggle`, Enter does nothing, and the application keeps the state; from `Mixed`, the suggested next state is `Checked`. The whole element is the click target, so a stretched checkbox also toggles on the empty space after its label.
- The example `checkbox`: `cargo run -p macon-ui --example checkbox`. Not checked on a real window.

### Changed

- The splitters of `SplitPane`, `Table` headers and `Dock` show the column or row resize cursor instead of the hand cursor, on hover and while dragged. Tested with a fake host only, not in a real window.
- **Tab reaches widgets that are scrolled out of view.** Tab, Shift+Tab, `UiCx::focus` and a modal's `initial_focus` now accept a widget that a `ScrollView` clips out entirely and scroll it into view; before, they skipped or refused it. A focused widget that is scrolled out keeps the focus, its keys (Enter still presses a button) and its IME composition. `Element::focusable(true)` on a `ScrollView` is now only needed when nothing inside it can take the focus. A widget with no area, or one that scrolling cannot show, still cannot take the focus. Tested with simulated events only, not in a real window.
- `UiCx::focus`, `focus_next` and `focus_prev` also scroll back a widget that already has the focus but is scrolled out of view. When a `ScrollView` reaches past the window, widgets are scrolled into the part inside the window, so Tab reaches them, also when `ScrollView`s are nested; the end of its content can still stay outside. Tested with simulated events only.
- Typing, composing or moving the caret in a `TextInput` or `TextArea` inside a `ScrollView` keeps the caret line in view. If the caret line is cut off, the whole field scrolls into view, or only the caret line when the field is taller than the viewport. This also works when the key arrives right after a wheel event. A `UiCx::scroll_into_view` request that is still pending wins over typing. Tested with simulated events only.
- `testing::audit_targets` accepts a splitter that is 8 dp thick, whatever `min` is; along its length it still requires `min`. This is an exception of this project, not a claim of WCAG 2.5.8 conformance.
- A canvas gets `CanvasEvent::Resized` after every new layout, not only after `view` ran again, and no longer gets it when its size in physical pixels and the scale factor are unchanged.
- A text field that loses focus while an IME is composing commits the unfinished text to itself instead of cancelling it, and so does pressing inside the composing field. If application code ran since the last `view`, the text waits for the rebuild and is inserted into the new value. Only simulated events were tested, not a real IME.
- macon-engine is now at `fe26f9d`. What an application can see (from the engine's notes; none of it was checked on a real window here):
  - **Breaking:** `engine::display_list::Span` and the engine's text style `TextStyle` are `#[non_exhaustive]`: replace struct literals with `new(..)` and the `with_*` methods, and add `..` to patterns. Both get `weight` and `style` for bold and italic text (experimental; a font family without the face is drawn regular).
  - **Breaking:** `engine::text::{GlyphReport, TextStats}` are `#[non_exhaustive]`.
  - New experimental `ClipShape::rounded_rect` for rounded clips in a canvas. `testing::audit_text_contrast` follows the rounded shape of such a clip: what lies in a cut corner is not measured as visible. It does not model the anti-aliased edge.
  - On a `PostMultiplied` window surface, a frame over the resource budget is refused earlier and retried when memory comes back.
  - A window that loses its GPU device now creates it again instead of staying blank until the application restarts. `Ui::on_platform_event` gets two new events. On `PlatformEvent::GpuRestored` every earlier `TextureHandle` is `Error::InvalidHandle`: **create your textures again there** (the engine asks for the next frame itself). `PlatformEvent::GpuUnavailable(error)` means the engine stopped retrying on its own: the window still gets events but draws nothing, so save and tell the user. There is no `RedrawRequested` while there is no GPU. This is always on; headless and `OffscreenRenderer` do not recover. The engine tested it with a simulated loss only.
  - The example `image` loads its picture again after `GpuRestored`.
  - The environment variable `WGPU_BACKEND` (`dx12`, `vulkan`, ...) now selects the graphics backend. A value the machine cannot satisfy is an error when the renderer is created, not a fallback, including a variable that was already set for another program.
  - `FrameStats` damage numbers now include pictures whose texture content changed, failed or was destroyed (new field `resource_damage_rects`).
  - The window stays hidden until the first frame, so it no longer opens white. The first `RedrawRequested` comes before the first `FocusChanged`.
  - While the window is minimized or covered, redraw requests are held and become one `RedrawRequested` when it shows again. Use `Timer` or `Woken` for background work.
  - On Windows, timers keep running while the user drags or resizes the window, and also while a system menu opened by `WindowCommand::show_menu` is open. The menu opens right after the current event has been handled, and a new request for it while it is open is dropped. From the engine's known limits (read from its code, not tried on a real window): `exit` called from a timer while that menu is open only takes effect when the user closes it, and a menu requested while the Alt+Space menu is open or the window is being dragged appears later.
  - Pixel sizes of clips, pictures, viewports and offscreen targets no longer get an extra pixel from `f32` rounding (25 dp at scale 1.2 is now 30 px, not 31).
  - A viewport that lies entirely outside its clip or the target no longer takes a texture or part of the GPU budget.
  - A frame that only waits for the GPU to return the bytes of destroyed textures is retried less and less often (up to every 128 ms), and `PlatformEvent::Frame` reports it once instead of at every retry.
  - Experimental: `engine::resource::ResourceStats` also counts the application's textures (`textures`, `texture_bytes`, `pending_release_bytes`).
  - Windows larger than 8192 pixels are drawn, up to the limit of the GPU and the resource budget.
  - Rectangles with an empty side draw nothing; they used to leave a faint line at fractional scales.
  - `engine::display_list::ClipShape` is no longer `Copy`: add `.clone()` where it was copied.
  - Losing the GPU device is now `engine::Error::DeviceLost` everywhere, including `PlatformEvent::Frame(GpuError(..))`. Code that matched `Error::Device` or its text to detect a lost device still compiles but no longer matches.
  - Except on macOS, Alt with a letter (with or without Shift) no longer inserts text: a `TextInput` or `TextArea` does not get the letter, and no `PlatformEvent::TextInput` follows the key. Ctrl+Alt and AltGr still type.
  - A key still held from another window when this one gains focus is not delivered as a press, text or repeat until it is pressed again (Windows and X11, with the limits listed in the engine's release notes).

### Fixed

- `TextArea` keeps the tabs of its value and shows them.
- `TextArea` no longer cuts a value from the application that is longer than `max_bytes`; the limit only stops typing, pasting and IME commits from making the text longer.
