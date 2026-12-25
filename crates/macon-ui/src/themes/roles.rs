//! Vai trò chữ [`TextRole`]: khoá chọn kiểu chữ trong `Typography`. Ở module con này để `themes` không phụ thuộc
//! `components`; đường dẫn công khai là `macon_ui::components::TextRole` (`components` re-export).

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
