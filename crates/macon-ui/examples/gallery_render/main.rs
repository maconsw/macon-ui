//! Render real macon-ui widgets offscreen to PNG for the gallery's "Preview" frames, plus a `manifest.json`.
//!
//! ```text
//! cargo run --example gallery_render --locked -- --out gallery-out --ui-rev <git sha>[-dirty] [--check] [--any-adapter]
//! ```
//!
//! Every image is drawn by macon-ui (`layout` + `paint`) and macon-engine (`OffscreenRenderer`, software adapter); nothing
//! is mocked up in HTML or another tool. These are fixed, static illustrations until the gallery can run macon in WASM
//! (ADR 0018).
//!
//! - **Scenes.** Each scene (see [`SCENES`]) is a real widget tree run by a real `UiApp` (through `testing::Harness`,
//!   no window), put into its state by real input events (pointer move, button down, Tab, wheel) so dispatch sets hover,
//!   press, focus, the list's active row and scroll offsets itself. Pointer targets come from the laid-out geometry (the
//!   tab bar's own `TabStrip`), not from constants. After the frame is built, the run checks that the state the scene
//!   asked for is the state the runtime holds (hovered widget and tab, pressed widget and pointer capture, focus, the
//!   list's active row, the applied scroll offset, the selected text) and fails otherwise; the facts it checked go into
//!   the manifest as `verified_state`. That frame is then drawn by `OffscreenRenderer`, once with [`Theme::light`] and once with
//!   [`Theme::dark`], at [`LOGICAL`] dp and [`SCALE`]x, so every PNG is 640x360 px. The picture of the `image` scene
//!   is computed by [`picture`], not read from a file. Widgets left out on purpose are listed in [`SKIPPED`].
//! - **Fonts.** Text uses only the fonts in `fonts/` (Be Vietnam Pro for text, the synthetic Macon Gallery Symbols as the
//!   fallback for icon glyphs Be Vietnam Pro lacks), never system fonts, so shaping does not depend on the machine.
//!   A scene that draws a glyph no bundled font has fails the run.
//! - **Determinism.** Same inputs, same bytes: no timestamps, fixed order, fixed fonts, software adapter. `--check` renders
//!   everything a second time with a fresh renderer and text system and fails unless the second renderer reports the
//!   same adapter name, every PNG is byte-identical and every scene verified the same state. Different software rasterisers
//!   (lavapipe vs WARP) are not promised to agree, so the run refuses any adapter other than llvmpipe (lavapipe) unless
//!   `--any-adapter` is given.
//! - **Publishing.** Nothing is written to `--out` until the whole result (images, `--check`, manifest) is complete: the
//!   run builds it in a private staging directory next to `--out` and then renames that directory to `--out` in one
//!   step (an existing empty `--out` is moved aside first and put back if that rename fails). Any failure removes the
//!   staging directory, so `--out` either holds a complete, checked set or is left as it was. `--out` must be absent
//!   or empty, and only one run can publish into it.
//! - **Manifest.** `manifest.json` lists every image (`name`, `widget`, `state`, `theme`, `file`, pixel `width` and
//!   `height`, `scale`, `sha256`, `verified_state`) and a `renderer` block (`engine_rev` from `Cargo.lock`, `ui_rev`,
//!   `backend`, `adapter`, `fonts`, `generated_by`). It records no machine paths, user names or timings; timings go to
//!   stderr only.
//! - **Revisions.** `engine_rev` is fixed when the binary is compiled (`Cargo.lock` is embedded). `ui_rev` is not asked
//!   of git at run time (a binary built from one checkout can run after another is checked out, and the remote build
//!   copies the tree without `.git`), so `--ui-rev` is required: the full sha of the commit the binary was built from,
//!   with `-dirty` appended when the working tree had changes (see `changes/U-GAL1.md`).

use std::ffi::OsString;
use std::fmt::Write as _;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

use macon_ui::components::{Element, SurfaceRole, TextRole, Tone};
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::graphics::image::DecodedImage;
use macon_ui::engine::input::{ButtonState, PointerButton};
use macon_ui::engine::offscreen::{OffscreenConfig, OffscreenRenderer};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::engine::text::{FontConfig, TextSystem};
use macon_ui::icons::Icon;
use macon_ui::id::{Key, Segment, WidgetId};
use macon_ui::layouts::{Align, Insets, Justify, Length};
use macon_ui::runtime::{Ui, WidgetState, resolve_ids};
use macon_ui::testing::Harness;
use macon_ui::themes::{ColorRole, Theme};
use macon_ui::widgets::checkbox::{CheckState, Checkbox};
use macon_ui::widgets::dock::{Dock, DockSpec, DockTab, DockTree, SplitAxis};
use macon_ui::widgets::image::{Image, ImageFit, ImageSource};
use macon_ui::widgets::list::{ListItem, ListSection, ListView};
use macon_ui::widgets::modal::Modal;
use macon_ui::widgets::progress::ProgressBar;
use macon_ui::widgets::radio::RadioGroup;
use macon_ui::widgets::slider::Slider;
use macon_ui::widgets::split::{Pane, SplitPane};
use macon_ui::widgets::switch::Switch;
use macon_ui::widgets::table::{SortOrder, Table, TableColumn, TableRow};
use macon_ui::widgets::tabs::{StatusBadge, Tab, TabBar};
use macon_ui::widgets::text_area::TextArea;
use macon_ui::widgets::text_input::TextInput;
use macon_ui::widgets::virtual_list::{RowHeight, VirtualList, VirtualRow};

/// Logical size of every preview (dp).
const LOGICAL: Size = Size::new(320.0, 180.0);
/// Pixels per dp: 2x images for high-density screens (640x360 px).
const SCALE: f32 = 2.0;
/// Space between the preview edge and the widget (dp).
const FRAME_PADDING: f32 = 16.0;

const TEXT_FONT: &[u8] = include_bytes!("fonts/BeVietnamPro-Regular.ttf");
const SYMBOL_FONT: &[u8] = include_bytes!("fonts/MaconGallerySymbols.ttf");
const FONTS: [&str; 2] = [
    "Be Vietnam Pro 1.002 (SIL OFL 1.1)",
    "Macon Gallery Symbols 1.000 (synthetic, MIT OR Apache-2.0)",
];
/// The workspace lock file: the engine revision in the manifest is the one this binary was built against.
const CARGO_LOCK: &str = include_str!("../../../../Cargo.lock");

type El = Element<()>;

// ---------------------------------------------------------------------------------------------
// Scenes
// ---------------------------------------------------------------------------------------------

/// One preview: a widget tree and the interaction state to put it in.
struct Scene {
    widget: &'static str,
    state: &'static str,
    /// The tree; the argument is the picture of [`picture`], for scenes that show an image.
    build: fn(&ImageSource) -> El,
    /// Sends the input that puts the tree into `state` and declares the state it must reach (see [`Stage`]).
    stage: fn(&mut Stage<'_>) -> Result<(), String>,
}

const SCENES: &[Scene] = &[
    Scene {
        widget: "button",
        state: "default",
        build: |_| button(),
        stage: |_| Ok(()),
    },
    Scene {
        widget: "button",
        state: "focus",
        build: |_| button(),
        stage: |s| s.focus("button"),
    },
    Scene {
        widget: "button",
        state: "hover",
        build: |_| button(),
        stage: |s| s.hover("button"),
    },
    Scene {
        widget: "button",
        state: "pressed",
        build: |_| button(),
        // Pressing a focusable widget also focuses it (`dispatch`), so the image shows the focus ring too.
        stage: |s| {
            s.press("button")?;
            s.expect_focus("button")
        },
    },
    Scene {
        widget: "button",
        state: "disabled",
        build: |_| button_with(|b| b.disabled(true)),
        stage: |_| Ok(()),
    },
    Scene {
        widget: "button",
        state: "tones",
        build: |_| button_tones(),
        stage: |_| Ok(()),
    },
    Scene {
        widget: "checkbox",
        state: "states",
        build: |_| checkboxes(),
        stage: |s| s.focus("Mixed"),
    },
    Scene {
        widget: "switch",
        state: "states",
        build: |_| switches(),
        stage: |s| s.focus("On"),
    },
    Scene {
        widget: "progress",
        state: "values",
        build: |_| progress_bars(),
        stage: |_| Ok(()),
    },
    Scene {
        widget: "radio",
        state: "states",
        build: |_| radio_groups(),
        stage: |s| s.focus("size"),
    },
    Scene {
        widget: "slider",
        state: "states",
        build: |_| sliders(),
        stage: |s| s.focus("volume"),
    },
    Scene {
        widget: "label",
        state: "roles",
        build: |_| label_roles(),
        stage: |_| Ok(()),
    },
    Scene {
        widget: "tabs",
        state: "selected",
        build: |_| tabs(),
        stage: |_| Ok(()),
    },
    Scene {
        widget: "tabs",
        state: "hover",
        build: |_| tabs(),
        // The pointer over the first tab, which is not the selected one.
        stage: |s| {
            if tab_bar().selected_index() == Some(0) {
                return Err("tabs-hover must hover a tab that is not selected".to_owned());
            }
            s.hover_tab("tabs", 0)
        },
    },
    Scene {
        widget: "list",
        state: "selected",
        build: |_| list(),
        stage: |s| s.expect_active("list", "build"),
    },
    Scene {
        widget: "list",
        state: "focused",
        build: |_| list(),
        stage: |s| {
            s.focus("list")?;
            s.expect_active("list", "build")
        },
    },
    Scene {
        widget: "scroll",
        state: "scrolled",
        build: |_| scroll(),
        stage: |s| s.wheel("scroll", -4.0),
    },
    Scene {
        widget: "scroll",
        state: "dragging",
        build: |_| scroll(),
        // The thumb is dragged up and back while held, so the image shows it held where it was pressed.
        stage: |s| {
            s.wheel("scroll", -4.0)?;
            s.drag_thumb("scroll", -10.0)
        },
    },
    Scene {
        widget: "split",
        state: "default",
        build: |_| split(),
        stage: |_| Ok(()),
    },
    Scene {
        widget: "split",
        state: "dragging",
        build: |_| split(),
        stage: |s| s.press("macon.splitter.0"),
    },
    Scene {
        widget: "modal",
        state: "confirm",
        build: |_| modal(),
        // An open modal moves focus to its first focusable widget (Cancel) by itself.
        stage: |s| s.expect_focus("cancel"),
    },
    Scene {
        widget: "text_input",
        state: "states",
        build: |_| text_inputs(),
        stage: |s| s.select_all("selected"),
    },
    Scene {
        widget: "text_area",
        state: "wrapped",
        build: |_| text_area(),
        // The focused field shows its caret.
        stage: |s| s.focus("notes"),
    },
    Scene {
        widget: "table",
        state: "sorted",
        build: |_| table(),
        stage: |_| Ok(()),
    },
    Scene {
        widget: "image",
        state: "fits",
        build: image_fits,
        stage: |_| Ok(()),
    },
    Scene {
        widget: "dock",
        state: "groups",
        build: |_| dock(),
        stage: |_| Ok(()),
    },
];

/// Widgets a gallery page would show but that no scene renders yet: `(widget, reason)`, written into `manifest.json`.
const SKIPPED: &[(&str, &str)] = &[
    (
        "canvas",
        "the application paints it; it has no look of its own",
    ),
    ("virtual_list", "its rows look like those of `list`"),
];

/// Centres `content` on the theme background, `FRAME_PADDING` from the edges.
fn frame(content: El) -> El {
    Element::column(vec![content])
        .fill()
        .padding(Insets::all(FRAME_PADDING))
        .align(Align::Center)
        .justify(Justify::Center)
}

fn button_with(f: fn(El) -> El) -> El {
    frame(f(Element::button("Save changes", ()).with_key("button")))
}

fn button() -> El {
    button_with(|b| b)
}

fn button_tones() -> El {
    let tones = [
        ("Primary", Tone::Primary),
        ("Secondary", Tone::Secondary),
        ("Danger", Tone::Danger),
        ("Ghost", Tone::Ghost),
    ];
    // Two rows of two: one row of four is wider than the preview.
    let button =
        |(label, tone): (&str, Tone)| Element::button(label, ()).tone(tone).with_key(label);
    let [a, b, c, d] = tones.map(button);
    frame(
        Element::column(vec![
            Element::row(vec![a, b]).gap(8.0),
            Element::row(vec![c, d]).gap(8.0),
        ])
        .gap(8.0)
        .align(Align::Center),
    )
}

/// The three states, then a disabled box.
fn checkboxes() -> El {
    let row =
        |key: &'static str, state| Element::checkbox(Checkbox::new(key, state, ())).with_key(key);
    frame(
        Element::column(vec![
            row("Unchecked", CheckState::Unchecked),
            row("Checked", CheckState::Checked),
            row("Mixed", CheckState::Mixed),
            row("Disabled", CheckState::Checked).disabled(true),
        ])
        .gap(4.0),
    )
}

/// Off, on, then a disabled switch.
fn switches() -> El {
    let row = |key: &'static str, on| Element::switch(Switch::new(key, on, ())).with_key(key);
    frame(
        Element::column(vec![
            row("Off", false),
            row("On", true),
            row("Disabled", true).disabled(true),
        ])
        .gap(4.0),
    )
}

/// Empty, just started, half, full, then a disabled bar.
fn progress_bars() -> El {
    let bar = |value| Element::progress_bar(ProgressBar::new(value));
    frame(
        Element::column(vec![
            bar(0.0),
            bar(0.01),
            bar(0.5),
            bar(1.0),
            bar(0.5).disabled(true),
        ])
        .gap(8.0),
    )
}

/// A group with a selected option, then a disabled group.
fn radio_groups() -> El {
    let group = |labels: [&str; 3], selected| {
        Element::radio_group(RadioGroup::new(labels, Some(selected), |_| ()))
    };
    // Side by side: the two groups stacked are taller than the preview.
    frame(
        Element::row(vec![
            group(["Small", "Medium", "Large"], 1).with_key("size"),
            group(["Red", "Green", "Blue"], 0).disabled(true),
        ])
        .gap(32.0),
    )
}

/// Sliders at both ends and in between, then a disabled one.
fn sliders() -> El {
    let slider = |value| Element::slider(Slider::new(value, |_| ()));
    frame(
        Element::column(vec![
            slider(0.0),
            slider(0.4).with_key("volume"),
            slider(1.0),
            slider(0.6).disabled(true),
        ])
        .gap(8.0),
    )
}

fn label_roles() -> El {
    let roles = [
        ("Headline", TextRole::Headline),
        ("Section title", TextRole::Title),
        ("Body text for paragraphs", TextRole::Body),
        ("Caption, secondary detail", TextRole::Caption),
    ];
    // No `TextRole::Mono`: no monospace font is bundled, so it would show Be Vietnam Pro and misrepresent the role.
    frame(
        Element::column(
            roles
                .into_iter()
                .map(|(text, role)| Element::label(text).text_role(role))
                .collect(),
        )
        .gap(4.0),
    )
}

/// The tab bar of the `tabs` scenes (also used to find a tab's rect: [`Stage::hover_tab`]).
fn tab_bar() -> TabBar<()> {
    TabBar::new(vec![
        Tab::new("terminal", "Terminal", ()).status(StatusBadge::new(
            Icon::StatusWorking,
            ColorRole::Success,
            "Running",
        )),
        Tab::new("log", "Build log", ()).closable(()),
    ])
    .selected("log")
}

fn tabs() -> El {
    frame(
        Element::column(vec![
            Element::tab_bar(tab_bar()).with_key("tabs"),
            Element::panel(vec![Element::label("Build finished")])
                .padding(Insets::all(12.0))
                .width(Length::Fill(1.0))
                .height(Length::Fill(1.0)),
        ])
        .width(Length::Fill(1.0))
        .height(Length::Fill(1.0)),
    )
}

fn list() -> El {
    let view = ListView::new(vec![
        ListSection::new(
            "here",
            vec![
                ListItem::new("claude", "claude", ()).leading(StatusBadge::new(
                    Icon::StatusWorking,
                    ColorRole::Success,
                    "Running",
                )),
                ListItem::new("build", "build", ())
                    .leading(
                        StatusBadge::new(Icon::StatusWaiting, ColorRole::Warning, "Waiting")
                            .text("!"),
                    )
                    .selected(true),
                ListItem::new("test", "test", ())
                    .leading(StatusBadge::new(
                        Icon::StatusError,
                        ColorRole::Error,
                        "Failed",
                    ))
                    // Not "2m": the row reserves the trailing text's width with the nominal 0.5 em per character
                    // measure (`tabs::nominal`), so wider real glyphs are clipped; "(12)" fits it.
                    .trailing("(12)"),
            ],
        )
        .title("This machine"),
        ListSection::new("srv", vec![ListItem::new("web", "web", ())])
            .title("server-1")
            .collapsed(true),
    ]);
    // Five 28 dp rows plus 4 dp above and below fill the 148 dp inside the frame exactly.
    frame(
        Element::panel(vec![Element::list(view).with_key("list")])
            .padding(Insets::symmetric(0.0, 4.0))
            .width(Length::Fixed(240.0)),
    )
}

fn scroll() -> El {
    let rows = (1..=12)
        .map(|i| {
            Element::label(format!("Line {i}: output from the build"))
                .padding(Insets::symmetric(8.0, 4.0))
                .width(Length::Fill(1.0))
        })
        .collect();
    frame(
        Element::panel(vec![
            Element::scroll_view(rows)
                .width(Length::Fill(1.0))
                .height(Length::Fill(1.0))
                .with_key("scroll"),
        ])
        .width(Length::Fixed(240.0))
        .height(Length::Fill(1.0)),
    )
}

fn split() -> El {
    let pane = |text: &str, surface| {
        Element::panel(vec![Element::label(text)])
            .surface(surface)
            .radius(0.0)
            .padding(Insets::all(8.0))
            .fill()
    };
    let panes = vec![
        Pane::fixed(pane("Folders", SurfaceRole::SurfaceVariant), 90.0),
        Pane::fill(pane("Files", SurfaceRole::Surface), 1.0),
    ];
    frame(Element::split_pane(SplitPane::row(panes, |_| ())).width(Length::Fixed(240.0)))
}

fn modal() -> El {
    // Top-left, so part of the page shows around the dialog, under the scrim.
    let base = Element::column(vec![
        Element::label("Project files").text_role(TextRole::Title),
        Element::label("notes.md"),
        Element::label("report.pdf"),
        Element::label("summary.txt"),
    ])
    .fill()
    .padding(Insets::all(FRAME_PADDING))
    .gap(4.0);
    let content = Element::column(vec![
        Element::label("Delete this file?").text_role(TextRole::Title),
        Element::label("This cannot be undone.").text_role(TextRole::Caption),
        Element::row(vec![
            Element::button("Cancel", ()).with_key("cancel"),
            Element::button("Delete", ()).tone(Tone::Danger),
        ])
        .gap(8.0),
    ])
    .padding(Insets::all(16.0))
    .gap(8.0);
    Element::stack(vec![
        base,
        Element::modal(Modal::new(content).width(Length::Fixed(240.0))),
    ])
}

/// An empty field with a hint, a filled one, one whose text is selected (by the scene's stage) and a disabled one.
fn text_inputs() -> El {
    let field = |key: &'static str, value: &str| {
        Element::text_input(TextInput::new(value, |_| ()).placeholder("Search files")).with_key(key)
    };
    // Four 32 dp fields and three gaps: 146 of the 148 dp inside the frame.
    frame(
        Element::column(vec![
            field("empty", ""),
            field("filled", "report.pdf"),
            field("selected", "summary.txt"),
            field("disabled", "Read only").disabled(true),
        ])
        .gap(6.0)
        .width(Length::Fixed(240.0)),
    )
}

/// Three paragraphs, one of them wrapped at spaces.
fn text_area() -> El {
    let value = "Release notes\nLong lines wrap at the last space that fits in the field.\nThanks!";
    frame(
        Element::column(vec![
            Element::text_area(TextArea::new(value, |_| ()).rows(4, 4)).with_key("notes"),
        ])
        .width(Length::Fixed(240.0)),
    )
}

/// Files sorted by size, largest first: a right-aligned sorted column, a selected row and a button in every row.
fn table() -> El {
    const FILES: [(&str, &str); 3] = [
        ("photo.png", "842 KB"),
        ("report.pdf", "96 KB"),
        ("notes.md", "12 KB"),
    ];
    const SELECTED: usize = 1;
    let columns = vec![
        TableColumn::fill("Name", 1.0).sort(None),
        // Descending: the bundled fonts have its mark (U+25BE) but not the ascending one (U+25B4).
        TableColumn::fixed("Size", 84.0)
            .align_end()
            .sort(Some(SortOrder::Descending)),
        TableColumn::fixed("Action", 84.0),
    ];
    let rows = VirtualList::new(
        FILES.len(),
        RowHeight::Fixed(36.0),
        |i| Key::new(FILES[i].0),
        |i| {
            let (name, size) = FILES[i];
            VirtualRow::Cells(
                TableRow::new(name, [name, size, ""], ())
                    .selected(i == SELECTED)
                    .widget(2, Element::button("Open", ())),
            )
        },
    )
    .first_selected(Some(SELECTED));
    let table = Table::new(columns, rows, |_| ()).on_sort(|_| ());
    // The 32 dp header and three 36 dp rows.
    frame(Element::table(table).height(Length::Fixed(140.0)))
}

/// The same picture in four equal frames, one per [`ImageFit`]; the frame's surface shows where the picture does not
/// reach.
fn image_fits(picture: &ImageSource) -> El {
    let fits = [
        ("Contain", ImageFit::Contain),
        ("Cover", ImageFit::Cover),
        ("Fill", ImageFit::Fill),
        ("None", ImageFit::None),
    ];
    let cell = |(name, fit): (&str, ImageFit)| {
        Element::column(vec![
            Element::image(Image::new(picture.clone()).fit(fit))
                .width(Length::Fixed(66.0))
                .height(Length::Fixed(100.0))
                .surface(SurfaceRole::SurfaceVariant),
            Element::label(name).text_role(TextRole::Caption),
        ])
        .gap(4.0)
        .align(Align::Center)
    };
    frame(Element::row(fits.into_iter().map(cell).collect()).gap(8.0))
}

/// Three groups of tabs, one above and two side by side below, with the splitters between them. Two tabs need the full
/// width: in a narrower group they overflow and the bar cuts the second one.
fn dock() -> El {
    let tabs = |panels: &[&str]| DockSpec::Tabs {
        panels: panels.iter().copied().map(Key::new).collect(),
        active: 0,
    };
    let split = |axis, ratio, first, second| DockSpec::Split {
        axis,
        ratio,
        first: Box::new(first),
        second: Box::new(second),
    };
    let below = split(SplitAxis::Row, 0.4, tabs(&["Files"]), tabs(&["Output"]));
    let above = tabs(&["main.rs", "lib.rs"]);
    let tree = DockTree::from_spec(split(SplitAxis::Column, 0.5, above, below))
        .expect("the fixed layout is valid");
    let panel = |key: &Key| {
        let text = match key.as_str() {
            "Files" => "src",
            "Output" => "Build finished",
            _ => "fn main() {}",
        };
        Element::column(vec![Element::label(text)])
            .surface(SurfaceRole::Surface)
            .padding(Insets::symmetric(8.0, 6.0))
    };
    let dock = Dock::new(&tree, |key| DockTab::new(key.as_str()), panel, |_| ());
    // Smaller than the default minimum, which three groups in this preview could not have.
    frame(Element::dock(dock.min_group(Size::new(80.0, 60.0))))
}

/// Pixel size of [`picture`].
const PICTURE: (u32, u32) = (192, 128);
/// Pixels of [`picture`] per dp: its natural size is 48x32 dp, smaller than the frames of [`image_fits`].
const PICTURE_DENSITY: f32 = 4.0;

/// The picture of the `image` scene, computed here so that the repository holds no image file: a sun over two hills.
/// The round sun shows whether a fit keeps the aspect ratio.
fn picture() -> Result<DecodedImage, String> {
    /// Samples per pixel along each axis, for smooth edges.
    const GRID: u32 = 4;
    let (width, height) = PICTURE;
    let at = |pixel: u32, sample: u32| {
        (pixel as f32 + (sample as f32 + 0.5) / GRID as f32) / height as f32
    };
    let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
    for y in 0..height {
        for x in 0..width {
            let mut sum = [0.0f32; 3];
            for sample in 0..GRID * GRID {
                let color = landscape(at(x, sample % GRID), at(y, sample / GRID));
                for (total, channel) in sum.iter_mut().zip(color) {
                    *total += channel;
                }
            }
            rgba.extend(sum.map(|total| (total / (GRID * GRID) as f32).round() as u8));
            rgba.push(255);
        }
    }
    DecodedImage::from_rgba8(width, height, rgba).map_err(|e| format!("picture: {e}"))
}

/// Colour (0 to 255) of the landscape at `(x, y)`, in picture heights from the top left. Only basic arithmetic, so every
/// machine computes the same picture.
fn landscape(x: f32, y: f32) -> [f32; 3] {
    let inside = |cx: f32, cy: f32, r: f32| {
        let (dx, dy) = (x - cx, y - cy);
        dx * dx + dy * dy <= r * r
    };
    if inside(0.3, 1.55, 0.85) {
        [46.0, 125.0, 80.0]
    } else if inside(1.15, 1.35, 0.75) {
        [88.0, 166.0, 110.0]
    } else if inside(0.95, 0.32, 0.18) {
        [255.0, 200.0, 60.0]
    } else {
        // The sky gets lighter towards the horizon.
        [70.0 + 130.0 * y, 140.0 + 80.0 * y, 220.0 + 25.0 * y]
    }
}

// ---------------------------------------------------------------------------------------------
// Staging interaction state
// ---------------------------------------------------------------------------------------------

/// The `Ui` of one preview: a fixed tree in a fixed theme. Messages are ignored, so nothing changes the tree.
struct Preview {
    build: Box<dyn Fn() -> El>,
    theme: Theme,
}

impl Ui for Preview {
    type Msg = ();

    fn update(&mut self, (): ()) {}

    fn view(&self) -> El {
        (self.build)()
    }

    fn theme(&self) -> Theme {
        self.theme
    }
}

/// Drives a preview into an interaction state with real input events (pointer, keyboard, wheel) through `UiApp`'s own
/// dispatch, so hover, press, focus, the list's active row and scroll offsets are set exactly as at run time.
///
/// Every action also records the state it must produce ([`Expect`]). Once the frame is built, [`Stage::verify`] reads
/// that state back from the runtime and the layout and fails if any of it is missing, or if state no action asked for
/// is present (a hovered widget without pointer input, focus or pointer capture nobody declared). A scene that names a
/// missing key or does not reach its state fails the run.
struct Stage<'a> {
    harness: &'a mut Harness<Preview>,
    ids: Vec<WidgetId>,
    expect: Vec<Expect>,
    /// Whether any pointer event was sent (without one nothing may be hovered).
    pointer_moved: bool,
}

/// A state a scene must be in when its frame is drawn. Keys are widget keys of the scene.
#[derive(Debug)]
enum Expect {
    /// The pointer is over the widget (`UiRuntime::hovered`, `WidgetState::hovered`).
    Hovered(String),
    /// The pointer is over tab `index` of a tab bar (`WidgetState::hover_part`, committed just before drawing).
    HoveredTab(String, usize),
    /// The primary button is held on the widget: it is pressed and holds the pointer capture.
    Pressed(String),
    /// The widget has keyboard focus (`UiRuntime::focused`, `WidgetState::focused`).
    Focused(String),
    /// The list's active row has this item key (`WidgetState::active_item`).
    ActiveItem(String, &'static str),
    /// The scroll view's applied offset (dp) in the drawn layout, and the offset the runtime stores for it.
    Scrolled(String, f32),
    /// Moving the pointer `.1` dp with the thumb held scrolled the view to `.2` dp. Checked by [`Stage::drag_thumb`]
    /// while staging (the drawn frame is back at the press point), and listed with the facts of the frame.
    Dragged(String, f32, f32),
    /// The text field has this text selected (`WidgetState::edit`).
    Selected(String, String),
}

impl Stage<'_> {
    /// The one widget whose own key is `key`.
    fn id(&self, key: &str) -> Result<WidgetId, String> {
        let want = Segment::Keyed(Key::new(key));
        let found: Vec<&WidgetId> = self
            .ids
            .iter()
            .filter(|id| id.path().last() == Some(&want))
            .collect();
        match found.as_slice() {
            [id] => Ok((*id).clone()),
            _ => Err(format!("scene has {} widgets keyed {key:?}", found.len())),
        }
    }

    fn rect(&self, key: &str) -> Result<Rect, String> {
        let id = self.id(key)?;
        self.harness
            .rect_of(&id)
            .ok_or_else(|| format!("{key:?} is not laid out"))
    }

    fn state(&self, key: &str) -> Result<&WidgetState, String> {
        let id = self.id(key)?;
        self.harness
            .ui_app()
            .runtime()
            .state(&id)
            .ok_or_else(|| format!("{key:?} has no runtime state"))
    }

    fn hover_point(&mut self, p: Point) {
        self.pointer_moved = true;
        self.harness.hover(p);
    }

    /// Moves the pointer over the centre of `key`.
    fn hover(&mut self, key: &str) -> Result<(), String> {
        let r = self.rect(key)?;
        self.hover_point(centre(r));
        self.expect.push(Expect::Hovered(key.to_owned()));
        Ok(())
    }

    /// Moves the pointer over the centre of tab `index` of the tab bar `key` (built by [`tab_bar`]), using the bar's
    /// own geometry (`TabBar::strip`, which hit-testing and painting use too).
    fn hover_tab(&mut self, key: &str, index: usize) -> Result<(), String> {
        let id = self.id(key)?;
        let rect = self.rect(key)?;
        let offset = self
            .harness
            .ui_app()
            .runtime()
            .scroll_offset(&id)
            .unwrap_or(0.0);
        let theme = self.harness.app().theme;
        let strip = tab_bar().strip(rect, offset, &theme, SCALE);
        if index >= strip.count() {
            return Err(format!(
                "{key:?} has {} tabs, no tab {index}",
                strip.count()
            ));
        }
        let target = centre(strip.tab_rect(index));
        if strip.tab_at(target) != Some(index) {
            return Err(format!("the centre of tab {index} of {key:?} is not on it"));
        }
        self.hover_point(target);
        self.expect.push(Expect::HoveredTab(key.to_owned(), index));
        Ok(())
    }

    /// Holds the primary button down over the centre of `key` (no release).
    fn press(&mut self, key: &str) -> Result<(), String> {
        let p = centre(self.rect(key)?);
        self.press_at(p);
        self.expect.push(Expect::Pressed(key.to_owned()));
        Ok(())
    }

    /// Drags the scroll thumb of `key`: holds the primary button down on it, moves the pointer `dy` dp and checks that
    /// the view followed, then moves the pointer back to where it pressed, still holding the button. The frame then
    /// shows the thumb held at its starting place.
    ///
    /// While the pointer is `dy` away, the offset must be the starting one plus `dy / travel × max_offset` (clamped),
    /// both as stored by the runtime and as applied in a fresh layout, and must differ from the starting one. Back at
    /// the press point, the drag returns to its starting offset: the scroll view's [`Expect::Scrolled`] (from an earlier
    /// wheel, or declared here at the starting offset) checks that with the rest of the frame.
    fn drag_thumb(&mut self, key: &str, dy: f32) -> Result<(), String> {
        let id = self.id(key)?;
        let info = self
            .harness
            .layout()
            .get(&id)
            .and_then(|node| node.scroll)
            .ok_or_else(|| format!("{key:?} is not a scroll view"))?;
        let thumb = info
            .thumb
            .ok_or_else(|| format!("{key:?} has no scroll thumb"))?;
        // The thumb's travel: the track less the thumb, both on the physical pixel grid (`ScrollInfo::thumb`).
        let travel = info.track.size.height - thumb.size.height;
        let start = info.offset;
        let want = (start + dy / travel * info.max_offset).clamp(0.0, info.max_offset);
        let near = |v: Option<f32>, want: f32| v.is_some_and(|v| (v - want).abs() <= 0.5 / SCALE);
        if near(Some(want), start) {
            return Err(format!(
                "a {dy} dp drag does not move {key:?} (offset {start}, max {})",
                info.max_offset
            ));
        }
        let p = centre(thumb);
        self.press_at(p);
        self.expect.push(Expect::Pressed(key.to_owned()));
        self.hover_point(Point::new(p.x, p.y + dy));
        self.harness.render();
        let stored = self.harness.ui_app().runtime().scroll_offset(&id);
        let applied = self
            .harness
            .layout()
            .get(&id)
            .and_then(|node| node.scroll)
            .map(|info| info.offset);
        if !near(stored, want) || !near(applied, want) {
            return Err(format!(
                "dragging the thumb of {key:?} {dy} dp should scroll it from {start} to {want} dp; stored \
                 {stored:?}, drawn {applied:?}"
            ));
        }
        self.hover_point(p);
        if !self
            .expect
            .iter()
            .any(|e| matches!(e, Expect::Scrolled(k, _) if k == key))
        {
            self.expect.push(Expect::Scrolled(key.to_owned(), start));
        }
        self.expect.push(Expect::Dragged(key.to_owned(), dy, want));
        Ok(())
    }

    fn press_at(&mut self, p: Point) {
        self.hover_point(p);
        self.harness.send(PlatformEvent::PointerButton {
            button: PointerButton::Primary,
            state: ButtonState::Pressed,
            position: p,
        });
    }

    /// Turns the wheel `lines` lines over the centre of `key` (negative scrolls towards the end). The offset it must
    /// reach is the current one moved by `lines` times the theme's `scroll_line_height`, clamped to the scroll range;
    /// a wheel that would not move the view is an error.
    fn wheel(&mut self, key: &str, lines: f32) -> Result<(), String> {
        let id = self.id(key)?;
        let info = self
            .harness
            .layout()
            .get(&id)
            .and_then(|node| node.scroll)
            .ok_or_else(|| format!("{key:?} is not a scroll view"))?;
        let step = self.harness.app().theme.typography.scroll_line_height;
        let want = (info.offset - lines * step).clamp(0.0, info.max_offset);
        if want == info.offset {
            return Err(format!(
                "a {lines} line wheel does not move {key:?} (offset {}, max {})",
                info.offset, info.max_offset
            ));
        }
        let p = centre(self.rect(key)?);
        self.pointer_moved = true;
        self.harness.scroll_at(p, lines);
        self.expect
            .retain(|e| !matches!(e, Expect::Scrolled(k, _) if k == key));
        self.expect.push(Expect::Scrolled(key.to_owned(), want));
        Ok(())
    }

    /// Presses Tab until `key` has keyboard focus.
    fn focus(&mut self, key: &str) -> Result<(), String> {
        let id = self.id(key)?;
        for _ in 0..=self.ids.len() {
            if self.harness.focused() == Some(id.clone()) {
                self.expect.push(Expect::Focused(key.to_owned()));
                return Ok(());
            }
            self.harness.press("Tab");
        }
        Err(format!("Tab never reaches {key:?}"))
    }

    /// Focuses the text field `key` and selects all of its text with Ctrl+A; an empty field is an error.
    fn select_all(&mut self, key: &str) -> Result<(), String> {
        self.focus(key)?;
        self.harness.press("Ctrl+A");
        let edit = self.state(key)?.edit.as_ref();
        let text = edit.map_or("", |edit| edit.text()).to_owned();
        if text.is_empty() {
            return Err(format!("{key:?} has no text to select"));
        }
        self.expect.push(Expect::Selected(key.to_owned(), text));
        Ok(())
    }

    /// Declares that `key` has keyboard focus without sending input (a modal's initial focus, focus by a press).
    fn expect_focus(&mut self, key: &str) -> Result<(), String> {
        self.id(key)?;
        self.expect.push(Expect::Focused(key.to_owned()));
        Ok(())
    }

    /// Declares the active row of the list `key`.
    fn expect_active(&mut self, key: &str, item: &'static str) -> Result<(), String> {
        self.id(key)?;
        self.expect.push(Expect::ActiveItem(key.to_owned(), item));
        Ok(())
    }

    /// Checks the state of the frame just built against what the scene declared; returns the facts checked, in a
    /// fixed form for the manifest (`"idle"` when the scene declared nothing).
    fn verify(&self) -> Result<String, String> {
        let runtime = self.harness.ui_app().runtime();
        let key_of = |id: Option<&WidgetId>| -> String {
            id.and_then(|id| id.path().last().cloned())
                .map_or_else(|| "nothing".to_owned(), |s| format!("{s:?}"))
        };
        let declared = |f: fn(&Expect) -> bool| self.expect.iter().any(f);
        if !self.pointer_moved && runtime.hovered().is_some() {
            return Err(format!(
                "{} is hovered without pointer input",
                key_of(runtime.hovered())
            ));
        }
        if !declared(|e| matches!(e, Expect::Focused(_))) && runtime.focused().is_some() {
            return Err(format!(
                "{} has focus the scene did not declare",
                key_of(runtime.focused())
            ));
        }
        if !declared(|e| matches!(e, Expect::Pressed(_))) && runtime.capture().owner().is_some() {
            return Err(format!(
                "{} holds the pointer capture the scene did not declare",
                key_of(runtime.capture().owner())
            ));
        }
        let mut facts = Vec::new();
        for expect in &self.expect {
            let fact = match expect {
                Expect::Hovered(key) => {
                    let id = self.id(key)?;
                    if runtime.hovered() != Some(&id) || !self.state(key)?.hovered {
                        return Err(format!(
                            "{key:?} should be hovered, {} is",
                            key_of(runtime.hovered())
                        ));
                    }
                    format!("hovered={key}")
                }
                Expect::HoveredTab(key, index) => {
                    let id = self.id(key)?;
                    let part = self.state(key)?.hover_part;
                    if runtime.hovered() != Some(&id) || part != Some(*index) {
                        return Err(format!(
                            "tab {index} of {key:?} should be hovered; hovered widget {}, tab {part:?}",
                            key_of(runtime.hovered())
                        ));
                    }
                    format!("hovered={key}[tab {index}]")
                }
                Expect::Pressed(key) => {
                    let id = self.id(key)?;
                    if !self.state(key)?.pressed || runtime.capture().owner() != Some(&id) {
                        return Err(format!(
                            "{key:?} should be pressed and hold the pointer capture (capture: {})",
                            key_of(runtime.capture().owner())
                        ));
                    }
                    format!("pressed={key}")
                }
                Expect::Focused(key) => {
                    let id = self.id(key)?;
                    if runtime.focused() != Some(&id) || !self.state(key)?.focused {
                        return Err(format!(
                            "{key:?} should have focus, {} has",
                            key_of(runtime.focused())
                        ));
                    }
                    format!("focused={key}")
                }
                Expect::ActiveItem(key, item) => {
                    let active = self.state(key)?.active_item.clone();
                    if active.as_ref().map(Key::as_str) != Some(*item) {
                        return Err(format!(
                            "the active row of {key:?} should be {item:?}, is {active:?}"
                        ));
                    }
                    format!("active_item={key}[{item}]")
                }
                Expect::Scrolled(key, want) => {
                    let id = self.id(key)?;
                    let stored = runtime.scroll_offset(&id);
                    let applied = self
                        .harness
                        .layout()
                        .get(&id)
                        .and_then(|node| node.scroll)
                        .map(|info| info.offset);
                    // The applied offset is snapped to physical pixels: within half a pixel of the target.
                    let near = |v: Option<f32>| v.is_some_and(|v| (v - want).abs() <= 0.5 / SCALE);
                    if !near(stored) || !near(applied) {
                        return Err(format!(
                            "{key:?} should be scrolled to {want} dp; stored {stored:?}, drawn {applied:?}"
                        ));
                    }
                    format!("scroll_offset={key}[{want} dp]")
                }
                Expect::Dragged(key, dy, reached) => {
                    format!("dragged={key}[{dy} dp to {reached} dp]")
                }
                Expect::Selected(key, want) => {
                    let edit = self.state(key)?.edit.as_ref();
                    let selected = edit.map(|edit| edit.selected_text());
                    if selected != Some(want.as_str()) {
                        return Err(format!(
                            "{key:?} should have {want:?} selected, has {selected:?}"
                        ));
                    }
                    format!("selected_text={key}[{want}]")
                }
            };
            facts.push(fact);
        }
        Ok(if facts.is_empty() {
            "idle".to_owned()
        } else {
            facts.join(", ")
        })
    }
}

fn centre(r: Rect) -> Point {
    Point::new(
        r.origin.x + r.size.width / 2.0,
        r.origin.y + r.size.height / 2.0,
    )
}

// ---------------------------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------------------------

struct Rendered {
    name: String,
    widget: &'static str,
    state: &'static str,
    theme: &'static str,
    file: String,
    width: u32,
    height: u32,
    png: Vec<u8>,
    /// What [`Stage::verify`] checked on the frame this image draws.
    verified_state: String,
}

/// Text system with only the bundled fonts: Be Vietnam Pro for every generic family, the symbol font as fallback.
fn text_system() -> Result<TextSystem, String> {
    let mut text = TextSystem::with_font_data(TEXT_FONT.to_vec()).map_err(|e| e.to_string())?;
    let symbols = text
        .load_font(SYMBOL_FONT.to_vec())
        .map_err(|e| e.to_string())?;
    text.set_font_config(FontConfig::default().with_fallback(vec![symbols]))
        .map_err(|e| e.to_string())?;
    Ok(text)
}

/// The themes every scene is drawn in, with their file name part, in manifest order.
fn themes() -> [(&'static str, Theme); 2] {
    [("light", Theme::light()), ("dark", Theme::dark())]
}

/// Runs the tree of `build` in `theme`, stages it with `drive`, builds one frame and verifies the state of that frame.
/// Returns the harness (whose presented list is the verified frame) and the verified facts.
fn staged(
    build: impl Fn() -> El + 'static,
    theme: Theme,
    drive: impl FnOnce(&mut Stage<'_>) -> Result<(), String>,
) -> Result<(Harness<Preview>, String), String> {
    let ids = resolve_ids(&build())
        .map_err(|e| format!("ids: {e}"))?
        .into_iter()
        .map(|w| w.id)
        .collect();
    let preview = Preview {
        build: Box::new(build),
        theme,
    };
    let mut harness = Harness::builder(preview, LOGICAL)
        .scale(SCALE)
        .measure(text_system()?)
        .start();
    let mut stage = Stage {
        harness: &mut harness,
        ids,
        expect: Vec::new(),
        pointer_moved: false,
    };
    drive(&mut stage)?;
    stage.harness.render();
    let verified = stage.verify()?;
    Ok((harness, verified))
}

/// Renders every scene in both themes into `dir`, returning the images in manifest order.
fn render_all(renderer: &mut OffscreenRenderer, dir: &Path) -> Result<Vec<Rendered>, String> {
    let mut text = text_system()?;
    let texture = renderer
        .create_texture_blocking(&picture()?)
        .map_err(|e| format!("picture: {e}"))?;
    let source = ImageSource::new(texture, PICTURE.0, PICTURE.1).density(PICTURE_DENSITY);
    let mut out = Vec::new();
    for scene in SCENES {
        for (theme_name, theme) in themes() {
            let name = format!("{}-{}", scene.widget, scene.state);
            let file = format!("{name}-{theme_name}@{SCALE}x.png");
            let (build, picture) = (scene.build, source.clone());
            let (harness, verified_state) = staged(move || build(&picture), theme, scene.stage)
                .map_err(|e| format!("{file}: {e}"))?;
            let list = harness
                .presented()
                .ok_or_else(|| format!("{file}: no frame presented"))?;
            let missing_before = text.stats().glyphs_missing;
            let image = renderer
                .render(
                    list,
                    LOGICAL,
                    SCALE,
                    theme.colors.background,
                    Some(&mut text),
                )
                .map_err(|e| format!("{name}: render: {e}"))?;
            let missing = text.stats().glyphs_missing - missing_before;
            if missing != 0 {
                return Err(format!(
                    "{file}: {missing} glyph(s) missing from the bundled fonts"
                ));
            }
            let path = dir.join(&file);
            image
                .write_png(&path)
                .map_err(|e| format!("{file}: write: {e}"))?;
            let png = std::fs::read(&path).map_err(|e| format!("{file}: read back: {e}"))?;
            out.push(Rendered {
                name,
                widget: scene.widget,
                state: scene.state,
                theme: theme_name,
                file,
                width: image.width,
                height: image.height,
                png,
                verified_state,
            });
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// Manifest
// ---------------------------------------------------------------------------------------------

/// Revision of `macon-engine` in the workspace lock file (`source = "git+...?rev=<rev>#<sha>"`).
fn engine_rev() -> Option<String> {
    let mut lines = CARGO_LOCK.lines();
    while let Some(line) = lines.next() {
        if line.trim() != "name = \"macon-engine\"" {
            continue;
        }
        for line in lines.by_ref() {
            if line.trim().is_empty() || line.starts_with("[[") {
                break;
            }
            if let Some(source) = line.trim().strip_prefix("source = \"") {
                return source
                    .trim_end_matches('"')
                    .rsplit_once('#')
                    .map(|(_, sha)| sha.to_owned());
            }
        }
    }
    None
}

/// The macon-ui revision for the manifest: `--ui-rev`, which is required. It is the full sha of the commit the binary
/// was built from, with `-dirty` appended when the built tree had uncommitted changes.
///
/// It is not read from git here: at run time `HEAD` may no longer be the commit the binary was built from (another
/// checkout, uncommitted edits), and the remote build copies the tree without `.git`. Nor at build time: that needs a
/// build script in the `macon-ui` library crate, which would run for every build of the library (the repo has none)
/// and would still see no `.git` in the remote copy where the official images are made.
fn ui_rev(arg: Option<String>) -> Result<String, String> {
    let rev = arg.ok_or(
        "--ui-rev is required: the full git sha the binary was built from, plus -dirty if the tree had changes",
    )?;
    let (sha, dirty) = match rev.strip_suffix("-dirty") {
        Some(sha) => (sha, true),
        None => (rev.as_str(), false),
    };
    if sha.len() != 40 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!(
            "--ui-rev must be a 40-digit git sha, optionally followed by -dirty; got {rev:?}"
        ));
    }
    let sha = sha.to_ascii_lowercase();
    Ok(if dirty { format!("{sha}-dirty") } else { sha })
}

fn json_str(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// What kind of adapter drew the images. `OffscreenConfig::with_prefer_software(true)` makes the engine request the
/// adapter with wgpu's `force_fallback_adapter`, and wgpu (wgpu-core 31, `Instance::request_adapter`) then keeps only
/// adapters whose device type is `Cpu`: a hardware adapter cannot be chosen, so every adapter this run accepts is a
/// software one. The engine does not expose the device type itself; its adapter name goes into `adapter`.
const BACKEND: &str = "software (wgpu fallback adapter, device type Cpu)";

fn manifest(images: &[Rendered], engine_rev: &str, ui_rev: &str, adapter: &str) -> String {
    let mut m = String::from("{\n  \"renderer\": {\n");
    let fonts: Vec<String> = FONTS.iter().map(|f| json_str(f)).collect();
    let _ = writeln!(m, "    \"engine_rev\": {},", json_str(engine_rev));
    let _ = writeln!(m, "    \"ui_rev\": {},", json_str(ui_rev));
    let _ = writeln!(m, "    \"backend\": {},", json_str(BACKEND));
    let _ = writeln!(m, "    \"adapter\": {},", json_str(adapter));
    let _ = writeln!(m, "    \"fonts\": [{}],", fonts.join(", "));
    let _ = writeln!(m, "    \"generated_by\": \"gallery_render\"");
    m.push_str("  },\n  \"images\": [\n");
    for (i, image) in images.iter().enumerate() {
        let _ = write!(
            m,
            "    {{\"name\": {}, \"widget\": {}, \"state\": {}, \"theme\": {}, \"file\": {}, \"width\": {}, \
             \"height\": {}, \"scale\": {}, \"sha256\": {}, \"verified_state\": {}}}",
            json_str(&image.name),
            json_str(image.widget),
            json_str(image.state),
            json_str(image.theme),
            json_str(&image.file),
            image.width,
            image.height,
            SCALE,
            json_str(&sha256_hex(&image.png)),
            json_str(&image.verified_state),
        );
        m.push_str(if i + 1 < images.len() { ",\n" } else { "\n" });
    }
    m.push_str("  ],\n  \"skipped\": [\n");
    for (i, (widget, reason)) in SKIPPED.iter().enumerate() {
        let _ = write!(
            m,
            "    {{\"widget\": {}, \"reason\": {}}}",
            json_str(widget),
            json_str(reason)
        );
        m.push_str(if i + 1 < SKIPPED.len() { ",\n" } else { "\n" });
    }
    m.push_str("  ]\n}\n");
    m
}

// ---------------------------------------------------------------------------------------------
// SHA-256 (FIPS 180-4), so the manifest needs no extra dependency
// ---------------------------------------------------------------------------------------------

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut message = data.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for block in message.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, word) in block.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for (k, wi) in K.iter().zip(w) {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(*k)
                .wrapping_add(wi);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (state, v) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *state = state.wrapping_add(v);
        }
    }
    let mut out = [0u8; 32];
    for (chunk, word) in out.chunks_exact_mut(4).zip(h) {
        chunk.copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn sha256_hex(data: &[u8]) -> String {
    sha256(data).iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// Known-answer test (FIPS 180-4 examples): run before trusting any digest in the manifest.
fn sha256_self_test() -> Result<(), String> {
    let cases: [(&[u8], &str); 3] = [
        (
            b"",
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
        ),
        (
            b"abc",
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        ),
        (
            b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1",
        ),
    ];
    for (input, want) in cases {
        let got = sha256_hex(input);
        if got != want {
            return Err(format!("sha256 self-test failed for {input:?}: {got}"));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Command line
// ---------------------------------------------------------------------------------------------

#[derive(Debug)]
struct Args {
    out: PathBuf,
    check: bool,
    ui_rev: Option<String>,
    any_adapter: bool,
}

const USAGE: &str =
    "usage: gallery_render --out <dir> --ui-rev <git sha>[-dirty] [--check] [--any-adapter]";

/// Parses the arguments after the program name. They are read as `OsString`, so a non-Unicode argument is an error
/// rather than a panic, and the `--out` directory is kept as given (it may be any path the platform allows).
///
/// The value of `--out` or `--ui-rev` is the next argument, which must not start with `--`: in
/// `--out --check --ui-rev <sha>` the value is missing, and taking `--check` as the directory would silently drop the
/// check. A directory whose name starts with `--` can be given as `./--name`.
fn parse_args(args: impl IntoIterator<Item = OsString>) -> Result<Args, String> {
    let mut out = None;
    let mut check = false;
    let mut ui_rev = None;
    let mut any_adapter = false;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let arg = arg
            .into_string()
            .map_err(|a| format!("argument {a:?} is not valid Unicode\n{USAGE}"))?;
        match arg.as_str() {
            "--out" => {
                out = Some(PathBuf::from(flag_value(
                    &mut args,
                    "--out",
                    "a directory",
                )?))
            }
            "--check" => check = true,
            "--ui-rev" => {
                let rev = flag_value(&mut args, "--ui-rev", "a git sha")?;
                ui_rev = Some(
                    rev.into_string()
                        .map_err(|v| format!("--ui-rev {v:?} is not valid Unicode"))?,
                );
            }
            "--any-adapter" => any_adapter = true,
            other => return Err(format!("unknown argument {other:?}\n{USAGE}")),
        }
    }
    Ok(Args {
        out: out.ok_or(USAGE)?,
        check,
        ui_rev,
        any_adapter,
    })
}

/// The value after `flag`: the next argument, unless it is missing or is itself a flag (starts with `--`).
fn flag_value(
    args: &mut impl Iterator<Item = OsString>,
    flag: &str,
    what: &str,
) -> Result<OsString, String> {
    match args.next() {
        Some(v) if !v.as_encoded_bytes().starts_with(b"--") => Ok(v),
        Some(v) => Err(format!(
            "{flag} needs {what}, got {v:?} (a directory with that name can be written ./{})\n{USAGE}",
            v.to_string_lossy()
        )),
        None => Err(format!("{flag} needs {what}\n{USAGE}")),
    }
}

// ---------------------------------------------------------------------------------------------
// Publishing: all or nothing
// ---------------------------------------------------------------------------------------------

/// Builds a result with `produce` in a private staging directory next to `out`, then publishes it as `out` with one
/// `rename`, so `out` never holds a partial or unchecked set:
///
/// - `out` must be absent or an empty directory (checked first, so a doomed run fails before rendering);
/// - the staging directory (`.<out name>.staging-<pid>-<n>` in `out`'s parent, so the rename stays on one file system)
///   is created with `create_dir`, which fails if it exists: no two runs share one;
/// - any error from `produce`, or from publishing, removes the staging directory and leaves `out` as it was (a
///   staging directory that cannot be removed is reported on stderr);
/// - publishing moves an existing, still empty `out` aside to `.<out name>.replaced-<pid>-<n>` with one `rename`,
///   renames the staging directory to `out`, and only then removes the set-aside directory. If the staging rename
///   fails, the set-aside directory is renamed back to `out` (the same directory, not a new one). A run that loses a
///   race finds `out` non-empty and fails: the emptiness check refuses it, the set-aside directory turns out not to be
///   empty (it is put back), or `rename` does (a directory cannot replace a non-empty one), so only one run's set is
///   ever in `out`.
///
/// A killed process can leave its staging directory behind (never a partial `out`); it can be deleted by hand. Killed
/// between the two renames, it also leaves `out` missing and the original empty directory at its set-aside name.
fn publish<T>(out: &Path, produce: impl FnOnce(&Path) -> Result<T, String>) -> Result<T, String> {
    ensure_free(out)?;
    let staging = Staging::create(out)?;
    let value = produce(&staging.path)?;
    staging.commit(out)?;
    Ok(value)
}

/// `out` is absent or an empty directory.
fn ensure_free(out: &Path) -> Result<(), String> {
    match std::fs::read_dir(out) {
        Ok(mut entries) => match entries.next() {
            None => Ok(()),
            Some(_) => Err(format!("{} is not empty", out.display())),
        },
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("{} is not a usable directory: {e}", out.display())),
    }
}

/// The private directory a run builds its result in; removed on drop unless published.
struct Staging {
    path: PathBuf,
    published: bool,
}

impl Staging {
    fn create(out: &Path) -> Result<Self, String> {
        let path = private_sibling(out, "staging")?;
        std::fs::create_dir(&path).map_err(|e| format!("create {}: {e}", path.display()))?;
        Ok(Self {
            path,
            published: false,
        })
    }

    /// Publishes the staging directory as `out` (see [`publish`]). An existing `out` is not deleted first: it is moved
    /// aside to a private name next to it, checked to be still empty, and removed only once the staging directory has
    /// taken its place. If publishing fails, it is moved back, so `out` is the directory it was.
    fn commit(mut self, out: &Path) -> Result<(), String> {
        let busy = || format!("{} is no longer empty (another run?)", out.display());
        // Most races are caught here, before anything is moved.
        ensure_free(out).map_err(|_| busy())?;
        let aside = private_sibling(out, "replaced")?;
        let aside = match std::fs::rename(out, &aside) {
            Ok(()) => Some(aside),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => return Err(format!("move {} aside: {e}", out.display())),
        };
        if let Some(aside) = &aside
            && !std::fs::read_dir(aside).is_ok_and(|mut entries| entries.next().is_none())
        {
            // Filled after the check above: put it back untouched.
            return Err(restore(aside, out, busy()));
        }
        if let Err(e) = std::fs::rename(&self.path, out) {
            let error = format!(
                "publish {}: {e} (another run may have published it first)",
                out.display()
            );
            return Err(match &aside {
                Some(aside) => restore(aside, out, error),
                None => error,
            });
        }
        self.published = true;
        if let Some(aside) = aside
            && let Err(e) = std::fs::remove_dir(&aside)
        {
            eprintln!(
                "gallery_render: published, but the empty directory that was {} is left at {}: {e}",
                out.display(),
                aside.display()
            );
        }
        Ok(())
    }
}

/// Moves the original `out`, set aside at `aside`, back after publishing failed. Returns `error`, extended if it could
/// not be put back (the message then says where it is).
fn restore(aside: &Path, out: &Path, error: String) -> String {
    match std::fs::rename(aside, out) {
        Ok(()) => error,
        Err(e) => format!(
            "{error}; the original {} could not be put back and is at {}: {e}",
            out.display(),
            aside.display()
        ),
    }
}

/// `.<out name>.<tag>-<pid>-<n>` in `out`'s parent (created if missing): a name no other run uses, on the file system
/// of `out`, so a `rename` between the two is one step.
fn private_sibling(out: &Path, tag: &str) -> Result<PathBuf, String> {
    let name = out
        .file_name()
        .ok_or_else(|| format!("--out {} does not name a directory", out.display()))?;
    let parent = match out.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    std::fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
    static NEXT: AtomicU32 = AtomicU32::new(0);
    Ok(parent.join(format!(
        ".{}.{tag}-{}-{}",
        name.to_string_lossy(),
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )))
}

impl Drop for Staging {
    fn drop(&mut self) {
        if self.published {
            return;
        }
        match std::fs::remove_dir_all(&self.path) {
            Ok(()) => {}
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => eprintln!(
                "gallery_render: could not remove the staging directory {}: {e}; delete it by hand",
                self.path.display()
            ),
        }
    }
}

/// A renderer on a software adapter (see [`BACKEND`]).
fn new_renderer() -> Result<OffscreenRenderer, String> {
    OffscreenRenderer::new(OffscreenConfig::new().with_prefer_software(true))
        .map_err(|e| format!("offscreen renderer: {e}"))
}

/// Only llvmpipe (lavapipe) is accepted by default: images are promised byte-identical on one software rasteriser, and
/// home1's lavapipe is the reference. `--any-adapter` accepts another (still software) adapter; the manifest then names
/// it in `adapter`.
fn accept_adapter(adapter: &str, any_adapter: bool) -> Result<(), String> {
    if adapter.contains("llvmpipe") || any_adapter {
        Ok(())
    } else {
        Err(format!(
            "adapter {adapter:?} is not llvmpipe (lavapipe); pass --any-adapter to accept it"
        ))
    }
}

/// `--check`'s second renderer must report the adapter name of the first. Only the name is compared: the engine exposes
/// nothing else about the adapter, so two adapters or drivers with one name are not told apart (the PNG bytes are
/// still compared on their own).
fn same_adapter(first: &str, second: &str) -> Result<(), String> {
    if first == second {
        Ok(())
    } else {
        Err(format!(
            "--check: second pass got an adapter named {second:?}, first pass {first:?}"
        ))
    }
}

fn run() -> Result<(), String> {
    let args = parse_args(std::env::args_os().skip(1))?;
    sha256_self_test()?;
    let engine_rev = engine_rev().ok_or("no macon-engine git source in Cargo.lock")?;
    let ui_rev = ui_rev(args.ui_rev.clone())?;
    let count = publish(&args.out, |dir| {
        build(dir, &engine_rev, &ui_rev, args.check, args.any_adapter)
    })?;
    eprintln!("published {count} images and manifest.json");
    Ok(())
}

/// Renders every image into `dir`, runs `--check` if asked, and writes `manifest.json` last. `dir` is the staging
/// directory of [`publish`], so an error here leaves nothing behind.
fn build(
    dir: &Path,
    engine_rev: &str,
    ui_rev: &str,
    check: bool,
    any_adapter: bool,
) -> Result<usize, String> {
    let mut renderer = new_renderer()?;
    let adapter = renderer.adapter_name().to_owned();
    eprintln!("adapter: {adapter}");
    accept_adapter(&adapter, any_adapter)?;

    let started = Instant::now();
    let images = render_all(&mut renderer, dir)?;
    let elapsed = started.elapsed();
    let manifest = manifest(&images, engine_rev, ui_rev, &adapter);
    let bytes: usize = images.iter().map(|i| i.png.len()).sum();
    eprintln!(
        "rendered {} images ({} bytes of PNG) in {} ms",
        images.len(),
        bytes,
        elapsed.as_millis()
    );

    if check {
        // A second, independent pass: fresh renderer and text system, written to a scratch directory inside the
        // staging directory and removed before publishing.
        let scratch = dir.join(".check");
        std::fs::create_dir(&scratch).map_err(|e| format!("create scratch: {e}"))?;
        let mut fresh = new_renderer()?;
        // The second pass must report the same adapter name, read from its own renderer: comparing bytes across two
        // different rasterisers would not check determinism on one backend. Only the name is known (`same_adapter`).
        let again_adapter = fresh.adapter_name().to_owned();
        same_adapter(&adapter, &again_adapter)?;
        let again = render_all(&mut fresh, &scratch)?;
        std::fs::remove_dir_all(&scratch).map_err(|e| format!("remove scratch: {e}"))?;
        let differ: Vec<&str> = images
            .iter()
            .zip(&again)
            .filter(|(a, b)| {
                a.file != b.file || a.png != b.png || a.verified_state != b.verified_state
            })
            .map(|(a, _)| a.file.as_str())
            .collect();
        if images.len() != again.len() || !differ.is_empty() {
            return Err(format!("--check: second pass differs: {differ:?}"));
        }
        if manifest != self::manifest(&again, engine_rev, ui_rev, &again_adapter) {
            return Err("--check: second manifest differs".to_owned());
        }
        eprintln!(
            "check: {} images byte-identical and in the same verified state on a second pass",
            images.len()
        );
    }
    std::fs::write(dir.join("manifest.json"), &manifest)
        .map_err(|e| format!("write manifest: {e}"))?;
    Ok(images.len())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("gallery_render: {e}");
            ExitCode::FAILURE
        }
    }
}

// Run with `cargo test --example gallery_render --locked` (an example's tests are not part of `cargo test --workspace`).
// None of them needs a GPU: staging and verifying use `Harness` and the bundled fonts only.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_scene_reaches_and_verifies_its_state_in_both_themes() {
        let mut seen = Vec::new();
        for scene in SCENES {
            for (theme_name, theme) in themes() {
                // No renderer, so no texture: a placeholder of the same size lays out the same.
                let build = || {
                    let source = ImageSource::placeholder(PICTURE.0, PICTURE.1);
                    (scene.build)(&source.density(PICTURE_DENSITY))
                };
                let (_, verified) = staged(build, theme, scene.stage).unwrap_or_else(|e| {
                    panic!("{}-{} ({theme_name}): {e}", scene.widget, scene.state)
                });
                seen.push((scene.widget, scene.state, verified));
            }
        }
        let verified = |widget: &str, state: &str| -> Vec<&str> {
            seen.iter()
                .filter(|(w, s, _)| *w == widget && *s == state)
                .map(|(_, _, v)| v.as_str())
                .collect()
        };
        // Both themes verify the same facts; the facts are the declared ones.
        assert_eq!(verified("button", "default"), ["idle", "idle"]);
        assert_eq!(verified("button", "hover"), ["hovered=button"; 2]);
        assert_eq!(
            verified("button", "pressed"),
            ["pressed=button, focused=button"; 2]
        );
        assert_eq!(verified("tabs", "hover"), ["hovered=tabs[tab 0]"; 2]);
        assert_eq!(
            verified("list", "focused"),
            ["focused=list, active_item=list[build]"; 2]
        );
        assert_eq!(verified("modal", "confirm"), ["focused=cancel"; 2]);
        assert_eq!(
            verified("text_input", "states"),
            ["focused=selected, selected_text=selected[summary.txt]"; 2]
        );
        assert_eq!(verified("text_area", "wrapped"), ["focused=notes"; 2]);
        let scrolled = verified("scroll", "scrolled");
        assert!(
            scrolled[0].starts_with("scroll_offset=scroll["),
            "{scrolled:?}"
        );
        // Dragging: pressed on the thumb, the drag moved the view up from the wheel's offset, and the frame is back at
        // that offset.
        let dragging = verified("scroll", "dragging");
        assert_eq!(dragging[0], dragging[1]);
        let prefix = format!("{}, pressed=scroll, dragged=scroll[-10 dp to ", scrolled[0]);
        let reached: f32 = dragging[0]
            .strip_prefix(&prefix)
            .and_then(|rest| rest.strip_suffix(" dp]"))
            .unwrap_or_else(|| panic!("{dragging:?}"))
            .parse()
            .unwrap();
        assert_eq!(scrolled[0], "scroll_offset=scroll[80 dp]");
        assert!((0.0..80.0).contains(&reached), "{dragging:?}");
    }

    #[test]
    fn the_picture_is_opaque_and_shows_the_sun_and_both_hills() {
        let picture = picture().unwrap();
        assert_eq!((picture.width(), picture.height()), PICTURE);
        let texel = |x: u32, y: u32| {
            let at = ((y * PICTURE.0 + x) * 4) as usize;
            &picture.rgba()[at..at + 4]
        };
        assert_eq!(texel(121, 41), [255, 200, 60, 255]);
        assert_eq!(texel(38, 120), [46, 125, 80, 255]);
        assert_eq!(texel(150, 120), [88, 166, 110, 255]);
    }

    #[test]
    fn a_thumb_drag_must_move_the_view_and_return() {
        let light = Theme::light();
        // From the top, a drag down scrolls; the frame is back at offset 0, which is declared and checked.
        let (_, verified) = staged(scroll, light, |s| s.drag_thumb("scroll", 10.0)).unwrap();
        let rest = verified
            .strip_prefix("pressed=scroll, scroll_offset=scroll[0 dp], dragged=scroll[10 dp to ")
            .unwrap_or_else(|| panic!("{verified}"));
        let reached: f32 = rest.strip_suffix(" dp]").unwrap().parse().unwrap();
        assert!(reached > 0.0, "{verified}");
        // A drag that cannot move the view (up from the top, or by nothing) is refused.
        for dy in [-10.0, 0.0] {
            let err = staged(scroll, light, |s| s.drag_thumb("scroll", dy))
                .map(|(_, v)| v)
                .expect_err("no-op drag");
            assert!(err.contains("does not move"), "{dy}: {err}");
        }
    }

    #[test]
    fn tab_hover_is_checked_against_the_tab_under_the_pointer() {
        let light = Theme::light();
        // Pointer on tab 1 while the scene declares tab 0: the runtime's hover part disagrees.
        let err = staged(tabs, light, |s| {
            s.hover_tab("tabs", 1)?;
            s.expect = vec![Expect::HoveredTab("tabs".to_owned(), 0)];
            Ok(())
        })
        .map(|(_, v)| v)
        .expect_err("wrong tab must fail");
        assert!(err.contains("tab 0 of \"tabs\" should be hovered"), "{err}");
        assert!(err.contains("Some(1)"), "{err}");
        // A tab that does not exist is refused before any input is sent.
        let err = staged(tabs, light, |s| s.hover_tab("tabs", 2))
            .map(|(_, v)| v)
            .expect_err("no tab 2");
        assert!(err.contains("no tab 2"), "{err}");
    }

    #[test]
    fn missing_or_undeclared_state_fails() {
        let light = Theme::light();
        let fails = |drive: fn(&mut Stage<'_>) -> Result<(), String>, want: &str| {
            let err = staged(button, light, drive)
                .map(|(_, v)| v)
                .expect_err(want);
            assert!(err.contains(want), "{err:?} should contain {want:?}");
        };
        // Declared but never reached.
        fails(|s| s.expect_focus("button"), "should have focus");
        fails(
            |s| {
                s.expect.push(Expect::Hovered("button".to_owned()));
                Ok(())
            },
            "should be hovered",
        );
        // Reached but not declared: focus and capture nobody asked for.
        fails(
            |s| {
                s.focus("button")?;
                s.expect.clear();
                Ok(())
            },
            "has focus the scene did not declare",
        );
        fails(
            |s| {
                s.press("button")?;
                s.expect.clear();
                s.expect_focus("button")
            },
            "holds the pointer capture the scene did not declare",
        );
        // A selection lost before the frame is drawn, and a widget without text.
        let err = staged(text_inputs, light, |s| {
            s.select_all("selected")?;
            s.harness.press("End");
            Ok(())
        })
        .map(|(_, v)| v)
        .expect_err("lost selection");
        assert!(
            err.contains("should have \"summary.txt\" selected"),
            "{err}"
        );
        fails(|s| s.select_all("button"), "has no text to select");
        // A key the scene does not have.
        fails(|s| s.hover("nope"), "0 widgets keyed \"nope\"");
    }

    #[test]
    fn wheel_declares_the_offset_it_must_reach_and_refuses_a_no_op() {
        let light = Theme::light();
        let step = light.typography.scroll_line_height;
        let (_, verified) = staged(scroll, light, |s| s.wheel("scroll", -1.0)).unwrap();
        assert_eq!(verified, format!("scroll_offset=scroll[{step} dp]"));
        // At the top, scrolling up does not move the view: nothing to show, so the stage is refused.
        let err = staged(scroll, light, |s| s.wheel("scroll", 3.0))
            .map(|(_, v)| v)
            .expect_err("no-op wheel");
        assert!(err.contains("does not move"), "{err}");
    }

    #[test]
    fn manifest_names_the_adapter_that_drew_the_images() {
        for adapter in [
            "llvmpipe (LLVM 15.0.7, 256 bits)",
            "Microsoft Basic Render Driver",
        ] {
            let m = manifest(&[], "e", "u", adapter);
            assert!(
                m.contains(&format!("\"adapter\": {},", json_str(adapter))),
                "{m}"
            );
            assert!(
                m.contains("\"backend\": \"software (wgpu fallback adapter, device type Cpu)\","),
                "{m}"
            );
        }
    }

    #[test]
    fn adapters_are_accepted_and_compared_by_their_real_name() {
        assert!(accept_adapter("llvmpipe (LLVM 15.0.7, 256 bits)", false).is_ok());
        let err = accept_adapter("Microsoft Basic Render Driver", false).unwrap_err();
        assert!(err.contains("pass --any-adapter"), "{err}");
        assert!(accept_adapter("Microsoft Basic Render Driver", true).is_ok());
        assert!(
            same_adapter(
                "llvmpipe (LLVM 15.0.7, 256 bits)",
                "llvmpipe (LLVM 15.0.7, 256 bits)"
            )
            .is_ok()
        );
        let err = same_adapter(
            "llvmpipe (LLVM 15.0.7, 256 bits)",
            "Microsoft Basic Render Driver",
        )
        .unwrap_err();
        assert!(err.contains("second pass got an adapter named"), "{err}");
    }

    /// A fresh, empty directory for one test; `out` inside it does not exist yet.
    fn sandbox(tag: &str) -> (PathBuf, PathBuf) {
        let root =
            std::env::temp_dir().join(format!("gallery_render-test-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let out = root.join("out");
        (root, out)
    }

    fn entries(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    fn write_two(dir: &Path) -> Result<(), String> {
        std::fs::write(dir.join("a.png"), b"a").map_err(|e| e.to_string())?;
        std::fs::write(dir.join("manifest.json"), b"{}").map_err(|e| e.to_string())
    }

    #[test]
    fn publish_moves_the_finished_set_into_place_and_leaves_no_staging() {
        for out_exists in [false, true] {
            let (root, out) = sandbox(&format!("ok-{out_exists}"));
            if out_exists {
                std::fs::create_dir(&out).unwrap(); // An empty `--out` is allowed.
            }
            let n = publish(&out, |dir| write_two(dir).map(|()| 2)).unwrap();
            assert_eq!(n, 2);
            assert_eq!(entries(&out), ["a.png", "manifest.json"]);
            assert_eq!(entries(&root), ["out"], "staging directory left behind");
            std::fs::remove_dir_all(&root).unwrap();
        }
    }

    #[test]
    fn a_failure_part_way_leaves_nothing_in_or_next_to_out() {
        for out_exists in [false, true] {
            let (root, out) = sandbox(&format!("fail-{out_exists}"));
            if out_exists {
                std::fs::create_dir(&out).unwrap();
            }
            // Some images written, then an error (a write error, a --check mismatch...): no manifest, no images.
            let err = publish(&out, |dir| {
                std::fs::write(dir.join("a.png"), b"a").unwrap();
                Err::<(), _>("--check: second pass differs".to_owned())
            })
            .unwrap_err();
            assert_eq!(err, "--check: second pass differs");
            if out_exists {
                assert!(entries(&out).is_empty(), "out changed");
                assert_eq!(entries(&root), ["out"]);
            } else {
                assert!(entries(&root).is_empty(), "{:?}", entries(&root));
            }
            // A run after the failure is not refused.
            publish(&out, write_two).unwrap();
            assert_eq!(entries(&out), ["a.png", "manifest.json"]);
            std::fs::remove_dir_all(&root).unwrap();
        }
    }

    #[test]
    fn a_failed_publish_rename_puts_the_original_out_back() {
        for out_exists in [false, true] {
            let (root, out) = sandbox(&format!("rename-{out_exists}"));
            if out_exists {
                std::fs::create_dir(&out).unwrap();
            }
            // The staging directory vanishes before publishing, so the real `rename(staging, out)` fails after an
            // existing `out` has already been moved aside.
            let err = publish(&out, |dir| {
                write_two(dir)?;
                std::fs::remove_dir_all(dir).map_err(|e| e.to_string())
            })
            .unwrap_err();
            assert!(
                err.starts_with(&format!("publish {}", out.display())),
                "{err}"
            );
            assert!(!err.contains("could not be put back"), "{err}");
            if out_exists {
                assert!(entries(&out).is_empty(), "out changed");
                assert_eq!(entries(&root), ["out"], "set-aside out not put back");
            } else {
                assert!(entries(&root).is_empty(), "{:?}", entries(&root));
            }
            // The restored `out` is usable at once.
            publish(&out, write_two).unwrap();
            assert_eq!(entries(&out), ["a.png", "manifest.json"]);
            assert_eq!(entries(&root), ["out"]);
            std::fs::remove_dir_all(&root).unwrap();
        }
    }

    #[test]
    fn a_non_empty_out_is_refused_before_anything_is_produced() {
        let (root, out) = sandbox("busy");
        std::fs::create_dir(&out).unwrap();
        std::fs::write(out.join("old.png"), b"old").unwrap();
        let mut ran = false;
        let err = publish(&out, |_| {
            ran = true;
            Ok(())
        })
        .unwrap_err();
        assert!(err.contains("is not empty"), "{err}");
        assert!(!ran, "produced into a doomed run");
        assert_eq!(entries(&out), ["old.png"]);
        assert_eq!(entries(&root), ["out"]);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_run_that_loses_the_race_for_out_keeps_the_winners_set() {
        let (root, out) = sandbox("race");
        // Another run publishes into `out` while this one is still producing.
        let err = publish(&out, |dir| {
            write_two(dir)?;
            publish(&out, |other| {
                std::fs::write(other.join("winner.png"), b"w").map_err(|e| e.to_string())
            })
        })
        .unwrap_err();
        assert!(
            err.contains("no longer empty") || err.contains("published it first"),
            "{err}"
        );
        assert_eq!(entries(&out), ["winner.png"]);
        assert_eq!(
            entries(&root),
            ["out"],
            "loser's staging directory left behind"
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    fn os(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    #[test]
    fn a_flag_is_never_taken_as_the_value_of_another() {
        let sha = "a".repeat(40);
        let args = parse_args(os(&["--out", "gallery-out", "--check", "--ui-rev", &sha])).unwrap();
        assert_eq!(args.out, PathBuf::from("gallery-out"));
        assert!(args.check);
        assert_eq!(args.ui_rev.as_deref(), Some(sha.as_str()));
        // `--check` is not a directory: the value of `--out` is missing, and the check is not dropped silently.
        let err = parse_args(os(&["--out", "--check", "--ui-rev", &sha])).unwrap_err();
        assert!(
            err.starts_with("--out needs a directory, got \"--check\""),
            "{err}"
        );
        let err = parse_args(os(&["--out", "o", "--ui-rev", "--any-adapter"])).unwrap_err();
        assert!(
            err.starts_with("--ui-rev needs a git sha, got \"--any-adapter\""),
            "{err}"
        );
        let err = parse_args(os(&["--check", "--out"])).unwrap_err();
        assert!(err.starts_with("--out needs a directory\n"), "{err}");
        // A directory whose name starts with `--` is still reachable.
        let args = parse_args(os(&["--out", "./--check", "--ui-rev", &sha])).unwrap();
        assert_eq!(args.out, PathBuf::from("./--check"));
        assert!(!args.check);
    }

    /// `prefix` followed by something that is not Unicode (a lone 0xff byte, or an unpaired surrogate on Windows).
    #[cfg(unix)]
    fn non_unicode(prefix: &str) -> OsString {
        use std::os::unix::ffi::OsStringExt;
        let mut bytes = prefix.as_bytes().to_vec();
        bytes.push(0xff);
        OsString::from_vec(bytes)
    }

    #[cfg(windows)]
    fn non_unicode(prefix: &str) -> OsString {
        use std::os::windows::ffi::OsStringExt;
        let mut wide: Vec<u16> = prefix.encode_utf16().collect();
        wide.push(0xd800);
        OsString::from_wide(&wide)
    }

    #[cfg(any(unix, windows))]
    #[test]
    fn a_non_unicode_out_is_kept_and_other_non_unicode_arguments_are_refused() {
        let sha = OsString::from("a".repeat(40));
        let odd = non_unicode("gallery-");
        assert!(odd.to_str().is_none());
        let args = parse_args(vec![
            "--out".into(),
            odd.clone(),
            "--ui-rev".into(),
            sha.clone(),
        ])
        .unwrap();
        assert_eq!(args.out, PathBuf::from(&odd));
        let err = parse_args(vec![odd.clone()]).unwrap_err();
        assert!(err.contains("is not valid Unicode"), "{err}");
        let err = parse_args(vec!["--out".into(), "o".into(), "--ui-rev".into(), odd]).unwrap_err();
        assert!(
            err.starts_with("--ui-rev ") && err.contains("is not valid Unicode"),
            "{err}"
        );
    }

    #[test]
    fn sha256_matches_the_fips_180_4_examples() {
        sha256_self_test().unwrap();
        // Many blocks (the 56-byte FIPS example already needs a padding block of its own). Digest from Python's
        // hashlib.
        assert_eq!(
            sha256_hex(&[b'a'; 1_000]),
            "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3"
        );
    }

    #[test]
    fn ui_rev_is_required_and_keeps_the_dirty_mark() {
        let sha = "7B95484aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        assert_eq!(sha.len(), 40);
        assert_eq!(
            ui_rev(Some(sha.to_owned())).unwrap(),
            sha.to_ascii_lowercase()
        );
        assert_eq!(
            ui_rev(Some(format!("{sha}-dirty"))).unwrap(),
            format!("{}-dirty", sha.to_ascii_lowercase())
        );
        let err = ui_rev(None).unwrap_err();
        assert!(err.contains("--ui-rev is required"), "{err}");
        for bad in [
            "7b95484",
            "unknown",
            "-dirty",
            &format!("{sha}-DIRTY"),
            &format!("{sha}x"),
        ] {
            let err = ui_rev(Some(bad.to_owned())).unwrap_err();
            assert!(err.contains("40-digit git sha"), "{bad}: {err}");
        }
    }
}
