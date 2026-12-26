//! Kiểm tra cỡ chữ trên `DisplayList` (WCAG: chữ giao diện không nhỏ hơn mức tối thiểu).

use crate::engine::display_list::{DisplayList, Primitive};
use crate::engine::geometry::Point;

/// Experimental: A piece of text smaller than the minimum size, reported by [`audit_text_sizes`].
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct TextSizeIssue {
    /// The text content.
    pub text: String,
    /// The origin of the text (in the coordinates of the list containing it).
    pub origin: Point,
    /// The measured text size (dp): the base size, or the size of a span smaller than the minimum.
    pub size: f32,
    /// The minimum that was violated (dp).
    pub min: f32,
}

impl TextSizeIssue {
    /// Experimental: Build from the fields (the struct is `#[non_exhaustive]`).
    pub const fn new(text: String, origin: Point, size: f32, min: f32) -> Self {
        Self {
            text,
            origin,
            size,
            min,
        }
    }
}

/// Experimental: Every piece of text in the UI frame whose size (or the size of one of its spans) is below `min` dp,
/// in paint order. It descends into (nested) clip groups but **not** into viewports: viewport (canvas) content is for
/// the application to check itself. A size that is not a finite positive number (the text will not be painted) is
/// reported too.
///
/// Each piece of text is reported at most once (with the smallest violating size).
pub fn audit_text_sizes(list: &DisplayList, min: f32) -> Vec<TextSizeIssue> {
    let mut issues = Vec::new();
    collect(list, min, &mut issues);
    issues
}

fn collect(list: &DisplayList, min: f32, issues: &mut Vec<TextSizeIssue>) {
    for primitive in list.iter_flat() {
        match primitive {
            Primitive::Text(text) => {
                let bad = |size: f32| !(size.is_finite() && size > 0.0 && size >= min);
                let worst = std::iter::once(text.style.size)
                    .chain(text.spans.iter().filter_map(|span| span.size))
                    .filter(|&size| bad(size))
                    .fold(None, |acc: Option<f32>, size| match acc {
                        Some(a) if a <= size || size.is_nan() => Some(a),
                        _ => Some(size),
                    });
                if let Some(size) = worst {
                    issues.push(TextSizeIssue::new(
                        text.text.clone(),
                        text.origin,
                        size,
                        min,
                    ));
                }
            }
            Primitive::Clip(group) => collect(group.content(), min, issues),
            _ => {}
        }
    }
}
