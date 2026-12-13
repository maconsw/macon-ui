//! Kiểm tra cỡ chữ trên `DisplayList` (WCAG: chữ giao diện không nhỏ hơn mức tối thiểu).

use crate::engine::display_list::{DisplayList, Primitive};
use crate::engine::geometry::Point;

/// Experimental: Một đoạn chữ có cỡ nhỏ hơn mức tối thiểu, do [`audit_text_sizes`] báo.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct TextSizeIssue {
    /// Nội dung đoạn chữ.
    pub text: String,
    /// Gốc của đoạn chữ (toạ độ của danh sách chứa nó).
    pub origin: Point,
    /// Cỡ chữ đo được (dp): cỡ gốc, hoặc cỡ của một span nhỏ hơn mức tối thiểu.
    pub size: f32,
    /// Mức tối thiểu bị vi phạm (dp).
    pub min: f32,
}

impl TextSizeIssue {
    /// Experimental: Dựng từ các trường (struct là `#[non_exhaustive]`).
    pub const fn new(text: String, origin: Point, size: f32, min: f32) -> Self {
        Self {
            text,
            origin,
            size,
            min,
        }
    }
}

/// Experimental: Mọi đoạn chữ của khung giao diện có cỡ (hoặc cỡ của một span) nhỏ hơn `min` dp, theo thứ tự
/// vẽ. Đi vào các nhóm clip (lồng nhau) nhưng **không** vào viewport: nội dung viewport (canvas) là việc
/// của ứng dụng tự kiểm. Cỡ không phải số hữu hạn dương (chữ sẽ không được vẽ) cũng bị báo.
///
/// Mỗi đoạn chữ báo nhiều nhất một lần (với cỡ nhỏ nhất vi phạm).
pub fn audit_text_sizes(list: &DisplayList, min: f32) -> Vec<TextSizeIssue> {
    let mut issues = Vec::new();
    collect(list, min, &mut issues);
    issues
}

fn collect(list: &DisplayList, min: f32, issues: &mut Vec<TextSizeIssue>) {
    for primitive in list.iter() {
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
