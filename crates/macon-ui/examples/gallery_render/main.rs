//! Render real macon-ui widgets offscreen to PNG for the gallery's "Preview" frames, plus a `manifest.json`.
//!
//! ```text
//! cargo run --example gallery_render --locked -- --out gallery-out [--check] [--ui-rev <git sha>] [--any-adapter]
//! ```
//!
//! Every image is drawn by macon-ui (`layout` + `paint`) and macon-engine (`OffscreenRenderer`, software adapter); nothing
//! is mocked up in HTML or another tool. These are fixed, static illustrations until the gallery can run macon in WASM
//! (ADR 0018).
//!
//! - **Scenes.** Each scene (see [`SCENES`]) is a real widget tree run by a real `UiApp` (through `testing::Harness`,
//!   no window), put into its state by real input events (pointer move, button down, Tab, wheel) so dispatch sets hover,
//!   press, focus, the list's active row and scroll offsets itself. The frame `UiApp` presents is then drawn by
//!   `OffscreenRenderer`, once with [`Theme::light`] and once with [`Theme::dark`], at
//!   [`LOGICAL`] dp and [`SCALE`]x, so every PNG is 640x360 px. TextInput is not rendered: macon-ui has no text input widget
//!   yet (only the `text_edit` model); the manifest lists it under `skipped`.
//! - **Fonts.** Text uses only the fonts in `fonts/` (Be Vietnam Pro for text, the synthetic Macon Gallery Symbols as the
//!   fallback for icon glyphs Be Vietnam Pro lacks), never system fonts, so shaping does not depend on the machine.
//!   A scene that draws a glyph no bundled font has fails the run.
//! - **Determinism.** Same inputs, same bytes: no timestamps, fixed order, fixed fonts, software adapter. `--check` renders
//!   everything a second time with a fresh renderer and text system and fails unless every PNG is byte-identical.
//!   Different software rasterisers (lavapipe vs WARP) are not promised to agree, so the run refuses any adapter other
//!   than llvmpipe (lavapipe) unless `--any-adapter` is given.
//! - **Manifest.** `manifest.json` lists every image (`name`, `widget`, `state`, `theme`, `file`, pixel `width` and
//!   `height`, `scale`, `sha256`) and a `renderer` block (`engine_rev` from `Cargo.lock`, `ui_rev`, `backend`, `fonts`,
//!   `generated_by`). It records no machine paths, user names or timings; timings go to stderr only.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use macon_ui::components::{Element, TextRole, Tone};
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::input::{ButtonState, PointerButton};
use macon_ui::engine::offscreen::{OffscreenConfig, OffscreenRenderer};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::engine::text::{FontConfig, TextSystem};
use macon_ui::icons::Icon;
use macon_ui::id::{Key, Segment, WidgetId};
use macon_ui::layouts::{Align, Insets, Justify, Length};
use macon_ui::runtime::{Ui, resolve_ids};
use macon_ui::testing::Harness;
use macon_ui::themes::{ColorRole, Theme};
use macon_ui::widgets::list::{ListItem, ListSection, ListView};
use macon_ui::widgets::modal::Modal;
use macon_ui::widgets::tabs::{StatusBadge, Tab, TabBar};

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
    build: fn() -> El,
    stage: fn(&mut Stage<'_>),
}

const SCENES: &[Scene] = &[
    Scene {
        widget: "button",
        state: "default",
        build: button,
        stage: |_| {},
    },
    Scene {
        widget: "button",
        state: "focus",
        build: button,
        stage: |s| s.focus("button"),
    },
    Scene {
        widget: "button",
        state: "hover",
        build: button,
        stage: |s| s.hover("button"),
    },
    Scene {
        widget: "button",
        state: "pressed",
        build: button,
        stage: |s| s.press("button"),
    },
    Scene {
        widget: "button",
        state: "disabled",
        build: || button_with(|b| b.disabled(true)),
        stage: |_| {},
    },
    Scene {
        widget: "button",
        state: "tones",
        build: button_tones,
        stage: |_| {},
    },
    Scene {
        widget: "label",
        state: "roles",
        build: label_roles,
        stage: |_| {},
    },
    Scene {
        widget: "tabs",
        state: "selected",
        build: tabs,
        stage: |_| {},
    },
    Scene {
        widget: "tabs",
        state: "hover",
        build: tabs,
        // The pointer over the first (unselected) tab, 24 dp from the bar's left edge.
        stage: |s| s.hover_at("tabs", 24.0),
    },
    Scene {
        widget: "list",
        state: "selected",
        build: list,
        stage: |_| {},
    },
    Scene {
        widget: "list",
        state: "focused",
        build: list,
        stage: |s| s.focus("list"),
    },
    Scene {
        widget: "scroll",
        state: "scrolled",
        build: scroll,
        stage: |s| s.wheel("scroll", -4.0),
    },
    Scene {
        widget: "scroll",
        state: "dragging",
        build: scroll,
        stage: |s| {
            s.wheel("scroll", -4.0);
            s.press_thumb("scroll");
        },
    },
    Scene {
        widget: "modal",
        state: "confirm",
        build: modal,
        // An open modal moves focus to its first focusable widget (Cancel) by itself.
        stage: |s| s.expect_focus("cancel"),
    },
];

/// Widgets a gallery page would show but that macon-ui does not have yet: `(widget, reason)`.
const SKIPPED: &[(&str, &str)] = &[(
    "text_input",
    "macon-ui has no text input widget yet (only the text_edit model)",
)];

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

fn tabs() -> El {
    let bar = TabBar::new(vec![
        Tab::new("terminal", "Terminal", ()).status(StatusBadge::new(
            Icon::StatusWorking,
            ColorRole::Success,
            "Running",
        )),
        Tab::new("log", "Build log", ()).closable(()),
    ])
    .selected("log");
    frame(
        Element::column(vec![
            Element::tab_bar(bar).with_key("tabs"),
            Element::panel(vec![Element::label("Finished in 2.4 s")])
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

// ---------------------------------------------------------------------------------------------
// Staging interaction state
// ---------------------------------------------------------------------------------------------

/// The `Ui` of one preview: a fixed tree in a fixed theme. Messages are ignored, so nothing changes the tree.
struct Preview {
    build: fn() -> El,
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
/// dispatch, so hover, press, focus, the list's active row and scroll offsets are set exactly as at run time. A scene
/// that names a missing key or cannot reach its state is a bug in this example and panics.
struct Stage<'a> {
    harness: &'a mut Harness<Preview>,
    ids: Vec<WidgetId>,
}

impl Stage<'_> {
    /// The one widget whose own key is `key`.
    fn id(&self, key: &str) -> WidgetId {
        let want = Segment::Keyed(Key::new(key));
        let found: Vec<&WidgetId> = self
            .ids
            .iter()
            .filter(|id| id.path().last() == Some(&want))
            .collect();
        assert_eq!(
            found.len(),
            1,
            "scene has {} widgets keyed {key:?}",
            found.len()
        );
        found[0].clone()
    }

    fn rect(&self, key: &str) -> Rect {
        let id = self.id(key);
        self.harness
            .rect_of(&id)
            .unwrap_or_else(|| panic!("{key:?} is not laid out"))
    }

    /// Moves the pointer over the centre of `key`.
    fn hover(&mut self, key: &str) {
        let r = self.rect(key);
        self.harness.hover(centre(r));
    }

    /// Moves the pointer `dx` dp right of the left edge of `key`, vertically centred.
    fn hover_at(&mut self, key: &str, dx: f32) {
        let r = self.rect(key);
        self.harness.hover(Point::new(r.origin.x + dx, centre(r).y));
    }

    /// Holds the primary button down over the centre of `key` (no release).
    fn press(&mut self, key: &str) {
        let p = centre(self.rect(key));
        self.press_at(p);
    }

    /// Holds the primary button down on the scroll thumb of `key`.
    fn press_thumb(&mut self, key: &str) {
        let id = self.id(key);
        let thumb = self
            .harness
            .layout()
            .get(&id)
            .and_then(|node| node.scroll)
            .and_then(|scroll| scroll.thumb)
            .unwrap_or_else(|| panic!("{key:?} has no scroll thumb"));
        self.press_at(centre(thumb));
    }

    fn press_at(&mut self, p: Point) {
        self.harness.hover(p);
        self.harness.send(PlatformEvent::PointerButton {
            button: PointerButton::Primary,
            state: ButtonState::Pressed,
            position: p,
        });
    }

    /// Turns the wheel `lines` lines over the centre of `key` (negative scrolls towards the end).
    fn wheel(&mut self, key: &str, lines: f32) {
        let p = centre(self.rect(key));
        self.harness.scroll_at(p, lines);
    }

    /// Presses Tab until `key` has keyboard focus.
    fn focus(&mut self, key: &str) {
        let id = self.id(key);
        for _ in 0..self.ids.len() {
            if self.harness.focused() == Some(id.clone()) {
                return;
            }
            self.harness.press("Tab");
        }
        panic!("Tab never reaches {key:?}");
    }

    /// Asserts that `key` already has keyboard focus (for example by a modal's initial focus).
    fn expect_focus(&mut self, key: &str) {
        let id = self.id(key);
        assert_eq!(
            self.harness.focused(),
            Some(id),
            "{key:?} should have focus"
        );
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

/// Renders every scene in both themes into `dir`, returning the images in manifest order.
fn render_all(renderer: &mut OffscreenRenderer, dir: &Path) -> Result<Vec<Rendered>, String> {
    let mut text = text_system()?;
    let themes = [("light", Theme::light()), ("dark", Theme::dark())];
    let mut out = Vec::new();
    for scene in SCENES {
        for (theme_name, theme) in &themes {
            let name = format!("{}-{}", scene.widget, scene.state);
            let file = format!("{name}-{theme_name}@{SCALE}x.png");
            let ids = resolve_ids(&(scene.build)())
                .map_err(|e| format!("{name}: ids: {e}"))?
                .into_iter()
                .map(|w| w.id)
                .collect();
            let preview = Preview {
                build: scene.build,
                theme: *theme,
            };
            let mut harness = Harness::builder(preview, LOGICAL)
                .scale(SCALE)
                .measure(text_system()?)
                .start();
            (scene.stage)(&mut Stage {
                harness: &mut harness,
                ids,
            });
            let list = harness.render().clone();
            let missing_before = text.stats().glyphs_missing;
            let image = renderer
                .render(
                    &list,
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

/// `--ui-rev` if given, else `git rev-parse HEAD` of the source tree, else `"unknown"` (the remote build copies the
/// tree without `.git`, so pass `--ui-rev` there).
fn ui_rev(arg: Option<String>) -> Result<String, String> {
    if let Some(rev) = arg {
        if rev.len() == 40 && rev.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Ok(rev.to_ascii_lowercase());
        }
        return Err(format!("--ui-rev must be a 40-digit git sha, got {rev:?}"));
    }
    let git = std::process::Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output();
    Ok(match git {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).trim().to_owned(),
        _ => "unknown".to_owned(),
    })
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

fn manifest(images: &[Rendered], engine_rev: &str, ui_rev: &str, backend: &str) -> String {
    let mut m = String::from("{\n  \"renderer\": {\n");
    let fonts: Vec<String> = FONTS.iter().map(|f| json_str(f)).collect();
    let _ = writeln!(m, "    \"engine_rev\": {},", json_str(engine_rev));
    let _ = writeln!(m, "    \"ui_rev\": {},", json_str(ui_rev));
    let _ = writeln!(m, "    \"backend\": {},", json_str(backend));
    let _ = writeln!(m, "    \"fonts\": [{}],", fonts.join(", "));
    let _ = writeln!(m, "    \"generated_by\": \"gallery_render\"");
    m.push_str("  },\n  \"images\": [\n");
    for (i, image) in images.iter().enumerate() {
        let _ = write!(
            m,
            "    {{\"name\": {}, \"widget\": {}, \"state\": {}, \"theme\": {}, \"file\": {}, \"width\": {}, \
             \"height\": {}, \"scale\": {}, \"sha256\": {}}}",
            json_str(&image.name),
            json_str(image.widget),
            json_str(image.state),
            json_str(image.theme),
            json_str(&image.file),
            image.width,
            image.height,
            SCALE,
            json_str(&sha256_hex(&image.png)),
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

struct Args {
    out: PathBuf,
    check: bool,
    ui_rev: Option<String>,
    any_adapter: bool,
}

const USAGE: &str =
    "usage: gallery_render --out <dir> [--check] [--ui-rev <git sha>] [--any-adapter]";

fn parse_args() -> Result<Args, String> {
    let mut out = None;
    let mut check = false;
    let mut ui_rev = None;
    let mut any_adapter = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--out" => out = Some(PathBuf::from(args.next().ok_or("--out needs a directory")?)),
            "--check" => check = true,
            "--ui-rev" => ui_rev = Some(args.next().ok_or("--ui-rev needs a git sha")?),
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

/// Refuses an output directory that already has entries, so no stale image can sit next to the manifest.
fn prepare_dir(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let mut entries = std::fs::read_dir(dir).map_err(|e| format!("read {}: {e}", dir.display()))?;
    if entries.next().is_some() {
        return Err(format!("{} is not empty", dir.display()));
    }
    Ok(())
}

fn run() -> Result<(), String> {
    let args = parse_args()?;
    sha256_self_test()?;
    let engine_rev = engine_rev().ok_or("no macon-engine git source in Cargo.lock")?;
    let ui_rev = ui_rev(args.ui_rev)?;
    prepare_dir(&args.out)?;

    let mut renderer = OffscreenRenderer::new(OffscreenConfig::new().with_prefer_software(true))
        .map_err(|e| format!("offscreen renderer: {e}"))?;
    let adapter = renderer.adapter_name().to_owned();
    eprintln!("adapter: {adapter}");
    let backend = if adapter.contains("llvmpipe") {
        "software (lavapipe)".to_owned()
    } else if args.any_adapter {
        format!("software ({adapter})")
    } else {
        return Err(format!(
            "adapter {adapter:?} is not llvmpipe (lavapipe); pass --any-adapter to accept it"
        ));
    };

    let started = Instant::now();
    let images = render_all(&mut renderer, &args.out)?;
    let elapsed = started.elapsed();
    let manifest = manifest(&images, &engine_rev, &ui_rev, &backend);
    std::fs::write(args.out.join("manifest.json"), &manifest)
        .map_err(|e| format!("write manifest: {e}"))?;
    let bytes: usize = images.iter().map(|i| i.png.len()).sum();
    eprintln!(
        "rendered {} images ({} bytes of PNG) in {} ms",
        images.len(),
        bytes,
        elapsed.as_millis()
    );

    if args.check {
        // A second, independent pass: fresh renderer and text system, written to a scratch directory.
        let scratch = args.out.join(".check");
        prepare_dir(&scratch)?;
        let mut fresh = OffscreenRenderer::new(OffscreenConfig::new().with_prefer_software(true))
            .map_err(|e| format!("offscreen renderer: {e}"))?;
        let again = render_all(&mut fresh, &scratch)?;
        std::fs::remove_dir_all(&scratch).map_err(|e| format!("remove scratch: {e}"))?;
        let differ: Vec<&str> = images
            .iter()
            .zip(&again)
            .filter(|(a, b)| a.file != b.file || a.png != b.png)
            .map(|(a, _)| a.file.as_str())
            .collect();
        if images.len() != again.len() || !differ.is_empty() {
            return Err(format!("--check: second pass differs: {differ:?}"));
        }
        if manifest != self::manifest(&again, &engine_rev, &ui_rev, &backend) {
            return Err("--check: second manifest differs".to_owned());
        }
        eprintln!(
            "check: {} images byte-identical on a second pass",
            images.len()
        );
    }
    Ok(())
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
