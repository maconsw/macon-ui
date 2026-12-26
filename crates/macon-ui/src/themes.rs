//! Light/Dark theme (experimental): tokens for color, corner radius, elevation, spacing, text and motion.
//!
//! All sizes are in dp (the engine's logical unit); times are `Duration`. Colors use
//! `macon_ui::engine::geometry::Color` (sRGB, opaque; only `scrim` has alpha). Text/background pairs meet WCAG 2.2 AA
//! (text ≥ 4.5; UI components ≥ 3.0) and are tested with [`ColorTokens::contrast_checks`].
//!
//! # Token name mapping to Material 3 and W3C DTCG
//!
//! | Token | Material 3 role | Notes |
//! |---|---|---|
//! | `background` | `background` | window background |
//! | `surface` | `surface` | panel/card background |
//! | `surface_variant` | `surfaceContainerHigh` | tab bar, sidebar, hovered row |
//! | `on_background`, `on_surface` | `onBackground`, `onSurface` | main text |
//! | `text_secondary` | `onSurfaceVariant` | secondary text |
//! | `primary`, `on_primary` | `primary`, `onPrimary` | accent, primary button |
//! | `error`, `on_error` | `error`, `onError` | errors |
//! | `success`, `warning` | (extension, not in M3) | status |
//! | `outline` | `outline` | meaningful border, ≥ 3:1 (WCAG 1.4.11) |
//! | `border` | `outlineVariant` | **decorative only**, below 3:1, never the only signal |
//! | `focus_ring` | (follows `primary`) | focus ring, ≥ 3:1 on every background it sits on |
//! | `selection` | `secondaryContainer` | text selection background |
//! | `scrim` | `scrim` | dimmed background of overlays (modals), has alpha |
//!
//! DTCG names are the path `color.<token>` (for example `color.surface-variant`); Rust names stay `snake_case`.
//! Sizes (`ControlTokens`) correspond to the `dimension.*` group, text to `typography.*`, the shadows of `ElevationTokens`
//! to `shadow.*`.

use crate::engine::geometry::Color;
use crate::engine::graphics::effect::BoxShadow;
use crate::engine::text::{FontFamily, FontWeight, TextStyle};
use crate::styles::{WCAG_AA_NON_TEXT, WCAG_AA_NORMAL_TEXT, contrast_ratio, hex};
use crate::themes::roles::{BorderRole, Elevation, SurfaceRole, TextRole};
use std::time::Duration;

pub(crate) mod roles;

/// Experimental: The theme's light/dark mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ThemeMode {
    /// Light background, dark text.
    Light,
    /// Dark background, light text.
    Dark,
}

/// Experimental: Opacity (alpha) of the state layer drawn over a widget.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct StateLayers {
    /// When the pointer is over the widget.
    pub hover: f32,
    /// While pressed.
    pub pressed: f32,
    /// When disabled (applies to the whole widget).
    pub disabled: f32,
}

impl StateLayers {
    /// Experimental: Build from three alphas (hover, pressed, disabled).
    pub const fn new(hover: f32, pressed: f32, disabled: f32) -> Self {
        Self {
            hover,
            pressed,
            disabled,
        }
    }
}

/// Experimental: Color tokens (all opaque).
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct ColorTokens {
    /// Window background.
    pub background: Color,
    /// Panel/card background.
    pub surface: Color,
    /// Text on `background`.
    pub on_background: Color,
    /// Text on `surface`.
    pub on_surface: Color,
    /// Secondary text (captions, placeholders) on `background`/`surface`.
    pub text_secondary: Color,
    /// Accent color (primary button, links).
    pub primary: Color,
    /// Text on `primary`.
    pub on_primary: Color,
    /// Error color.
    pub error: Color,
    /// Text on `error`.
    pub on_error: Color,
    /// Borders/rules **for decoration only** (below 3:1, the `outlineVariant` role of Material 3). Do not use as the
    /// only signal of a state or of a control's boundary: use [`ColorTokens::outline`].
    pub border: Color,
    /// Keyboard focus ring.
    pub focus_ring: Color,
    /// State layer alphas.
    pub state_layers: StateLayers,
    /// Secondary background one level above `surface` (tab bar, sidebar, hovered row).
    pub surface_variant: Color,
    /// Success status color (text/icon, ≥ 4.5:1 on the three backgrounds).
    pub success: Color,
    /// Warning status color (text/icon, ≥ 4.5:1 on the three backgrounds).
    pub warning: Color,
    /// Meaningful border (inputs, secondary buttons, dividers): ≥ 3:1 against the three backgrounds (WCAG 1.4.11).
    pub outline: Color,
    /// Selection background; `on_surface` on it reaches ≥ 4.5:1.
    pub selection: Color,
    /// Dimmed background of overlays (modals). Has alpha (black), unlike all other tokens.
    pub scrim: Color,
}

/// Experimental: Color role names used with [`ColorTokens::role`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ColorRole {
    /// `background`.
    Background,
    /// `surface`.
    Surface,
    /// `surface_variant`.
    SurfaceVariant,
    /// `on_background`. The two fields `on_background` and `on_surface` are independent; the built-in themes set them
    /// equal, but custom themes need not.
    OnBackground,
    /// `on_surface`.
    OnSurface,
    /// `text_secondary`.
    TextSecondary,
    /// `primary`.
    Primary,
    /// `on_primary`.
    OnPrimary,
    /// `error`.
    Error,
    /// `on_error`.
    OnError,
    /// `success`.
    Success,
    /// `warning`.
    Warning,
    /// `outline`.
    Outline,
    /// `border` (decorative only).
    Border,
    /// `focus_ring`.
    FocusRing,
    /// `selection`.
    Selection,
    /// `scrim` (has alpha).
    Scrim,
}

/// Experimental: A color pair that must reach a minimum contrast (see [`ColorTokens::contrast_checks`]).
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct ContrastCheck {
    /// The pair's name, of the form `"<fg>/<bg>"`; the prefix `"icon:"` is for UI components using a text token as an
    /// icon.
    pub name: &'static str,
    /// Foreground color (text, icon, border).
    pub fg: Color,
    /// Background color.
    pub bg: Color,
    /// Minimum ratio: [`WCAG_AA_NORMAL_TEXT`] for text, [`WCAG_AA_NON_TEXT`] for UI components.
    pub min: f32,
}

impl ContrastCheck {
    /// Experimental: Build from name, foreground, background and threshold (the struct is `#[non_exhaustive]`).
    pub const fn new(name: &'static str, fg: Color, bg: Color, min: f32) -> Self {
        Self { name, fg, bg, min }
    }

    /// Experimental: The measured contrast ratio of this pair.
    pub fn ratio(&self) -> f32 {
        contrast_ratio(self.fg, self.bg)
    }

    /// Experimental: Whether the pair reaches the threshold `min`.
    pub fn passes(&self) -> bool {
        self.ratio() >= self.min
    }
}

impl ColorTokens {
    /// Experimental: The (name, text, background) pairs that must reach WCAG AA text contrast.
    pub fn text_pairs(&self) -> [(&'static str, Color, Color); 7] {
        [
            (
                "on_background/background",
                self.on_background,
                self.background,
            ),
            ("on_surface/surface", self.on_surface, self.surface),
            ("text_secondary/surface", self.text_secondary, self.surface),
            (
                "text_secondary/background",
                self.text_secondary,
                self.background,
            ),
            ("on_primary/primary", self.on_primary, self.primary),
            ("primary/surface", self.primary, self.surface),
            ("on_error/error", self.on_error, self.error),
        ]
    }

    /// Experimental: Every color token with its name (excluding `state_layers`).
    pub fn all(&self) -> [(&'static str, Color); 11] {
        [
            ("background", self.background),
            ("surface", self.surface),
            ("on_background", self.on_background),
            ("on_surface", self.on_surface),
            ("text_secondary", self.text_secondary),
            ("primary", self.primary),
            ("on_primary", self.on_primary),
            ("error", self.error),
            ("on_error", self.on_error),
            ("border", self.border),
            ("focus_ring", self.focus_ring),
        ]
    }

    /// Experimental: Every color token with its name, including tokens added later (`surface_variant`, `success`,
    /// `warning`, `outline`, `selection`, `scrim`). Unlike `all()` (a fixed array, kept so as not to break the API):
    /// this list will grow further. `scrim` is the only token with alpha. Excludes `state_layers`.
    pub fn named(&self) -> Vec<(&'static str, Color)> {
        let mut v = self.all().to_vec();
        v.extend([
            ("surface_variant", self.surface_variant),
            ("success", self.success),
            ("warning", self.warning),
            ("outline", self.outline),
            ("selection", self.selection),
            ("scrim", self.scrim),
        ]);
        v
    }

    /// Experimental: The color of a role.
    pub fn role(&self, role: ColorRole) -> Color {
        match role {
            ColorRole::Background => self.background,
            ColorRole::Surface => self.surface,
            ColorRole::SurfaceVariant => self.surface_variant,
            ColorRole::OnBackground => self.on_background,
            ColorRole::OnSurface => self.on_surface,
            ColorRole::TextSecondary => self.text_secondary,
            ColorRole::Primary => self.primary,
            ColorRole::OnPrimary => self.on_primary,
            ColorRole::Error => self.error,
            ColorRole::OnError => self.on_error,
            ColorRole::Success => self.success,
            ColorRole::Warning => self.warning,
            ColorRole::Outline => self.outline,
            ColorRole::Border => self.border,
            ColorRole::FocusRing => self.focus_ring,
            ColorRole::Selection => self.selection,
            ColorRole::Scrim => self.scrim,
        }
    }

    /// Experimental: Every color pair that must reach contrast, including tokens added later (text ≥ 4.5; UI
    /// components ≥ 3.0 per WCAG 2.2 AA).
    ///
    /// - Text: `on_surface`, `on_background`, `text_secondary`, `primary`, `success`, `warning`, `error` on
    ///   `background`, `surface`, `surface_variant`; `on_primary` on `primary`; `on_error` on `error`;
    ///   `on_surface`/`on_background` on `selection`.
    /// - UI components (names prefixed `icon:` if a text token used as an icon): `outline` and `focus_ring` on the
    ///   three backgrounds; `focus_ring` on `selection`; `primary`, `success`, `warning`, `error` as icons on the
    ///   three backgrounds.
    ///
    /// `border` (decorative only) and `scrim` are deliberately not in the list.
    pub fn contrast_checks(&self) -> Vec<ContrastCheck> {
        /// Một cặp `self.$fg` trên `self.$bg`; tên ghép lúc biên dịch từ tên trường.
        macro_rules! pair {
            ($s:ident, $label:literal, $fg:ident, $bg:ident, $min:expr) => {
                ContrastCheck::new(
                    concat!($label, stringify!($fg), "/", stringify!($bg)),
                    $s.$fg,
                    $s.$bg,
                    $min,
                )
            };
        }
        /// Cùng một `fg` trên ba nền.
        macro_rules! on_grounds {
            ($v:ident, $s:ident, $label:literal, $fg:ident, $min:expr) => {
                $v.extend([
                    pair!($s, $label, $fg, background, $min),
                    pair!($s, $label, $fg, surface, $min),
                    pair!($s, $label, $fg, surface_variant, $min),
                ]);
            };
        }
        let s = self;
        let mut v = Vec::with_capacity(48);
        on_grounds!(v, s, "", on_surface, WCAG_AA_NORMAL_TEXT);
        on_grounds!(v, s, "", on_background, WCAG_AA_NORMAL_TEXT);
        on_grounds!(v, s, "", text_secondary, WCAG_AA_NORMAL_TEXT);
        on_grounds!(v, s, "", primary, WCAG_AA_NORMAL_TEXT);
        on_grounds!(v, s, "", success, WCAG_AA_NORMAL_TEXT);
        on_grounds!(v, s, "", warning, WCAG_AA_NORMAL_TEXT);
        on_grounds!(v, s, "", error, WCAG_AA_NORMAL_TEXT);
        v.push(pair!(s, "", on_primary, primary, WCAG_AA_NORMAL_TEXT));
        v.push(pair!(s, "", on_error, error, WCAG_AA_NORMAL_TEXT));
        v.push(pair!(s, "", on_surface, selection, WCAG_AA_NORMAL_TEXT));
        v.push(pair!(s, "", on_background, selection, WCAG_AA_NORMAL_TEXT));
        on_grounds!(v, s, "icon:", primary, WCAG_AA_NON_TEXT);
        on_grounds!(v, s, "icon:", success, WCAG_AA_NON_TEXT);
        on_grounds!(v, s, "icon:", warning, WCAG_AA_NON_TEXT);
        on_grounds!(v, s, "icon:", error, WCAG_AA_NON_TEXT);
        on_grounds!(v, s, "", outline, WCAG_AA_NON_TEXT);
        on_grounds!(v, s, "", focus_ring, WCAG_AA_NON_TEXT);
        v.push(pair!(s, "", focus_ring, selection, WCAG_AA_NON_TEXT));
        v
    }
}

/// Experimental: Corner radii (dp).
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct RadiusTokens {
    /// Not rounded.
    pub none: f32,
    /// Small (inputs, buttons).
    pub small: f32,
    /// Medium (cards, panels).
    pub medium: f32,
    /// Large (dialogs).
    pub large: f32,
    /// Fully round (pill buttons, round pictures): [`RadiusTokens::FULL`]. Use it with
    /// [`Element::radius`](crate::components::Element::radius), or assign it to another level, for example `small` for
    /// every button and input.
    pub full: f32,
}

impl RadiusTokens {
    /// Experimental: A radius larger than half of any element: the engine limits a radius to half of the shorter side, so
    /// the short ends become half circles, and a square becomes a circle.
    pub const FULL: f32 = 9999.0;

    /// Experimental: Build from four radii (dp): none, small, medium, large. `full` is [`RadiusTokens::FULL`]; assign the
    /// field to change it.
    pub const fn new(none: f32, small: f32, medium: f32, large: f32) -> Self {
        Self {
            none,
            small,
            medium,
            large,
            full: Self::FULL,
        }
    }
}

/// Experimental: What one level of elevation looks like (see [`ElevationTokens`]).
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct ElevationLevel {
    /// Shadow around the element; a blur of 0 gives a sharp, offset shadow.
    pub shadow: Option<BoxShadow>,
    /// Shadow inside the element, inside its border.
    pub inner_shadow: Option<BoxShadow>,
    /// Background; `None` keeps the element's own.
    pub surface: SurfaceRole,
    /// Border; `None` keeps the element's own.
    pub border: BorderRole,
}

impl ElevationLevel {
    /// Experimental: The level of [`Elevation::None`]: no shadow, own background and border.
    pub const NONE: Self = Self::new(None, None, SurfaceRole::None, BorderRole::None);

    /// Experimental: Build from outer shadow, inner shadow, background and border.
    pub const fn new(
        shadow: Option<BoxShadow>,
        inner_shadow: Option<BoxShadow>,
        surface: SurfaceRole,
        border: BorderRole,
    ) -> Self {
        Self {
            shadow,
            inner_shadow,
            surface,
            border,
        }
    }
}

/// Experimental: Elevation scale, used with [`Element::elevation`](crate::components::Element::elevation). In the
/// built-in dark theme a shadow is hard to see, so its levels also have a border, and the upper two a lighter background.
///
/// A shadow is never the only sign of a control's boundary: keep a border or a contrasting background (WCAG 1.4.11).
///
/// ```
/// use macon_ui::components::{BorderRole, SurfaceRole};
/// use macon_ui::engine::geometry::Color;
/// use macon_ui::engine::graphics::effect::BoxShadow;
/// use macon_ui::themes::{ElevationLevel, Theme};
///
/// // A sharp shadow, down and to the right, with a strong border.
/// let mut theme = Theme::light();
/// let hard = BoxShadow::css(4.0, 4.0, 0.0, 0.0, Color::BLACK);
/// theme.elevation.low =
///     ElevationLevel::new(Some(hard), None, SurfaceRole::Surface, BorderRole::Outline);
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct ElevationTokens {
    /// Slightly raised (a card).
    pub low: ElevationLevel,
    /// Raised (a card under the pointer, a floating toolbar).
    pub medium: ElevationLevel,
    /// Floating over the page (a menu, a dialog).
    pub high: ElevationLevel,
}

impl ElevationTokens {
    /// Experimental: Build from three levels: low, medium, high.
    pub const fn new(low: ElevationLevel, medium: ElevationLevel, high: ElevationLevel) -> Self {
        Self { low, medium, high }
    }

    /// Experimental: The level of `elevation`; [`ElevationLevel::NONE`] for [`Elevation::None`].
    pub const fn level(&self, elevation: Elevation) -> ElevationLevel {
        match elevation {
            Elevation::None => ElevationLevel::NONE,
            Elevation::Low => self.low,
            Elevation::Medium => self.medium,
            Elevation::High => self.high,
        }
    }

    /// Thang của theme có sẵn: mỗi bậc là (dời xuống, độ nhoè, alpha của bóng đen, nền).
    fn built_in(levels: [(f32, f32, f32, SurfaceRole); 3], border: BorderRole) -> Self {
        let [low, medium, high] = levels.map(|(y, blur, alpha, surface)| {
            let shadow = BoxShadow::css(0.0, y, blur, 0.0, Color::new(0.0, 0.0, 0.0, alpha));
            ElevationLevel::new(Some(shadow), None, surface, border)
        });
        Self::new(low, medium, high)
    }
}

/// Experimental: Spacing scale (dp).
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct SpacingTokens {
    /// Extra small.
    pub xs: f32,
    /// Small.
    pub sm: f32,
    /// Medium.
    pub md: f32,
    /// Large.
    pub lg: f32,
    /// Extra large.
    pub xl: f32,
}

impl SpacingTokens {
    /// Experimental: Build from five levels (dp): xs, sm, md, lg, xl.
    ///
    /// Outside the crate, a struct literal can no longer be built (`#[non_exhaustive]`); this function must be used:
    ///
    /// ```
    /// use macon_ui::themes::SpacingTokens;
    /// let s = SpacingTokens::new(1.0, 2.0, 3.0, 4.0, 5.0);
    /// assert_eq!(s.md, 3.0);
    /// ```
    ///
    /// ```compile_fail,E0639
    /// use macon_ui::themes::SpacingTokens;
    /// let _ = SpacingTokens { xs: 1.0, sm: 2.0, md: 3.0, lg: 4.0, xl: 5.0 };
    /// ```
    pub const fn new(xs: f32, sm: f32, md: f32, lg: f32, xl: f32) -> Self {
        Self { xs, sm, md, lg, xl }
    }
}

/// Experimental: Text: font family, size scale (dp), weights and the height of one "line" when scrolling.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct Typography {
    /// Default font family.
    pub family: FontFamily,
    /// Caption.
    pub caption: f32,
    /// Body.
    pub body: f32,
    /// Section title.
    pub title: f32,
    /// Large heading.
    pub headline: f32,
    /// Number of dp per "line" when converting `ScrollDelta::Lines` to dp.
    pub scroll_line_height: f32,
    /// Monospace font family (default `Monospace`): terminal, code, column-aligned numbers.
    pub mono: FontFamily,
    /// Monospace text size (dp).
    pub mono_size: f32,
    /// Weight of captions. All five weights are `NORMAL` in the built-in themes;
    /// [`Element::font_weight`](crate::components::Element::font_weight) wins over them. A family without a face of that
    /// weight is drawn with its nearest face.
    pub caption_weight: FontWeight,
    /// Weight of body text, buttons and fields.
    pub body_weight: FontWeight,
    /// Weight of section titles.
    pub title_weight: FontWeight,
    /// Weight of large headings.
    pub headline_weight: FontWeight,
    /// Weight of monospace text.
    pub mono_weight: FontWeight,
}

impl Typography {
    fn style(&self, size: f32, weight: FontWeight) -> TextStyle {
        TextStyle::new(size)
            .with_family(self.family)
            .with_weight(weight)
    }

    /// Experimental: Caption text style.
    pub fn caption_style(&self) -> TextStyle {
        self.style(self.caption, self.caption_weight)
    }

    /// Experimental: Body text style.
    pub fn body_style(&self) -> TextStyle {
        self.style(self.body, self.body_weight)
    }

    /// Experimental: Section title text style.
    pub fn title_style(&self) -> TextStyle {
        self.style(self.title, self.title_weight)
    }

    /// Experimental: Large heading text style.
    pub fn headline_style(&self) -> TextStyle {
        self.style(self.headline, self.headline_weight)
    }

    /// Experimental: Monospace text style (`mono` at size `mono_size`).
    pub fn mono_style(&self) -> TextStyle {
        TextStyle::new(self.mono_size)
            .with_family(self.mono)
            .with_weight(self.mono_weight)
    }

    /// Experimental: Text style by role (`TextRole`): `Caption`, `Body`, `Title`, `Headline` use the theme's sizes
    /// and weights with the family `family`; `Mono` uses [`Typography::mono_style`].
    pub fn style_for(&self, role: TextRole) -> TextStyle {
        match role {
            TextRole::Caption => self.caption_style(),
            TextRole::Body => self.body_style(),
            TextRole::Title => self.title_style(),
            TextRole::Headline => self.headline_style(),
            TextRole::Mono => self.mono_style(),
        }
    }
}

/// Experimental: Control and hit area sizes (dp). Minimum sizes per WCAG 2.5.8 (AA).
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct ControlTokens {
    /// Minimum hit area per dimension (WCAG 2.5.8): 24.
    pub min_target: f32,
    /// Button and input height: 32.
    pub control_height: f32,
    /// Compact control height (list rows, toolbar buttons): 28.
    pub compact_height: f32,
    /// Tab bar height: 36.
    pub tab_bar_height: f32,
    /// Status bar height: 24.
    pub status_bar_height: f32,
    /// Sidebar width: 240.
    pub sidebar_width: f32,
    /// Height of one list row: 28.
    pub list_row_height: f32,
    /// Side of the tab close button: 28 (spec recommendation; minimum 24 = `min_target`).
    pub tab_close_size: f32,
    /// Icon side: 16.
    pub icon_size: f32,
    /// Focus ring thickness: 2. 0 draws no focus ring at all, text inputs included: the application must then show the
    /// focus in another way. A negative or non-finite value counts as 2.
    pub focus_ring_width: f32,
    /// `outline` border thickness: 1.
    pub outline_width: f32,
    /// Scrollbar thickness: 6. The scrollbar is not a separate hit area: drag/scroll with the wheel and keyboard, so
    /// it is not bound by `min_target`.
    pub scrollbar_width: f32,
    /// Experimental: Thickness of the `split_pane` drag divider: 8 (see [`crate::widgets::split`] on this size
    /// versus `min_target`).
    pub splitter_size: f32,
    /// Experimental: Draw the focus ring whenever a widget has the focus, also after a mouse click or a touch: `false`.
    /// By default the ring appears only when the focus comes from the keyboard (see
    /// [`Element::focusable`](crate::components::Element::focusable)).
    pub focus_ring_always: bool,
}

impl ControlTokens {
    /// Experimental: Build from twelve sizes (dp), in field order: `min_target`, `control_height`,
    /// `compact_height`, `tab_bar_height`, `status_bar_height`, `sidebar_width`, `list_row_height`,
    /// `tab_close_size`, `icon_size`, `focus_ring_width`, `outline_width`, `scrollbar_width`. `splitter_size` is 8
    /// and `focus_ring_always` is `false`; assign those fields to change them.
    #[allow(clippy::too_many_arguments)]
    pub const fn new(
        min_target: f32,
        control_height: f32,
        compact_height: f32,
        tab_bar_height: f32,
        status_bar_height: f32,
        sidebar_width: f32,
        list_row_height: f32,
        tab_close_size: f32,
        icon_size: f32,
        focus_ring_width: f32,
        outline_width: f32,
        scrollbar_width: f32,
    ) -> Self {
        Self {
            min_target,
            control_height,
            compact_height,
            tab_bar_height,
            status_bar_height,
            sidebar_width,
            list_row_height,
            tab_close_size,
            icon_size,
            focus_ring_width,
            outline_width,
            scrollbar_width,
            splitter_size: 8.0,
            focus_ring_always: false,
        }
    }

    /// Experimental: Every height/side of a clickable control with its name (each value must be ≥ `min_target`).
    pub fn target_sizes(&self) -> [(&'static str, f32); 6] {
        [
            ("control_height", self.control_height),
            ("compact_height", self.compact_height),
            ("tab_bar_height", self.tab_bar_height),
            ("status_bar_height", self.status_bar_height),
            ("list_row_height", self.list_row_height),
            ("tab_close_size", self.tab_close_size),
        ]
    }
}

/// Experimental: How much room controls and spacing take (see [`Theme::with_density`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum Density {
    /// Large controls and wide spacing: touch, forms with few fields.
    Comfortable,
    /// The sizes of the built-in themes.
    #[default]
    Standard,
    /// Small controls and tight spacing: large tables, tools.
    Compact,
}

/// Experimental: Motion durations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct MotionTokens {
    /// Fast (hover, press).
    pub fast: Duration,
    /// Medium.
    pub normal: Duration,
    /// Slow (appear/disappear).
    pub slow: Duration,
    /// Blink period of the text caret.
    pub caret_blink: Duration,
}

impl MotionTokens {
    /// Experimental: Build from four durations: fast, medium, slow, caret blink period.
    pub const fn new(
        fast: Duration,
        normal: Duration,
        slow: Duration,
        caret_blink: Duration,
    ) -> Self {
        Self {
            fast,
            normal,
            slow,
            caret_blink,
        }
    }
}

/// Experimental: The UI token set. The token structs are `#[non_exhaustive]`: outside the crate start from
/// `Theme::light()`/`dark()` and then assign individual fields, do not build with a struct literal. Dp sizes and
/// motion are the same in both modes; only colors and elevation differ.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct Theme {
    /// Light or dark.
    pub mode: ThemeMode,
    /// Colors.
    pub colors: ColorTokens,
    /// Corner radii.
    pub radius: RadiusTokens,
    /// Elevation: shadows, background and border of raised elements.
    pub elevation: ElevationTokens,
    /// Spacing.
    pub spacing: SpacingTokens,
    /// Text.
    pub typography: Typography,
    /// Motion.
    pub motion: MotionTokens,
    /// Control and hit area sizes.
    pub controls: ControlTokens,
}

impl Theme {
    /// Experimental: Light theme.
    pub fn light() -> Self {
        Self::with_colors(
            ThemeMode::Light,
            ColorTokens {
                background: hex(0xFAFAFA),
                surface: hex(0xFFFFFF),
                on_background: hex(0x1C1C1C),
                on_surface: hex(0x1C1C1C),
                text_secondary: hex(0x595959),
                primary: hex(0x1A56DB),
                on_primary: hex(0xFFFFFF),
                error: hex(0xB3261E),
                on_error: hex(0xFFFFFF),
                border: hex(0xC8C8C8),
                focus_ring: hex(0x1A56DB),
                state_layers: StateLayers {
                    hover: 0.08,
                    pressed: 0.12,
                    disabled: 0.38,
                },
                surface_variant: hex(0xF0F0F0),
                // Chỉnh từ #2E7D32 của kế hoạch: chỉ đạt 4,499:1 trên `surface_variant`.
                success: hex(0x2C7A30),
                warning: hex(0x8A5A00),
                outline: hex(0x767676),
                selection: hex(0xBBD6FB),
                scrim: Color::new(0.0, 0.0, 0.0, 0.32),
            },
            ElevationTokens::built_in(
                [
                    (1.0, 3.0, 0.2, SurfaceRole::Surface),
                    (4.0, 12.0, 0.18, SurfaceRole::Surface),
                    (12.0, 32.0, 0.24, SurfaceRole::Surface),
                ],
                BorderRole::None,
            ),
        )
    }

    /// Experimental: Dark theme.
    pub fn dark() -> Self {
        Self::with_colors(
            ThemeMode::Dark,
            ColorTokens {
                background: hex(0x121212),
                surface: hex(0x1E1E1E),
                on_background: hex(0xE8E8E8),
                on_surface: hex(0xE8E8E8),
                text_secondary: hex(0xA8A8A8),
                primary: hex(0x8AB4F8),
                on_primary: hex(0x0B1F3F),
                error: hex(0xF2B8B5),
                on_error: hex(0x601410),
                border: hex(0x444444),
                focus_ring: hex(0x8AB4F8),
                // Engine trộn alpha trong không gian tuyến tính, nên lớp sáng (`on_surface` α) trên nền tối sáng
                // hơn nhiều so với trộn trên kênh sRGB: hover 0,08 và pressed 0,12 làm `text_secondary` chỉ còn
                // 3,49:1 và 2,8:1 trên `surface`. 0,03 / 0,04 giữ ≥ 4,5:1 (xem `text_on_state_layers_keeps_aa`).
                state_layers: StateLayers {
                    hover: 0.03,
                    pressed: 0.04,
                    disabled: 0.38,
                },
                surface_variant: hex(0x2A2A2A),
                success: hex(0x5FD47A),
                warning: hex(0xE5C07B),
                outline: hex(0x7A7A7A),
                selection: hex(0x264F78),
                scrim: Color::new(0.0, 0.0, 0.0, 0.48),
            },
            ElevationTokens::built_in(
                [
                    (1.0, 3.0, 0.4, SurfaceRole::Surface),
                    (4.0, 12.0, 0.5, SurfaceRole::SurfaceVariant),
                    (12.0, 32.0, 0.6, SurfaceRole::SurfaceVariant),
                ],
                BorderRole::Decorative,
            ),
        )
    }

    /// Experimental: The same theme with the spacing and the control heights of `density`: all of `spacing`, and
    /// `control_height`, `compact_height`, `tab_bar_height`, `status_bar_height`, `list_row_height` and `tab_close_size`
    /// of `controls`. No height goes below the theme's own `min_target`. Everything else is kept, text sizes included.
    ///
    /// The values replace those of the theme, also ones the application set: choose the density first, then assign single
    /// fields.
    ///
    /// ```
    /// use macon_ui::themes::{Density, Theme};
    /// let theme = Theme::light().with_density(Density::Compact);
    /// assert!(theme.controls.list_row_height < Theme::light().controls.list_row_height);
    /// assert!(theme.controls.list_row_height >= theme.controls.min_target);
    /// ```
    #[must_use]
    pub fn with_density(mut self, density: Density) -> Self {
        // Khoảng cách, rồi chiều cao: điều khiển, gọn, thanh tab, thanh trạng thái, hàng danh sách, nút đóng tab.
        let (spacing, heights) = match density {
            Density::Comfortable => (
                SpacingTokens::new(4.0, 12.0, 16.0, 24.0, 32.0),
                [40.0, 36.0, 44.0, 28.0, 36.0, 32.0],
            ),
            Density::Standard => (
                SpacingTokens::new(4.0, 8.0, 12.0, 16.0, 24.0),
                [32.0, 28.0, 36.0, 24.0, 28.0, 28.0],
            ),
            Density::Compact => (
                SpacingTokens::new(2.0, 4.0, 8.0, 12.0, 16.0),
                [28.0, 24.0, 32.0, 24.0, 24.0, 24.0],
            ),
        };
        let floor = self.controls.min_target;
        let [control, compact, tab_bar, status_bar, row, close] =
            heights.map(|height: f32| height.max(floor));
        self.spacing = spacing;
        self.controls = ControlTokens {
            control_height: control,
            compact_height: compact,
            tab_bar_height: tab_bar,
            status_bar_height: status_bar,
            list_row_height: row,
            tab_close_size: close,
            ..self.controls
        };
        self
    }

    fn with_colors(mode: ThemeMode, colors: ColorTokens, elevation: ElevationTokens) -> Self {
        Self {
            mode,
            colors,
            elevation,
            radius: RadiusTokens {
                none: 0.0,
                small: 4.0,
                medium: 8.0,
                large: 16.0,
                full: RadiusTokens::FULL,
            },
            spacing: SpacingTokens {
                xs: 4.0,
                sm: 8.0,
                md: 12.0,
                lg: 16.0,
                xl: 24.0,
            },
            typography: Typography {
                family: FontFamily::SansSerif,
                caption: 12.0,
                body: 14.0,
                title: 18.0,
                headline: 24.0,
                scroll_line_height: 20.0,
                mono: FontFamily::Monospace,
                mono_size: 14.0,
                caption_weight: FontWeight::NORMAL,
                body_weight: FontWeight::NORMAL,
                title_weight: FontWeight::NORMAL,
                headline_weight: FontWeight::NORMAL,
                mono_weight: FontWeight::NORMAL,
            },
            motion: MotionTokens {
                fast: Duration::from_millis(100),
                normal: Duration::from_millis(200),
                slow: Duration::from_millis(300),
                caret_blink: Duration::from_millis(530),
            },
            controls: ControlTokens {
                min_target: 24.0,
                control_height: 32.0,
                compact_height: 28.0,
                tab_bar_height: 36.0,
                status_bar_height: 24.0,
                sidebar_width: 240.0,
                list_row_height: 28.0,
                tab_close_size: 28.0,
                icon_size: 16.0,
                focus_ring_width: 2.0,
                outline_width: 1.0,
                scrollbar_width: 6.0,
                splitter_size: 8.0,
                focus_ring_always: false,
            },
        }
    }
}

impl Default for Theme {
    /// Light theme.
    fn default() -> Self {
        Self::light()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::styles::{blend_over, relative_luminance};
    use std::time::Duration;

    const NON_TEXT_MIN: f32 = WCAG_AA_NON_TEXT;

    fn both() -> [(&'static str, Theme); 2] {
        [("light", Theme::light()), ("dark", Theme::dark())]
    }

    #[test]
    fn modes_are_reported() {
        assert_eq!(Theme::light().mode, ThemeMode::Light);
        assert_eq!(Theme::dark().mode, ThemeMode::Dark);
        assert_eq!(Theme::default(), Theme::light());
    }

    #[test]
    fn light_and_dark_differ_and_dark_background_is_darker() {
        let (l, d) = (Theme::light(), Theme::dark());
        assert_ne!(l, d);
        assert!(relative_luminance(d.colors.background) < relative_luminance(l.colors.background));
        assert!(
            relative_luminance(d.colors.on_background) > relative_luminance(d.colors.background)
        );
        assert!(
            relative_luminance(l.colors.on_background) < relative_luminance(l.colors.background)
        );
    }

    #[test]
    fn text_pairs_meet_wcag_aa_in_both_themes() {
        for (name, theme) in both() {
            for (pair, fg, bg) in theme.colors.text_pairs() {
                let r = contrast_ratio(fg, bg);
                assert!(
                    r >= WCAG_AA_NORMAL_TEXT,
                    "{name}/{pair}: tương phản {r:.2} < {WCAG_AA_NORMAL_TEXT}"
                );
            }
        }
    }

    #[test]
    fn text_pairs_cover_every_text_role() {
        let names: Vec<_> = Theme::light()
            .colors
            .text_pairs()
            .iter()
            .map(|p| p.0)
            .collect();
        for expected in [
            "on_background/background",
            "on_surface/surface",
            "text_secondary/surface",
            "text_secondary/background",
            "on_primary/primary",
            "primary/surface",
            "on_error/error",
        ] {
            assert!(names.contains(&expected), "thiếu cặp {expected}");
        }
    }

    #[test]
    fn focus_ring_is_visible_on_background_and_surface() {
        for (name, t) in both() {
            for bg in [t.colors.background, t.colors.surface] {
                let r = contrast_ratio(t.colors.focus_ring, bg);
                assert!(
                    r >= NON_TEXT_MIN,
                    "{name}: focus ring {r:.2} < {NON_TEXT_MIN}"
                );
            }
        }
    }

    #[test]
    fn all_colors_are_opaque_and_in_range() {
        for (name, t) in both() {
            for (token, c) in t.colors.all() {
                assert!(
                    [c.r, c.g, c.b].iter().all(|v| (0.0..=1.0).contains(v)),
                    "{name}/{token}: kênh ngoài [0,1]"
                );
                assert_eq!(c.a, 1.0, "{name}/{token}: phải đục");
            }
        }
    }

    #[test]
    fn state_layer_alphas_are_valid_and_ordered() {
        for (name, t) in both() {
            let s = t.colors.state_layers;
            for (what, v) in [
                ("hover", s.hover),
                ("pressed", s.pressed),
                ("disabled", s.disabled),
            ] {
                assert!(v > 0.0 && v < 1.0, "{name}/{what}: {v}");
            }
            assert!(s.hover < s.pressed, "{name}: nhấn phải đậm hơn hover");
        }
    }

    #[test]
    fn dimension_tokens_are_finite_non_negative_and_increasing() {
        for (name, t) in both() {
            let r = t.radius;
            let radii = [r.none, r.small, r.medium, r.large];
            let s = t.spacing;
            let spaces = [s.xs, s.sm, s.md, s.lg, s.xl];
            let y = &t.typography;
            let sizes = [y.caption, y.body, y.title, y.headline];
            for (what, scale) in [
                ("radius", &radii[..]),
                ("spacing", &spaces[..]),
                ("type", &sizes[..]),
            ] {
                assert!(
                    scale.iter().all(|v| v.is_finite() && *v >= 0.0),
                    "{name}/{what}"
                );
                assert!(
                    scale.windows(2).all(|w| w[0] < w[1]),
                    "{name}/{what} phải tăng dần"
                );
            }
            assert_eq!(r.none, 0.0);
            assert!(
                y.scroll_line_height > y.body,
                "{name}: dòng cuộn phải cao hơn chữ body"
            );
        }
    }

    #[test]
    fn dimension_tokens_are_the_same_in_both_themes() {
        let (l, d) = (Theme::light(), Theme::dark());
        assert_eq!(l.radius, d.radius);
        assert_eq!(l.spacing, d.spacing);
        assert_eq!(l.typography, d.typography);
        assert_eq!(l.motion, d.motion);
        assert_eq!(l.controls, d.controls);
    }

    #[test]
    fn motion_durations_are_ordered_and_bounded() {
        let m = Theme::light().motion;
        assert!(Duration::ZERO < m.fast && m.fast < m.normal && m.normal < m.slow);
        assert!(m.slow <= Duration::from_millis(500));
        assert!(m.caret_blink >= Duration::from_millis(400));
    }

    #[test]
    fn text_style_helpers_use_theme_sizes() {
        let t = Theme::light();
        assert_eq!(t.typography.body_style().size, t.typography.body);
        assert_eq!(t.typography.caption_style().size, t.typography.caption);
        assert_eq!(t.typography.title_style().size, t.typography.title);
        assert_eq!(t.typography.headline_style().size, t.typography.headline);
        assert_eq!(t.typography.body_style().max_width, None);
    }

    #[test]
    fn contrast_checks_pass_in_both_themes() {
        for (name, t) in both() {
            let checks = t.colors.contrast_checks();
            assert!(checks.len() >= 44, "{name}: chỉ {} cặp", checks.len());
            for c in &checks {
                let r = c.ratio();
                assert!(
                    c.passes(),
                    "{name}/{}: tương phản {r:.3} < {}",
                    c.name,
                    c.min
                );
                assert!(
                    c.min == WCAG_AA_NORMAL_TEXT || c.min == WCAG_AA_NON_TEXT,
                    "{name}/{}: ngưỡng lạ {}",
                    c.name,
                    c.min
                );
            }
        }
    }

    #[test]
    fn contrast_checks_cover_the_required_pairs_with_the_right_thresholds() {
        let t = Theme::light().colors;
        let checks = t.contrast_checks();
        let min_of = |name: &str| {
            checks
                .iter()
                .find(|c| c.name == name)
                .unwrap_or_else(|| panic!("thiếu cặp {name}"))
                .min
        };
        for fg in [
            "on_surface",
            "text_secondary",
            "primary",
            "success",
            "warning",
            "error",
        ] {
            for bg in ["background", "surface", "surface_variant"] {
                assert_eq!(min_of(&format!("{fg}/{bg}")), WCAG_AA_NORMAL_TEXT);
            }
        }
        for name in [
            "on_primary/primary",
            "on_error/error",
            "on_surface/selection",
        ] {
            assert_eq!(min_of(name), WCAG_AA_NORMAL_TEXT);
        }
        for fg in [
            "outline",
            "focus_ring",
            "icon:primary",
            "icon:success",
            "icon:warning",
            "icon:error",
        ] {
            for bg in ["background", "surface", "surface_variant"] {
                assert_eq!(min_of(&format!("{fg}/{bg}")), WCAG_AA_NON_TEXT);
            }
        }
        assert_eq!(min_of("focus_ring/selection"), WCAG_AA_NON_TEXT);
        // Tên không trùng nhau.
        let mut names: Vec<_> = checks.iter().map(|c| c.name).collect();
        names.sort_unstable();
        let n = names.len();
        names.dedup();
        assert_eq!(names.len(), n, "tên cặp bị trùng");
        // Đối chiếu giá trị thật với từng token.
        let c = checks.iter().find(|c| c.name == "outline/surface").unwrap();
        assert_eq!((c.fg, c.bg), (t.outline, t.surface));
    }

    #[test]
    fn a_failing_pair_is_detected_by_the_check_type() {
        let c = ContrastCheck::new("x", hex(0x777777), Color::WHITE, WCAG_AA_NORMAL_TEXT);
        assert!(!c.passes());
        let ok = ContrastCheck::new("x", hex(0x777777), Color::WHITE, WCAG_AA_NON_TEXT);
        assert!(ok.passes());
    }

    #[test]
    fn border_is_decorative_and_outline_is_the_meaningful_edge() {
        for (name, t) in both() {
            let c = t.colors;
            for bg in [c.background, c.surface] {
                assert!(
                    contrast_ratio(c.border, bg) < WCAG_AA_NON_TEXT,
                    "{name}: border đã đạt 3:1, đổi nghĩa mất tác dụng"
                );
                assert!(contrast_ratio(c.outline, bg) >= WCAG_AA_NON_TEXT, "{name}");
            }
            assert!(
                !c.contrast_checks()
                    .iter()
                    .any(|k| k.name.starts_with("border"))
            );
        }
    }

    #[test]
    fn text_on_state_layers_keeps_aa() {
        for (name, t) in both() {
            let c = t.colors;
            let s = c.state_layers;
            for (state, alpha) in [("hover", s.hover), ("pressed", s.pressed)] {
                let layer = Color::new(c.on_surface.r, c.on_surface.g, c.on_surface.b, alpha);
                for (bg_name, bg) in [
                    ("surface", c.surface),
                    ("surface_variant", c.surface_variant),
                ] {
                    let blended = blend_over(layer, bg);
                    let r = contrast_ratio(c.on_surface, blended);
                    assert!(
                        r >= WCAG_AA_NORMAL_TEXT,
                        "{name}: on_surface trên {state}/{bg_name}: {r:.2}"
                    );
                }
                // Chữ phụ trên lớp trạng thái phủ `surface` (nền thường gặp của hàng hover).
                let r = contrast_ratio(c.text_secondary, blend_over(layer, c.surface));
                assert!(
                    r >= WCAG_AA_NORMAL_TEXT,
                    "{name}: text_secondary trên {state}/surface: {r:.2}"
                );
            }
            let r = contrast_ratio(c.on_surface, c.surface_variant);
            assert!(
                r >= WCAG_AA_NORMAL_TEXT,
                "{name}: on_surface/surface_variant {r:.2}"
            );
        }
    }

    #[test]
    fn dimension_tokens_follow_grid() {
        for (name, t) in both() {
            let s = t.spacing;
            for (what, v) in [
                ("xs", s.xs),
                ("sm", s.sm),
                ("md", s.md),
                ("lg", s.lg),
                ("xl", s.xl),
            ] {
                assert_eq!(
                    v % 4.0,
                    0.0,
                    "{name}: spacing.{what} = {v} không chia hết cho 4"
                );
            }
            let c = t.controls;
            assert!(c.min_target >= 24.0, "{name}: WCAG 2.5.8");
            for (what, v) in c.target_sizes() {
                assert!(v >= c.min_target, "{name}: {what} = {v} < min_target");
            }
            assert!(t.typography.caption >= 12.0, "{name}: caption");
            assert!(c.control_height > c.compact_height, "{name}");
            for (what, v) in [
                ("sidebar_width", c.sidebar_width),
                ("icon_size", c.icon_size),
                ("focus_ring_width", c.focus_ring_width),
                ("outline_width", c.outline_width),
                ("scrollbar_width", c.scrollbar_width),
            ] {
                assert!(v.is_finite() && v > 0.0, "{name}: {what} = {v}");
            }
            assert!(c.focus_ring_width > c.outline_width, "{name}");
            // Giá trị theo kế hoạch (mục 3.2).
            assert_eq!(
                (
                    c.control_height,
                    c.tab_bar_height,
                    c.status_bar_height,
                    c.sidebar_width
                ),
                (32.0, 36.0, 24.0, 240.0)
            );
        }
    }

    #[test]
    fn mono_typography_defaults_to_monospace_at_body_size() {
        let y = Theme::light().typography;
        assert_eq!(y.mono, FontFamily::Monospace);
        assert_eq!(y.mono_size, 14.0);
        let st = y.mono_style();
        assert_eq!(st.size, 14.0);
        assert_eq!(st.family, FontFamily::Monospace);
        assert_eq!(y.body_style().family, FontFamily::SansSerif);
    }

    #[test]
    fn named_extends_all_and_scrim_is_the_only_translucent_token() {
        for (name, t) in both() {
            let all = t.colors.all();
            let named = t.colors.named();
            assert_eq!(named.len(), all.len() + 6);
            assert_eq!(&named[..all.len()], &all[..], "{name}: thứ tự all() bị đổi");
            for (token, c) in &named {
                assert!(
                    [c.r, c.g, c.b].iter().all(|v| (0.0..=1.0).contains(v)),
                    "{name}/{token}"
                );
                if *token == "scrim" {
                    assert!(c.a > 0.0 && c.a < 1.0, "{name}: scrim phải có alpha");
                    assert_eq!((c.r, c.g, c.b), (0.0, 0.0, 0.0), "{name}: scrim đen");
                } else {
                    assert_eq!(c.a, 1.0, "{name}/{token}: phải đục");
                }
            }
            let mut names: Vec<_> = named.iter().map(|n| n.0).collect();
            names.sort_unstable();
            let n = names.len();
            names.dedup();
            assert_eq!(names.len(), n);
        }
        let (l, d) = (Theme::light().colors.scrim.a, Theme::dark().colors.scrim.a);
        assert!(l < d, "scrim tối phải đậm hơn scrim sáng");
    }

    #[test]
    fn role_returns_the_matching_token() {
        let c = Theme::dark().colors;
        let named: std::collections::HashMap<_, _> = c.named().into_iter().collect();
        for (role, token) in [
            (ColorRole::Background, "background"),
            (ColorRole::Surface, "surface"),
            (ColorRole::SurfaceVariant, "surface_variant"),
            (ColorRole::OnBackground, "on_background"),
            (ColorRole::OnSurface, "on_surface"),
            (ColorRole::TextSecondary, "text_secondary"),
            (ColorRole::Primary, "primary"),
            (ColorRole::OnPrimary, "on_primary"),
            (ColorRole::Error, "error"),
            (ColorRole::OnError, "on_error"),
            (ColorRole::Success, "success"),
            (ColorRole::Warning, "warning"),
            (ColorRole::Outline, "outline"),
            (ColorRole::Border, "border"),
            (ColorRole::FocusRing, "focus_ring"),
            (ColorRole::Selection, "selection"),
            (ColorRole::Scrim, "scrim"),
        ] {
            assert_eq!(c.role(role), named[token], "{token}");
        }
        // Hai vai trò trỏ vào hai trường riêng: đổi một trường không kéo theo trường kia.
        let mut custom = c;
        custom.on_background = Color::rgb(0.25, 0.5, 0.75);
        assert_eq!(custom.role(ColorRole::OnBackground), custom.on_background);
        assert_eq!(custom.role(ColorRole::OnSurface), c.on_surface);
        assert_ne!(
            custom.role(ColorRole::OnBackground),
            custom.role(ColorRole::OnSurface)
        );
    }

    #[test]
    fn built_in_themes_set_on_background_equal_to_on_surface() {
        for (name, t) in both() {
            assert_eq!(t.colors.on_surface, t.colors.on_background, "{name}");
        }
    }

    #[test]
    fn selection_is_distinct_from_the_surfaces_it_sits_on() {
        for (name, t) in both() {
            let c = t.colors;
            for bg in [c.background, c.surface, c.surface_variant] {
                assert_ne!(c.selection, bg, "{name}");
            }
            assert_ne!(c.surface_variant, c.surface, "{name}");
            assert_ne!(c.surface_variant, c.background, "{name}");
        }
    }
}
