# macon-ui

A declarative UI framework in Rust, built on [macon-engine](https://github.com/maconsw/macon-engine). An application is a type that implements `Ui`: it owns its state, changes that state in `update` when a widget sends a message (`Msg`), and describes the whole widget tree from the state in `view`, in the style of the Elm architecture. macon-ui keeps the state of each widget between frames (focus, hover, scroll position, text being edited), lays the tree out, paints it into the engine's display list and routes input to the widgets. Its only dependency is macon-engine: there is no egui, web view or browser terminal underneath.

Where it sits:

- [macon-engine](https://github.com/maconsw/macon-engine): window loop, headless runtime, GPU rendering (wgpu), text. It knows nothing about widgets.
- **macon-ui** (this repository): elements, layout, themes, interaction, widgets. It re-exports the engine as `macon_ui::engine`.
- [macon-sdk](https://github.com/maconsw/macon-sdk): the entry point for application developers, a curated API on top of macon-ui. **If you are building an application, start there.**

## Status

Beta (workspace version `0.1.0-beta.1`, on macon-engine `v0.1.0-beta.1`). What is new and the main limits are in [`RELEASE_NOTES.md`](RELEASE_NOTES.md). Public items are documented as experimental, and the API changes without notice. It is **not published to crates.io** (`publish = false`), and the crate name has not been checked for availability or trademark conflicts, so nothing here promises a published name.

## Requirements

- Rust `1.101.0` with rustfmt and clippy, pinned in [`rust-toolchain.toml`](rust-toolchain.toml); edition 2024.
- macon-engine, fetched from git at the commit pinned in [`Cargo.toml`](Cargo.toml). Opening a window or rendering offscreen needs what the engine needs: a GPU with a Vulkan, DX12 or Metal driver, or a software adapter, and system fonts. On headless Linux, CI installs `mesa-vulkan-drivers`, `libvulkan1`, `fonts-dejavu-core` and `fonts-noto-core`.
- Most tests need neither a GPU nor fonts (see [Testing without a window](#testing-without-a-window)).

Platforms checked so far, and how far:

- Linux and Windows: CI builds the workspace, runs clippy and runs the test suite on `ubuntu-latest` and `windows-latest`. Tests that need a GPU adapter or system fonts print `SKIPPED` and pass when none is found, unless `MACON_REQUIRE_GPU=1` is set. Two exceptions: the clipboard tests on the engine's headless loop in `tests/clipboard.rs`, `copy_and_paste_go_through_the_real_engine_loop` and `handle_then_post_in_one_engine_event_share_one_answer`, fail when no system font is found, whatever `MACON_REQUIRE_GPU` says, so the suite needs system fonts to pass.
- Linux with a software GPU: a CI job runs the suite on lavapipe with `MACON_REQUIRE_GPU=1`, including the offscreen rendering tests (`offscreen_*`), and fails if any test is skipped.
- Real windows: the examples `hello`, `focus_demo`, `form`, `checkbox`, `menu`, `split`, `dock`, `table`, `custom_header` and `canvas_grid` open a window. CI only compiles them. The table and the dock were checked by hand on Windows 11 at commit `8e580d9` (steps and results in [`changes/U-TABLES-DOCK-MANUAL.md`](changes/U-TABLES-DOCK-MANUAL.md)); no other manual check is recorded in this repository. Input method editors (Telex, Unikey, Japanese IME) were tested only with simulated events, not with a real IME.
- Web (`wasm32-unknown-unknown`): CI only type-checks the library. The tests and examples are not built for this target, and nothing has been run in a browser.
- macOS: **not** checked.

## Use it from git

```toml
[dependencies]
macon-ui = { git = "https://github.com/maconsw/macon-ui", rev = "<commit>" }
```

Pin a `rev`: the API is still moving. macon-ui itself pins macon-engine to one commit (the `rev` in [`Cargo.toml`](Cargo.toml)). Reach the engine through `macon_ui::engine` instead of adding macon-engine as a second dependency: if you do add it, it must be the same git source and `rev`, or Cargo builds two copies of the engine whose types do not match.

## A first look

A window with two labels and a button. This is [`crates/macon-ui/examples/hello.rs`](crates/macon-ui/examples/hello.rs) with its comments removed and its strings translated:

```rust
use macon_ui::app::run;
use macon_ui::components::Element;
use macon_ui::engine::geometry::Size;
use macon_ui::engine::platform::WindowConfig;
use macon_ui::layouts::Insets;
use macon_ui::runtime::Ui;
use macon_ui::themes::Theme;

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Pressed,
}

struct Hello {
    presses: u32,
}

impl Ui for Hello {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Pressed => self.presses += 1,
        }
    }

    fn view(&self) -> Element<Msg> {
        Element::panel(vec![
            Element::label("Hello, Macon UI"),
            Element::label(format!("Presses: {}", self.presses)),
            Element::button("Press", Msg::Pressed).with_key("press"),
        ])
        .padding(Insets::all(16.0))
        .gap(8.0)
    }

    fn theme(&self) -> Theme {
        Theme::dark()
    }
}

fn main() -> Result<(), macon_ui::engine::Error> {
    run(
        WindowConfig::new("Macon UI: hello", Size::new(640.0, 360.0)),
        Hello { presses: 0 },
    )
}
```

Run the original with `cargo run -p macon-ui --example hello`.

The same `Hello` type (without `main`) runs without a window, a GPU or fonts under `testing::Harness`, which drives the app with virtual time and real input events. The button is found by its key:

```rust
use macon_ui::engine::geometry::Size;
use macon_ui::id::WidgetId;
use macon_ui::testing::Harness;

#[test]
fn pressing_the_button_counts() {
    let mut h = Harness::new(Hello { presses: 0 }, Size::new(640.0, 360.0));
    h.click(&WidgetId::from_keys(["press"]));
    h.click(&WidgetId::from_keys(["press"]));
    assert_eq!(h.app().presses, 2);
}
```

## What is in it

The crate is `crates/macon-ui`. Everything below is in the code at the current commit; [`docs/CODEMAP.md`](docs/CODEMAP.md) lists every module, public item and test file.

- **Elements** (`components`): `Element<Msg>` is an immutable description of the tree, built with `Element::label`, `button`, `panel`, `row`, `column`, `stack`, `scroll_view` and `scroll_row`, plus one constructor per widget below. Each element carries layout properties (`width`, `height`, `fill`, `padding`, `gap`, `align`, `justify`, `min_size`, `max_size`), style properties (text role, font weight and italic style, colour role, surface, border, radius, button tone, wrapping, disabled) and interaction properties (focusable, key capture, cursor icon). Keys (`with_key`) give widgets a stable identity, so their state survives reordering.
- **Widgets** (`widgets`), 24 modules:
  - `button`, `label`, `panel`: painting of buttons, labels and container backgrounds and borders (`Panel`, `Row`, `Column`, `Stack`, `ScrollView`);
  - `rich_text`: `RichText`, a text of bold, italic, code and coloured runs that wrap as one paragraph; the user selects it with the mouse (drag, double and triple click, Shift+click) and copies it with `Ctrl+C`, and the application adds a context menu with `UiCx::selected_text`;
  - `checkbox`: `Checkbox`, a box with a one-line label that is unchecked, checked or mixed, toggled by a click or Space; the application keeps the state;
  - `switch`: `Switch`, an on/off switch with a one-line label, for settings that take effect at once; same keys as `Checkbox`;
  - `progress`: `ProgressBar`, a determinate progress bar from 0 to 1; it takes no input;
  - `radio`: `RadioGroup`, a column of options of which one is selected; one Tab stop, the arrow keys move and select;
  - `slider`: `Slider`, a number in a range with an optional step, set by dragging or with the keyboard; it reports the value while the thumb is being dragged;
  - `image`: `Image`, a texture the application created, fitted into a box, with a source region, sampling and opacity;
  - `scroll`: vertical `ScrollView` and horizontal `ScrollRow` with a scrollbar and "scroll into view"; a scroll area can stay at its end while content is added, and then keeps what the user is reading in place when older content loads above (`Element::follow_end`);
  - `list`: `ListView`, a list with groups and an active row, driven by the arrow keys;
  - `virtual_list`: `VirtualList`, the same list for thousands of rows, of equal height or as tall as their content (`RowHeight::Estimated`), such as chat messages; it builds only the rows around the viewport;
  - `tabs`: `TabBar`, tabs with status badges;
  - `dock`: `Dock`, nested splits whose cells are groups of tabs; the user moves tabs by dragging (an overflowing tab bar scrolls while a tab is held at its end) or with the keyboard; the application keeps the layout (`DockTree`) and applies the actions it receives;
  - `split`: `SplitPane`, columns or rows separated by splitters the user drags or moves with the arrow keys; the application keeps the sizes;
  - `table`: `Table`, a header with resizable columns over a virtualised list of rows; a cell holds one line of text or a widget;
  - `modal`: `Modal`, an overlay that traps focus (confirmation dialog, command palette);
  - `popup`: `Popup`, an overlay placed next to a widget or a point; it flips and stays inside the window, and a click outside or Escape asks the application to close it;
  - `menu`: `Menu`, a popup with a list of commands (disabled items, separators), driven by the arrow keys, Home, End, Enter and Space, or by typing the first letter of an item; it scrolls when it is taller than the window;
  - context menus: `Element::on_context_menu` on any element, and on the rows of lists and tables, sends a message with the position of a right click, or of the ContextMenu key or Shift+F10; the application opens a `Menu` there;
  - `tooltip`: `Element::tooltip` on any element, a short text shown next to it after the pointer rests on it or Tab focuses it; it takes no focus and blocks no click;
  - `select`: `Select`, a button that shows the current value and opens a menu to change it (also with the Down key); the application keeps the value;
  - `canvas`: `Canvas`, an area the application paints itself; the painter runs only when one of its inputs changes, not every frame, and can measure text (`CanvasPaint::text_size`) to centre or right-align it;
  - `text_input`: `TextInput`, a single-line controlled text field with IME preedit, and copy, cut and paste (`Ctrl+C`, `Ctrl+X`, `Ctrl+V`, `Ctrl+Insert`, `Shift+Insert`, `Shift+Delete`), and undo and redo (`Ctrl+Z`, `Ctrl+Y`, `Ctrl+Shift+Z`); `TextInput::masked` hides the text for passwords;
  - `text_area`: `TextArea`, a multi-line controlled text field with soft wrapping and the same clipboard and undo keys.
- **Layout** (`layouts`): a one-axis flex layout over `Length`, `Insets`, `Align` and `Justify`, with text measured through the `TextMeasure` trait.
- **Themes and styles** (`themes`, `styles`): `Theme::light()` and `Theme::dark()`, with tokens for colour, radius, elevation, spacing, typography, controls and motion; WCAG contrast computation and an audit of text contrast in a display list. An application loads its own fonts with `UiCx::load_font`, or finds one of the system with `UiCx::system_font`, and names them in the theme. `Element::elevation` raises an element by one of three levels; the theme says what a level looks like (shadows, background, border). `Element::clip_children` cuts the children of a card at its rounded corners. `Theme::with_density` gives a compact or a comfortable version of a theme.
- **Interaction** (`dispatch`, `capture`, `shortcuts`, `text_edit`): hit-testing, hover, press, click and double click, pointer capture, focus with Tab and Shift+Tab, widgets that keep every key (with `Ctrl+Shift+F6` as the default way out), application shortcuts parsed from strings such as `"Ctrl+Shift+T"`, and a text editing core (`TextEditState`) that does not depend on layout, fonts or a GPU.
- **Icons** (`icons`): a temporary set of 13 icons, drawn as a Unicode glyph or a few rectangles.

### Testing without a window

The `testing` module is how the crate tests itself, and it is public:

- `FakeHost` stands in for the window and the engine, with a clipboard in memory that follows the engine's rule (reading only during a key or mouse button event); `Harness` runs a whole application on it with virtual time (`click`, `press`, `type_text`, `scroll_at`, `advance`, `put_clipboard`, ...), measuring text with `FixedAdvanceMeasure`, so no fonts and no GPU are needed.
- `dump_display_list` turns a frame into text, and `assert_golden` compares it with a file under `tests/golden/` (rewrite the files with `MACON_UI_UPDATE_GOLDEN=1`).
- `audit_targets` and `audit_text_sizes` check minimum hit targets and text sizes.
- `run_scripted` runs an application on the engine's real headless runtime with scripted input; it measures text with system fonts.

Examples in [`crates/macon-ui/examples`](crates/macon-ui/examples):

- `hello`;
- `focus_demo`: focus and shortcuts;
- `form`: text fields, a checkbox, a switch, a group of options, a slider, a progress bar and a dialog;
- `checkbox`: a panel of settings with a three-state "all" box;
- `menu`: a command menu, also opened with a right click, a select, and tooltips;
- `chat`: messages of mixed styles that can be selected and copied, also from a context menu;
- `split`: resizable columns and rows, and a table with resizable columns;
- `dock`: a workspace of tab groups that can be split, moved and closed;
- `table`: a `Table` of 10,000 rows with resizable columns, a button that restores the default widths and a semibold status line;
- `custom_header`: a title bar drawn by the application;
- `image`: an image decoded on a background thread, with loading and error states;
- `canvas_grid`: a monospace character grid on a `Canvas`;
- `gallery_render`: renders widget scenes, among them text fields, a sorted table, image fits and a dock, offscreen to PNG files with a software adapter and the fonts bundled next to it.

## Known limits

- `ListView` is not virtualised: every row is a node in the tree, so building a frame costs time in proportion to the number of rows. Use `VirtualList` for long lists.
- A `VirtualList` or `Table` inside a row of another `VirtualList` or `Table` shows no rows; `UiApp::last_error` reports it.
- A scroll area has one axis: `ScrollView` scrolls vertically and `Element::scroll_row` horizontally; nest them for both. Content added or resized above what the user is reading moves it.
- `SplitPane`: a splitter is 8 dp thick by default, less than the 24 dp of WCAG 2.5.8; `audit_targets` accepts that as an exception of this project, and an application that needs 2.5.8 raises `Theme::controls.splitter_size` to 24. Splitters show the column or row resize cursor of the engine (experimental), not yet checked in a real window.
- `Dock`: the user moves tabs by dragging them or with Ctrl+Shift+Left/Right, Alt+Shift+arrow and Ctrl+Alt+Shift+arrow (to an outer edge of the dock) on a focused tab bar, and the application receives `DockAction::Move`. Some desktops keep Ctrl+Alt+Shift+arrow for themselves; the application can then offer its own command. A panel in a tab that is not selected is not in the tree, so it loses its scroll position and other widget state. Its splitters follow the limits of `SplitPane` above.
- `Table` does not sort its rows (the application does) and scrolls sideways only inside `Element::scroll_row`. Tab reaches only the cell widgets of the active row. Its header splitters follow the limits of `SplitPane` above; for a way to resize without dragging (WCAG 2.5.7), the application provides a control such as a "default widths" button, as the example `table` does.
- `Switch` has no animation and keeps its label on one line. `ProgressBar` is determinate only: there is no animated form for work of unknown length. `RadioGroup` lays its options out in a column only and cannot disable a single option. `Slider` is horizontal only, has one thumb and draws no tick marks.
- `Popup`, `Menu` and `Select`: the overlay must be the last child of the root `Stack`, not a child of the widget it belongs to, and it finds that widget by key, so the key should be unique in the tree. There are no submenus, and no shortcuts shown in items. Typing a letter goes to the next item that starts with it; letters typed in a row do not form a word, and Vietnamese diacritics must match. A right click outside an open menu does nothing: it neither closes the menu nor opens another one. The arrow on a `Select` button is a character (`▾`), so it depends on the fonts of the machine.
- Tooltips hold plain text in one style, with a fixed delay of 500 ms. Rows of `ListView`, `VirtualList` and `Table` cannot have their own (a widget in a table cell can), and touch users do not see them.
- `RichText`: a selection stays inside one element, dragging does not scroll, and the keyboard selects everything or nothing. Runs are not links. Inline code can sit slightly higher or lower than the text beside it ([macon-engine#496](https://github.com/maconsw/macon-engine/issues/496)). Not checked in a real window.
- `Image` draws textures that the application creates and destroys; it does not load files, cache or animate. An image shown at less than half its size is aliased, because the engine has no mipmaps.
- Undo in `TextInput` and `TextArea` keeps at most 256 steps and 2 MiB of text per field. The history is cleared when the application sets a `value` other than the text of the field, so a field whose application rewrites every change (for example to upper case) has nothing to undo. There is no way yet to trigger undo from outside the field, such as from a menu.
- A masked `TextInput` draws one `•` per character, so the number of characters shows. It has no undo, copy or cut, and the window's input method is off while it has the focus, so a password cannot be composed with one. The text itself stays in ordinary memory: the application receives it through `on_change`, and it is not wiped when dropped.
- `Element::font_weight` and `font_style` act on the elements that read `text_role`: labels, buttons, checkbox and switch labels, and text fields. Containers do not pass them to their children, and the text of `ListView`, `VirtualList`, `TabBar`, `RadioGroup` options, plain `Table` cells and `Table` column titles is always drawn in the theme's style; for a bold table cell, put a label in it with `TableRow::widget`. A font family without a bold face draws bold text as regular, with no error.
- `CanvasPaint::text_size` gives the width and height of a text, not its baseline or the position of each character. In a frame painted by calling `paint::paint` directly there is no host, so it returns nominal sizes.
- The scenes of `gallery_render` are still pictures of one state each, in one size; they do not cover `VirtualList` on its own or `Canvas`. Its bundled fonts have no glyph for the ascending sort mark, so its table is sorted in descending order.
- Fonts loaded with `UiCx::load_font` stay loaded until the application ends. The list of fallback fonts, and the font of a part of a text, cannot be set from the UI.
- A level of elevation has at most one outer and one inner shadow. Scroll areas and panes cut the shadows of what they contain, so leave padding around a raised card near an edge. An element that lies fully outside the visible area draws no shadow into it. `testing::audit_text_contrast` ignores shadows.
- `Element::clip_children` and an image with a `radius` cut what is drawn, not the hit area: the corners count as square for the pointer. At most four rounded cuts work inside each other; beyond that the outermost ones cut a square edge. A line of the card's own colour, up to one pixel wide, can show along a rounded edge that a child covers.
- `Theme::with_density` changes the spacing tokens and the control heights of the whole application. Spacing that the application or a widget sets as a fixed number stays, and text sizes stay.
- The icon set is temporary; whether a glyph icon shows depends on the fonts of the machine.
- Only the table and the dock have a recorded check in a real window, and real input methods have none (see [Requirements](#requirements)). The clipboard has been tested with `FakeHost` and the engine's headless runtime, not with the clipboard of an operating system.
- Cut deletes the selection only after reading the clipboard back in the same event and finding exactly the bytes it wrote, because the engine reports neither a write that the operating system refuses nor a write dropped while the window has no focus. The read-back confirms what the clipboard holds at the time of the read, not that this write succeeded: if the write is dropped while the clipboard already holds exactly the selected text, the cut still deletes, and the text is still in the clipboard. Any other answer turns the cut into a copy: if the operating system rewrites line breaks (for example `\n` to `\r\n`), cutting text with line breaks only copies it, and a host that does not answer clipboard reads never deletes on cut.
- A custom `UiHost` must implement both clipboard methods and, as the engine does, answer an event's reads once, right after that event and before any other event. One event is one call of `UiApp::handle` together with the `UiApp::post` calls given the `EventScope` that this `handle` returned, as in one `App::event` of the engine; `post` never starts an event, and reads made while handling a `ClipboardText` (in `handle` or in a `post` after it) get no answer. A read made in a `post` whose scope is not the one of the latest `handle` of the same `UiApp` (an older scope, or a scope of another `UiApp`) is not waited for: the messages still run, but the app gets no answer for that read. Reading the clipboard from a `post` in an `App::event` that does not call `handle` is not supported, and keeping a scope for a later `App::event` breaks the contract in a way that `UiApp` cannot detect. In `Harness`, `Harness::post` runs after the host has closed the last event, so a read made there is outside any gesture and gets `Err(NotAllowed)`; to read in the same event as a key or a click, drive `UiApp` with `FakeHost` directly (`begin_event`, `handle`, `post`, `end_event`, then `take_clipboard_answer`). `UiApp` does not support hosts that answer late: an answer that comes after another event (input, timer, focus change, IME) is dropped, so the paste does not happen and the cut only copies. A host that never answers one read but answers later ones makes every later answer count as late, until the host changes. Changing the host (running again on a new engine) and `exit` forget the waiting read.
- Open issues track the rest, for example a `ListView` row that draws nothing when the host returns an invalid text measurement for its main text ([#42](https://github.com/maconsw/macon-ui/issues/42)).

## Documentation

- [`docs/CODEMAP.md`](docs/CODEMAP.md): generated map of modules, public items, widgets, traits, tests and examples, with a machine-readable copy in [`docs/CODEMAP.json`](docs/CODEMAP.json). The text is in Vietnamese.
- [`docs/research/`](docs/research): performance measurements of the UI (baseline and invalidation cost). The text is in Vietnamese.
- [`changes/`](changes): one change note per piece of work (API changes, what was checked and what was not). The text is in Vietnamese.
- API reference: `cargo doc -p macon-ui --no-deps --open`. The doc comments of public items are in English.

## Layout of the repository

- `crates/macon-ui`: the library (`src/`), integration tests and golden files (`tests/`), examples (`examples/`).
- `tools`: Python scripts (standard library only) that check architecture boundaries (`check_boundaries.py`), generate the code map (`generate_codemap.py`) and compare the public API between two commits (`api_surface.py`, `rustdoc_surface.py`), with their tests.
- `changes`, `docs`: see [Documentation](#documentation).
- [`deny.toml`](deny.toml): `cargo-deny` configuration (advisories, licences, allowed sources).

## Development

The commands of the CI jobs `check` and `boundaries` (see [`.github/workflows/ci.yml`](.github/workflows/ci.yml)):

```sh
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo check --workspace --locked
# needs: rustup target add wasm32-unknown-unknown
cargo check -p macon-ui --target wasm32-unknown-unknown --locked
cargo test --workspace --locked
python -m unittest discover -s tools -p "test_*.py"
python tools/check_boundaries.py
python tools/generate_codemap.py --check
```

The `boundaries` job also runs `cargo-deny`. A separate job (`gpu-linux`) runs the tests on lavapipe with `MACON_REQUIRE_GPU=1`, and a scheduled workflow ([`.github/workflows/engine-compat.yml`](.github/workflows/engine-compat.yml)) builds and tests against macon-engine `main` (or a branch, tag or commit chosen when run by hand) instead of the pinned commit; it never runs on pull requests and is not a required check.

Conventions (from [`CLAUDE.md`](CLAUDE.md)):

- `docs/CODEMAP.md` and `docs/CODEMAP.json` are generated together by `tools/generate_codemap.py`. Do not edit them by hand: after changing modules, widgets, public items, traits, module docs, tests or examples, run `python tools/generate_codemap.py`, then `python tools/generate_codemap.py --check`, and commit both files.
- `tools/rust_scan.py` and some other scripts are copied from macon-engine; the first line of each records the source commit, and a change on one side has to be carried to the other by hand.

## License

Licensed under either of

- Apache License, Version 2.0 ([`LICENSE-APACHE`](LICENSE-APACHE))
- MIT license ([`LICENSE-MIT`](LICENSE-MIT))

at your option.

The font `BeVietnamPro-Regular.ttf` used by the `gallery_render` example is under the SIL Open Font License 1.1 ([`crates/macon-ui/examples/gallery_render/fonts/OFL.txt`](crates/macon-ui/examples/gallery_render/fonts/OFL.txt)); the library does not load it.

### Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
