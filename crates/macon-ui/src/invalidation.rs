//! The Invalidation contract of the retained UI (experimental; ADR 0017 QĐ-1, QĐ-2, the rules part of QĐ-3, and QĐ-6).
//!
//! This module is a **contract and pure functions**: the [`Invalidation`] type, the functions that classify a node's
//! changes into bits, and the clauses that every later WP must keep.
//!
//! **Where bits are produced (U-R2).** Each frame (`RedrawRequested`) of `UiApp` opens a new **bit frame**: all bits
//! of the previous frame are discarded. A node's bits in a frame are the union of:
//! - on rebuild, the `reconcile` apply step compares the old and new elements of each node that **keeps its
//!   lifetime** using the shallow classification function (a new or reset node receives `STRUCTURE | LAYOUT | PAINT`;
//!   a removed node is recorded under the `NodeId` of the lifetime that just ended);
//! - just before painting, compared against the "painted" baseline (committed only **after** the frame's paint
//!   succeeds **and** the frame's layout is current): `WidgetState` (`classify_state`); the environment for **every**
//!   node: the theme of the built tree, viewport, `scale_factor` and the text generation of the **applied layout**
//!   (`classify_env`), and the scale or text generation that only the painter reads (the rebuild was rejected so
//!   layout keeps the old input: `PAINT`, not `LAYOUT`); a change of window focus for the focused node (focus ring)
//!   **and every canvas** (the painter receives `window_focused`), both `PAINT`; the frame that this paint uses for a
//!   single-line input (`TextInput`: horizontal scroll offset, caret blink phase) and for a multiline input
//!   (`TextArea`: horizontal **and vertical** scroll offset, blink phase), differing from the painted frame or present
//!   on only one side: `PAINT` for that input. Without a baseline every node receives `STRUCTURE | LAYOUT | PAINT`:
//!   the first frame, after a failed paint, and after a frame painted on a **stale layout** (the frame rebuild failed:
//!   viewport or `view` rejected, `relayout` error). A frame painted on a stale layout commits no baseline, so every
//!   frame after it, up to the first frame that both applies layout and paints successfully, receives full bits
//!   (`UiApp::redraw`, flag `layout_stale`).
//!
//! Bits are stored in the arena node (`NodeId`) and counted in `UiFrameStats::bit_counts`. **No phase yet uses the
//! bits to skip work** (external behavior is unchanged): each `RedrawRequested` still paints the whole tree; layout of
//! the whole tree runs when `view` is rebuilt or when a relayout is requested (scrolling), as before. Only U-R3 has
//! dirty flags and propagation.
//!
//! # The bits ([`Invalidation`])
//!
//! A 4-bit bitset: the set of work that must be **recomputed** for a node. Bits combine with one another; a bit does
//! **not** imply another bit by itself; the consequences between nodes and between phases are decided by the
//! propagation rules (section below).
//!
//! | Bit | Meaning | Produced by |
//! |---|---|---|
//! | [`PAINT`](Invalidation::PAINT) | re-emit the paint commands of the node **itself** | paint properties, hover/press state, geometry changed after layout |
//! | [`COMPOSITE`](Invalidation::COMPOSITE) | only the layer's transform or opacity | **no source yet**; reserved for E-C4 |
//! | [`LAYOUT`](Invalidation::LAYOUT) | measure and place the node again | layout properties, text content, text style |
//! | [`STRUCTURE`](Invalidation::STRUCTURE) | child list changed (added, removed, reordered) or kind changed | reconcile |
//!
//! # Property → bit classification (QĐ-2)
//!
//! The classification functions compare **shallowly** (only the node's own properties, no recursion into children)
//! and use **exhaustive** `match` / destructuring, with no `_` arm or `..`. Within the crate `#[non_exhaustive]` has no
//! effect, so adding an `ElementKind` variant or a field to `StyleProps`, `LayoutProps`, `InteractionProps`,
//! `WidgetState` without
//! classifying it **does not compile**. That is how the contract is enforced without relying on review.
//!
//! | Change (same `WidgetId`) | Bits on the node |
//! |---|---|
//! | different `tag` | `STRUCTURE` (the node and its whole subtree are reset, rule 5 at [`runtime`](crate::runtime)) |
//! | different `key` | not classified: it is a different id (one node removed, one node added) |
//! | children added, removed, or reordered | `STRUCTURE` on the **parent** |
//! | any field of [`LayoutProps`], or `padding` explicitly set or not | `LAYOUT` |
//! | `Label.text`, `Button.label` | `LAYOUT \| PAINT` |
//! | `Button.on_press`: `Some` ↔ `None` | `PAINT` |
//! | `Button.on_press`: different `Msg` value | no bit (only the input index is rebuilt each time the tree is replaced) |
//! | `Modal.placement` | `LAYOUT` |
//! | `Modal.scrim` | `PAINT` |
//! | `Modal.on_dismiss` (`Some` ↔ `None` or a different `Msg` value), `Modal.initial_focus` | no bit (see the note below) |
//! | `Popup.anchor`, `Popup.match_width` | `LAYOUT` |
//! | `Popup.on_dismiss`, `Popup.initial_focus` | no bit (like `Modal`) |
//! | `Canvas.paint_key`; `Canvas.focusable` (effective value: default from `on_event` already applied) | `PAINT` |
//! | `Canvas.painter`, `Canvas.on_event` (different closure), `Canvas.cursor`, `Canvas.key_capture`, `Canvas.ime_cursor_area` | no bit (the painter reruns by K1–K8, not by closure; the other four fields are only used in dispatch) |
//! | `StyleProps.text`, `font_weight`, `font_style`, `wrap` | `LAYOUT \| PAINT` |
//! | `StyleProps.color`, `border`, `radius`, `elevation`, `tone`, `disabled`, `surface` | `PAINT` |
//! | `InteractionProps.focusable`, `key_capture`, `cursor` | no bit (see the note below) |
//! | `InteractionProps.focus_ring_hidden` | `PAINT` |
//! | `WidgetState.hovered`, `pressed` | `PAINT` |
//! | `WidgetState.focused` | `PAINT` (node; focus ring segment per rule 4) |
//! | `WidgetState.focus_visible` | `PAINT` (whether that focus ring is drawn) |
//! | `WidgetState.hover_part` | `PAINT` (hover layer and close button of the tab under the pointer; layout does not read it) |
//! | `TabBar`: tab count, keys or tab order changed; `min_width`, `max_width` | `LAYOUT \| PAINT` (geometry of the tabs inside the node changes; not `STRUCTURE`: tabs have no `WidgetId` of their own) |
//! | `TabBar.selected`; `Tab.label`, `Tab.status` (including the badge), `Tab.on_close`: `Some` ↔ `None` | `PAINT` (tab width does not depend on label or badge) |
//! | `Tab.on_select`, `Tab.on_close`: different `Msg` value | no bit (like `Button.on_press`) |
//! | `TextInput.value`, `TextInput.max_len` when the **displayed** text (`display_value`: control characters removed, truncated by `max_len`) changes; `TextInput.placeholder` | `PAINT` (input width does not follow the text: layout does not read them) |
//! | `TextInput.value`, `max_len` while the displayed text is unchanged (`max_len` 2 → `None` with `value = "ab"`) | no bit (both paint paths only read the displayed text) |
//! | `TextInput.masked` | like `value`: `PAINT` when the displayed text changes (two passwords with the same grapheme count: no bit) |
//! | `TextInput.on_change` (different closure), `on_submit`, `on_cancel` (`Some` ↔ `None` or a different value) | no bit (only dispatch reads them) |
//! | `WidgetState.edit`, `WidgetState.text_scroll_x` | `PAINT` (text, caret, selection, preedit, horizontal scroll inside the input; layout does not read them) |
//! | `TextArea.value` when the **displayed** text (`display_value`: multiline rules) changes; `placeholder`, `wrap` | `PAINT` |
//! | `TextArea.value`, `min_rows`, `max_rows` when the input's row count (`rows_for` of the displayed text: paragraph count clamped to `[min, max]`) changes | `LAYOUT` (plus `PAINT` if the displayed text also changes) |
//! | `TextArea.on_change` (different closure), `on_submit`, `max_bytes` (only blocks user actions, does not truncate `value`) | no bit (only dispatch reads them) |
//! | `WidgetState.text_scroll_y`, `WidgetState.area_caret` | `PAINT` (vertical scroll, desired column, soft-break side, the `TextArea`'s scrolling of the caret into view; layout does not read them) |
//! | `ListEntry`: `Header.title`, `Header.collapsed`; `Item.primary`, `secondary`, `leading`, `trailing`, `selected`, `grouped`; switching between header and item | `PAINT` (rows have the fixed height `controls.list_row_height` and layout does not read the text, so never `LAYOUT`) |
//! | `Element::tooltip` | no bit in `classify`: it is painted only while shown, and `UiApp::seal_invalidation` marks `PAINT` on the element when the painted tooltip box changes |
//! | a `Select`'s button: the `Element`'s "↓ activates" flag | no bit (only dispatch reads it) |
//! | `Element::on_end_change` | no bit (only read after a frame, to report the end of a scroll region) |
//! | `Element::on_context_menu` (and that of `ListItem`, `TableRow`) | no bit (only dispatch reads it) |
//! | `ListEntry`: `Item.on_select`, `Item.on_activate`, `Header.on_toggle` (different `Msg` value, including `Some` ↔ `None`) | no bit (only used when routing input; does not change appearance or hit area) |
//! | `ListEntry`: `Cells.cells`, `Cells.selected` (U-TABLE); switching between `Cells` and another row kind | `PAINT` |
//! | `ListEntry`: columns of the widgets in cells (`Cells.slots`) | `PAINT` (rows have fixed height; a row's children are keyed by column, so a new child carries the new node's bits itself) |
//! | `ListEntry`: `Cells.widgets` (empty once the row is in the tree: widgets are the row's children), `Cells.on_select`, `Cells.on_activate` | no bit |
//! | `ListEntry`: `Menu.label`; switching between `Menu`, `Separator` and another row kind (U-POPUP) | `LAYOUT \| PAINT` (menu items have a natural width, separators their own height) |
//! | `ListEntry`: switching between `Content` and another row kind | `LAYOUT \| PAINT` (its height follows its child, which classifies itself) |
//! | `ListEntry`: `Menu.selected` | `PAINT` |
//! | `ListEntry`: `Menu.on_select`, `Menu.enabled` (goes through the row's `StyleProps.disabled`) | no bit |
//! | `list`: row count, keys or row order changed (group collapsed/expanded, item added/removed) | `STRUCTURE` on the `list` node (rows are nodes with a keyed `WidgetId`, H6) |
//! | `VirtualList.total`, `VirtualList.row_height` | `LAYOUT \| PAINT` (the list's size and the position of every row) |
//! | `VirtualList.key_of`, `row`, `index_of` (different closure), `overscan`, `first_selected` | no bit (row content goes through the built rows, which are children of the list and classify themselves; the selected index goes through `WidgetState.active_item`) |
//! | `virtual_list`: the range of rows that have nodes changes (scroll, data change) | `STRUCTURE` on the `virtual_list` node, `STRUCTURE \| LAYOUT \| PAINT` on new rows (like any child added or removed) |
//! | `WidgetState.active_item` | `PAINT` (the active row's focus ring; geometry unchanged, so no `LAYOUT`) |
//! | `SplitPane`: axis, pane size or `min` | `LAYOUT` (the node itself paints nothing different; panes and dividers that move receive `PAINT` by rule 3) |
//! | `SplitPane`: `on_resize` (different closure), `live` | no bit (only dispatch reads them) |
//! | `split_pane`: pane added or removed | `STRUCTURE` on the `split_pane` node (child list changes), along with `LAYOUT` |
//! | `Dock`: tree (splits, ratios) or a group's minimum size | `LAYOUT` (like `SplitPane`) |
//! | `Dock`: `on_action` (different closure) | no bit (only dispatch reads it) |
//! | `dock`: group or split added or removed, selected panel changed | `STRUCTURE` on the `dock` node (child list changes) |
//! | `Splitter`: axis | `PAINT` (direction of the line in the middle of the divider) |
//! | `Table` | no bit (it holds no data); adding or removing a column is `STRUCTURE` on the header's `split_pane` |
//! | `Checkbox.label` | `LAYOUT \| PAINT` |
//! | `Checkbox.state` | `PAINT` |
//! | `Checkbox.on_toggle`: different `Msg` value | no bit (only dispatch reads it) |
//! | `Switch.label` | `LAYOUT \| PAINT` |
//! | `Switch.on` | `PAINT` |
//! | `Switch.on_toggle`: different `Msg` value | no bit (only dispatch reads it) |
//! | `ProgressBar.value` (already clamped, never `NaN`) | `PAINT` |
//! | `RadioGroup.selected` | `PAINT` (focus ring); the old and new items also `PAINT` |
//! | `RadioGroup`: item added or removed | `STRUCTURE` (child list changes) |
//! | `RadioGroup.on_select`: different closure | no bit (only dispatch reads it) |
//! | `Radio.label` | `LAYOUT \| PAINT` |
//! | `Radio.selected` | `PAINT` |
//! | `Slider`: value (already clamped, never `NaN`), `min`, `max` | `PAINT` |
//! | `Slider.step`, `Slider.on_change`: different closure | no bit (only dispatch reads them) |
//! | `RichText`: text, where runs start and end, weight, italic, code | `LAYOUT \| PAINT` |
//! | `RichText`: colors of the runs, `selectable` | `PAINT` |
//! | `WidgetState.rich_text` (the selection) | `PAINT` |
//! | `Image.source`: pixel size, `region`, `density` | `LAYOUT \| PAINT` |
//! | `Image`: texture handle, `fit`, `sampling`, `opacity` | `PAINT` |
//! | Texture content changes while the handle stays the same | no bit (the app requests a frame itself after `update_texture`) |
//! | `WidgetState.drop_preview` | `PAINT` (preview of a tab drag, painted on the `dock` node after all its descendants) |
//! | `WidgetState.split_sizes` | `LAYOUT` (temporary pane sizes while dragging). On a `dock` divider (temporary ratio): also `LAYOUT` on the `dock` node (rule 1) |
//! | `WidgetState.scroll_offset` | `LAYOUT \| PAINT` (moves children **and** is paint input of the node itself: the tab strip of `TabBar` scrolls horizontally by it, without changing the node's `rect`, so rule 3 does not catch it) |
//! | `WidgetState.end` | no bit (layout reads it only to choose the offset, and that offset is written to `scroll_offset` in the same frame) |
//! | theme | `LAYOUT \| PAINT` on the whole tree |
//! | viewport | `LAYOUT` on the whole tree |
//! | `scale_factor` | `LAYOUT \| PAINT` on the whole tree (see the note below) |
//! | text generation (font, generic) | `LAYOUT \| PAINT` on the whole tree |
//!
//! Notes:
//! - `StyleProps.surface` only gives the `PAINT` bit on **the node itself**. Descendants' text color depends on the
//!   ancestor's background (a declared paint dependency, rule 4 below), so marking descendants is the job of
//!   propagation (U-R3), not of the shallow classification function.
//! - `STRUCTURE` from adding/removing/reordering children is a bit **on the parent**; that it entails `LAYOUT` on the
//!   parent and that new children carry `LAYOUT | PAINT` belongs to rule 5 below.
//! - `scale_factor` is `LAYOUT | PAINT`: changing the scale changes both pixel geometry and paint commands (pixel
//!   snapping happens in the paint phase, and the canvas activation table K4 requires the painter to rerun), and bits
//!   do not imply bits by themselves. Principle: produced bits ⊇ minimal bits; extra bits only cost performance,
//!   missing bits are a correctness bug. The original table of ADR 0017 (QĐ-2) says `LAYOUT`; that line will be
//!   changed to `LAYOUT | PAINT` in a separate engine PR.
//! - `InteractionProps` (U6) gives no bit, except `focus_ring_hidden`, which `paint` reads to skip the focus ring:
//!   `layout` and `paint` read none of the other fields. `key_capture` is only used
//!   when routing keys; the `cursor` shape goes straight to `UiHost::set_cursor` when the cursor is synced, not
//!   through the display list. All their visible effects go through state: a change of `focusable` causes focus to be
//!   dropped or moved when the frame is committed (`WidgetState.focused`), whether `cursor` is present makes the node
//!   become/stop being a hover target (`WidgetState.hovered`); those two fields give `PAINT` through `classify_state`.
//!   This matches the row `InteractionProps.*` → `NONE` of ADR 0017 QĐ-2. If painting later reads one of its
//!   fields (for example painting differently when focusable), this branch must change.
//! - `WidgetState.focused` (U6) gives `PAINT`, not `LAYOUT`: layout does not read focus; painting reads it to emit the
//!   focus ring (painted last, outside tree order). The focus ring is the node's own segment (H4), so `PAINT` on the
//!   old node and the new node together with rule 4 is enough. **Window** focus (`window_focused`) also changes the
//!   focus ring but is not part of `WidgetState`; it is a paint dependency of the focused node and of every canvas
//!   (U-R2: `UiRuntime::seal_frame_bits` marks both when it changes, see the Canvas note below; U-R3 keeps this
//!   dependency when it moves to setters).
//! - `Modal` (U-OVERLAY): `placement` changes where the content is placed, so `LAYOUT`; `scrim` changes the dimmed
//!   background's paint command, so `PAINT`. `on_dismiss` is only used on a scrim click or Esc (the input index is
//!   rebuilt every frame) and `initial_focus` is only read when the modal opens, so both give no bit. The visible
//!   effects of opening/closing a modal (focus moved in, returned; hover blocked) go through `WidgetState.focused` and
//!   `WidgetState.hovered`, already `PAINT`. The focus restore stack lives in `UiRuntime`, not `WidgetState`, so it has
//!   no row of its own. New declared paint dependency (rule 4): the scrim covers the whole area of the `modal`, so when
//!   that area changes the `modal` node itself receives `PAINT` by rule 3; the content frame is painted by the `modal`
//!   node from the first child's `rect`, so a change of the first child's `rect` also requires the `modal` node to
//!   repaint (U-R3 must record this dependency).
//! - `Popup` (U-POPUP): like `Modal`, including the dependency of frame painting on the first child's `rect`. New
//!   **layout** dependency: content placement reads the scrolled `rect` of the anchor, a node in another branch. Layout
//!   reruns the whole tree so no marking is needed yet; partial layout must record this dependency.
//! - Canvas (U-CANVAS) already has rows in the table above. A canvas's `focused`, `hovered` and `pressed` are row K7 of
//!   the activation table; `window_focused` is a painter input so it must also rerun the painter. In U-R2 all four give
//!   `PAINT` on the canvas when bits are committed (`UiRuntime::seal_frame_bits`: the first three through
//!   `classify_state`, `window_focused` marks **every** canvas); when U-R3 installs state setters, all four must still
//!   mark `PAINT` for the canvas. Opening/closing a modal changes `focused`/`hovered` of a background canvas (focus
//!   dropped on open, returned on close) through those same setters, so no separate row is needed for the canvas ×
//!   modal pair.
//! - Bounded scrolling and scrollbars (U7) add no field to `Element`, `StyleProps`, `LayoutProps`,
//!   `InteractionProps` or `WidgetState` (they only use `scroll_offset`, `pressed` and `StyleProps::disabled`), so they
//!   add no row to the table. The limit `[0, max_offset]` is a result of layout (`LayoutNode::scroll`), not a
//!   property: `layout` clamps the offset, `UiApp` writes the clamped value back to the runtime, and it is enforced
//!   with the single `setter` `UiRuntime::set_scroll_offset` (H5). The scrollbar is a paint layer outside tree order
//!   (H4), painted **after** all descendants of the `ScrollView`; its paint inputs are `LayoutNode::scroll` (offset,
//!   bar), the `rect`, `clip` and `content_size` of the `ScrollView` and `WidgetState::pressed`/`StyleProps::disabled`.
//!   Rule 3 (layout ⇒ paint) therefore also considers `content_size` and `scroll` of `LayoutNode` (stated in rule 3
//!   below): content growing or shrinking changes the thumb without changing the `rect` of the `ScrollView`. A changed
//!   offset moves all descendants (`LAYOUT | PAINT` on the scroll node, `PAINT` on descendants by rule 3). A canvas in
//!   a `ScrollView` that moves with the offset receives `PAINT` by rule 3, and its painter reruns because the absolute
//!   `rect` changes (row K3 of the canvas activation table).
//!
//! Floating-point numbers are compared with `f32`'s `PartialEq`: `NaN` does not equal itself, so it always yields a
//! bit (extra bit, never a missing one).
//!
//! # Propagation rules (QĐ-3; contract for U-R3, U-L1..L3)
//!
//! 1. **Up (early cut-off):** a node with `LAYOUT` is measured again. If the natural size and the final size under the
//!    **same** constraints are unchanged, the parent is **not** marked; otherwise the parent receives `LAYOUT`. A
//!    `Fixed` parent absorbs it.
//!    **Declared layout dependency** (not cut off early): the `split_sizes` of a divider in a `dock` ⇒ `LAYOUT` on the
//!    `dock` node (the divider's natural size is unchanged but the panes' positions change, and `dock` computes those);
//!    `UiRuntime::seal_frame_bits` sets the bit.
//! 2. **Down (by constraints):** when the parent is laid out again it gives new constraints to its children; a child
//!    with the same constraints and properties keeps its result. If only the position moves, the whole subtree has its
//!    coordinates shifted (not remeasured) and receives `PAINT`.
//! 3. **Layout ⇒ Paint:** after layout, a node whose `rect`, `content`, `wrap_width`, `clip`, `content_size`, `scroll`
//!    or `columns` differ from the previous frame receives `PAINT`. `wrap_width` is the **unsnapped** wrapping width of
//!    a `wrap` label: it can change (a divider dragged less than one pixel) while every snapped box stays the same.
//!    `columns` are the column edges of a row in a table (U-TABLE): dragging a header divider changes them while the
//!    row's `rect` stays the same. `content_size` and `scroll` catch scrollbar changes when `rect` stays the same:
//!    content growing or shrinking, a change of the applied offset or of the thumb (`ScrollInfo::thumb`) means the
//!    `ScrollView` must repaint even though its box is unchanged.
//! 4. **Declared paint dependencies** (closed list; adding a dependency requires changing the ADR or this module): an
//!    ancestor's `surface` → text color of descendants down to a node with its own `surface`; focus → old node, new
//!    node and the focus ring segment; an ancestor's `clip` → descendants; text generation, theme, scale → whole tree;
//!    the `rect` of the first child of a `modal` → the `modal` node itself (it paints the content frame, U-OVERLAY);
//!    the `rect` of the row that a `list`'s `WidgetState::active_item` points to → the `list` node itself (the list's
//!    focus ring is the `list` node's own segment painted **inside** the active row, U-LIST; when the active row
//!    changes, or that row moves because of scrolling or because rows above were added/removed, that segment must be
//!    repainted). With `virtual_list`, that row may have no node: its box is computed from the index
//!    (`UiRuntime::virtual_state`) and the list's `content`.
//! 5. **`STRUCTURE`** on a parent ⇒ `LAYOUT` on the parent. A removed node leaves a damaged region equal to its old
//!    rect. A reset node (kind changed) counts as removed and then added, and the new node carries `LAYOUT | PAINT`.
//! 6. **`COMPOSITE`** does not propagate to layout or paint.
//! 7. **Invariant:** after propagation, the incremental result **equals** the result of computing everything
//!    (`LayoutTree ==`, `DisplayList ==`). A missing dependency is a correctness bug, not a performance bug.
//!
//! # Clauses H1–H8 (QĐ-6; constraints on U6, U7, U-CANVAS, U-LIST, U-TABS, U-OVERLAY, U8b)
//!
//! - **H1.** This module has `Invalidation` and classification functions with exhaustive `match`/destructuring. A WP
//!   that adds a variant or a new field updates the classification functions and adds a test row in the same PR.
//! - **H2.** Canvas must **not** promise "the painter is called every frame". The painter reruns **exactly and only**
//!   by the activation table K1–K8 of ADR 0017 QĐ-6.1; the **only** way for an app to force a rerun is to change
//!   `paint_key`. The rustdoc of `Canvas` (U-CANVAS) must state clearly from the first version: an app that reads the
//!   time in a painter will be wrong.
//! - **H3.** Paint **decomposes by node**: a node's paint commands depend only on its properties, its `LayoutNode`,
//!   its `WidgetState`, the paint inputs and the dependencies declared in rule 4. It does not read sibling state.
//! - **H4.** Paint layers outside tree order (focus ring, scrollbar, scrim, popup) are emitted as **separate segments
//!   with a role**, so their damaged regions do not drag in the whole tree.
//! - **H5.** Widget state may only be changed through a `pub(crate)` setter returning a `bool` "changed", and the
//!   setter marks the bits (the pattern exists since U6: `set_focus`, `set_hover`). A new `WidgetState` field must have
//!   a row in the table and a branch in `classify_state`; the public `state_mut` changing state without the runtime
//!   knowing is a hole that needs closing (U-R3).
//! - **H6.** List items, tabs and terminal rows have a `key`. Unkeyed children are identified by position (rule 3 at
//!   [`runtime`](crate::runtime)): inserting at the front shifts the ids and caches of the later siblings. The result
//!   is still correct, only the cache shifts.
//! - **H7.** New methods of `UiHost` (a public trait) **must have a default implementation**; adding a required method
//!   breaks the API.
//! - **H8.** `view` and painters are pure functions: no I/O, no clock reads, no reading shared state beyond the values
//!   captured when `view` is built. That is what allows incremental results to be compared with the full path.
//!
//! # Cost
//!
//! Classifying a pair of nodes does not allocate (only comparisons, no `Vec`/`String`/`Box`), **except `TextInput`**
//! (below): O(number of children) to compare child keys plus O(text length) when the label has text; every other
//! property is O(1) per field.
//! **`TextInput` exception:** the text compared is each side's **displayed** text (`TextInput::display_value`, the
//! single rule `text_edit::normalized`), O(length of `value`) per side (scan for control characters, count graphemes
//! when there is a `max_len`). It borrows `value` when there is nothing to remove (truncating by `max_len` also just
//! borrows a slice), and **allocates one `String`** for whichever side has control characters (`"a\nb"`), because the
//! text with them removed has to be compared. It is not pre-normalized when `TextInput` is built: the public `value()`
//! returns exactly the string the app passed in, and normalizing in `view` would cost on every rebuild instead of only
//! when comparing.
//! **`TabBar` exception:** one node holds the whole tab list (tabs are not nodes), so a `TabBar` pair costs O(T + Bₜ),
//! where T is the pair's tab count (the `min` of both sides, plus one length comparison) and Bₜ is the total number of
//! bytes compared for the paired tabs: key, label, the badge's short text and `label` (`==` stops at the first
//! differing byte, so Bₜ is an upper bound); a bar with 100,000 tabs means 100,000 tab comparisons even though the bar
//! is only one node. The whole tree is O(N + T + B), where N is the number of nodes, T the total number of tabs of all
//! `TabBar`s and B the total number of text bytes compared (`Label.text`, `Button.label`, `TextInput`'s `value`, and
//! Bₜ); only when the text length of each node and the tab count of each bar are bounded is it O(N) in the number of
//! nodes. Real measurements are in `docs/research/ui-invalidation.md` (no `TabBar` scenario yet).
//!
//! An **unchanged** pair of labels, buttons and containers takes a shortcut (`unchanged_common`): the same
//! comparisons, the same order of cost, but without building per-side kind data. A pair with a change additionally
//! pays for what the shortcut compared before seeing the difference.

use crate::components::kinds::canvas::Canvas;
use crate::components::kinds::checkbox::{CheckState, Checkbox};
use crate::components::kinds::dock::{DockCell, DockParts};
use crate::components::kinds::image::{Image, ImageFit, ImageSource};
use crate::components::kinds::list::{ListEntry, ListHeader, ListItem};
use crate::components::kinds::menu::MenuItem;
use crate::components::kinds::modal::Placement;
use crate::components::kinds::popup::Anchor;
use crate::components::kinds::progress::ProgressBar;
use crate::components::kinds::radio::{Radio, RadioSpec};
use crate::components::kinds::rich_text::{RichText, Run, RunLook};
use crate::components::kinds::slider::Slider;
use crate::components::kinds::split::{PaneFact, SplitAxis, SplitSpec};
use crate::components::kinds::switch::Switch;
use crate::components::kinds::table::TableRow;
use crate::components::kinds::tabs::{Tab, TabBar};
use crate::components::kinds::text_area::TextArea;
use crate::components::kinds::text_input::TextInput;
use crate::components::kinds::virtual_list::{RowHeight, VirtualList};
use crate::components::{Element, ElementKind, InteractionProps, StyleProps};
use crate::engine::display_list::ImageSampling;
use crate::engine::geometry::Size;
use crate::engine::graphics::texture::{PixelRegion, TextureHandle};
use crate::layout_types::LayoutProps;
use crate::widget_state::WidgetState;
use core::fmt;
use core::ops::{BitOr, BitOrAssign};

/// Experimental: The set of work that must be recomputed for a node. Bits combine with one another (`|`,
/// [`union`](Self::union)) and do **not** imply other bits by themselves; consequences are decided by the propagation
/// rules (see the module docs).
///
/// It is a 1-byte `Copy` type. Where bits are **produced** is crate-internal; the type is public for the app's
/// statistics and tests to read.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Invalidation(u8);

impl Invalidation {
    /// Experimental: Nothing to do.
    pub const NONE: Self = Self(0);
    /// Experimental: Re-emit the node's own paint commands.
    pub const PAINT: Self = Self(1 << 0);
    /// Experimental: Only the layer's transform or opacity; no layout, no repaint of content. **No source yet**: the
    /// bit is reserved for E-C4, and adding a source later does not break the API.
    pub const COMPOSITE: Self = Self(1 << 1);
    /// Experimental: Measure and place the node again.
    pub const LAYOUT: Self = Self(1 << 2);
    /// Experimental: The child list changed (added, removed, reordered) or the node changed kind.
    pub const STRUCTURE: Self = Self(1 << 3);

    /// Experimental: Union of two sets.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Experimental: `self` contains every bit of `other` (`contains(NONE)` is always true).
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Experimental: `self` and `other` share at least one bit.
    #[must_use]
    pub const fn intersects(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    /// Experimental: No bits at all.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

impl BitOr for Invalidation {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        self.union(rhs)
    }
}

impl BitOrAssign for Invalidation {
    fn bitor_assign(&mut self, rhs: Self) {
        *self = self.union(rhs);
    }
}

impl fmt::Debug for Invalidation {
    // In tên bit (`NONE`, `PAINT | LAYOUT`) thay cho số thô để thông báo lỗi test đọc được.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_empty() {
            return f.write_str("NONE");
        }
        let names = [
            (Self::PAINT, "PAINT"),
            (Self::COMPOSITE, "COMPOSITE"),
            (Self::LAYOUT, "LAYOUT"),
            (Self::STRUCTURE, "STRUCTURE"),
        ];
        let mut first = true;
        for (bit, name) in names {
            if self.contains(bit) {
                if !first {
                    f.write_str(" | ")?;
                }
                f.write_str(name)?;
                first = false;
            }
        }
        Ok(())
    }
}

/// `LAYOUT | PAINT`: nhãn đổi chữ hoặc kiểu chữ.
const LAYOUT_PAINT: Invalidation = Invalidation::LAYOUT.union(Invalidation::PAINT);

/// The bits of a **new** or **reset** node (new lifetime): `STRUCTURE | LAYOUT | PAINT` (rule 5: counts as added,
/// and the new node carries `LAYOUT | PAINT`). Also the safe superset when there is no old element to compare.
pub(crate) const FRESH: Invalidation = Invalidation::STRUCTURE.union(LAYOUT_PAINT);

/// Experimental: The number of nodes in a frame carrying each bit (a node with several bits is counted in each of
/// them). Read through `UiFrameStats::bit_counts`. It is a deterministic count (not a time).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct InvalidationCounts {
    /// Number of nodes carrying [`Invalidation::PAINT`].
    pub paint: u64,
    /// Number of nodes carrying [`Invalidation::COMPOSITE`] (always 0: the bit has no source yet).
    pub composite: u64,
    /// Number of nodes carrying [`Invalidation::LAYOUT`].
    pub layout: u64,
    /// Number of nodes carrying [`Invalidation::STRUCTURE`].
    pub structure: u64,
}

impl InvalidationCounts {
    /// Cộng bit của một node.
    pub(crate) fn add(&mut self, bits: Invalidation) {
        let Self {
            paint,
            composite,
            layout,
            structure,
        } = self;
        for (bit, count) in [
            (Invalidation::PAINT, paint),
            (Invalidation::COMPOSITE, composite),
            (Invalidation::LAYOUT, layout),
            (Invalidation::STRUCTURE, structure),
        ] {
            *count += u64::from(bits.contains(bit));
        }
    }
}

/// Thay đổi ở cấp cửa sổ hoặc môi trường, không thuộc về một node (hàng "toàn cây" của bảng QĐ-2).
///
/// `match` trên enum này không có `_` nên thêm một nguồn thay đổi toàn cục mà chưa phân loại không biên dịch
/// được. Phạm vi là **toàn cây**: mọi node phải nhận bit này.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EnvChange {
    /// `Ui::theme` trả theme khác.
    Theme,
    /// Viewport (kích thước cửa sổ, dp) đổi: ràng buộc gốc đổi.
    Viewport,
    /// `scale_factor` đổi: phép snap pixel đổi.
    ScaleFactor,
    /// Thế hệ chữ của engine đổi (font hoặc generic).
    TextGeneration,
}

/// Bit cho một thay đổi toàn cục (xem [`EnvChange`]).
pub(crate) const fn classify_env(change: EnvChange) -> Invalidation {
    match change {
        EnvChange::Theme | EnvChange::TextGeneration => LAYOUT_PAINT,
        EnvChange::Viewport => Invalidation::LAYOUT,
        // Siêu tập an toàn (`LAYOUT | PAINT`): xem ghi chú ở tài liệu module.
        EnvChange::ScaleFactor => LAYOUT_PAINT,
    }
}

/// Dữ kiện của riêng một `ElementKind` mà phân loại cần so. Mỗi biến thể được liệt kê tường minh, từng trường
/// được destructure đủ (không `..`), nên thêm biến thể hay trường mới buộc phải quyết nó vào ô nào ở đây.
struct KindFacts<'a, Msg> {
    /// Chữ hiển thị (đổi ⇒ `LAYOUT | PAINT`).
    text: Option<&'a str>,
    /// Nút có hành vi không (`on_press` là `Some`); đổi ⇒ `PAINT`. Không so giá trị `Msg`.
    pressable: Option<bool>,
    /// Vị trí nội dung của lớp phủ; đổi ⇒ `LAYOUT`.
    placement: Option<Placement>,
    /// Lớp phủ có nền mờ không; đổi ⇒ `PAINT`.
    scrim: Option<bool>,
    /// Khoá vẽ lại của canvas (`Canvas::paint_key`); đổi ⇒ `PAINT` (hàng K2 của ADR 0017 QĐ-6.1).
    paint_key: Option<u64>,
    /// Canvas có nhận focus không (hiệu lực, đã tính mặc định theo `on_event`); đổi ⇒ `PAINT` (vòng focus).
    focusable: Option<bool>,
    /// Dữ liệu tab của `TabBar`; so bằng [`classify_tab_bar`].
    tab_bar: Option<&'a TabBar<Msg>>,
    /// Chữ vẽ trong ô nhập văn bản: chữ **hiển thị** (`TextInput::display_value`: `value` đã qua `text_edit::single_line_text`
    /// và cắt theo `max_len`, đúng chữ mà cả hai đường vẽ dùng) và `placeholder` (đã một dòng từ lúc dựng); đổi ⇒ `PAINT`
    /// (layout không đọc). `Cow`: mượn `value` trừ khi nó có ký tự điều khiển hay ngắt dòng (khi đó là chuỗi đã loại
    /// chúng, cấp phát: mục "Chi phí").
    input_text: Option<(std::borrow::Cow<'a, str>, &'a str)>,
    /// Ô nhiều dòng: chữ **hiển thị** (`TextArea::display_value`), chữ gợi ý và cách ngắt dòng (đổi ⇒ `PAINT`), số dòng
    /// của ô (`TextArea::rows_for`; đổi ⇒ `LAYOUT`).
    area: Option<AreaFacts<'a>>,
    /// Dữ liệu của một hàng danh sách; so bằng [`classify_list_entry`].
    list_entry: Option<&'a ListEntry<Msg>>,
    /// Số hàng và chiều cao hàng của một danh sách ảo; đổi ⇒ `LAYOUT | PAINT` (cỡ của danh sách và chỗ của mọi hàng).
    virtual_list: Option<(usize, RowHeight)>,
    /// Trục và các ô của `split_pane`; đổi ⇒ `LAYOUT`.
    split: Option<(SplitAxis, &'a [PaneFact])>,
    /// Các ô và cỡ nhỏ nhất của `dock`; đổi ⇒ `LAYOUT`.
    dock: Option<(&'a [DockCell], Size)>,
    /// Trục của một vạch; đổi ⇒ `PAINT`.
    splitter: Option<SplitAxis>,
    /// Trạng thái của một widget biểu mẫu; đổi ⇒ `PAINT`.
    control: Option<ControlFact>,
    /// Ảnh: cỡ pixel, `region` và `density` (đổi ⇒ `LAYOUT | PAINT`); tay cầm texture, `fit`, `sampling`, `opacity` (đổi ⇒
    /// `PAINT`).
    image: Option<ImageFacts>,
    /// Neo và `match_width` của `popup`; đổi ⇒ `LAYOUT`.
    popup: Option<(&'a Anchor, bool)>,
    /// Chữ nhiều kiểu: chữ, chỗ chia đoạn và kiểu đo được (đổi ⇒ `LAYOUT | PAINT`); màu và `selectable` (đổi ⇒ `PAINT`).
    rich: Option<&'a RichText>,
}

fn kind_facts<Msg>(kind: &ElementKind<Msg>) -> KindFacts<'_, Msg> {
    match kind {
        ElementKind::Label { text } => KindFacts {
            text: Some(text),
            pressable: None,
            placement: None,
            scrim: None,
            paint_key: None,
            focusable: None,
            tab_bar: None,
            input_text: None,
            list_entry: None,
            virtual_list: None,
            split: None,
            dock: None,
            splitter: None,
            control: None,
            area: None,
            image: None,
            popup: None,
            rich: None,
        },
        ElementKind::Button { label, on_press } => KindFacts {
            text: Some(label),
            pressable: Some(on_press.is_some()),
            placement: None,
            scrim: None,
            paint_key: None,
            focusable: None,
            tab_bar: None,
            input_text: None,
            list_entry: None,
            virtual_list: None,
            split: None,
            dock: None,
            splitter: None,
            control: None,
            area: None,
            image: None,
            popup: None,
            rich: None,
        },
        ElementKind::TabBar(bar) => KindFacts {
            text: None,
            pressable: None,
            placement: None,
            scrim: None,
            paint_key: None,
            focusable: None,
            tab_bar: Some(bar),
            input_text: None,
            list_entry: None,
            virtual_list: None,
            split: None,
            dock: None,
            splitter: None,
            control: None,
            area: None,
            image: None,
            popup: None,
            rich: None,
        },
        ElementKind::ListEntry(entry) => KindFacts {
            text: None,
            pressable: None,
            placement: None,
            scrim: None,
            paint_key: None,
            focusable: None,
            tab_bar: None,
            input_text: None,
            list_entry: Some(entry),
            virtual_list: None,
            split: None,
            dock: None,
            splitter: None,
            control: None,
            area: None,
            image: None,
            popup: None,
            rich: None,
        },
        ElementKind::Panel
        | ElementKind::Row
        | ElementKind::Column
        | ElementKind::Stack
        | ElementKind::List
        | ElementKind::Table
        | ElementKind::ScrollView
        | ElementKind::ScrollRow => KindFacts {
            text: None,
            pressable: None,
            placement: None,
            scrim: None,
            paint_key: None,
            focusable: None,
            tab_bar: None,
            input_text: None,
            list_entry: None,
            virtual_list: None,
            split: None,
            dock: None,
            splitter: None,
            control: None,
            area: None,
            image: None,
            popup: None,
            rich: None,
        },
        ElementKind::Modal {
            // Chỉ dùng khi nhấp scrim hoặc Esc (chỉ mục input dựng lại mỗi khung, không so giá trị `Msg`); layout và
            // vẽ không đọc.
            on_dismiss: _,
            placement,
            scrim,
            // Chỉ đọc lúc modal mở, để chọn widget nhận focus; layout và vẽ không đọc.
            initial_focus: _,
        } => KindFacts {
            text: None,
            pressable: None,
            placement: Some(*placement),
            scrim: Some(*scrim),
            paint_key: None,
            focusable: None,
            tab_bar: None,
            input_text: None,
            list_entry: None,
            virtual_list: None,
            split: None,
            dock: None,
            splitter: None,
            control: None,
            area: None,
            image: None,
            popup: None,
            rich: None,
        },
        ElementKind::Popup {
            anchor,
            // Như `Modal`: chỉ dispatch đọc.
            on_dismiss: _,
            initial_focus: _,
            match_width,
        } => KindFacts {
            text: None,
            pressable: None,
            placement: None,
            scrim: None,
            paint_key: None,
            focusable: None,
            tab_bar: None,
            input_text: None,
            list_entry: None,
            virtual_list: None,
            split: None,
            dock: None,
            splitter: None,
            control: None,
            area: None,
            image: None,
            popup: Some((anchor, *match_width)),
            rich: None,
        },
        ElementKind::Canvas { canvas } => {
            // Destructure đủ: thêm trường vào `Canvas` thì phải quyết nó vào ô nào. `painter` và `on_event` là
            // `Callback` (so địa chỉ, mỗi `view` một closure mới) nên không bao giờ cho bit (QĐ-6.1: Callback mới
            // không kích hoạt painter); `key_capture`, `ime_area` và `cursor` chỉ dùng khi dispatch (định tuyến
            // phím, host), không đổi lệnh vẽ (như `InteractionProps`).
            let Canvas {
                painter: _,
                on_event: _,
                focusable: _,
                key_capture: _,
                ime_area: _,
                cursor: _,
                paint_key,
            } = canvas;
            KindFacts {
                text: None,
                pressable: None,
                placement: None,
                scrim: None,
                paint_key: Some(*paint_key),
                focusable: Some(canvas.is_focusable()),
                tab_bar: None,
                input_text: None,
                list_entry: None,
                virtual_list: None,
                split: None,
                dock: None,
                splitter: None,
                control: None,
                area: None,
                image: None,
                popup: None,
                rich: None,
            }
        }
        ElementKind::TextInput(input) => {
            // Destructure đủ: thêm trường vào `TextInput` thì phải quyết nó vào ô nào. `on_change` là `Callback` (so địa
            // chỉ, mỗi `view` một closure mới) nên không cho bit; `on_submit`/`on_cancel` chỉ đổi phím ô giữ (dispatch).
            // `value` và `max_len` vào bit qua chữ **hiển thị** (`display_value`): đường `paint` công khai vẽ đúng chữ đó, nên
            // đổi giới hạn mà chữ hiển thị đổi (`abcd`: 2 → 3 cho `ab` → `abc`) là `PAINT`, không đổi chữ hiển thị thì
            // không bit nào. Ô cao cố định, rộng theo `Length`: không bao giờ `LAYOUT`.
            let TextInput {
                value: _,
                on_change: _,
                on_submit: _,
                on_cancel: _,
                placeholder,
                max_len: _,
                masked: _,
            } = input;
            KindFacts {
                text: None,
                pressable: None,
                placement: None,
                scrim: None,
                paint_key: None,
                focusable: None,
                tab_bar: None,
                input_text: Some((input.display_value(), placeholder)),
                list_entry: None,
                virtual_list: None,
                split: None,
                dock: None,
                splitter: None,
                control: None,
                area: None,
                image: None,
                popup: None,
                rich: None,
            }
        }
        ElementKind::TextArea(area) => {
            // Destructure đủ: thêm trường vào `TextArea` thì phải quyết nó vào ô nào. `on_change` (closure), `on_submit` và
            // `max_bytes` chỉ dispatch đọc. `value` vào bit qua chữ hiển thị; `value`, `min_rows`, `max_rows` vào `LAYOUT`
            // qua số dòng của ô.
            let TextArea {
                value: _,
                on_change: _,
                on_submit: _,
                placeholder,
                wrap,
                min_rows: _,
                max_rows: _,
                max_bytes: _,
            } = area;
            let shown = area.display_value();
            let rows = area.rows_for(&shown);
            KindFacts {
                text: None,
                pressable: None,
                placement: None,
                scrim: None,
                paint_key: None,
                focusable: None,
                tab_bar: None,
                input_text: None,
                list_entry: None,
                virtual_list: None,
                split: None,
                dock: None,
                splitter: None,
                control: None,
                area: Some(AreaFacts {
                    shown,
                    placeholder,
                    wrap: *wrap,
                    rows,
                }),
                image: None,
                popup: None,
                rich: None,
            }
        }
        ElementKind::SplitPane(spec) => {
            // Destructure đủ: thêm trường vào `SplitSpec` thì phải quyết nó vào ô nào. `on_resize` và `live` chỉ dispatch đọc.
            let SplitSpec {
                axis,
                panes,
                on_resize: _,
                live: _,
            } = spec;
            KindFacts {
                text: None,
                pressable: None,
                placement: None,
                scrim: None,
                paint_key: None,
                focusable: None,
                tab_bar: None,
                input_text: None,
                list_entry: None,
                virtual_list: None,
                split: Some((*axis, panes)),
                dock: None,
                splitter: None,
                control: None,
                area: None,
                image: None,
                popup: None,
                rich: None,
            }
        }
        ElementKind::Splitter(axis) => KindFacts {
            text: None,
            pressable: None,
            placement: None,
            scrim: None,
            paint_key: None,
            focusable: None,
            tab_bar: None,
            input_text: None,
            list_entry: None,
            virtual_list: None,
            split: None,
            dock: None,
            splitter: Some(*axis),
            control: None,
            area: None,
            image: None,
            popup: None,
            rich: None,
        },
        ElementKind::Checkbox(checkbox) => {
            // Destructure đủ: thêm trường vào `Checkbox` thì phải quyết nó vào ô nào. `on_toggle` chỉ dispatch đọc.
            let Checkbox {
                label,
                state,
                on_toggle: _,
            } = checkbox;
            KindFacts {
                text: Some(label),
                pressable: None,
                placement: None,
                scrim: None,
                paint_key: None,
                focusable: None,
                tab_bar: None,
                input_text: None,
                list_entry: None,
                virtual_list: None,
                split: None,
                dock: None,
                splitter: None,
                control: Some(ControlFact::Check(*state)),
                area: None,
                image: None,
                popup: None,
                rich: None,
            }
        }
        ElementKind::Switch(switch) => {
            // Destructure đủ, như `Checkbox`.
            let Switch {
                label,
                on,
                on_toggle: _,
            } = switch;
            KindFacts {
                text: Some(label),
                pressable: None,
                placement: None,
                scrim: None,
                paint_key: None,
                focusable: None,
                tab_bar: None,
                input_text: None,
                list_entry: None,
                virtual_list: None,
                split: None,
                dock: None,
                splitter: None,
                control: Some(ControlFact::Switch(*on)),
                area: None,
                image: None,
                popup: None,
                rich: None,
            }
        }
        ElementKind::ProgressBar(progress) => {
            let ProgressBar { value } = progress;
            KindFacts {
                text: None,
                pressable: None,
                placement: None,
                scrim: None,
                paint_key: None,
                focusable: None,
                tab_bar: None,
                input_text: None,
                list_entry: None,
                virtual_list: None,
                split: None,
                dock: None,
                splitter: None,
                control: Some(ControlFact::Progress(*value)),
                area: None,
                image: None,
                popup: None,
                rich: None,
            }
        }
        ElementKind::RadioGroup(spec) => {
            // Số mục đổi là `STRUCTURE` (danh sách con). `on_select` chỉ dispatch đọc.
            let RadioSpec {
                count: _,
                selected,
                on_select: _,
            } = spec;
            KindFacts {
                text: None,
                pressable: None,
                placement: None,
                scrim: None,
                paint_key: None,
                focusable: None,
                tab_bar: None,
                input_text: None,
                list_entry: None,
                virtual_list: None,
                split: None,
                dock: None,
                splitter: None,
                control: Some(ControlFact::RadioGroup(*selected)),
                area: None,
                image: None,
                popup: None,
                rich: None,
            }
        }
        ElementKind::Radio(radio) => {
            let Radio { label, selected } = radio;
            KindFacts {
                text: Some(label),
                pressable: None,
                placement: None,
                scrim: None,
                paint_key: None,
                focusable: None,
                tab_bar: None,
                input_text: None,
                list_entry: None,
                virtual_list: None,
                split: None,
                dock: None,
                splitter: None,
                control: Some(ControlFact::Radio(*selected)),
                area: None,
                image: None,
                popup: None,
                rich: None,
            }
        }
        ElementKind::RichText(rich) => KindFacts {
            text: None,
            pressable: None,
            placement: None,
            scrim: None,
            paint_key: None,
            focusable: None,
            tab_bar: None,
            input_text: None,
            list_entry: None,
            virtual_list: None,
            split: None,
            dock: None,
            splitter: None,
            control: None,
            area: None,
            image: None,
            popup: None,
            rich: Some(rich),
        },
        ElementKind::Slider(slider) => {
            // Vẽ đọc giá trị **đã kẹp** (nên không bao giờ `NaN`) và khoảng; `step` và `on_change` chỉ dispatch đọc.
            let Slider {
                value: _,
                min,
                max,
                step: _,
                on_change: _,
            } = slider;
            KindFacts {
                text: None,
                pressable: None,
                placement: None,
                scrim: None,
                paint_key: None,
                focusable: None,
                tab_bar: None,
                input_text: None,
                list_entry: None,
                virtual_list: None,
                split: None,
                dock: None,
                splitter: None,
                control: Some(ControlFact::Slider([slider.value(), *min, *max])),
                area: None,
                image: None,
                popup: None,
                rich: None,
            }
        }
        ElementKind::Dock(parts) => {
            // Destructure đủ: thêm trường vào `DockParts` thì phải quyết nó vào ô nào. `on_action` chỉ dispatch đọc.
            let DockParts {
                cells,
                min_group,
                on_action: _,
            } = parts;
            KindFacts {
                text: None,
                pressable: None,
                placement: None,
                scrim: None,
                paint_key: None,
                focusable: None,
                tab_bar: None,
                input_text: None,
                list_entry: None,
                virtual_list: None,
                split: None,
                dock: Some((cells, *min_group)),
                splitter: None,
                control: None,
                area: None,
                image: None,
                popup: None,
                rich: None,
            }
        }
        ElementKind::VirtualList(list) => {
            // Destructure đủ: thêm trường vào `VirtualList` thì phải quyết nó vào ô nào. Bốn closure và chỉ số chỉ ảnh hưởng qua
            // các hàng được dựng (con của danh sách, tự phân loại) và mục hoạt động (`WidgetState::active_item`).
            let VirtualList {
                total,
                row_height,
                key_of: _,
                row: _,
                overscan: _,
                first_selected: _,
                index_of: _,
            } = list;
            KindFacts {
                text: None,
                pressable: None,
                placement: None,
                scrim: None,
                paint_key: None,
                focusable: None,
                tab_bar: None,
                input_text: None,
                list_entry: None,
                virtual_list: Some((*total, *row_height)),
                split: None,
                dock: None,
                splitter: None,
                control: None,
                area: None,
                image: None,
                popup: None,
                rich: None,
            }
        }
        ElementKind::Image(image) => {
            // Destructure đủ: thêm trường vào `Image` hay `ImageSource` thì phải quyết nó vào ô nào.
            let Image {
                source,
                fit,
                sampling,
                opacity,
            } = image;
            let ImageSource {
                texture,
                width,
                height,
                region,
                density,
            } = source;
            KindFacts {
                text: None,
                pressable: None,
                placement: None,
                scrim: None,
                paint_key: None,
                focusable: None,
                tab_bar: None,
                input_text: None,
                list_entry: None,
                virtual_list: None,
                split: None,
                dock: None,
                splitter: None,
                control: None,
                area: None,
                popup: None,
                rich: None,
                image: Some(ImageFacts {
                    texture: *texture,
                    size: (*width, *height),
                    region: *region,
                    density: *density,
                    fit: *fit,
                    sampling: *sampling,
                    opacity: *opacity,
                }),
            }
        }
    }
}

/// Phần của một ảnh mà layout và vẽ đọc.
struct ImageFacts {
    texture: Option<TextureHandle>,
    size: (u32, u32),
    region: Option<PixelRegion>,
    density: f32,
    fit: ImageFit,
    sampling: ImageSampling,
    opacity: f32,
}

/// Trạng thái hiện của một widget biểu mẫu ([`KindFacts::control`]): chỉ lượt vẽ đọc.
#[derive(Debug, Clone, Copy, PartialEq)]
enum ControlFact {
    Check(CheckState),
    Switch(bool),
    Progress(f32),
    /// Mục đang chọn của nhóm: vòng focus vẽ quanh nó.
    RadioGroup(Option<usize>),
    Radio(bool),
    /// Giá trị đã kẹp, `min`, `max`.
    Slider([f64; 3]),
}

/// Dữ kiện phân loại của một `TextArea` ([`KindFacts::area`]).
#[derive(PartialEq)]
struct AreaFacts<'a> {
    shown: std::borrow::Cow<'a, str>,
    placeholder: &'a str,
    wrap: crate::components::kinds::text_area::Wrap,
    rows: usize,
}

fn classify_kind<Msg>(old: &ElementKind<Msg>, new: &ElementKind<Msg>) -> Invalidation {
    let (old, new) = (kind_facts(old), kind_facts(new));
    let mut bits = Invalidation::NONE;
    if old.text != new.text {
        bits |= LAYOUT_PAINT;
    }
    if old.pressable != new.pressable {
        bits |= Invalidation::PAINT;
    }
    if old.placement != new.placement || old.popup != new.popup {
        bits |= Invalidation::LAYOUT;
    }
    if old.scrim != new.scrim
        || old.paint_key != new.paint_key
        || old.focusable != new.focusable
        || old.input_text != new.input_text
    {
        bits |= Invalidation::PAINT;
    }
    // `tag` bằng nhau (tiền điều kiện của `classify`) nên hai bên cùng là `TabBar` hoặc cùng không.
    if let (Some(old), Some(new)) = (old.tab_bar, new.tab_bar) {
        bits |= classify_tab_bar(old, new);
    }
    if let (Some(old), Some(new)) = (old.list_entry, new.list_entry) {
        bits |= classify_list_entry(old, new);
    }
    if old.virtual_list != new.virtual_list {
        bits |= LAYOUT_PAINT;
    }
    if old.split != new.split {
        bits |= Invalidation::LAYOUT;
    }
    if old.dock != new.dock {
        bits |= Invalidation::LAYOUT;
    }
    if old.splitter != new.splitter || old.control != new.control {
        bits |= Invalidation::PAINT;
    }
    if let (Some(old), Some(new)) = (&old.area, &new.area) {
        if old.shown != new.shown || old.placeholder != new.placeholder || old.wrap != new.wrap {
            bits |= Invalidation::PAINT;
        }
        if old.rows != new.rows {
            bits |= Invalidation::LAYOUT;
        }
    }
    if let (Some(old), Some(new)) = (&old.image, &new.image) {
        if old.size != new.size || old.region != new.region || old.density != new.density {
            bits |= LAYOUT_PAINT;
        }
        if old.texture != new.texture
            || old.fit != new.fit
            || old.sampling != new.sampling
            || old.opacity != new.opacity
        {
            bits |= Invalidation::PAINT;
        }
    }
    if let (Some(old), Some(new)) = (old.rich, new.rich) {
        bits |= classify_rich_text(old, new);
    }
    bits
}

/// So hai `RichText`. Destructure đủ: thêm trường vào `RichText`, `Run` hay `RunLook` thì phải quyết nó vào ô nào.
fn classify_rich_text(old: &RichText, new: &RichText) -> Invalidation {
    let RichText {
        text: old_text,
        runs: old_runs,
        selectable: old_selectable,
    } = old;
    let RichText {
        text: new_text,
        runs: new_runs,
        selectable: new_selectable,
    } = new;
    let measured = |run: &Run| {
        let Run { range, look } = run;
        let RunLook {
            weight,
            italic,
            code,
            color: _,
        } = *look;
        (range.clone(), weight, italic, code)
    };
    let same_layout = old_text == new_text
        && old_runs
            .iter()
            .map(measured)
            .eq(new_runs.iter().map(measured));
    if !same_layout {
        LAYOUT_PAINT
    } else if old_runs != new_runs || old_selectable != new_selectable {
        Invalidation::PAINT
    } else {
        Invalidation::NONE
    }
}

/// So hai hàng danh sách (U-LIST). Trừ hàng của menu, hàng có chiều cao cố định (`controls.list_row_height`, không đọc chữ)
/// nên **không** bao giờ cho `LAYOUT`; mọi thứ nhìn thấy được (chữ, huy hiệu, chọn, thụt vào, chevron) cho `PAINT`. `key` là id (không
/// phân loại); `on_select`, `on_activate`, `on_toggle` chỉ dùng khi định tuyến input (chỉ mục input dựng lại mỗi khung) nên
/// không bit nào, kể cả khi `Some` ↔ `None` (không đổi hình hay vùng bấm). Đổi giữa tiêu đề và mục (cùng khoá) là `PAINT`.
///
/// `match` và destructuring đầy đủ: thêm trường vào `ListItem`, `ListHeader` hay biến thể vào `ListEntry` mà chưa phân loại
/// thì không biên dịch được. Chi phí O(độ dài chữ được so), không cấp phát.
fn classify_list_entry<Msg>(old: &ListEntry<Msg>, new: &ListEntry<Msg>) -> Invalidation {
    match (old, new) {
        (ListEntry::Header(old), ListEntry::Header(new)) => {
            let ListHeader {
                key: _,
                title: old_title,
                collapsed: old_collapsed,
                on_toggle: _,
            } = old;
            let ListHeader {
                key: _,
                title: new_title,
                collapsed: new_collapsed,
                on_toggle: _,
            } = new;
            if old_title != new_title || old_collapsed != new_collapsed {
                Invalidation::PAINT
            } else {
                Invalidation::NONE
            }
        }
        (
            ListEntry::Item {
                item: old,
                grouped: old_grouped,
            },
            ListEntry::Item {
                item: new,
                grouped: new_grouped,
            },
        ) => {
            let ListItem {
                key: _,
                primary: old_primary,
                secondary: old_secondary,
                leading: old_leading,
                trailing: old_trailing,
                selected: old_selected,
                on_select: _,
                on_activate: _,
                on_context_menu: _,
            } = old;
            let ListItem {
                key: _,
                primary: new_primary,
                secondary: new_secondary,
                leading: new_leading,
                trailing: new_trailing,
                selected: new_selected,
                on_select: _,
                on_activate: _,
                on_context_menu: _,
            } = new;
            if old_primary != new_primary
                || old_secondary != new_secondary
                || old_leading != new_leading
                || old_trailing != new_trailing
                || old_selected != new_selected
                || old_grouped != new_grouped
            {
                Invalidation::PAINT
            } else {
                Invalidation::NONE
            }
        }
        (ListEntry::Cells(old), ListEntry::Cells(new)) => {
            let TableRow {
                key: _,
                cells: old_cells,
                selected: old_selected,
                on_select: _,
                on_activate: _,
                on_context_menu: _,
                slots: old_slots,
                widgets: _,
            } = old;
            let TableRow {
                key: _,
                cells: new_cells,
                selected: new_selected,
                on_select: _,
                on_activate: _,
                on_context_menu: _,
                slots: new_slots,
                widgets: _,
            } = new;
            if old_slots != new_slots || old_cells != new_cells || old_selected != new_selected {
                Invalidation::PAINT
            } else {
                Invalidation::NONE
            }
        }
        (ListEntry::Menu(old), ListEntry::Menu(new)) => {
            let MenuItem {
                key: _,
                label: old_label,
                on_select: _,
                // Đi qua `StyleProps::disabled` của hàng.
                enabled: _,
                selected: old_selected,
            } = old;
            let MenuItem {
                key: _,
                label: new_label,
                on_select: _,
                enabled: _,
                selected: new_selected,
            } = new;
            if old_label != new_label {
                LAYOUT_PAINT
            } else if old_selected != new_selected {
                Invalidation::PAINT
            } else {
                Invalidation::NONE
            }
        }
        (ListEntry::Separator(_), ListEntry::Separator(_))
        | (ListEntry::Content(_), ListEntry::Content(_)) => Invalidation::NONE,
        // Hàng của menu có bề rộng tự nhiên, đường ngăn có chiều cao riêng, hàng nội dung cao theo con.
        (ListEntry::Menu(_) | ListEntry::Separator(_) | ListEntry::Content(_), _)
        | (_, ListEntry::Menu(_) | ListEntry::Separator(_) | ListEntry::Content(_)) => LAYOUT_PAINT,
        (ListEntry::Header(_), ListEntry::Item { .. } | ListEntry::Cells(_))
        | (ListEntry::Item { .. }, ListEntry::Header(_) | ListEntry::Cells(_))
        | (ListEntry::Cells(_), ListEntry::Header(_) | ListEntry::Item { .. }) => {
            Invalidation::PAINT
        }
    }
}

/// So hai thanh tab. `tabs` (số tab, thứ tự, khoá) và bề rộng tab đổi hình học bên trong node ⇒ `LAYOUT | PAINT`;
/// tab được chọn, và nội dung từng tab ⇒ `PAINT` (bề rộng tab không phụ thuộc nhãn hay huy hiệu).
///
/// Chi phí O(T + Bₜ), không cấp phát: T = `min(old.tabs.len(), new.tabs.len())` cặp tab ghép theo chỉ số (không
/// dừng sớm, kể cả khi đã có đủ `LAYOUT | PAINT`), Bₜ = tổng số byte của khoá, nhãn và chuỗi huy hiệu được so (xem mục
/// "Chi phí" của module).
fn classify_tab_bar<Msg>(old: &TabBar<Msg>, new: &TabBar<Msg>) -> Invalidation {
    let TabBar {
        tabs: old_tabs,
        selected: old_selected,
        // Suy ra từ `selected` và `tabs` (cả hai đã được so): không cần so riêng.
        selected_index: _,
        min_width: old_min,
        max_width: old_max,
    } = old;
    let TabBar {
        tabs: new_tabs,
        selected: new_selected,
        selected_index: _,
        min_width: new_min,
        max_width: new_max,
    } = new;
    let mut bits = Invalidation::NONE;
    if old_min != new_min || old_max != new_max || old_tabs.len() != new_tabs.len() {
        bits |= LAYOUT_PAINT;
    }
    if old_selected != new_selected {
        bits |= Invalidation::PAINT;
    }
    for (old_tab, new_tab) in old_tabs.iter().zip(new_tabs) {
        bits |= classify_tab(old_tab, new_tab);
    }
    bits
}

/// So hai tab ở cùng chỉ số. Không so giá trị `Msg` của `on_select`/`on_close` (như `Button.on_press`).
fn classify_tab<Msg>(old: &Tab<Msg>, new: &Tab<Msg>) -> Invalidation {
    let Tab {
        key: old_key,
        label: old_label,
        status: old_status,
        on_select: _,
        on_close: old_close,
    } = old;
    let Tab {
        key: new_key,
        label: new_label,
        status: new_status,
        on_select: _,
        on_close: new_close,
    } = new;
    let mut bits = Invalidation::NONE;
    // Khoá khác tại cùng chỉ số: tab khác danh tính (đổi thứ tự hoặc thay tab), kéo theo vị trí và cuộn.
    if old_key != new_key {
        bits |= LAYOUT_PAINT;
    }
    // `status` so cả huy hiệu: trường mới của `StatusBadge` tự được tính (qua `PartialEq` dẫn xuất).
    if old_label != new_label
        || old_status != new_status
        || old_close.is_some() != new_close.is_some()
    {
        bits |= Invalidation::PAINT;
    }
    bits
}

fn classify_layout(old: &LayoutProps, new: &LayoutProps) -> Invalidation {
    let LayoutProps {
        width: old_width,
        height: old_height,
        min: old_min,
        max: old_max,
        padding: old_padding,
        gap: old_gap,
        align: old_align,
        justify: old_justify,
        follow_end: old_follow,
        clip_children: old_clip,
    } = old;
    let LayoutProps {
        width: new_width,
        height: new_height,
        min: new_min,
        max: new_max,
        padding: new_padding,
        gap: new_gap,
        align: new_align,
        justify: new_justify,
        follow_end: new_follow,
        clip_children: new_clip,
    } = new;
    if old_width != new_width
        || old_height != new_height
        || old_min != new_min
        || old_max != new_max
        || old_padding != new_padding
        || old_gap != new_gap
        || old_align != new_align
        || old_justify != new_justify
        || old_clip != new_clip
        || old_follow != new_follow
    {
        Invalidation::LAYOUT
    } else {
        Invalidation::NONE
    }
}

fn classify_style(old: &StyleProps, new: &StyleProps) -> Invalidation {
    let StyleProps {
        text: old_text,
        font_weight: old_font_weight,
        font_style: old_font_style,
        color: old_color,
        surface: old_surface,
        border: old_border,
        radius: old_radius,
        elevation: old_elevation,
        tone: old_tone,
        wrap: old_wrap,
        disabled: old_disabled,
    } = old;
    let StyleProps {
        text: new_text,
        font_weight: new_font_weight,
        font_style: new_font_style,
        color: new_color,
        surface: new_surface,
        border: new_border,
        radius: new_radius,
        elevation: new_elevation,
        tone: new_tone,
        wrap: new_wrap,
        disabled: new_disabled,
    } = new;
    let mut bits = Invalidation::NONE;
    // Layout đo chữ bằng các trường này (`StyleProps::text_style` và `intrinsic_size` trong `layouts.rs`).
    if old_text != new_text
        || old_font_weight != new_font_weight
        || old_font_style != new_font_style
        || old_wrap != new_wrap
    {
        bits |= LAYOUT_PAINT;
    }
    // Layout không đọc các trường dưới đây; trường nào sau này ảnh hưởng layout thì phải đổi nhánh này.
    if old_color != new_color
        || old_surface != new_surface
        || old_border != new_border
        || old_radius != new_radius
        || old_elevation != new_elevation
        || old_tone != new_tone
        || old_disabled != new_disabled
    {
        bits |= Invalidation::PAINT;
    }
    bits
}

/// Hai danh sách con có cùng dãy khoá không (cùng độ dài, cùng khoá theo thứ tự; con không khoá là `None`).
///
/// Con có khoá định danh theo khoá, con không khoá theo chỉ số trong các anh em không khoá (quy tắc 2, 3 ở
/// `runtime`), nên tập id con và thứ tự của chúng đổi **khi và chỉ khi** dãy khoá này đổi. Con không khoá bị
/// thay nội dung tại cùng chỉ số là thay đổi của chính con đó, không phải của cha.
fn same_child_keys<Msg>(old: &Element<Msg>, new: &Element<Msg>) -> bool {
    old.children().len() == new.children().len()
        && old
            .children()
            .iter()
            .zip(new.children())
            .all(|(a, b)| a.key() == b.key())
}

/// Phân loại thay đổi của **một** node giữa hai lần `view` (so nông, không đệ quy vào con).
///
/// Tiền điều kiện: `old` và `new` là cùng một `WidgetId` (người gọi ghép theo id). `key` của chính node vì vậy
/// không được so: nó là một phần của id, và quy tắc 1 bỏ qua khoá của gốc.
///
/// Khi `tag` khác, trả về đúng `STRUCTURE` (node bị reset, coi như xoá rồi thêm) và **không** xét thuộc tính
/// khác: state và cây con cũ bị bỏ nên so thuộc tính không còn nghĩa.
///
/// Người gọi: bước áp của `reconcile` (`UiRuntime::apply`), cho mỗi node giữ đời.
///
/// Cặp không đổi thuộc các loại hay gặp nhất đi lối tắt [`unchanged_common`] (không dựng `KindFacts`); mọi cặp khác đi
/// đường đầy đủ [`classify_fields`]. Kết quả luôn là của `classify_fields`: lối tắt chỉ trả `NONE` khi chứng minh
/// được `classify_fields` cũng trả `NONE` (bất biến ở [`unchanged_common`], `debug_assert` ở đây).
pub(crate) fn classify<Msg>(old: &Element<Msg>, new: &Element<Msg>) -> Invalidation {
    if unchanged_common(old, new) {
        debug_assert_eq!(
            classify_fields(old, new),
            Invalidation::NONE,
            "lối tắt của classify trả NONE cho cặp có thay đổi"
        );
        return Invalidation::NONE;
    }
    classify_fields(old, new)
}

/// Lối tắt của [`classify`] cho cặp **không đổi** thuộc các loại hay gặp nhất: nhãn, nút và vùng chứa không có dữ kiện
/// riêng (`Panel`, `Row`, `Column`, `Stack`, `ScrollView`, `ScrollRow`, `List`).
///
/// **Bất biến:** `true` ⇒ `classify_fields(old, new) == NONE`. Lối tắt so **đúng** các giá trị mà `classify_fields`
/// so cho hai loại đó, bằng cùng phép `==`: cùng biến thể (nên cùng `tag`); chữ của nhãn, hay nhãn và `on_press`
/// có/không của nút (`KindFacts::text`, `KindFacts::pressable`; mọi ô khác của `KindFacts` là `None` ở cả hai bên);
/// dãy khoá con ([`same_child_keys`]); cờ padding tường minh; cả [`LayoutProps`] và cả [`StyleProps`] (`==` dẫn xuất
/// là hội của `==` từng trường, đúng phủ định của phép `!=` từng trường ở [`classify_layout`], [`classify_style`]);
/// `InteractionProps` chỉ cho bit qua `focus_ring_hidden`. Một `f32` là `NaN` làm `==` sai, nên cặp đó đi đường đầy đủ (và nhận bit như
/// trước).
///
/// Sai an toàn: loại khác (canvas, ô nhập, thanh tab, hàng danh sách...), hay bất kỳ giá trị nào khác, thì `false`, và
/// `classify` đi đường đầy đủ. Lối tắt chỉ bỏ việc, không đổi kết quả. Trường mới của `LayoutProps`/`StyleProps` tự vào
/// phép `==` dẫn xuất (chặt hơn, vẫn an toàn); biến thể mới của `ElementKind` rơi vào nhánh `_` (đường đầy đủ, nơi
/// `match` đầy đủ buộc phải phân loại nó).
fn unchanged_common<Msg>(old: &Element<Msg>, new: &Element<Msg>) -> bool {
    let kind_same = match (old.kind(), new.kind()) {
        (ElementKind::Label { text: a }, ElementKind::Label { text: b }) => a == b,
        (
            ElementKind::Button {
                label: a,
                on_press: pa,
            },
            ElementKind::Button {
                label: b,
                on_press: pb,
            },
        ) => a == b && pa.is_some() == pb.is_some(),
        (ElementKind::Panel, ElementKind::Panel)
        | (ElementKind::Row, ElementKind::Row)
        | (ElementKind::Column, ElementKind::Column)
        | (ElementKind::Stack, ElementKind::Stack)
        | (ElementKind::ScrollView, ElementKind::ScrollView)
        | (ElementKind::ScrollRow, ElementKind::ScrollRow)
        | (ElementKind::List, ElementKind::List) => true,
        _ => false,
    };
    kind_same
        && old.has_explicit_padding() == new.has_explicit_padding()
        && old.interaction_props().focus_ring_hidden == new.interaction_props().focus_ring_hidden
        && old.layout_props() == new.layout_props()
        && old.style_props() == new.style_props()
        && same_child_keys(old, new)
}

/// Đường đầy đủ của [`classify`]: phân loại từng phần (loại, dãy khoá con, padding, layout, kiểu dáng, tương tác).
fn classify_fields<Msg>(old: &Element<Msg>, new: &Element<Msg>) -> Invalidation {
    if old.tag() != new.tag() {
        return Invalidation::STRUCTURE;
    }
    let mut bits = classify_kind(old.kind(), new.kind());
    if !same_child_keys(old, new) {
        bits |= Invalidation::STRUCTURE;
    }
    // Padding đặt tường minh thay padding mặc định của loại widget (`layouts.rs`), nên đổi cờ này đổi layout.
    if old.has_explicit_padding() != new.has_explicit_padding() {
        bits |= Invalidation::LAYOUT;
    }
    bits |= classify_layout(old.layout_props(), new.layout_props());
    bits |= classify_style(old.style_props(), new.style_props());
    bits |= classify_interaction(old.interaction_props(), new.interaction_props());
    bits
}

/// Thuộc tính tương tác: `layout` không đọc trường nào, `paint` chỉ đọc `focus_ring_hidden` (ghi chú ở tài liệu module).
/// Destructure đủ cả hai phía để trường mới buộc phải được quyết ở đây.
fn classify_interaction(old: &InteractionProps, new: &InteractionProps) -> Invalidation {
    let InteractionProps {
        // Chỉ quyết focus lúc chốt khung; hệ quả đi qua `WidgetState.focused`.
        focusable: _,
        // Chỉ dùng khi định tuyến phím.
        key_capture: _,
        // Hình con trỏ đi tới `UiHost::set_cursor`; đích hover đi qua `WidgetState.hovered`.
        cursor: _,
        focus_ring_hidden: old_ring,
    } = old;
    let InteractionProps {
        focusable: _,
        key_capture: _,
        cursor: _,
        focus_ring_hidden: new_ring,
    } = new;
    if old_ring == new_ring {
        Invalidation::NONE
    } else {
        Invalidation::PAINT
    }
}

/// Phân loại thay đổi `WidgetState` của **một** node: state của lần vẽ thành công gần nhất (`old`) so với state hiện tại
/// (`new`), gọi từ `UiRuntime::seal_frame_bits` ngay trước khi vẽ.
///
/// `scroll_offset` cho `LAYOUT | PAINT` (con dời vị trí, không đo lại chữ; **và** là đầu vào vẽ của chính node,
/// ví dụ dải tab của `TabBar`); `hovered`, `pressed` và `focused` cho `PAINT` (lớp trạng thái của nút, vòng
/// focus; layout không đọc chúng); `hover_part` cho `PAINT` (tab dưới con trỏ của `TabBar`: lớp hover và nút đóng).
/// `classify_state` không biết `tag`, nên `LAYOUT | PAINT` là siêu tập an toàn cho cả `ScrollView` lẫn `TabBar`. `edit` và
/// `text_scroll_x` (U8b) cho `PAINT`: chữ, con trỏ, vùng chọn, preedit và cuộn ngang nằm trong rect của ô, layout không đọc.
///
/// Người gọi (U-R2): `UiRuntime::seal_frame_bits` (so bản chụp, bắt mọi đường đổi state). U-R3 có thể chuyển lời gọi
/// vào setter state của runtime (H5). `text_scroll_x` chỉ được ghi **sau** khi vẽ (độ lệch mà lần vẽ đó đã dùng, và nó
/// thành mốc "đã vẽ"), nên ở `UiApp` bit của độ lệch cuộn đến từ khung chữ của chính lần vẽ
/// (`TextFrame::differs_outside_state`), không từ phép so này.
/// `text_scroll_y` và `area_caret` (`TextArea`) cũng chỉ `PAINT`. Chúng được ghi ở hai lúc: sự kiện (con lăn, phím, chuột;
/// trước khi vẽ: phép so này cho bit ở khung kế) và `UiApp::commit_text_frames` (**sau** khi vẽ: độ lệch và khoá đưa con
/// trỏ vào tầm nhìn mà khung vùng đã vẽ; lần ghi đó vào thẳng mốc, nên bit của nó đến từ khung vùng của chính lần vẽ,
/// `AreaFrame::differs_outside_state`).
/// `split_sizes` (U-SPLIT) cho `LAYOUT`: các ô và vạch dời chỗ, còn `split_pane` tự nó không vẽ khác. Ở vạch của `dock`,
/// người gọi đánh dấu thêm `LAYOUT` cho node `dock` (hàm này chỉ thấy một node).
pub(crate) fn classify_state(old: &WidgetState, new: &WidgetState) -> Invalidation {
    let WidgetState {
        scroll_offset: old_scroll,
        hovered: old_hovered,
        pressed: old_pressed,
        focused: old_focused,
        hover_part: old_part,
        edit: old_edit,
        text_scroll_x: old_text_scroll,
        active_item: old_active,
        text_scroll_y: old_scroll_y,
        area_caret: old_area_caret,
        split_sizes: old_split,
        drop_preview: old_preview,
        focus_visible: old_focus_visible,
        rich_text: old_rich_text,
        // Chỉ đổi khung qua `scroll_offset`: `scroll::sync_offsets` ghi độ lệch đã bám cuối trong cùng khung.
        end: _,
    } = old;
    let WidgetState {
        scroll_offset: new_scroll,
        hovered: new_hovered,
        pressed: new_pressed,
        focused: new_focused,
        hover_part: new_part,
        edit: new_edit,
        text_scroll_x: new_text_scroll,
        active_item: new_active,
        text_scroll_y: new_scroll_y,
        area_caret: new_area_caret,
        split_sizes: new_split,
        drop_preview: new_preview,
        focus_visible: new_focus_visible,
        rich_text: new_rich_text,
        end: _,
    } = new;
    let mut bits = Invalidation::NONE;
    if old_scroll != new_scroll {
        bits |= LAYOUT_PAINT;
    }
    if old_split != new_split {
        bits |= Invalidation::LAYOUT;
    }
    if old_hovered != new_hovered
        || old_pressed != new_pressed
        || old_focused != new_focused
        || old_part != new_part
        || old_edit != new_edit
        || old_text_scroll != new_text_scroll
        || old_active != new_active
        || old_scroll_y != new_scroll_y
        || old_area_caret != new_area_caret
        || old_preview != new_preview
        || old_focus_visible != new_focus_visible
        || old_rich_text != new_rich_text
    {
        bits |= Invalidation::PAINT;
    }
    bits
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::kinds::virtual_list::VirtualRow;
    use crate::components::{BorderRole, Elevation, KeyCapture, SurfaceRole, TextRole, Tone};
    use crate::engine::display_list::DisplayList;
    use crate::engine::geometry::{Point, Rect, Size};
    use crate::engine::input::CursorIcon;
    use crate::engine::text::{FontStyle, FontWeight};
    use crate::icons::Icon;
    use crate::layouts::{Align, Insets, Justify, Length};
    use crate::text_edit::TextEditState;
    use crate::themes::ColorRole;
    use crate::widget_state::scroll::EndState;
    use crate::widgets::popup::Popup;
    use crate::widgets::radio::RadioGroup;
    use crate::widgets::rich_text::TextRun;
    use crate::widgets::tabs::StatusBadge;
    use std::collections::BTreeSet;
    use std::time::{Duration, Instant};

    #[derive(Debug, Clone, PartialEq)]
    enum Msg {
        A,
        B,
    }

    type El = Element<Msg>;

    const NONE: Invalidation = Invalidation::NONE;
    const PAINT: Invalidation = Invalidation::PAINT;
    const LAYOUT: Invalidation = Invalidation::LAYOUT;
    const STRUCTURE: Invalidation = Invalidation::STRUCTURE;

    // -----------------------------------------------------------------------------------------
    // Kiểu `Invalidation`
    // -----------------------------------------------------------------------------------------

    const SINGLE_BITS: [Invalidation; 4] = [
        Invalidation::PAINT,
        Invalidation::COMPOSITE,
        Invalidation::LAYOUT,
        Invalidation::STRUCTURE,
    ];

    #[test]
    fn invalidation_is_one_byte_copy_and_default_is_none() {
        assert_eq!(size_of::<Invalidation>(), 1);
        assert_eq!(Invalidation::default(), Invalidation::NONE);
        assert!(Invalidation::NONE.is_empty());
    }

    #[test]
    fn the_four_bits_are_distinct_and_independent() {
        for (i, a) in SINGLE_BITS.iter().enumerate() {
            assert!(!a.is_empty());
            for (j, b) in SINGLE_BITS.iter().enumerate() {
                assert_eq!(a.intersects(*b), i == j, "{a:?} cắt {b:?}");
                assert_eq!(a.contains(*b), i == j, "{a:?} chứa {b:?}");
            }
        }
    }

    #[test]
    fn union_contains_and_intersects_behave_like_set_operations() {
        let lp = Invalidation::LAYOUT | Invalidation::PAINT;
        assert!(lp.contains(Invalidation::LAYOUT));
        assert!(lp.contains(Invalidation::PAINT));
        assert!(lp.contains(lp));
        assert!(!lp.contains(Invalidation::STRUCTURE));
        assert!(!lp.contains(Invalidation::LAYOUT | Invalidation::STRUCTURE));
        assert!(lp.intersects(Invalidation::LAYOUT | Invalidation::STRUCTURE));
        assert!(!lp.intersects(Invalidation::STRUCTURE | Invalidation::COMPOSITE));
        assert!(lp.contains(Invalidation::NONE), "tập rỗng luôn là con");
        assert!(!lp.intersects(Invalidation::NONE));
        assert_eq!(lp.union(Invalidation::NONE), lp);
        assert_eq!(lp | lp, lp, "idempotent");
        assert_eq!(
            Invalidation::LAYOUT | Invalidation::PAINT,
            Invalidation::PAINT | Invalidation::LAYOUT,
            "giao hoán"
        );
        let mut acc = Invalidation::NONE;
        acc |= Invalidation::PAINT;
        acc |= Invalidation::COMPOSITE;
        assert_eq!(acc, Invalidation::PAINT.union(Invalidation::COMPOSITE));
    }

    #[test]
    fn const_fns_work_in_const_context() {
        const BOTH: Invalidation = Invalidation::PAINT.union(Invalidation::LAYOUT);
        const HAS_PAINT: bool = BOTH.contains(Invalidation::PAINT);
        const HITS: bool = BOTH.intersects(Invalidation::STRUCTURE);
        const EMPTY: bool = Invalidation::NONE.is_empty();
        assert_eq!((HAS_PAINT, HITS, EMPTY), (true, false, true));
    }

    #[test]
    fn debug_prints_bit_names() {
        assert_eq!(format!("{:?}", Invalidation::NONE), "NONE");
        assert_eq!(format!("{:?}", Invalidation::PAINT), "PAINT");
        assert_eq!(
            format!("{:?}", Invalidation::STRUCTURE | Invalidation::PAINT),
            "PAINT | STRUCTURE"
        );
        assert_eq!(
            format!(
                "{:?}",
                Invalidation::PAINT
                    | Invalidation::COMPOSITE
                    | Invalidation::LAYOUT
                    | Invalidation::STRUCTURE
            ),
            "PAINT | COMPOSITE | LAYOUT | STRUCTURE"
        );
    }

    // -----------------------------------------------------------------------------------------
    // Bảng QĐ-2: mỗi thuộc tính một dòng
    // -----------------------------------------------------------------------------------------

    /// Một dòng của bảng: thuộc tính (tên ổn định, dùng cho kiểm độ phủ), hai phần tử, bit mong đợi.
    struct Row {
        field: &'static str,
        old: El,
        new: El,
        expect: Invalidation,
    }

    fn row(field: &'static str, old: El, new: El, expect: Invalidation) -> Row {
        Row {
            field,
            old,
            new,
            expect,
        }
    }

    fn modal(placement: Placement, scrim: bool) -> El {
        let m = crate::widgets::modal::Modal::new(Element::label("c")).placement(placement);
        Element::modal(m.scrim(scrim))
    }

    fn modal_with(
        f: impl FnOnce(crate::widgets::modal::Modal<Msg>) -> crate::widgets::modal::Modal<Msg>,
    ) -> El {
        Element::modal(f(crate::widgets::modal::Modal::new(Element::label("c"))))
    }

    /// Popup neo vào widget khoá `anchor`, sửa bằng `f`.
    fn popup(anchor: &str, f: impl FnOnce(Popup<Msg>) -> Popup<Msg>) -> El {
        Element::popup(f(Popup::new(
            Anchor::Widget(crate::id::Key::new(anchor)),
            Element::label("c"),
        )))
    }

    fn popup_rows() -> Vec<Row> {
        let at = |x| {
            let point = crate::engine::geometry::Point::new(x, 0.0);
            Element::popup(Popup::new(Anchor::Point(point), Element::label("c")))
        };
        let plain = || popup("a", |p| p);
        vec![
            row("kind.popup.anchor", plain(), popup("b", |p| p), LAYOUT),
            row("kind.popup.anchor", plain(), at(1.0), LAYOUT),
            row("kind.popup.anchor", at(1.0), at(2.0), LAYOUT),
            row(
                "kind.popup.match_width",
                plain(),
                popup("a", |p| p.match_width(true)),
                LAYOUT,
            ),
            row(
                "kind.popup.on_dismiss",
                plain(),
                popup("a", |p| p.on_dismiss(Msg::A)),
                NONE,
            ),
            row(
                "kind.popup.initial_focus",
                plain(),
                popup("a", |p| p.initial_focus("x")),
                NONE,
            ),
        ]
    }

    fn canvas() -> Canvas<Msg> {
        Canvas::new(|_| DisplayList::new())
    }

    fn unpressable_button(label: &str) -> El {
        Element::new(ElementKind::Button {
            label: label.to_owned(),
            on_press: None,
        })
    }

    /// Thanh tab có các tab theo `keys` (nhãn `Tab <khoá>`; `Msg::A` khi chọn, `Msg::B` khi đóng).
    fn tab_bar(keys: &[&str]) -> TabBar<Msg> {
        TabBar::new(
            keys.iter()
                .map(|k| Tab::new(*k, format!("Tab {k}"), Msg::A).closable(Msg::B))
                .collect(),
        )
    }

    fn tab_bar_el(bar: TabBar<Msg>) -> El {
        Element::tab_bar(bar)
    }

    /// Tên các trường của `Tab` (destructure đủ: thêm trường mà chưa phân loại thì không biên dịch).
    fn tab_fields(tab: &Tab<Msg>) -> [&'static str; 5] {
        let Tab {
            key: _,
            label: _,
            status: _,
            on_select: _,
            on_close: _,
        } = tab;
        [
            "tab.key",
            "tab.label",
            "tab.status",
            "tab.on_select",
            "tab.on_close",
        ]
    }

    /// Tên các trường của `StatusBadge`.
    fn badge_fields(badge: &StatusBadge) -> [&'static str; 4] {
        let StatusBadge {
            icon: _,
            text: _,
            color: _,
            label: _,
        } = badge;
        [
            "tab.status.icon",
            "tab.status.text",
            "tab.status.color",
            "tab.status.label",
        ]
    }

    /// Một phần tử mỗi biến thể của `ElementKind`.
    fn samples() -> Vec<El> {
        vec![
            Element::label("x"),
            Element::button("x", Msg::A),
            Element::panel(vec![]),
            Element::row(vec![]),
            Element::column(vec![]),
            Element::stack(vec![]),
            Element::scroll_view(vec![]),
            Element::scroll_row(vec![]),
            modal(Placement::Center, true),
            Element::canvas(canvas()),
            Element::tab_bar(tab_bar(&["a", "b"])),
            text_input(|t| t),
            Element::list(list_view(false)),
            text_area(|t| t),
            list_entry_el(item_entry("a")),
            virtual_list(|l| l),
            split(SplitAxis::Row, 100.0, 48.0, false),
            Element::new(ElementKind::Splitter(SplitAxis::Row)),
            image(|i| i),
            Element::new(ElementKind::Table),
            checkbox("a", CheckState::Unchecked, Msg::A),
            switch("a", false, Msg::A),
            progress(0.5),
            radio_group(&["a", "b"], Some(0)),
            radio("a", false),
            slider(0.5, |s| s),
            Element::rich_text(RichText::new(["x"])),
            dock(0.5, 120.0),
            popup("a", |p| p),
        ]
    }

    /// Ảnh giữ chỗ 40×20, sửa bằng `f`.
    fn image(f: impl FnOnce(Image) -> Image) -> El {
        image_of(ImageSource::placeholder(40, 20), f)
    }

    fn image_of(source: ImageSource, f: impl FnOnce(Image) -> Image) -> El {
        Element::image(f(Image::new(source)))
    }

    /// Danh sách ảo 10 hàng cao 28 (closure mới mỗi lần gọi), sửa bằng `f`.
    fn virtual_list(f: impl FnOnce(VirtualList<Msg>) -> VirtualList<Msg>) -> El {
        virtual_rows(10, 28.0, f)
    }

    fn virtual_rows(
        total: usize,
        height: f32,
        f: impl FnOnce(VirtualList<Msg>) -> VirtualList<Msg>,
    ) -> El {
        Element::virtual_list(f(VirtualList::new(
            total,
            RowHeight::Fixed(height),
            |i| crate::id::Key::new(format!("k{i}")),
            |i| VirtualRow::Item {
                item: ListItem::new(format!("k{i}"), "Mục", Msg::A),
                header: None,
            },
        )))
    }

    /// Ô nhiều dòng (`value` "v", `on_change` mới mỗi lần gọi), sửa bằng `f`.
    fn text_area(f: impl FnOnce(TextArea<Msg>) -> TextArea<Msg>) -> El {
        Element::text_area(f(TextArea::new("v", |_| Msg::A)))
    }

    /// Ô nhập văn bản (`value` "v", `on_change` mới mỗi lần gọi), sửa bằng `f`.
    fn text_input(f: impl FnOnce(TextInput<Msg>) -> TextInput<Msg>) -> El {
        Element::text_input(f(TextInput::new("v", |_| Msg::A)))
    }

    /// Tên các trường của từng biến thể; destructure đầy đủ nên thêm biến thể/trường mà không cập nhật đây thì
    /// không biên dịch được, và `table_covers_every_field` buộc có hàng test tương ứng.
    fn kind_fields(kind: &ElementKind<Msg>) -> &'static [&'static str] {
        match kind {
            ElementKind::Label { text: _ } => &["kind.label.text"],
            ElementKind::Button {
                label: _,
                on_press: _,
            } => &["kind.button.label", "kind.button.on_press"],
            ElementKind::Modal {
                on_dismiss: _,
                placement: _,
                scrim: _,
                initial_focus: _,
            } => &[
                "kind.modal.on_dismiss",
                "kind.modal.placement",
                "kind.modal.scrim",
                "kind.modal.initial_focus",
            ],
            ElementKind::Popup {
                anchor: _,
                on_dismiss: _,
                initial_focus: _,
                match_width: _,
            } => &[
                "kind.popup.anchor",
                "kind.popup.on_dismiss",
                "kind.popup.initial_focus",
                "kind.popup.match_width",
            ],
            ElementKind::Canvas { canvas } => {
                let Canvas {
                    painter: _,
                    on_event: _,
                    focusable: _,
                    key_capture: _,
                    ime_area: _,
                    cursor: _,
                    paint_key: _,
                } = canvas;
                &[
                    "kind.canvas.painter",
                    "kind.canvas.on_event",
                    "kind.canvas.focusable",
                    "kind.canvas.key_capture",
                    "kind.canvas.ime_area",
                    "kind.canvas.cursor",
                    "kind.canvas.paint_key",
                ]
            }
            ElementKind::TabBar(bar) => {
                let TabBar {
                    tabs: _,
                    selected: _,
                    // Suy ra từ `selected` và `tabs`, không phải thuộc tính riêng.
                    selected_index: _,
                    min_width: _,
                    max_width: _,
                } = bar;
                &[
                    "kind.tab_bar.tabs.count",
                    "kind.tab_bar.selected",
                    "kind.tab_bar.min_width",
                    "kind.tab_bar.max_width",
                ]
            }
            ElementKind::TextArea(area) => {
                let TextArea {
                    value: _,
                    on_change: _,
                    on_submit: _,
                    placeholder: _,
                    wrap: _,
                    min_rows: _,
                    max_rows: _,
                    max_bytes: _,
                } = area;
                &[
                    "kind.text_area.value",
                    "kind.text_area.on_change",
                    "kind.text_area.on_submit",
                    "kind.text_area.placeholder",
                    "kind.text_area.wrap",
                    "kind.text_area.min_rows",
                    "kind.text_area.max_rows",
                    "kind.text_area.max_bytes",
                ]
            }
            ElementKind::TextInput(input) => {
                let TextInput {
                    value: _,
                    on_change: _,
                    on_submit: _,
                    on_cancel: _,
                    placeholder: _,
                    max_len: _,
                    masked: _,
                } = input;
                &[
                    "kind.text_input.value",
                    "kind.text_input.on_change",
                    "kind.text_input.on_submit",
                    "kind.text_input.on_cancel",
                    "kind.text_input.placeholder",
                    "kind.text_input.max_len",
                    "kind.text_input.masked",
                ]
            }
            ElementKind::ListEntry(entry) => match entry {
                ListEntry::Header(header) => {
                    let ListHeader {
                        key: _,
                        title: _,
                        collapsed: _,
                        on_toggle: _,
                    } = header;
                    &[
                        "list.header.title",
                        "list.header.collapsed",
                        "list.header.on_toggle",
                    ]
                }
                ListEntry::Item { item, grouped: _ } => {
                    let ListItem {
                        key: _,
                        primary: _,
                        secondary: _,
                        leading: _,
                        trailing: _,
                        selected: _,
                        on_select: _,
                        on_activate: _,
                        on_context_menu: _,
                    } = item;
                    &[
                        "list.item.primary",
                        "list.item.secondary",
                        "list.item.leading",
                        "list.item.trailing",
                        "list.item.selected",
                        "list.item.on_select",
                        "list.item.on_activate",
                        "list.item.on_context_menu",
                        "list.item.grouped",
                    ]
                }
                ListEntry::Menu(item) => {
                    let MenuItem {
                        key: _,
                        label: _,
                        on_select: _,
                        enabled: _,
                        selected: _,
                    } = item;
                    &[
                        "list.menu.label",
                        "list.menu.on_select",
                        "list.menu.enabled",
                        "list.menu.selected",
                    ]
                }
                ListEntry::Separator(_) | ListEntry::Content(_) => &[],
                ListEntry::Cells(row) => {
                    let TableRow {
                        key: _,
                        cells: _,
                        selected: _,
                        on_select: _,
                        on_activate: _,
                        on_context_menu: _,
                        slots: _,
                        widgets: _,
                    } = row;
                    &[
                        "list.cells.slots",
                        "list.cells.widgets",
                        "list.cells.cells",
                        "list.cells.selected",
                        "list.cells.on_select",
                        "list.cells.on_activate",
                        "list.cells.on_context_menu",
                    ]
                }
            },
            ElementKind::Panel
            | ElementKind::Row
            | ElementKind::Column
            | ElementKind::Stack
            | ElementKind::List
            | ElementKind::Table
            | ElementKind::ScrollView
            | ElementKind::ScrollRow => &[],
            ElementKind::Image(image) => {
                let Image {
                    source: _,
                    fit: _,
                    sampling: _,
                    opacity: _,
                } = image;
                &[
                    "image.source",
                    "image.fit",
                    "image.sampling",
                    "image.opacity",
                ]
            }
            ElementKind::VirtualList(list) => {
                let VirtualList {
                    total: _,
                    row_height: _,
                    key_of: _,
                    row: _,
                    overscan: _,
                    first_selected: _,
                    index_of: _,
                } = list;
                &[
                    "virtual_list.total",
                    "virtual_list.row_height",
                    "virtual_list.key_of",
                    "virtual_list.row",
                    "virtual_list.overscan",
                    "virtual_list.first_selected",
                    "virtual_list.index_of",
                ]
            }
            ElementKind::SplitPane(spec) => {
                let SplitSpec {
                    axis: _,
                    panes: _,
                    on_resize: _,
                    live: _,
                } = spec;
                &[
                    "kind.split_pane.axis",
                    "kind.split_pane.panes",
                    "kind.split_pane.on_resize",
                    "kind.split_pane.live",
                ]
            }
            ElementKind::Switch(switch) => {
                let Switch {
                    label: _,
                    on: _,
                    on_toggle: _,
                } = switch;
                &[
                    "kind.switch.label",
                    "kind.switch.on",
                    "kind.switch.on_toggle",
                ]
            }
            ElementKind::ProgressBar(progress) => {
                let ProgressBar { value: _ } = progress;
                &["kind.progress_bar.value"]
            }
            ElementKind::RadioGroup(spec) => {
                let RadioSpec {
                    count: _,
                    selected: _,
                    on_select: _,
                } = spec;
                &[
                    "kind.radio_group.count",
                    "kind.radio_group.selected",
                    "kind.radio_group.on_select",
                ]
            }
            ElementKind::Radio(radio) => {
                let Radio {
                    label: _,
                    selected: _,
                } = radio;
                &["kind.radio.label", "kind.radio.selected"]
            }
            ElementKind::Slider(slider) => {
                let Slider {
                    value: _,
                    min: _,
                    max: _,
                    step: _,
                    on_change: _,
                } = slider;
                &[
                    "kind.slider.value",
                    "kind.slider.min",
                    "kind.slider.max",
                    "kind.slider.step",
                    "kind.slider.on_change",
                ]
            }
            ElementKind::Splitter(_) => &["kind.splitter.axis"],
            ElementKind::RichText(rich) => {
                let RichText {
                    text: _,
                    runs: _,
                    selectable: _,
                } = rich;
                &[
                    "kind.rich_text.text",
                    "kind.rich_text.runs",
                    "kind.rich_text.selectable",
                ]
            }
            ElementKind::Checkbox(checkbox) => {
                let Checkbox {
                    label: _,
                    state: _,
                    on_toggle: _,
                } = checkbox;
                &[
                    "kind.checkbox.label",
                    "kind.checkbox.state",
                    "kind.checkbox.on_toggle",
                ]
            }
            ElementKind::Dock(parts) => {
                let DockParts {
                    cells: _,
                    min_group: _,
                    on_action: _,
                } = parts;
                &[
                    "kind.dock.cells",
                    "kind.dock.min_group",
                    "kind.dock.on_action",
                ]
            }
        }
    }

    fn style_fields(style: &StyleProps) -> [&'static str; 11] {
        let StyleProps {
            text: _,
            font_weight: _,
            font_style: _,
            color: _,
            surface: _,
            border: _,
            radius: _,
            elevation: _,
            tone: _,
            wrap: _,
            disabled: _,
        } = style;
        [
            "style.text",
            "style.font_weight",
            "style.font_style",
            "style.color",
            "style.surface",
            "style.border",
            "style.radius",
            "style.elevation",
            "style.tone",
            "style.wrap",
            "style.disabled",
        ]
    }

    fn layout_fields(layout: &LayoutProps) -> [&'static str; 10] {
        let LayoutProps {
            width: _,
            height: _,
            min: _,
            max: _,
            padding: _,
            gap: _,
            align: _,
            justify: _,
            follow_end: _,
            clip_children: _,
        } = layout;
        [
            "layout.width",
            "layout.height",
            "layout.min",
            "layout.max",
            "layout.padding",
            "layout.gap",
            "layout.align",
            "layout.justify",
            "layout.follow_end",
            "layout.clip_children",
        ]
    }

    fn interaction_fields(interaction: &InteractionProps) -> [&'static str; 4] {
        let InteractionProps {
            focusable: _,
            key_capture: _,
            cursor: _,
            focus_ring_hidden: _,
        } = interaction;
        [
            "interaction.focusable",
            "interaction.key_capture",
            "interaction.cursor",
            "interaction.focus_ring_hidden",
        ]
    }

    fn state_fields(state: &WidgetState) -> [&'static str; 15] {
        let WidgetState {
            scroll_offset: _,
            hovered: _,
            pressed: _,
            focused: _,
            hover_part: _,
            edit: _,
            text_scroll_x: _,
            active_item: _,
            text_scroll_y: _,
            area_caret: _,
            split_sizes: _,
            drop_preview: _,
            focus_visible: _,
            rich_text: _,
            end: _,
        } = state;
        [
            "state.scroll_offset",
            "state.hovered",
            "state.pressed",
            "state.focused",
            "state.hover_part",
            "state.edit",
            "state.text_scroll_x",
            "state.active_item",
            "state.text_scroll_y",
            "state.area_caret",
            "state.split_sizes",
            "state.drop_preview",
            "state.focus_visible",
            "state.rich_text",
            "state.end",
        ]
    }

    /// Phần tử gốc của `Element` (trường riêng, đã có người gác ở `components::tests`) và những gì nằm ngoài
    /// destructuring: tag, khoá, danh sách con, cờ padding.
    const ELEMENT_FIELDS: [&str; 5] = [
        "element.tag",
        "element.key",
        "element.children.add",
        "element.children.order",
        "element.padding_set",
    ];

    fn element_rows() -> Vec<Row> {
        let base = || El::column(vec![Element::label("a").with_key("a")]);
        let two = || {
            El::column(vec![
                Element::label("a").with_key("a"),
                Element::label("b").with_key("b"),
            ])
        };
        let swapped = || {
            El::column(vec![
                Element::label("b").with_key("b"),
                Element::label("a").with_key("a"),
            ])
        };
        vec![
            row(
                "element.tag",
                Element::label("x"),
                unpressable_button("x"),
                STRUCTURE,
            ),
            // `tag` khác thì không xét thuộc tính khác: vẫn chỉ `STRUCTURE`.
            row(
                "element.tag",
                Element::panel(vec![]),
                Element::row(vec![])
                    .width(Length::Fixed(3.0))
                    .color(ColorRole::Primary),
                STRUCTURE,
            ),
            // `key` khác ở cùng id: không phân loại (id khác), nên không bit.
            row(
                "element.key",
                Element::label("x"),
                Element::label("x").with_key("k"),
                NONE,
            ),
            row(
                "element.key",
                Element::label("x").with_key("k1"),
                Element::label("x").with_key("k2"),
                NONE,
            ),
            row("element.children.add", base(), two(), STRUCTURE),
            row("element.children.add", two(), base(), STRUCTURE),
            row(
                "element.children.add",
                El::column(vec![Element::label("a")]),
                El::column(vec![Element::label("a"), Element::label("b")]),
                STRUCTURE,
            ),
            row("element.children.order", two(), swapped(), STRUCTURE),
            row(
                "element.children.order",
                El::column(vec![Element::label("a").with_key("a"), Element::label("b")]),
                El::column(vec![Element::label("b"), Element::label("a").with_key("a")]),
                STRUCTURE,
            ),
            // So nông: con đổi thuộc tính hoặc đổi loại tại cùng id là việc của chính con, không phải của cha.
            row(
                "element.children.add",
                El::column(vec![Element::label("a").with_key("a")]),
                El::column(vec![
                    Element::label("zzz")
                        .with_key("a")
                        .color(ColorRole::Primary),
                ]),
                NONE,
            ),
            row(
                "element.children.add",
                El::column(vec![Element::label("a")]),
                El::column(vec![Element::panel(vec![])]),
                NONE,
            ),
            // Cháu đổi (không đệ quy).
            row(
                "element.children.add",
                El::column(vec![El::row(vec![Element::label("a")])]),
                El::column(vec![El::row(vec![
                    Element::label("a"),
                    Element::label("b"),
                ])]),
                NONE,
            ),
            row(
                "element.padding_set",
                El::panel(vec![]),
                El::panel(vec![]).padding(Insets::ZERO),
                LAYOUT,
            ),
        ]
    }

    fn kind_rows() -> Vec<Row> {
        vec![
            row(
                "kind.label.text",
                Element::label("a"),
                Element::label("b"),
                LAYOUT | PAINT,
            ),
            row(
                "kind.label.text",
                Element::label("a"),
                Element::label(""),
                LAYOUT | PAINT,
            ),
            row(
                "kind.button.label",
                Element::button("a", Msg::A),
                Element::button("b", Msg::A),
                LAYOUT | PAINT,
            ),
            row(
                "kind.button.on_press",
                Element::button("a", Msg::A),
                unpressable_button("a"),
                PAINT,
            ),
            row(
                "kind.button.on_press",
                unpressable_button("a"),
                Element::button("a", Msg::A),
                PAINT,
            ),
            // Giá trị `Msg` khác: không bit nào.
            row(
                "kind.button.on_press",
                Element::button("a", Msg::A),
                Element::button("a", Msg::B),
                NONE,
            ),
            // Canvas: chỉ `paint_key` và `focusable` hiệu lực cho bit; closure, con trỏ, phím giữ và vùng IME thì không.
            row(
                "kind.canvas.paint_key",
                Element::canvas(canvas()),
                Element::canvas(canvas().paint_key(1)),
                PAINT,
            ),
            row(
                "kind.canvas.paint_key",
                Element::canvas(canvas().paint_key(1)),
                Element::canvas(canvas().paint_key(2)),
                PAINT,
            ),
            row(
                "kind.canvas.focusable",
                Element::canvas(canvas()),
                Element::canvas(canvas().focusable(true)),
                PAINT,
            ),
            // Mặc định theo `on_event`: thêm bộ nhận làm canvas nhận focus nên đổi hiệu lực.
            row(
                "kind.canvas.on_event",
                Element::canvas(canvas()),
                Element::canvas(canvas().on_event(|_| None)),
                PAINT,
            ),
            // `focusable` tường minh đã chốt hiệu lực: thêm bộ nhận không đổi gì.
            row(
                "kind.canvas.on_event",
                Element::canvas(canvas().focusable(true)),
                Element::canvas(canvas().focusable(true).on_event(|_| Some(Msg::A))),
                NONE,
            ),
            // Closure khác (painter hay bộ nhận): không bit nào (QĐ-6.1: Callback mới không kích hoạt painter).
            row(
                "kind.canvas.painter",
                Element::canvas(canvas()),
                Element::canvas(canvas()),
                NONE,
            ),
            row(
                "kind.canvas.on_event",
                Element::canvas(canvas().on_event(|_| Some(Msg::A))),
                Element::canvas(canvas().on_event(|_| Some(Msg::B))),
                NONE,
            ),
            row(
                "kind.canvas.cursor",
                Element::canvas(canvas()),
                Element::canvas(canvas().cursor(CursorIcon::Text)),
                NONE,
            ),
            // Phím giữ chỉ dùng khi định tuyến phím (như `InteractionProps.key_capture`).
            row(
                "kind.canvas.key_capture",
                Element::canvas(canvas()),
                Element::canvas(canvas().key_capture(KeyCapture::ALL)),
                NONE,
            ),
            row(
                "kind.canvas.key_capture",
                Element::canvas(canvas().key_capture(KeyCapture::NONE.with_tab(true))),
                Element::canvas(canvas().key_capture(KeyCapture::NONE.with_arrows(true))),
                NONE,
            ),
            row(
                "kind.canvas.ime_area",
                Element::canvas(canvas()),
                Element::canvas(
                    canvas().ime_cursor_area(Rect::new(Point::new(1.0, 2.0), Size::new(3.0, 4.0))),
                ),
                NONE,
            ),
            // Cả chữ lẫn `on_press` đổi thì hợp hai bit.
            row(
                "kind.button.on_press",
                Element::button("a", Msg::A),
                unpressable_button("b"),
                LAYOUT | PAINT,
            ),
            row(
                "kind.modal.placement",
                modal(Placement::Center, true),
                modal(Placement::TopCenter { offset: 40.0 }, true),
                LAYOUT,
            ),
            row(
                "kind.modal.placement",
                modal(Placement::TopCenter { offset: 40.0 }, true),
                modal(Placement::TopCenter { offset: 41.0 }, true),
                LAYOUT,
            ),
            row(
                "kind.modal.scrim",
                modal(Placement::Center, true),
                modal(Placement::Center, false),
                PAINT,
            ),
            // `on_dismiss` (có/không, hoặc giá trị `Msg` khác) và `initial_focus` chỉ dùng khi nhấp scrim, Esc hoặc lúc modal mở.
            row(
                "kind.modal.on_dismiss",
                modal_with(|m| m),
                modal_with(|m| m.on_dismiss(Msg::A)),
                NONE,
            ),
            row(
                "kind.modal.on_dismiss",
                modal_with(|m| m.on_dismiss(Msg::A)),
                modal_with(|m| m.on_dismiss(Msg::B)),
                NONE,
            ),
            row(
                "kind.modal.initial_focus",
                modal_with(|m| m),
                modal_with(|m| m.initial_focus("ok")),
                NONE,
            ),
            row(
                "kind.modal.initial_focus",
                modal_with(|m| m.initial_focus("ok")),
                modal_with(|m| m.initial_focus("cancel")),
                NONE,
            ),
            // Ô nhiều dòng: chữ vẽ đổi là `PAINT`; số đoạn (kẹp vào số dòng) đổi là `LAYOUT`; closure thì không bit.
            row(
                "kind.text_area.value",
                text_area(|t| t),
                Element::text_area(TextArea::new("khác", |_| Msg::A)),
                PAINT,
            ),
            row(
                "kind.text_area.value",
                text_area(|t| t.rows(1, 5)),
                Element::text_area(TextArea::new("v\nw", |_| Msg::A).rows(1, 5)),
                LAYOUT | PAINT,
            ),
            // `\r\n` và `\n` cho cùng chữ hiển thị: không bit nào.
            row(
                "kind.text_area.value",
                Element::text_area(TextArea::new("a\nb", |_| Msg::A)),
                Element::text_area(TextArea::new("a\r\nb", |_| Msg::A)),
                NONE,
            ),
            row(
                "kind.text_area.on_change",
                text_area(|t| t),
                text_area(|t| t),
                NONE,
            ),
            row(
                "kind.text_area.on_submit",
                text_area(|t| t),
                text_area(|t| t.on_submit(Msg::A)),
                NONE,
            ),
            row(
                "kind.text_area.placeholder",
                text_area(|t| t),
                text_area(|t| t.placeholder("Ghi chú")),
                PAINT,
            ),
            row(
                "kind.text_area.wrap",
                text_area(|t| t),
                text_area(|t| t.wrap(crate::widgets::text_area::Wrap::None)),
                PAINT,
            ),
            row(
                "kind.text_area.min_rows",
                text_area(|t| t),
                text_area(|t| t.rows(5, 8)),
                LAYOUT,
            ),
            row(
                "kind.text_area.max_rows",
                text_area(|t| t.rows(1, 1)),
                text_area(|t| t.rows(1, 2)),
                NONE,
            ),
            row(
                "kind.text_area.max_bytes",
                text_area(|t| t),
                text_area(|t| t.max_bytes(0)),
                NONE,
            ),
            // Ô nhập văn bản: chữ vẽ đổi là `PAINT` (bề rộng ô không theo chữ); closure, phím giữ, giới hạn thì không bit.
            row(
                "kind.text_input.value",
                text_input(|t| t),
                Element::text_input(TextInput::new("khác", |_| Msg::A)),
                PAINT,
            ),
            row(
                "kind.text_input.value",
                text_input(|t| t),
                Element::text_input(TextInput::new("", |_| Msg::A)),
                PAINT,
            ),
            row(
                "kind.text_input.placeholder",
                text_input(|t| t),
                text_input(|t| t.placeholder("Tên")),
                PAINT,
            ),
            row(
                "kind.text_input.on_change",
                text_input(|t| t),
                text_input(|t| t),
                NONE,
            ),
            row(
                "kind.text_input.on_submit",
                text_input(|t| t),
                text_input(|t| t.on_submit(Msg::A)),
                NONE,
            ),
            row(
                "kind.text_input.on_submit",
                text_input(|t| t.on_submit(Msg::A)),
                text_input(|t| t.on_submit(Msg::B)),
                NONE,
            ),
            row(
                "kind.text_input.on_cancel",
                text_input(|t| t),
                text_input(|t| t.on_cancel(Msg::B)),
                NONE,
            ),
            // `max_len` không cắt `"v"`: chữ hiển thị không đổi, không bit nào.
            row(
                "kind.text_input.max_len",
                text_input(|t| t),
                text_input(|t| t.max_len(3)),
                NONE,
            ),
            // Codex u8b-r4: cùng `value = "abcd"`, giới hạn 2 → 3 đổi chữ hiển thị `ab` → `abc` (đường `paint` công khai
            // vẽ đúng chữ đó): `PAINT`.
            row(
                "kind.text_input.max_len",
                Element::text_input(TextInput::new("abcd", |_| Msg::A).max_len(2)),
                Element::text_input(TextInput::new("abcd", |_| Msg::A).max_len(3)),
                PAINT,
            ),
            row(
                "kind.text_input.max_len",
                Element::text_input(TextInput::new("abcd", |_| Msg::A).max_len(2)),
                Element::text_input(TextInput::new("abcd", |_| Msg::A)),
                PAINT,
            ),
            row(
                "kind.text_input.masked",
                text_input(|t| t),
                text_input(|t| t.masked(true)),
                PAINT,
            ),
            // Hai mật khẩu khác nhau cùng số grapheme vẽ như nhau: không bit nào.
            row(
                "kind.text_input.masked",
                Element::text_input(TextInput::new("ab", |_| Msg::A).masked(true)),
                Element::text_input(TextInput::new("é👩", |_| Msg::A).masked(true)),
                NONE,
            ),
            // Giá trị khác mà chữ hiển thị như nhau (ký tự điều khiển bị loại): không bit nào.
            row(
                "kind.text_input.value",
                Element::text_input(TextInput::new("ab", |_| Msg::A)),
                Element::text_input(TextInput::new("a\nb", |_| Msg::A)),
                NONE,
            ),
        ]
    }

    fn with_tab(f: impl FnOnce(Tab<Msg>) -> Tab<Msg>) -> El {
        let tab = Tab::new("a", "A", Msg::A).closable(Msg::B);
        tab_bar_el(TabBar::new(vec![f(tab), Tab::new("b", "B", Msg::A)]).selected("b"))
    }

    fn badge(icon: Icon, color: ColorRole) -> StatusBadge {
        StatusBadge::new(icon, color, "đang chạy")
    }

    fn tab_bar_rows() -> Vec<Row> {
        let base = || tab_bar_el(tab_bar(&["a", "b"]).selected("a"));
        let tab_row = |field, f: fn(Tab<Msg>) -> Tab<Msg>, expect| {
            row(field, with_tab(|t| t), with_tab(f), expect)
        };
        let with_badge = |b: StatusBadge| with_tab(move |t| t.status(b));
        vec![
            // Số tab, khoá, thứ tự: hình học bên trong node đổi.
            row(
                "kind.tab_bar.tabs.count",
                base(),
                tab_bar_el(tab_bar(&["a", "b", "c"]).selected("a")),
                LAYOUT | PAINT,
            ),
            row(
                "kind.tab_bar.tabs.count",
                tab_bar_el(tab_bar(&["a", "b", "c"]).selected("a")),
                base(),
                LAYOUT | PAINT,
            ),
            row(
                "tab.key",
                base(),
                tab_bar_el(tab_bar(&["a", "z"]).selected("a")),
                LAYOUT | PAINT,
            ),
            row(
                "tab.key",
                base(),
                tab_bar_el(tab_bar(&["b", "a"]).selected("a")),
                LAYOUT | PAINT,
            ),
            row(
                "kind.tab_bar.selected",
                base(),
                tab_bar_el(tab_bar(&["a", "b"]).selected("b")),
                PAINT,
            ),
            row(
                "kind.tab_bar.selected",
                base(),
                tab_bar_el(tab_bar(&["a", "b"])),
                PAINT,
            ),
            row(
                "kind.tab_bar.min_width",
                base(),
                tab_bar_el(tab_bar(&["a", "b"]).selected("a").tab_width(120.0, 220.0)),
                LAYOUT | PAINT,
            ),
            row(
                "kind.tab_bar.max_width",
                base(),
                tab_bar_el(tab_bar(&["a", "b"]).selected("a").tab_width(96.0, 300.0)),
                LAYOUT | PAINT,
            ),
            tab_row(
                "tab.label",
                |t| Tab {
                    label: "Khác".to_owned(),
                    ..t
                },
                PAINT,
            ),
            // `on_select`: giá trị `Msg` khác thì không bit nào.
            tab_row(
                "tab.on_select",
                |t| Tab {
                    on_select: Msg::B,
                    ..t
                },
                NONE,
            ),
            // `on_close`: `Some` ↔ `None` là `PAINT`; giá trị khác thì không bit nào.
            tab_row(
                "tab.on_close",
                |t| Tab {
                    on_close: None,
                    ..t
                },
                PAINT,
            ),
            tab_row(
                "tab.on_close",
                |t| Tab {
                    on_close: Some(Msg::A),
                    ..t
                },
                NONE,
            ),
            row(
                "tab.on_close",
                with_tab(|t| Tab {
                    on_close: None,
                    ..t
                }),
                with_tab(|t| t),
                PAINT,
            ),
            // Huy hiệu: mỗi trường là `PAINT`, thêm/bớt huy hiệu cũng vậy.
            row(
                "tab.status",
                with_tab(|t| t),
                with_badge(badge(Icon::StatusWorking, ColorRole::Success)),
                PAINT,
            ),
            row(
                "tab.status.icon",
                with_badge(badge(Icon::StatusWorking, ColorRole::Success)),
                with_badge(badge(Icon::StatusError, ColorRole::Success)),
                PAINT,
            ),
            row(
                "tab.status.color",
                with_badge(badge(Icon::StatusWorking, ColorRole::Success)),
                with_badge(badge(Icon::StatusWorking, ColorRole::Error)),
                PAINT,
            ),
            row(
                "tab.status.text",
                with_badge(badge(Icon::StatusWorking, ColorRole::Success)),
                with_badge(badge(Icon::StatusWorking, ColorRole::Success).text("!")),
                PAINT,
            ),
            row(
                "tab.status.label",
                with_badge(badge(Icon::StatusWorking, ColorRole::Success)),
                with_badge(StatusBadge::new(
                    Icon::StatusWorking,
                    ColorRole::Success,
                    "khác",
                )),
                PAINT,
            ),
            // Giá trị `Msg` khác ở **mọi** tab (không chỉ một tab như các hàng trên): vẫn không bit nào.
            row(
                "tab.on_select",
                base(),
                tab_bar_el(
                    TabBar::new(vec![
                        Tab::new("a", "Tab a", Msg::B).closable(Msg::B),
                        Tab::new("b", "Tab b", Msg::B).closable(Msg::B),
                    ])
                    .selected("a"),
                ),
                NONE,
            ),
            row(
                "tab.on_close",
                base(),
                tab_bar_el(
                    TabBar::new(vec![
                        Tab::new("a", "Tab a", Msg::A).closable(Msg::A),
                        Tab::new("b", "Tab b", Msg::A).closable(Msg::A),
                    ])
                    .selected("a"),
                ),
                NONE,
            ),
        ]
    }

    fn style_rows() -> Vec<Row> {
        let base = || Element::label("x");
        vec![
            row(
                "style.text",
                base(),
                base().text_role(TextRole::Title),
                LAYOUT | PAINT,
            ),
            row(
                "style.font_weight",
                base(),
                base().font_weight(FontWeight::BOLD),
                LAYOUT | PAINT,
            ),
            row(
                "style.font_weight",
                Element::button("x", Msg::A).font_weight(FontWeight::MEDIUM),
                Element::button("x", Msg::A).font_weight(FontWeight::BOLD),
                LAYOUT | PAINT,
            ),
            row(
                "style.font_style",
                base(),
                base().font_style(FontStyle::Italic),
                LAYOUT | PAINT,
            ),
            row(
                "style.font_style",
                base().font_style(FontStyle::Italic),
                base().font_style(FontStyle::Oblique),
                LAYOUT | PAINT,
            ),
            row("style.wrap", base(), base().wrap(true), LAYOUT | PAINT),
            row(
                "style.color",
                base(),
                base().color(ColorRole::Primary),
                PAINT,
            ),
            row(
                "style.color",
                base().color(ColorRole::Primary),
                base().color(ColorRole::Error),
                PAINT,
            ),
            row(
                "style.surface",
                base(),
                base().surface(SurfaceRole::Primary),
                PAINT,
            ),
            row(
                "style.border",
                base(),
                base().border(BorderRole::Outline),
                PAINT,
            ),
            row("style.radius", base(), base().radius(4.0), PAINT),
            row(
                "style.radius",
                base().radius(4.0),
                base().radius(5.0),
                PAINT,
            ),
            row(
                "style.elevation",
                base(),
                base().elevation(Elevation::Low),
                PAINT,
            ),
            row("style.tone", base(), base().tone(Tone::Danger), PAINT),
            row("style.disabled", base(), base().disabled(true), PAINT),
            // Ô nhập văn bản: màu chữ, con trỏ, vùng chọn, viền theo nền hiệu lực và `color`, nên đổi `surface`/`color`
            // của chính ô phải có `PAINT` như `Label` (sửa r1 của U8b).
            row(
                "style.color",
                text_input(|t| t),
                text_input(|t| t).color(ColorRole::Error),
                PAINT,
            ),
            row(
                "style.color",
                text_input(|t| t).color(ColorRole::Primary),
                text_input(|t| t).color(ColorRole::Error),
                PAINT,
            ),
            row(
                "style.surface",
                text_input(|t| t),
                text_input(|t| t).surface(SurfaceRole::Primary),
                PAINT,
            ),
            row(
                "style.surface",
                text_input(|t| t).surface(SurfaceRole::Primary),
                text_input(|t| t).surface(SurfaceRole::Surface),
                PAINT,
            ),
        ]
    }

    fn layout_rows() -> Vec<Row> {
        let base = || El::column(vec![]);
        vec![
            row(
                "layout.width",
                base(),
                base().width(Length::Fixed(10.0)),
                LAYOUT,
            ),
            row(
                "layout.width",
                base().width(Length::Fill(1.0)),
                base().width(Length::Fill(2.0)),
                LAYOUT,
            ),
            row(
                "layout.height",
                base(),
                base().height(Length::Fill(1.0)),
                LAYOUT,
            ),
            row(
                "layout.min",
                base(),
                base().min_size(Size::new(1.0, 1.0)),
                LAYOUT,
            ),
            row(
                "layout.max",
                base(),
                base().max_size(Size::new(100.0, 100.0)),
                LAYOUT,
            ),
            row(
                "layout.padding",
                base().padding(Insets::symmetric(1.0, 1.0)),
                base().padding(Insets::symmetric(1.0, 2.0)),
                LAYOUT,
            ),
            row("layout.gap", base(), base().gap(2.0), LAYOUT),
            row("layout.align", base(), base().align(Align::Center), LAYOUT),
            row(
                "layout.justify",
                base(),
                base().justify(Justify::End),
                LAYOUT,
            ),
            row(
                "layout.clip_children",
                base(),
                base().clip_children(true),
                LAYOUT,
            ),
            row(
                "layout.follow_end",
                El::scroll_view(vec![]),
                El::scroll_view(vec![]).follow_end(true),
                LAYOUT,
            ),
        ]
    }

    /// `InteractionProps`: `layout`/`paint` chỉ đọc `focus_ring_hidden`, nên các trường khác không bit (hệ quả đi qua
    /// `WidgetState`).
    fn interaction_rows() -> Vec<Row> {
        let label = || Element::label("x");
        let button = || Element::button("x", Msg::A);
        vec![
            row(
                "interaction.focusable",
                label(),
                label().focusable(true),
                NONE,
            ),
            row(
                "interaction.focusable",
                button(),
                button().focusable(false),
                NONE,
            ),
            row(
                "interaction.key_capture",
                label(),
                label().key_capture(KeyCapture::ALL),
                NONE,
            ),
            row(
                "interaction.key_capture",
                label().key_capture(KeyCapture::NONE.with_tab(true)),
                label().key_capture(KeyCapture::NONE.with_arrows(true)),
                NONE,
            ),
            row(
                "interaction.cursor",
                label(),
                label().cursor_icon(CursorIcon::Text),
                NONE,
            ),
            row(
                "interaction.cursor",
                button().cursor_icon(CursorIcon::Pointer),
                button().cursor_icon(CursorIcon::Text),
                NONE,
            ),
            // Vòng focus của phần tử: `paint` đọc thẳng. Nút đi đường tắt `unchanged_common`, canvas đi đường đầy đủ.
            row(
                "interaction.focus_ring_hidden",
                button(),
                button().focus_ring(false),
                PAINT,
            ),
            row(
                "interaction.focus_ring_hidden",
                Element::slider(Slider::new(0.5, |_| Msg::A)).focus_ring(false),
                Element::slider(Slider::new(0.5, |_| Msg::A)),
                PAINT,
            ),
            // Đổi tương tác cùng một thuộc tính vẽ: chỉ bit của thuộc tính vẽ.
            row(
                "interaction.focusable",
                label(),
                label().focusable(true).color(ColorRole::Primary),
                PAINT,
            ),
        ]
    }

    // -----------------------------------------------------------------------------------------
    // Danh sách (U-LIST)
    // -----------------------------------------------------------------------------------------

    fn header_entry() -> ListEntry<Msg> {
        ListEntry::Header(ListHeader {
            key: crate::id::Key::new("h"),
            title: "Nhóm".to_owned(),
            collapsed: false,
            on_toggle: Some(Msg::A),
        })
    }

    fn item_entry(key: &str) -> ListEntry<Msg> {
        ListEntry::Item {
            item: ListItem::new(key, "Mục", Msg::A),
            grouped: false,
        }
    }

    fn list_entry_el(entry: ListEntry<Msg>) -> El {
        Element::new(ElementKind::ListEntry(entry))
    }

    fn cells_entry(f: impl FnOnce(TableRow<Msg>) -> TableRow<Msg>) -> ListEntry<Msg> {
        ListEntry::Cells(f(TableRow::new("a", ["x", "y"], Msg::A)))
    }

    fn menu_entry(
        label: &str,
        on_select: Msg,
        f: impl FnOnce(MenuItem<Msg>) -> MenuItem<Msg>,
    ) -> El {
        list_entry_el(ListEntry::Menu(f(MenuItem::new("a", label, on_select))))
    }

    fn menu_rows() -> Vec<Row> {
        let plain = || menu_entry("x", Msg::A, |i| i);
        let separator = || list_entry_el(ListEntry::Separator(crate::id::Key::new("a")));
        vec![
            row(
                "list.menu.label",
                plain(),
                menu_entry("y", Msg::A, |i| i),
                LAYOUT | PAINT,
            ),
            row(
                "list.menu.selected",
                plain(),
                menu_entry("x", Msg::A, |i| i.selected(true)),
                PAINT,
            ),
            row(
                "list.menu.on_select",
                plain(),
                menu_entry("x", Msg::B, |i| i),
                NONE,
            ),
            row(
                "list.menu.enabled",
                plain(),
                menu_entry("x", Msg::A, |i| i.enabled(false)),
                NONE,
            ),
            // Đổi loại hàng cùng khoá.
            row("list.menu.label", plain(), separator(), LAYOUT | PAINT),
            row(
                "list.menu.label",
                list_entry_el(item_entry("a")),
                separator(),
                LAYOUT | PAINT,
            ),
        ]
    }

    fn list_view(collapsed: bool) -> crate::widgets::list::ListView<Msg> {
        use crate::widgets::list::{ListSection, ListView};
        ListView::new(vec![
            ListSection::new(
                "s",
                vec![
                    ListItem::new("a", "A", Msg::A),
                    ListItem::new("b", "B", Msg::A),
                ],
            )
            .title("Nhóm")
            .collapsed(collapsed)
            .on_toggle(Msg::B),
        ])
    }

    /// Hàng của danh sách: mọi trường nhìn thấy được cho `PAINT` (không bao giờ `LAYOUT`: hàng cao cố định); thông điệp
    /// không cho bit nào.
    fn list_rows() -> Vec<Row> {
        let item = |f: fn(ListItem<Msg>) -> ListItem<Msg>| {
            list_entry_el(ListEntry::Item {
                item: f(ListItem::new("a", "Mục", Msg::A)),
                grouped: false,
            })
        };
        let header = |f: fn(ListHeader<Msg>) -> ListHeader<Msg>| {
            list_entry_el(ListEntry::Header(f(match header_entry() {
                ListEntry::Header(h) => h,
                _ => unreachable!(),
            })))
        };
        vec![
            row(
                "list.header.title",
                header(|h| h),
                header(|h| ListHeader {
                    title: "Khác".to_owned(),
                    ..h
                }),
                PAINT,
            ),
            row(
                "list.header.collapsed",
                header(|h| h),
                header(|h| ListHeader {
                    collapsed: true,
                    ..h
                }),
                PAINT,
            ),
            row(
                "list.header.on_toggle",
                header(|h| h),
                header(|h| ListHeader {
                    on_toggle: Some(Msg::B),
                    ..h
                }),
                NONE,
            ),
            row(
                "list.header.on_toggle",
                header(|h| h),
                header(|h| ListHeader {
                    on_toggle: None,
                    ..h
                }),
                NONE,
            ),
            row(
                "list.item.primary",
                item(|i| i),
                item(|i| ListItem {
                    primary: "Khác".to_owned(),
                    ..i
                }),
                PAINT,
            ),
            row(
                "list.item.secondary",
                item(|i| i),
                item(|i| i.secondary("phụ")),
                PAINT,
            ),
            row(
                "list.item.leading",
                item(|i| i),
                item(|i| i.leading(badge(Icon::StatusWorking, ColorRole::Success))),
                PAINT,
            ),
            row(
                "list.item.leading",
                item(|i| i.leading(badge(Icon::StatusWorking, ColorRole::Success))),
                item(|i| i.leading(badge(Icon::StatusError, ColorRole::Success))),
                PAINT,
            ),
            row(
                "list.item.trailing",
                item(|i| i),
                item(|i| i.trailing("3")),
                PAINT,
            ),
            row(
                "list.item.selected",
                item(|i| i),
                item(|i| i.selected(true)),
                PAINT,
            ),
            row(
                "list.item.on_select",
                item(|i| i),
                item(|i| ListItem {
                    on_select: Msg::B,
                    ..i
                }),
                NONE,
            ),
            row(
                "list.item.on_activate",
                item(|i| i),
                item(|i| i.on_activate(Msg::B)),
                NONE,
            ),
            row(
                "list.item.on_context_menu",
                item(|i| i),
                item(|i| i.on_context_menu(|_| Msg::B)),
                NONE,
            ),
            row(
                "list.item.grouped",
                list_entry_el(item_entry("a")),
                list_entry_el(ListEntry::Item {
                    item: ListItem::new("a", "Mục", Msg::A),
                    grouped: true,
                }),
                PAINT,
            ),
            row(
                "list.cells.cells",
                list_entry_el(cells_entry(|r| r)),
                list_entry_el(ListEntry::Cells(TableRow::new("a", ["x", "z"], Msg::A))),
                PAINT,
            ),
            row(
                "list.cells.selected",
                list_entry_el(cells_entry(|r| r)),
                list_entry_el(cells_entry(|r| r.selected(true))),
                PAINT,
            ),
            row(
                "list.cells.on_select",
                list_entry_el(cells_entry(|r| r)),
                list_entry_el(ListEntry::Cells(TableRow::new("a", ["x", "y"], Msg::B))),
                NONE,
            ),
            row(
                "list.cells.on_activate",
                list_entry_el(cells_entry(|r| r)),
                list_entry_el(cells_entry(|r| r.on_activate(Msg::B))),
                NONE,
            ),
            row(
                "list.cells.on_context_menu",
                list_entry_el(cells_entry(|r| r)),
                list_entry_el(cells_entry(|r| r.on_context_menu(|_| Msg::B))),
                NONE,
            ),
            row(
                "list.cells.slots",
                list_entry_el(cells_entry(|r| r)),
                list_entry_el(cells_entry(|r| r.widget(1, Element::label("w")))),
                PAINT,
            ),
            // Chỉ còn khác rỗng ở hàng chưa qua `widgets::list::entry`: widget trong cây là con của hàng, tự phân loại.
            row(
                "list.cells.widgets",
                list_entry_el(cells_entry(|r| r.widget(1, Element::label("v")))),
                list_entry_el(cells_entry(|r| r.widget(1, Element::label("w")))),
                NONE,
            ),
            // Đổi loại hàng cùng khoá.
            row(
                "list.cells.cells",
                list_entry_el(item_entry("a")),
                list_entry_el(cells_entry(|r| r)),
                PAINT,
            ),
        ]
    }

    /// Hai ô: ô đầu `size` dp với `min`, ô sau chia phần còn lại.
    fn split(axis: SplitAxis, size: f32, min: f32, live: bool) -> El {
        use crate::widgets::split::{Pane, SplitPane};
        let panes = vec![
            Pane::fixed(Element::label("a"), size).min(min),
            Pane::fill(Element::label("b"), 1.0),
        ];
        let split = match axis {
            SplitAxis::Row => SplitPane::row(panes, |_| Msg::A),
            SplitAxis::Column => SplitPane::column(panes, |_| Msg::A),
        };
        Element::split_pane(split.live(live))
    }

    fn split_rows() -> Vec<Row> {
        let base = || split(SplitAxis::Row, 100.0, 48.0, false);
        let bar = |axis| Element::new(ElementKind::Splitter(axis));
        vec![
            row(
                "kind.split_pane.axis",
                base(),
                split(SplitAxis::Column, 100.0, 48.0, false),
                LAYOUT,
            ),
            row(
                "kind.split_pane.panes",
                base(),
                split(SplitAxis::Row, 120.0, 48.0, false),
                LAYOUT,
            ),
            row(
                "kind.split_pane.panes",
                base(),
                split(SplitAxis::Row, 100.0, 60.0, false),
                LAYOUT,
            ),
            // `base()` tạo closure mới mỗi lần gọi.
            row("kind.split_pane.on_resize", base(), base(), NONE),
            row(
                "kind.split_pane.live",
                base(),
                split(SplitAxis::Row, 100.0, 48.0, true),
                NONE,
            ),
            row(
                "kind.splitter.axis",
                bar(SplitAxis::Row),
                bar(SplitAxis::Column),
                PAINT,
            ),
        ]
    }

    /// Hai nhóm cạnh nhau, ô đầu chiếm `ratio`, nhóm rộng ít nhất `min`.
    fn dock(ratio: f32, min: f32) -> El {
        use crate::widgets::dock::{Dock, DockSpec, DockTab, DockTree, SplitAxis};
        let group = |key: &str| {
            Box::new(DockSpec::Tabs {
                panels: vec![key.into()],
                active: 0,
            })
        };
        let spec = DockSpec::Split {
            axis: SplitAxis::Row,
            ratio,
            first: group("a"),
            second: group("b"),
        };
        let tree = DockTree::from_spec(spec).expect("bố cục");
        let tab = |_: &crate::id::Key| DockTab::new("x");
        let dock = Dock::new(&tree, tab, |_| Element::label("x"), |_| Msg::A);
        Element::dock(dock.min_group(Size::new(min, 100.0)))
    }

    fn dock_rows() -> Vec<Row> {
        let base = || dock(0.5, 120.0);
        vec![
            row("kind.dock.cells", base(), dock(0.6, 120.0), LAYOUT),
            row("kind.dock.min_group", base(), dock(0.5, 130.0), LAYOUT),
            // `base()` tạo closure mới mỗi lần gọi.
            row("kind.dock.on_action", base(), base(), NONE),
        ]
    }

    fn virtual_list_rows() -> Vec<Row> {
        let base = || virtual_list(|l| l);
        vec![
            row(
                "virtual_list.total",
                base(),
                virtual_rows(11, 28.0, |l| l),
                LAYOUT | PAINT,
            ),
            row(
                "virtual_list.row_height",
                base(),
                virtual_rows(10, 32.0, |l| l),
                LAYOUT | PAINT,
            ),
            // `base()` tạo hai closure mới mỗi lần gọi: cặp này khác địa chỉ ở cả `key_of` và `row`.
            row("virtual_list.key_of", base(), base(), NONE),
            row("virtual_list.row", base(), base(), NONE),
            row(
                "virtual_list.overscan",
                base(),
                virtual_list(|l| l.overscan(9)),
                NONE,
            ),
            row(
                "virtual_list.first_selected",
                base(),
                virtual_list(|l| l.first_selected(Some(3))),
                NONE,
            ),
            row(
                "virtual_list.index_of",
                base(),
                virtual_list(|l| l.index_of(|_| Some(0))),
                NONE,
            ),
        ]
    }

    #[test]
    fn classify_ignores_row_closures_and_marks_total_change_layout() {
        let base = || virtual_list(|l| l);
        assert_ne!(base(), base(), "closure mới: hai phần tử khác nhau");
        assert_eq!(classify(&base(), &base()), NONE);
        assert_eq!(
            classify(&base(), &virtual_rows(9, 28.0, |l| l)),
            LAYOUT | PAINT
        );
        // Hàng dựng thêm hay bớt là con thêm hay bớt: `STRUCTURE` trên danh sách.
        let filled = base().with_child(list_entry_el(item_entry("k0")).with_key("k0"));
        assert_eq!(classify(&base(), &filled), STRUCTURE);
    }

    #[test]
    fn a_list_row_never_asks_for_layout() {
        for r in list_rows() {
            assert!(
                !classify(&r.old, &r.new).intersects(LAYOUT),
                "hàng `{}` cao cố định nên không được cho LAYOUT",
                r.field
            );
        }
    }

    #[test]
    fn swapping_a_header_for_an_item_is_a_paint_only_change() {
        assert_eq!(
            classify(
                &list_entry_el(header_entry()),
                &list_entry_el(item_entry("h"))
            ),
            PAINT
        );
        assert_eq!(
            classify(
                &list_entry_el(item_entry("h")),
                &list_entry_el(header_entry())
            ),
            PAINT
        );
    }

    #[test]
    fn collapsing_a_section_is_structure_on_the_list_and_paint_on_its_header() {
        let open = Element::list(list_view(false));
        let shut = Element::list(list_view(true));
        // Các mục biến mất: danh sách cha nhận `STRUCTURE` (con thêm, bớt).
        assert!(classify(&open, &shut).contains(STRUCTURE));
        // Tiêu đề (con đầu, cùng khoá) đổi chevron: chỉ `PAINT`.
        assert_eq!(classify(&open.children()[0], &shut.children()[0]), PAINT);
    }

    fn checkbox(label: &str, state: CheckState, on_toggle: Msg) -> El {
        Element::checkbox(Checkbox::new(label, state, on_toggle))
    }

    fn checkbox_rows() -> Vec<Row> {
        let states = [
            CheckState::Unchecked,
            CheckState::Checked,
            CheckState::Mixed,
        ];
        let mut rows = vec![
            row(
                "kind.checkbox.label",
                checkbox("a", CheckState::Checked, Msg::A),
                checkbox("b", CheckState::Checked, Msg::A),
                LAYOUT | PAINT,
            ),
            // Giá trị `Msg` khác: không bit nào.
            row(
                "kind.checkbox.on_toggle",
                checkbox("a", CheckState::Checked, Msg::A),
                checkbox("a", CheckState::Checked, Msg::B),
                NONE,
            ),
        ];
        for old in states {
            for new in states {
                rows.push(row(
                    "kind.checkbox.state",
                    checkbox("a", old, Msg::A),
                    checkbox("a", new, Msg::A),
                    if old == new { NONE } else { PAINT },
                ));
            }
        }
        rows
    }

    fn switch(label: &str, on: bool, on_toggle: Msg) -> El {
        Element::switch(Switch::new(label, on, on_toggle))
    }

    fn switch_rows() -> Vec<Row> {
        let base = || switch("a", false, Msg::A);
        vec![
            row(
                "kind.switch.label",
                base(),
                switch("b", false, Msg::A),
                LAYOUT | PAINT,
            ),
            row("kind.switch.on", base(), switch("a", true, Msg::A), PAINT),
            row("kind.switch.on", base(), base(), NONE),
            row(
                "kind.switch.on_toggle",
                base(),
                switch("a", false, Msg::B),
                NONE,
            ),
        ]
    }

    fn progress(value: f32) -> El {
        Element::progress_bar(ProgressBar::new(value))
    }

    fn progress_rows() -> Vec<Row> {
        let field = "kind.progress_bar.value";
        vec![
            row(field, progress(0.5), progress(0.25), PAINT),
            row(field, progress(0.5), progress(0.5), NONE),
            // `NaN` đã thành 0 lúc dựng, nên không làm mỗi khung đều "khác".
            row(field, progress(f32::NAN), progress(f32::NAN), NONE),
            row(field, progress(f32::NAN), progress(0.0), NONE),
            row(field, progress(1.0), progress(7.0), NONE),
        ]
    }

    fn radio_group(labels: &[&str], selected: Option<usize>) -> El {
        Element::radio_group(RadioGroup::new(labels.iter().copied(), selected, |_| {
            Msg::A
        }))
    }

    fn radio(label: &str, selected: bool) -> El {
        Element::new(ElementKind::Radio(Radio {
            label: label.into(),
            selected,
        }))
    }

    fn radio_rows() -> Vec<Row> {
        let base = || radio_group(&["a", "b"], Some(0));
        vec![
            row(
                "kind.radio_group.count",
                base(),
                radio_group(&["a", "b", "c"], Some(0)),
                STRUCTURE,
            ),
            row(
                "kind.radio_group.selected",
                base(),
                radio_group(&["a", "b"], Some(1)),
                PAINT,
            ),
            row(
                "kind.radio_group.selected",
                base(),
                radio_group(&["a", "b"], None),
                PAINT,
            ),
            // Closure mới ở mỗi lần `view`: không bit nào.
            row("kind.radio_group.on_select", base(), base(), NONE),
            row(
                "kind.radio.label",
                radio("a", false),
                radio("b", false),
                LAYOUT | PAINT,
            ),
            row(
                "kind.radio.selected",
                radio("a", false),
                radio("a", true),
                PAINT,
            ),
        ]
    }

    fn slider(value: f64, with: impl Fn(Slider<Msg>) -> Slider<Msg>) -> El {
        Element::slider(with(Slider::new(value, |_| Msg::A)))
    }

    fn rich_text_rows() -> Vec<Row> {
        let of = |runs: Vec<TextRun>| Element::rich_text(RichText::new(runs));
        let plain = || TextRun::new("ab");
        let base = || of(vec![plain(), TextRun::new("c").code()]);
        let last = |run: TextRun| of(vec![plain(), run]);
        vec![
            row(
                "kind.rich_text.text",
                base(),
                last(TextRun::new("d").code()),
                LAYOUT | PAINT,
            ),
            row(
                "kind.rich_text.runs",
                base(),
                last(TextRun::new("c").bold()),
                LAYOUT | PAINT,
            ),
            // Cùng chữ, chia đoạn ở chỗ khác.
            row(
                "kind.rich_text.runs",
                base(),
                of(vec![TextRun::new("a"), TextRun::new("bc").code()]),
                LAYOUT | PAINT,
            ),
            row(
                "kind.rich_text.runs",
                base(),
                last(TextRun::new("c").code().color(ColorRole::Error)),
                PAINT,
            ),
            row(
                "kind.rich_text.selectable",
                of(vec![plain()]),
                Element::rich_text(RichText::new([plain()]).selectable(false)),
                PAINT,
            ),
        ]
    }

    fn slider_rows() -> Vec<Row> {
        let base = || slider(0.5, |s| s);
        vec![
            row("kind.slider.value", base(), slider(0.6, |s| s), PAINT),
            // Cùng một giá trị sau khi kẹp: không bit nào.
            row(
                "kind.slider.value",
                slider(2.0, |s| s),
                slider(3.0, |s| s),
                NONE,
            ),
            row(
                "kind.slider.min",
                base(),
                slider(0.5, |s| s.range(-1.0, 1.0)),
                PAINT,
            ),
            row(
                "kind.slider.max",
                base(),
                slider(0.5, |s| s.range(0.0, 2.0)),
                PAINT,
            ),
            row(
                "kind.slider.step",
                base(),
                slider(0.5, |s| s.step(0.1)),
                NONE,
            ),
            // Closure mới ở mỗi lần `view`: không bit nào.
            row("kind.slider.on_change", base(), base(), NONE),
        ]
    }

    // Tay cầm texture không dựng được ngoài engine: đổi tay cầm ở `offscreen_changing_the_texture_handle_is_paint`.
    fn image_rows() -> Vec<Row> {
        let sized = |w, h| image_of(ImageSource::placeholder(w, h), |i| i);
        let dense = |d| image_of(ImageSource::placeholder(40, 20).density(d), |i| i);
        let base = || image(|i| i);
        let corner = |x| PixelRegion {
            x,
            y: 0,
            width: 8,
            height: 8,
        };
        vec![
            row("image.source", base(), sized(41, 20), LAYOUT | PAINT),
            row("image.source", base(), sized(40, 21), LAYOUT | PAINT),
            row("image.source", base(), dense(2.0), LAYOUT | PAINT),
            row(
                "image.source",
                base(),
                image_of(ImageSource::placeholder(40, 20).region(corner(0)), |i| i),
                LAYOUT | PAINT,
            ),
            row(
                "image.source",
                image_of(ImageSource::placeholder(40, 20).region(corner(0)), |i| i),
                image_of(ImageSource::placeholder(40, 20).region(corner(8)), |i| i),
                LAYOUT | PAINT,
            ),
            row("image.source", base(), base(), NONE),
            row(
                "image.sampling",
                base(),
                image(|i| i.sampling(ImageSampling::Nearest)),
                PAINT,
            ),
            row(
                "image.fit",
                base(),
                image(|i| i.fit(ImageFit::Cover)),
                PAINT,
            ),
            row("image.opacity", base(), image(|i| i.opacity(0.5)), PAINT),
        ]
    }

    /// Đổi tay cầm texture chỉ cho `PAINT`; cùng tay cầm thì không bit nào.
    #[test]
    fn offscreen_changing_the_texture_handle_is_paint() {
        use crate::engine::graphics::image::DecodedImage;
        use crate::engine::offscreen::{OffscreenConfig, OffscreenRenderer};
        let config = OffscreenConfig::new().with_prefer_software(true);
        let mut renderer = match OffscreenRenderer::new(config) {
            Ok(renderer) => renderer,
            Err(crate::engine::Error::NoAdapter(why))
                if std::env::var_os("MACON_REQUIRE_GPU").is_none() =>
            {
                eprintln!("SKIPPED: không có adapter GPU ({why})");
                return;
            }
            Err(e) => panic!("{e}"),
        };
        let pixels = DecodedImage::from_rgba8(1, 1, vec![255; 4]).expect("pixels");
        let mut create = || renderer.create_texture(&pixels).expect("texture");
        let (first, second) = (create(), create());
        let of = |texture| image_of(ImageSource::new(texture, 40, 20), |i| i);
        assert_eq!(classify(&of(first), &of(second)), PAINT);
        assert_eq!(classify(&of(first), &of(first)), NONE);
        assert_eq!(classify(&image(|i| i), &of(first)), PAINT);
    }

    fn all_rows() -> Vec<Row> {
        let mut rows = element_rows();
        rows.extend(kind_rows());
        rows.extend(tab_bar_rows());
        rows.extend(list_rows());
        rows.extend(virtual_list_rows());
        rows.extend(split_rows());
        rows.extend(checkbox_rows());
        rows.extend(switch_rows());
        rows.extend(progress_rows());
        rows.extend(radio_rows());
        rows.extend(slider_rows());
        rows.extend(rich_text_rows());
        rows.extend(image_rows());
        rows.extend(dock_rows());
        rows.extend(popup_rows());
        rows.extend(menu_rows());
        rows.extend(style_rows());
        rows.extend(layout_rows());
        rows.extend(interaction_rows());
        rows
    }

    #[test]
    fn every_row_of_the_table_classifies_as_expected() {
        for r in all_rows() {
            assert_eq!(
                classify(&r.old, &r.new),
                r.expect,
                "hàng `{}`: {:?} → {:?}",
                r.field,
                r.old,
                r.new
            );
        }
    }

    #[test]
    fn classification_is_symmetric() {
        for r in all_rows() {
            assert_eq!(
                classify(&r.new, &r.old),
                r.expect,
                "hàng `{}` đảo chiều",
                r.field
            );
        }
    }

    #[test]
    fn identical_elements_classify_as_none() {
        for r in all_rows() {
            assert_eq!(classify(&r.old, &r.old.clone()), NONE, "hàng `{}`", r.field);
            assert_eq!(classify(&r.new, &r.new.clone()), NONE, "hàng `{}`", r.field);
        }
        for s in samples() {
            assert_eq!(classify(&s, &s.clone()), NONE, "{}", s.tag());
        }
    }

    /// Lối tắt `unchanged_common` so với đường đầy đủ `classify_fields` (oracle): trên mọi hàng của bảng (hai chiều,
    /// và mỗi bên với bản sao của nó), mọi cặp biến thể và các ca `NaN`, lối tắt chỉ trả `true` khi đường đầy đủ trả
    /// `NONE`, và `classify` luôn bằng đường đầy đủ. Bảng có một hàng cho mỗi trường (`table_covers_every_field`), nên
    /// lối tắt bỏ sót một trường mà nó phải so (chữ, `on_press`, khoá con, padding, layout, kiểu dáng) thì đỏ ở đây.
    #[test]
    fn the_shortcut_agrees_with_the_full_classification() {
        let check = |old: &El, new: &El, what: &str| {
            let full = classify_fields(old, new);
            if unchanged_common(old, new) {
                assert_eq!(full, NONE, "lối tắt nhận {what} là không đổi");
            }
            assert_eq!(classify(old, new), full, "{what}");
        };
        let mut pairs = Vec::new();
        for r in all_rows() {
            pairs.push((r.old.clone(), r.new.clone(), r.field));
            pairs.push((r.new.clone(), r.old.clone(), r.field));
            pairs.push((r.old.clone(), r.old, r.field));
            pairs.push((r.new.clone(), r.new, r.field));
        }
        for a in samples() {
            for b in samples() {
                pairs.push((a.clone(), b, "biến thể"));
            }
        }
        pairs.push((
            El::column(vec![]).gap(f32::NAN),
            El::column(vec![]).gap(f32::NAN),
            "NaN layout",
        ));
        pairs.push((
            El::label("x").radius(f32::NAN),
            El::label("x").radius(f32::NAN),
            "NaN kiểu dáng",
        ));
        let mut taken = 0;
        for (old, new, what) in &pairs {
            check(old, new, what);
            taken += usize::from(unchanged_common(old, new));
        }
        assert!(taken > 0, "lối tắt không được dùng lần nào");
        // Lối tắt được dùng cho cặp không đổi của đúng chín loại nó nhận (nếu không, `classify` đúng nhưng mất lợi).
        let common = [
            "label",
            "button",
            "panel",
            "row",
            "column",
            "stack",
            "scroll_view",
            "scroll_row",
            "list",
        ];
        for s in samples() {
            assert_eq!(
                unchanged_common(&s, &s.clone()),
                common.contains(&s.tag()),
                "{}",
                s.tag()
            );
        }
    }

    #[test]
    fn composite_has_no_producer() {
        for r in all_rows() {
            assert!(!r.expect.intersects(Invalidation::COMPOSITE), "{}", r.field);
            assert!(!classify(&r.old, &r.new).intersects(Invalidation::COMPOSITE));
        }
    }

    #[test]
    fn changing_the_kind_of_any_variant_is_structure_only() {
        let all = samples();
        assert_eq!(all.len(), 29, "mỗi biến thể ElementKind một mẫu");
        for (i, a) in all.iter().enumerate() {
            for (j, b) in all.iter().enumerate() {
                let expect = if i == j { NONE } else { STRUCTURE };
                assert_eq!(classify(a, b), expect, "{} → {}", a.tag(), b.tag());
            }
        }
    }

    #[test]
    fn independent_changes_combine_with_union() {
        let old = El::label("a");
        let new = El::label("a")
            .width(Length::Fixed(5.0))
            .color(ColorRole::Primary);
        assert_eq!(classify(&old, &new), LAYOUT | PAINT);
        let old = El::column(vec![Element::label("a").with_key("a")]);
        let new = El::column(vec![
            Element::label("a").with_key("a"),
            Element::label("b").with_key("b"),
        ])
        .gap(3.0)
        .surface(SurfaceRole::Primary);
        assert_eq!(classify(&old, &new), STRUCTURE | LAYOUT | PAINT);
    }

    #[test]
    fn nan_is_never_reported_as_unchanged() {
        // `NaN != NaN`: dư bit (an toàn), không bao giờ thiếu bit.
        let nan = || El::column(vec![]).gap(f32::NAN);
        assert_eq!(classify(&nan(), &nan()), LAYOUT);
        let nan = || El::label("x").radius(f32::NAN);
        assert_eq!(classify(&nan(), &nan()), PAINT);
    }

    #[test]
    fn classify_does_not_look_into_children_or_compare_child_messages() {
        let mk = |msg| El::column(vec![Element::button("a", msg)]);
        assert_eq!(classify(&mk(Msg::A), &mk(Msg::B)), NONE);
    }

    // -----------------------------------------------------------------------------------------
    // `classify_state`
    // -----------------------------------------------------------------------------------------

    /// `WidgetState` dựng bằng literal đủ trường nên thêm trường mới là lỗi biên dịch ở đây.
    fn st(scroll_offset: f32, hovered: bool, pressed: bool, focused: bool) -> WidgetState {
        WidgetState {
            scroll_offset,
            hovered,
            pressed,
            focused,
            hover_part: None,
            edit: None,
            text_scroll_x: 0.0,
            active_item: None,
            text_scroll_y: 0.0,
            area_caret: crate::widgets::text_area::AreaCaret::default(),
            split_sizes: None,
            drop_preview: None,
            focus_visible: false,
            rich_text: None,
            end: EndState::default(),
        }
    }

    /// `split_pane` đang giữ cỡ tạm.
    fn on_split(sizes: [f32; 2]) -> WidgetState {
        WidgetState {
            split_sizes: Some(sizes.into()),
            ..st(0.0, false, false, false)
        }
    }

    /// Ô nhập đang focus với state soạn thảo `edit` và độ lệch cuộn ngang `x`.
    fn editing(edit: Option<crate::text_edit::TextEditState>, x: f32) -> WidgetState {
        WidgetState {
            edit,
            text_scroll_x: x,
            ..st(0.0, false, false, true)
        }
    }

    /// Thanh tab đang hover, con trỏ ở tab `part` (hoặc ở chỗ không phải tab nếu `None`).
    fn on_tab(part: Option<usize>) -> WidgetState {
        WidgetState {
            hover_part: part,
            ..st(0.0, true, false, false)
        }
    }

    /// Danh sách có hàng hoạt động `key`.
    fn on_item(key: Option<&str>) -> WidgetState {
        WidgetState {
            active_item: key.map(crate::id::Key::new),
            ..st(0.0, false, false, false)
        }
    }

    /// `RichText` đang chọn `range` của "ab".
    fn chosen(range: std::ops::Range<usize>) -> WidgetState {
        WidgetState {
            rich_text: Some(crate::widget_state::rich_text::TextSelection {
                text: "ab".into(),
                anchor: range.start,
                caret: range.end,
            }),
            ..st(0.0, false, false, false)
        }
    }

    fn state_rows() -> Vec<(&'static str, WidgetState, WidgetState, Invalidation)> {
        let base = || st(0.0, false, false, false);
        vec![
            (
                "state.end",
                base(),
                WidgetState {
                    end: EndState {
                        away: true,
                        reported: Some(true),
                    },
                    ..base()
                },
                NONE,
            ),
            (
                "state.scroll_offset",
                base(),
                st(12.0, false, false, false),
                LAYOUT | PAINT,
            ),
            (
                "state.scroll_offset",
                st(12.0, false, false, false),
                base(),
                LAYOUT | PAINT,
            ),
            ("state.hovered", base(), st(0.0, true, false, false), PAINT),
            ("state.hovered", st(0.0, true, false, false), base(), PAINT),
            ("state.pressed", base(), st(0.0, false, true, false), PAINT),
            ("state.pressed", st(0.0, false, true, false), base(), PAINT),
            (
                "state.hovered",
                st(0.0, true, false, false),
                st(0.0, true, true, false),
                PAINT,
            ),
            // Focus chỉ đổi vòng focus (vẽ), không đổi hình học.
            ("state.focused", base(), st(0.0, false, false, true), PAINT),
            ("state.focused", st(0.0, false, false, true), base(), PAINT),
            // Vòng focus hiện hay tắt mà focus đứng yên.
            (
                "state.focus_visible",
                st(0.0, false, false, true),
                WidgetState {
                    focus_visible: true,
                    ..st(0.0, false, false, true)
                },
                PAINT,
            ),
            // Focus cùng hover/press đổi trong một lần: vẫn chỉ `PAINT`.
            (
                "state.focused",
                st(0.0, true, true, false),
                st(0.0, false, false, true),
                PAINT,
            ),
            // Focus cùng cuộn: hợp hai bit.
            (
                "state.focused",
                base(),
                st(3.0, false, false, true),
                LAYOUT | PAINT,
            ),
            (
                "state.scroll_offset",
                st(f32::NAN, false, false, false),
                st(f32::NAN, false, false, false),
                LAYOUT | PAINT,
            ),
            // Tab dưới con trỏ đổi (cùng một thanh đang hover): chỉ vẽ lại.
            ("state.hover_part", on_tab(None), on_tab(Some(0)), PAINT),
            ("state.hover_part", on_tab(Some(0)), on_tab(Some(1)), PAINT),
            // Rời thanh: `hovered` và `hover_part` cùng đổi, vẫn chỉ `PAINT`.
            ("state.hover_part", on_tab(Some(2)), base(), PAINT),
            // Hàng hoạt động của danh sách đổi: chỉ vẽ lại (vòng focus quanh hàng khác); không đổi hình học.
            ("state.active_item", base(), on_item(Some("a")), PAINT),
            (
                "state.active_item",
                on_item(Some("a")),
                on_item(Some("b")),
                PAINT,
            ),
            ("state.active_item", on_item(Some("a")), base(), PAINT),
            // Tab dưới con trỏ đổi do cuộn: hợp hai bit.
            (
                "state.hover_part",
                on_tab(Some(0)),
                WidgetState {
                    scroll_offset: 96.0,
                    ..on_tab(Some(1))
                },
                LAYOUT | PAINT,
            ),
            // Ô nhập văn bản: chữ, con trỏ, vùng chọn, preedit, cuộn ngang chỉ vẽ lại.
            (
                "state.edit",
                editing(None, 0.0),
                editing(Some(TextEditState::new("a")), 0.0),
                PAINT,
            ),
            (
                "state.edit",
                editing(Some(TextEditState::new("ab")), 0.0),
                editing(Some(moved(TextEditState::new("ab"))), 0.0),
                PAINT,
            ),
            (
                "state.text_scroll_x",
                editing(None, 0.0),
                editing(None, 12.5),
                PAINT,
            ),
            (
                "state.text_scroll_x",
                editing(None, f32::NAN),
                editing(None, f32::NAN),
                PAINT,
            ),
            // Ô nhiều dòng: cuộn dọc và trạng thái con trỏ chỉ vẽ lại.
            (
                "state.text_scroll_y",
                base(),
                WidgetState {
                    text_scroll_y: 35.0,
                    ..base()
                },
                PAINT,
            ),
            (
                "state.area_caret",
                base(),
                WidgetState {
                    area_caret: crate::widgets::text_area::AreaCaret::default()
                        .with_revealed_for_test(),
                    ..base()
                },
                PAINT,
            ),
            ("state.split_sizes", base(), on_split([1.0, 2.0]), LAYOUT),
            (
                "state.split_sizes",
                on_split([1.0, 2.0]),
                on_split([2.0, 1.0]),
                LAYOUT,
            ),
            (
                "state.drop_preview",
                base(),
                WidgetState {
                    drop_preview: Some(crate::engine::geometry::Rect::default()),
                    ..base()
                },
                PAINT,
            ),
            ("state.rich_text", base(), chosen(0..0), PAINT),
            ("state.rich_text", chosen(0..0), chosen(0..1), PAINT),
        ]
    }

    /// `state` với con trỏ lùi một grapheme (chỉ con trỏ đổi, chuỗi giữ nguyên).
    fn moved(mut state: TextEditState) -> TextEditState {
        state.apply(crate::text_edit::EditCommand::Move {
            motion: crate::text_edit::Motion::Left,
            select: false,
        });
        state
    }

    #[test]
    fn every_widget_state_field_has_a_row_and_classifies_as_expected() {
        for (field, old, new, expect) in state_rows() {
            assert_eq!(classify_state(&old, &new), expect, "hàng `{field}`");
            assert_eq!(
                classify_state(&new, &old),
                expect,
                "hàng `{field}` đảo chiều"
            );
        }
        let s = WidgetState::default();
        assert_eq!(classify_state(&s, &s.clone()), NONE);
        assert_eq!(
            classify_state(&s, &st(1.0, true, false, false)),
            LAYOUT | PAINT
        );
        // Không trường nào của state đổi hình học ngoài cuộn: `focused` không bao giờ cho `LAYOUT`.
        assert!(!classify_state(&s, &st(0.0, false, false, true)).intersects(LAYOUT));
        assert!(!classify_state(&on_tab(None), &on_tab(Some(3))).intersects(LAYOUT));
        assert!(
            !classify_state(
                &editing(None, 0.0),
                &editing(Some(TextEditState::new("x")), 9.0)
            )
            .intersects(LAYOUT),
            "soạn thảo không bao giờ đổi hình học"
        );
    }

    // -----------------------------------------------------------------------------------------
    // Thay đổi toàn cục
    // -----------------------------------------------------------------------------------------

    /// Tên từng nguồn thay đổi toàn cục; `match` đầy đủ nên thêm biến thể `EnvChange` thì phải thêm vào đây.
    fn env_name(change: EnvChange) -> &'static str {
        match change {
            EnvChange::Theme => "env.theme",
            EnvChange::Viewport => "env.viewport",
            EnvChange::ScaleFactor => "env.scale_factor",
            EnvChange::TextGeneration => "env.text_generation",
        }
    }

    const ENV_ROWS: [(EnvChange, Invalidation); 4] = [
        (
            EnvChange::Theme,
            Invalidation::LAYOUT.union(Invalidation::PAINT),
        ),
        (EnvChange::Viewport, Invalidation::LAYOUT),
        (
            EnvChange::ScaleFactor,
            Invalidation::LAYOUT.union(Invalidation::PAINT),
        ),
        (
            EnvChange::TextGeneration,
            Invalidation::LAYOUT.union(Invalidation::PAINT),
        ),
    ];

    #[test]
    fn every_global_change_has_a_row_and_classifies_as_expected() {
        for (change, expect) in ENV_ROWS {
            assert_eq!(classify_env(change), expect, "{}", env_name(change));
            assert!(!classify_env(change).intersects(Invalidation::COMPOSITE));
        }
        // Mọi thay đổi toàn cục đều cần layout lại (ràng buộc, chữ hoặc snap đổi).
        for (change, _) in ENV_ROWS {
            assert!(classify_env(change).intersects(Invalidation::LAYOUT));
        }
    }

    // -----------------------------------------------------------------------------------------
    // Độ phủ: thêm thuộc tính mà quên phân loại thì test đỏ (hoặc không biên dịch)
    // -----------------------------------------------------------------------------------------

    #[test]
    fn table_covers_every_field() {
        let mut expected: BTreeSet<&str> = BTreeSet::new();
        expected.extend(ELEMENT_FIELDS);
        expected.extend(style_fields(&StyleProps::default()));
        expected.extend(layout_fields(&LayoutProps::default()));
        expected.extend(interaction_fields(&InteractionProps::default()));
        expected.extend(state_fields(&WidgetState::default()));
        expected.extend(tab_fields(&Tab::new("k", "l", Msg::A)));
        expected.extend(badge_fields(&StatusBadge::new(
            Icon::Close,
            ColorRole::Primary,
            "n",
        )));
        for s in samples() {
            expected.extend(kind_fields(s.kind()).iter().copied());
        }
        // Tiêu đề nhóm cùng tag `list_entry` với mục nên không nằm trong `samples()`.
        expected.extend(
            kind_fields(list_entry_el(header_entry()).kind())
                .iter()
                .copied(),
        );
        expected.extend(
            kind_fields(menu_entry("x", Msg::A, |i| i).kind())
                .iter()
                .copied(),
        );
        expected.extend(
            kind_fields(list_entry_el(cells_entry(|r| r)).kind())
                .iter()
                .copied(),
        );
        let mut covered: BTreeSet<&str> = all_rows().iter().map(|r| r.field).collect();
        covered.extend(state_rows().iter().map(|r| r.0));
        let missing: Vec<_> = expected.difference(&covered).collect();
        assert!(
            missing.is_empty(),
            "thuộc tính chưa có hàng test: {missing:?}"
        );
        let unknown: Vec<_> = covered.difference(&expected).collect();
        assert!(
            unknown.is_empty(),
            "hàng test không khớp thuộc tính nào: {unknown:?}"
        );
    }

    // -----------------------------------------------------------------------------------------
    // Bench nhỏ: chi phí phân loại (chỉ in, không assert thời gian)
    // -----------------------------------------------------------------------------------------

    /// Cây phẳng (`Stack` với `n - 1` lá) hoặc dạng hàng (`Column` các `Row` 3 lá), cỡ ~`n` widget.
    fn bench_tree(n: usize, rows: bool, edit: u8) -> El {
        let leaf = |i: usize| -> El {
            let e = if i.is_multiple_of(2) {
                // `edit == 1`: đổi chữ mọi nhãn (LAYOUT | PAINT).
                Element::label(if edit == 1 {
                    format!("đã đổi {i}")
                } else {
                    format!("mục {i}")
                })
            } else {
                Element::button(format!("Nút {i}"), Msg::A)
            };
            // `edit == 2`: đổi màu mọi lá (PAINT).
            if edit == 2 {
                e.color(ColorRole::Primary)
            } else {
                e
            }
        };
        if rows {
            let per_row = 3;
            let count = (n - 1) / (per_row + 1);
            El::column(
                (0..count)
                    .map(|r| {
                        El::row((0..per_row).map(|k| leaf(r * per_row + k)).collect()).gap(8.0)
                    })
                    .collect(),
            )
        } else {
            El::stack((0..n - 1).map(leaf).collect())
        }
    }

    /// Ghép cặp node theo id (cây giống hệt về cấu trúc nên ghép theo vị trí); không xuống dưới cặp `STRUCTURE`.
    fn pairs<'a>(old: &'a El, new: &'a El) -> Vec<(&'a El, &'a El)> {
        let mut out = Vec::new();
        let mut stack = vec![(old, new)];
        while let Some((o, n)) = stack.pop() {
            out.push((o, n));
            if !classify(o, n).contains(Invalidation::STRUCTURE) {
                stack.extend(o.children().iter().zip(n.children()));
            }
        }
        out
    }

    fn percentile(sorted: &[Duration], p: f64) -> Duration {
        let rank = (p * sorted.len() as f64).ceil() as usize;
        sorted[rank.clamp(1, sorted.len()) - 1]
    }

    fn ns(d: Duration) -> f64 {
        d.as_secs_f64() * 1.0e9
    }

    fn sample(iters: usize, mut f: impl FnMut()) -> Vec<Duration> {
        for _ in 0..20 {
            f();
        }
        let mut v: Vec<Duration> = (0..iters)
            .map(|_| {
                let t = Instant::now();
                f();
                t.elapsed()
            })
            .collect();
        v.sort_unstable();
        v
    }

    /// Chạy: `cargo test --release -p macon-ui --lib invalidation -- --ignored --nocapture`.
    ///
    /// Đo `classify` trên mọi cặp node (đã ghép sẵn, ngoài vòng đo); kịch bản `khong_doi` so thêm với `==` của cả cây
    /// (`derive(PartialEq)`),
    /// là phương án (B) bị loại ở QĐ-2 (so cả node nên không phân biệt layout/paint, và `==` của `Element`
    /// đệ quy vào con). Chỉ in số; không assert thời gian.
    #[test]
    #[ignore = "bench: chạy với --release --ignored --nocapture"]
    fn classify_cost_bench() {
        println!(
            "ENV\tos={} arch={} cpu_threads={} release={} size_of Invalidation={} Element={}",
            std::env::consts::OS,
            std::env::consts::ARCH,
            std::thread::available_parallelism().map_or(0, std::num::NonZero::get),
            !cfg!(debug_assertions),
            size_of::<Invalidation>(),
            size_of::<El>(),
        );
        println!(
            "COLUMNS\tRESULT hinh_dang n kich_ban phep so_cap p50_ns_moi_node p95_ns_moi_node p99_ns_moi_node so_mau bit"
        );
        for rows in [false, true] {
            for n in [100_usize, 1_000, 10_000] {
                let iters = if n >= 10_000 { 200 } else { 1_000 };
                let old = bench_tree(n, rows, 0);
                for (scenario, edit) in [("khong_doi", 0_u8), ("doi_chu", 1), ("doi_mau", 2)] {
                    let new = bench_tree(n, rows, edit);
                    let list = pairs(&old, &new);
                    let count = list.len();
                    let mut acc = Invalidation::NONE;
                    let classify_times = sample(iters, || {
                        let mut bits = Invalidation::NONE;
                        for (o, nw) in &list {
                            bits |= classify(std::hint::black_box(o), std::hint::black_box(nw));
                        }
                        acc = std::hint::black_box(bits);
                    });
                    let shape = if rows { "hang" } else { "phang" };
                    let mut results = vec![("classify", &classify_times, format!("{acc:?}"))];
                    // `==` dừng ở chỗ khác biệt đầu tiên nên chỉ so được công bằng khi không có gì đổi (phải đi
                    // hết cây); ở hai kịch bản còn lại nó thoát sớm và số đo vô nghĩa, nên không đo.
                    let mut equal = false;
                    let eq_times;
                    if edit == 0 {
                        eq_times = sample(iters, || {
                            equal = std::hint::black_box(&old) == std::hint::black_box(&new);
                        });
                        results.push(("partial_eq_ca_cay", &eq_times, format!("equal={equal}")));
                    }
                    for (op, v, bits) in results {
                        println!(
                            "RESULT\t{shape}\t{n}\t{scenario}\t{op}\t{count}\t{:.2}\t{:.2}\t{:.2}\t{}\t{bits}",
                            ns(percentile(v, 0.50)) / count as f64,
                            ns(percentile(v, 0.95)) / count as f64,
                            ns(percentile(v, 0.99)) / count as f64,
                            v.len(),
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn bench_trees_have_the_requested_shape_and_scenarios_classify_as_labelled() {
        // Kiểm xác định (không phụ thuộc máy) cho bench: hình dạng thật của cây, số cặp, và bit từng cặp.
        fn depth(e: &El) -> usize {
            1 + e.children().iter().map(depth).max().unwrap_or(0)
        }
        fn count(e: &El) -> usize {
            1 + e.children().iter().map(count).sum::<usize>()
        }
        // (rows, số node, độ sâu, số lá, số nhãn) với n = 100.
        // Phẳng: `Stack` + 99 lá (nhãn ở chỉ số chẵn: 50 nhãn, 49 nút).
        // Hàng: `Column` + 24 `Row` + 72 lá (36 nhãn, 36 nút); `(100 - 1) / 4 = 24` hàng.
        let cases = [(false, 100, 2, 99, 50), (true, 97, 3, 72, 36)];
        for (rows, nodes, tree_depth, leaves, labels) in cases {
            let (old, n0, n1, n2) = (
                bench_tree(100, rows, 0),
                bench_tree(100, rows, 0),
                bench_tree(100, rows, 1),
                bench_tree(100, rows, 2),
            );
            for t in [&old, &n0, &n1, &n2] {
                assert_eq!(count(t), nodes, "rows={rows}: số node");
                assert_eq!(depth(t), tree_depth, "rows={rows}: độ sâu");
            }
            let same = pairs(&old, &n0);
            let text = pairs(&old, &n1);
            let color = pairs(&old, &n2);
            for (name, set) in [("same", &same), ("text", &text), ("color", &color)] {
                assert_eq!(set.len(), nodes, "rows={rows}, {name}: số cặp");
            }
            let tally = |set: &[(&El, &El)], bits: Invalidation| {
                set.iter().filter(|(o, n)| classify(o, n) == bits).count()
            };
            // Không đổi: mọi cặp không bit.
            assert_eq!(tally(&same, Invalidation::NONE), nodes, "rows={rows}");
            // Đổi chữ: đúng các nhãn có `LAYOUT | PAINT`, mọi cặp còn lại (nút, hàng, gốc) không bit.
            assert_eq!(tally(&text, LAYOUT | PAINT), labels, "rows={rows}");
            assert_eq!(
                tally(&text, Invalidation::NONE),
                nodes - labels,
                "rows={rows}"
            );
            // Đổi màu: đúng các lá có `PAINT`, mọi cặp còn lại (hàng, gốc) không bit.
            assert_eq!(tally(&color, PAINT), leaves, "rows={rows}");
            assert_eq!(
                tally(&color, Invalidation::NONE),
                nodes - leaves,
                "rows={rows}"
            );
        }
    }
}
