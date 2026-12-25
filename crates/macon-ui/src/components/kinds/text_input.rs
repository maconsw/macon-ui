//! [`TextInput`]: mô tả của ô nhập một dòng, dữ liệu của `ElementKind::TextInput`. Đường dẫn công khai là
//! `macon_ui::widgets::text_input::TextInput`.

use std::borrow::Cow;

use crate::callback::Callback;
use crate::components::KeyCapture;
use crate::text_edit::{TextEditState, mask, normalized, single_line_text};

/// Experimental: Describes a single-line text input (see [`crate::widgets::text_input`]). Build it with
/// [`TextInput::new`] and put it in the tree with [`Element::text_input`](crate::components::Element::text_input). The
/// text style follows [`Element::text_role`](crate::components::Element::text_role) like every widget with text.
#[derive(Clone, PartialEq)]
pub struct TextInput<Msg> {
    pub(crate) value: String,
    pub(crate) on_change: Callback<String, Msg>,
    pub(crate) on_submit: Option<Msg>,
    pub(crate) on_cancel: Option<Msg>,
    pub(crate) placeholder: String,
    pub(crate) max_len: Option<usize>,
    pub(crate) masked: bool,
}

/// A masked field ([`TextInput::masked`]) does not print `value`.
impl<Msg: std::fmt::Debug> std::fmt::Debug for TextInput<Msg> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self {
            value,
            on_change,
            on_submit,
            on_cancel,
            placeholder,
            max_len,
            masked,
        } = self;
        let value: &dyn std::fmt::Debug = if *masked { &"<masked>" } else { value };
        f.debug_struct("TextInput")
            .field("value", value)
            .field("on_change", on_change)
            .field("on_submit", on_submit)
            .field("on_cancel", on_cancel)
            .field("placeholder", placeholder)
            .field("max_len", max_len)
            .field("masked", masked)
            .finish()
    }
}

impl<Msg> TextInput<Msg> {
    /// Experimental: An input showing `value` (a string held by the app); `on_change` turns the new (committed) string
    /// into a message. Control characters and line/paragraph breaks (newline, tab, U+2028, U+2029...) in `value` are
    /// not displayed (single-line core, rule `text_edit::single_line_text`).
    pub fn new(
        value: impl Into<String>,
        on_change: impl Fn(String) -> Msg + Send + Sync + 'static,
    ) -> Self {
        Self {
            value: value.into(),
            on_change: Callback::new(on_change),
            on_submit: None,
            on_cancel: None,
            placeholder: String::new(),
            max_len: None,
            masked: false,
        }
    }

    /// Experimental: Placeholder text shown when both the string and the preedit are empty. Color: `text_secondary` on
    /// ordinary backgrounds (`Background`, `Surface`, `SurfaceVariant`); on other backgrounds (`Primary`, `Selection`)
    /// it is the "on" color of that background, to keep contrast; a disabled input dims it like the rest of the input
    /// (same rule as `paint`). One line like the main text: control characters and line/paragraph breaks are removed
    /// right here (same rule `text_edit::single_line_text`), so neither paint path ever hands them to the renderer.
    #[must_use]
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        let text = text.into();
        self.placeholder = match single_line_text(&text) {
            Cow::Borrowed(_) => text,
            Cow::Owned(clean) => clean,
        };
        self
    }

    /// Experimental: The message emitted when Enter is pressed (without Ctrl/Alt/Logo) while the input has focus. With
    /// it the input keeps Enter; without it Enter continues along the common key order.
    #[must_use]
    pub fn on_submit(mut self, msg: Msg) -> Self {
        self.on_submit = Some(msg);
        self
    }

    /// Experimental: The message emitted when Esc is pressed while the input has focus. With it the input keeps Esc;
    /// without it Esc continues (in a modal: the `on_dismiss` of the topmost modal).
    #[must_use]
    pub fn on_cancel(mut self, msg: Msg) -> Self {
        self.on_cancel = Some(msg);
        self
    }

    /// Experimental: The maximum number of **graphemes** in the string. Typing or pasting beyond it is cut off; a
    /// longer `value` from the app is truncated when displayed (and the next edit emits `on_change` with the truncated
    /// string).
    #[must_use]
    pub fn max_len(mut self, graphemes: usize) -> Self {
        self.max_len = Some(graphemes);
        self
    }

    /// Experimental: Masked input (password): each grapheme is painted as one `•`. `false` shows the text again,
    /// keeping the caret and selection.
    ///
    /// Copy and cut do nothing, paste works; Ctrl+←/→, Ctrl+Backspace/Delete treat the whole string as one word; there
    /// is no undo; the window's IME is off while the input has focus. `on_change` and [`TextInput::value`] are still
    /// the real text. See the section "Masking" of [`crate::widgets::text_input`].
    #[must_use]
    pub fn masked(mut self, masked: bool) -> Self {
        self.masked = masked;
        self
    }

    /// Experimental: The string passed in by the app.
    pub fn value(&self) -> &str {
        &self.value
    }

    /// Chữ chính thật sự hiển thị: `value` đã qua `text_edit::single_line_text` và cắt theo `max_len` ở ranh giới grapheme, rồi che nếu
    /// [`TextInput::masked`]. Nguồn
    /// duy nhất của chữ hiển thị khi không có state soạn thảo (`paint` gọi trực tiếp); đường `UiApp` dựng state bằng
    /// chính quy tắc này (`text_edit::normalized`), nên hai đường cho cùng chữ.
    pub(crate) fn display_value(&self) -> Cow<'_, str> {
        let shown = normalized(&self.value, self.max_len);
        if self.masked {
            Cow::Owned(mask(&shown))
        } else {
            shown
        }
    }

    /// Nhóm phím điều hướng ô giữ khi đang focus: mũi tên và Home/End luôn; Enter khi có `on_submit`, Esc khi có
    /// `on_cancel`. Tab không bao giờ (vẫn chuyển focus).
    pub(crate) fn key_capture(&self) -> KeyCapture {
        KeyCapture::NONE
            .with_arrows(true)
            .with_home_end(true)
            .with_enter(self.on_submit.is_some())
            .with_escape(self.on_cancel.is_some())
    }

    /// State soạn thảo khớp mô tả này (`value`, `max_len`, `masked`), giữ con trỏ, vùng chọn, preedit và lịch sử hoàn tác
    /// của `current` khi có (`value` khác chuỗi đang có thì lịch sử bị xoá, `TextEditState::set_text`).
    pub(crate) fn synced(&self, current: Option<TextEditState>) -> TextEditState {
        let limited = |state: TextEditState| match self.max_len {
            Some(n) => state.with_max_len(n),
            None => state,
        };
        let Some(mut state) = current else {
            return limited(TextEditState::new(self.value.clone())).with_masked(self.masked);
        };
        if state.max_len() != self.max_len {
            state = match self.max_len {
                Some(n) => state.with_max_len(n),
                None => state.without_max_len(),
            };
        }
        state.set_text(self.value.clone());
        state.with_masked(self.masked)
    }
}
