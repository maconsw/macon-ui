# Release notes

macon-ui is a developer preview (`0.0.1`, not published); its API changes without notice. This file lists what an application can see. The full note of each piece of work is in [`changes/`](changes).

## Unreleased

### Added

- **`SplitPane`** (`widgets::split`, experimental): columns or rows separated by splitters. Build it with `Element::split_pane(SplitPane::row(panes, on_resize))`, or `SplitPane::column` for rows; each `Pane` is `fixed` (dp) or `fill` (weight) and has a minimum size. The application keeps the sizes and gets the current size of every pane in one message: when the splitter is released, or on every change with `.live(true)`. Dragging does not call `view` unless `.live(true)` is set.
- A splitter is a Tab stop: the arrow keys move it by 16 dp, Home and End move it to the ends. `splitter_key` gives the key to focus it with `UiCx::focus`.
- `Theme::controls.splitter_size` (8 dp).
- The example `split`: `cargo run -p macon-ui --example split`.
- `UiHost::set_ime_allowed`, with a default that does nothing. `UiApp` uses it to end an interrupted IME composition.
- **Multi-cell rows** (`widgets::table::{TableCell, TableRow}`, experimental): a `VirtualList` row closure can return `VirtualRow::Cells`. There is no `Table` widget yet, so only the first cell of such a row is drawn.

### Changed

- `testing::audit_targets` accepts a splitter that is 8 dp thick, whatever `min` is; along its length it still requires `min`. This is an exception of this project, not a claim of WCAG 2.5.8 conformance.
- A canvas gets `CanvasEvent::Resized` after every new layout, not only after `view` ran again, and no longer gets it when its size in physical pixels and the scale factor are unchanged.
- A text field that loses focus while an IME is composing commits the unfinished text to itself instead of cancelling it, and so does pressing inside the composing field. If application code ran since the last `view`, the text waits for the rebuild and is inserted into the new value. Only simulated events were tested, not a real IME.

### Fixed

- `TextArea` keeps the tabs of its value and shows them.
- `TextArea` no longer cuts a value from the application that is longer than `max_bytes`; the limit only stops typing, pasting and IME commits from making the text longer.
