//! Vùng chọn của một `RichText` chọn được ([`TextSelection`]), giữ ở `WidgetState::rich_text`.

use std::ops::Range;
use std::sync::Arc;

use crate::engine::text_index::is_grapheme_boundary;

/// Vùng chọn trên `text`: từ `anchor` tới `caret` (byte, ranh giới grapheme của `text`); bằng nhau: không chọn gì, chỉ nhớ
/// điểm neo cho lần nhấn kèm Shift.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TextSelection {
    pub(crate) text: Arc<str>,
    pub(crate) anchor: usize,
    pub(crate) caret: usize,
}

impl TextSelection {
    /// Chưa chọn gì, neo ở đầu chữ.
    pub(crate) fn new(text: Arc<str>) -> Self {
        Self {
            text,
            anchor: 0,
            caret: 0,
        }
    }

    pub(crate) fn range(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }

    /// Chữ đang chọn; `None` khi không chọn gì.
    pub(crate) fn selected(&self) -> Option<&str> {
        self.text.get(self.range()).filter(|text| !text.is_empty())
    }

    /// Cùng điểm neo, không chọn gì.
    pub(crate) fn collapsed(&self) -> Self {
        Self {
            caret: self.anchor,
            ..self.clone()
        }
    }

    /// Chọn cả chữ.
    pub(crate) fn all(&self) -> Self {
        Self {
            anchor: 0,
            caret: self.text.len(),
            ..self.clone()
        }
    }

    /// Vùng chọn khi chữ thành `text`: giữ nguyên nếu chữ tới hết vùng chọn không đổi (câu trả lời đang được viết tiếp), không
    /// thì bỏ.
    pub(crate) fn on_text(&self, text: &Arc<str>) -> Self {
        let end = self.range().end;
        let same = Arc::ptr_eq(text, &self.text)
            || (text.as_bytes().get(..end) == self.text.as_bytes().get(..end)
                && is_grapheme_boundary(text, end) == Ok(true));
        if same {
            Self {
                text: text.clone(),
                ..*self
            }
        } else {
            Self::new(text.clone())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(text: &str, anchor: usize, caret: usize) -> TextSelection {
        TextSelection {
            text: text.into(),
            anchor,
            caret,
        }
    }

    #[test]
    fn a_backward_selection_has_the_same_text() {
        assert_eq!(on("abcd", 3, 1).selected(), Some("bc"));
        assert_eq!(on("abcd", 1, 3).selected(), Some("bc"));
        assert_eq!(on("abcd", 2, 2).selected(), None);
    }

    #[test]
    fn text_added_after_the_selection_keeps_it() {
        let kept = on("xin chào", 4, 0).on_text(&"xin chào bạn".into());
        assert_eq!((kept.anchor, kept.caret), (4, 0));
        assert_eq!(&*kept.text, "xin chào bạn");
    }

    #[test]
    fn text_changed_inside_the_selection_drops_it() {
        assert_eq!(on("abcd", 1, 3).on_text(&"abXd".into()).selected(), None);
        assert_eq!(on("abcd", 1, 3).on_text(&"ab".into()).selected(), None);
    }

    #[test]
    fn a_mark_that_joins_the_last_selected_character_drops_the_selection() {
        let joined = on("ab", 0, 1).on_text(&"a\u{301}b".into());
        assert_eq!(joined.selected(), None);
    }
}
