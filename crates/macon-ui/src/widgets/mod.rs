//! The concrete widgets and the "attachment points" for adding new widgets with the fewest conflicts when several
//! WPs run in parallel.
//!
//! # Attachment point rules
//! Each new widget lives in **its own file** `src/widgets/<name>.rs`, containing: an
//! `impl<Msg> Element<Msg> { pub fn <name>(..) }` block (an inherent impl can be placed in another module of the same
//! crate) plus that widget's `measure`, `paint`, `event` functions. The descriptor type (struct, builder) carried by
//! the `ElementKind` variant lives in `src/components/kinds/<name>.rs` (declared in `components/kinds.rs`), and the
//! widget file `pub use`s it back: `components` does not depend on `widgets`. State that the runtime keeps between
//! frames lives in `src/widget_state.rs` (a field of `WidgetState`) or `src/widget_state/<name>.rs`: `runtime` does
//! not depend on `widgets` either. `tools/check_boundaries.py` checks dependency direction against its layer table
//! `MODULE_LAYERS`.
//!
//! Besides those files, each widget WP edits **exactly 6 places**, each by appending at the end:
//! 1. a variant at the end of [`ElementKind`](crate::components::ElementKind);
//! 2. an arm in `ElementKind::tag()` (`components.rs`);
//! 3. an arm in the function `intrinsic_size` (`layouts.rs`);
//! 4. an arm in the clip-setting `match` of the function `layout` (`layouts.rs`);
//! 5. an arm in the `match` of `paint.rs`;
//! 6. an arm in the `match` of `dispatch.rs`.
//!
//! Place 5 is the `match` of `paint.rs` (present since U4). Place 6 is the function `behavior_of` of `dispatch.rs`
//! (U6): the arm returns the widget's `Behavior` (button: emits a message on click or Enter/Space); a widget needing
//! its own keys or pointer handling adds a `Behavior` variant and arms in
//! `handles_key`/`key_action`/`forwards_unhandled`. Plus one line `pub mod <name>;` at the end of this file. The
//! `match`es above deliberately have **no `_` arm** so that a missing arm is a compile error.
//!
//! Record API changes in `changes/<WP>.md` (one file per WP), every `pub` item has a `///` starting with
//! `Experimental:`, add no dependency, no `unsafe`.
//!
//! The focus-trapping overlay `Modal` (`modal.rs`, U-OVERLAY) has its own descriptor struct and builder.
//!
//! Currently there is the painting of `Panel` (`panel.rs`, also used for containers and label backgrounds), `Label`
//! (`label.rs`) and `Button` (`button.rs`): they are built-in variants of
//! [`ElementKind`](crate::components::ElementKind), so they have no descriptor struct or builder of their own; the
//! paint functions are `pub(crate)` and called by [`paint`](crate::paint::paint).
//!
//! `Canvas` (`canvas.rs`, U-CANVAS) has its own descriptor struct and builder ([`Canvas`](canvas::Canvas)); its
//! painting calls the app's painter through a cache keyed by `WidgetId` (see the `canvas` module docs on the contract
//! "the painter is not called every frame"). `dispatch` (U6) calls the canvas's event conversion functions
//! (`translate`, `ime_area_absolute`...), so they are `pub(crate)`; the event delivery rules are in the section
//! "Canvas" of the `//!` of `dispatch`.
//!
//! [`tabs`] (U-TABS) has its own descriptor structs (`TabBar`, `Tab`, `StatusBadge`) and pure event logic.
//!
//! [`text_input`] (U8b) has its own descriptor struct ([`TextInput`](text_input::TextInput)), a caret measuring trait
//! [`CaretMetrics`](text_input::CaretMetrics) and the input's painted frame (read by painting, mouse hit-test and the
//! IME area alike); the editing state (core U8a) lives in `WidgetState::edit`.
//!
//! [`text_area`] has its own descriptor struct ([`TextArea`](text_area::TextArea)), a multiline editor on the same
//! editing core (multiline mode) and the same caret measurer; its painted frame (table of soft lines per paragraph,
//! building only the visible part) is the single source for painting, hit-test, vertical movement and the IME area.
//! The desired column and vertical scroll offset live in `WidgetState`.
//!
//! `scroll.rs` (U7) is the dedicated part of `ScrollView` (also a built-in variant): the scrollbar and the
//! frame-commit steps of scrolling; the layout part is in `layouts.rs`, the input part (wheel, keys, scrollbar drag)
//! in `dispatch.rs`.
//!
//! `list.rs` (U-LIST) is a list with groups and an active item: the `list` node (focusable, one Tab stop) contains
//! `list_entry` rows as keyed children. Rows are not focusable but are pointer targets, so hit-test, hover, press
//! and modal all use exactly one region definition of `InputIndex`. The active row (`WidgetState::active_item`), the
//! focus ring painted in that row, arrow keys and scrolling into view (through `ScrollIntent`) are in the section
//! "Lists" of the `//!` of `dispatch`.
//!
//! [`virtual_list`] (U-VIRTUAL-LIST) is a list where only rows around the viewport have nodes: `view` returns a
//! node with no children, and `UiApp` builds `list_entry` rows (the same kind as `list.rs`) for the row range derived
//! from layout.
//!
//! [`split`] (U-SPLIT) is panes separated by draggable dividers: the `split_pane` node has as children pane, divider,
//! pane... in turn. A divider is its own node (`splitter`) so hit-test, capture, focus and modal use `InputIndex`
//! just as list rows do.
//!
//! [`checkbox`] (U-CHECKBOX) is a labelled checkbox ([`Checkbox`](checkbox::Checkbox)); the app keeps the state, the
//! widget has no state of its own.
//!
//! [`switch`] (U-FORMS) is an on/off switch ([`Switch`](switch::Switch)), with the same contract and colors as
//! `checkbox`.
//!
//! [`progress`] (U-FORMS) is a determinate progress bar ([`ProgressBar`](progress::ProgressBar)); paint only, takes
//! no input.
//!
//! [`radio`] (U-FORMS) is a group selecting exactly one item ([`RadioGroup`](radio::RadioGroup)): the `radio_group`
//! node is focusable, each item is a non-focusable `radio` child, so hover, press and each item's hit area use the
//! same path as every widget.
//!
//! [`slider`] (U-FORMS) is a slider picking a number within a range ([`Slider`](slider::Slider)): drag with the mouse
//! or use keys.
//!
//! [`dock`] (U-DOCK) is a composable panel frame: the `dock` node has as children the tab bars, contents and dividers
//! of **all** panes, laid out flat, so splitting or moving a group changes no panel's id. Dividers are the same node
//! kind as in `split`.
//!
//! [`popup`] (U-POPUP) is an overlay anchored to a widget or a point: to `dispatch` it is an overlay layer like
//! `Modal`, differing only in where the content is placed (computed in `layouts.rs`) and in the frame painting.
//!
//! [`menu`] and [`select`] (U-POPUP) are composed from existing widgets: a popup containing a scroll region
//! containing a `list` node, whose items are dedicated `list_entry` rows (`ListEntry::Menu`, `ListEntry::Separator`).
//! A select is a button and a menu anchored to it.
//!
//! [`rich_text`] (U-RICH-TEXT) is text made of styled runs ([`RichText`](rich_text::RichText)) that wraps as one flow
//! and that the user can select and copy. Layout places its lines (`layouts/rich.rs`), so painting and hit-testing read
//! the same lines; the selection is in `WidgetState`.
//!
//! [`tooltip`] (U-CONTEXT-MENU) is the tooltip of any element: a property of `Element`, not an `ElementKind`, so it
//! has no node. When it shows is decided by `dispatch::tooltip`; this file places it and paints it after everything
//! else.

pub mod button;
pub mod canvas;
pub mod checkbox;
pub mod dock;
pub mod image;
pub mod label;
pub mod list;
pub mod menu;
pub mod modal;
pub mod panel;
pub mod popup;
pub mod progress;
pub mod radio;
pub mod rich_text;
pub mod scroll;
pub mod select;
pub mod slider;
pub mod split;
pub mod switch;
pub mod table;
pub mod tabs;
pub mod text_area;
pub mod text_input;
pub mod tooltip;
pub mod virtual_list;
