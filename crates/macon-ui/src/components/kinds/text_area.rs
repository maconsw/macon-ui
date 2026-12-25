//! [`TextArea`] cùng [`Wrap`] và các giá trị mặc định: mô tả của ô soạn nhiều dòng, dữ liệu của `ElementKind::TextArea`.
//! Đường dẫn công khai là `macon_ui::widgets::text_area::..`.

use std::borrow::Cow;

use crate::callback::Callback;
use crate::components::KeyCapture;
use crate::text_edit::{TextEditState, multiline_text};

/// Experimental: The default cap on the string in [`TextArea`] when the user types or pastes: 1 MiB (1,048,576 UTF-8
/// bytes). A value supplied by the app is not truncated (see [`TextArea::max_bytes`]).
pub const DEFAULT_MAX_BYTES: usize = 1 << 20;

/// Experimental: The default minimum number of lines of [`TextArea`].
pub const DEFAULT_MIN_ROWS: usize = 3;

/// Experimental: The default maximum number of lines of [`TextArea`].
pub const DEFAULT_MAX_ROWS: usize = 8;

/// Experimental: The soft wrapping mode of [`TextArea`] (the single rule, function `wrap_lines`). Never breaks inside a
/// grapheme. The wrap width is the content area width minus the caret width; a non-finite or `≤ 0` width does not wrap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
#[non_exhaustive]
pub enum Wrap {
    /// Experimental: No soft wrapping: one line per paragraph, scrolling horizontally with the caret.
    None,
    /// Experimental: Breaks after whitespace (break opportunity: the boundary right after a breakable all-whitespace
    /// grapheme, or U+200B; non-breaking spaces such as U+00A0 are not opportunities). The longest line whose width
    /// **excluding trailing whitespace** fits the area (hanging whitespace); a word longer than the area breaks by
    /// grapheme. A simplification of UAX #14.
    #[default]
    Word,
    /// Experimental: Breaks at any grapheme boundary: the longest line that fits the area, at least one grapheme.
    Anywhere,
}

/// Experimental: Describes a multi-line text editor (see [`crate::widgets::text_area`]). Built with [`TextArea::new`]
/// then placed in the tree with [`Element::text_area`](crate::components::Element::text_area). The text style follows
/// [`Element::text_role`](crate::components::Element::text_role) like every widget with text.
#[derive(Debug, Clone, PartialEq)]
pub struct TextArea<Msg> {
    pub(crate) value: String,
    pub(crate) on_change: Callback<String, Msg>,
    pub(crate) on_submit: Option<Msg>,
    pub(crate) placeholder: String,
    pub(crate) wrap: Wrap,
    pub(crate) min_rows: usize,
    pub(crate) max_rows: usize,
    pub(crate) max_bytes: usize,
}

impl<Msg> TextArea<Msg> {
    /// Experimental: An editor showing `value` (a string kept by the app, the core's multi-line text rules);
    /// `on_change` turns the new (committed) string into a message. Default: [`Wrap::Word`], `rows(3, 8)`, cap
    /// [`DEFAULT_MAX_BYTES`].
    pub fn new(
        value: impl Into<String>,
        on_change: impl Fn(String) -> Msg + Send + Sync + 'static,
    ) -> Self {
        Self {
            value: value.into(),
            on_change: Callback::new(on_change),
            on_submit: None,
            placeholder: String::new(),
            wrap: Wrap::default(),
            min_rows: DEFAULT_MIN_ROWS,
            max_rows: DEFAULT_MAX_ROWS,
            max_bytes: DEFAULT_MAX_BYTES,
        }
    }

    /// Experimental: Placeholder shown when both the string and preedit are empty (multi-line text rules; one line per
    /// paragraph, no soft wrap). Colored like `TextInput`'s placeholder.
    #[must_use]
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        let text = text.into();
        self.placeholder = match multiline_text(&text) {
            Cow::Borrowed(_) => text,
            Cow::Owned(clean) => clean,
        };
        self
    }

    /// Experimental: The soft wrapping mode (default [`Wrap::Word`]).
    #[must_use]
    pub fn wrap(mut self, wrap: Wrap) -> Self {
        self.wrap = wrap;
        self
    }

    /// Experimental: The editor's line count: `min..=max` lines tall by the number of **paragraphs** of `value` (soft
    /// lines do not make it taller). `min` 0 becomes 1; `max < min` becomes `min`.
    #[must_use]
    pub fn rows(mut self, min: usize, max: usize) -> Self {
        let min = min.max(1);
        self.min_rows = min;
        self.max_rows = max.max(min);
        self
    }

    /// Experimental: The message emitted on Shift+Enter or Ctrl+Enter (not repeats) while the editor is focused.
    #[must_use]
    pub fn on_submit(mut self, msg: Msg) -> Self {
        self.on_submit = Some(msg);
        self
    }

    /// Experimental: The cap on the number of UTF-8 **bytes** that typing, pasting or IME can grow the string to
    /// (default [`DEFAULT_MAX_BYTES`]); the excess is cut at a grapheme boundary.
    ///
    /// The app's `value` is **never truncated**, even if longer than the cap: it is shown whole and `on_change`
    /// receives the whole string. Then the user can delete, or replace the selection with text that is no longer, but
    /// cannot make the string longer.
    #[must_use]
    pub fn max_bytes(mut self, bytes: usize) -> Self {
        self.max_bytes = bytes;
        self
    }

    /// Experimental: The string supplied by the app.
    pub fn value(&self) -> &str {
        &self.value
    }

    /// Chữ chính thật sự hiển thị: `value` qua quy tắc nhiều dòng (`text_edit::multiline_text`, cùng quy tắc với state),
    /// nguồn duy nhất của chữ khi không có state soạn thảo.
    pub(crate) fn display_value(&self) -> Cow<'_, str> {
        multiline_text(&self.value)
    }

    /// Số dòng của ô theo chữ hiển thị `shown`: số đoạn kẹp vào `[min_rows, max_rows]`.
    pub(crate) fn rows_for(&self, shown: &str) -> usize {
        let paragraphs = shown.bytes().filter(|&b| b == b'\n').count() + 1;
        paragraphs.clamp(
            self.min_rows.max(1),
            self.max_rows.max(self.min_rows.max(1)),
        )
    }

    /// Số dòng của ô (layout): [`TextArea::rows_for`] chữ hiển thị.
    pub(crate) fn layout_rows(&self) -> usize {
        self.rows_for(&self.display_value())
    }

    /// Phím ô giữ khi đang focus: mũi tên, Home/End, PageUp/PageDown, Enter. Esc và Tab không bao giờ.
    pub(crate) fn key_capture(&self) -> KeyCapture {
        KeyCapture::NONE
            .with_arrows(true)
            .with_home_end(true)
            .with_page_keys(true)
            .with_enter(true)
    }

    /// State soạn thảo nhiều dòng khớp mô tả này (`value`, trần byte), giữ con trỏ, vùng chọn và preedit của `current` khi
    /// có (state không phải nhiều dòng thì dựng mới).
    pub(crate) fn synced(&self, current: Option<TextEditState>) -> TextEditState {
        let mut state = match current {
            Some(state) if state.is_multiline() => state,
            _ => {
                return TextEditState::multiline(self.value.clone()).with_max_bytes(self.max_bytes);
            }
        };
        if state.max_bytes() != Some(self.max_bytes) {
            state = state.with_max_bytes(self.max_bytes);
        }
        state.set_text(self.value.clone());
        state
    }
}
