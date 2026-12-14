//! `TextInput` (U8b): ô nhập văn bản **một dòng**, có điều khiển (controlled), dựng trên lõi soạn thảo
//! [`TextEditState`] của U8a.
//!
//! # Mô hình có điều khiển
//!
//! App giữ chuỗi; widget giữ phần còn lại (con trỏ, vùng chọn, preedit của IME, độ lệch cuộn ngang) trong
//! `WidgetState::edit` và `WidgetState::text_scroll_x` của runtime, theo `WidgetId`.
//!
//! - Mỗi lần `view` được dựng lại, `value` của cây mới được đồng bộ vào state (`TextEditState::set_text`): trùng chuỗi
//!   đang có thì **không làm gì** (con trỏ, vùng chọn, preedit giữ nguyên), khác thì chuỗi được thay và con trỏ, điểm
//!   neo được kẹp về ranh giới grapheme của chuỗi mới.
//! - `on_change(chuỗi mới)` được phát **khi và chỉ khi** một thao tác của người dùng đổi chuỗi **đã chốt** (gõ, IME chốt
//!   chữ, xoá). Preedit (chữ IME đang soạn), di chuyển con trỏ, chọn, hay việc app tự đổi `value` không phát gì, nên app
//!   trả lại đúng giá trị nhận được không tạo vòng lặp.
//! - App từ chối thay đổi (giữ `value` cũ) thì khung sau chuỗi trở về giá trị của app.
//!
//! # Một cổng giao
//!
//! Mọi đầu vào của ô (phím nhấn và lặp, `TextInput` đi kèm phím, văn bản độc lập, `ImePreedit`, `ImeDisabled`, nhấn và
//! kéo chuột) đi qua **cùng** các bước định tuyến của `dispatch` (thứ tự phím, đích của lần nhấn, phạm vi modal) rồi qua
//! cổng duy nhất `UiApp::deliver_input`, như canvas; không có đường thứ hai. Chi tiết:
//!
//! - Chữ chỉ vào ô qua `PlatformEvent::TextInput` (gõ phím hoặc IME chốt). `Key::text` **không** được chèn, nên engine
//!   phát `Key { text: Some(t) }` rồi `TextInput(t)` thì chữ được chèn **một** lần.
//! - Phím nhấn và lặp được đổi sang lệnh bằng [`command_for_key`] (U8a). Enter phát `on_submit`, Esc phát `on_cancel`;
//!   ô chỉ giữ hai phím đó khi có thông điệp tương ứng, nên Esc trong một modal mà ô không có `on_cancel` vẫn đóng modal
//!   (`on_dismiss`). Mũi tên, Home/End luôn là của ô khi nó đang focus; Tab vẫn chuyển focus.
//! - `ImePreedit` đặt preedit (rỗng là huỷ), `ImeDisabled` huỷ preedit. Ô mất focus thì preedit bị huỷ.
//!   Đường IME **đã kiểm bằng giả lập sự kiện; chưa kiểm bằng IME thật** (Telex, Unikey, IME tiếng Nhật trên cửa sổ thật:
//!   xem `examples/form.rs`, chờ kiểm tay).
//! - Nhấn nút chính đặt con trỏ tại điểm nhấn (Shift: mở rộng vùng chọn), kéo khi còn giữ nút thì chọn.
//!
//! # Đo và vẽ
//!
//! Vị trí con trỏ trên màn hình do [`CaretMetrics`] tính. `UiHost::caret_metrics` cho host cài bản riêng; không có
//! (mặc định, kể cả `Context` của engine: bản engine được ghim chưa có API bố cục chữ qua `Context`) thì dùng
//! [`MeasureCaret`], đo **tiền tố** chuỗi bằng `measure_text`. Trước mỗi lần vẽ, `UiApp` dựng **khung đã vẽ**
//! (`TextFrame`) của mỗi ô từ một lần đo duy nhất: chữ đã vẽ, gốc chữ (đã trừ độ lệch cuộn ngang giữ con trỏ trong vùng
//! nhìn), vùng chọn, gạch chân preedit, hộp con trỏ. Vẽ, hit-test của chuột và vùng IME báo cho host đều đọc khung đó,
//! nên ba việc không lệch nhau.
//!
//! Hit-test chỉ đọc **snapshot** đó (cả chữ đã vẽ, không đọc chuỗi của state), vì sự kiện chuột có thể tới trước
//! `RedrawRequested` khi state đã đổi (chữ vừa gõ chưa vẽ, preedit đã vẽ nhưng không thuộc chuỗi đã chốt). Chỉ số tìm được
//! trên chữ đã vẽ được đưa sang chuỗi hiện tại theo tiền tố/hậu tố chung dài nhất (`map_painted_byte`), luôn trên ranh
//! giới grapheme của chuỗi hiện tại và không bao giờ vào phần chưa vẽ.
//!
//! # Nhấp nháy
//!
//! Con trỏ nhấp nháy theo `theme.motion.caret_blink` bằng **một** hẹn giờ nội bộ của UI, chỉ khi có ô đang focus **và**
//! cửa sổ đang có focus; không có thì không có hẹn nào. Mỗi lần đổi chủ hay sửa chữ, hẹn cũ bị huỷ trước khi hẹn mới
//! được tạo (con trỏ hiện lại ngay). Host từ chối hẹn (hết ngân sách) thì con trỏ đứng yên ở trạng thái hiện.

use std::borrow::Cow;
use std::collections::HashMap;
use std::ops::Range;
use std::time::Duration;

use crate::callback::Callback;
use crate::components::{BorderRole, Element, ElementKind, KeyCapture, SurfaceRole};
use crate::engine::display_list::{RectPrimitive, TextPrimitive};
use crate::engine::geometry::{Point, Rect, Size};
use crate::engine::input::{Key, Modifiers, NamedKey};
use crate::engine::scheduler::TimerId;
use crate::engine::text::TextStyle;
use crate::engine::text_index;
use crate::id::WidgetId;
use crate::layouts::{
    LINE_HEIGHT_FACTOR, LayoutNode, Length, TextMeasure, intersect, snap_to_pixel,
};
use crate::paint::{NodeCtx, Painter, corner_radius, has_area, scale_alpha};
use crate::runtime::UiRuntime;
use crate::text_edit::{EditCommand, Preedit, TextEditState, command_for_key, normalized};
use crate::themes::Theme;

// ---------------------------------------------------------------------------------------------
// Mô tả
// ---------------------------------------------------------------------------------------------

/// Experimental: Mô tả một ô nhập văn bản một dòng (xem tài liệu module). Dựng bằng [`TextInput::new`] rồi đặt vào cây
/// bằng [`Element::text_input`]. Kiểu chữ theo [`Element::text_role`] như mọi widget có chữ.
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
    /// điều khiển (xuống dòng, tab...) trong `value` không được hiển thị (lõi một dòng).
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

    /// Experimental: Chữ gợi ý hiện (màu `text_secondary`) khi chuỗi và preedit đều rỗng.
    #[must_use]
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.placeholder = text.into();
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

    /// Chữ chính thật sự hiển thị: `value` đã loại ký tự điều khiển và cắt theo `max_len` ở ranh giới grapheme. Nguồn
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

impl<Msg> Element<Msg> {
    /// Experimental: Ô nhập văn bản một dòng (xem [`crate::widgets::text_input`]). Rộng `Fill` mặc định, cao
    /// `controls.control_height`; focus được, hình con trỏ chuột `Text`.
    ///
    /// Trạng thái soạn thảo bám theo [`WidgetId`]: ô nên có `with_key`, nhất là khi có anh em được chèn hay xoá phía
    /// trước.
    pub fn text_input(t: TextInput<Msg>) -> Self {
        Self::new(ElementKind::TextInput(t)).width(Length::Fill(1.0))
    }
}

// ---------------------------------------------------------------------------------------------
// Đo vị trí con trỏ
// ---------------------------------------------------------------------------------------------

/// Experimental: Hình học của con trỏ trên một dòng chữ, toạ độ **cục bộ** (gốc ở đầu dòng, `x` tăng sang phải). Mọi chỉ
/// số là byte UTF-8; nơi gọi chỉ truyền ranh giới grapheme.
///
/// Chỉ `caret_x` là bắt buộc; `hit_test` và `selection_rects` có cài đặt mặc định dựng trên nó (giả định `caret_x`
/// không giảm theo `byte`: đúng với chữ trái sang phải; chữ hai chiều chưa hỗ trợ).
pub trait CaretMetrics {
    /// Experimental: Toạ độ `x` của con trỏ đứng trước byte `byte` của `text` (0 ở đầu chuỗi).
    fn caret_x(&mut self, text: &str, style: &TextStyle, byte: usize) -> f32;

    /// Experimental: Ranh giới grapheme gần `x` nhất (`x ≤ 0` hay NaN: 0; quá cuối chuỗi: `text.len()`; cách đều hai
    /// ranh giới: ranh giới trước).
    ///
    /// Cài đặt mặc định: tìm nhị phân theo byte, mỗi điểm dò được kẹp về ranh giới grapheme bằng phép tách **cục bộ**
    /// quanh nó (không duyệt cả chuỗi): O(log n) lần `caret_x`, chỉ tại ranh giới grapheme, cộng O(log n × độ dài
    /// grapheme) việc tách chữ.
    fn hit_test(&mut self, text: &str, style: &TextStyle, x: f32) -> usize {
        if text.is_empty() || x.is_nan() {
            return 0;
        }
        let mut a = self.caret_x(text, style, 0);
        if x <= a {
            return 0;
        }
        let mut b = self.caret_x(text, style, text.len());
        if x >= b {
            return text.len();
        }
        // Bất biến: `lo` < `hi` là ranh giới grapheme, a = x(lo) ≤ x < x(hi) = b.
        let (mut lo, mut hi) = (0, text.len());
        loop {
            let mut mid = lo + (hi - lo) / 2;
            while !text.is_char_boundary(mid) {
                mid -= 1;
            }
            if mid == lo {
                mid = lo + text[lo..].chars().next().map_or(0, char::len_utf8);
                if mid >= hi {
                    break;
                }
            }
            // lo < mid < hi; ranh giới grapheme gần `mid` nằm trong [lo, hi] vì lo, hi là ranh giới.
            let (g0, g1) = grapheme_around(text, mid);
            let probe = if g0 > lo {
                g0
            } else if g1 < hi {
                g1
            } else {
                // [lo, hi) là một grapheme: hai ranh giới liền nhau.
                break;
            };
            let m = self.caret_x(text, style, probe);
            if m <= x {
                (lo, a) = (probe, m);
            } else {
                (hi, b) = (probe, m);
            }
        }
        if x - a <= b - x { lo } else { hi }
    }

    /// Experimental: Các hình chữ nhật tô nền cho vùng chọn `range` (một dòng: nhiều nhất một hình, cao một dòng chữ).
    fn selection_rects(&mut self, text: &str, style: &TextStyle, range: Range<usize>) -> Vec<Rect> {
        if range.is_empty() {
            return Vec::new();
        }
        let x0 = self.caret_x(text, style, range.start);
        let x1 = self.caret_x(text, style, range.end);
        vec![Rect::new(
            Point::new(x0.min(x1), 0.0),
            Size::new((x1 - x0).abs(), line_height(style)),
        )]
    }
}

/// Experimental: [`CaretMetrics`] dựng trên một bản đo chữ: `caret_x` là bề rộng của **tiền tố** `text[..byte]`. Tiền tố
/// kết thúc bằng khoảng trắng được đo kèm một chữ mốc rồi trừ bề rộng mốc, để dấu cách cuối vẫn đẩy con trỏ đi dù bản
/// đo bỏ khoảng trắng cuối dòng. Không tính kerning qua ranh giới con trỏ; chữ hai chiều chưa hỗ trợ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MeasureCaret<M>(pub M);

impl<M: TextMeasure> CaretMetrics for MeasureCaret<M> {
    fn caret_x(&mut self, text: &str, style: &TextStyle, byte: usize) -> f32 {
        let mut at = byte.min(text.len());
        while !text.is_char_boundary(at) {
            at -= 1;
        }
        if at == 0 {
            return 0.0;
        }
        let mut style = *style;
        style.max_width = None;
        let prefix = &text[..at];
        let width = if prefix.ends_with(char::is_whitespace) {
            const MARK: &str = "x";
            let with_mark = self.0.measure(&format!("{prefix}{MARK}"), &style).width;
            with_mark - self.0.measure(MARK, &style).width
        } else {
            self.0.measure(prefix, &style).width
        };
        if width.is_finite() {
            width.max(0.0)
        } else {
            0.0
        }
    }
}

/// Hai ranh giới grapheme liền nhau của `text` bao quanh `at` (kẹp về ranh giới ký tự phía trước): `(at, at)` nếu `at`
/// đã là ranh giới. Chỉ tách **cục bộ** quanh `at`, O(độ dài grapheme), không duyệt cả chuỗi như
/// `text_index::check_grapheme_boundary`:
///
/// - ranh giới của `text[..at]` nhỏ hơn `at` là ranh giới của `text` (UAX #29 quyết định một chỗ ngắt bằng ngữ cảnh phía
///   trước và đúng một ký tự phía sau), nên grapheme cuối của tiền tố bắt đầu tại một ranh giới thật `start`
///   (`text_index::prev_grapheme` với chỉ số bằng độ dài tiền tố: không quét);
/// - tách xuôi từ `start` là chính xác vì `start` là ranh giới (cùng lập luận với `text_index::next_grapheme`):
///   grapheme đầu của `text[start..]` kết thúc tại `end ≥ at`.
pub(crate) fn grapheme_around(text: &str, at: usize) -> (usize, usize) {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    if at == 0 || at == text.len() {
        return (at, at);
    }
    let start = text_index::prev_grapheme(&text[..at], at)
        .ok()
        .flatten()
        .unwrap_or(0);
    let end = text_index::next_grapheme(&text[start..], 0)
        .ok()
        .flatten()
        .map_or(text.len(), |n| start + n);
    if end <= at { (at, at) } else { (start, end) }
}

/// Ánh xạ chỉ số byte `byte` của chữ **đã vẽ** (`painted`, chuỗi của khung đã vẽ) sang ranh giới grapheme của chuỗi
/// **hiện tại** `current` (state lúc sự kiện tới, có thể đã đổi sau lần vẽ đó: chữ vừa chèn hay xoá, app đổi giá trị,
/// preedit được vẽ nhưng không thuộc chuỗi đã chốt).
///
/// Quy tắc (tiền tố và hậu tố chung dài nhất): gọi `p` là độ dài (byte) tiền tố chung, `s` là độ dài hậu tố chung
/// (không chồng lên tiền tố). Đoạn `painted[p..len - s]` là phần đã vẽ mà không còn, `current[p..len - s]` là phần
/// **chưa vẽ**.
///
/// - `byte ≤ p` (trong tiền tố chung): giữ nguyên;
/// - hậu tố chung khác rỗng và `byte ≥ painted.len() − s` (bám vào một chữ đã vẽ còn nguyên ở hậu tố): cùng khoảng
///   cách tới cuối chuỗi, `current.len() − (painted.len() − byte)`;
/// - còn lại (trên phần đã bị thay, hay ở cuối chữ đã vẽ khi không có hậu tố chung): `p`, đầu phần thay đổi. Ví dụ đã
///   vẽ `ab`, hiện tại `abx`: nhấn bên phải chữ đang thấy cho 2 (trước `x` chưa vẽ), không phải 3.
///
/// Kết quả được kẹp lùi về ranh giới grapheme của `current`; nếu việc kẹp rơi vào **trong** phần chưa vẽ (hậu tố bắt
/// đầu giữa một grapheme của `current`) thì lấy ranh giới tại hoặc trước `p`. Vì vậy kết quả `r` luôn là ranh giới
/// grapheme của `current`, `r ≤ p` hoặc (`s > 0` và `r ≥ current.len() − s`): không bao giờ nằm trong hay ngay sau
/// phần chưa vẽ trừ khi bám vào chữ đã vẽ phía sau nó; `r` không giảm theo `byte`. Hai chuỗi bằng nhau thì là phép
/// đồng nhất (trên ranh giới grapheme).
pub(crate) fn map_painted_byte(painted: &str, current: &str, byte: usize) -> usize {
    let mut byte = byte.min(painted.len());
    while !painted.is_char_boundary(byte) {
        byte -= 1;
    }
    let floor = |at: usize| grapheme_around(current, at).0;
    if painted == current {
        return floor(byte);
    }
    let prefix: usize = painted
        .chars()
        .zip(current.chars())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum();
    let room = painted.len().min(current.len()) - prefix;
    let mut suffix = 0;
    for (a, b) in painted.chars().rev().zip(current.chars().rev()) {
        if a != b || suffix + a.len_utf8() > room {
            break;
        }
        suffix += a.len_utf8();
    }
    let unpainted_end = current.len() - suffix;
    let mapped = if byte <= prefix {
        byte
    } else if suffix > 0 && byte >= painted.len() - suffix {
        current.len() - (painted.len() - byte)
    } else {
        prefix
    };
    let snapped = floor(mapped);
    if snapped > prefix && snapped < unpainted_end {
        floor(prefix)
    } else {
        snapped
    }
}

/// Chiều cao một dòng chữ của `style` (hệ số của engine; cỡ không hợp lệ: 0).
pub(crate) fn line_height(style: &TextStyle) -> f32 {
    let h = style.size * LINE_HEIGHT_FACTOR;
    if h.is_finite() && h > 0.0 { h } else { 0.0 }
}

// ---------------------------------------------------------------------------------------------
// Khung đã vẽ
// ---------------------------------------------------------------------------------------------

/// Khung đã vẽ của một ô: mọi thứ vẽ, hit-test chuột và vùng IME cần, tính **một lần** trước khi vẽ (toạ độ tuyệt đối).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TextFrame {
    /// Kiểu chữ đã dùng để đo và vẽ.
    pub(crate) style: TextStyle,
    /// Gốc dòng chữ (đã trừ độ lệch cuộn ngang).
    pub(crate) origin: Point,
    /// Chữ được vẽ: chuỗi có preedit chèn vào, hoặc chữ gợi ý.
    pub(crate) shown: String,
    /// `shown` là chữ gợi ý.
    pub(crate) placeholder: bool,
    /// Vùng thấy được của chữ: vùng nội dung của ô giao clip của tổ tiên (rộng hoặc cao 0 khi ô bị cuộn khuất).
    pub(crate) clip: Rect,
    /// Vùng mà vùng IME phải nằm trong: [`ime_bounds`] của clip của tổ tiên (không có thì vùng nội dung) và cửa sổ.
    pub(crate) bounds: Rect,
    /// Nền vùng chọn (chỉ khi ô đang focus và không có preedit).
    pub(crate) selection: Vec<Rect>,
    /// Gạch chân của preedit.
    pub(crate) underline: Option<Rect>,
    /// Hộp con trỏ khi ô đang focus (kể cả lúc con trỏ đang ẩn vì nhấp nháy): nguồn của vùng IME.
    pub(crate) caret: Option<Rect>,
    /// Con trỏ được vẽ ở khung này (đang focus, cửa sổ có focus, pha "hiện" của nhấp nháy).
    pub(crate) caret_visible: bool,
}

/// Vùng mà vùng IME phải nằm trong. **Chính sách**: `region` (clip của tổ tiên, không có thì vùng nội dung của ô) giao
/// cửa sổ; vùng IME không bao giờ ra ngoài cửa sổ, và khi có clip thì nằm trong clip. Hai hình rời nhau (ô còn viền
/// trong cửa sổ nhưng vùng nội dung nằm ngoài, mọi hướng) thì không có điểm nào thoả cả hai; khi đó cửa sổ thắng: kết
/// quả là hộp rỗng tại điểm của cửa sổ gần `region` nhất (`intersect` nhận cửa sổ làm hình thứ nhất nên giao rỗng nằm
/// trong cửa sổ). Luôn hữu hạn khi `window` hữu hạn.
pub(crate) fn ime_bounds(region: Rect, window: Rect) -> Rect {
    intersect(window, region)
}

impl TextFrame {
    /// Chuỗi hiển thị đã vẽ ở khung này (chuỗi có preedit chèn vào; rỗng khi đang hiện chữ gợi ý): chữ mà hit-test
    /// chuột đo, cùng snapshot với `origin` và `style`.
    pub(crate) fn painted(&self) -> &str {
        if self.placeholder { "" } else { &self.shown }
    }

    /// Vùng IME báo cho host: hộp con trỏ cắt vào vùng thấy được của chữ và vào `bounds` (luôn hữu hạn, nằm trong cửa
    /// sổ). Con trỏ không thấy được (ô bị cuộn khuất một phần hay toàn bộ, theo bất kỳ hướng nào) thì là hộp rỗng tại
    /// điểm gần con trỏ nhất trong `bounds`.
    pub(crate) fn ime_area(&self) -> Option<Rect> {
        let caret = self.caret?;
        let (clip, bounds) = (self.clip, self.bounds);
        let finite = [caret, clip, bounds].iter().all(|r| {
            [r.origin.x, r.origin.y, r.size.width, r.size.height]
                .iter()
                .all(|v| v.is_finite())
        });
        if !finite || bounds.size.width < 0.0 || bounds.size.height < 0.0 {
            return None;
        }
        let cut = intersect(intersect(caret, clip), bounds);
        if cut.size.width > 0.0 && cut.size.height > 0.0 {
            return Some(cut);
        }
        // Giao rỗng: gốc của nó có thể nằm ngoài cả hai vùng (hai hộp rời nhau), nên kẹp chính con trỏ vào `bounds`.
        let x = caret
            .origin
            .x
            .clamp(bounds.origin.x, bounds.origin.x + bounds.size.width);
        let y = caret
            .origin
            .y
            .clamp(bounds.origin.y, bounds.origin.y + bounds.size.height);
        Some(Rect::new(Point::new(x, y), Size::new(0.0, 0.0)))
    }
}

/// Khung đã vẽ của mọi ô ở lần vẽ cuối, theo `WidgetId`.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct TextFrames {
    frames: HashMap<WidgetId, TextFrame>,
}

impl TextFrames {
    pub(crate) fn get(&self, id: &WidgetId) -> Option<&TextFrame> {
        self.frames.get(id)
    }

    pub(crate) fn insert(&mut self, id: WidgetId, frame: TextFrame) {
        self.frames.insert(id, frame);
    }
}

/// Bề rộng con trỏ: 1 dp, ít nhất một pixel vật lý.
fn caret_width(scale: f32) -> f32 {
    if scale.is_finite() && scale > 0.0 {
        1.0_f32.max(1.0 / scale)
    } else {
        1.0
    }
}

/// Dữ kiện của chính ô mà [`frame_of`] cần (từ mô tả và phần tử).
pub(crate) struct FrameSpec<'a> {
    /// Kiểu chữ (`Element::text_role`).
    pub(crate) style: TextStyle,
    /// Chữ gợi ý.
    pub(crate) placeholder: &'a str,
    /// Ô vô hiệu (không focus được; không vẽ con trỏ).
    pub(crate) disabled: bool,
}

/// Đầu vào chung của [`frame_of`] cho mọi ô của một khung.
pub(crate) struct FrameInput<'a> {
    pub(crate) theme: &'a Theme,
    pub(crate) scale: f32,
    /// Cửa sổ (dp, gốc 0,0): vùng IME không bao giờ ra ngoài.
    pub(crate) window: Rect,
    /// Con trỏ được vẽ ở pha này (cửa sổ có focus và pha "hiện" của nhấp nháy).
    pub(crate) caret_on: bool,
}

/// Dựng khung đã vẽ của ô `id` (node `node` của layout) và ghi độ lệch cuộn ngang đã chọn vào runtime (setter
/// `set_text_scroll_x`). Ô đang focus: độ lệch nhỏ nhất giữ con trỏ trong vùng nhìn, kẹp vào `[0, bề rộng chữ + con trỏ -
/// vùng nhìn]`; ô không focus: 0 (hiện đầu chuỗi). Chỉ ô đang focus mới được đo (`metrics`), nên chi phí mỗi khung là
/// O(1) lần đo cho mỗi ô không focus. `None` nếu vùng nội dung rỗng.
pub(crate) fn frame_of(
    id: &WidgetId,
    spec: &FrameSpec<'_>,
    node: &LayoutNode,
    runtime: &mut UiRuntime,
    metrics: &mut dyn CaretMetrics,
    input: &FrameInput<'_>,
) -> Option<TextFrame> {
    let content = node.content;
    if !has_area(content) {
        return None;
    }
    let style = spec.style;
    let snap = |v: f32| snap_to_pixel(v, input.scale);
    let line_h = line_height(&style);
    let focused = runtime.focused() == Some(id) && !spec.disabled;
    let edit = runtime.state(id).and_then(|s| s.edit.clone());
    let (text, preedit_range) = edit
        .as_ref()
        .map_or_else(|| (String::new(), None), TextEditState::display);
    let is_placeholder = text.is_empty();
    let shown = if is_placeholder {
        spec.placeholder.to_owned()
    } else {
        text
    };
    let text_y = snap(content.origin.y + ((content.size.height - line_h) / 2.0).max(0.0));
    let caret_w = caret_width(input.scale);
    let mut scroll = 0.0;
    let mut caret = None;
    let mut selection = Vec::new();
    let mut underline = None;
    if focused && let Some(edit) = &edit {
        // Chữ dùng để đo: chuỗi hiển thị thật (rỗng khi đang hiện chữ gợi ý: con trỏ ở đầu).
        let measured: &str = if is_placeholder { "" } else { &shown };
        let caret_byte = match (&preedit_range, edit.preedit()) {
            (Some(range), Some(p)) => range.start + p.cursor.map_or(p.text.len(), |(_, end)| end),
            _ => edit.caret(),
        };
        let x = metrics.caret_x(measured, &style, caret_byte.min(measured.len()));
        let view = content.size.width;
        let stored = runtime.state(id).map_or(0.0, |s| s.text_scroll_x).max(0.0);
        scroll = if stored.is_finite() { stored } else { 0.0 };
        if x - scroll > view - caret_w {
            scroll = x - view + caret_w;
        }
        if x < scroll {
            scroll = x;
        }
        let total = metrics.caret_x(measured, &style, measured.len());
        scroll = scroll.clamp(0.0, (total + caret_w - view).max(0.0));
        let origin_x = snap(content.origin.x - scroll);
        caret = Some(Rect::new(
            Point::new(snap(origin_x + x), text_y),
            Size::new(caret_w, line_h),
        ));
        match &preedit_range {
            Some(range) => {
                let x0 = metrics.caret_x(measured, &style, range.start);
                let x1 = metrics.caret_x(measured, &style, range.end);
                underline = Some(Rect::new(
                    Point::new(origin_x + x0.min(x1), text_y + line_h - caret_w),
                    Size::new((x1 - x0).abs(), caret_w),
                ));
            }
            None => {
                let range = edit.selection();
                selection = metrics
                    .selection_rects(measured, &style, range)
                    .into_iter()
                    .map(|r| {
                        Rect::new(
                            Point::new(origin_x + r.origin.x, text_y + r.origin.y),
                            r.size,
                        )
                    })
                    .collect();
            }
        }
    }
    runtime.set_text_scroll_x(id, scroll);
    let origin = Point::new(snap(content.origin.x - scroll), text_y);
    let clip = node.clip.map_or(content, |c| intersect(c, content));
    let bounds = ime_bounds(node.clip.unwrap_or(content), input.window);
    Some(TextFrame {
        style,
        origin,
        shown,
        placeholder: is_placeholder,
        clip,
        bounds,
        selection,
        underline,
        caret_visible: caret.is_some() && input.caret_on,
        caret,
    })
}

// ---------------------------------------------------------------------------------------------
// Sự kiện
// ---------------------------------------------------------------------------------------------

/// Một đầu vào đã qua cổng giao, tới ô đang là đích (`dispatch::text_input_event`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum TextEvent {
    /// Lần nhấn hay lặp phím (lần nhả không tới ô).
    Key {
        key: Key,
        modifiers: Modifiers,
        repeat: bool,
    },
    /// `TextInput`: gõ phím hoặc IME chốt chữ.
    Commit(String),
    /// `ImePreedit`.
    Preedit(Preedit),
    /// `ImeDisabled`: IME kết thúc, huỷ preedit.
    ImeEnded,
    /// Nhấn nút chính tại điểm này (`extend`: Shift đang giữ, mở rộng vùng chọn).
    Press { at: Point, extend: bool },
    /// Kéo (rê khi ô đang giữ pointer capture).
    Drag { at: Point },
}

/// Kết quả của [`respond`].
#[derive(Debug)]
pub(crate) struct Response<Msg> {
    /// `on_change` (chuỗi đã chốt đổi), `on_submit`, `on_cancel`.
    pub(crate) messages: Vec<Msg>,
    /// State của ô đã đổi: cần vẽ lại.
    pub(crate) repaint: bool,
    /// Chuỗi, con trỏ hay preedit đã đổi: nhấp nháy bắt đầu lại ở pha "hiện".
    pub(crate) edited: bool,
}

impl<Msg> Response<Msg> {
    fn nothing() -> Self {
        Self {
            messages: Vec::new(),
            repaint: false,
            edited: false,
        }
    }

    fn message(msg: Option<&Msg>) -> Self
    where
        Msg: Clone,
    {
        Self {
            messages: msg.cloned().into_iter().collect(),
            ..Self::nothing()
        }
    }
}

/// Không kèm Ctrl/Alt/Logo.
fn is_plain(modifiers: Modifiers) -> bool {
    !modifiers.ctrl && !modifiers.alt && !modifiers.logo
}

/// Ranh giới grapheme của chuỗi **hiện tại** `current` dưới điểm `at`. Chỉ đọc **một** snapshot nhất quán: khung đã
/// vẽ `frame` (chữ đã vẽ, kiểu chữ, gốc chữ đã trừ độ lệch cuộn ngang, cùng một lần vẽ), nên hit-test theo đúng hình
/// người dùng đang thấy kể cả khi state đã đổi mà chưa vẽ lại (chữ vừa chèn trước `RedrawRequested`, app đổi giá trị,
/// preedit). Chỉ số trên chữ đã vẽ được đưa sang `current` bằng [`map_painted_byte`]. Chưa vẽ lần nào thì `None`.
fn hit(
    frame: Option<&TextFrame>,
    metrics: &mut dyn CaretMetrics,
    current: &str,
    at: Point,
) -> Option<usize> {
    let f = frame?;
    let painted = f.painted();
    let byte = metrics.hit_test(painted, &f.style, at.x - f.origin.x);
    Some(map_painted_byte(painted, current, byte))
}

/// Áp một đầu vào lên ô `id` (mô tả `spec`, khung đã vẽ `frame` cho hit-test chuột): đổi state qua setter `set_edit`,
/// trả thông điệp. Chỗ **duy nhất** gọi `on_change`, và chỉ khi chuỗi đã chốt đổi.
pub(crate) fn respond<Msg: Clone>(
    spec: &TextInput<Msg>,
    id: &WidgetId,
    runtime: &mut UiRuntime,
    frame: Option<&TextFrame>,
    metrics: &mut dyn CaretMetrics,
    event: TextEvent,
) -> Response<Msg> {
    let Some(mut edit) = runtime.state(id).and_then(|s| s.edit.clone()) else {
        return Response::nothing();
    };
    let command = match event {
        TextEvent::Key {
            key,
            modifiers,
            repeat,
        } => match key {
            Key::Named(NamedKey::Enter) => {
                return if repeat || !is_plain(modifiers) {
                    Response::nothing()
                } else {
                    Response::message(spec.on_submit.as_ref())
                };
            }
            Key::Named(NamedKey::Escape) => {
                return if repeat || !is_plain(modifiers) {
                    Response::nothing()
                } else {
                    Response::message(spec.on_cancel.as_ref())
                };
            }
            _ => command_for_key(&key, modifiers),
        },
        TextEvent::Commit(text) => Some(EditCommand::Insert(text)),
        TextEvent::Preedit(preedit) => Some(EditCommand::SetPreedit(preedit)),
        TextEvent::ImeEnded => Some(EditCommand::ClearPreedit),
        TextEvent::Press { at, extend } => {
            hit(frame, metrics, edit.text(), at).map(|byte| EditCommand::SetCaret {
                byte,
                select: extend,
            })
        }
        TextEvent::Drag { at } => hit(frame, metrics, edit.text(), at)
            .map(|byte| EditCommand::SetCaret { byte, select: true }),
    };
    let Some(command) = command else {
        return Response::nothing();
    };
    let outcome = edit.apply(command);
    let committed = outcome.text_changed.then(|| edit.text().to_owned());
    let repaint = runtime.set_edit(id, Some(edit));
    Response {
        messages: committed
            .map(|text| spec.on_change.call(text))
            .into_iter()
            .collect(),
        repaint,
        edited: outcome.text_changed || outcome.caret_moved || outcome.preedit_changed,
    }
}

/// Ô `id` mất focus: huỷ preedit (IME không còn soạn vào nó). `true` nếu state đổi.
pub(crate) fn blurred(runtime: &mut UiRuntime, id: &WidgetId) -> bool {
    let Some(mut edit) = runtime.state(id).and_then(|s| s.edit.clone()) else {
        return false;
    };
    if edit.preedit().is_none() {
        return false;
    }
    edit.apply(EditCommand::ClearPreedit);
    runtime.set_edit(id, Some(edit))
}

// ---------------------------------------------------------------------------------------------
// Nhấp nháy
// ---------------------------------------------------------------------------------------------

/// Máy trạng thái của con trỏ: ô đang focus (`owner`), hẹn giờ nhấp nháy và pha hiện/ẩn. Bất biến sau mỗi lần
/// [`CaretBlink::sync`]: có hẹn **khi và chỉ khi** có ô đang focus, cửa sổ có focus, chu kỳ khác 0 và host nhận hẹn.
#[derive(Debug, Clone)]
pub(crate) struct CaretBlink {
    owner: Option<WidgetId>,
    timer: Option<TimerId>,
    visible: bool,
}

impl Default for CaretBlink {
    fn default() -> Self {
        Self {
            owner: None,
            timer: None,
            visible: true,
        }
    }
}

/// Việc [`CaretBlink::sync`] yêu cầu người gọi làm.
#[derive(Debug, Default)]
pub(crate) struct BlinkSync {
    /// Ô vừa mất focus (để huỷ preedit của nó).
    pub(crate) blurred: Option<WidgetId>,
    /// Hẹn cũ cần huỷ ở host (huỷ **trước** khi hẹn mới được tạo).
    pub(crate) cancel: Option<TimerId>,
    /// Cần hẹn mới (người gọi đặt hẹn rồi báo lại bằng [`CaretBlink::scheduled`]).
    pub(crate) schedule: bool,
    /// Pha hiện/ẩn đổi: cần vẽ lại.
    pub(crate) repaint: bool,
}

impl CaretBlink {
    /// Con trỏ đang ở pha "hiện".
    pub(crate) fn visible(&self) -> bool {
        self.visible
    }

    /// `id` là hẹn nhấp nháy đang chờ.
    pub(crate) fn owns_timer(&self, id: TimerId) -> bool {
        self.timer == Some(id)
    }

    /// Hẹn nhấp nháy vừa bắn: đổi pha (hẹn kế tiếp do [`CaretBlink::sync`] đặt, giữ pha mới).
    pub(crate) fn fired(&mut self) {
        self.timer = None;
        self.visible = !self.visible;
    }

    /// Đồng bộ với ô đang focus `focused` (ô `TextInput` không vô hiệu, `None` nếu không có), trạng thái focus của cửa
    /// sổ, chu kỳ `period` và cờ `reset` (vừa có sửa chữ hay di chuyển con trỏ: về pha "hiện", hẹn lại từ đầu).
    pub(crate) fn sync(
        &mut self,
        focused: Option<WidgetId>,
        window_focused: bool,
        period: Duration,
        reset: bool,
    ) -> BlinkSync {
        let mut out = BlinkSync::default();
        let mut reset = reset;
        if self.owner != focused {
            out.blurred = std::mem::replace(&mut self.owner, focused);
            reset = true;
        }
        let active = self.owner.is_some() && window_focused && !period.is_zero();
        if !active || reset {
            out.cancel = self.timer.take();
            out.repaint = !self.visible;
            self.visible = true;
        }
        out.schedule = active && self.timer.is_none();
        out
    }

    /// Kết quả của việc đặt hẹn mà [`CaretBlink::sync`] yêu cầu. Host từ chối thì con trỏ đứng yên ở pha "hiện" (thử
    /// lại ở lần đồng bộ sau).
    pub(crate) fn scheduled(&mut self, timer: Option<TimerId>) -> bool {
        self.timer = timer;
        if timer.is_none() && !self.visible {
            self.visible = true;
            return true;
        }
        false
    }

    /// Chạy lại trên engine mới: hẹn của engine cũ đã mất (không huỷ ở host mới).
    pub(crate) fn forget_timer(&mut self) {
        self.timer = None;
        self.visible = true;
    }
}

// ---------------------------------------------------------------------------------------------
// Vẽ
// ---------------------------------------------------------------------------------------------

/// Vẽ ô: nền `surface` (hoặc `.surface(..)` của ô), viền `outline`, rồi (cắt theo vùng nội dung) nền vùng chọn `selection`,
/// chữ (hoặc chữ gợi ý `text_secondary`), gạch chân preedit, con trỏ. Chữ, con trỏ và gạch chân theo màu tường minh
/// `.color(..)` nếu có, không thì màu "trên" nền hiệu lực (cùng `Painter::text_color_over` với `Label` và `Button`); trên
/// nền `Primary` hay `Selection` chữ gợi ý và viền theo màu "trên" nền đó, vùng chọn là màu đó ở alpha `pressed`. Không có
/// khung đã vẽ (gọi `paint` trực tiếp, không qua `UiApp`) thì vẽ [`TextInput::display_value`] (chữ đã loại ký tự điều
/// khiển và cắt theo `max_len`, đúng chữ của đường `UiApp`) từ đầu vùng nội dung, không có con trỏ hay vùng chọn. Vô hiệu:
/// mọi màu mờ đi.
pub(crate) fn paint<Msg>(
    painter: &mut Painter<'_>,
    ctx: &NodeCtx<'_>,
    spec: &TextInput<Msg>,
    frame: Option<&TextFrame>,
) {
    let theme = painter.theme;
    let colors = &theme.colors;
    let disabled = ctx.style.disabled;
    let radius = corner_radius(ctx.style, theme.radius.small);
    // Nền riêng của ô (mặc định `surface`) và nền hiệu lực chữ nằm trên: cùng quy tắc với `Label`.
    let own = match ctx.style.surface {
        SurfaceRole::None => SurfaceRole::Surface,
        role => role,
    };
    let backdrop = painter.backdrop_over(own, ctx.backdrop);
    let fill = painter.surface_color(own).unwrap_or(colors.surface);
    // Chỉ ba nền thường có token riêng cho chữ phụ, viền và vùng chọn (đều đã được audit tương phản); trên nền khác
    // (`Primary`, `Selection`) chúng theo màu "trên" nền (`Painter::on_color_over`) để không mất tương phản.
    let plain_ground = matches!(
        backdrop,
        SurfaceRole::Background | SurfaceRole::Surface | SurfaceRole::SurfaceVariant
    );
    let on_color = painter.on_color_over(backdrop);
    // Chữ, con trỏ, gạch chân preedit: màu tường minh hoặc màu "trên" nền hiệu lực (`Painter::text_color_over`).
    let text_color = painter.text_color_over(backdrop, ctx.style);
    let placeholder_color = painter.fade(
        if plain_ground {
            colors.text_secondary
        } else {
            on_color
        },
        disabled,
    );
    let border = painter
        .border_of(BorderRole::Outline)
        .map(|(w, c)| (w, if plain_ground { c } else { on_color }));
    let (border_w, border_c) = border.unwrap_or((1.0, colors.outline));
    painter.rect(
        RectPrimitive::new(ctx.node.rect, painter.fade(fill, disabled))
            .rounded(radius)
            .bordered(border_w, painter.fade(border_c, disabled)),
    );
    let content = ctx.node.content;
    let clip = frame.map_or_else(
        || ctx.node.clip.map_or(content, |c| intersect(c, content)),
        |f| f.clip,
    );
    if !has_area(clip) {
        return;
    }
    painter.set_clip(Some(clip));
    let selection_color = if plain_ground {
        colors.selection
    } else {
        scale_alpha(on_color, colors.state_layers.pressed)
    };
    let Some(frame) = frame else {
        let style = theme.typography.style_for(ctx.style.text);
        let value = spec.display_value();
        let (shown, color) = if value.is_empty() {
            (spec.placeholder.as_str(), placeholder_color)
        } else {
            (value.as_ref(), text_color)
        };
        if !shown.is_empty() {
            let y = content.origin.y + ((content.size.height - line_height(&style)) / 2.0).max(0.0);
            painter.text(TextPrimitive::new(
                Point::new(content.origin.x, painter.snap(y)),
                shown,
                color,
                style,
            ));
        }
        return;
    };
    for rect in &frame.selection {
        painter.rect(RectPrimitive::new(*rect, selection_color));
    }
    if !frame.shown.is_empty() {
        let color = if frame.placeholder {
            placeholder_color
        } else {
            text_color
        };
        painter.text(TextPrimitive::new(
            frame.origin,
            frame.shown.as_str(),
            color,
            frame.style,
        ));
    }
    if let Some(underline) = frame.underline {
        painter.rect(RectPrimitive::new(underline, text_color));
    }
    if frame.caret_visible
        && let Some(caret) = frame.caret
    {
        painter.rect(RectPrimitive::new(caret, text_color));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::new(Point::new(x, y), Size::new(w, h))
    }

    fn frame(caret: Rect, clip: Rect, bounds: Rect) -> TextFrame {
        TextFrame {
            style: TextStyle::new(14.0),
            origin: Point::new(0.0, 0.0),
            shown: String::new(),
            placeholder: false,
            clip,
            bounds,
            selection: Vec::new(),
            underline: None,
            caret: Some(caret),
            caret_visible: true,
        }
    }

    fn within(inner: Rect, outer: Rect) -> bool {
        inner.origin.x >= outer.origin.x
            && inner.origin.y >= outer.origin.y
            && inner.origin.x + inner.size.width <= outer.origin.x + outer.size.width
            && inner.origin.y + inner.size.height <= outer.origin.y + outer.size.height
    }

    #[test]
    fn ime_area_is_the_visible_caret_box() {
        let view = rect(0.0, 0.0, 200.0, 120.0);
        let f = frame(
            rect(50.0, 10.0, 1.0, 17.5),
            rect(8.0, 0.0, 184.0, 32.0),
            view,
        );
        assert_eq!(f.ime_area(), Some(rect(50.0, 10.0, 1.0, 17.5)));
    }

    /// Hồi quy: ô bị cuộn khuất **dưới** vùng nhìn có `clip` = giao rỗng mà gốc nằm dưới vùng nhìn; vùng IME phải được
    /// kẹp vào vùng thấy được của tổ tiên, theo mọi hướng.
    #[test]
    fn ime_area_of_a_caret_scrolled_out_in_any_direction_stays_in_bounds() {
        let view = rect(0.0, 0.0, 200.0, 120.0);
        let cases = [
            (rect(50.0, 300.0, 1.0, 17.5), Point::new(50.0, 120.0)),
            (rect(50.0, -80.0, 1.0, 17.5), Point::new(50.0, 0.0)),
            (rect(-40.0, 10.0, 1.0, 17.5), Point::new(0.0, 10.0)),
            (rect(500.0, 10.0, 1.0, 17.5), Point::new(200.0, 10.0)),
        ];
        for (caret, expected) in cases {
            // Clip của ô như `frame_of` tính: nội dung (quanh con trỏ) giao clip tổ tiên, rời nhau nên rỗng.
            let content = rect(caret.origin.x - 10.0, caret.origin.y - 7.0, 100.0, 32.0);
            let clip = intersect(view, content);
            let area = frame(caret, clip, view).ime_area().expect("hữu hạn");
            assert!(within(area, view), "{caret:?} → {area:?}");
            assert_eq!(area.origin, expected);
        }
    }

    /// Hồi quy r2: vùng nội dung (hay clip) và cửa sổ **rời nhau** — ô còn viền trong cửa sổ nhưng nội dung nằm ngoài,
    /// mọi hướng. Giao cũ giữ `max` của hai gốc nên `bounds` rỗng nằm ngoài cửa sổ và vùng IME theo nó ra ngoài.
    #[test]
    fn ime_bounds_of_a_region_disjoint_from_the_window_is_empty_inside_the_window() {
        let window = rect(0.0, 0.0, 300.0, 200.0);
        // Rỗng theo trục rời nhau (gốc ở mép cửa sổ quay về vùng), giữ phần chung theo trục còn lại.
        let cases = [
            (
                "phải",
                rect(310.0, 20.0, 100.0, 30.0),
                rect(300.0, 20.0, 0.0, 30.0),
            ),
            (
                "trái",
                rect(-150.0, 20.0, 100.0, 30.0),
                rect(0.0, 20.0, 0.0, 30.0),
            ),
            (
                "dưới",
                rect(20.0, 260.0, 100.0, 30.0),
                rect(20.0, 200.0, 100.0, 0.0),
            ),
            (
                "trên",
                rect(20.0, -90.0, 100.0, 30.0),
                rect(20.0, 0.0, 100.0, 0.0),
            ),
            (
                "chéo",
                rect(400.0, 400.0, 10.0, 10.0),
                rect(300.0, 200.0, 0.0, 0.0),
            ),
            (
                "chéo ngược",
                rect(-50.0, -50.0, 10.0, 10.0),
                rect(0.0, 0.0, 0.0, 0.0),
            ),
        ];
        for (side, region, expected) in cases {
            let b = ime_bounds(region, window);
            assert_eq!(b, expected, "{side}");
            assert!(within(b, window), "{side}: {b:?}");
        }
        // Có phần chung: chính phần chung, kể cả khi vùng thò ra một phía.
        assert_eq!(
            ime_bounds(rect(250.0, 20.0, 100.0, 30.0), window),
            rect(250.0, 20.0, 50.0, 30.0)
        );
    }

    /// Hồi quy r2: ô có nội dung ngoài cửa sổ ở mọi hướng, theo mọi vị trí con trỏ (cả hai bên gốc vùng nội dung): vùng
    /// IME luôn hữu hạn và trong cửa sổ.
    #[test]
    fn ime_area_of_content_outside_the_window_stays_in_the_window() {
        let window = rect(0.0, 0.0, 300.0, 200.0);
        let regions = [
            rect(303.0, 20.0, 184.0, 32.0),
            rect(-400.0, 20.0, 184.0, 32.0),
            rect(20.0, 240.0, 184.0, 32.0),
            rect(20.0, -90.0, 184.0, 32.0),
            rect(900.0, -900.0, 184.0, 32.0),
        ];
        for region in regions {
            for dx in [-500.0, -1.0, 0.0, 7.0, 190.0, 1000.0] {
                let caret = rect(region.origin.x + dx, region.origin.y + 7.0, 1.0, 17.5);
                // Như `frame_of` khi ô không có clip tổ tiên: vùng thấy được của chữ là vùng nội dung.
                let f = frame(caret, region, ime_bounds(region, window));
                let area = f.ime_area().expect("hữu hạn");
                assert!(
                    [
                        area.origin.x,
                        area.origin.y,
                        area.size.width,
                        area.size.height
                    ]
                    .iter()
                    .all(|v| v.is_finite())
                        && within(area, window),
                    "{region:?} dx={dx}: {area:?}"
                );
            }
        }
    }

    /// Một phép giao cho cả crate: giao rỗng có gốc trong hình thứ nhất, giao có phần chung không đổi.
    #[test]
    fn intersect_of_disjoint_rects_is_an_empty_rect_inside_the_first() {
        let a = rect(10.0, 10.0, 50.0, 40.0);
        for b in [
            rect(100.0, 20.0, 5.0, 5.0),
            rect(-30.0, 20.0, 5.0, 5.0),
            rect(20.0, 100.0, 5.0, 5.0),
            rect(20.0, -30.0, 5.0, 5.0),
            rect(100.0, 100.0, 5.0, 5.0),
        ] {
            for (p, q) in [(a, b), (b, a)] {
                let i = intersect(p, q);
                assert!(i.size.width == 0.0 || i.size.height == 0.0, "{p:?} {q:?}");
                assert!(
                    within(i, p),
                    "gốc của giao rỗng nằm trong hình thứ nhất: {i:?}"
                );
            }
        }
        // Chạm cạnh: rỗng tại cạnh chung; có phần chung: phần chung.
        assert_eq!(
            intersect(a, rect(60.0, 10.0, 5.0, 40.0)),
            rect(60.0, 10.0, 0.0, 40.0)
        );
        assert_eq!(
            intersect(a, rect(40.0, 30.0, 100.0, 100.0)),
            rect(40.0, 30.0, 20.0, 20.0)
        );
    }

    #[test]
    fn ime_area_rejects_non_finite_geometry() {
        let view = rect(0.0, 0.0, 200.0, 120.0);
        let bad = frame(rect(f32::NAN, 0.0, 1.0, 17.5), view, view);
        assert_eq!(bad.ime_area(), None);
        let bad = frame(
            rect(0.0, 0.0, 1.0, 17.5),
            view,
            rect(0.0, 0.0, f32::INFINITY, 1.0),
        );
        assert_eq!(bad.ime_area(), None);
    }

    /// Hẹn thật thứ `n` của một `Scheduler` của engine (không dựng được `TimerId` từ số).
    fn timer(n: u64) -> TimerId {
        let mut s = crate::engine::scheduler::Scheduler::new();
        let now = std::time::Instant::now();
        let mut id = s.after(now, Duration::from_millis(1)).expect("hẹn");
        for _ in 0..n {
            id = s.after(now, Duration::from_millis(1)).expect("hẹn");
        }
        id
    }

    #[test]
    fn blink_keeps_one_timer_iff_focused_window_focused_and_period_nonzero() {
        let period = Duration::from_millis(530);
        let a = WidgetId::root().positional_child(0);
        let mut b = CaretBlink::default();
        let out = b.sync(None, true, period, false);
        assert!(!out.schedule && out.cancel.is_none());
        let out = b.sync(Some(a.clone()), true, period, false);
        assert!(out.schedule);
        assert!(!b.scheduled(Some(timer(0))));
        // Đã có hẹn: không hẹn thêm.
        assert!(!b.sync(Some(a.clone()), true, period, false).schedule);
        // Sửa chữ: huỷ hẹn cũ trước, rồi hẹn mới.
        let out = b.sync(Some(a.clone()), true, period, true);
        assert!(out.cancel.is_some() && out.schedule);
        b.scheduled(Some(timer(1)));
        // Cửa sổ mất focus: huỷ, không hẹn.
        let out = b.sync(Some(a.clone()), false, period, false);
        assert!(out.cancel.is_some() && !out.schedule);
        // Chu kỳ 0: không bao giờ hẹn.
        assert!(
            !b.sync(Some(a.clone()), true, Duration::ZERO, false)
                .schedule
        );
        // Bắn: đổi pha; host từ chối hẹn kế: đứng yên ở pha hiện.
        b.sync(Some(a.clone()), true, period, false);
        b.scheduled(Some(timer(2)));
        b.fired();
        assert!(!b.visible());
        assert!(b.sync(Some(a.clone()), true, period, false).schedule);
        assert!(b.scheduled(None), "từ chối: vẽ lại ở pha hiện");
        assert!(b.visible());
        // Mất focus: báo ô vừa mất focus.
        let out = b.sync(None, true, period, false);
        assert_eq!(out.blurred, Some(a));
    }

    /// `(p, s)` của [`map_painted_byte`], tính lại độc lập theo ký tự.
    fn common(painted: &str, current: &str) -> (usize, usize) {
        let (a, b): (Vec<char>, Vec<char>) = (painted.chars().collect(), current.chars().collect());
        let mut p = 0;
        while p < a.len() && p < b.len() && a[p] == b[p] {
            p += 1;
        }
        let mut s = 0;
        while s < a.len() - p && s < b.len() - p && a[a.len() - 1 - s] == b[b.len() - 1 - s] {
            s += 1;
        }
        let bytes = |cs: &[char]| cs.iter().map(|c| c.len_utf8()).sum::<usize>();
        (bytes(&a[..p]), bytes(&a[a.len() - s..]))
    }

    #[test]
    fn map_painted_byte_examples() {
        // Lỗi r3: đã vẽ "ab", hiện tại "abx": bên phải chữ đang thấy là 2, không phải 3.
        assert_eq!(map_painted_byte("ab", "abx", 2), 2);
        assert_eq!(map_painted_byte("ab", "abx", 99), 2);
        // Chèn đầu: bám hậu tố chung.
        assert_eq!(map_painted_byte("ab", "xab", 1), 2);
        assert_eq!(map_painted_byte("ab", "xab", 2), 3);
        // Thay toàn bộ: không có gì để bám, về 0.
        assert_eq!(map_painted_byte("abcd", "ABCDX", 4), 0);
        // Preedit đã vẽ ("xy" chèn ở 2): trên preedit về chỗ chèn, sau preedit bám phần sau.
        assert_eq!(map_painted_byte("abxycd", "abcd", 3), 2);
        assert_eq!(map_painted_byte("abxycd", "abcd", 5), 3);
        // Tiền tố chung kết thúc giữa một grapheme của chuỗi hiện tại ("e" rồi dấu tổ hợp): lùi về đầu grapheme.
        assert_eq!(map_painted_byte("e", "e\u{0301}", 1), 0);
        assert_eq!(map_painted_byte("ae", "ae\u{0301}b", 2), 1);
        // Byte giữa một ký tự của chữ đã vẽ (bản đo của host trả bậy): lùi về ranh giới ký tự.
        assert_eq!(map_painted_byte("ệa", "ệa", 1), 0);
        // Chưa vẽ gì (chữ gợi ý): mọi vị trí về đầu chuỗi hiện tại.
        assert_eq!(map_painted_byte("", "abc", 0), 0);
    }

    /// Mọi cặp chuỗi ngắn trên một bảng có dấu tổ hợp, ZWJ, chữ nhiều byte, mọi byte: kết quả là ranh giới grapheme của
    /// chuỗi hiện tại, không nằm trong (hay ngay sau) phần chưa vẽ trừ khi bám hậu tố chung, không giảm theo byte, và
    /// là phép đồng nhất khi hai chuỗi bằng nhau.
    #[test]
    fn map_painted_byte_lands_on_a_current_boundary_outside_unpainted_text() {
        const PIECES: [&str; 6] = ["a", "e", "\u{0301}", "ệ", "\u{200D}", "\u{1F468}"];
        let mut words = vec![String::new()];
        for _ in 0..3 {
            let mut next = Vec::new();
            for w in &words {
                for p in PIECES {
                    next.push(format!("{w}{p}"));
                }
            }
            words.extend(next.clone());
            words.dedup();
            if words.len() > 300 {
                break;
            }
        }
        words.sort();
        words.dedup();
        for painted in &words {
            for current in &words {
                let (p, s) = common(painted, current);
                let mut last = 0;
                for byte in 0..=painted.len() + 1 {
                    let r = map_painted_byte(painted, current, byte);
                    assert_eq!(
                        text_index::is_grapheme_boundary(current, r),
                        Ok(true),
                        "{painted:?} → {current:?} @ {byte}: {r}"
                    );
                    assert!(
                        r <= p || (s > 0 && r >= current.len() - s),
                        "{painted:?} → {current:?} @ {byte}: {r} (p {p}, s {s})"
                    );
                    assert!(r >= last, "không giảm: {painted:?} → {current:?} @ {byte}");
                    last = r;
                    if painted == current
                        && byte <= painted.len()
                        && text_index::is_grapheme_boundary(painted, byte) == Ok(true)
                    {
                        assert_eq!(r, byte, "đồng nhất: {painted:?} @ {byte}");
                    }
                }
            }
        }
    }

    /// Tách cục bộ cho đúng kết quả của phép tách cả chuỗi tại mọi byte: dấu tổ hợp (cả chuỗi dài), cờ (cặp ký hiệu
    /// vùng: chẵn lẻ), emoji ZWJ, CRLF, Hangul.
    #[test]
    fn grapheme_around_matches_the_whole_string_segmentation() {
        let long_marks = format!("a{}b", "\u{0301}".repeat(50));
        let texts = [
            "",
            "a",
            "e\u{0302}\u{0301}x",
            "\u{1F1FB}\u{1F1F3}\u{1F1EF}\u{1F1F5}\u{1F1FA}",
            "x\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}y",
            "a\r\nb",
            "\u{1100}\u{1161}\u{11A8}가",
            long_marks.as_str(),
        ];
        for text in texts {
            let bounds: Vec<usize> = (0..=text_index::grapheme_count(text))
                .map(|k| text_index::grapheme_to_byte(text, k).expect("trong chuỗi"))
                .collect();
            for at in 0..=text.len() + 1 {
                let mut c = at.min(text.len());
                while !text.is_char_boundary(c) {
                    c -= 1;
                }
                let expected = if bounds.contains(&c) {
                    (c, c)
                } else {
                    let after = bounds
                        .iter()
                        .position(|&b| b > c)
                        .expect("có ranh giới sau");
                    (bounds[after - 1], bounds[after])
                };
                assert_eq!(grapheme_around(text, at), expected, "{text:?} @ {at}");
            }
        }
    }

    /// Hit-test mặc định (tìm nhị phân, tách grapheme cục bộ) cho đúng kết quả của phép quét tuyến tính mọi ranh giới.
    #[test]
    fn default_hit_test_matches_a_linear_scan() {
        let mut m = MeasureCaret(crate::layouts::FixedAdvanceMeasure::new(0.5));
        let style = TextStyle::new(14.0);
        for text in [
            "",
            "a",
            "e\u{0301}bc",
            "Tiê\u{0301}ng Viê\u{0323}t",
            "\u{1F468}\u{200D}\u{1F469}x",
        ] {
            let bounds: Vec<usize> = (0..=text_index::grapheme_count(text))
                .map(|k| text_index::grapheme_to_byte(text, k).expect("trong chuỗi"))
                .collect();
            for i in -4..(text.chars().count() as i32 * 4 + 8) {
                let x = i as f32 * 1.75;
                let mut best = 0;
                for &b in &bounds {
                    let bx = m.caret_x(text, &style, b);
                    if (x - bx).abs() < (x - m.caret_x(text, &style, best)).abs() {
                        best = b;
                    }
                }
                assert_eq!(m.hit_test(text, &style, x), best, "{text:?} @ {x}");
            }
        }
    }

    /// Bản đo bỏ khoảng trắng cuối chuỗi.
    struct Trimming<M>(M);

    impl<M: TextMeasure> TextMeasure for Trimming<M> {
        fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
            self.0.measure(text.trim_end(), style)
        }
    }

    #[test]
    fn measure_caret_counts_trailing_spaces_and_hit_tests_to_the_nearest_boundary() {
        let mut m = MeasureCaret(crate::layouts::FixedAdvanceMeasure::new(0.5));
        let style = TextStyle::new(14.0);
        assert_eq!(m.caret_x("ab ", &style, 3), 21.0);
        assert_eq!(m.caret_x("ab ", &style, 0), 0.0);
        // Bản đo bỏ khoảng trắng cuối dòng (như bố cục chữ thật): dấu cách cuối vẫn đẩy con trỏ đi.
        let mut trimming = MeasureCaret(Trimming(crate::layouts::FixedAdvanceMeasure::new(0.5)));
        assert_eq!(trimming.caret_x("ab ", &style, 2), 14.0);
        assert_eq!(trimming.caret_x("ab ", &style, 3), 21.0);
        assert_eq!(trimming.caret_x("a  ", &style, 3), 21.0);
        // Byte giữa một ký tự nhiều byte: lùi về ranh giới ký tự.
        assert_eq!(m.caret_x("ệa", &style, 1), 0.0);
        let text = "e\u{0301}bc";
        assert_eq!(m.hit_test(text, &style, -5.0), 0);
        assert_eq!(m.hit_test(text, &style, f32::NAN), 0);
        // "e" + dấu là một grapheme (2 char = 14 dp): 6 dp gần 0, 8 dp gần 14 (byte 3).
        assert_eq!(m.hit_test(text, &style, 6.0), 0);
        assert_eq!(m.hit_test(text, &style, 8.0), 3);
        assert_eq!(m.hit_test(text, &style, 999.0), text.len());
        assert_eq!(
            m.selection_rects(text, &style, 3..5),
            vec![Rect::new(Point::new(14.0, 0.0), Size::new(14.0, 17.5))]
        );
    }
}
