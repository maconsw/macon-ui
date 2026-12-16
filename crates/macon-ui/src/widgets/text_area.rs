//! `TextArea`: ô soạn văn bản **nhiều dòng**, có điều khiển (controlled), dựng trên lõi soạn thảo [`TextEditState`] ở chế
//! độ nhiều dòng ([`TextEditState::multiline`]) và trên cùng nền với [`TextInput`](crate::widgets::text_input::TextInput).
//!
//! # Mô hình có điều khiển
//!
//! App giữ chuỗi; widget giữ con trỏ, vùng chọn, preedit (`WidgetState::edit`), độ lệch cuộn dọc/ngang
//! (`WidgetState::text_scroll_y`, `text_scroll_x`) và trạng thái con trỏ của ô (`WidgetState::area_caret`: cột mong muốn
//! của ↑/↓, phía của chỗ ngắt dòng mềm, lần đưa con trỏ vào tầm nhìn), theo `WidgetId`. Như `TextInput`: `value` được
//! đồng bộ vào state mỗi lần `view` dựng lại (trùng thì không đổi gì), và `on_change(chuỗi mới)` phát **khi và chỉ khi**
//! thao tác của người dùng đổi chuỗi **đã chốt** (gõ, Enter, IME chốt, xoá); preedit, di chuyển, chọn, cuộn hay app tự đổi
//! `value` không phát gì.
//!
//! Chữ theo quy tắc nhiều dòng của lõi: `\r\n` và `\r` thành `\n`, các ngắt bắt buộc khác thành `\n`, ký tự điều khiển
//! khác (gồm tab) bị loại; chuỗi không vượt [`TextArea::max_bytes`] (mặc định [`DEFAULT_MAX_BYTES`] = 1 MiB), cắt ở ranh
//! giới grapheme.
//!
//! # Phím
//!
//! Enter (không Ctrl/Alt/Logo) chèn `\n`. Shift+Enter hoặc Ctrl+Enter phát `on_submit` khi có (không lặp); không có
//! `on_submit` thì Shift+Enter chèn `\n` và Ctrl+Enter không làm gì. ↑/↓ đi theo **dòng hiển thị** và giữ **cột mong
//! muốn** (lần ↑/↓ đầu lấy hoành độ hiện tại; qua dòng ngắn rồi dòng dài vẫn về cột cũ; mọi lệnh khác xoá nó); ↑ trên
//! dòng đầu về đầu chuỗi, ↓ trên dòng cuối về cuối chuỗi. Home/End: đầu/cuối dòng hiển thị; Ctrl+Home/End: đầu/cuối chuỗi;
//! PageUp/PageDown: dời số dòng của vùng nhìn. Shift giữ điểm neo (chọn xuyên dòng). Phím khác theo
//! [`command_for_key`]. Esc và Tab không bị giữ. Cắt/chép/dán, hoàn tác, nhấp đúp/ba chưa có.
//!
//! # Khung đã vẽ: nguồn duy nhất
//!
//! Mỗi lần vẽ, `UiApp` dựng **khung đã vẽ** (`AreaFrame`, bất biến) của mỗi ô, chỉ **chốt** nó khi lần vẽ thành công. Vẽ,
//! hit-test và kéo chọn của chuột, ↑/↓, Home/End, PageUp/PageDown, vùng IME đều đọc khung đã chốt; không chỗ nào suy
//! hình học từ chuỗi của state. Sự kiện tới trước khung kế: mỗi lần sửa chuỗi đã chốt được ghi thành `Splice` (của
//! `TextInput`); vị trí từ khung đưa xuôi qua các lần sửa, vị trí con trỏ hiện tại đưa ngược về khung, nên ↑/↓ đi từ chỗ
//! người dùng đang thấy. Quá nhiều lần sửa hay lần sửa không khớp: lệnh cần bố cục bị bỏ tới khung kế (không đoán).
//!
//! # Đoạn và dòng mềm
//!
//! Chữ hiển thị (chuỗi đã chốt có preedit thay vùng chọn) chia thành **đoạn** theo `\n`. Mỗi đoạn có một bảng vị trí con
//! trỏ (`CaretStops`, một lời gọi [`CaretMetrics::caret_positions`] cho cả đoạn, như `TextInput`) và danh sách đầu dòng
//! mềm do hàm thuần `wrap_lines` tính trên bảng đó (quy tắc ở [`Wrap`]). Khung mới dùng lại bố cục của các đoạn khớp
//! (tiền tố và hậu tố các đoạn có cùng chữ, kiểu chữ, thế hệ chữ, chế độ và bề rộng ngắt) với khung đã chốt trước; chỉ đoạn
//! bị sửa được đo và ngắt lại. Chỉ đoạn giao vùng nhìn ± 3 dòng đệm và đoạn của con trỏ ± 1 được đo; đoạn chưa đo tính
//! là **một** dòng (nhất quán trong một khung; một đoạn dài có thể cao thêm khi được đo lần đầu lúc cuộn tới). Chỉ dòng
//! trong vùng nhìn ± đệm được vẽ (mỗi dòng một `TextPrimitive` một dòng: đúng chữ đã đo).
//!
//! Một ranh giới tại chỗ ngắt mềm vừa là cuối dòng trên vừa là đầu dòng dưới: con trỏ mặc định vẽ ở đầu dòng dưới; End,
//! ↑/↓ và nhấn chuột rơi vào cuối dòng trên đặt cờ "upstream" (lưu kèm byte con trỏ) để vẽ ở cuối dòng trên.
//!
//! # IME
//!
//! Preedit không chứa ngắt đoạn (quy tắc một dòng của lõi), nên chữ hiển thị có đúng một đoạn chứa nó; preedit dài được
//! ngắt mềm như chữ thường, gạch chân mỗi dòng một hộp (dãy grapheme nhỏ nhất phủ preedit, như `TextInput`). Nhấn chuột:
//! chọn dòng theo `y` trong các dòng đã vẽ, rồi điểm gần nhất theo `x` trong **một tập đích**: đoạn không có preedit thì
//! mọi ranh giới của dòng; đoạn có preedit thì tập dựng theo định nghĩa của `TextInput` (ranh giới đã chốt trước đầu gạch
//! chân, hai đầu vùng bị thay, ranh giới đã chốt sau cuối gạch chân), mỗi đích kèm dòng. Vùng IME là hộp con trỏ của dòng
//! hiện hành cắt vào vùng thấy được và cửa sổ. Đường IME **đã kiểm bằng giả lập sự kiện; chưa kiểm bằng IME thật**.
//!
//! # Cuộn và kích thước
//!
//! Ô cuộn dọc (và ngang khi [`Wrap::None`]) bên trong: khi con trỏ đổi (so với lần đã đưa vào tầm nhìn), khung dời tối
//! thiểu để thấy con trỏ; không thì giữ độ lệch đã lưu, nên con lăn cuộn được xa con trỏ. Con lăn **dọc** trên ô cuộn ô
//! khi còn cuộn được theo chiều dọc, chạm đầu/cuối thì đi tiếp ra `ScrollView` tổ tiên. Con lăn **ngang** không được ô
//! nhận (đi tiếp lên tổ tiên), kể cả khi chữ [`Wrap::None`] còn tràn ngang: chữ chỉ cuộn ngang theo con trỏ. Cao = số
//! **đoạn** của `value` kẹp vào `[min_rows, max_rows]` dòng (dòng mềm không làm ô cao thêm: layout không đo chữ).

use std::borrow::Cow;
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use crate::callback::Callback;
use crate::components::{BorderRole, Element, ElementKind, KeyCapture, SurfaceRole};
use crate::engine::display_list::{RectPrimitive, TextPrimitive};
use crate::engine::geometry::{Point, Rect, Size};
use crate::engine::input::{Key, NamedKey};
use crate::engine::text::TextStyle;
use crate::id::WidgetId;
use crate::layouts::{LayoutNode, Length, intersect, snap_to_pixel};
use crate::painter::{NodeCtx, Painter, corner_radius, has_area, scale_alpha};
use crate::runtime::UiRuntime;
use crate::text_edit::{
    EditCommand, TextEditState, command_for_key, multiline_text, normalized_multiline,
};
use crate::widgets::text_input::{
    CaretMetrics, CaretStops, FrameInput, Response, Splice, TextEvent, caret_width, edit_splice,
    grapheme_boundaries, ime_area_of, ime_bounds, line_height, map_through, nearest, nearest_by,
    push_splice, unmap_through,
};

// ---------------------------------------------------------------------------------------------
// Mô tả
// ---------------------------------------------------------------------------------------------

/// Experimental: Trần mặc định của chuỗi trong [`TextArea`]: 1 MiB (1.048.576 byte UTF-8).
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

/// Experimental: Mô tả một ô soạn văn bản nhiều dòng (xem tài liệu module). Dựng bằng [`TextArea::new`] rồi đặt vào cây
/// bằng [`Element::text_area`]. Kiểu chữ theo [`Element::text_role`] như mọi widget có chữ.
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

    /// Experimental: Trần số **byte** UTF-8 của chuỗi (mặc định [`DEFAULT_MAX_BYTES`]). Gõ hay chèn vượt quá bị cắt ở
    /// ranh giới grapheme; `value` dài hơn của app bị cắt khi hiển thị (và lần sửa kế tiếp phát `on_change` với chuỗi đã
    /// cắt).
    #[must_use]
    pub fn max_bytes(mut self, bytes: usize) -> Self {
        self.max_bytes = bytes;
        self
    }

    /// Experimental: Chuỗi do app đưa vào.
    pub fn value(&self) -> &str {
        &self.value
    }

    /// Chữ chính thật sự hiển thị: `value` qua quy tắc nhiều dòng và cắt theo trần byte (`text_edit::normalized_multiline`,
    /// cùng quy tắc với state), nguồn duy nhất của chữ khi không có state soạn thảo.
    pub(crate) fn display_value(&self) -> Cow<'_, str> {
        normalized_multiline(&self.value, Some(self.max_bytes))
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

impl<Msg> Element<Msg> {
    /// Experimental: Ô soạn văn bản nhiều dòng (xem [`crate::widgets::text_area`]). Rộng `Fill` mặc định, cao theo
    /// [`TextArea::rows`]; focus được, hình con trỏ chuột `Text`. Trạng thái soạn thảo bám theo [`WidgetId`]: ô nên có
    /// `with_key`.
    pub fn text_area(t: TextArea<Msg>) -> Self {
        Self::new(ElementKind::TextArea(t)).width(Length::Fill(1.0))
    }
}

// ---------------------------------------------------------------------------------------------
// Trạng thái con trỏ của ô
// ---------------------------------------------------------------------------------------------

/// Khoá của lần đưa con trỏ vào tầm nhìn: con trỏ, điểm neo, độ dài chuỗi đã chốt, vị trí con trỏ trong preedit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RevealKey {
    caret: usize,
    anchor: usize,
    len: usize,
    preedit: Option<usize>,
}

impl RevealKey {
    fn of(edit: &TextEditState) -> Self {
        let sel = edit.selection();
        let caret = edit.caret();
        let anchor = if caret == sel.start {
            sel.end
        } else {
            sel.start
        };
        Self {
            caret,
            anchor,
            len: edit.text().len(),
            preedit: edit
                .preedit()
                .map(|p| p.cursor.map_or(p.text.len(), |(_, end)| end)),
        }
    }
}

/// Experimental: Trạng thái con trỏ riêng của [`TextArea`] giữa các sự kiện (`WidgetState::area_caret`): cột mong muốn
/// của ↑/↓, phía của chỗ ngắt dòng mềm, lần đưa con trỏ vào tầm nhìn đã chốt. Mờ: chỉ widget đọc và ghi. Cột mong muốn và
/// phía gắn với byte con trỏ mà chúng được ghi cho: con trỏ đổi qua đường khác (giá trị app đổi, `UiRuntime::state_mut`)
/// thì chúng tự hết hiệu lực; giá trị không hữu hạn bị bỏ qua.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AreaCaret {
    at: usize,
    goal_x: Option<f32>,
    upstream: bool,
    revealed: Option<RevealKey>,
}

impl AreaCaret {
    /// Cột mong muốn còn hiệu lực cho con trỏ `caret`.
    fn goal(&self, caret: usize) -> Option<f32> {
        self.goal_x.filter(|x| x.is_finite() && self.at == caret)
    }

    /// Cờ upstream còn hiệu lực cho con trỏ `caret`.
    fn upstream(&self, caret: usize) -> bool {
        self.upstream && self.at == caret
    }

    /// Bản ghi lần đưa con trỏ vào tầm nhìn `key` (khung chốt ghi).
    pub(crate) fn with_revealed(mut self, key: RevealKey) -> Self {
        self.revealed = Some(key);
        self
    }

    /// Cột mong muốn `x`, kể cả giá trị không hữu hạn (test quy tắc `NaN`).
    #[cfg(test)]
    pub(crate) fn with_goal_for_test(mut self, x: f32) -> Self {
        self.goal_x = Some(x);
        self
    }

    /// Một giá trị khác mặc định (test phân loại).
    #[cfg(test)]
    pub(crate) fn with_revealed_for_test(self) -> Self {
        self.with_revealed(RevealKey {
            caret: 0,
            anchor: 0,
            len: 0,
            preedit: None,
        })
    }
}

// ---------------------------------------------------------------------------------------------
// Ngắt dòng mềm
// ---------------------------------------------------------------------------------------------

/// Grapheme là cơ hội ngắt dòng của [`Wrap::Word`] (ngắt **sau** nó): toàn khoảng trắng mà không có khoảng trắng không ngắt
/// (U+00A0, U+2007, U+202F, U+FEFF), hoặc chứa U+200B.
fn breaks_after(grapheme: &str) -> bool {
    grapheme.contains('\u{200b}')
        || (!grapheme.is_empty()
            && grapheme.chars().all(|c| {
                c.is_whitespace() && !matches!(c, '\u{a0}' | '\u{2007}' | '\u{202f}' | '\u{feff}')
            }))
}

/// Đầu các dòng mềm (byte cục bộ, phần tử đầu 0, tăng ngặt, mọi phần tử là ranh giới grapheme của bảng) của đoạn `text`
/// có bảng `stops`, theo `wrap` và bề rộng `width` (quy tắc ở [`Wrap`]). O(số grapheme).
pub(crate) fn wrap_lines(
    text: &str,
    stops: &CaretStops,
    wrap: Wrap,
    width: Option<f32>,
) -> Vec<usize> {
    let mut starts = vec![0];
    let Some(w) = width.filter(|w| w.is_finite() && *w > 0.0) else {
        return starts;
    };
    let (bytes, xs) = (stops.bytes(), stops.xs());
    let last = bytes.len() - 1;
    let mut s = 0;
    while s < last {
        let base = xs[s];
        if xs[last] - base <= w {
            break;
        }
        let brk = match wrap {
            Wrap::None => break,
            Wrap::Anywhere => anywhere_break(xs, s, base, w),
            Wrap::Word => {
                // Duyệt từ đầu dòng: `opportunity` là cơ hội ngắt cuối cùng đã gặp; grapheme không trắng đầu tiên làm phần
                // chữ (không tính khoảng trắng treo) tràn thì ngắt ở đó (không có thì cắt ở grapheme).
                let mut opportunity = None;
                let mut chosen = None;
                for j in s + 1..=last {
                    let g = &text[bytes[j - 1]..bytes[j]];
                    if breaks_after(g) {
                        opportunity = Some(j);
                    } else if xs[j] - base > w {
                        chosen = Some(match opportunity {
                            Some(o) if o > s => o,
                            _ => anywhere_break(xs, s, base, w),
                        });
                        break;
                    }
                }
                match chosen {
                    Some(b) => b,
                    // Phần còn lại chỉ thêm khoảng trắng treo: không ngắt nữa.
                    None => break,
                }
            }
        };
        // Ngắt ngay sau grapheme cuối (một grapheme quá rộng ở cuối đoạn): không có dòng rỗng sau nó.
        if brk >= last {
            break;
        }
        starts.push(bytes[brk]);
        s = brk;
    }
    starts
}

/// Ranh giới xa nhất `j > s` mà `xs[j] - base ≤ w`, ít nhất `s + 1`.
fn anywhere_break(xs: &[f32], s: usize, base: f32, w: f32) -> usize {
    let fit = xs[s + 1..].partition_point(|&x| x - base <= w);
    s + fit.max(1)
}

/// Bố cục của một đoạn: bảng vị trí con trỏ (cục bộ) và đầu các dòng mềm.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ParaLayout {
    stops: CaretStops,
    starts: Vec<usize>,
}

#[cfg(test)]
thread_local! {
    /// Số đoạn được đo (một lời gọi `caret_positions`) và số đoạn được ngắt dòng của luồng test này.
    static PARA_MEASURES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static PARA_WRAPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl ParaLayout {
    fn new(stops: CaretStops, text: &str, wrap: Wrap, width: Option<f32>) -> Self {
        #[cfg(test)]
        PARA_WRAPS.with(|n| n.set(n.get() + 1));
        let starts = wrap_lines(text, &stops, wrap, width);
        Self { stops, starts }
    }

    fn measure(metrics: &mut dyn CaretMetrics, text: &str, key: &LayoutKey) -> Self {
        #[cfg(test)]
        PARA_MEASURES.with(|n| n.set(n.get() + 1));
        let stops = CaretStops::measure(metrics, text, &key.style);
        Self::new(stops, text, key.wrap, key.width())
    }

    fn lines(&self) -> usize {
        self.starts.len()
    }

    /// Byte cục bộ của dòng `k` (đầu..cuối; cuối của dòng sau cùng là độ dài đoạn).
    fn line_range(&self, k: usize) -> Range<usize> {
        let end = self
            .starts
            .get(k + 1)
            .copied()
            .unwrap_or_else(|| *self.stops.bytes().last().unwrap_or(&0));
        self.starts[k]..end
    }

    /// Dòng chứa byte cục bộ `local`; tại chỗ ngắt mềm: dòng dưới, hay dòng trên nếu `upstream`.
    fn line_of(&self, local: usize, upstream: bool) -> usize {
        let k = self
            .starts
            .partition_point(|&s| s <= local)
            .saturating_sub(1);
        if upstream && k > 0 && self.starts[k] == local {
            k - 1
        } else {
            k
        }
    }

    /// Hoành độ của byte cục bộ `local` trên dòng `k` (tính từ đầu dòng).
    fn x_on(&self, k: usize, local: usize) -> f32 {
        self.stops.x_at(local) - self.stops.x_at(self.starts[k])
    }

    /// Ranh giới lớn nhất `≤ local` và nhỏ nhất `≥ local`.
    fn floor(&self, local: usize) -> usize {
        let b = self.stops.bytes();
        b[b.partition_point(|&x| x <= local).saturating_sub(1)]
    }

    fn ceil(&self, local: usize) -> usize {
        let b = self.stops.bytes();
        b[b.partition_point(|&x| x < local).min(b.len() - 1)]
    }

    /// Vị trí (dòng, hoành độ, upstream) của ranh giới `local`: hai vị trí khi nó là đầu một dòng mềm không phải dòng đầu
    /// (cuối dòng trên, upstream; đầu dòng dưới), một vị trí khi không.
    fn positions(&self, local: usize) -> impl Iterator<Item = (usize, f32, bool)> + '_ {
        let k = self.line_of(local, false);
        let soft = k > 0 && self.starts[k] == local;
        let upper = soft.then(|| (k - 1, self.x_on(k - 1, local), true));
        upper
            .into_iter()
            .chain(std::iter::once((k, self.x_on(k, local), false)))
    }
}

/// Đầu vào của bố cục đoạn: dùng lại bố cục của khung trước khi bằng nhau (bề rộng so từng bit).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct LayoutKey {
    style: TextStyle,
    generation: u64,
    wrap: Wrap,
    width: Option<u32>,
}

impl LayoutKey {
    fn width(&self) -> Option<f32> {
        self.width.map(f32::from_bits)
    }

    /// Cùng bảng vị trí con trỏ (chữ đo như nhau): cùng kiểu chữ và thế hệ chữ.
    fn same_metrics(&self, other: &Self) -> bool {
        self.style == other.style && self.generation == other.generation
    }
}

/// Một đoạn của chữ hiển thị: vị trí byte, độ dài (không gồm `\n`), bố cục khi đã đo.
#[derive(Debug, Clone, PartialEq)]
struct Para {
    start: usize,
    len: usize,
    layout: Option<Arc<ParaLayout>>,
}

impl Para {
    /// Số dòng: của bố cục, đoạn chưa đo là 1.
    fn lines(&self) -> usize {
        self.layout.as_ref().map_or(1, |l| l.lines())
    }
}

/// Đoạn của `text` (đầu, độ dài) theo `\n`.
fn split_paras(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::with_capacity(16);
    let mut start = 0;
    for (i, _) in text.match_indices('\n') {
        out.push((start, i - start));
        start = i + 1;
    }
    out.push((start, text.len() - start));
    out
}

/// Đoạn của chữ hiển thị `shown` dưới khoá `key`, dùng lại bố cục của khung trước `previous` cho các đoạn khớp tiền tố và
/// hậu tố (cùng chữ; cùng kiểu chữ và thế hệ chữ): cùng chế độ và bề rộng ngắt thì dùng chung `Arc`, khác thì ngắt lại trên
/// bảng cũ (không đo). Đoạn ở giữa chưa đo.
fn reuse_paras(previous: Option<&AreaFrame>, shown: &str, key: &LayoutKey) -> Vec<Para> {
    let spans = split_paras(shown);
    let mut paras: Vec<Para> = spans
        .iter()
        .map(|&(start, len)| Para {
            start,
            len,
            layout: None,
        })
        .collect();
    let Some(prev) = previous.filter(|p| p.key.same_metrics(key)) else {
        return paras;
    };
    let old = &prev.paras;
    let text_of = |p: &Para| p.start..p.start + p.len;
    let adopt = |old_para: &Para, text: &str| -> Option<Arc<ParaLayout>> {
        let layout = old_para.layout.as_ref()?;
        if prev.key == *key {
            Some(Arc::clone(layout))
        } else {
            Some(Arc::new(ParaLayout::new(
                layout.stops.clone(),
                text,
                key.wrap,
                key.width(),
            )))
        }
    };
    let n = paras.len().min(old.len());
    let mut prefix = 0;
    while prefix < n {
        let (o, p) = (&old[prefix], &paras[prefix]);
        let text = &shown[text_of(p)];
        if prev.shown[text_of(o)] != *text {
            break;
        }
        paras[prefix].layout = adopt(o, text);
        prefix += 1;
    }
    let mut suffix = 0;
    while suffix < n - prefix {
        let (oi, pi) = (old.len() - 1 - suffix, paras.len() - 1 - suffix);
        let text = &shown[text_of(&paras[pi])];
        if prev.shown[text_of(&old[oi])] != *text {
            break;
        }
        paras[pi].layout = adopt(&old[oi], text);
        suffix += 1;
    }
    paras
}

// ---------------------------------------------------------------------------------------------
// Khung đã vẽ
// ---------------------------------------------------------------------------------------------

/// Cấu trúc của chữ hiển thị khi có preedit (như của `TextInput`): `shown` là vùng preedit trong chữ hiển thị, `replaced`
/// là vùng của chuỗi đã chốt (lúc vẽ) mà preedit che.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PreeditSpan {
    shown: Range<usize>,
    replaced: Range<usize>,
}

/// Một đích hit-test của đoạn có preedit: dòng (trong đoạn), hoành độ (từ đầu dòng), byte của chuỗi đã chốt lúc vẽ, cờ
/// upstream.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Target {
    line: usize,
    x: f32,
    byte: usize,
    upstream: bool,
}

/// Tập đích của đoạn có preedit (theo thứ tự dòng rồi hoành độ; byte không giảm) và khoá dùng lại giữa các khung.
#[derive(Debug, Clone, PartialEq)]
struct PreeditTargets {
    targets: Vec<Target>,
    /// Chỉ số của hai đầu vùng bị thay trong `targets`.
    ends: (usize, usize),
    /// Hộp gạch chân (byte cục bộ của đoạn): dãy grapheme nhỏ nhất phủ preedit.
    underline: Range<usize>,
    key: (usize, PreeditSpan, String),
}

/// Tập đích của đoạn có preedit (định nghĩa của `TextInput::hit_targets`, mỗi đích kèm dòng): ranh giới đã chốt **trước**
/// đầu gạch chân (theo dòng rồi hoành độ), hai đầu vùng bị thay tại hai đầu gạch chân, ranh giới đã chốt **sau** cuối gạch
/// chân. `para_text` là chữ hiển thị của đoạn (đầu tại `para_start`), `replaced_text` là phần chuỗi đã chốt bị preedit che
/// (có thể chứa `\n`: vùng chọn trải nhiều đoạn).
fn preedit_targets(
    layout: &ParaLayout,
    para_start: usize,
    para_text: &str,
    span: &PreeditSpan,
    replaced_text: &str,
) -> PreeditTargets {
    let ls = span.shown.start - para_start;
    let le = span.shown.end - para_start;
    let a = layout.floor(ls);
    let b = if le > ls {
        layout.ceil(le)
    } else {
        layout.floor(le)
    };
    let k0 = layout.line_of(a, false);
    let x0 = layout.x_on(k0, a);
    let k1 = layout.line_of(b, true);
    let x1 = layout.x_on(k1, b);
    let up1 = k1 != layout.line_of(b, false);
    let before = |k: usize, x: f32| k < k0 || (k == k0 && x < x0);
    let after = |k: usize, x: f32| k > k1 || (k == k1 && x > x1);
    let mut targets = Vec::new();
    for c in grapheme_boundaries(&para_text[..ls]) {
        for (k, x, upstream) in layout.positions(c) {
            if before(k, x) {
                targets.push(Target {
                    line: k,
                    x,
                    byte: para_start + c,
                    upstream,
                });
            }
        }
    }
    let first = targets.len();
    targets.push(Target {
        line: k0,
        x: x0,
        byte: span.replaced.start,
        upstream: false,
    });
    targets.push(Target {
        line: k1,
        x: x1,
        byte: span.replaced.end,
        upstream: up1,
    });
    // Đoạn đã chốt chứa cuối vùng bị thay: phần sau `\n` cuối của vùng bị thay (hay đầu đoạn + vùng bị thay), rồi phần
    // sau preedit của đoạn; ranh giới tính trên chính đoạn đã chốt đó.
    let head: Cow<'_, str> = match replaced_text.rfind('\n') {
        Some(i) => Cow::Borrowed(&replaced_text[i + 1..]),
        None => Cow::Owned(format!("{}{}", &para_text[..ls], replaced_text)),
    };
    let tail = &para_text[le..];
    let committed = format!("{head}{tail}");
    for c in grapheme_boundaries(&committed) {
        if c < head.len() {
            continue;
        }
        let d = layout.floor(le + (c - head.len()));
        for (k, x, upstream) in layout.positions(d) {
            if after(k, x) {
                targets.push(Target {
                    line: k,
                    x,
                    byte: span.replaced.end + (c - head.len()),
                    upstream,
                });
            }
        }
    }
    PreeditTargets {
        targets,
        ends: (first, first + 1),
        underline: a..b,
        key: (para_start, span.clone(), replaced_text.to_owned()),
    }
}

/// Số dòng đệm được đo và vẽ ở mỗi phía của vùng nhìn.
const PAD_LINES: usize = 3;

/// Trần số vòng đo của một khung: lưới an toàn (mỗi vòng chưa dừng đo ít nhất một đoạn mới, mỗi đoạn đo tối đa một lần
/// mỗi khung, nên vòng lặp luôn dừng; trần chỉ chặn chi phí).
const MAX_ROUNDS: usize = 64;

#[cfg(test)]
thread_local! {
    /// Trần vòng đo của luồng test này (test hạ nó để chạm nhánh trần) và số khung đã dừng ở trần.
    static ROUND_CAP: std::cell::Cell<usize> = const { std::cell::Cell::new(MAX_ROUNDS) };
    static ROUND_CAP_HITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(not(test))]
const fn max_rounds() -> usize {
    MAX_ROUNDS
}

#[cfg(test)]
fn max_rounds() -> usize {
    ROUND_CAP.with(std::cell::Cell::get)
}

/// Một dòng được vẽ: dòng toàn cục, vùng byte của chữ hiển thị.
#[derive(Debug, Clone, PartialEq)]
struct PaintLine {
    line: usize,
    range: Range<usize>,
}

/// Khung đã vẽ của một ô nhiều dòng: mọi thứ vẽ, hit-test, kéo chọn, ↑/↓, Home/End, PageUp/PageDown và vùng IME cần,
/// dựng **một lần** cho một lần vẽ và **bất biến** sau đó. `UiApp` chỉ chốt nó khi lần vẽ dùng nó thành công.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AreaFrame {
    key: LayoutKey,
    /// Chữ hiển thị (chuỗi có preedit chèn vào); rỗng khi đang hiện chữ gợi ý.
    shown: Arc<str>,
    /// Chữ gợi ý được vẽ (chuỗi và preedit đều rỗng).
    placeholder: Option<String>,
    paras: Vec<Para>,
    /// `first_line[i]` = tổng số dòng của các đoạn trước `i`; phần tử cuối là tổng số dòng.
    first_line: Vec<usize>,
    preedit: Option<(PreeditSpan, usize)>,
    targets: Option<Arc<PreeditTargets>>,
    committed_len: usize,
    /// Gốc ngang của dòng (đã trừ độ lệch cuộn, làm tròn pixel) và gốc dọc chưa làm tròn của dòng 0.
    left: f32,
    top: f32,
    line_h: f32,
    scale: f32,
    scroll_x: f32,
    scroll_y: f32,
    max_scroll_y: f32,
    page_lines: usize,
    painted: Vec<PaintLine>,
    clip: Rect,
    bounds: Rect,
    selection: Vec<Rect>,
    underline: Vec<Rect>,
    caret: Option<Rect>,
    caret_visible: bool,
    /// Khoá con trỏ đã được đưa vào tầm nhìn ở khung này (ô đang focus): ghi vào runtime khi chốt.
    reveal: Option<RevealKey>,
}

/// Dữ kiện của chính ô mà [`frame_of`] cần.
pub(crate) struct AreaSpec<'a> {
    pub(crate) style: TextStyle,
    pub(crate) placeholder: &'a str,
    pub(crate) disabled: bool,
    pub(crate) wrap: Wrap,
}

impl AreaFrame {
    /// Tổng số dòng.
    fn total_lines(&self) -> usize {
        self.first_line.last().copied().unwrap_or(1)
    }

    /// Đoạn chứa dòng toàn cục `line`.
    fn para_of_line(&self, line: usize) -> usize {
        self.first_line
            .partition_point(|&f| f <= line)
            .saturating_sub(1)
            .min(self.paras.len() - 1)
    }

    /// Byte hiển thị của byte `c` của chuỗi đã chốt lúc vẽ.
    fn display_of(&self, c: usize) -> usize {
        match &self.preedit {
            None => c,
            Some((span, _)) if c <= span.replaced.start => c,
            Some((span, _)) if c >= span.replaced.end => c - span.replaced.end + span.shown.end,
            Some((span, _)) => span.shown.start,
        }
    }

    /// Byte của chuỗi đã chốt lúc vẽ của byte hiển thị `d` (trong preedit: đầu hay cuối vùng bị thay theo `end`).
    fn committed_of(&self, d: usize, end: bool) -> usize {
        match &self.preedit {
            None => d,
            Some((span, _)) if d <= span.shown.start => d.min(span.replaced.start),
            Some((span, _)) if d >= span.shown.end => d - span.shown.end + span.replaced.end,
            Some((span, _)) => {
                if end {
                    span.replaced.end
                } else {
                    span.replaced.start
                }
            }
        }
    }

    /// Dòng toàn cục và hoành độ (từ đầu dòng) của byte hiển thị `d` ([`Probe::locate`]).
    fn locate(&self, d: usize, upstream: bool) -> (usize, f32) {
        Probe {
            paras: &self.paras,
            first_line: &self.first_line,
            preedit: self.preedit.as_ref(),
        }
        .locate(d, upstream)
    }

    /// Byte hiển thị đầu và cuối của dòng `line`, và dòng có ngắt mềm ở cuối không. `None`: đoạn chưa đo.
    fn line_bounds(&self, line: usize) -> Option<(usize, usize, bool)> {
        let p = self.para_of_line(line);
        let para = &self.paras[p];
        let layout = para.layout.as_ref()?;
        let k = line - self.first_line[p];
        let r = layout.line_range(k);
        Some((
            para.start + r.start,
            para.start + r.end,
            k + 1 < layout.lines(),
        ))
    }

    /// Đích gần hoành độ `x` (từ đầu dòng) nhất trên dòng toàn cục `line`: byte của chuỗi đã chốt lúc vẽ và cờ upstream.
    /// Đoạn chưa đo: đầu đoạn.
    fn target_on_line(&self, line: usize, x: f32) -> (usize, bool) {
        let p = self.para_of_line(line);
        let para = &self.paras[p];
        let k = line - self.first_line[p];
        if let (Some((span, pp)), Some(t)) = (&self.preedit, &self.targets)
            && *pp == p
        {
            let lo = t.targets.partition_point(|e| e.line < k);
            let hi = t.targets.partition_point(|e| e.line <= k);
            if lo < hi {
                // Tìm thẳng trên lát đích của dòng (không dựng dãy hoành độ theo số đích).
                let e = t.targets[lo + nearest_by(&t.targets[lo..hi], |e| e.x, x)];
                return (e.byte, e.upstream);
            }
            let (s, e) = (t.targets[t.ends.0], t.targets[t.ends.1]);
            return if k.abs_diff(s.line) <= k.abs_diff(e.line) {
                (span.replaced.start, false)
            } else {
                (span.replaced.end, e.upstream)
            };
        }
        let Some(layout) = &para.layout else {
            return (self.committed_of(para.start, false), false);
        };
        let r = layout.line_range(k);
        let (bytes, xs) = (layout.stops.bytes(), layout.stops.xs());
        let i0 = bytes.partition_point(|&b| b < r.start);
        let i1 = bytes.partition_point(|&b| b <= r.end);
        let base = xs[i0];
        let local = bytes[i0 + nearest(&xs[i0..i1], x + base)];
        let upstream = local == r.end && k + 1 < layout.lines();
        (self.committed_of(para.start + local, false), upstream)
    }

    /// Dòng đã vẽ dưới tung độ `y` (kẹp vào các dòng đã vẽ; `y` NaN: dòng đầu đã vẽ).
    fn line_at(&self, y: f32) -> Option<usize> {
        let first = self.painted.first()?.line;
        let last = self.painted.last()?.line;
        let rel = (y - self.top) / self.line_h;
        if rel.is_nan() {
            return Some(first);
        }
        let line = rel.floor().clamp(first as f32, last as f32);
        Some(line as usize)
    }

    /// Hit-test tại `at`: byte của chuỗi đã chốt lúc vẽ và cờ upstream (xem tài liệu module).
    fn hit(&self, at: Point) -> Option<(usize, bool)> {
        let line = self.line_at(at.y)?;
        Some(self.target_on_line(line, at.x - self.left))
    }

    /// Tung độ (đã làm tròn pixel) của dòng toàn cục `line`.
    fn line_y(&self, line: usize) -> f32 {
        snap_to_pixel(self.top + line as f32 * self.line_h, self.scale)
    }

    /// Vùng IME (như `TextInput`): hộp con trỏ cắt vào vùng thấy được và cửa sổ.
    pub(crate) fn ime_area(&self) -> Option<Rect> {
        ime_area_of(self.caret?, self.clip, self.bounds)
    }

    /// Độ lệch cuộn dọc và ngang đã chọn.
    pub(crate) fn scroll(&self) -> (f32, f32) {
        (self.scroll_x, self.scroll_y)
    }

    /// Độ lệch cuộn dọc lớn nhất (nội dung - vùng nhìn, ≥ 0).
    pub(crate) fn max_scroll_y(&self) -> f32 {
        self.max_scroll_y
    }

    /// Khoá con trỏ đã đưa vào tầm nhìn (ô đang focus), để ghi vào runtime khi chốt.
    pub(crate) fn reveal(&self) -> Option<RevealKey> {
        self.reveal
    }

    /// Lần vẽ ô theo khung này khác lần vẽ theo `painted` (khung đã vẽ lần trước của cùng ô) ở một đầu vào **không** đến
    /// từ `WidgetState`, layout hay môi trường (như `TextFrame::differs_outside_state`): độ lệch cuộn ngang hay dọc mà
    /// khung này chọn (đưa con trỏ vào tầm nhìn, kẹp theo nội dung; chỉ được ghi vào state **sau** khi vẽ,
    /// `UiApp::commit_text_frames`) hoặc pha nhấp nháy của con trỏ (`caret_visible`). Chữ, preedit, con trỏ và vùng chọn đến
    /// từ `WidgetState::edit`; khoá đưa vào tầm nhìn (`reveal`) không được vẽ. `UiApp::seal_invalidation` cho ô bit `PAINT`
    /// ở **chính** khung vẽ giá trị mới. Độ lệch so theo bit, như `UiRuntime::set_text_scroll_y`.
    pub(crate) fn differs_outside_state(&self, painted: &AreaFrame) -> bool {
        self.scroll_x.to_bits() != painted.scroll_x.to_bits()
            || self.scroll_y.to_bits() != painted.scroll_y.to_bits()
            || self.caret_visible != painted.caret_visible
    }
}

/// Dựng khung đã vẽ của ô `id` (node `node`), **không** đổi runtime (độ lệch cuộn và khoá đưa vào tầm nhìn nằm trong
/// khung, `UiApp` ghi khi chốt). Bố cục của đoạn khớp được dùng lại từ `previous` (khung đã chốt của ô); đoạn cần mà chưa
/// có được đo bằng `metrics` (một lời gọi mỗi đoạn). `None` nếu vùng nội dung rỗng hay cỡ chữ không hợp lệ.
pub(crate) fn frame_of(
    id: &WidgetId,
    spec: &AreaSpec<'_>,
    node: &LayoutNode,
    runtime: &UiRuntime,
    previous: Option<&AreaFrame>,
    metrics: &mut dyn CaretMetrics,
    input: &FrameInput<'_>,
) -> Option<AreaFrame> {
    let content = node.content;
    let mut style = spec.style;
    style.max_width = None;
    let line_h = line_height(&style);
    if !has_area(content) || line_h <= 0.0 {
        return None;
    }
    let snap = |v: f32| snap_to_pixel(v, input.scale);
    let caret_w = caret_width(input.scale);
    let focused = runtime.focused() == Some(id) && !spec.disabled;
    let state = runtime.state(id);
    let edit = state.and_then(|s| s.edit.as_ref());
    let view = state.map(|s| s.area_caret).unwrap_or_default();
    let (text, preedit_range) = edit.map_or_else(|| (String::new(), None), TextEditState::display);
    let committed_len = edit.map_or(0, |e| e.text().len());
    let width = match spec.wrap {
        Wrap::None => None,
        Wrap::Word | Wrap::Anywhere => {
            Some(content.size.width - caret_w).filter(|w| w.is_finite() && *w > 0.0)
        }
    };
    let key = LayoutKey {
        style,
        generation: input.generation,
        wrap: spec.wrap,
        width: width.map(f32::to_bits),
    };
    let placeholder =
        (text.is_empty() && !spec.placeholder.is_empty()).then(|| spec.placeholder.to_owned());
    let shown: Arc<str> = text.into();
    let mut paras = reuse_paras(previous, &shown, &key);
    let preedit = match (preedit_range, edit) {
        (Some(range), Some(edit)) => {
            let span = PreeditSpan {
                shown: range,
                replaced: edit.selection(),
            };
            let p = paras
                .partition_point(|q| q.start <= span.shown.start)
                .saturating_sub(1);
            Some((span, p))
        }
        _ => None,
    };
    // Vị trí con trỏ vẽ (byte hiển thị): trong preedit theo `cursor` của IME, không thì con trỏ đã chốt.
    let caret_d = edit.map(|e| match (&preedit, e.preedit()) {
        (Some((span, _)), Some(p)) => {
            span.shown.start + p.cursor.map_or(p.text.len(), |(_, end)| end)
        }
        _ => e.caret(),
    });
    let measure = |paras: &mut Vec<Para>, i: usize, metrics: &mut dyn CaretMetrics| -> bool {
        if paras[i].layout.is_some() {
            return false;
        }
        let text = &shown[paras[i].start..paras[i].start + paras[i].len];
        paras[i].layout = Some(Arc::new(ParaLayout::measure(metrics, text, &key)));
        true
    };
    let caret_para = caret_d.map(|d| paras.partition_point(|q| q.start <= d).saturating_sub(1));
    if focused && let Some(cp) = caret_para {
        for i in cp.saturating_sub(1)..=(cp + 1).min(paras.len() - 1) {
            measure(&mut paras, i, metrics);
        }
    }
    if let Some((_, pp)) = &preedit {
        measure(&mut paras, *pp, metrics);
    }
    let view_h = content.size.height;
    let view_w = content.size.width;
    let reveal_key = edit.map(RevealKey::of);
    let reveal = focused && reveal_key.is_some() && view.revealed != reveal_key;
    let stored = |v: Option<f32>| v.filter(|v| v.is_finite()).unwrap_or(0.0).max(0.0);
    let stored_y = stored(state.map(|s| s.text_scroll_y));
    let stored_x = stored(state.map(|s| s.text_scroll_x));
    let upstream = edit.is_some_and(|e| view.upstream(e.caret())) && preedit.is_none();
    // Hình học của khung suy từ **một** bảng đoạn (một thế hệ): bảng dòng, tổng, vị trí con trỏ, độ lệch cuộn, vùng nhìn.
    let settle = |paras: &[Para]| -> Settled {
        let mut first_line = Vec::with_capacity(paras.len() + 1);
        let mut total = 0;
        for p in paras {
            first_line.push(total);
            total += p.lines();
        }
        first_line.push(total);
        let caret_pos = caret_d.filter(|_| focused).map(|d| {
            Probe {
                paras,
                first_line: &first_line,
                preedit: preedit.as_ref(),
            }
            .locate(d, upstream)
        });
        let max_scroll_y = (total as f32 * line_h - view_h).max(0.0);
        let max_x = if spec.wrap == Wrap::None {
            let content_w = paras
                .iter()
                .filter_map(|p| p.layout.as_ref().map(|l| l.stops.width()))
                .fold(0.0_f32, f32::max);
            (content_w + caret_w - view_w).max(0.0)
        } else {
            0.0
        };
        let mut sy = stored_y;
        let mut sx = stored_x;
        if reveal && let Some((line, x)) = caret_pos {
            let top = line as f32 * line_h;
            if top + line_h - sy > view_h {
                sy = top + line_h - view_h;
            }
            if top < sy {
                sy = top;
            }
            if spec.wrap == Wrap::None {
                if x - sx > view_w - caret_w {
                    sx = x - view_w + caret_w;
                }
                if x < sx {
                    sx = x;
                }
            }
        }
        let scroll_y = sy.clamp(0.0, max_scroll_y);
        let scroll_x = sx.clamp(0.0, max_x);
        let lo = ((scroll_y / line_h).floor() as usize).saturating_sub(PAD_LINES);
        let hi = (((scroll_y + view_h) / line_h).ceil() as usize + PAD_LINES).min(total);
        Settled {
            first_line,
            caret_pos,
            scroll_x,
            scroll_y,
            max_scroll_y,
            visible: lo..hi.max(lo),
        }
    };
    // Đo các đoạn giao vùng nhìn (± đệm) còn chưa đo rồi suy lại hình học, tới khi không còn đoạn nào phải đo (đo một đoạn
    // có thể đổi số dòng của nó và dời vùng nhìn) hay tới trần vòng. Mọi đường ra đều trả hình học suy **sau** lần đo cuối,
    // nên khung không thể ghép bảng dòng cũ với bảng đoạn vừa đổi.
    let mut rounds = 0;
    let settled = loop {
        let s = settle(&paras);
        let range = s.paras_in_view(paras.len());
        if rounds == max_rounds() {
            #[cfg(test)]
            if paras[range].iter().any(|p| p.layout.is_none()) {
                ROUND_CAP_HITS.with(|n| n.set(n.get() + 1));
            }
            break s;
        }
        rounds += 1;
        let mut grew = false;
        for i in range {
            grew |= measure(&mut paras, i, metrics);
        }
        if !grew {
            break s;
        }
    };
    let Settled {
        first_line,
        caret_pos,
        scroll_x: sx,
        scroll_y: sy,
        max_scroll_y,
        visible,
    } = settled;
    let targets = match &preedit {
        Some((span, p)) => {
            let para = &paras[*p];
            let layout = para.layout.as_ref().expect("đoạn có preedit đã được đo");
            let replaced_text = edit
                .and_then(|e| e.text().get(span.replaced.clone()))
                .unwrap_or_default();
            let tkey = (para.start, span.clone(), replaced_text.to_owned());
            let reused = previous.and_then(|prev| {
                let (_, pp) = prev.preedit.as_ref()?;
                let t = prev.targets.as_ref()?;
                let same_layout = prev
                    .paras
                    .get(*pp)?
                    .layout
                    .as_ref()
                    .is_some_and(|l| Arc::ptr_eq(l, layout));
                (same_layout && t.key == tkey).then(|| Arc::clone(t))
            });
            Some(reused.unwrap_or_else(|| {
                Arc::new(preedit_targets(
                    layout,
                    para.start,
                    &shown[para.start..para.start + para.len],
                    span,
                    replaced_text,
                ))
            }))
        }
        None => None,
    };
    let left = snap(content.origin.x - sx);
    let top = content.origin.y - sy;
    let mut frame = AreaFrame {
        key,
        shown: Arc::clone(&shown),
        placeholder,
        paras,
        first_line,
        preedit,
        targets,
        committed_len,
        left,
        top,
        line_h,
        scale: input.scale,
        scroll_x: sx,
        scroll_y: sy,
        max_scroll_y,
        page_lines: ((view_h / line_h).floor() as usize).max(1),
        painted: Vec::new(),
        clip: node.clip.map_or(content, |c| intersect(c, content)),
        bounds: ime_bounds(node.clip.unwrap_or(content), input.window),
        selection: Vec::new(),
        underline: Vec::new(),
        caret: None,
        caret_visible: false,
        reveal: if focused { reveal_key } else { None },
    };
    for line in visible.clone() {
        if let Some((s, e, _)) = frame.line_bounds(line) {
            frame.painted.push(PaintLine { line, range: s..e });
        }
    }
    if focused && let (Some(edit), Some((line, x))) = (edit, caret_pos) {
        frame.caret = Some(Rect::new(
            Point::new(snap(left + x), frame.line_y(line)),
            Size::new(caret_w, line_h),
        ));
        frame.caret_visible = input.caret_on;
        match (&frame.preedit, &frame.targets) {
            (Some((_, p)), Some(t)) => {
                frame.underline = underline_rects(&frame, *p, &t.underline, caret_w)
            }
            _ => {
                let sel = edit.selection();
                if !sel.is_empty() {
                    frame.selection = selection_rects(&frame, &sel);
                }
            }
        }
    }
    Some(frame)
}

/// Hình học của một khung suy **một lần** từ một bảng đoạn (một thế hệ): bảng dòng, vị trí con trỏ, độ lệch cuộn và vùng
/// nhìn (dòng toàn cục, ± đệm). Khung lấy mọi giá trị này từ cùng một `Settled`.
struct Settled {
    first_line: Vec<usize>,
    caret_pos: Option<(usize, f32)>,
    scroll_x: f32,
    scroll_y: f32,
    max_scroll_y: f32,
    visible: Range<usize>,
}

impl Settled {
    /// Chỉ số các đoạn giao vùng nhìn (rỗng khi vùng nhìn rỗng); `n` là số đoạn.
    fn paras_in_view(&self, n: usize) -> Range<usize> {
        if self.visible.is_empty() {
            return 0..0;
        }
        let lo = self
            .first_line
            .partition_point(|&f| f <= self.visible.start)
            .saturating_sub(1);
        let hi = self
            .first_line
            .partition_point(|&f| f < self.visible.end)
            .saturating_sub(1)
            .min(n - 1);
        lo..hi + 1
    }
}

/// Phần của khung đủ để tìm vị trí trong lúc dựng (trước khi khung có đủ trường).
struct Probe<'a> {
    paras: &'a [Para],
    first_line: &'a [usize],
    preedit: Option<&'a (PreeditSpan, usize)>,
}

impl Probe<'_> {
    /// Dòng toàn cục và hoành độ (từ đầu dòng) của byte hiển thị `d`, kẹp lùi về ranh giới của bảng. Điểm cuối của preedit
    /// (không rỗng) là cuối dãy grapheme phủ nó (quy tắc `CaretStops::x_in`); tại chỗ ngắt mềm: dòng dưới, hay dòng trên
    /// nếu `upstream`. Đoạn chưa đo: đầu đoạn.
    fn locate(&self, d: usize, upstream: bool) -> (usize, f32) {
        let p = self
            .paras
            .partition_point(|q| q.start <= d)
            .saturating_sub(1);
        let para = &self.paras[p];
        let Some(layout) = &para.layout else {
            return (self.first_line[p], 0.0);
        };
        let local = d.saturating_sub(para.start).min(para.len);
        let local = match self.preedit {
            Some((span, pp))
                if *pp == p && d == span.shown.end && span.shown.start < span.shown.end =>
            {
                layout.ceil(local)
            }
            _ => layout.floor(local),
        };
        let k = layout.line_of(local, upstream);
        (self.first_line[p] + k, layout.x_on(k, local))
    }
}

/// Hộp chọn của các dòng đã vẽ cho vùng chọn `sel` (byte hiển thị, không có preedit). Vùng chọn chứa `\n` cuối đoạn thì
/// hộp của dòng cuối đoạn dài thêm một phần tư chiều cao dòng (dòng trống được chọn vẫn thấy).
fn selection_rects(frame: &AreaFrame, sel: &Range<usize>) -> Vec<Rect> {
    let nub = frame.line_h / 4.0;
    let mut out = Vec::new();
    for pl in &frame.painted {
        let p = frame.para_of_line(pl.line);
        let para = &frame.paras[p];
        let Some(layout) = &para.layout else { continue };
        let k = pl.line - frame.first_line[p];
        let (s, e) = (pl.range.start, pl.range.end);
        let last_of_para = k + 1 == layout.lines();
        let has_break = p + 1 < frame.paras.len();
        let end_excl = if last_of_para && has_break { e + 1 } else { e };
        if !(sel.start < end_excl && sel.end > s) {
            continue;
        }
        let a = sel.start.max(s) - para.start;
        let b = sel.end.min(e) - para.start;
        let x0 = layout.x_on(k, a);
        let mut x1 = layout.x_on(k, b);
        if last_of_para && has_break && sel.end > e {
            x1 += nub;
        }
        if x1 > x0 {
            out.push(Rect::new(
                Point::new(frame.left + x0, frame.line_y(pl.line)),
                Size::new(x1 - x0, frame.line_h),
            ));
        }
    }
    out
}

/// Gạch chân preedit: mỗi dòng đã vẽ của đoạn `p` giao dãy grapheme `span` (byte cục bộ) một hộp.
fn underline_rects(frame: &AreaFrame, p: usize, span: &Range<usize>, thickness: f32) -> Vec<Rect> {
    let para = &frame.paras[p];
    let Some(layout) = &para.layout else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for pl in &frame.painted {
        if frame.para_of_line(pl.line) != p {
            continue;
        }
        let k = pl.line - frame.first_line[p];
        let r = layout.line_range(k);
        let (lo, hi) = (span.start.max(r.start), span.end.min(r.end));
        if lo >= hi {
            continue;
        }
        let (x0, x1) = (layout.x_on(k, lo), layout.x_on(k, hi));
        out.push(Rect::new(
            Point::new(
                frame.left + x0,
                frame.line_y(pl.line) + frame.line_h - thickness,
            ),
            Size::new((x1 - x0).max(0.0), thickness),
        ));
    }
    out
}

/// Khung đã vẽ của mọi ô nhiều dòng ở lần vẽ **thành công** cuối, cùng các lần sửa chuỗi đã chốt của mỗi ô từ sau lần vẽ
/// đó (như `TextFrames` của `TextInput`).
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct AreaFrames {
    frames: HashMap<WidgetId, AreaFrame>,
    edits: HashMap<WidgetId, Option<Vec<Splice>>>,
}

impl AreaFrames {
    pub(crate) fn get(&self, id: &WidgetId) -> Option<&AreaFrame> {
        self.frames.get(id)
    }

    pub(crate) fn insert(&mut self, id: WidgetId, frame: AreaFrame) {
        self.frames.insert(id, frame);
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (&WidgetId, &AreaFrame)> {
        self.frames.iter()
    }

    /// Ghi một lần sửa chuỗi đã chốt của ô `id` (quy tắc của `TextInput`).
    pub(crate) fn record(&mut self, id: &WidgetId, splice: Option<Splice>) {
        let entry = self
            .edits
            .entry(id.clone())
            .or_insert_with(|| Some(Vec::new()));
        push_splice(entry, splice);
    }

    /// Byte `byte` của chuỗi đã chốt lúc vẽ của ô `id` trên chuỗi hiện tại `current`.
    fn to_current(&self, id: &WidgetId, byte: usize, current: &str) -> Option<usize> {
        let frame = self.frames.get(id)?;
        map_through(self.edits.get(id), frame.committed_len, byte, current)
    }

    /// Byte `byte` của chuỗi hiện tại `current` trên chuỗi đã chốt lúc vẽ của ô `id`.
    fn to_frame(&self, id: &WidgetId, byte: usize, current: &str) -> Option<usize> {
        let frame = self.frames.get(id)?;
        unmap_through(self.edits.get(id), frame.committed_len, byte, current)
    }

    /// Hit-test của ô `id` tại `at` trên chuỗi hiện tại: byte và cờ upstream. `None`: chưa có khung đã chốt, quá nhiều lần
    /// sửa, hay độ dài không khớp (sự kiện bị bỏ, không đoán).
    pub(crate) fn hit(&self, id: &WidgetId, current: &str, at: Point) -> Option<(usize, bool)> {
        let (byte, upstream) = self.frames.get(id)?.hit(at)?;
        Some((self.to_current(id, byte, current)?, upstream))
    }
}

// ---------------------------------------------------------------------------------------------
// Sự kiện
// ---------------------------------------------------------------------------------------------

/// Cột mong muốn và cờ upstream sau một lệnh.
enum Placement {
    /// Lệnh thường: xoá cột mong muốn và cờ upstream.
    Plain,
    /// Home/End, chuột: xoá cột mong muốn, đặt cờ upstream.
    Edge { upstream: bool },
    /// ↑/↓, PageUp/PageDown: giữ cột mong muốn, đặt cờ upstream.
    Vertical { upstream: bool, goal: f32 },
}

/// Bước dọc: số dòng (âm: lên).
fn vertical(
    frames: &AreaFrames,
    id: &WidgetId,
    edit: &TextEditState,
    view: &AreaCaret,
    lines: impl FnOnce(&AreaFrame) -> isize,
) -> Option<(usize, bool, f32)> {
    let frame = frames.get(id)?;
    let caret = frames.to_frame(id, edit.caret(), edit.text())?;
    let (line, x) = frame.locate(frame.display_of(caret), view.upstream(edit.caret()));
    let goal = view.goal(edit.caret()).unwrap_or(x);
    let target = line as isize + lines(frame);
    let (byte, upstream) = if target < 0 {
        (0, false)
    } else if target as usize >= frame.total_lines() {
        (frame.committed_len, false)
    } else {
        frame.target_on_line(target as usize, goal)
    };
    Some((frames.to_current(id, byte, edit.text())?, upstream, goal))
}

/// Đầu (`home`) hay cuối dòng hiển thị của con trỏ.
fn line_edge(
    frames: &AreaFrames,
    id: &WidgetId,
    edit: &TextEditState,
    view: &AreaCaret,
    home: bool,
) -> Option<(usize, bool)> {
    let frame = frames.get(id)?;
    let caret = frames.to_frame(id, edit.caret(), edit.text())?;
    let (line, _) = frame.locate(frame.display_of(caret), view.upstream(edit.caret()));
    let (start, end, soft) = frame.line_bounds(line)?;
    let (d, upstream) = if home { (start, false) } else { (end, soft) };
    let byte = frame.committed_of(d, !home);
    Some((frames.to_current(id, byte, edit.text())?, upstream))
}

/// Áp một đầu vào lên ô nhiều dòng `id`: đổi state qua setter, trả thông điệp. Chỗ **duy nhất** gọi `on_change` của ô, và
/// chỉ khi chuỗi đã chốt đổi. Lệnh cần bố cục (chuột, ↑/↓, Home/End, PageUp/PageDown) chỉ đọc khung đã chốt
/// ([`AreaFrames`]); mỗi lần chuỗi đã chốt đổi được ghi vào `frames`. `drag`: như `TextInput` (chỉ lần nhấn trúng khung
/// bật kéo chọn).
pub(crate) fn respond<Msg: Clone>(
    spec: &TextArea<Msg>,
    id: &WidgetId,
    runtime: &mut UiRuntime,
    frames: &mut AreaFrames,
    drag: &mut Option<WidgetId>,
    event: TextEvent,
) -> Response<Msg> {
    let nothing = || Response {
        messages: Vec::new(),
        repaint: false,
        edited: false,
    };
    let Some(state) = runtime.state(id) else {
        return nothing();
    };
    let Some(mut edit) = state.edit.clone() else {
        return nothing();
    };
    let view = state.area_caret;
    let (command, placement) = match event {
        TextEvent::Key {
            key,
            modifiers,
            repeat,
        } => {
            let plain = !modifiers.ctrl && !modifiers.alt && !modifiers.logo;
            let select = modifiers.shift;
            match key {
                Key::Named(NamedKey::Enter) => {
                    if modifiers.alt || modifiers.logo {
                        return nothing();
                    }
                    if (modifiers.shift || modifiers.ctrl) && spec.on_submit.is_some() {
                        return Response {
                            messages: if repeat {
                                Vec::new()
                            } else {
                                spec.on_submit.iter().cloned().collect()
                            },
                            ..nothing()
                        };
                    }
                    if modifiers.ctrl {
                        return nothing();
                    }
                    (Some(EditCommand::Insert("\n".to_owned())), Placement::Plain)
                }
                Key::Named(
                    named @ (NamedKey::ArrowUp
                    | NamedKey::ArrowDown
                    | NamedKey::PageUp
                    | NamedKey::PageDown),
                ) if plain => {
                    let step = move |f: &AreaFrame| {
                        let page = f.page_lines as isize;
                        match named {
                            NamedKey::ArrowUp => -1,
                            NamedKey::ArrowDown => 1,
                            NamedKey::PageUp => -page,
                            _ => page,
                        }
                    };
                    match vertical(frames, id, &edit, &view, step) {
                        Some((byte, upstream, goal)) => (
                            Some(EditCommand::SetCaret { byte, select }),
                            Placement::Vertical { upstream, goal },
                        ),
                        None => return nothing(),
                    }
                }
                Key::Named(named @ (NamedKey::Home | NamedKey::End)) if plain => {
                    match line_edge(frames, id, &edit, &view, named == NamedKey::Home) {
                        Some((byte, upstream)) => (
                            Some(EditCommand::SetCaret { byte, select }),
                            Placement::Edge { upstream },
                        ),
                        None => return nothing(),
                    }
                }
                key => (command_for_key(&key, modifiers), Placement::Plain),
            }
        }
        TextEvent::Commit(text) => (Some(EditCommand::Insert(text)), Placement::Plain),
        TextEvent::Preedit(preedit) => (Some(EditCommand::SetPreedit(preedit)), Placement::Plain),
        TextEvent::ImeEnded => (Some(EditCommand::ClearPreedit), Placement::Plain),
        TextEvent::Press { at, extend } => {
            let hit = frames.hit(id, edit.text(), at);
            *drag = hit.map(|_| id.clone());
            match hit {
                Some((byte, upstream)) => (
                    Some(EditCommand::SetCaret {
                        byte,
                        select: extend,
                    }),
                    Placement::Edge { upstream },
                ),
                None => (None, Placement::Plain),
            }
        }
        TextEvent::Drag { at } => match drag {
            Some(armed) if armed == id => match frames.hit(id, edit.text(), at) {
                Some((byte, upstream)) => (
                    Some(EditCommand::SetCaret { byte, select: true }),
                    Placement::Edge { upstream },
                ),
                None => (None, Placement::Plain),
            },
            _ => (None, Placement::Plain),
        },
    };
    let Some(command) = command else {
        return nothing();
    };
    let applied = command.clone();
    let outcome = edit.apply(command);
    let committed = outcome.text_changed.then(|| edit.text().to_owned());
    if outcome.text_changed
        && let Some(before) = runtime.state(id).and_then(|s| s.edit.as_ref())
    {
        frames.record(id, edit_splice(&applied, before, &edit));
    }
    let at = edit.caret();
    let next = match placement {
        Placement::Plain => AreaCaret {
            at,
            goal_x: None,
            upstream: false,
            ..view
        },
        Placement::Edge { upstream } => AreaCaret {
            at,
            goal_x: None,
            upstream,
            ..view
        },
        Placement::Vertical { upstream, goal } => AreaCaret {
            at,
            goal_x: Some(goal),
            upstream,
            ..view
        },
    };
    let mut repaint = runtime.set_edit(id, Some(edit));
    repaint |= runtime.set_area_caret(id, next);
    Response {
        messages: committed
            .map(|text| spec.on_change.call(text))
            .into_iter()
            .collect(),
        repaint,
        edited: outcome.text_changed || outcome.caret_moved || outcome.preedit_changed,
    }
}

// ---------------------------------------------------------------------------------------------
// Vẽ
// ---------------------------------------------------------------------------------------------

/// Vẽ ô: nền và viền như `TextInput`, rồi (cắt theo vùng nội dung) hộp chọn, mỗi dòng đã vẽ một `TextPrimitive` (hoặc chữ
/// gợi ý), gạch chân preedit, con trỏ. Không có khung (gọi `paint` không qua `UiApp`): vẽ [`TextArea::display_value`]
/// (hay chữ gợi ý) mỗi đoạn một dòng từ đầu vùng nội dung, không con trỏ, không ngắt mềm. Màu theo cùng quy tắc với
/// `TextInput`; vô hiệu thì mờ đi.
pub(crate) fn paint<Msg>(
    painter: &mut Painter<'_>,
    ctx: &NodeCtx<'_>,
    spec: &TextArea<Msg>,
    frame: Option<&AreaFrame>,
) {
    let theme = painter.theme;
    let colors = &theme.colors;
    let disabled = ctx.style.disabled;
    let radius = corner_radius(ctx.style, theme.radius.small);
    let own = match ctx.style.surface {
        SurfaceRole::None => SurfaceRole::Surface,
        role => role,
    };
    let backdrop = painter.backdrop_over(own, ctx.backdrop);
    let fill = painter.surface_color(own).unwrap_or(colors.surface);
    let plain_ground = matches!(
        backdrop,
        SurfaceRole::Background | SurfaceRole::Surface | SurfaceRole::SurfaceVariant
    );
    let on_color = painter.on_color_over(backdrop);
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
        let mut style = theme.typography.style_for(ctx.style.text);
        style.max_width = None;
        let line_h = line_height(&style);
        let value = spec.display_value();
        let (shown, color) = if value.is_empty() {
            (spec.placeholder.as_str(), placeholder_color)
        } else {
            (value.as_ref(), text_color)
        };
        for (i, line) in shown.split('\n').enumerate() {
            let y = content.origin.y + i as f32 * line_h;
            if y > content.origin.y + content.size.height {
                break;
            }
            if !line.is_empty() {
                painter.text(TextPrimitive::new(
                    Point::new(content.origin.x, painter.snap(y)),
                    line,
                    color,
                    style,
                ));
            }
        }
        return;
    };
    for rect in &frame.selection {
        painter.rect(RectPrimitive::new(*rect, selection_color));
    }
    let style = frame.key.style;
    match &frame.placeholder {
        Some(text) => {
            for (i, line) in text.split('\n').enumerate() {
                let y = frame.line_y(i);
                if y > content.origin.y + content.size.height {
                    break;
                }
                if !line.is_empty() {
                    painter.text(TextPrimitive::new(
                        Point::new(frame.left, y),
                        line,
                        placeholder_color,
                        style,
                    ));
                }
            }
        }
        None => {
            for pl in &frame.painted {
                let text = &frame.shown[pl.range.clone()];
                if !text.is_empty() {
                    painter.text(TextPrimitive::new(
                        Point::new(frame.left, frame.line_y(pl.line)),
                        text,
                        text_color,
                        style,
                    ));
                }
            }
        }
    }
    for rect in &frame.underline {
        painter.rect(RectPrimitive::new(*rect, text_color));
    }
    if frame.caret_visible
        && let Some(caret) = frame.caret
    {
        painter.rect(RectPrimitive::new(caret, text_color));
    }
}

#[cfg(test)]
mod tests;
