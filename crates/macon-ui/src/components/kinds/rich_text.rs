//! [`RichText`], [`TextRun`]: mô tả của chữ nhiều kiểu, dữ liệu của `ElementKind::RichText`. Đường dẫn công khai là
//! `macon_ui::widgets::rich_text::..`; phần vẽ và hợp đồng với app ở đó.

use std::ops::Range;
use std::sync::Arc;

use crate::engine::text::{FontStyle, FontWeight};
use crate::text_edit::multiline_text;
use crate::themes::ColorRole;

/// Experimental: A stretch of text with one style, a part of a [`RichText`]. What is not set follows the element
/// (`Element::text_role`, `font_weight`, `font_style`, `text_color`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[must_use]
pub struct TextRun {
    text: String,
    look: RunLook,
}

/// Kiểu của một đoạn; `None`/`false`: theo phần tử.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct RunLook {
    pub(crate) weight: Option<FontWeight>,
    pub(crate) italic: bool,
    pub(crate) code: bool,
    pub(crate) color: Option<ColorRole>,
}

impl RunLook {
    /// Kiểu nghiêng của đoạn trên nền kiểu `base` của phần tử.
    pub(crate) fn slant(self, base: FontStyle) -> FontStyle {
        if self.italic { FontStyle::Italic } else { base }
    }
}

impl TextRun {
    /// Experimental: A run in the style of the element.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            look: RunLook::default(),
        }
    }

    /// Experimental: Bold (weight 700).
    pub fn bold(self) -> Self {
        self.weight(FontWeight::BOLD)
    }

    /// Experimental: Sets the weight.
    pub fn weight(mut self, weight: FontWeight) -> Self {
        self.look.weight = Some(weight);
        self
    }

    /// Experimental: Italic.
    pub fn italic(mut self) -> Self {
        self.look.italic = true;
        self
    }

    /// Experimental: Inline code: the font `Typography::mono` of the theme, at the text size of the element.
    pub fn code(mut self) -> Self {
        self.look.code = true;
        self
    }

    /// Experimental: Sets the text color.
    pub fn color(mut self, color: ColorRole) -> Self {
        self.look.color = Some(color);
        self
    }
}

/// Experimental: A plain run.
impl From<&str> for TextRun {
    fn from(text: &str) -> Self {
        Self::new(text)
    }
}

/// Experimental: A plain run.
impl From<String> for TextRun {
    fn from(text: String) -> Self {
        Self::new(text)
    }
}

/// Một đoạn của [`RichText::text`]: không rỗng, các đoạn liền nhau phủ cả chuỗi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Run {
    pub(crate) range: Range<usize>,
    pub(crate) look: RunLook,
}

/// Experimental: The description of a text made of styled runs (see [`crate::widgets::rich_text`]). Built into an
/// element with [`Element::rich_text`](crate::components::Element::rich_text).
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use]
pub struct RichText {
    pub(crate) text: Arc<str>,
    pub(crate) runs: Vec<Run>,
    pub(crate) selectable: bool,
}

impl RichText {
    /// Experimental: The text of `runs`, one after the other, as one flow: a run does not start a new line. `\n` is a
    /// hard line break (`\r\n` and the Unicode line breaks count as one); other control characters except tab are
    /// dropped.
    pub fn new(runs: impl IntoIterator<Item = impl Into<TextRun>>) -> Self {
        let mut text = String::new();
        let mut kept: Vec<Run> = Vec::new();
        // `\r` ở cuối đoạn trước và `\n` ở đầu đoạn sau là một ngắt dòng.
        let mut after_cr = false;
        for run in runs {
            let TextRun { text: raw, look } = run.into();
            if raw.is_empty() {
                continue;
            }
            let rest = match raw.strip_prefix('\n') {
                Some(rest) if after_cr => rest,
                _ => &raw,
            };
            after_cr = raw.ends_with('\r');
            let start = text.len();
            text.push_str(&multiline_text(rest));
            let range = start..text.len();
            match kept.last_mut() {
                _ if range.is_empty() => {}
                Some(last) if last.look == look => last.range.end = range.end,
                _ => kept.push(Run { range, look }),
            }
        }
        Self {
            text: text.into(),
            runs: kept,
            selectable: true,
        }
    }

    /// Experimental: Whether the user can select and copy the text (default `true`). `false`: a label with mixed
    /// styles, which takes neither the mouse nor focus.
    pub fn selectable(mut self, yes: bool) -> Self {
        self.selectable = yes;
        self
    }

    /// Experimental: The whole text, with line breaks as `\n`: what copying everything gives.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Có gì để chọn không.
    pub(crate) fn can_select(&self) -> bool {
        self.selectable && !self.text.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ranges(rich: &RichText) -> Vec<Range<usize>> {
        rich.runs.iter().map(|run| run.range.clone()).collect()
    }

    #[test]
    fn runs_cover_the_text_without_gaps_or_empty_runs() {
        let rich = RichText::new([
            TextRun::new("a"),
            TextRun::new("").bold(),
            TextRun::new("\u{0}").italic(),
            TextRun::new("bc").code(),
        ]);
        assert_eq!(rich.text(), "abc");
        assert_eq!(ranges(&rich), [0..1, 1..3]);
        assert!(rich.runs[1].look.code);
    }

    #[test]
    fn neighbours_with_the_same_style_become_one_run() {
        let rich = RichText::new([
            TextRun::new("a").bold(),
            TextRun::new("b").bold(),
            TextRun::new("c"),
        ]);
        assert_eq!(ranges(&rich), [0..2, 2..3]);
    }

    #[test]
    fn line_breaks_are_normalized_also_across_runs() {
        assert_eq!(RichText::new(["a\r\nb\rc\u{2028}d"]).text(), "a\nb\nc\nd");
        assert_eq!(RichText::new(["a\r", "\nb"]).text(), "a\nb");
        assert_eq!(RichText::new(["a\n", "\nb"]).text(), "a\n\nb");
        assert_eq!(RichText::new(["a\r", "\n", "\nb"]).text(), "a\n\nb");
    }

    #[test]
    fn only_a_selectable_text_with_content_can_be_selected() {
        assert!(RichText::new(["a"]).can_select());
        assert!(!RichText::new(["a"]).selectable(false).can_select());
        assert!(!RichText::new([""]).can_select());
    }
}
