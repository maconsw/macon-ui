//! Bộ icon tạm (experimental): mỗi icon là một ký tự Unicode hoặc vài hình chữ nhật, vẽ vào `DisplayList`.
//!
//! Đây là bộ thay thế cho tới khi có bộ icon vector thật. Cách vẽ:
//!
//! - **Bằng chữ** (`Icon::glyph` là `Some`): một [`TextPrimitive`] canh giữa `rect` theo **số đo chữ thật**:
//!   người gọi truyền một [`TextMeasure`] (cùng loại `Harness::with_measure` và layout dùng: `TextSystem`,
//!   `Context`, hoặc [`crate::layouts::FixedAdvanceMeasure`] khi test) và hộp chữ đo được (rộng × cao) được đặt
//!   chính giữa `rect`. Không có đo thì không vẽ được icon bằng chữ, nên tham số này bắt buộc. Nếu số đo không
//!   hữu hạn hoặc âm thì không vẽ gì. Độ phủ glyph tuỳ font của máy (ví dụ `⌕`, `⌘`, `◐` không phải font nào cũng
//!   có): kiểm bằng `TextSystem::validate` với cấu hình font tương ứng rồi đọc `GlyphReport::missing`.
//!   (`Diagnostics::glyphs_unsupported` của engine đếm glyph màu mà bộ raster chưa hỗ trợ, không phải glyph thiếu.)
//! - **Bằng hình chữ nhật** ([`Icon::Plus`], [`Icon::Menu`]): mọi cạnh nằm trên lưới pixel vật lý và bên trong
//!   `rect`, nét dày `1,5 dp` làm tròn thành số pixel nguyên (tối thiểu 1), các thanh không chồng nhau; `Menu` giữ
//!   khe tối thiểu 1 pixel giữa các thanh. `rect` chứa chưa tới một pixel nguyên theo một chiều thì không vẽ gì;
//!   `Plus` cần mỗi chiều tối thiểu 3 pixel (nét co lại để luôn còn đủ bốn nhánh phân biệt, mỗi nhánh dài ít nhất
//!   1 pixel), `Menu` cần chiều cao tối thiểu 5 pixel (ba thanh 1 pixel và hai khe); nhỏ hơn thì không vẽ gì
//!   thay vì vẽ một khối đặc không còn là dấu cộng. Ký tự `+` và `≡` mỏng và lệch giữa các font nên không dùng
//!   chữ cho hai icon này.
//!
//! Icon **không được là tín hiệu duy nhất** của một trạng thái (WCAG 1.4.1): mỗi icon có [`Icon::label`] là
//! tên đọc được và các icon trạng thái có tên khác nhau. Nhưng `Icon::paint` / `Icon::paint_scaled` chỉ phát
//! primitive cho hình icon và KHÔNG tự vẽ hay đọc `label()`: người gọi chịu trách nhiệm ghép icon với nhãn chữ
//! (hoặc tên truy cập cho trình đọc màn hình) và với tín hiệu trạng thái khác màu, đặc biệt khi hiển thị icon
//! trạng thái riêng lẻ.

use crate::engine::display_list::{DisplayList, RectPrimitive, TextPrimitive};
use crate::engine::geometry::{Color, Point, Rect, Size};
use crate::engine::text::TextStyle;
use crate::layout_types::MAX_DIMENSION;
use crate::layouts::TextMeasure;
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

/// Khai báo `Icon` và `Icon::ALL` từ CÙNG MỘT danh sách biến thể: thêm biến thể mà quên `ALL` là không thể. (`glyph`
/// và `label` là `match` đầy đủ không có nhánh `_` nên quên chúng thì không biên dịch được.)
macro_rules! define_icons {
    (@unit $name:ident) => {
        ()
    };
    ($($(#[$meta:meta])* $name:ident,)+) => {
        /// Experimental: Tên icon trong bộ tạm.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        #[non_exhaustive]
        pub enum Icon {
            $($(#[$meta])* $name,)+
        }

        impl Icon {
            /// Experimental: Mọi icon của bộ, theo thứ tự khai báo (để duyệt trong test và bảng mẫu). Sinh từ
            /// cùng danh sách với `enum Icon` nên luôn đủ.
            pub const ALL: [Icon; [$(define_icons!(@unit $name)),+].len()] = [$(Icon::$name),+];
        }
    };
}

define_icons! {
    /// Đóng (tab, hộp thoại): `×`.
    Close,
    /// Thêm mới: dấu cộng vẽ bằng hình chữ nhật.
    Plus,
    /// Mở menu: ba vạch ngang vẽ bằng hình chữ nhật.
    Menu,
    /// Mũi tên sang phải (nhóm đang gập): `▸`.
    ChevronRight,
    /// Mũi tên xuống (nhóm đang mở): `▾`.
    ChevronDown,
    /// Tìm kiếm: `⌕`.
    Search,
    /// Bảng lệnh: `⌘`.
    Command,
    /// Trạng thái đang chạy: `●`.
    StatusWorking,
    /// Trạng thái đang chờ người dùng: `◐`.
    StatusWaiting,
    /// Trạng thái hoàn tất: `✓`.
    StatusDone,
    /// Trạng thái lỗi: `✕`.
    StatusError,
    /// Trạng thái nhàn rỗi: `○`.
    StatusIdle,
    /// Mũi tên xuống (cuộn tới cuối): `↓`.
    ArrowDown,
}

impl Icon {
    /// Experimental: Ký tự Unicode của icon; `None` nếu icon vẽ bằng hình chữ nhật ([`Icon::Plus`] và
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

    /// Experimental: Tên đọc được của icon (cho trình đọc màn hình và chú thích). Mọi tên khác nhau; icon trạng
    /// thái khác nhau bằng tên chứ không chỉ bằng màu.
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

    /// Experimental: Vẽ icon vào `rect` bằng `color`, với hệ số tỉ lệ 1 (xem [`Icon::paint_scaled`]). `theme`
    /// cho họ chữ của icon bằng chữ; `measure` đo chữ để canh giữa (bắt buộc, kể cả khi icon vẽ bằng hình chữ nhật
    /// thì không dùng tới). Nếu `rect` hỏng (không hữu hạn, hoặc rộng/cao không dương) thì không vẽ gì.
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

    /// Experimental: Như [`Icon::paint`] nhưng đặt nét vẽ bằng hình chữ nhật trên lưới pixel vật lý theo
    /// `scale_factor` (pixel vật lý trên dp); giá trị không hợp lệ thì coi là 1. Hình chữ nhật nằm trọn trong
    /// `rect` (sai số làm tròn `f32`); chữ: hộp chữ đo được canh giữa `rect`, gốc của hộp bị kẹp để nằm trong
    /// `rect` nếu số đo lớn hơn `rect`. Nếu toạ độ tính ra không hữu hạn (ví dụ `x + width` tràn, hay gốc chữ thô `tâm - nửa hộp chữ` tràn dù kẹp vào `rect` sẽ đưa nó về hữu hạn), hoặc (icon
    /// hình chữ nhật) có một đại lượng theo pixel vượt `MAX_DIMENSION` về trị tuyệt đối (mép, chiều rộng, chiều
    /// cao; ví dụ `rect` cực lớn nhân với `scale_factor`, hay mép trong khoảng nhưng chiều rộng thì không), thì
    /// không vẽ gì.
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
