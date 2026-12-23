//! [`TextArea`] cùng [`Wrap`] và các giá trị mặc định: mô tả của ô soạn nhiều dòng, dữ liệu của `ElementKind::TextArea`.
//! Đường dẫn công khai là `macon_ui::widgets::text_area::..`.

use std::borrow::Cow;

use crate::callback::Callback;
use crate::components::KeyCapture;
use crate::text_edit::{TextEditState, multiline_text};

/// Experimental: Trần mặc định của chuỗi trong [`TextArea`] khi người dùng gõ hay dán: 1 MiB (1.048.576 byte UTF-8). Giá
/// trị do app đưa vào không bị cắt (xem [`TextArea::max_bytes`]).
pub const DEFAULT_MAX_BYTES: usize = 1 << 20;

/// Experimental: Số dòng thấp nhất mặc định của [`TextArea`].
pub const DEFAULT_MIN_ROWS: usize = 3;

/// Experimental: Số dòng cao nhất mặc định của [`TextArea`].
pub const DEFAULT_MAX_ROWS: usize = 8;

/// Experimental: Cách xuống dòng mềm của [`TextArea`] (quy tắc duy nhất, hàm `wrap_lines`). Không bao giờ ngắt giữa một
/// grapheme. Bề rộng ngắt là bề rộng vùng nội dung trừ bề rộng con trỏ; bề rộng không hữu hạn hay `≤ 0` thì không ngắt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
#[non_exhaustive]
pub enum Wrap {
    /// Experimental: Không xuống dòng mềm: mỗi đoạn một dòng, cuộn ngang theo con trỏ.
    None,
    /// Experimental: Ngắt sau khoảng trắng (cơ hội ngắt: ranh giới ngay sau một grapheme toàn khoảng trắng ngắt được, hay
    /// U+200B; khoảng trắng không ngắt như U+00A0 không phải cơ hội). Dòng dài nhất mà bề rộng **không tính khoảng trắng
    /// cuối** vừa vùng (khoảng trắng treo); từ dài hơn vùng thì ngắt theo grapheme. Đơn giản hoá của UAX #14.
    #[default]
    Word,
    /// Experimental: Ngắt ở bất kỳ ranh giới grapheme nào: dòng dài nhất vừa vùng, ít nhất một grapheme.
    Anywhere,
}

/// Experimental: Mô tả một ô soạn văn bản nhiều dòng (xem [`crate::widgets::text_area`]). Dựng bằng [`TextArea::new`] rồi đặt vào cây
/// bằng [`Element::text_area`](crate::components::Element::text_area). Kiểu chữ theo [`Element::text_role`](crate::components::Element::text_role) như mọi widget có chữ.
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
    /// Experimental: Ô hiển thị `value` (chuỗi do app giữ, quy tắc chữ nhiều dòng của lõi); `on_change` đổi chuỗi mới (đã
    /// chốt) thành thông điệp. Mặc định: [`Wrap::Word`], `rows(3, 8)`, trần [`DEFAULT_MAX_BYTES`].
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

    /// Experimental: Chữ gợi ý hiện khi chuỗi và preedit đều rỗng (quy tắc chữ nhiều dòng; mỗi đoạn một dòng, không ngắt
    /// mềm). Màu như chữ gợi ý của `TextInput`.
    #[must_use]
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        let text = text.into();
        self.placeholder = match multiline_text(&text) {
            Cow::Borrowed(_) => text,
            Cow::Owned(clean) => clean,
        };
        self
    }

    /// Experimental: Cách xuống dòng mềm (mặc định [`Wrap::Word`]).
    #[must_use]
    pub fn wrap(mut self, wrap: Wrap) -> Self {
        self.wrap = wrap;
        self
    }

    /// Experimental: Số dòng của ô: cao `min..=max` dòng theo số **đoạn** của `value` (dòng mềm không làm ô cao thêm). `min`
    /// 0 thành 1; `max < min` thành `min`.
    #[must_use]
    pub fn rows(mut self, min: usize, max: usize) -> Self {
        let min = min.max(1);
        self.min_rows = min;
        self.max_rows = max.max(min);
        self
    }

    /// Experimental: Thông điệp phát khi nhấn Shift+Enter hoặc Ctrl+Enter (không lặp) lúc ô đang focus.
    #[must_use]
    pub fn on_submit(mut self, msg: Msg) -> Self {
        self.on_submit = Some(msg);
        self
    }

    /// Experimental: Trần số **byte** UTF-8 mà gõ, dán hay IME làm chuỗi dài tới được (mặc định [`DEFAULT_MAX_BYTES`]);
    /// phần vượt quá bị cắt ở ranh giới grapheme.
    ///
    /// `value` của app **không bao giờ bị cắt**, kể cả khi dài hơn trần: nó hiện trọn và `on_change` nhận trọn chuỗi. Khi đó
    /// người dùng xoá được, thay vùng chọn bằng chữ không dài hơn được, nhưng không làm chuỗi dài thêm được.
    #[must_use]
    pub fn max_bytes(mut self, bytes: usize) -> Self {
        self.max_bytes = bytes;
        self
    }

    /// Experimental: Chuỗi do app đưa vào.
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
