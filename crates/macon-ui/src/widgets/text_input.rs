//! `TextInput` (U8b): **single-line** text input, controlled, built on the U8a editing core [`TextEditState`].
//!
//! # Controlled model
//!
//! The app holds the string; the widget holds the rest (cursor, selection, IME preedit, horizontal scroll offset) in
//! the runtime's `WidgetState::edit` and `WidgetState::text_scroll_x`, by `WidgetId`.
//!
//! - Each time `view` is rebuilt, the new tree's `value` is synced into the state (`TextEditState::set_text`): if equal
//!   to the current string, **nothing happens** (cursor, selection, preedit preserved); if different the string is
//!   replaced and the cursor and anchor are clamped to grapheme boundaries of the new string.
//! - `on_change(new string)` is emitted **if and only if** a user action changes the **committed** string (typing, IME
//!   commit, deleting). Preedit (text the IME is composing), cursor movement, selection, or the app changing `value`
//!   itself emit nothing, so an app returning exactly the received value creates no loop.
//! - If the app refuses the change (keeps the old `value`), the next frame the string reverts to the app's value.
//!
//! # One delivery gate
//!
//! All input of the field (key presses and repeats, the `TextInput` accompanying a key, standalone text, `ImePreedit`,
//! `ImeDisabled`, mouse press and drag) goes through the **same** routing steps of `dispatch` (key order, press target,
//! modal scope) and then through the single gate `UiApp::deliver_input`, like canvas; there is no second path. Details:
//!
//! - Text enters the field only via `PlatformEvent::TextInput` (typed or IME commit). `Key::text` is **not** inserted,
//!   so when the engine emits `Key { text: Some(t) }` then `TextInput(t)` the text is inserted **once**.
//! - Key presses and repeats are turned into commands with [`command_for_key`] (U8a). Enter emits `on_submit`, Esc
//!   emits `on_cancel`; the field keeps those two keys only when there is a corresponding message, so Esc in a modal
//!   where the field has no `on_cancel` still closes the modal (`on_dismiss`). Arrows, Home/End always belong to the
//!   field while it is focused; Tab still moves focus.
//! - `ImePreedit` sets the preedit (empty cancels it), `ImeDisabled` cancels the preedit. When the field loses focus or
//!   is clicked while the IME is composing, the unfinished text is **committed into that same field** (one `on_change`,
//!   through `max_len`), and `UiApp` asks the OS to drop the composition session (`UiHost::set_ime_allowed`); late text
//!   of that session is discarded and does not enter the new field. When the field is removed or disabled, the
//!   unfinished text is lost along with it. The IME path has been **verified with simulated events; not yet with a real
//!   IME** (Telex, Unikey, Japanese IME on a real window: see `examples/form.rs`, pending manual testing).
//! - A primary button press puts the cursor at the press point (Shift: extends the selection), dragging while holding
//!   selects.
//!
//! # Undo
//!
//! `Ctrl+Z` undoes, `Ctrl+Y` and `Ctrl+Shift+Z` redo; each string change emits `on_change` as typing does. The step
//! merging rules and two caps are at [`crate::text_edit`]. History belongs to the field's state (lost when the field is
//! removed or reset) and is **cleared** when the app sets a `value` different from the field's string, including when
//! the app edits or refuses the string just received in `on_change`; if the app returns exactly that string the history
//! stays. While the IME is composing (there is a preedit) these keys do nothing. The field always accepts these three
//! chords, even when no step is left; an app that wants them handles them in `Ui::on_key`, which runs before the field.
//!
//! # Masking (passwords)
//!
//! [`TextInput::masked`] draws one `•` per grapheme. The painted frame, cursor position table, hit-test and edits are
//! all built on a **masked** copy of the state (`TextEditState::shown`); press positions are mapped back to the real
//! string by grapheme count. Hence the real text is not in the frame, display list or `testing` dumps, and `Debug` of
//! the field and its state does not print it. The real text is still available to the app in `on_change`, `value` and
//! `WidgetState::edit` (`TextEditState::text`).
//!
//! - Copy and cut do nothing (cut does not delete either); paste works as usual.
//! - Ctrl+←/→ and Ctrl+Backspace/Delete treat the whole string as one word. Double-click only places the cursor, as in
//!   a normal field.
//! - No undo: the history would keep deleted text.
//! - IME: `UiApp` **turns off** the window's IME while a masked field has focus (`UiHost::set_ime_allowed`), because
//!   the OS candidate window shows the real text; leaving the field or showing the text turns it back on. A field that
//!   is composing and switches to masked has the unfinished text committed into it, as when losing focus. If the host
//!   still sends preedit, the preedit is masked by grapheme too.
//! - The grapheme count is still visible, and the real text lives in memory as an ordinary string (not zeroed on drop).
//!
//! # Clipboard
//!
//! `Ctrl+C`/`Ctrl+Insert` copy, `Ctrl+X`/`Shift+Delete` cut, `Ctrl+V`/`Shift+Insert` paste (exactly those modifiers;
//! not with Alt or the logo key). The key reaches the field by the same path as typed keys; the field returns a
//! request, `UiApp` performs it on the host (`UiHost::set_clipboard_text`, `UiHost::request_clipboard_text`). Rules
//! (`changes/U-CLIPBOARD.md`):
//!
//! - copy, cut with an empty selection, and all three keys while the IME is composing (there is a preedit): do nothing;
//! - cut: `UiApp` writes the selection and then requests a read back within the same event; the selection is deleted
//!   only when the reply is `Ok` and matches the written string **byte for byte**, the same life of the field that cut
//!   still passes the gate at delivery time (below) and the selection is unchanged. The engine reports no OS write
//!   errors and drops the write while the window is unfocused yet returns `Ok`; reading back is the only confirmation,
//!   and it confirms the clipboard content at the time of reading (if the write is dropped while the clipboard already
//!   held exactly that string it still deletes, with no text lost). In every other case (write refused, read error, a
//!   different string read, including when the OS normalizes line breaks) cut is just copy, no text lost. If the host
//!   does not answer the read, or answers late (below), cut does not delete. Deletion goes through the Delete key path
//!   so `on_change` is emitted as usual;
//! - the reply (`PlatformEvent::ClipboardText`) is used only when it arrives **right after** the key event that
//!   requested it, as in the engine; arriving after another event (typing, IME, focus change, window losing focus,
//!   timer...) it is discarded: no paste, cut does not delete. A `UiApp::post` with the scope that `handle` returned
//!   belongs to that same event, not another; `post` with an old scope cannot request. `UiApp` does not support a host
//!   that answers late (`UiHost::request_clipboard_text`);
//! - paste: `UiApp` remembers the **life** of the field (id and generation); a timely reply reaches the requesting
//!   field **as committed text**, only if that very life is still alive (a field removed and added again, or reset,
//!   with the same id is a different field: it receives nothing), through the same gate as standalone text (IME
//!   commit), so the single-line filter, `max_len` and `on_change` are those of the typing path. The field must still
//!   be focused, not disabled, have an area, be in modal scope, and the window must have focus when the reply arrives;
//!   otherwise it receives nothing. An error reply (`NotText`, `NotAllowed`...) changes nothing. The field's reply does
//!   not reach `Ui::on_platform_event`, unless the app also requested in the same event
//!   (`UiCx::request_clipboard_text`);
//! - no clipboard content is ever printed or logged.
//!
//! # Measurement and painting
//!
//! The on-screen cursor position is a **table** (`CaretStops`): the x at every grapheme boundary of the painted text,
//! computed once with [`CaretMetrics::caret_positions`]. `UiHost::caret_metrics` lets the host provide its own (built
//! on a text layout); without one (the default, including the pinned engine's `Context`: `Context` has no text layout
//! API yet) the **segment**-based measure of [`MeasureCaret`] is used (each segment ≤ 32 graphemes, cut after
//! whitespace; `UiApp` remembers the widths of measured segments). A field's table is reused across frames while the
//! painted text, type style and text generation are unchanged.
//!
//! On each paint, `UiApp` builds each field's **painted frame** (`TextFrame`, immutable): the painted text and its
//! table, the structure of that text (the preedit region in the painted text and the region of the committed string
//! that the preedit hides), the text origin (minus the horizontal scroll offset keeping the cursor in the viewport),
//! the selection, the preedit underline, the cursor box. The frame is **committed** only when the paint using it
//! succeeds (paint error: no frame at all). Painting, mouse hit-test and drag selection, and the IME area reported to
//! the host all read the committed frame (the single source), so they do not diverge and never follow unpainted text.
//!
//! Preedit can combine with the adjacent committed text into one grapheme (preedit `a` before a committed combining
//! mark U+0301), so its boundary may lie **inside** a grapheme of the painted text. The only rule (`CaretStops::x_in`):
//! the preedit region is drawn as the smallest run of graphemes covering it; the underline, the IME cursor within the
//! preedit and the mapping of presses on the preedit all follow it.
//!
//! Hit-test (without measuring text): **one** binary search step over the frame's **target set**
//! (`TextFrame::targets`), each point being `(x on the painted text, byte of the committed string at paint time)`; the
//! nearest point gives the byte directly, without choosing a boundary of the painted text and then converting. Without
//! preedit, the target set is the table itself (the painted text is the committed string). With preedit, the target set
//! (`hit_targets`, the only definition) consists of the boundaries of the committed string lying entirely outside the
//! underline (before: x of the prefix; after: x of the corresponding byte on the painted text) and exactly two points
//! for the underline: the start of the hidden region at the start of the underline, the end of the hidden region at its
//! end; this set is reused across frames while the table, preedit structure and hidden part are unchanged. A mouse
//! event may arrive before `RedrawRequested` when the committed string has already changed (just-typed text not yet
//! painted): each edit after the frame is recorded as a `Splice` anchored at the edit site (not guessed by common
//! prefix), and the position is carried through each edit (before the edit site: kept; inside the replaced part: to its
//! start; after: shifted; the end of the underline of a preedit just committed verbatim: after that text). The result
//! is always a grapheme boundary of the current string and never lies after unpainted text at the edit site.
//!
//! # Blinking
//!
//! The cursor blinks per `theme.motion.caret_blink` using **one** internal UI timer, only while a field is focused
//! **and** the window has focus; otherwise there is no timer. On every change of owner or text edit, the old timer is
//! cancelled before the new one is created (the cursor reappears immediately). If the host refuses the timer (out of
//! budget) the cursor stays still in the visible state. The phase is synced with the focused field of a frame
//! **before** that frame is built (a field that just received focus, including a field of a just-opened modal, draws
//! the cursor in the very first frame). Timers requested to be cancelled that the host reports as already fired are
//! remembered until their late event arrives (then dropped, not reaching the app); there is no cap: per the
//! `UiHost::cancel_timer` contract, each remembered id is exactly one event still awaiting delivery.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use crate::components::{BorderRole, Element, ElementKind, SurfaceRole};
use crate::engine::display_list::{RectPrimitive, TextPrimitive};
use crate::engine::geometry::{Point, Rect, Size};
use crate::engine::input::{Key, Modifiers, NamedKey};
use crate::engine::scheduler::TimerId;
use crate::engine::text::TextStyle;
use crate::engine::text_index;
use crate::id::WidgetId;
use crate::layout_types::intersect;
use crate::layouts::{LayoutNode, Length, TextMeasure, line_height, snap_to_pixel};
use crate::painter::{NodeCtx, Painter, corner_radius, has_area, scale_alpha};
use crate::runtime::UiRuntime;
use crate::text_edit::{
    ClipboardKey, EditCommand, Preedit, TextEditState, clipboard_key, command_for_key,
};
use crate::themes::Theme;

pub use crate::components::kinds::text_input::TextInput;
pub use crate::host::CaretMetrics;

// ---------------------------------------------------------------------------------------------
// Mô tả
// ---------------------------------------------------------------------------------------------

impl<Msg> Element<Msg> {
    /// Experimental: Single-line text input (see [`crate::widgets::text_input`]). `Fill` width by default,
    /// `controls.control_height` tall; focusable, mouse cursor shape `Text`.
    ///
    /// Editing state follows the [`WidgetId`]: the field should have `with_key`, especially when siblings are inserted
    /// or removed before it.
    pub fn text_input(t: TextInput<Msg>) -> Self {
        Self::new(ElementKind::TextInput(t)).width(Length::Fill(1.0))
    }
}

// ---------------------------------------------------------------------------------------------
// Đo vị trí con trỏ
// ---------------------------------------------------------------------------------------------

/// Bảng vị trí con trỏ của một dòng chữ: hoành độ (cục bộ) tại **mọi** ranh giới grapheme, tính một lần cho một chuỗi.
///
/// Bất biến: `bytes` tăng ngặt từ 0 tới độ dài chuỗi (có ít nhất một phần tử); `xs` cùng độ dài, hữu hạn, ≥ 0, không giảm.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CaretStops {
    bytes: Vec<usize>,
    xs: Vec<f32>,
}

impl CaretStops {
    /// Bảng của chuỗi rỗng: một ranh giới (0) tại hoành độ 0.
    pub(crate) fn empty() -> Self {
        Self {
            bytes: vec![0],
            xs: vec![0.0],
        }
    }

    /// Bảng của `text` theo `metrics` (một lời gọi [`CaretMetrics::caret_positions`]; chuỗi rỗng: không gọi).
    pub(crate) fn measure(metrics: &mut dyn CaretMetrics, text: &str, style: &TextStyle) -> Self {
        if text.is_empty() {
            return Self::empty();
        }
        let bytes = grapheme_boundaries(text);
        let xs = metrics.caret_positions(text, style, &bytes);
        Self::from_parts(bytes, &xs)
    }

    /// Ghép ranh giới với hoành độ thô (làm sạch theo hợp đồng của [`CaretMetrics::caret_positions`]).
    fn from_parts(bytes: Vec<usize>, raw: &[f32]) -> Self {
        let mut xs = Vec::with_capacity(bytes.len());
        let mut last = 0.0_f32;
        for i in 0..bytes.len() {
            let x = raw.get(i).copied().unwrap_or(last);
            last = if x.is_finite() { x.max(last) } else { last };
            xs.push(last);
        }
        Self { bytes, xs }
    }

    /// Ranh giới grapheme (byte), tăng dần, từ 0 tới độ dài chuỗi.
    #[cfg(test)]
    pub(crate) fn boundaries(&self) -> &[usize] {
        &self.bytes
    }

    /// Mọi ranh giới grapheme (byte), tăng ngặt từ 0 tới độ dài chuỗi.
    pub(crate) fn bytes(&self) -> &[usize] {
        &self.bytes
    }

    /// Hoành độ tại từng ranh giới của [`CaretStops::bytes`] (cùng độ dài, hữu hạn, ≥ 0, không giảm).
    pub(crate) fn xs(&self) -> &[f32] {
        &self.xs
    }

    /// Bề rộng của dòng: hoành độ của ranh giới cuối.
    pub(crate) fn width(&self) -> f32 {
        self.xs.last().copied().unwrap_or(0.0)
    }

    /// Tiền tố dài nhất vừa `max` dp, cắt ở một ranh giới grapheme của bảng: `(số byte, bề rộng)`. Không grapheme nào vừa
    /// (hay `max` âm, NaN): `(0, 0)`. Dùng để cắt chữ một dòng theo số đo thật (`widgets::list`).
    pub(crate) fn fit(&self, max: f32) -> (usize, f32) {
        // `xs` không giảm: số ranh giới có hoành độ ≤ max (NaN: không ranh giới nào, kể cả 0).
        let n = self.xs.partition_point(|&x| x <= max);
        match n.checked_sub(1) {
            Some(i) => (self.bytes[i], self.xs[i]),
            None => (0, 0.0),
        }
    }

    /// Hoành độ của con trỏ đứng trước `byte`: tại ranh giới lớn nhất `≤ byte` (tra bảng, O(log n)). Đúng cho mọi ranh
    /// giới; điểm của vùng preedit (có thể nằm giữa một grapheme của chữ đã vẽ) đi qua [`CaretStops::x_in`].
    pub(crate) fn x_at(&self, byte: usize) -> f32 {
        let i = self.bytes.partition_point(|&b| b <= byte);
        self.xs[i.saturating_sub(1)]
    }

    /// Hoành độ tại ranh giới nhỏ nhất `≥ byte` (quá cuối: ranh giới cuối).
    fn x_ceil(&self, byte: usize) -> f32 {
        let i = self.bytes.partition_point(|&b| b < byte);
        self.xs[i.min(self.xs.len() - 1)]
    }

    /// Hoành độ của byte `b` thuộc vùng `range` của chữ đã vẽ (`range.start ≤ b ≤ range.end`; vùng preedit). **Quy tắc
    /// duy nhất** cho điểm nằm giữa một grapheme của chữ đã vẽ (Codex u8b-r6 #1: preedit `a` trước dấu tổ hợp U+0301 của
    /// chuỗi đã chốt vẽ thành **một** grapheme `a\u{301}`, nên biên preedit byte 1 nằm giữa nó): vùng được vẽ như dãy
    /// grapheme **nhỏ nhất phủ nó**, từ ranh giới `≤ range.start` tới ranh giới `≥ range.end`. Cuối vùng (`b ==
    /// range.end`, vùng không rỗng) là cuối dãy đó; điểm khác lùi về ranh giới `≤ b`. Hệ quả: vùng không rỗng rộng bằng
    /// trọn các grapheme nó chạm (gạch chân không bao giờ rộng 0 khi các grapheme đó có bề rộng), và mọi điểm của vùng
    /// nằm trong `[x_in(start), x_in(end)]` (con trỏ IME không ra ngoài gạch chân). Điểm đã là ranh giới: đúng hoành độ
    /// của nó.
    pub(crate) fn x_in(&self, range: &Range<usize>, b: usize) -> f32 {
        if b >= range.end && range.start < range.end {
            self.x_ceil(range.end)
        } else {
            self.x_at(b)
        }
    }

    /// Ranh giới gần `x` nhất của bảng này, theo quy tắc của [`nearest`]. Hit-test của ô đi qua tập đích của khung
    /// ([`TextFrame::targets`]); hàm này chỉ còn để kiểm quy tắc trên bảng của một chuỗi.
    #[cfg(test)]
    pub(crate) fn hit_test(&self, x: f32) -> usize {
        self.bytes[nearest(&self.xs, x)]
    }
}

/// Chỉ số của điểm gần `x` nhất trên dãy hoành độ `xs` (không rỗng, không giảm), tìm nhị phân. **Quy tắc duy nhất** của
/// mọi hit-test chữ:
///
/// - `x` NaN hay `≤` hoành độ đầu: chỉ số đầu; `x` lớn hơn hoành độ cuối: chỉ số cuối;
/// - cách đều hai điểm: điểm **trước**;
/// - nhiều điểm cùng hoành độ (grapheme rộng 0, như dấu tổ hợp đứng riêng hay ZWJ; hai đầu vùng bị thay khi không chọn
///   gì): điểm **đầu** của dãy trùng đó.
pub(crate) fn nearest(xs: &[f32], x: f32) -> usize {
    nearest_by(xs, |&v| v, x)
}

/// [`nearest`] trên một lát phần tử bất kỳ, hoành độ của mỗi phần tử do `x_of` đọc (không giảm theo chỉ số): cùng quy
/// tắc, không dựng dãy hoành độ riêng (tìm nhị phân thẳng trên `items`, không cấp phát).
pub(crate) fn nearest_by<T>(items: &[T], x_of: impl Fn(&T) -> f32, x: f32) -> usize {
    let last = items.len() - 1;
    if x.is_nan() || x <= x_of(&items[0]) {
        return 0;
    }
    if x > x_of(&items[last]) {
        return last;
    }
    // x(0) < x ≤ x(last): `after` là chỉ số đầu tiên có hoành độ ≥ x (đầu dãy trùng của nó), 1 ≤ after ≤ last.
    let after = items.partition_point(|e| x_of(e) < x);
    let left = x_of(&items[after - 1]);
    // Đầu dãy trùng của hoành độ liền trước.
    let before = items.partition_point(|e| x_of(e) < left);
    if x - left <= x_of(&items[after]) - x {
        before
    } else {
        after
    }
}

/// Mọi ranh giới grapheme của `text` (gồm 0 và `text.len()`), một lượt; mỗi bước tách **cục bộ** (O(độ dài grapheme)).
pub(crate) fn grapheme_boundaries(text: &str) -> Vec<usize> {
    let mut out = vec![0];
    let mut at = 0;
    while at < text.len() {
        let step = text_index::next_grapheme(&text[at..], 0)
            .ok()
            .flatten()
            .filter(|&n| n > 0)
            .unwrap_or(text.len() - at);
        at += step;
        out.push(at);
    }
    out
}

/// Experimental: [`CaretMetrics`] built on a text measure (`TextMeasure`), for hosts without a text layout API (like
/// the pinned engine's `Context`: it only has `measure_text`).
///
/// Text is divided into **segments**: a segment ends after a whitespace grapheme or at 32 graphemes. The x of a
/// boundary is the sum of the widths of the preceding segments plus the width of its **in-segment prefix**; each
/// segment is measured separately, so the cost is O(grapheme count × segment length), not O(n²) as with measuring
/// prefixes of the whole string. A prefix ending in whitespace is measured with a marker character and then the
/// marker's width is subtracted, so a trailing space still pushes the cursor even if the measure drops trailing
/// whitespace.
///
/// A tab is a segment of its own: it jumps to the next stop counted from the **start of the string**, the stop distance
/// being the measured width of a lone tab (like the engine: each stop is 8 spaces).
///
/// Limitations: kerning between two segments (after whitespace, or between two 32-grapheme chunks of an unbroken string
/// without whitespace) and between the two sides of the cursor is not accounted for; bidirectional text is not yet
/// supported. `UiApp` uses the same splitting and remembers measured segment widths (by type style and text
/// generation), so editing only re-measures new segments.
///
/// # Invalid `stops`
///
/// `caret_positions` does not panic on any input. `stops` must be strictly increasing, start at 0, end at `text.len()`
/// and every element must lie on a UTF-8 character boundary of `text`; violating one of these (for example
/// `text = "é"`, `stops = [0, 1, 2]`: byte 1 is inside `é`) yields an **empty** `Vec` (nothing measured; a caller
/// following the [`CaretMetrics::caret_positions`] contract treats every x as 0). Character boundaries that are not
/// grapheme boundaries are still measured as given.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MeasureCaret<M>(pub M);

impl<M: TextMeasure> CaretMetrics for MeasureCaret<M> {
    fn caret_positions(&mut self, text: &str, style: &TextStyle, stops: &[usize]) -> Vec<f32> {
        let style = single_line(style);
        segmented_positions(text, stops, |segment, ends, out| {
            prefix_widths(&mut self.0, &style, segment, ends, out);
        })
    }
}

/// Số grapheme tối đa của một đoạn đo liền (xem [`MeasureCaret`]).
const SEGMENT_GRAPHEMES: usize = 32;

/// `style` không ngắt dòng.
pub(crate) fn single_line(style: &TextStyle) -> TextStyle {
    let mut style = *style;
    style.max_width = None;
    style
}

/// `stops` đo được trên `text` mà không cắt giữa một ký tự: tăng ngặt, bắt đầu ở 0, kết thúc ở `text.len()`, mọi phần tử
/// là ranh giới ký tự UTF-8 của `text` (Codex u8b-r6 #4).
fn valid_stops(text: &str, stops: &[usize]) -> bool {
    stops.first() == Some(&0)
        && stops.last() == Some(&text.len())
        && stops.windows(2).all(|w| w[0] < w[1])
        && stops.iter().all(|&b| text.is_char_boundary(b))
}

/// Hoành độ tại từng ranh giới `stops` của `text`, dựng từ bề rộng của từng đoạn: `widths(đoạn, ends, out)` đẩy vào
/// `out` bề rộng của `đoạn[..e]` cho mỗi `e` của `ends` (ranh giới cục bộ của đoạn, tăng dần, phần tử cuối là độ dài đoạn).
/// `stops` không hợp lệ ([`valid_stops`]): `Vec` rỗng, không cắt chuỗi (không panic).
fn segmented_positions(
    text: &str,
    stops: &[usize],
    mut widths: impl FnMut(&str, &[usize], &mut Vec<f32>),
) -> Vec<f32> {
    if !valid_stops(text, stops) {
        return Vec::new();
    }
    let mut xs = Vec::with_capacity(stops.len());
    xs.push(0.0);
    let mut base = 0.0_f32;
    let mut ends = Vec::with_capacity(SEGMENT_GRAPHEMES);
    let mut measured = Vec::with_capacity(SEGMENT_GRAPHEMES);
    let mut i = 0;
    while i + 1 < stops.len() {
        let start = stops[i];
        let mut j = i + 1;
        while j + 1 < stops.len()
            && j - i < SEGMENT_GRAPHEMES
            && !text[stops[j - 1]..stops[j]].contains(char::is_whitespace)
            && text.as_bytes()[stops[j]] != b'\t'
        {
            j += 1;
        }
        let segment = &text[start..stops[j]];
        if segment == "\t" {
            base = next_tab_stop(base, &text[..stops[j]], &mut widths);
            xs.push(base);
            i = j;
            continue;
        }
        ends.clear();
        ends.extend(stops[i + 1..=j].iter().map(|&b| b - start));
        measured.clear();
        widths(segment, &ends, &mut measured);
        let mut end_width = 0.0;
        for k in 0..ends.len() {
            let w = measured.get(k).copied().unwrap_or(end_width);
            end_width = if w.is_finite() { w.max(0.0) } else { end_width };
            xs.push(base + end_width);
        }
        base += end_width;
        i = j;
    }
    xs
}

/// Khoảng quanh một mốc tab (phần của khoảng cách mốc) mà hoành độ cộng từ các đoạn chưa đủ chắc để chọn mốc.
const TAB_DOUBT: f32 = 1.0 / 16.0;

/// Tiền tố dài nhất (byte) được đo liền để phân xử một tab trong khoảng [`TAB_DOUBT`]; dài hơn thì coi như đã tới mốc.
const TAB_PROBE_BYTES: usize = 1024;

/// Hoành độ sau một tab bắt đầu ở `x`: mốc kế tiếp. `prefix` là chữ từ đầu chuỗi tới hết tab đó, `widths` như ở
/// [`segmented_positions`].
///
/// Khi `x` sát một mốc (cột thẳng hàng 8 ký tự là ca thường gặp), sai số cộng dồn quyết định engine coi chữ đã tới mốc đó
/// hay chưa, và chọn sai thì con trỏ lệch cả một mốc. Khi đó đo liền `prefix` rồi lấy mốc gần số đo thật nhất.
fn next_tab_stop(
    x: f32,
    prefix: &str,
    widths: &mut impl FnMut(&str, &[usize], &mut Vec<f32>),
) -> f32 {
    let mut width = |s: &str| {
        let mut out = Vec::with_capacity(1);
        widths(s, &[s.len()], &mut out);
        out.first()
            .copied()
            .filter(|w| w.is_finite())
            .unwrap_or(0.0)
    };
    let stop = width("\t");
    if stop <= 0.0 {
        return x;
    }
    let at = x / stop;
    let near = at.round();
    let next = if x == 0.0 {
        1.0
    } else if (at - near).abs() >= TAB_DOUBT {
        at.floor() + 1.0
    } else if prefix.len() <= TAB_PROBE_BYTES && width(prefix) < (near + 0.5) * stop {
        near
    } else {
        near + 1.0
    };
    (next * stop).max(x)
}

/// Bề rộng của `segment[..e]` cho mỗi `e` của `ends`, đẩy vào `out`.
fn prefix_widths<M: TextMeasure + ?Sized>(
    measure: &mut M,
    style: &TextStyle,
    segment: &str,
    ends: &[usize],
    out: &mut Vec<f32>,
) {
    for &end in ends {
        let prefix = &segment[..end];
        let width = if prefix.is_empty() {
            0.0
        } else if prefix.ends_with(char::is_whitespace) {
            const MARK: &str = "x";
            let with_mark = measure.measure(&format!("{prefix}{MARK}"), style).width;
            with_mark - measure.measure(MARK, style).width
        } else {
            measure.measure(prefix, style).width
        };
        out.push(if width.is_finite() {
            width.max(0.0)
        } else {
            0.0
        });
    }
}

/// Bề rộng các đoạn đã đo của bản đo mặc định trong `UiApp` (đường không có `UiHost::caret_metrics`), theo kiểu chữ.
/// Bỏ hết khi thế hệ chữ đổi. Sau mỗi lần dựng bảng, nếu tổng số đoạn vượt [`SEGMENT_CACHE_MAX`] thì chỉ giữ các đoạn của
/// chuỗi vừa dựng: chuỗi nhiều đoạn hơn giới hạn không tự đẩy đoạn của chính nó ra (gõ một chữ vẫn chỉ đo đoạn mới), và
/// bộ nhớ ≤ max(giới hạn, số đoạn của chuỗi vừa dựng) + số đoạn của một lần dựng.
#[derive(Debug, Default)]
pub(crate) struct SegmentWidths {
    generation: u64,
    styles: Vec<(TextStyle, SegmentMap)>,
}

impl SegmentWidths {
    fn entries(&self) -> usize {
        self.styles.iter().map(|(_, m)| m.len()).sum()
    }
}

/// Đoạn → hoành độ con trỏ tương đối tại các ranh giới bên trong đoạn (một kiểu chữ).
type SegmentMap = HashMap<String, Box<[f32]>>;

/// Số đoạn được nhớ mà không cần bỏ (mỗi đoạn ≤ 32 grapheme).
const SEGMENT_CACHE_MAX: usize = 16_384;

/// [`MeasureCaret`] có nhớ bề rộng đoạn ([`SegmentWidths`]): bản đo mặc định của `UiApp`.
pub(crate) struct CachedMeasureCaret<'a, M> {
    pub(crate) measure: M,
    pub(crate) cache: &'a mut SegmentWidths,
    /// Thế hệ chữ của UI lúc đo (đổi thì bỏ mọi bề rộng đã nhớ).
    pub(crate) generation: u64,
}

impl<M: TextMeasure> CaretMetrics for CachedMeasureCaret<'_, M> {
    fn caret_positions(&mut self, text: &str, style: &TextStyle, stops: &[usize]) -> Vec<f32> {
        let style = single_line(style);
        let cache = &mut *self.cache;
        if cache.generation != self.generation {
            *cache = SegmentWidths {
                generation: self.generation,
                ..SegmentWidths::default()
            };
        }
        let slot = match cache.styles.iter().position(|(s, _)| *s == style) {
            Some(i) => i,
            None => {
                cache.styles.push((style, HashMap::new()));
                cache.styles.len() - 1
            }
        };
        // Đoạn của chuỗi này (đã nhớ thì chuyển sang, chưa thì đo).
        let mut used = SegmentMap::new();
        let old = &mut cache.styles[slot].1;
        let measure = &mut self.measure;
        let xs = segmented_positions(text, stops, |segment, ends, out| {
            if let Some(widths) = used.get(segment) {
                out.extend_from_slice(widths);
            } else if let Some((key, widths)) = old.remove_entry(segment) {
                out.extend_from_slice(&widths);
                used.insert(key, widths);
            } else {
                prefix_widths(measure, &style, segment, ends, out);
                used.insert(segment.to_owned(), out.clone().into_boxed_slice());
            }
        });
        if cache.entries() + used.len() > SEGMENT_CACHE_MAX {
            for (_, map) in &mut cache.styles {
                map.clear();
            }
        }
        cache.styles[slot].1.extend(used);
        xs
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

// ---------------------------------------------------------------------------------------------
// Khung đã vẽ
// ---------------------------------------------------------------------------------------------

/// Cấu trúc của chữ đã vẽ khi có preedit: `shown` là vùng preedit trong chữ đã vẽ, `replaced` là vùng của chuỗi đã chốt
/// (lúc vẽ) mà preedit che (vùng chọn; rỗng nếu không chọn gì). Chữ đã vẽ = `đã chốt[..replaced.start]` + preedit +
/// `đã chốt[replaced.end..]`, và `shown.start == replaced.start`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PreeditSpan {
    shown: Range<usize>,
    replaced: Range<usize>,
}

/// Tập đích của hit-test của một khung: mỗi điểm là `(hoành độ trên chữ đã vẽ, byte của chuỗi đã chốt lúc vẽ)`, hoành độ
/// không giảm, byte không giảm. Nhấn tại `x` cho byte của điểm [`nearest`] — **một** bước từ hoành độ ra byte, không chọn
/// ranh giới của chữ đã vẽ rồi mới quy đổi.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct HitTargets {
    xs: Vec<f32>,
    bytes: Vec<usize>,
    /// Chỉ số của điểm đại diện cho **cuối** gạch chân ([`committed_preedit_end`]).
    end: usize,
    /// Khoá dùng lại ([`preedit_targets`]): cấu trúc preedit mà tập được dựng cho.
    span: PreeditSpan,
    /// Khoá dùng lại: phần của chuỗi đã chốt mà preedit che (`đã chốt[span.replaced]`).
    replaced_text: String,
}

/// Tập đích của khung có preedit: dùng lại (`Arc`) tập của khung đã chốt `previous` khi nó được dựng từ **cùng** đầu vào,
/// không thì dựng bằng [`hit_targets`] (Codex u8b-r8 #4: dựng lại là tách cả chuỗi đã chốt và tra bảng tại mọi ranh
/// giới, O(n log n) mỗi lần vẽ lại, kể cả khung chỉ nhấp nháy). Đầu vào của [`hit_targets`] là bảng, chuỗi đã chốt và
/// cấu trúc preedit; khoá so đủ cả ba:
///
/// - bảng: **cùng** `Arc` với khung trước (`Arc::ptr_eq`), tức cùng chữ đã vẽ, kiểu chữ và thế hệ chữ (bảng chỉ được dùng
///   chung khi ba thứ đó không đổi, [`frame_of`]);
/// - cấu trúc preedit (`shown`, `replaced`) bằng nhau;
/// - phần bị che của chuỗi đã chốt bằng nhau. Chuỗi đã chốt = `chữ đã vẽ[..shown.start]` + phần bị che + `chữ đã vẽ[shown.end..]`
///   (`shown.start == replaced.start`), nên cùng chữ đã vẽ, cùng cấu trúc và cùng phần bị che là cùng chuỗi đã chốt.
///
/// Khung trước chỉ là khung **đã chốt** (vẽ thành công), như bảng: không có đường dùng lại kết quả của lần vẽ lỗi.
fn preedit_targets(
    previous: Option<&TextFrame>,
    stops: &Arc<CaretStops>,
    committed: &str,
    span: &PreeditSpan,
) -> Arc<HitTargets> {
    if let Some(prev) = previous
        && Arc::ptr_eq(&prev.stops, stops)
        && let Some(targets) = &prev.targets
        && targets.span == *span
        && committed.get(span.replaced.clone()) == Some(targets.replaced_text.as_str())
    {
        return Arc::clone(targets);
    }
    Arc::new(hit_targets(stops, committed, span))
}

#[cfg(test)]
thread_local! {
    /// Số lần dựng tập đích ([`hit_targets`]) của luồng test này: kiểm việc dùng lại giữa các khung.
    static HIT_TARGET_BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// **Định nghĩa duy nhất** của tập đích hợp lệ khi có preedit (Codex u8b-r7 #1). Gạch chân phủ `[x0, x1]` của chữ đã
/// vẽ: dãy grapheme **nhỏ nhất phủ** preedit ([`CaretStops::x_in`], cùng hàm vẽ gạch chân), nên có thể phủ cả grapheme
/// đã chốt mà preedit ghép vào (liền trước hay liền sau). Tập đích gồm:
///
/// - ranh giới grapheme `c ≤ đầu vùng bị thay` của chuỗi đã chốt mà hoành độ (`x_at(c)`, tiền tố giữ nguyên trên chữ đã
///   vẽ) **nhỏ hơn hẳn** `x0`;
/// - **hai** điểm đại diện cho gạch chân: đầu vùng bị thay tại `x0`, cuối vùng bị thay tại `x1`;
/// - ranh giới grapheme `c ≥ cuối vùng bị thay` mà hoành độ (của byte tương ứng trên chữ đã vẽ, `x_at`) **lớn hơn hẳn**
///   `x1`.
///
/// Mọi byte của tập là ranh giới grapheme của chuỗi đã chốt (hai đầu vùng chọn luôn là ranh giới) ngoài phần bên trong
/// của vùng bị thay; hoành độ và byte không giảm. Không ranh giới nào khác nằm ở hoành độ trong `[x0, x1]`, nên nhấn
/// trên gạch chân (kể cả đúng hai đầu) chỉ cho đầu hay cuối vùng IME đang thay ([`nearest`]): `abc`, chọn `b`, preedit
/// U+0301 vẽ `a\u{301}c`, gạch chân phủ `a\u{301}`, byte 0 **không** thuộc tập; grapheme rộng 0 ngay trước gạch chân
/// (dấu tổ hợp đứng đầu chuỗi) cũng không, dù nó là ranh giới nhỏ hơn ở cùng hoành độ `x0`.
fn hit_targets(stops: &CaretStops, committed: &str, preedit: &PreeditSpan) -> HitTargets {
    let PreeditSpan { shown, replaced } = preedit;
    let x0 = stops.x_in(shown, shown.start);
    let x1 = stops.x_in(shown, shown.end);
    #[cfg(test)]
    HIT_TARGET_BUILDS.with(|n| n.set(n.get() + 1));
    let boundaries = grapheme_boundaries(committed);
    let mut targets = HitTargets {
        xs: Vec::with_capacity(boundaries.len() + 2),
        bytes: Vec::with_capacity(boundaries.len() + 2),
        end: 0,
        span: preedit.clone(),
        replaced_text: committed
            .get(replaced.clone())
            .unwrap_or_default()
            .to_owned(),
    };
    let mut push = |x: f32, c: usize| {
        targets.xs.push(x);
        targets.bytes.push(c);
        targets.bytes.len() - 1
    };
    for &c in boundaries.iter().filter(|&&c| c <= replaced.start) {
        let x = stops.x_at(c);
        if x < x0 {
            push(x, c);
        }
    }
    push(x0, replaced.start);
    let end = push(x1, replaced.end);
    for &c in boundaries.iter().filter(|&&c| c >= replaced.end) {
        let x = stops.x_at(c - replaced.end + shown.end);
        if x > x1 {
            push(x, c);
        }
    }
    targets.end = end;
    targets
}

/// Một lần sửa chuỗi đã chốt sau lần vẽ của khung: `trước[start..end_before]` được thay bằng `sau[start..end_after]`,
/// phần còn lại giữ nguyên. Vùng bị thay lấy từ **chính lệnh sửa** ([`replaced_range`]) rồi được kiểm lại trên hai chuỗi
/// ([`Splice::replacing`]): không đoán bằng tiền tố hay hậu tố chung, nên chữ lặp (`aaaa` chèn `a` ở byte 2) không làm
/// lệch vị trí.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Splice {
    start: usize,
    end_before: usize,
    end_after: usize,
}

/// Vùng của chuỗi đã chốt mà lệnh `command` (áp lên `before`, cho chuỗi dài `after_len` byte) thay thế, theo nghĩa của
/// lệnh ở U8a: chèn thay vùng chọn (hay chèn tại con trỏ); xoá vùng chọn nếu có; không có vùng chọn thì xoá lùi bỏ phần
/// ngay trước con trỏ, xoá tới bỏ phần ngay sau con trỏ (độ dài phần bị bỏ là chênh lệch độ dài).
fn replaced_range(command: &EditCommand, before: &TextEditState, after_len: usize) -> Range<usize> {
    let selection = before.selection();
    if !selection.is_empty() || matches!(command, EditCommand::Insert(_) | EditCommand::Paste(_)) {
        return selection;
    }
    let caret = before.caret();
    let removed = before.text().len().saturating_sub(after_len);
    match command {
        EditCommand::Backspace | EditCommand::DeleteWordBackward => {
            caret.saturating_sub(removed)..caret
        }
        _ => caret..caret + removed,
    }
}

/// Lần sửa mà lệnh `command` vừa làm (chuỗi đã chốt `before` → `after`), cho ô một dòng và ô nhiều dòng: chỉ lệnh sửa
/// chữ (chèn, xoá) có vùng bị thay ([`replaced_range`], kiểm lại bằng [`Splice::replacing`]); lệnh khác hay vùng không
/// khớp: `None` (nơi ghi bỏ nhấn/kéo tới khung kế, không đoán). Hoàn tác và làm lại: vùng của chính bước đó
/// (`TextEditState::travel_range`).
pub(crate) fn edit_splice(
    command: &EditCommand,
    before: &TextEditState,
    after: &TextEditState,
) -> Option<Splice> {
    let range = match command {
        EditCommand::Insert(_)
        | EditCommand::Paste(_)
        | EditCommand::Backspace
        | EditCommand::Delete
        | EditCommand::DeleteWordBackward
        | EditCommand::DeleteWordForward => replaced_range(command, before, after.text().len()),
        EditCommand::Undo => before.travel_range(true)?,
        EditCommand::Redo => before.travel_range(false)?,
        _ => return None,
    };
    Splice::replacing(before.text(), after.text(), range)
}

impl Splice {
    /// Lần sửa thay `before[replaced]` bằng phần tương ứng của `after`, nếu hai chuỗi đúng là như vậy (phần trước và
    /// phần sau vùng bị thay giữ nguyên từng byte); `None` nếu không khớp (khi đó vị trí không được đoán).
    pub(crate) fn replacing(before: &str, after: &str, replaced: Range<usize>) -> Option<Self> {
        let Range {
            start,
            end: end_before,
        } = replaced;
        let tail = before.len().checked_sub(end_before)?;
        let end_after = after.len().checked_sub(tail)?;
        let same = start <= end_before
            && start <= end_after
            && before.get(..start)? == after.get(..start)?
            && before.get(end_before..)? == after.get(end_after..)?;
        same.then_some(Self {
            start,
            end_before,
            end_after,
        })
    }

    /// Vị trí `p` (byte của chuỗi trước lần sửa) trên chuỗi sau lần sửa: trước hay đúng đầu phần thay đổi: giữ (không bao
    /// giờ nhảy qua chữ vừa chèn, chưa vẽ); trong phần bị thay: về đầu nó; từ cuối phần bị thay trở đi: dịch theo chênh
    /// lệch độ dài. Không giảm theo `p`.
    fn map(&self, p: usize) -> usize {
        if p <= self.start {
            p
        } else if p >= self.end_before {
            p - self.end_before + self.end_after
        } else {
            self.start
        }
    }

    /// Độ dài chuỗi sau lần sửa, từ độ dài trước.
    fn map_len(&self, len: usize) -> usize {
        len - (self.end_before - self.start) + (self.end_after - self.start)
    }

    /// Ngược của [`Splice::map`]: vị trí `p` của chuỗi **sau** lần sửa trên chuỗi trước: trước hay đúng đầu phần thay đổi:
    /// giữ; trong phần mới chèn (chưa vẽ): về đầu nó (chỗ người dùng đang thấy); từ cuối phần mới trở đi: dịch ngược.
    /// Không giảm theo `p`.
    pub(crate) fn unmap(&self, p: usize) -> usize {
        if p <= self.start {
            p
        } else if p >= self.end_after {
            p - self.end_after + self.end_before
        } else {
            self.start
        }
    }
}

/// Số lần sửa nhiều nhất được nhớ giữa hai khung (vượt thì hit-test bị bỏ tới khung kế, xem [`TextFrames::hit`]).
pub(crate) const MAX_SPLICES: usize = 4096;

/// Thêm một lần sửa vào danh sách của một ô (quy tắc chung của ô một dòng và nhiều dòng): `None` (lần sửa không khớp
/// vùng của lệnh) hay quá [`MAX_SPLICES`] lần thì danh sách thành `None` tới khung kế.
pub(crate) fn push_splice(entry: &mut Option<Vec<Splice>>, splice: Option<Splice>) {
    match (entry.as_mut(), splice) {
        (Some(list), Some(splice)) if list.len() < MAX_SPLICES => list.push(splice),
        _ => *entry = None,
    }
}

/// Byte `byte` của chuỗi đã chốt **lúc vẽ** (dài `frame_len`) đưa xuôi qua các lần sửa `edits` tới chuỗi hiện tại
/// `current`, kẹp lùi về ranh giới grapheme của `current` (không lùi vào chữ vừa chèn ở lần sửa cuối). Quy tắc duy nhất
/// của ô một dòng ([`TextFrames::hit`]) và ô nhiều dòng. `None`: quá nhiều lần sửa hay độ dài suy ra không khớp
/// `current` (không đoán).
pub(crate) fn map_through(
    edits: Option<&Option<Vec<Splice>>>,
    frame_len: usize,
    byte: usize,
    current: &str,
) -> Option<usize> {
    let mut byte = byte;
    let mut len = frame_len;
    let mut last = None;
    if let Some(edits) = edits {
        for splice in edits.as_ref()? {
            byte = splice.map(byte);
            len = splice.map_len(len);
            last = Some(splice);
        }
    }
    if len != current.len() {
        return None;
    }
    let floor = |at: usize| grapheme_around(current, at).0;
    let snapped = floor(byte);
    Some(match last {
        Some(s) if snapped > s.start && snapped < s.end_after => floor(s.start),
        _ => snapped,
    })
}

/// Vị trí ngay sau chữ `preedit` vừa được **chốt nguyên văn** tại chỗ nó đã được vẽ (vùng bị che `replaced`), khi đó là lần
/// sửa duy nhất từ sau lần vẽ: nhấn ở cuối gạch chân nghĩa là "sau chữ đang thấy", nên con trỏ đứng sau chữ đó thay vì
/// trước chỗ sửa như quy tắc của chữ chưa vẽ ([`Splice::map`]). Quy tắc chung của ô một dòng và ô nhiều dòng. `None`:
/// không phải trường hợp này.
pub(crate) fn committed_preedit_end(
    edits: Option<&Option<Vec<Splice>>>,
    frame_len: usize,
    replaced: &Range<usize>,
    preedit: &str,
    current: &str,
) -> Option<usize> {
    let [splice] = edits?.as_deref()? else {
        return None;
    };
    let confirmed = splice.start == replaced.start
        && splice.end_before == replaced.end
        && splice.map_len(frame_len) == current.len()
        && current.get(splice.start..splice.end_after) == Some(preedit);
    confirmed.then(|| grapheme_around(current, splice.end_after).0)
}

/// Ngược của [`map_through`]: byte `byte` của chuỗi hiện tại `current` đưa ngược qua các lần sửa (cuối trước) về chuỗi đã
/// chốt lúc vẽ ([`Splice::unmap`]). `None` như [`map_through`] (cùng kiểm độ dài).
pub(crate) fn unmap_through(
    edits: Option<&Option<Vec<Splice>>>,
    frame_len: usize,
    byte: usize,
    current: &str,
) -> Option<usize> {
    let mut len = frame_len;
    let list: &[Splice] = match edits {
        Some(edits) => edits.as_ref()?,
        None => &[],
    };
    for splice in list {
        len = splice.map_len(len);
    }
    if len != current.len() {
        return None;
    }
    Some(
        list.iter()
            .rev()
            .fold(byte.min(current.len()), |p, s| s.unmap(p)),
    )
}

/// Khung đã vẽ của một ô: mọi thứ vẽ, hit-test và kéo chọn chuột, vùng IME cần, dựng **một lần** cho một lần vẽ (toạ độ
/// tuyệt đối) và **bất biến** sau đó (không có setter). `UiApp` chỉ chốt nó khi lần vẽ dùng nó thành công.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TextFrame {
    /// Kiểu chữ đã dùng để đo và vẽ.
    style: TextStyle,
    /// Thế hệ chữ của UI lúc đo (dùng lại bảng `stops` chỉ khi không đổi).
    generation: u64,
    /// Gốc dòng chữ (đã trừ độ lệch cuộn ngang).
    origin: Point,
    /// Chữ được vẽ: chuỗi có preedit chèn vào, hoặc chữ gợi ý.
    shown: String,
    /// `shown` là chữ gợi ý.
    placeholder: bool,
    /// Bảng vị trí con trỏ của chữ đã vẽ ([`TextFrame::painted`]); dùng chung (`Arc`) với khung trước khi chữ, kiểu chữ
    /// và thế hệ chữ không đổi.
    stops: Arc<CaretStops>,
    /// Tập đích của hit-test khi có preedit ([`hit_targets`]); dùng chung (`Arc`) với khung trước khi đầu vào của nó
    /// không đổi ([`preedit_targets`]). `None`: chữ đã vẽ là chuỗi đã chốt (hay chữ gợi ý của chuỗi rỗng), tập đích là
    /// bảng `stops`. Đọc qua [`TextFrame::targets`].
    targets: Option<Arc<HitTargets>>,
    /// Độ dài (byte) của chuỗi đã chốt lúc vẽ.
    committed_len: usize,
    /// Độ lệch cuộn ngang đã chọn (ghi vào runtime khi khung được chốt).
    scroll: f32,
    /// Vùng thấy được của chữ: vùng nội dung của ô giao clip của tổ tiên (rộng hoặc cao 0 khi ô bị cuộn khuất).
    clip: Rect,
    /// Vùng mà vùng IME phải nằm trong: [`ime_bounds`] của clip của tổ tiên (không có thì vùng nội dung) và cửa sổ.
    bounds: Rect,
    /// Nền vùng chọn (chỉ khi ô đang focus và không có preedit).
    selection: Vec<Rect>,
    /// Gạch chân của preedit.
    underline: Option<Rect>,
    /// Hộp con trỏ khi ô đang focus (kể cả lúc con trỏ đang ẩn vì nhấp nháy): nguồn của vùng IME.
    caret: Option<Rect>,
    /// Con trỏ được vẽ ở khung này (đang focus, cửa sổ có focus, pha "hiện" của nhấp nháy).
    caret_visible: bool,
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
    /// Chuỗi hiển thị đã vẽ ở khung này (chuỗi có preedit chèn vào; rỗng khi đang hiện chữ gợi ý): chữ của bảng `stops`.
    fn painted(&self) -> &str {
        if self.placeholder { "" } else { &self.shown }
    }

    /// Tập đích hợp lệ của hit-test ở khung này: `(hoành độ, byte của chuỗi đã chốt lúc vẽ)`, hai dãy cùng độ dài, không
    /// rỗng, không giảm. Có preedit: [`hit_targets`] (định nghĩa duy nhất); không: bảng `stops` của chữ đã vẽ.
    pub(crate) fn targets(&self) -> (&[f32], &[usize]) {
        match &self.targets {
            Some(t) => (&t.xs, &t.bytes),
            None => (&self.stops.xs, &self.stops.bytes),
        }
    }

    /// Hộp con trỏ (cao bằng dòng, chưa cắt); `None` khi ô không focus.
    pub(crate) fn caret(&self) -> Option<Rect> {
        self.caret
    }

    /// Vùng IME báo cho host: hộp con trỏ cắt vào vùng thấy được của chữ và vào `bounds` (luôn hữu hạn, nằm trong cửa
    /// sổ). Con trỏ không thấy được (ô bị cuộn khuất một phần hay toàn bộ, theo bất kỳ hướng nào) thì là hộp rỗng tại
    /// điểm gần con trỏ nhất trong `bounds`.
    pub(crate) fn ime_area(&self) -> Option<Rect> {
        ime_area_of(self.caret?, self.clip, self.bounds)
    }

    /// Độ lệch cuộn ngang đã chọn ở khung này.
    pub(crate) fn scroll(&self) -> f32 {
        self.scroll
    }

    /// Lần vẽ ô theo khung này khác lần vẽ theo `painted` (khung đã vẽ lần trước của cùng ô) ở một đầu vào **không** đến
    /// từ `WidgetState`, layout hay môi trường: độ lệch cuộn ngang chọn cho khung này (chỉ được ghi vào state **sau** khi
    /// vẽ, `UiApp::commit_text_frames`) hoặc pha nhấp nháy của con trỏ (`caret_visible`). `UiApp::seal_invalidation` cho
    /// ô bit `PAINT` ở **chính** khung vẽ giá trị mới. Độ lệch so theo bit, như `UiRuntime::set_text_scroll_x`.
    pub(crate) fn differs_outside_state(&self, painted: &TextFrame) -> bool {
        self.scroll.to_bits() != painted.scroll.to_bits()
            || self.caret_visible != painted.caret_visible
    }
}

/// Vùng IME của hộp con trỏ `caret` (quy tắc chung của ô một dòng và nhiều dòng): cắt vào vùng thấy được `clip` và vào
/// `bounds` ([`ime_bounds`]); giao rỗng thì hộp rỗng tại điểm gần con trỏ nhất trong `bounds`. `None` nếu hình học không
/// hữu hạn hay `bounds` âm.
pub(crate) fn ime_area_of(caret: Rect, clip: Rect, bounds: Rect) -> Option<Rect> {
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

/// Khung đã vẽ của mọi ô ở lần vẽ **thành công** cuối (theo `WidgetId`), cùng các lần sửa chuỗi đã chốt của mỗi ô từ sau
/// lần vẽ đó. Nguồn duy nhất của hit-test, kéo chọn, vị trí con trỏ, vùng IME và hộp chọn.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct TextFrames {
    frames: HashMap<WidgetId, TextFrame>,
    /// Lần sửa từ sau lần vẽ, theo thứ tự; `None`: quá [`MAX_SPLICES`] lần (không còn đưa được vị trí sang chuỗi hiện tại).
    edits: HashMap<WidgetId, Option<Vec<Splice>>>,
}

impl TextFrames {
    pub(crate) fn get(&self, id: &WidgetId) -> Option<&TextFrame> {
        self.frames.get(id)
    }

    pub(crate) fn insert(&mut self, id: WidgetId, frame: TextFrame) {
        self.frames.insert(id, frame);
    }

    /// Mọi khung (để chốt độ lệch cuộn).
    pub(crate) fn iter(&self) -> impl Iterator<Item = (&WidgetId, &TextFrame)> {
        self.frames.iter()
    }

    /// Ghi một lần sửa chuỗi đã chốt của ô `id` (sau lần vẽ của khung); `None` (lần sửa không khớp vùng của lệnh) hay quá
    /// [`MAX_SPLICES`] lần: từ đây tới khung kế, nhấn và kéo trên ô bị bỏ.
    pub(crate) fn record(&mut self, id: &WidgetId, splice: Option<Splice>) {
        let entry = self
            .edits
            .entry(id.clone())
            .or_insert_with(|| Some(Vec::new()));
        push_splice(entry, splice);
    }

    /// Ranh giới grapheme của chuỗi **hiện tại** `current` của ô `id` dưới điểm `at`, chỉ từ khung đã chốt: **một** bước
    /// tìm nhị phân trên tập đích của khung ([`TextFrame::targets`], [`nearest`]) cho byte của chuỗi đã chốt lúc vẽ, rồi
    /// qua từng lần sửa từ sau lần vẽ ([`Splice::map`]); kẹp lùi về ranh giới grapheme của `current` (không lùi vào chữ
    /// vừa chèn ở lần sửa cuối). Không có lần sửa thì kết quả là đúng điểm của tập đích. `None` (sự kiện bị bỏ, không
    /// đoán): chưa có khung đã chốt (chưa vẽ, hay lần vẽ cuối lỗi), quá nhiều lần sửa, hay độ dài suy ra không khớp
    /// `current`.
    pub(crate) fn hit(&self, id: &WidgetId, current: &str, at: Point) -> Option<usize> {
        let frame = self.frames.get(id)?;
        let (xs, bytes) = frame.targets();
        let hit = nearest(xs, at.x - frame.origin.x);
        let edits = self.edits.get(id);
        if let Some(targets) = &frame.targets
            && hit == targets.end
            && let PreeditSpan { shown, replaced } = &targets.span
            && let Some(preedit) = frame.shown.get(shown.clone())
            && let Some(byte) =
                committed_preedit_end(edits, frame.committed_len, replaced, preedit, current)
        {
            return Some(byte);
        }
        map_through(edits, frame.committed_len, bytes[hit], current)
    }
}

/// Bề rộng con trỏ: 1 dp, ít nhất một pixel vật lý.
pub(crate) fn caret_width(scale: f32) -> f32 {
    if scale.is_finite() && scale > 0.0 {
        1.0_f32.max(1.0 / scale)
    } else {
        1.0
    }
}

/// Dữ kiện của chính ô mà [`frame_of`] cần (từ mô tả và phần tử).
pub(crate) struct FrameSpec<'a> {
    /// Kiểu chữ (`StyleProps::text_style`).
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
    /// Thế hệ chữ của UI (font đổi thì đo lại).
    pub(crate) generation: u64,
}

/// Dựng khung đã vẽ của ô `id` (node `node` của layout), **không** đổi runtime (độ lệch cuộn đã chọn nằm trong khung,
/// `UiApp` ghi nó khi chốt khung). Bảng vị trí con trỏ được dùng lại từ `previous` (khung đã chốt của ô) khi chữ đã vẽ,
/// kiểu chữ và thế hệ chữ không đổi; không thì đo bằng `metrics` (một lời gọi). Ô đang focus: độ lệch nhỏ nhất giữ con
/// trỏ trong vùng nhìn, kẹp vào `[0, bề rộng chữ + con trỏ - vùng nhìn]`; ô không focus: 0 (hiện đầu chuỗi). `None` nếu
/// vùng nội dung rỗng.
pub(crate) fn frame_of(
    id: &WidgetId,
    spec: &FrameSpec<'_>,
    node: &LayoutNode,
    runtime: &UiRuntime,
    previous: Option<&TextFrame>,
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
    // Ô che: mọi thứ dưới đây chỉ thấy bản đã che (`TextEditState::shown`).
    let edit = runtime
        .state(id)
        .and_then(|s| s.edit.as_ref())
        .map(TextEditState::shown);
    let edit = edit.as_deref();
    let (text, preedit_range) = edit.map_or_else(|| (String::new(), None), TextEditState::display);
    let is_placeholder = text.is_empty();
    let preedit = match (&preedit_range, edit) {
        (Some(range), Some(edit)) => Some(PreeditSpan {
            shown: range.clone(),
            replaced: edit.selection(),
        }),
        _ => None,
    };
    let committed_len = edit.map_or(0, |e| e.text().len());
    let shown = if is_placeholder {
        spec.placeholder.to_owned()
    } else {
        text
    };
    let painted: &str = if is_placeholder { "" } else { &shown };
    let stops = match previous {
        Some(prev)
            if prev.painted() == painted
                && prev.style == style
                && prev.generation == input.generation =>
        {
            Arc::clone(&prev.stops)
        }
        _ => Arc::new(CaretStops::measure(metrics, painted, &style)),
    };
    let targets = match (&preedit, edit) {
        (Some(p), Some(edit)) => Some(preedit_targets(previous, &stops, edit.text(), p)),
        _ => None,
    };
    let text_y = snap(content.origin.y + ((content.size.height - line_h) / 2.0).max(0.0));
    let caret_w = caret_width(input.scale);
    let mut scroll = 0.0;
    let mut caret = None;
    let mut selection = Vec::new();
    let mut underline = None;
    if focused && let Some(edit) = edit {
        // Con trỏ trong preedit (có thể giữa một grapheme của chữ đã vẽ): quy tắc của `CaretStops::x_in`, như gạch chân.
        let x = match (&preedit_range, edit.preedit()) {
            (Some(range), Some(p)) => stops.x_in(
                range,
                range.start + p.cursor.map_or(p.text.len(), |(_, end)| end),
            ),
            _ => stops.x_at(edit.caret()),
        };
        let view = content.size.width;
        let stored = runtime.state(id).map_or(0.0, |s| s.text_scroll_x).max(0.0);
        scroll = if stored.is_finite() { stored } else { 0.0 };
        if x - scroll > view - caret_w {
            scroll = x - view + caret_w;
        }
        if x < scroll {
            scroll = x;
        }
        let total = stops.width();
        scroll = scroll.clamp(0.0, (total + caret_w - view).max(0.0));
        let origin_x = snap(content.origin.x - scroll);
        caret = Some(Rect::new(
            Point::new(snap(origin_x + x), text_y),
            Size::new(caret_w, line_h),
        ));
        match &preedit_range {
            Some(range) => {
                // Trọn các grapheme mà preedit chạm (`CaretStops::x_in`); bảng không giảm nên `x1 ≥ x0`.
                let x0 = stops.x_in(range, range.start);
                let x1 = stops.x_in(range, range.end);
                underline = Some(Rect::new(
                    Point::new(origin_x + x0, text_y + line_h - caret_w),
                    Size::new((x1 - x0).max(0.0), caret_w),
                ));
            }
            None => {
                let range = edit.selection();
                if !range.is_empty() {
                    let x0 = stops.x_at(range.start);
                    let x1 = stops.x_at(range.end);
                    selection.push(Rect::new(
                        Point::new(origin_x + x0.min(x1), text_y),
                        Size::new((x1 - x0).abs(), line_h),
                    ));
                }
            }
        }
    }
    let origin = Point::new(snap(content.origin.x - scroll), text_y);
    let clip = node.clip.map_or(content, |c| intersect(c, content));
    let bounds = ime_bounds(node.clip.unwrap_or(content), input.window);
    Some(TextFrame {
        style,
        generation: input.generation,
        origin,
        shown,
        placeholder: is_placeholder,
        stops,
        targets,
        committed_len,
        scroll,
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
    /// Chữ dán từ clipboard: như [`TextEvent::Commit`], nhưng là một bước hoàn tác riêng.
    Paste(String),
    /// `ImePreedit`.
    Preedit(Preedit),
    /// `ImeDisabled`: IME kết thúc, huỷ preedit.
    ImeEnded,
    /// Nhấn nút chính tại điểm này (`extend`: Shift đang giữ, mở rộng vùng chọn).
    Press { at: Point, extend: bool },
    /// Kéo (rê khi ô đang giữ pointer capture).
    Drag { at: Point },
    /// Lần đọc lại đã xác nhận chuỗi của một lần cắt ([`ClipboardRequest::Cut`]) có trong clipboard: xoá vùng chọn. Chỉ
    /// `UiApp::confirm_cut` tạo nó, khi câu trả lời khớp và vùng chọn chưa đổi.
    CutAccepted,
}

/// Việc clipboard mà một phím của ô xin `UiApp` làm trên host (`UiApp::respond_text`). `Debug` chỉ in độ dài của chuỗi,
/// không in nội dung (luật L4 của `changes/U-CLIPBOARD.md`).
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum ClipboardRequest {
    /// Ghi chuỗi (vùng chọn) vào clipboard.
    Copy(String),
    /// Ghi chuỗi (vùng chọn) vào clipboard, rồi xoá vùng chọn **chỉ khi** đọc lại thấy đúng chuỗi đó
    /// ([`TextEvent::CutAccepted`]).
    Cut(String),
    /// Xin đọc clipboard cho ô này; câu trả lời tới ô như chữ đã chốt ([`TextEvent::Paste`]).
    Paste,
}

impl std::fmt::Debug for ClipboardRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Copy(text) => f.debug_struct("Copy").field("bytes", &text.len()).finish(),
            Self::Cut(text) => f.debug_struct("Cut").field("bytes", &text.len()).finish(),
            Self::Paste => f.write_str("Paste"),
        }
    }
}

/// Yêu cầu clipboard của phím `key` trên ô đang ở trạng thái `edit`, theo quy tắc chung của `TextInput` và `TextArea`:
/// đang có preedit thì không gì (dán là chèn, mà chèn huỷ preedit; chép, cắt bị bỏ cùng quy tắc); chép, cắt khi vùng chọn
/// rỗng, hay ô che chữ, thì không gì. Chỉ cấp phát khi có việc (chuỗi của vùng chọn).
pub(crate) fn clipboard_request(
    edit: &TextEditState,
    key: ClipboardKey,
) -> Option<ClipboardRequest> {
    if edit.preedit().is_some() || (edit.is_masked() && key != ClipboardKey::Paste) {
        return None;
    }
    let selected = edit.selected_text();
    match key {
        ClipboardKey::Paste => Some(ClipboardRequest::Paste),
        _ if selected.is_empty() => None,
        ClipboardKey::Copy => Some(ClipboardRequest::Copy(selected.to_owned())),
        ClipboardKey::Cut => Some(ClipboardRequest::Cut(selected.to_owned())),
    }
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
    /// Việc clipboard của phím (chép, cắt, dán), `UiApp` làm trên host.
    pub(crate) clipboard: Option<ClipboardRequest>,
}

impl<Msg> Response<Msg> {
    pub(crate) fn nothing() -> Self {
        Self {
            messages: Vec::new(),
            repaint: false,
            edited: false,
            clipboard: None,
        }
    }

    /// Chỉ một việc clipboard (không đổi state của ô).
    pub(crate) fn clipboard(request: Option<ClipboardRequest>) -> Self {
        Self {
            clipboard: request,
            ..Self::nothing()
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

/// Áp một đầu vào lên ô `id` (mô tả `spec`): đổi state qua setter `set_edit`, trả thông điệp. Chỗ **duy nhất** gọi
/// `on_change`, và chỉ khi chuỗi đã chốt đổi. Nhấn và kéo chuột chỉ đọc khung đã chốt của ô ([`TextFrames::hit`], không
/// đo chữ); mỗi lần chuỗi đã chốt đổi được ghi vào `frames` ([`TextFrames::record`], neo tại chỗ sửa) để lần nhấn tới
/// trước khung kế vẫn theo đúng chữ đang thấy.
///
/// Kéo chọn (Codex u8b-r5 #1): `drag` là ô mà lần nhấn nút chính đang giữ đã đặt con trỏ (điểm neo) thành công. Đây là
/// chỗ **duy nhất** bật nó: lần nhấn trúng khung đã chốt đặt `drag = Some(id)`, lần nhấn không đặt được con trỏ (không
/// có khung đã chốt) đặt `None`. Lần rê chỉ thành `SetCaret { select: true }` khi `drag` là chính ô này, nên lần nhấn bị
/// bỏ (vẽ lỗi) rồi vẽ phục hồi trước khi nhả không kéo chọn từ điểm neo cũ. `dispatch` tắt nó ở mỗi lần nhấn/nhả nút
/// chính và khi cửa sổ mất focus.
pub(crate) fn respond<Msg: Clone>(
    spec: &TextInput<Msg>,
    id: &WidgetId,
    runtime: &mut UiRuntime,
    frames: &mut TextFrames,
    drag: &mut Option<WidgetId>,
    event: TextEvent,
) -> Response<Msg> {
    let Some(mut edit) = runtime.state(id).and_then(|s| s.edit.clone()) else {
        return Response::nothing();
    };
    // Khung và `Splice` ở toạ độ của chữ đã vẽ (ô che: chuỗi che); lệnh ở toạ độ của chuỗi thật.
    let hit = |frames: &TextFrames, edit: &TextEditState, at: Point| {
        let byte = frames.hit(id, edit.shown().text(), at)?;
        Some(edit.real_byte(byte))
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
            _ => {
                if let Some(action) = clipboard_key(&key, modifiers) {
                    return Response::clipboard(clipboard_request(&edit, action));
                }
                command_for_key(&key, modifiers)
            }
        },
        TextEvent::Commit(text) => Some(EditCommand::Insert(text)),
        TextEvent::Paste(text) => Some(EditCommand::Paste(text)),
        TextEvent::CutAccepted => (!edit.selection().is_empty()).then_some(EditCommand::Delete),
        TextEvent::Preedit(preedit) => Some(EditCommand::SetPreedit(preedit)),
        TextEvent::ImeEnded => Some(EditCommand::ClearPreedit),
        TextEvent::Press { at, extend } => {
            let hit = hit(frames, &edit, at);
            *drag = hit.map(|_| id.clone());
            hit.map(|byte| EditCommand::SetCaret {
                byte,
                select: extend,
            })
        }
        TextEvent::Drag { at } => match drag {
            Some(armed) if armed == id => {
                hit(frames, &edit, at).map(|byte| EditCommand::SetCaret { byte, select: true })
            }
            _ => None,
        },
    };
    let Some(command) = command else {
        return Response::nothing();
    };
    let applied = command.clone();
    let outcome = edit.apply(command);
    let committed = outcome.text_changed.then(|| edit.text().to_owned());
    if outcome.text_changed
        && let Some(before) = runtime.state(id).and_then(|s| s.edit.as_ref())
    {
        // Chỉ lệnh sửa chữ đổi được chuỗi đã chốt; vùng bị thay lấy từ lệnh và được kiểm lại trên hai chuỗi.
        frames.record(id, edit_splice(&applied, &before.shown(), &edit.shown()));
    }
    let repaint = runtime.set_edit(id, Some(edit));
    Response {
        messages: committed
            .map(|text| spec.on_change.call(text))
            .into_iter()
            .collect(),
        repaint,
        edited: outcome.text_changed || outcome.caret_moved || outcome.preedit_changed,
        clipboard: None,
    }
}

// ---------------------------------------------------------------------------------------------
// Nhấp nháy
// ---------------------------------------------------------------------------------------------

/// Máy trạng thái của con trỏ: ô đang focus (`owner`), hẹn giờ nhấp nháy (cùng chu kỳ đã dùng để đặt nó) và pha hiện/ẩn.
/// Bất biến sau mỗi lần [`CaretBlink::sync`]: có hẹn **khi và chỉ khi** có ô đang focus, cửa sổ có focus, chu kỳ khác 0
/// và host nhận hẹn; hẹn đang chờ luôn được đặt theo **chu kỳ hiện tại** (theme đổi chu kỳ thì hẹn cũ bị huỷ và hẹn lại,
/// Codex u8b-r5 #3).
#[derive(Debug, Clone)]
pub(crate) struct CaretBlink {
    owner: Option<WidgetId>,
    timer: Option<TimerId>,
    /// Chu kỳ mà hẹn đang chờ (`timer`) được đặt theo; ghi ở `sync` khi nó xin hẹn. Chỉ có nghĩa khi `timer` là `Some`.
    period: Duration,
    visible: bool,
}

impl Default for CaretBlink {
    fn default() -> Self {
        Self {
            owner: None,
            timer: None,
            period: Duration::ZERO,
            visible: true,
        }
    }
}

/// Việc [`CaretBlink::sync`] yêu cầu người gọi làm.
#[derive(Debug, Default)]
pub(crate) struct BlinkSync {
    /// Hẹn cũ cần huỷ ở host (huỷ **trước** khi hẹn mới được tạo), qua đường huỷ duy nhất của hẹn nội bộ
    /// (`dispatch::UiTimers::cancel`, ghi nhận cả huỷ không được xác nhận).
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
    /// sổ, chu kỳ `period` và cờ `reset` (vừa có sửa chữ hay di chuyển con trỏ: về pha "hiện", hẹn lại từ đầu). Hàm
    /// chuyển **duy nhất** của hẹn nhấp nháy: hẹn đang chờ đặt theo chu kỳ khác `period` (theme đổi chu kỳ, kể cả từ
    /// dương sang dương khác, khi cùng ô giữ focus) được xử lý như `reset`: trả hẹn cũ để huỷ **trước** khi xin hẹn mới.
    pub(crate) fn sync(
        &mut self,
        focused: Option<WidgetId>,
        window_focused: bool,
        period: Duration,
        reset: bool,
    ) -> BlinkSync {
        let mut out = BlinkSync::default();
        let mut reset = reset;
        // Đổi chủ: con trỏ hiện lại ngay. Preedit của ô vừa mất focus đã rời ô ngay lúc focus đổi (`UiRuntime::set_focus`).
        if self.owner != focused {
            self.owner = focused;
            reset = true;
        }
        // Hẹn đang chờ theo chu kỳ cũ: hẹn lại theo chu kỳ mới.
        if self.timer.is_some() && self.period != period {
            reset = true;
        }
        let active = self.owner.is_some() && window_focused && !period.is_zero();
        if !active || reset {
            out.cancel = self.timer.take();
            out.repaint = !self.visible;
            self.visible = true;
        }
        out.schedule = active && self.timer.is_none();
        if out.schedule {
            self.period = period;
        }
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

    /// Chạy lại trên engine mới: hẹn của engine cũ đã mất (không huỷ ở host mới; hẹn đã huỷ chưa xác nhận do
    /// `dispatch::UiTimers::clear` bỏ).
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
/// khung đã vẽ (gọi `paint` trực tiếp, không qua `UiApp`) thì vẽ [`TextInput::display_value`] (chữ một dòng, cắt theo
/// `max_len`, đúng chữ của đường `UiApp`; chữ gợi ý cũng đã một dòng từ `TextInput::placeholder`) từ đầu vùng nội dung, không có con trỏ hay vùng chọn. Vô hiệu:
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
        let style = ctx.style.text_style(&theme.typography);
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
mod props;

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::new(Point::new(x, y), Size::new(w, h))
    }

    fn frame(caret: Rect, clip: Rect, bounds: Rect) -> TextFrame {
        TextFrame {
            style: TextStyle::new(14.0),
            generation: 0,
            origin: Point::new(0.0, 0.0),
            shown: String::new(),
            placeholder: false,
            stops: Arc::new(CaretStops::empty()),
            targets: None,
            committed_len: 0,
            scroll: 0.0,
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
        // Mất focus: huỷ hẹn, không hẹn.
        b.sync(Some(a), true, period, false);
        b.scheduled(Some(timer(3)));
        let out = b.sync(None, true, period, false);
        assert!(out.cancel.is_some() && !out.schedule);
    }

    /// Codex u8b-r5 #3: hẹn đang chờ nhớ chu kỳ của nó; chu kỳ đổi từ dương sang dương khác khi cùng ô giữ focus thì hẹn
    /// cũ bị trả để huỷ và hẹn mới được xin (một lần chuyển), không thì không đổi gì.
    #[test]
    fn a_new_positive_period_reschedules_the_pending_blink() {
        let (slow, fast) = (Duration::from_millis(800), Duration::from_millis(100));
        let a = WidgetId::root().positional_child(0);
        let mut b = CaretBlink::default();
        assert!(b.sync(Some(a.clone()), true, slow, false).schedule);
        b.scheduled(Some(timer(0)));
        assert!(
            !b.sync(Some(a.clone()), true, slow, false).schedule,
            "cùng chu kỳ: giữ hẹn"
        );
        let out = b.sync(Some(a.clone()), true, fast, false);
        assert_eq!(out.cancel, Some(timer(0)), "chu kỳ đổi: huỷ hẹn cũ");
        assert!(out.schedule, "rồi hẹn theo chu kỳ mới");
        b.scheduled(Some(timer(1)));
        assert!(!b.sync(Some(a.clone()), true, fast, false).schedule);
        // Đổi lại: cũng hẹn lại.
        let out = b.sync(Some(a), true, slow, false);
        assert_eq!(out.cancel, Some(timer(1)));
        assert!(out.schedule);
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

    /// Ranh giới grapheme một lượt cho đúng kết quả của phép tách cả chuỗi.
    #[test]
    fn grapheme_boundaries_match_the_whole_string_segmentation() {
        let long_marks = format!("a{}b", "\u{0301}".repeat(50));
        for text in [
            "",
            "a",
            "e\u{0302}\u{0301}x",
            "\u{1F1FB}\u{1F1F3}\u{1F1EF}",
            "x\u{1F468}\u{200D}\u{1F469}y",
            "a\r\nb",
            long_marks.as_str(),
        ] {
            let expected: Vec<usize> = (0..=text_index::grapheme_count(text))
                .map(|k| text_index::grapheme_to_byte(text, k).expect("trong chuỗi"))
                .collect();
            assert_eq!(grapheme_boundaries(text), expected, "{text:?}");
        }
    }

    fn stops(xs: &[f32]) -> CaretStops {
        CaretStops::from_parts((0..xs.len()).collect(), xs)
    }

    /// Codex r4 #5: tie-break đã công bố trên bảng có vị trí trùng (grapheme rộng 0): `[0, 7, 7, 14]` cho `abc`, tại
    /// x = 7 là ranh giới nhỏ nhất của dãy trùng (1), không phải 2; cách đều hai ranh giới: ranh giới trước.
    #[test]
    fn hit_test_prefers_the_smallest_boundary_of_equal_positions_and_the_earlier_on_ties() {
        let t = stops(&[0.0, 7.0, 7.0, 14.0]);
        assert_eq!(t.hit_test(7.0), 1, "dãy trùng: nhỏ nhất");
        assert_eq!(t.hit_test(6.9), 1);
        assert_eq!(t.hit_test(3.5), 0, "cách đều 0 và 7: trước");
        assert_eq!(t.hit_test(3.6), 1);
        assert_eq!(
            t.hit_test(10.5),
            1,
            "cách đều 7 (dãy 1..=2) và 14: trước, đầu dãy"
        );
        assert_eq!(t.hit_test(10.6), 3);
        assert_eq!(t.hit_test(-1.0), 0);
        assert_eq!(t.hit_test(f32::NAN), 0);
        assert_eq!(t.hit_test(99.0), 3);
        // Grapheme rộng 0 ở đầu: x = 0 là ranh giới 0.
        assert_eq!(stops(&[0.0, 0.0, 7.0]).hit_test(0.0), 0);
        // Chuỗi rỗng.
        assert_eq!(CaretStops::empty().hit_test(5.0), 0);
    }

    /// Hit-test trên bảng (tìm nhị phân) bằng phép quét tuyến tính: khoảng cách nhỏ nhất, chỉ số nhỏ nhất khi bằng (tức
    /// đầu dãy trùng và ranh giới trước khi cách đều), trên mọi bảng không giảm ngắn có giá trị trùng.
    #[test]
    fn hit_test_matches_a_linear_scan_on_tables_with_repeats() {
        let values = [0.0, 3.0, 7.0];
        for len in 1..=5 {
            let mut idx = vec![0usize; len];
            loop {
                let mut xs: Vec<f32> = idx.iter().map(|&i| values[i]).collect();
                xs.sort_by(f32::total_cmp);
                let t = stops(&xs);
                for k in -4..40 {
                    let x = k as f32 * 0.25;
                    if x > xs[len - 1] {
                        assert_eq!(t.hit_test(x), len - 1);
                        continue;
                    }
                    let mut best = 0;
                    for (i, v) in xs.iter().enumerate() {
                        if (x - v).abs() < (x - xs[best]).abs() {
                            best = i;
                        }
                    }
                    assert_eq!(t.hit_test(x), best, "{xs:?} @ {x}");
                }
                let mut d = 0;
                while d < len && idx[d] == values.len() - 1 {
                    idx[d] = 0;
                    d += 1;
                }
                if d == len {
                    break;
                }
                idx[d] += 1;
            }
        }
    }

    /// Bảng được làm sạch: không hữu hạn → giá trị trước, âm hay giảm → nâng lên, thiếu → giá trị cuối.
    /// Codex u8b-r6 #4: `MeasureCaret` (API công khai) không panic với `stops` sai; kết quả xác định theo rustdoc: rỗng.
    #[test]
    fn measure_caret_returns_nothing_for_invalid_stops_and_never_panics() {
        let style = TextStyle::new(14.0);
        let bad: [(&str, &[usize]); 8] = [
            ("é", &[0, 1, 2]),
            ("é", &[0, 1]),
            ("ab", &[1, 2]),
            ("ab", &[0, 1]),
            ("ab", &[0, 3]),
            ("ab", &[0, 2, 1, 2]),
            ("ab", &[0, 1, 1, 2]),
            ("ab", &[]),
        ];
        for (text, stops) in bad {
            assert_eq!(
                fixed().caret_positions(text, &style, stops),
                Vec::<f32>::new(),
                "{text:?} {stops:?}"
            );
        }
        assert_eq!(fixed().caret_positions("é", &style, &[0, 2]), [0.0, 7.0]);
        assert_eq!(fixed().caret_positions("", &style, &[0]), [0.0]);
        // Ranh giới ký tự giữa một grapheme vẫn được đo như đã cho.
        assert_eq!(
            fixed().caret_positions("e\u{301}", &style, &[0, 1, 3]),
            [0.0, 7.0, 14.0]
        );
    }

    #[test]
    fn caret_stops_are_finite_nonnegative_and_nondecreasing() {
        let t = CaretStops::from_parts(vec![0, 1, 2, 3, 4], &[-3.0, 5.0, f32::NAN, 2.0]);
        assert_eq!(t.xs, vec![0.0, 5.0, 5.0, 5.0, 5.0]);
        assert_eq!(t.x_at(0), 0.0);
        assert_eq!(t.x_at(1), 5.0);
        assert_eq!(t.width(), 5.0);
    }

    fn fixed() -> MeasureCaret<crate::layouts::FixedAdvanceMeasure> {
        MeasureCaret(crate::layouts::FixedAdvanceMeasure::new(0.5))
    }

    /// Bản đo bỏ khoảng trắng cuối chuỗi.
    struct Trimming<M>(M);

    impl<M: TextMeasure> TextMeasure for Trimming<M> {
        fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
            self.0.measure(text.trim_end(), style)
        }
    }

    /// Bản đo theo đoạn cho đúng bề rộng tiền tố (7 dp mỗi ký tự) tại mọi ranh giới, kể cả qua chỗ cắt đoạn (khoảng
    /// trắng, 32 grapheme liền) và với bản đo bỏ khoảng trắng cuối.
    #[test]
    fn segmented_measure_caret_matches_prefix_widths() {
        let style = TextStyle::new(14.0);
        let long = "x".repeat(70);
        let words = "Tiê\u{0301}ng Viê\u{0323}t  ab ".repeat(5);
        for text in [
            "",
            "ab ",
            "a  ",
            "e\u{0301}bc",
            long.as_str(),
            words.as_str(),
        ] {
            let expected: Vec<f32> = grapheme_boundaries(text)
                .iter()
                .map(|&b| text[..b].chars().count() as f32 * 7.0)
                .collect();
            let t = CaretStops::measure(&mut fixed(), text, &style);
            assert_eq!(t.xs, expected, "{text:?}");
            let mut trimming =
                MeasureCaret(Trimming(crate::layouts::FixedAdvanceMeasure::new(0.5)));
            let t = CaretStops::measure(&mut trimming, text, &style);
            assert_eq!(t.xs, expected, "bỏ khoảng trắng cuối: {text:?}");
        }
        let t = CaretStops::measure(&mut fixed(), "e\u{0301}bc", &style);
        assert_eq!(t.boundaries(), &[0, 3, 4, 5]);
        // "e" + dấu là một grapheme (2 ký tự = 14 dp): 6 dp gần 0, 8 dp gần 14 (byte 3).
        assert_eq!(t.hit_test(6.0), 0);
        assert_eq!(t.hit_test(8.0), 3);
    }

    /// Bản đo có mốc tab, cộng dồn như engine (cosmic-text): mỗi ký tự `self.0` dp, tab nhảy tới mốc kế tiếp (8 dấu cách)
    /// tính từ đầu chuỗi được đo.
    struct TabStops(f32);

    impl TextMeasure for TabStops {
        fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
            let stop = 8.0 * self.0;
            let width = text.chars().fold(0.0_f32, |x, c| match c {
                '\t' => x + (((x / stop).floor() + 1.0) * stop - x),
                _ => x + self.0,
            });
            Size::new(width, style.size)
        }
    }

    /// ui#67: bản đo theo đoạn đặt tab theo mốc tính từ đầu **chuỗi**, không từ đầu đoạn đo; gồm cột đúng bằng một mốc, nơi
    /// sai số cộng dồn của engine quyết định tab nhảy tới mốc nào.
    #[test]
    fn segmented_measure_caret_places_tabs_from_the_start_of_the_text() {
        let style = TextStyle::new(14.0);
        let aligned = "abcdefgh\tx\t".repeat(30);
        for advance in [7.0_f32, 7.3, 6.1, 8.7] {
            for text in [
                "\t",
                "\t\t",
                "a\tb",
                "ab cd\te f\tg",
                "abcdefgh\tz",
                "        \tz",
                "abcdefg\tz",
                "ệ\t\tviệt nam\tx",
                aligned.as_str(),
            ] {
                let expected: Vec<f32> = grapheme_boundaries(text)
                    .iter()
                    .map(|&b| TabStops(advance).measure(&text[..b], &style).width)
                    .collect();
                let mut cache = SegmentWidths::default();
                let mut cached = CachedMeasureCaret {
                    measure: TabStops(advance),
                    cache: &mut cache,
                    generation: 0,
                };
                for t in [
                    CaretStops::measure(&mut MeasureCaret(TabStops(advance)), text, &style),
                    CaretStops::measure(&mut cached, text, &style),
                    CaretStops::measure(&mut cached, text, &style),
                ] {
                    assert_eq!(t.xs.len(), expected.len());
                    for (got, want) in t.xs.iter().zip(&expected) {
                        assert!(
                            (got - want).abs() < 0.1,
                            "{advance} {text:?}: {got} khác {want}"
                        );
                    }
                }
            }
        }
    }

    /// Đếm lần đo của một `TextMeasure`.
    struct Counting(usize);

    impl TextMeasure for Counting {
        fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
            self.0 += 1;
            crate::layouts::FixedAdvanceMeasure::new(0.5).measure(text, style)
        }
    }

    /// Bản đo mặc định của `UiApp` nhớ bề rộng đoạn: đo lại chuỗi chỉ đo đoạn mới; đổi thế hệ chữ thì đo lại hết.
    #[test]
    fn cached_measure_caret_measures_only_new_segments() {
        let style = TextStyle::new(14.0);
        let text = "Tiê\u{0301}ng Viê\u{0323}t ".repeat(50);
        let mut cache = SegmentWidths::default();
        let run = |text: &str, generation: u64, cache: &mut SegmentWidths| {
            let mut m = CachedMeasureCaret {
                measure: Counting(0),
                cache,
                generation,
            };
            let t = CaretStops::measure(&mut m, text, &style);
            (t, m.measure.0)
        };
        let (first, n1) = run(&text, 0, &mut cache);
        assert!(n1 > 0 && n1 < 20, "hai đoạn khác nhau: {n1} lần đo");
        let (again, n2) = run(&text, 0, &mut cache);
        assert_eq!((again, n2), (first.clone(), 0), "đoạn đã nhớ: không đo");
        let edited = format!("{text}xyz");
        let (_, n3) = run(&edited, 0, &mut cache);
        assert!(n3 > 0 && n3 <= 4, "chỉ đoạn mới: {n3}");
        let (fresh, n4) = run(&text, 1, &mut cache);
        assert_eq!(fresh, first);
        assert_eq!(n4, n1, "thế hệ chữ đổi: đo lại");

        // Nhiều đoạn khác nhau hơn giới hạn: các đoạn của chuỗi vừa dựng được giữ trọn, nên gõ thêm ở cuối chỉ đo đoạn
        // mới; đoạn của chuỗi cũ không còn dùng bị bỏ (bộ nhớ có chặn).
        let many: String = (0..SEGMENT_CACHE_MAX + 100)
            .map(|i| format!("w{i} "))
            .collect();
        let (_, m1) = run(&many, 1, &mut cache);
        assert!(m1 > SEGMENT_CACHE_MAX, "{m1}");
        assert_eq!(
            cache.entries(),
            SEGMENT_CACHE_MAX + 100,
            "chỉ đoạn của `many`"
        );
        let (_, m2) = run(&format!("{many}z"), 1, &mut cache);
        assert!(m2 > 0 && m2 <= 2, "chỉ đoạn mới: {m2}");
        let (_, m3) = run(&format!("{many}zy"), 1, &mut cache);
        assert!(m3 > 0 && m3 <= 2, "chỉ đoạn mới: {m3}");
        assert!(
            cache.entries() <= SEGMENT_CACHE_MAX + 101,
            "{}",
            cache.entries()
        );
    }

    /// Khung của chữ đã vẽ `shown` (7 dp mỗi ký tự, gốc 0) của chuỗi đã chốt `committed`, với cấu trúc preedit `(vùng
    /// trong chữ đã vẽ, vùng bị che)`; tập đích dựng bằng chính [`hit_targets`].
    fn painted_frame(
        shown: &str,
        preedit: Option<(Range<usize>, Range<usize>)>,
        committed: &str,
    ) -> TextFrame {
        let style = TextStyle::new(14.0);
        let mut f = frame(
            rect(0.0, 0.0, 1.0, 17.5),
            rect(0.0, 0.0, 999.0, 30.0),
            rect(0.0, 0.0, 999.0, 30.0),
        );
        f.shown = shown.to_owned();
        f.stops = Arc::new(CaretStops::measure(&mut fixed(), shown, &style));
        f.targets = preedit.map(|(shown, replaced)| {
            Arc::new(hit_targets(
                &f.stops,
                committed,
                &PreeditSpan { shown, replaced },
            ))
        });
        f.committed_len = committed.len();
        f
    }

    /// Byte (chuỗi `current`) của lần nhấn tại hoành độ `x` (dp) của chữ đã vẽ.
    fn press_x(frames: &TextFrames, id: &WidgetId, current: &str, x: f32) -> Option<usize> {
        frames.hit(id, current, Point::new(x, 5.0))
    }

    /// Codex u8b-r7 #1: `abc`, chọn `b` (1..2), preedit U+0301: chữ đã vẽ `a\u{301}c` (ranh giới 0, 3, 4; 7 dp mỗi ký
    /// tự: 0, 14, 21), gạch chân phủ cả `a\u{301}` (0..14). Nhấn ở nửa trái gạch chân từng chọn ranh giới 0 của chữ đã
    /// vẽ rồi quy đổi thành byte 0, **ngoài** vùng IME đang thay. Nay: tập đích `(0, 1), (14, 2), (21, 3)`; byte 0 không
    /// thuộc tập nên không bao giờ là kết quả.
    #[test]
    fn a_press_on_a_preedit_merged_with_the_grapheme_before_stays_on_the_replaced_range() {
        let (frames, id) = painted_frame("a\u{301}c", Some((1..3, 1..2)), "abc").pipe(frames_of);
        let f = frames.get(&id).expect("khung");
        assert_eq!(f.targets(), (&[0.0, 14.0, 21.0][..], &[1, 2, 3][..]));
        let cases = [
            (f32::NAN, 1),
            (-5.0, 1),
            (0.0, 1),
            (2.0, 1),
            (6.9, 1),
            (7.0, 1),
            (7.1, 2),
            (14.0, 2),
            (17.5, 2),
            (17.6, 3),
            (99.0, 3),
        ];
        for (x, expected) in cases {
            assert_eq!(press_x(&frames, &id, "abc", x), Some(expected), "x = {x}");
        }
    }

    fn frames_of(f: TextFrame) -> (TextFrames, WidgetId) {
        let id = WidgetId::root().positional_child(0);
        let mut frames = TextFrames::default();
        frames.insert(id.clone(), f);
        (frames, id)
    }

    /// Byte (chuỗi hiện tại `current`) của lần nhấn tại ranh giới thứ `chars` ký tự của chữ đã vẽ.
    fn press(frames: &TextFrames, id: &WidgetId, current: &str, chars: usize) -> Option<usize> {
        frames.hit(id, current, Point::new(chars as f32 * 7.0 + 1.0, 5.0))
    }

    /// Codex r4 #2: chuỗi đã chốt `aaaa`, preedit `a` ở mọi vị trí `k` (khung hiện `aaaaa`): nhấn ngay sau preedit là `k`
    /// trên chuỗi đã chốt (ánh xạ tiền tố chung cũ cho `k + 1` khi `k < 4`); trước preedit giữ, sau dịch lùi 1.
    #[test]
    fn repeated_letters_around_a_preedit_map_through_the_structure() {
        for k in 0..=4 {
            let (frames, id) =
                painted_frame("aaaaa", Some((k..k + 1, k..k)), "aaaa").pipe(frames_of);
            for b in 0..=5 {
                let expected = if b <= k { b } else { b - 1 };
                assert_eq!(
                    press(&frames, &id, "aaaa", b),
                    Some(expected),
                    "preedit tại {k}, nhấn {b}"
                );
            }
        }
    }

    /// Preedit che vùng chọn (`bc` của `abcd` thay bằng `xyz`): trên preedit về đầu/cuối vùng bị che, gần hơn.
    #[test]
    fn a_preedit_over_a_selection_maps_to_the_ends_of_the_replaced_range() {
        let (frames, id) = painted_frame("axyzd", Some((1..4, 1..3)), "abcd").pipe(frames_of);
        let got: Vec<_> = (0..=5).map(|b| press(&frames, &id, "abcd", b)).collect();
        assert_eq!(got, [0, 1, 1, 3, 3, 4].map(Some));
        // Preedit trùng chữ xung quanh (`ab` chèn giữa `abab`).
        let (frames, id) = painted_frame("ababab", Some((2..4, 2..2)), "abab").pipe(frames_of);
        let got: Vec<_> = (0..=6).map(|b| press(&frames, &id, "abab", b)).collect();
        assert_eq!(got, [0, 1, 2, 2, 2, 3, 4].map(Some));
    }

    /// Codex u8b-r5 #2: "đầu gần hơn" của vùng bị thay theo **hoành độ**, không theo byte. `abcd`, chọn `bc` (1..3), bản
    /// đo 7 dp/ký tự. Preedit `界ab` (đã vẽ `a界abd`): ranh giới sau `界` (byte 4) cách đầu preedit 7 dp, cách cuối 14 dp
    /// → đầu (1); theo byte (3 so với 2) sẽ là cuối (3). Preedit `ab界` (đã vẽ `aab界d`): ranh giới trước `界` (byte 3)
    /// cách đầu 14 dp, cách cuối 7 dp → cuối (3); theo byte (2 so với 3) sẽ là đầu (1).
    #[test]
    fn a_press_on_a_preedit_goes_to_the_end_of_the_replaced_range_nearer_on_screen() {
        let (frames, id) = painted_frame("a界abd", Some((1..6, 1..3)), "abcd").pipe(frames_of);
        assert_eq!(
            frames.get(&id).map(|f| f.stops.boundaries().to_vec()),
            Some(vec![0, 1, 4, 5, 6, 7])
        );
        let got: Vec<_> = (0..=5).map(|c| press(&frames, &id, "abcd", c)).collect();
        assert_eq!(got, [0, 1, 1, 3, 3, 4].map(Some));
        let (frames, id) = painted_frame("aab界d", Some((1..6, 1..3)), "abcd").pipe(frames_of);
        let got: Vec<_> = (0..=5).map(|c| press(&frames, &id, "abcd", c)).collect();
        assert_eq!(got, [0, 1, 1, 3, 3, 4].map(Some));
        // Preedit `界a`, đã vẽ `a界ad` (hai đầu gạch chân ở 7 và 21 dp): cách đều (14 dp): đầu; theo byte (3 so với 1) sẽ
        // là cuối.
        let (frames, id) = painted_frame("a界ad", Some((1..5, 1..3)), "abcd").pipe(frames_of);
        let got: Vec<_> = (0..=4).map(|c| press(&frames, &id, "abcd", c)).collect();
        assert_eq!(got, [0, 1, 3, 3, 4].map(Some));
        assert_eq!(
            press_x(&frames, &id, "abcd", 14.0),
            Some(1),
            "cách đều: đầu"
        );
        // Codex u8b-r7 #1: **một** bước từ hoành độ ra byte. Tại 14,5 dp, ranh giới gần nhất của chữ đã vẽ là byte 4 (ở
        // 14 dp, giữa preedit); quy đổi nó (cách đều hai đầu) cho đầu (1), nhưng điểm nhấn gần cuối gạch chân hơn: 3.
        assert_eq!(press_x(&frames, &id, "abcd", 14.5), Some(3), "gần cuối hơn");
        assert_eq!(press_x(&frames, &id, "abcd", 13.5), Some(1), "gần đầu hơn");
    }

    /// Telex: `Tiếng ` đã chốt, preedit `việt` (NFD, dấu tổ hợp) ở cuối: sau preedit là cuối chuỗi đã chốt; trên preedit về
    /// đầu hay cuối gần hơn; mọi kết quả là ranh giới grapheme.
    #[test]
    fn a_telex_preedit_maps_to_its_insertion_point() {
        let committed = "Tiê\u{0301}ng ";
        let preedit = "vie\u{0302}\u{0323}t";
        let shown = format!("{committed}{preedit}");
        let at = committed.len();
        let (frames, id) =
            painted_frame(&shown, Some((at..shown.len(), at..at)), committed).pipe(frames_of);
        let chars = shown.chars().count();
        assert_eq!(press(&frames, &id, committed, chars), Some(at));
        assert_eq!(press(&frames, &id, committed, 7), Some(at), "đầu preedit");
        assert_eq!(press(&frames, &id, committed, 8), Some(at), "gần đầu");
        assert_eq!(
            press(&frames, &id, committed, chars - 1),
            Some(at),
            "gần cuối: cùng chỗ chèn"
        );
        for c in 0..=chars + 2 {
            let r = press(&frames, &id, committed, c).expect("có khung");
            assert_eq!(
                text_index::is_grapheme_boundary(committed, r),
                Ok(true),
                "{c}"
            );
        }
    }

    /// Vùng bị thay lấy từ lệnh (không từ tiền tố chung), kể cả với chữ lặp; lần sửa không khớp vùng đó thì `None`.
    #[test]
    fn splices_come_from_the_command_and_are_checked() {
        let at = |text: &str, caret: usize, anchor: usize| {
            let mut e = TextEditState::new(text);
            e.apply(EditCommand::SetCaret {
                byte: anchor,
                select: false,
            });
            e.apply(EditCommand::SetCaret {
                byte: caret,
                select: true,
            });
            e
        };
        let splice = |command: EditCommand, before: &TextEditState| {
            let mut after = before.clone();
            after.apply(command.clone());
            let range = replaced_range(&command, before, after.text().len());
            Splice::replacing(before.text(), after.text(), range).expect("khớp")
        };
        // Chèn `a` ở byte 2 của `aaaa` (tiền tố chung là 4: đoán theo nó sẽ đặt lần sửa ở cuối).
        let ins = splice(EditCommand::Insert("a".into()), &at("aaaa", 2, 2));
        assert_eq!((ins.start, ins.end_before, ins.end_after), (2, 2, 3));
        assert_eq!(
            (0..=4).map(|p| ins.map(p)).collect::<Vec<_>>(),
            [0, 1, 2, 4, 5]
        );
        // Xoá lùi ở byte 2 của `aaaa`.
        let del = splice(EditCommand::Backspace, &at("aaaa", 2, 2));
        assert_eq!((del.start, del.end_before, del.end_after), (1, 2, 1));
        assert_eq!(
            (0..=4).map(|p| del.map(p)).collect::<Vec<_>>(),
            [0, 1, 1, 2, 3]
        );
        // Xoá tới ở byte 1 của `abab`.
        let fwd = splice(EditCommand::Delete, &at("abab", 1, 1));
        assert_eq!((fwd.start, fwd.end_before, fwd.end_after), (1, 2, 1));
        // Thay vùng chọn `xb` bằng `yyb`: cả vùng chọn bị thay (dù `b` cuối trùng).
        let mut sel = at("axbc", 3, 1);
        let rep = splice(EditCommand::Insert("yyb".into()), &sel);
        assert_eq!((rep.start, rep.end_before, rep.end_after), (1, 3, 4));
        assert_eq!(rep.map(2), 1, "giữa vùng bị thay: về đầu nó");
        assert_eq!(rep.map_len(4), 5);
        // Xoá vùng chọn.
        sel = at("axbc", 1, 3);
        let cut = splice(EditCommand::Backspace, &sel);
        assert_eq!((cut.start, cut.end_before, cut.end_after), (1, 3, 1));
        // Không khớp: không đoán.
        assert_eq!(Splice::replacing("abcd", "xbcd", 1..2), None);
        assert_eq!(Splice::replacing("ab", "abc", 3..3), None);
    }

    /// Chữ vừa gõ trước khung kế, chữ lặp: khung `aaaa`, chèn `a` ở byte 2: nhấn trên chữ đã vẽ theo đúng chữ đó.
    #[test]
    fn a_press_on_a_stale_frame_follows_the_recorded_edits() {
        let (mut frames, id) = painted_frame("aaaa", None, "aaaa").pipe(frames_of);
        frames.record(&id, Splice::replacing("aaaa", "aaaaa", 2..2));
        let got: Vec<_> = (0..=4).map(|b| press(&frames, &id, "aaaaa", b)).collect();
        assert_eq!(got, [0, 1, 2, 4, 5].map(Some));
        // Độ dài suy ra không khớp chuỗi hiện tại: bỏ (không đoán).
        assert_eq!(press(&frames, &id, "aaaaaa", 1), None);
        // Quá nhiều lần sửa: bỏ tới khung kế.
        for _ in 0..MAX_SPLICES {
            frames.record(&id, Splice::replacing("a", "a", 0..0));
        }
        assert_eq!(press(&frames, &id, "aaaaa", 1), None);
        // Lần sửa không khớp lệnh: bỏ tới khung kế.
        let (mut frames, id) = painted_frame("aaaa", None, "aaaa").pipe(frames_of);
        frames.record(&id, None);
        assert_eq!(press(&frames, &id, "aaaa", 1), None);
        // Chưa có khung: bỏ.
        assert_eq!(
            TextFrames::default().hit(&id, "a", Point::new(0.0, 0.0)),
            None
        );
    }

    /// Gọi `f(self)` (đọc thẳng hàng trong test).
    trait Pipe: Sized {
        fn pipe<R>(self, f: impl FnOnce(Self) -> R) -> R {
            f(self)
        }
    }

    impl<T> Pipe for T {}

    /// Luật L4 của U-CLIPBOARD: `Debug` của yêu cầu clipboard (và của `Response` chứa nó) không in nội dung.
    #[test]
    fn clipboard_requests_never_print_their_text() {
        let secret = "mật-khẩu-123";
        for request in [
            ClipboardRequest::Copy(secret.to_owned()),
            ClipboardRequest::Cut(secret.to_owned()),
        ] {
            let shown = format!("{request:?}");
            assert!(!shown.contains(secret), "{shown}");
            assert!(shown.contains(&secret.len().to_string()), "{shown}");
        }
        assert_eq!(format!("{:?}", ClipboardRequest::Paste), "Paste");
    }
}
