//! A temporary icon set (experimental): each icon is a Unicode character or a few rectangles, drawn into `DisplayList`.
//!
//! This is a stand-in until there is a real vector icon set. How they are drawn:
//!
//! - **With text** (`Icon::glyph` is `Some`): a [`TextPrimitive`] centered in `rect` by **real text measurement**:
//!   the caller passes a [`TextMeasure`] (the same kind `Harness::with_measure` and layout use: `TextSystem`,
//!   `Context`, or [`crate::layouts::FixedAdvanceMeasure`] in tests) and the measured text box (width × height) is
//!   placed exactly in the middle of `rect`. Without a measurer a text icon cannot be drawn, so this parameter is
//!   required. If the measurement is not finite or negative, nothing is drawn. Glyph coverage depends on the machine's
//!   fonts (e.g. `⌕`, `⌘`, `◐` are not in every font): check with `TextSystem::validate` with the corresponding font
//!   configuration then read `GlyphReport::missing`.
//!   (The engine's `Diagnostics::glyphs_unsupported` counts color glyphs the rasterizer does not yet support, not
//!   missing glyphs.)
//! - **With rectangles** ([`Icon::Plus`], [`Icon::Menu`]): every edge is on the physical pixel grid and inside
//!   `rect`, the stroke is `1.5 dp` thick rounded to a whole number of pixels (minimum 1), bars do not overlap; `Menu`
//!   keeps a minimum 1 pixel gap between bars. A `rect` containing less than one whole pixel in a direction draws
//!   nothing; `Plus` needs at least 3 pixels in each direction (the stroke shrinks so there are always four distinct
//!   arms, each at least 1 pixel long), `Menu` needs a height of at least 5 pixels (three 1 pixel bars and two gaps);
//!   anything smaller draws nothing instead of drawing a solid block that is no longer a plus sign. The characters `+`
//!   and `≡` are thin and uneven across fonts, so text is not used for these two icons.
//!
//! An icon **must not be the only signal** of a state (WCAG 1.4.1): each icon has an [`Icon::label`] as a
//! readable name and state icons have different names. But `Icon::paint` / `Icon::paint_scaled` only emit
//! primitives for the icon shape and do NOT draw or read `label()` themselves: the caller is responsible for pairing
//! the icon with a text label (or an accessible name for screen readers) and with a non-color state signal, especially
//! when showing a state icon on its own.

use crate::engine::display_list::{DisplayList, RectPrimitive, TextPrimitive};
use crate::engine::geometry::{Color, Point, Rect, Size};
use crate::engine::text::TextStyle;
use crate::host::TextMeasure;
use crate::layout_types::MAX_DIMENSION;
use crate::themes::Theme;

/// Bề dày nét vẽ bằng hình chữ nhật (dp), trước khi làm tròn thành pixel vật lý.
const STROKE_DP: f32 = 1.5;

/// Tỉ lệ cỡ chữ của icon bằng chữ so với cạnh ngắn của `rect`: chừa chỗ cho khoảng trống trên/dưới của dòng.
const GLYPH_FONT_RATIO: f32 = 0.75;

/// Cạnh của dấu `+` và `≡` so với cạnh ngắn của `rect` (10 dp trong ô 16 dp).
const MARK_RATIO: f32 = 0.625;

/// Khoảng cách từ tâm tới thanh trên/dưới của `≡`, so với cạnh ngắn của `rect` (4 dp trong ô 16 dp).
const MENU_STEP_RATIO: f32 = 0.25;

/// Chiều cao tối thiểu (pixel) để vẽ `≡`: ba thanh 1 pixel và hai khe 1 pixel.
const MENU_MIN_PX: f32 = 5.0;

/// Cạnh tối thiểu (pixel) để vẽ `+`: nét 1 pixel và mỗi nhánh dài ít nhất 1 pixel mỗi phía.
const PLUS_MIN_PX: f32 = 3.0;

/// Đặt một đoạn dài `len` (pixel, số nguyên) ở giữa `[lo, hi]` (pixel nguyên, `lo < hi`, hữu hạn và trong
/// `[-MAX_DIMENSION, MAX_DIMENSION]`): làm tròn vào lưới, kẹp để nằm trọn trong khoảng. Làm tròn trong toạ độ CỤC
/// BỘ của khoảng (gốc ở `lo`) rồi cộng `lo` lại: `f32::round` làm tròn nửa ra xa số 0 nên làm tròn trong toạ độ
/// toàn cục sẽ cho kết quả khác nhau khi dịch khoảng qua mốc 0; ở đây hình học tương đối so với `lo` bất biến khi
/// dịch cả ô đi một số nguyên pixel. Dùng `min`/`max` (không dùng `f32::clamp`, vốn panic khi cận đảo) nên không
/// bao giờ panic. Trả `(đầu, cuối)`.
fn place(len: f32, lo: f32, hi: f32) -> (f32, f32) {
    let span = hi - lo;
    let len = len.max(1.0).min(span);
    let offset = ((span - len) / 2.0).round().max(0.0).min(span - len);
    (lo + offset, lo + offset + len)
}

/// Declares `Icon` and `Icon::ALL` from ONE SAME variant list: adding a variant and forgetting `ALL` is impossible.
/// (`glyph` and `label` are exhaustive `match`es with no `_` arm, so forgetting them does not compile.)
macro_rules! define_icons {
    (@unit $name:ident) => {
        ()
    };
    ($($(#[$meta:meta])* $name:ident,)+) => {
        /// Experimental: The icon's name in the temporary set.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        #[non_exhaustive]
        pub enum Icon {
            $($(#[$meta])* $name,)+
        }

        impl Icon {
            /// Experimental: Every icon of the set, in declaration order (for iteration in tests and sample sheets).
            /// Generated from the same list as `enum Icon` so it is always complete.
            pub const ALL: [Icon; [$(define_icons!(@unit $name)),+].len()] = [$(Icon::$name),+];
        }
    };
}

define_icons! {
    /// Close (tab, dialog): `×`.
    Close,
    /// Add new: a plus sign drawn with rectangles.
    Plus,
    /// Open menu: three horizontal bars drawn with rectangles.
    Menu,
    /// Right arrow (collapsed group): `▸`.
    ChevronRight,
    /// Down arrow (expanded group): `▾`.
    ChevronDown,
    /// Search: `⌕`.
    Search,
    /// Command palette: `⌘`.
    Command,
    /// Working status: `●`.
    StatusWorking,
    /// Waiting-for-user status: `◐`.
    StatusWaiting,
    /// Done status: `✓`.
    StatusDone,
    /// Error status: `✕`.
    StatusError,
    /// Idle status: `○`.
    StatusIdle,
    /// Down arrow (scroll to the end): `↓`.
    ArrowDown,
}

impl Icon {
    /// Experimental: The icon's Unicode character; `None` if the icon is drawn with rectangles ([`Icon::Plus`] and
    /// [`Icon::Menu`]).
    pub fn glyph(self) -> Option<&'static str> {
        match self {
            Icon::Close => Some("\u{00D7}"),
            Icon::ChevronRight => Some("\u{25B8}"),
            Icon::ChevronDown => Some("\u{25BE}"),
            Icon::Search => Some("\u{2315}"),
            Icon::Command => Some("\u{2318}"),
            Icon::StatusWorking => Some("\u{25CF}"),
            Icon::StatusWaiting => Some("\u{25D0}"),
            Icon::StatusDone => Some("\u{2713}"),
            Icon::StatusError => Some("\u{2715}"),
            Icon::StatusIdle => Some("\u{25CB}"),
            Icon::ArrowDown => Some("\u{2193}"),
            Icon::Plus | Icon::Menu => None,
        }
    }

    /// Experimental: The icon's readable name (for screen readers and tooltips). All names differ; state icons differ
    /// by name, not only by color.
    pub fn label(self) -> &'static str {
        match self {
            Icon::Close => "Đóng",
            Icon::Plus => "Thêm",
            Icon::Menu => "Menu",
            Icon::ChevronRight => "Mở rộng",
            Icon::ChevronDown => "Thu gọn",
            Icon::Search => "Tìm kiếm",
            Icon::Command => "Bảng lệnh",
            Icon::StatusWorking => "Đang chạy",
            Icon::StatusWaiting => "Đang chờ bạn",
            Icon::StatusDone => "Hoàn tất",
            Icon::StatusError => "Lỗi",
            Icon::StatusIdle => "Nhàn rỗi",
            Icon::ArrowDown => "Cuộn xuống",
        }
    }

    /// Experimental: Draws the icon into `rect` with `color`, at scale factor 1 (see [`Icon::paint_scaled`]). `theme`
    /// gives the font family of text icons; `measure` measures text for centering (required, even though it is unused
    /// for rectangle icons). If `rect` is broken (not finite, or non-positive width/height) nothing is drawn.
    pub fn paint(
        self,
        rect: Rect,
        color: Color,
        theme: &Theme,
        measure: &mut dyn TextMeasure,
        out: &mut DisplayList,
    ) {
        self.paint_scaled(rect, color, theme, 1.0, measure, out);
    }

    /// Experimental: Like [`Icon::paint`] but places rectangle strokes on the physical pixel grid according to
    /// `scale_factor` (physical pixels per dp); an invalid value counts as 1. Rectangles lie entirely within
    /// `rect` (up to `f32` rounding error); text: the measured text box is centered in `rect`, the box origin is
    /// clamped to lie within `rect` if the measurement is larger than `rect`. If the computed coordinates are not
    /// finite (e.g. `x + width` overflows, or the raw text origin `center - half the text box` overflows although
    /// clamping into `rect` would bring it back to finite), or (rectangle icons) a pixel quantity exceeds
    /// `MAX_DIMENSION` in absolute value (edge, width, height; e.g. a huge `rect` times `scale_factor`, or edges in
    /// range but the width not), then nothing is drawn.
    pub fn paint_scaled(
        self,
        rect: Rect,
        color: Color,
        theme: &Theme,
        scale_factor: f32,
        measure: &mut dyn TextMeasure,
        out: &mut DisplayList,
    ) {
        let Rect {
            origin: Point { x, y },
            size: Size { width, height },
        } = rect;
        if !(x.is_finite() && y.is_finite() && width.is_finite() && height.is_finite())
            || width <= 0.0
            || height <= 0.0
        {
            return;
        }
        let (right, bottom) = (x + width, y + height);
        let (cx, cy) = (x + width / 2.0, y + height / 2.0);
        if !(right.is_finite() && bottom.is_finite() && cx.is_finite() && cy.is_finite()) {
            return;
        }
        let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
            scale_factor
        } else {
            1.0
        };
        let side = width.min(height);

        if let Some(glyph) = self.glyph() {
            let size = side * GLYPH_FONT_RATIO;
            let style = TextStyle::new(size).with_family(theme.typography.family);
            let measured = measure.measure(glyph, &style);
            let (w, h) = (measured.width, measured.height);
            if !(w.is_finite() && h.is_finite() && w >= 0.0 && h >= 0.0) {
                return;
            }
            // Kiểm gốc THÔ trước khi kẹp: `-f32::MAX - w / 2.0` tràn thành `-inf` rồi `.max(x)` kéo về hữu hạn,
            // che mất tràn.
            let (raw_x, raw_y) = (cx - w / 2.0, cy - h / 2.0);
            if !(raw_x.is_finite() && raw_y.is_finite()) {
                return;
            }
            let origin = Point::new(raw_x.max(x).min(right), raw_y.max(y).min(bottom));
            out.push_text(TextPrimitive::new(origin, glyph, color, style));
            return;
        }

        // Vẽ bằng hình chữ nhật, tính trên lưới pixel vật lý (số nguyên) rồi đổi về dp. Phần của `rect` chứa
        // trọn các pixel nguyên là `[x0, x1] × [y0, y1]`.
        let (px_x0, px_x1) = ((x * scale).ceil(), (right * scale).floor());
        let (px_y0, px_y1) = ((y * scale).ceil(), (bottom * scale).floor());
        let (width_px, height_px) = (width * scale, height * scale);
        let side_px = width_px.min(height_px);
        // Mọi đại lượng theo pixel (mép, chiều rộng và cao của `rect`, độ dài nguyên sau làm tròn, cạnh ngắn)
        // phải hữu hạn và trong `±MAX_DIMENSION` TRƯỚC khi tính tiếp: `rect` hữu hạn nhân với `scale_factor` vẫn
        // có thể tràn thành vô cực (rồi `hi - lo` thành vô cực, các phép kẹp ra NaN). Mép hợp lệ chưa đủ: hai mép
        // `-M` và `M` cho chiều rộng `2M`. Trong `±MAX_DIMENSION` thì mọi số nguyên pixel còn biểu diễn đúng
        // trong `f32` và mọi hiệu đều hữu hạn.
        let in_range = |v: f32| v.abs() <= MAX_DIMENSION; // NaN và vô cực đều không qua.
        let (span_x, span_y) = (px_x1 - px_x0, px_y1 - px_y0);
        if !([
            px_x0, px_x1, px_y0, px_y1, width_px, height_px, side_px, span_x, span_y,
        ]
        .into_iter()
        .all(in_range)
            && span_x > 0.0
            && span_y > 0.0)
        {
            return;
        }
        let stroke = (STROKE_DP * scale).round().clamp(1.0, MAX_DIMENSION);
        let mut fill = |left: f32, top: f32, rt: f32, bot: f32| {
            if rt > left && bot > top {
                let r = Rect::new(
                    Point::new(left / scale, top / scale),
                    Size::new((rt - left) / scale, (bot - top) / scale),
                );
                // `scale` rất nhỏ làm phép chia tràn: không phát primitive không hữu hạn.
                let finite = [r.origin.x, r.origin.y, r.size.width, r.size.height]
                    .iter()
                    .all(|v| v.is_finite());
                if finite {
                    out.push_rect(RectPrimitive::new(r, color));
                }
            }
        };
        match self {
            Icon::Plus => {
                // Dấu cao/rộng `mark` (ít nhất `PLUS_MIN_PX`, nhiều nhất bằng ô). Nét co lại để luôn chừa ít nhất 1
                // pixel mỗi phía: bốn nhánh luôn phân biệt, không thoái hóa thành một khối. Ô nhỏ hơn thì không vẽ.
                // Thanh ngang ở giữa; thanh dọc tách thành hai nửa (trên, dưới) để không chồng lên thanh ngang, nên
                // màu có alpha không bị đậm ở giữa.
                if span_x.min(span_y) < PLUS_MIN_PX {
                    return;
                }
                let mark = (side_px * MARK_RATIO)
                    .round()
                    .max(PLUS_MIN_PX)
                    .min(span_x.min(span_y));
                let stroke = stroke.min(mark - 2.0); // `mark >= 3` nên `stroke >= 1`.
                let (x0, x1) = place(mark, px_x0, px_x1);
                let (y0, y1) = place(mark, px_y0, px_y1);
                let (h0, _) = place(stroke, px_y0, px_y1);
                let (v0, _) = place(stroke, px_x0, px_x1);
                // Giữ cho mỗi nhánh dài ít nhất 1 pixel dù làm tròn lệch tâm.
                let h0 = h0.max(y0 + 1.0).min(y1 - 1.0 - stroke);
                let h1 = h0 + stroke;
                let v0 = v0.max(x0 + 1.0).min(x1 - 1.0 - stroke);
                let v1 = v0 + stroke;
                fill(x0, h0, x1, h1);
                fill(v0, y0, v1, h0);
                fill(v0, h1, v1, y1);
            }
            Icon::Menu => {
                if span_y < MENU_MIN_PX {
                    return;
                }
                let mark = (side_px * MARK_RATIO).round().max(1.0);
                let (x0, x1) = place(mark, px_x0, px_x1);
                // Nét co lại nếu ba thanh và hai khe 1 pixel không vừa; bước giữa hai thanh luôn lớn hơn nét
                // ít nhất 1 pixel (có khe) và ba thanh vừa khít trong `rect`.
                let bar = stroke.min(((span_y - 2.0) / 3.0).floor());
                let step = (side_px * MENU_STEP_RATIO)
                    .round()
                    .max(bar + 1.0)
                    .min(((span_y - bar) / 2.0).floor());
                let total = 2.0 * step + bar;
                let (top, _) = place(total, px_y0, px_y1);
                for i in 0..3 {
                    let t = top + step * i as f32;
                    fill(x0, t, x1, t + bar);
                }
            }
            // Mọi icon còn lại có glyph và đã trả về ở trên.
            _ => {}
        }
    }
}
