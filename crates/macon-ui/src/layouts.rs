//! Layout cấp cao dựng trên layout của engine (Split, Dock, Responsive...).
//!
//! Hiện có (experimental): trait đo chữ [`TextMeasure`] và bản đo giả xác định [`FixedAdvanceMeasure`] để
//! test layout không cần font hay GPU. Chưa có thuật toán layout (U3).

use crate::engine::geometry::Size;
use crate::engine::text::{MAX_FONT_DP, TextStyle};

/// Hệ số chiều cao dòng so với cỡ chữ; khớp hằng nội bộ của engine (`text/style.rs`).
const LINE_HEIGHT_FACTOR: f32 = 1.25;

/// Experimental: Đo kích thước (dp) của chữ. Layout chỉ phụ thuộc trait này để test được không cần
/// font: bản thật bọc `TextSystem::measure`/`Context::measure_text` của engine, bản test dùng
/// [`FixedAdvanceMeasure`].
pub trait TextMeasure {
    /// Kích thước của `text` khi dàn theo `style` (theo `style.max_width` nếu có).
    fn measure(&mut self, text: &str, style: &TextStyle) -> Size;
}

/// Experimental: Bản đo giả xác định, không cần font: mỗi `char` rộng `advance_em * cỡ chữ`, dòng cao
/// `1.25 * cỡ chữ` (như engine); chữ rỗng cao đúng một dòng; cỡ chữ không hợp lệ (NaN, vô cực, ≤ 0) hoặc
/// `advance_em` không hợp lệ (NaN, vô cực, âm), hoặc kích thước đo tràn thành vô cực, đo ra `0 x 0`, cỡ lớn hơn `MAX_FONT_DP` bị kẹp (như engine).
///
/// Xuống dòng: ngắt cứng ở `\n`; với `max_width` hữu hạn và > 0 thì ngắt mềm tham lam ở dấu cách (dấu cách
/// đếm như ký tự), từ dài hơn dòng bị cắt theo ký tự, mỗi dòng chứa ít nhất một ký tự. `max_width` không
/// hợp lệ nghĩa là không xuống dòng. Đếm theo `char` chứ không theo grapheme và bỏ qua họ font: chỉ để
/// test hình học, không thay cho đo thật.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FixedAdvanceMeasure {
    advance_em: f32,
}

impl FixedAdvanceMeasure {
    /// Experimental: Mỗi ký tự rộng `advance_em` lần cỡ chữ.
    pub const fn new(advance_em: f32) -> Self {
        Self { advance_em }
    }
}

impl Default for FixedAdvanceMeasure {
    /// 0,5 em mỗi ký tự.
    fn default() -> Self {
        Self::new(0.5)
    }
}

/// Số dòng và số cột của dòng rộng nhất khi xếp `paragraph` vào tối đa `cols` cột.
fn wrap_paragraph(paragraph: &str, cols: usize) -> (usize, usize) {
    let mut lines = 1;
    let mut widest = 0;
    let mut cur = 0usize;
    let mut first = true;
    for word in paragraph.split(' ') {
        let w = word.chars().count();
        let need = if first {
            w
        } else {
            cur.saturating_add(1).saturating_add(w)
        };
        if need <= cols {
            cur = need;
            first = false;
            continue;
        }
        if w == 0 {
            // Khoảng trắng thừa ở cuối dòng đã đầy: treo ở cuối dòng, không rộng thêm, không xuống dòng.
            continue;
        }
        if !first {
            lines += 1;
            widest = widest.max(cur);
        }
        // Từ bắt đầu một dòng mới; nếu dài hơn `cols` thì cắt theo ký tự.
        let extra = w.div_ceil(cols) - 1;
        lines += extra;
        if extra > 0 {
            widest = widest.max(cols);
        }
        cur = w - extra * cols;
        first = false;
    }
    (lines, widest.max(cur))
}

impl TextMeasure for FixedAdvanceMeasure {
    fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
        let size_ok = style.size.is_finite() && style.size > 0.0;
        let advance_ok = self.advance_em.is_finite() && self.advance_em >= 0.0;
        if !(size_ok && advance_ok) {
            return Size::new(0.0, 0.0);
        }
        let size = style.size.min(MAX_FONT_DP);
        let advance = size * self.advance_em;
        if !advance.is_finite() {
            // `advance_em` rất lớn nhân cỡ chữ tràn thành vô cực: coi như không hợp lệ.
            return Size::new(0.0, 0.0);
        }
        let cols = match style.max_width {
            Some(w) if w.is_finite() && w > 0.0 && advance > 0.0 => ((w / advance) as usize).max(1),
            _ => usize::MAX,
        };
        let (mut lines, mut widest) = (0usize, 0usize);
        for paragraph in text.split('\n') {
            let (l, w) = wrap_paragraph(paragraph, cols);
            lines += l;
            widest = widest.max(w);
        }
        let width = widest as f32 * advance;
        let height = lines as f32 * size * LINE_HEIGHT_FACTOR;
        if !(width.is_finite() && height.is_finite()) {
            // Số ký tự nhân `advance` (hay số dòng nhân cỡ chữ) có thể tràn thành vô cực dù từng thừa số
            // hữu hạn: coi là không đo được, như cỡ chữ hay `advance_em` không hợp lệ.
            return Size::new(0.0, 0.0);
        }
        Size::new(width, height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::geometry::Size;
    use crate::engine::text::{FontFamily, TextStyle};

    /// Cỡ 10 dp, advance 0.5 em => 5 dp mỗi ký tự, dòng cao 12.5 dp.
    fn m() -> FixedAdvanceMeasure {
        FixedAdvanceMeasure::new(0.5)
    }

    fn st() -> TextStyle {
        TextStyle::new(10.0)
    }

    #[test]
    fn table_of_unwrapped_cases() {
        // (nội dung, kích thước mong đợi)
        let cases = [
            ("", Size::new(0.0, 12.5)),
            ("a", Size::new(5.0, 12.5)),
            ("abc", Size::new(15.0, 12.5)),
            ("ab\ncde", Size::new(15.0, 25.0)),
            ("ab\n", Size::new(10.0, 25.0)),
            ("Việt Nam", Size::new(40.0, 12.5)),
            ("a b c", Size::new(25.0, 12.5)),
        ];
        for (text, want) in cases {
            assert_eq!(m().measure(text, &st()), want, "{text:?}");
        }
    }

    #[test]
    fn size_scales_both_axes() {
        assert_eq!(
            m().measure("abcd", &TextStyle::new(20.0)),
            Size::new(40.0, 25.0)
        );
    }

    #[test]
    fn invalid_advance_measures_nothing() {
        for adv in [f32::NAN, -0.5, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                FixedAdvanceMeasure::new(adv).measure("abc", &TextStyle::new(10.0)),
                Size::new(0.0, 0.0),
                "advance_em = {adv}"
            );
        }
    }

    #[test]
    fn advance_that_overflows_measures_nothing() {
        let s = FixedAdvanceMeasure::new(f32::MAX).measure("", &TextStyle::new(10.0));
        assert_eq!(s, Size::new(0.0, 0.0));
    }

    #[test]
    fn width_that_overflows_measures_nothing() {
        // `advance` hữu hạn nhưng số ký tự nhân `advance` tràn thành vô cực.
        let s = FixedAdvanceMeasure::new(f32::MAX / 2.0).measure("abc", &TextStyle::new(1.0));
        assert_eq!(s, Size::new(0.0, 0.0));
    }

    #[test]
    fn zero_advance_is_valid_and_never_wraps_softly() {
        let mut style = TextStyle::new(10.0);
        style.max_width = Some(20.0);
        let s = FixedAdvanceMeasure::new(0.0).measure("abc def\nxyz", &style);
        assert_eq!(s, Size::new(0.0, 25.0), "rộng 0, hai dòng cứng");
    }

    #[test]
    fn invalid_font_size_measures_nothing() {
        for size in [f32::NAN, 0.0, -3.0, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                m().measure("abc", &TextStyle::new(size)),
                Size::new(0.0, 0.0),
                "size = {size}"
            );
        }
    }

    #[test]
    fn huge_font_size_is_clamped_like_the_engine() {
        // MAX_FONT_DP = 256: rộng 1 * 256 * 0.5, cao 256 * 1.25.
        assert_eq!(
            m().measure("a", &TextStyle::new(10_000.0)),
            Size::new(128.0, 320.0)
        );
    }

    #[test]
    fn wrapping_breaks_at_spaces_greedily() {
        // max_width 20 => 4 cột.
        let wrapped = |t: &str, w: f32| m().measure(t, &st().wrapped(w));
        assert_eq!(wrapped("aaaa bbbb", 20.0), Size::new(20.0, 25.0));
        assert_eq!(wrapped("ab cd ef", 25.0), Size::new(25.0, 25.0));
        assert_eq!(wrapped("ab cd ef", 100.0), Size::new(40.0, 12.5));
        // 2 cột: "a b" cần 3 cột nên mỗi từ một dòng.
        assert_eq!(wrapped("a b c d", 10.0), Size::new(5.0, 50.0));
    }

    #[test]
    fn wrapping_splits_words_longer_than_a_line() {
        // 10 ký tự, 4 cột => 4 + 4 + 2.
        assert_eq!(
            m().measure("abcdefghij", &st().wrapped(20.0)),
            Size::new(20.0, 37.5)
        );
    }

    #[test]
    fn wrapping_respects_hard_newlines() {
        assert_eq!(
            m().measure("ab\ncd", &st().wrapped(100.0)),
            Size::new(10.0, 25.0)
        );
    }

    #[test]
    fn max_width_narrower_than_one_glyph_still_fits_one_column() {
        assert_eq!(m().measure("abc", &st().wrapped(1.0)), Size::new(5.0, 37.5));
    }

    #[test]
    fn invalid_max_width_means_no_wrapping() {
        for w in [f32::NAN, 0.0, -5.0, f32::INFINITY] {
            assert_eq!(
                m().measure("aaaa bbbb", &st().wrapped(w)),
                Size::new(45.0, 12.5),
                "max_width = {w}"
            );
        }
    }

    #[test]
    fn family_does_not_change_the_fake_result() {
        let a = m().measure("abc", &st().family(FontFamily::Monospace));
        assert_eq!(a, m().measure("abc", &st().family(FontFamily::Serif)));
    }

    #[test]
    fn is_deterministic_and_usable_through_dyn() {
        let mut fake = m();
        let measure: &mut dyn TextMeasure = &mut fake;
        let first = measure.measure("hello world", &st().wrapped(30.0));
        let second = measure.measure("hello world", &st().wrapped(30.0));
        assert_eq!(first, second);
    }

    #[test]
    fn default_advance_is_half_an_em() {
        assert_eq!(
            FixedAdvanceMeasure::default().measure("ab", &st()),
            m().measure("ab", &st())
        );
    }

    #[test]
    fn measured_sizes_are_finite_and_non_negative_for_hostile_input() {
        let styles = [
            TextStyle::new(f32::NAN),
            TextStyle::new(1e30),
            st().wrapped(f32::NAN),
            st().wrapped(1e30),
            st().wrapped(f32::MIN_POSITIVE),
        ];
        for style in styles {
            let s = m().measure("abc def\nghi", &style);
            assert!(
                s.width.is_finite() && s.height.is_finite() && s.width >= 0.0 && s.height >= 0.0,
                "{style:?} => {s:?}"
            );
        }
    }

    /// Từ rỗng (nhiều khoảng trắng liền nhau) khi dòng đã đầy từng làm tràn số `usize`.
    #[test]
    fn empty_words_on_a_full_line_do_not_overflow() {
        // Cỡ 10, advance 0,5 em => 5 px/ký tự; rộng 20 => 4 cột, rộng 10 => 2 cột.
        for (text, max_width) in [
            ("aaaa ", 20.0),
            ("ab  cd", 10.0),
            ("aaaa     ", 20.0),
            ("  ", 5.0),
        ] {
            let s = m().measure(text, &st().wrapped(max_width));
            assert!(
                s.width.is_finite() && s.height.is_finite() && s.width >= 0.0 && s.height >= 0.0,
                "{text:?} => {s:?}"
            );
        }
        // Khoảng trắng treo cuối dòng đầy không tạo thêm dòng.
        let one = m().measure("aaaa", &st().wrapped(20.0));
        let hung = m().measure("aaaa ", &st().wrapped(20.0));
        assert_eq!(one, hung);
    }
}
