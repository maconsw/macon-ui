# Release notes

macon-ui is a developer preview (`0.0.1`, not published); its API changes without notice. This file lists what an application can see. The full note of each piece of work is in [`changes/`](changes).

## Unreleased

### Added

- **`SplitPane`** (`widgets::split`, experimental): columns or rows separated by splitters. Build it with `Element::split_pane(SplitPane::row(panes, on_resize))`, or `SplitPane::column` for rows; each `Pane` is `fixed` (dp) or `fill` (weight) and has a minimum size. The application keeps the sizes and gets the current size of every pane in one message: when the splitter is released, or on every change with `.live(true)`. Dragging does not call `view` unless `.live(true)` is set.
- A splitter is a Tab stop: the arrow keys move it by 16 dp, Home and End move it to the ends. `splitter_key` gives the key to focus it with `UiCx::focus`.
- `Theme::controls.splitter_size` (8 dp).
- The example `split`: `cargo run -p macon-ui --example split`.

### Changed

- `testing::audit_targets` accepts a splitter that is 8 dp thick, whatever `min` is; along its length it still requires `min`. This is an exception of this project, not a claim of WCAG 2.5.8 conformance.
- A canvas gets `CanvasEvent::Resized` after every new layout, not only after `view` ran again, and no longer gets it when its size in physical pixels and the scale factor are unchanged.
- macon-engine is now at `fa40e3e`. What an application can see (from the engine's notes; none of it was checked on a real window here):
  - The window stays hidden until the first frame, so it no longer opens white. The first `RedrawRequested` comes before the first `FocusChanged`.
  - While the window is minimized or covered, redraw requests are held and become one `RedrawRequested` when it shows again. Use `Timer` or `Woken` for background work.
  - On Windows, timers keep running while the user drags or resizes the window. They still stop while a system menu opened by `WindowCommand::show_menu` is open.
  - Windows larger than 8192 pixels are drawn, up to the limit of the GPU and the resource budget.
  - Rectangles with an empty side draw nothing; they used to leave a faint line at fractional scales.
  - `engine::display_list::ClipShape` is no longer `Copy`: add `.clone()` where it was copied.
