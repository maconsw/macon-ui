//! Vai trò của chữ, nền, viền và bậc nổi: khoá chọn token trong `Theme`. Ở module con này để `themes` không phụ thuộc
//! `components`; đường dẫn công khai là `macon_ui::components::{TextRole, SurfaceRole, BorderRole, Elevation}`
//! (`components` re-export).

/// Experimental: Text role (selects the type style in `Typography`, see `Typography::style_for`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum TextRole {
    /// Caption.
    Caption,
    /// Body (default).
    #[default]
    Body,
    /// Section title.
    Title,
    /// Large heading.
    Headline,
    /// Monospace text.
    Mono,
}

/// Experimental: The background color role of an element.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum SurfaceRole {
    /// No background is painted (transparent).
    #[default]
    None,
    /// The `background` color.
    Background,
    /// The `surface` color.
    Surface,
    /// The `surface_variant` color.
    SurfaceVariant,
    /// The `primary` color.
    Primary,
    /// The `selection` color.
    Selection,
}

/// Experimental: The border role of an element.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum BorderRole {
    /// No border.
    #[default]
    None,
    /// Decorative border (`border`, below 3:1, must not be the only signal).
    Decorative,
    /// Meaningful border (`outline`, ≥ 3:1).
    Outline,
}

/// Experimental: How far an element stands out from what is behind it (selects a level in `Theme::elevation`, see
/// `ElevationTokens::level`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum Elevation {
    /// Flat: no shadow, and the element keeps its own background and border.
    #[default]
    None,
    /// Slightly raised (a card).
    Low,
    /// Raised (a card under the pointer, a floating toolbar).
    Medium,
    /// Floating over the page (a menu, a dialog).
    High,
}
