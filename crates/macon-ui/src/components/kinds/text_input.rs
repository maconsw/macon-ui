//! [`TextInput`]: mô tả của ô nhập một dòng, dữ liệu của `ElementKind::TextInput`. Đường dẫn công khai là
//! `macon_ui::widgets::text_input::TextInput`.

use std::borrow::Cow;

use crate::callback::Callback;
use crate::components::KeyCapture;
use crate::text_edit::{EditCommand, TextEditState, normalized, single_line_text};

/// Experimental: Mô tả một ô nhập văn bản một dòng (xem [`crate::widgets::text_input`]). Dựng bằng [`TextInput::new`] rồi đặt vào cây
/// bằng [`Element::text_input`](crate::components::Element::text_input). Kiểu chữ theo [`Element::text_role`](crate::components::Element::text_role) như mọi widget có chữ.
#[derive(Debug, Clone, PartialEq)]
pub struct TextInput<Msg> {
    pub(crate) value: String,
    pub(crate) on_change: Callback<String, Msg>,
    pub(crate) on_submit: Option<Msg>,
    pub(crate) on_cancel: Option<Msg>,
    pub(crate) placeholder: String,
    pub(crate) max_len: Option<usize>,
}

impl<Msg> TextInput<Msg> {
    /// Experimental: Ô hiển thị `value` (chuỗi do app giữ); `on_change` đổi chuỗi mới (đã chốt) thành thông điệp. Ký tự
    /// điều khiển và ngắt dòng/đoạn (xuống dòng, tab, U+2028, U+2029...) trong `value` không được hiển thị (lõi một dòng,
    /// quy tắc `text_edit::single_line_text`).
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
        }
    }

    /// Experimental: Chữ gợi ý hiện khi chuỗi và preedit đều rỗng. Màu: `text_secondary` trên nền thường (`Background`,
    /// `Surface`, `SurfaceVariant`); trên nền khác (`Primary`, `Selection`) là màu "trên" nền đó để giữ tương phản; ô vô
    /// hiệu thì mờ đi như phần còn lại của ô (cùng quy tắc với `paint`). Một dòng như chữ chính: ký tự điều khiển và
    /// ngắt dòng/đoạn bị loại ngay ở đây (cùng quy tắc `text_edit::single_line_text`), nên cả hai đường vẽ không bao giờ
    /// đưa chúng tới renderer.
    #[must_use]
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        let text = text.into();
        self.placeholder = match single_line_text(&text) {
            Cow::Borrowed(_) => text,
            Cow::Owned(clean) => clean,
        };
        self
    }

    /// Experimental: Thông điệp phát khi nhấn Enter (không kèm Ctrl/Alt/Logo) lúc ô đang focus. Có nó thì ô giữ Enter;
    /// không có thì Enter đi tiếp theo thứ tự phím chung.
    #[must_use]
    pub fn on_submit(mut self, msg: Msg) -> Self {
        self.on_submit = Some(msg);
        self
    }

    /// Experimental: Thông điệp phát khi nhấn Esc lúc ô đang focus. Có nó thì ô giữ Esc; không có thì Esc đi tiếp (trong
    /// modal: `on_dismiss` của modal trên cùng).
    #[must_use]
    pub fn on_cancel(mut self, msg: Msg) -> Self {
        self.on_cancel = Some(msg);
        self
    }

    /// Experimental: Số **grapheme** tối đa của chuỗi. Gõ hay dán vượt quá bị cắt; `value` dài hơn của app bị cắt khi hiển
    /// thị (và lần sửa kế tiếp phát `on_change` với chuỗi đã cắt).
    #[must_use]
    pub fn max_len(mut self, graphemes: usize) -> Self {
        self.max_len = Some(graphemes);
        self
    }

    /// Experimental: Chuỗi do app đưa vào.
    pub fn value(&self) -> &str {
        &self.value
    }

    /// Chữ chính thật sự hiển thị: `value` đã qua `text_edit::single_line_text` và cắt theo `max_len` ở ranh giới grapheme. Nguồn
    /// duy nhất của chữ hiển thị khi không có state soạn thảo (`paint` gọi trực tiếp); đường `UiApp` dựng state bằng
    /// chính quy tắc này (`text_edit::normalized`), nên hai đường cho cùng chữ.
    pub(crate) fn display_value(&self) -> Cow<'_, str> {
        normalized(&self.value, self.max_len)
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

    /// State soạn thảo khớp mô tả này (`value`, `max_len`), giữ con trỏ, vùng chọn và preedit của `current` khi có.
    pub(crate) fn synced(&self, current: Option<TextEditState>) -> TextEditState {
        let limited = |state: TextEditState| match self.max_len {
            Some(n) => state.with_max_len(n),
            None => state,
        };
        let Some(mut state) = current else {
            return limited(TextEditState::new(self.value.clone()));
        };
        if state.max_len() != self.max_len {
            state = match self.max_len {
                Some(n) => state.with_max_len(n),
                // Lõi U8a không có cách bỏ giới hạn: dựng lại state không giới hạn, giữ vùng chọn và preedit.
                None => {
                    let selection = state.selection();
                    let caret = state.caret();
                    let anchor = if caret == selection.start {
                        selection.end
                    } else {
                        selection.start
                    };
                    let mut fresh = TextEditState::new(state.text());
                    fresh.apply(EditCommand::SetCaret {
                        byte: anchor,
                        select: false,
                    });
                    fresh.apply(EditCommand::SetCaret {
                        byte: caret,
                        select: true,
                    });
                    if let Some(preedit) = state.preedit() {
                        fresh.apply(EditCommand::SetPreedit(preedit.clone()));
                    }
                    fresh
                }
            };
        }
        state.set_text(self.value.clone());
        state
    }
}
