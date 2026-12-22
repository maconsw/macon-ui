# Release notes

macon-ui is a developer preview (`0.0.1`, not published); its API changes without notice. This file lists what an application can see. The full note of each piece of work is in [`changes/`](changes).

## Unreleased

### Added

- **`SplitPane`** (`widgets::split`, experimental): columns or rows separated by splitters. Build it with `Element::split_pane(SplitPane::row(panes, on_resize))`, or `SplitPane::column` for rows; each `Pane` is `fixed` (dp) or `fill` (weight) and has a minimum size. The application keeps the sizes and gets the current size of every pane in one message: when the splitter is released, or on every change with `.live(true)`. Dragging does not call `view` unless `.live(true)` is set.
- A splitter is a Tab stop: the arrow keys move it by 16 dp, Home and End move it to the ends. `splitter_key` gives the key to focus it with `UiCx::focus`.
- `Theme::controls.splitter_size` (8 dp).
- The example `split`: `cargo run -p macon-ui --example split`.
- **Multi-cell rows** (`widgets::table::{TableCell, TableRow}`, experimental): a `VirtualList` row closure can return `VirtualRow::Cells`. Outside a table only the first cell of such a row is drawn.
- **`Table`** (`widgets::table::{Table, TableColumn, table_rows_id}`, experimental): a fixed header over a virtualised list of multi-cell rows, with columns resized by dragging the splitters of the header or with the arrow keys. Build it with `Element::table(Table::new(columns, rows, on_resize))`. The application keeps the column widths and gets all of them in one message on release; while dragging, header and rows move together and `view` does not run. `table_rows_id` gives the id to focus the rows. Not included yet: sorting, horizontal scrolling, right-aligned cells and widgets inside cells.
- The example `table`: `cargo run -p macon-ui --example table`.

### Changed

- `testing::audit_targets` accepts a splitter that is 8 dp thick, whatever `min` is; along its length it still requires `min`. This is an exception of this project, not a claim of WCAG 2.5.8 conformance.
- A canvas gets `CanvasEvent::Resized` after every new layout, not only after `view` ran again, and no longer gets it when its size in physical pixels and the scale factor are unchanged.
