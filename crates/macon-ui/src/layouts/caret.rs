//! Đo vị trí con trỏ trên một dòng chữ ([`CaretStops`], [`MeasureCaret`]) và ngắt dòng mềm ([`wrap_lines`]): dùng chung cho ô nhập,
//! ô nhiều dòng, hàng danh sách (`crate::widgets`) và chữ nhiều kiểu ([`rich`](super::rich)).
//!
//! Đường dẫn công khai của [`MeasureCaret`] là `macon_ui::widgets::text_input::MeasureCaret`.

use std::collections::HashMap;
use std::ops::Range;

use crate::components::kinds::text_area::Wrap;
use crate::engine::text::TextStyle;
use crate::engine::text_index;
use crate::host::{CaretMetrics, TextMeasure};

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
    pub(crate) fn from_parts(bytes: Vec<usize>, raw: &[f32]) -> Self {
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
    /// (`TextFrame::targets`); hàm này chỉ còn để kiểm quy tắc trên bảng của một chuỗi.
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
    pub(crate) fn entries(&self) -> usize {
        self.styles.iter().map(|(_, m)| m.len()).sum()
    }
}

/// Đoạn → hoành độ con trỏ tương đối tại các ranh giới bên trong đoạn (một kiểu chữ).
type SegmentMap = HashMap<String, Box<[f32]>>;

/// Số đoạn được nhớ mà không cần bỏ (mỗi đoạn ≤ 32 grapheme).
pub(crate) const SEGMENT_CACHE_MAX: usize = 16_384;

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
    let mut s = 0;
    while let Some(brk) = next_break(text, stops, s, wrap, w) {
        starts.push(stops.bytes()[brk]);
        s = brk;
    }
    starts
}

/// Chỗ ngắt mềm (chỉ số ranh giới của bảng, `> s`) của dòng bắt đầu ở ranh giới thứ `s` của `text`; `None`: phần còn lại nằm
/// trọn trên dòng này. `w` hữu hạn, dương.
pub(crate) fn next_break(
    text: &str,
    stops: &CaretStops,
    s: usize,
    wrap: Wrap,
    w: f32,
) -> Option<usize> {
    let (bytes, xs) = (stops.bytes(), stops.xs());
    let last = bytes.len() - 1;
    let base = xs[s];
    if xs[last] - base <= w {
        return None;
    }
    let brk = match wrap {
        Wrap::None => return None,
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
            // Không có: phần còn lại chỉ thêm khoảng trắng treo, không ngắt nữa.
            chosen?
        }
    };
    // Ngắt ngay sau grapheme cuối (một grapheme quá rộng ở cuối đoạn): không có dòng rỗng sau nó.
    (brk < last).then_some(brk)
}

/// Ranh giới xa nhất `j > s` mà `xs[j] - base ≤ w`, ít nhất `s + 1`.
fn anywhere_break(xs: &[f32], s: usize, base: f32, w: f32) -> usize {
    let fit = xs[s + 1..].partition_point(|&x| x - base <= w);
    s + fit.max(1)
}
