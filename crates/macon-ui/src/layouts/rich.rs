//! Dàn chữ nhiều kiểu (`RichText`): đo từng đoạn, ngắt dòng cả đoạn văn như một dòng chữ, tra chỗ của con trỏ và vùng chọn.
//!
//! [`RichShape`] là phần không phụ thuộc bề rộng (các mảnh cùng kiểu và bảng vị trí con trỏ của mỗi đoạn văn); [`RichLayout`]
//! là phép ngắt dòng của nó ở một bề rộng. Layout dựng cả hai và giữ ở `LayoutNode::rich`; vẽ và hit-test chỉ tra, không đo.
//!
//! Engine chưa đặt được họ phông theo khoảng trong một `TextPrimitive`, nên mỗi mảnh cùng kiểu là một lệnh vẽ và được đo riêng.
//!
//! Tung độ và hoành độ ở đây tính từ góc trên trái của vùng nội dung.

use std::ops::Range;
use std::sync::Arc;

use crate::components::kinds::rich_text::RichText;
use crate::components::kinds::text_area::Wrap;
use crate::engine::geometry::{Point, Rect, Size};
use crate::engine::text::{FontFamily, TextStyle};
use crate::host::TextMeasure;
use crate::layouts::caret::{CaretStops, MeasureCaret, grapheme_boundaries, nearest, wrap_lines};
use crate::layouts::line_height;

/// Nguồn số đo chữ của một lần layout: cỡ hộp chữ ([`TextMeasure`]) và vị trí con trỏ trên một dòng.
pub(crate) trait LayoutText: TextMeasure {
    /// Bảng vị trí con trỏ của `text` dàn trên một dòng theo `style`.
    fn caret_stops(&mut self, text: &str, style: &TextStyle) -> CaretStops;
}

/// [`LayoutText`] chỉ từ một [`TextMeasure`] (đường `layout` công khai).
pub(crate) struct PlainText<'a>(pub(crate) &'a mut dyn TextMeasure);

impl TextMeasure for PlainText<'_> {
    fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
        self.0.measure(text, style)
    }
}

impl LayoutText for PlainText<'_> {
    fn caret_stops(&mut self, text: &str, style: &TextStyle) -> CaretStops {
        let mut metrics = MeasureCaret(PlainText(&mut *self.0));
        CaretStops::measure(&mut metrics, text, style)
    }
}

/// Một mảnh của đoạn văn: cùng kiểu, hoặc đúng một tab (chỉ chiếm chỗ, không vẽ).
#[derive(Debug, Clone, PartialEq)]
struct Piece {
    /// Khoảng byte trong đoạn văn; ranh giới grapheme của nó.
    range: Range<usize>,
    /// Chỉ số trong `RichText::runs`.
    run: usize,
    style: TextStyle,
    tab: bool,
}

/// Phần của một đoạn (`RichText::runs`) nằm trong một đoạn văn, chưa dời tới ranh giới grapheme.
#[derive(Debug, Clone, PartialEq)]
struct Span {
    /// Khoảng byte trong đoạn văn.
    range: Range<usize>,
    /// Chỉ số trong `RichText::runs`.
    run: usize,
    style: TextStyle,
}

/// Một đoạn văn (giữa hai `\n`).
#[derive(Debug, Clone, PartialEq)]
struct Para {
    /// Khoảng byte trong cả chữ, không gồm `\n`.
    range: Range<usize>,
    /// Cùng chữ và cùng `spans` thì cùng `pieces` và `stops`: khung sau so hai thứ này, không tách grapheme lại.
    spans: Vec<Span>,
    pieces: Arc<[Piece]>,
    /// Vị trí con trỏ của cả đoạn văn trên một dòng.
    stops: Arc<CaretStops>,
}

/// Chữ đã đo, chưa ngắt dòng.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RichShape {
    text: Arc<str>,
    paras: Vec<Para>,
    line_height: f32,
}

/// Các đoạn của `spec` chạm đoạn văn `range`.
fn spans(spec: &RichText, range: &Range<usize>, style: &impl Fn(usize) -> TextStyle) -> Vec<Span> {
    let first = spec
        .runs
        .partition_point(|run| run.range.end <= range.start);
    let runs = spec.runs.iter().enumerate().skip(first);
    runs.take_while(|(_, run)| run.range.start < range.end)
        .map(|(at, run)| Span {
            range: run.range.start.max(range.start) - range.start
                ..run.range.end.min(range.end) - range.start,
            run: at,
            style: style(at),
        })
        .collect()
}

/// Các mảnh của đoạn văn `text`: chia theo `spans`, đầu mảnh dời tới ranh giới grapheme (chữ cái giữ kiểu của ký tự đầu
/// nó), mỗi tab một mảnh.
fn pieces(text: &str, spans: &[Span]) -> Vec<Piece> {
    let bounds = grapheme_boundaries(text);
    let snap = |byte: usize| bounds[bounds.partition_point(|&b| b < byte)];
    let mut out: Vec<Piece> = Vec::new();
    for span in spans {
        let (start, end) = (snap(span.range.start), snap(span.range.end));
        let mut push = |range: Range<usize>, tab: bool| {
            if !range.is_empty() {
                out.push(Piece {
                    range,
                    run: span.run,
                    style: span.style,
                    tab,
                });
            }
        };
        let mut from = start;
        for (at, _) in text[start..end].match_indices('\t') {
            push(from..start + at, false);
            push(start + at..start + at + 1, true);
            from = start + at + 1;
        }
        push(from..end, false);
    }
    out
}

/// Bảng con trỏ của một đoạn văn: bảng của các mảnh nối tiếp nhau.
fn join_stops(text: &str, pieces: &[Piece], metrics: &mut dyn LayoutText) -> CaretStops {
    let (mut bytes, mut xs) = (vec![0], vec![0.0]);
    let mut x = 0.0;
    for piece in pieces {
        let stops = metrics.caret_stops(&text[piece.range.clone()], &piece.style);
        for (&b, &dx) in stops.bytes().iter().zip(stops.xs()).skip(1) {
            bytes.push(piece.range.start + b);
            xs.push(x + dx);
        }
        x += stops.width();
    }
    CaretStops::from_parts(bytes, &xs)
}

impl RichShape {
    /// Đo `spec` với kiểu gốc `base` và phông `mono` của mã. Đoạn văn trùng với đoạn văn cùng chỗ của `previous` (khung trước,
    /// cùng thế hệ chữ và tỉ lệ) dùng lại bảng của nó; không đổi gì thì trả chính `previous`.
    pub(crate) fn measure(
        spec: &RichText,
        base: &TextStyle,
        mono: FontFamily,
        metrics: &mut dyn LayoutText,
        previous: Option<&Arc<Self>>,
    ) -> Arc<Self> {
        let style = |run: usize| {
            let look = spec.runs[run].look;
            let mut style = base.with_style(look.slant(base.style));
            if let Some(weight) = look.weight {
                style = style.with_weight(weight);
            }
            if look.code {
                style = style.with_family(mono);
            }
            style
        };
        let line_height = line_height(base);
        let mut start = 0;
        let mut unchanged = true;
        let paras: Vec<Para> = spec
            .text
            .split('\n')
            .enumerate()
            .map(|(i, text)| {
                let range = start..start + text.len();
                start = range.end + 1;
                let spans = spans(spec, &range, &style);
                let old = previous.and_then(|old| {
                    let para = old.paras.get(i)?;
                    (old.text[para.range.clone()] == *text && para.spans == spans).then_some(para)
                });
                unchanged &= old.is_some();
                let (pieces, stops) = match old {
                    Some(old) => (old.pieces.clone(), old.stops.clone()),
                    None => {
                        let pieces = pieces(text, &spans);
                        let stops = join_stops(text, &pieces, metrics);
                        (pieces.into(), Arc::new(stops))
                    }
                };
                Para {
                    range,
                    spans,
                    pieces,
                    stops,
                }
            })
            .collect();
        match previous {
            Some(old)
                if unchanged
                    && old.paras.len() == paras.len()
                    && old.line_height == line_height =>
            {
                old.clone()
            }
            _ => Arc::new(Self {
                text: spec.text.clone(),
                paras,
                line_height,
            }),
        }
    }

    /// Cỡ khi chỉ ngắt ở `\n`.
    pub(crate) fn natural(&self) -> Size {
        let width = self.paras.iter().map(|para| para.stops.width());
        Size::new(
            width.fold(0.0, f32::max),
            self.paras.len() as f32 * self.line_height,
        )
    }
}

/// Một dòng đã ngắt: khoảng byte (cục bộ) của đoạn văn `para`.
#[derive(Debug, Clone, PartialEq)]
struct Line {
    para: usize,
    range: Range<usize>,
}

/// Chữ đã ngắt dòng.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RichLayout {
    shape: Arc<RichShape>,
    width: Option<f32>,
    lines: Vec<Line>,
}

/// Chỗ của một điểm trên chữ (byte của cả chữ).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Hit {
    /// Khe giữa hai chữ cái gần điểm nhất.
    pub(crate) caret: usize,
    /// Chữ cái nằm dưới điểm (đầu của nó); dưới dòng cuối là chữ cái cuối.
    pub(crate) cell: usize,
}

/// Một lệnh vẽ chữ: `text` cùng kiểu, góc trên trái ở `origin`.
pub(crate) struct Fragment<'a> {
    pub(crate) origin: Point,
    pub(crate) text: &'a str,
    pub(crate) style: TextStyle,
    /// Chỉ số trong `RichText::runs`.
    pub(crate) run: usize,
}

impl RichLayout {
    /// Ngắt dòng `shape` ở bề rộng `width` (`None`: chỉ ngắt ở `\n`); trả chính `previous` khi không có gì đổi.
    pub(crate) fn new(
        shape: Arc<RichShape>,
        width: Option<f32>,
        previous: Option<&Arc<Self>>,
    ) -> Arc<Self> {
        if let Some(old) = previous
            && Arc::ptr_eq(&old.shape, &shape)
            && old.width == width
        {
            return old.clone();
        }
        let mut lines = Vec::with_capacity(shape.paras.len());
        for (at, para) in shape.paras.iter().enumerate() {
            let text = &shape.text[para.range.clone()];
            // Vùng rộng 0 vẫn ngắt được: mỗi dòng một chữ cái (`wrap_lines` coi 0 là không ngắt).
            let width = width.map(|w| w.max(f32::MIN_POSITIVE));
            let starts = wrap_lines(text, &para.stops, Wrap::Word, width);
            for (i, &start) in starts.iter().enumerate() {
                let end = starts.get(i + 1).copied().unwrap_or(text.len());
                lines.push(Line {
                    para: at,
                    range: start..end,
                });
            }
        }
        Arc::new(Self {
            shape,
            width,
            lines,
        })
    }

    pub(crate) fn shape(&self) -> &Arc<RichShape> {
        &self.shape
    }

    /// Cả chữ, `\n` là ngắt dòng.
    pub(crate) fn text(&self) -> &Arc<str> {
        &self.shape.text
    }

    pub(crate) fn height(&self) -> f32 {
        self.lines.len() as f32 * self.shape.line_height
    }

    /// Các dòng chạm khoảng tung độ `[top, bottom]`.
    pub(crate) fn lines_between(&self, top: f32, bottom: f32) -> Range<usize> {
        let height = self.shape.line_height;
        if height <= 0.0 {
            return 0..0;
        }
        // `as usize` bão hoà: âm và NaN thành 0.
        let first = ((top / height).floor() as usize).min(self.lines.len());
        let last = ((bottom / height).ceil() as usize).clamp(first, self.lines.len());
        first..last
    }

    fn para(&self, line: &Line) -> &Para {
        &self.shape.paras[line.para]
    }

    /// Khe chữ gần `at` nhất và chữ cái dưới nó. Trên dòng đầu là đầu chữ, dưới dòng cuối là cuối chữ.
    pub(crate) fn hit(&self, at: Point) -> Hit {
        let end = self.shape.text.len();
        let height = self.shape.line_height;
        // Chữ luôn có ít nhất một dòng.
        let last = self.lines.len() - 1;
        let row = (at.y / height).floor();
        if row.is_nan() || row < 0.0 {
            return Hit { caret: 0, cell: 0 };
        }
        let below = row > last as f32;
        let line = &self.lines[(row as usize).min(last)];
        let para = self.para(line);
        let (bytes, xs) = (para.stops.bytes(), para.stops.xs());
        let from = bytes.partition_point(|&b| b < line.range.start);
        let to = bytes.partition_point(|&b| b <= line.range.end);
        let (bytes, xs) = (&bytes[from..to], &xs[from..to]);
        let x = at.x + xs[0];
        let caret = para.range.start + bytes[nearest(xs, x)];
        // Chữ cái cuối cùng bắt đầu ở hoặc trước `x`; khe cuối dòng không phải chữ cái (trừ dòng rỗng).
        let cells = xs.len().saturating_sub(1).max(1);
        let cell = if below {
            cells - 1
        } else {
            xs[..cells].partition_point(|&stop| stop <= x).max(1) - 1
        };
        Hit {
            caret: if below { end } else { caret },
            cell: para.range.start + bytes[cell],
        }
    }

    fn para_of(&self, byte: usize) -> &Para {
        let paras = &self.shape.paras;
        let at = paras.partition_point(|para| para.range.end < byte);
        &paras[at.min(paras.len() - 1)]
    }

    /// Đoạn văn chứa `byte`.
    pub(crate) fn para_at(&self, byte: usize) -> Range<usize> {
        self.para_of(byte).range.clone()
    }

    /// Ranh giới grapheme của đoạn văn chứa `byte`, tính từ đầu đoạn văn đó (gồm 0 và độ dài của nó).
    pub(crate) fn letters(&self, byte: usize) -> &[usize] {
        self.para_of(byte).stops.bytes()
    }

    /// Vùng chọn `range` trên dòng `row`; `None` nếu dòng không có gì được chọn. Ngắt dòng `\n` được chọn thêm một vạch hẹp ở
    /// cuối dòng, để dòng trống trong vùng chọn vẫn thấy được.
    pub(crate) fn selection(&self, row: usize, range: &Range<usize>) -> Option<Rect> {
        let line = self.lines.get(row)?;
        let para = self.para(line);
        let at = para.range.start;
        let (start, end) = (at + line.range.start, at + line.range.end);
        let from = range.start.max(start);
        let to = range.end.min(end);
        let hard_break =
            line.range.end == para.range.len() && line.para + 1 < self.shape.paras.len();
        let breaks = hard_break && range.start <= end && range.end > end;
        if from > to || (from == to && !breaks) {
            return None;
        }
        let height = self.shape.line_height;
        let base = para.stops.x_at(line.range.start);
        let left = para.stops.x_at(from - at) - base;
        let nub = if breaks { height / 4.0 } else { 0.0 };
        let mut right = para.stops.x_at(to - at) - base + nub;
        if let Some(width) = self.width {
            // Khoảng trắng treo ở cuối dòng không tô ra ngoài chữ.
            right = right.min(width).max(left);
        }
        Some(Rect::new(
            Point::new(left, row as f32 * height),
            Size::new(right - left, height),
        ))
    }

    /// Các mảnh chữ của dòng `row`, trái sang phải.
    pub(crate) fn fragments(&self, row: usize) -> impl Iterator<Item = Fragment<'_>> {
        let line = &self.lines[row];
        let para = self.para(line);
        let text = &self.shape.text[para.range.clone()];
        let base = para.stops.x_at(line.range.start);
        let y = row as f32 * self.shape.line_height;
        let first = para
            .pieces
            .partition_point(|piece| piece.range.end <= line.range.start);
        para.pieces[first..]
            .iter()
            .take_while(|piece| piece.range.start < line.range.end)
            .filter(|piece| !piece.tab)
            .map(move |piece| {
                let from = piece.range.start.max(line.range.start);
                let to = piece.range.end.min(line.range.end);
                Fragment {
                    origin: Point::new(para.stops.x_at(from) - base, y),
                    text: &text[from..to],
                    style: piece.style,
                    run: piece.run,
                }
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::kinds::rich_text::TextRun;
    use crate::layouts::FixedAdvanceMeasure;

    /// Đếm số lần hỏi bảng con trỏ.
    struct Counting(usize);

    impl TextMeasure for Counting {
        fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
            FixedAdvanceMeasure::default().measure(text, style)
        }
    }

    impl LayoutText for Counting {
        fn caret_stops(&mut self, text: &str, style: &TextStyle) -> CaretStops {
            self.0 += 1;
            PlainText(&mut FixedAdvanceMeasure::default()).caret_stops(text, style)
        }
    }

    /// Cỡ 10: mỗi ký tự 5 dp, dòng 12,5 dp.
    fn shape(
        spec: &RichText,
        old: Option<&Arc<RichShape>>,
        count: &mut Counting,
    ) -> Arc<RichShape> {
        RichShape::measure(
            spec,
            &TextStyle::new(10.0),
            FontFamily::Monospace,
            count,
            old,
        )
    }

    fn lay(spec: &RichText, width: Option<f32>) -> Arc<RichLayout> {
        RichLayout::new(shape(spec, None, &mut Counting(0)), width, None)
    }

    fn lines(layout: &RichLayout) -> Vec<&str> {
        let text = layout.text();
        let of = |line: &Line| {
            let at = layout.para(line).range.start;
            &text[at + line.range.start..at + line.range.end]
        };
        layout.lines.iter().map(of).collect()
    }

    #[test]
    fn only_a_changed_paragraph_is_measured_again() {
        let mut count = Counting(0);
        let old = shape(&RichText::new(["một\nhai"]), None, &mut count);
        assert_eq!(count.0, 2);
        let new = shape(&RichText::new(["một\nhai ba"]), Some(&old), &mut count);
        assert_eq!(count.0, 3);
        assert!(Arc::ptr_eq(&old.paras[0].stops, &new.paras[0].stops));
        let same = shape(&RichText::new(["một\nhai ba"]), Some(&new), &mut count);
        assert_eq!(count.0, 3);
        assert!(Arc::ptr_eq(&same, &new));
    }

    #[test]
    fn a_new_style_or_a_removed_paragraph_is_a_new_shape() {
        let mut count = Counting(0);
        let old = shape(&RichText::new(["a\nb"]), None, &mut count);
        let fewer = shape(&RichText::new(["a"]), Some(&old), &mut count);
        assert_eq!((fewer.paras.len(), count.0), (1, 2));
        let bold = RichText::new([TextRun::new("a\nb").bold()]);
        assert!(!Arc::ptr_eq(&shape(&bold, Some(&old), &mut count), &old));
        assert_eq!(count.0, 4);
    }

    #[test]
    fn the_same_width_keeps_the_same_layout() {
        let spec = RichText::new(["ab cd"]);
        let old = lay(&spec, Some(12.0));
        let again = RichLayout::new(old.shape().clone(), Some(12.0), Some(&old));
        assert!(Arc::ptr_eq(&old, &again));
        let wide = RichLayout::new(old.shape().clone(), None, Some(&old));
        assert_eq!((lines(&old).len(), lines(&wide).len()), (2, 1));
    }

    #[test]
    fn a_word_longer_than_the_line_is_cut_and_no_width_is_too_small() {
        let spec = RichText::new(["abcde"]);
        assert_eq!(lines(&lay(&spec, Some(10.0))), ["ab", "cd", "e"]);
        assert_eq!(lines(&lay(&spec, Some(0.0))).len(), 5);
    }

    #[test]
    fn a_point_finds_the_gap_and_the_letter() {
        let layout = lay(&RichText::new(["ab cd"]), Some(12.0));
        let hit = |x: f32, y: f32| {
            let hit = layout.hit(Point::new(x, y));
            (hit.caret, hit.cell)
        };
        assert_eq!(hit(0.0, 1.0), (0, 0));
        assert_eq!(hit(4.0, 1.0), (1, 0));
        assert_eq!(hit(6.0, 1.0), (1, 1));
        // Dòng hai bắt đầu ở byte 3.
        assert_eq!(hit(1.0, 13.0), (3, 3));
        assert_eq!(hit(99.0, 13.0), (5, 4));
        assert_eq!(hit(1.0, -1.0), (0, 0));
        // Dưới dòng cuối: cuối chữ và chữ cái cuối, dù hoành độ ở đầu dòng.
        assert_eq!(hit(1.0, 99.0), (5, 4));
        assert_eq!(hit(f32::NAN, f32::NAN), (0, 0));
    }

    #[test]
    fn a_selected_line_break_shows_on_an_empty_line() {
        let layout = lay(&RichText::new(["a\n\nb"]), None);
        let width = |row, range: Range<usize>| layout.selection(row, &range).map(|r| r.size.width);
        assert_eq!(width(0, 0..1), Some(5.0));
        assert_eq!(width(0, 0..2), Some(5.0 + 12.5 / 4.0));
        assert_eq!(width(1, 0..3), Some(12.5 / 4.0));
        assert_eq!(width(1, 0..2), None);
        assert_eq!(width(2, 0..3), None);
        assert_eq!(width(2, 0..4), Some(5.0));
    }

    #[test]
    fn paragraphs_are_found_by_any_byte_of_them() {
        let layout = lay(&RichText::new(["ab\n\ncd"]), None);
        let at = |byte| layout.para_at(byte);
        assert_eq!(
            [at(0), at(2), at(3), at(4), at(6)],
            [0..2, 0..2, 3..3, 4..6, 4..6]
        );
    }

    #[test]
    fn lines_between_covers_partly_visible_lines_only() {
        let layout = lay(&RichText::new(["a\nb\nc\nd"]), None);
        assert_eq!(layout.lines_between(13.0, 26.0), 1..3);
        assert_eq!(layout.lines_between(-5.0, 1000.0), 0..4);
        assert_eq!(layout.lines_between(500.0, 600.0), 4..4);
    }
}
