//! Bộ icon tạm (experimental): mỗi icon là một ký tự Unicode hoặc vài hình chữ nhật, vẽ vào `DisplayList`.
//!
//! Đây là bộ thay thế cho tới khi có bộ icon vector thật. Cách vẽ:
//!
//! - **Bằng chữ** (`Icon::glyph` là `Some`): một [`TextPrimitive`] canh giữa `rect` theo **số đo chữ thật**:
//!   người gọi truyền một [`TextMeasure`] (cùng loại `Harness::with_measure` và layout dùng: `TextSystem`,
//!   `Context`, hoặc [`crate::layouts::FixedAdvanceMeasure`] khi test) và hộp chữ đo được (rộng × cao) được đặt
//!   chính giữa `rect`. Không có đo thì không vẽ được icon bằng chữ, nên tham số này bắt buộc. Nếu số đo không
//!   hữu hạn hoặc âm thì không vẽ gì. Độ phủ glyph tuỳ font của máy (ví dụ `⌕`, `⌘`, `◐` không phải font nào cũng
//!   có); engine báo glyph thiếu qua `Diagnostics::glyphs_unsupported`, và U-VISUAL đọc số đó để cảnh báo.
//! - **Bằng hình chữ nhật** ([`Icon::Plus`], [`Icon::Menu`]): nét 1,5 dp, cạnh snap vào lưới pixel vật lý để
//!   nét không nhoè. Ký tự `+` và `≡` mỏng và lệch giữa các font nên không dùng chữ cho hai icon này.
//!
//! Icon **không bao giờ là tín hiệu duy nhất** của một trạng thái (WCAG 1.4.1): mỗi icon có [`Icon::label`] là
//! tên đọc được và các icon trạng thái có tên khác nhau, nên giao diện luôn ghép icon với chữ.

use crate::engine::display_list::{DisplayList, RectPrimitive, TextPrimitive};
use crate::engine::geometry::{Color, Point, Rect, Size};
use crate::engine::text::TextStyle;
use crate::layouts::{TextMeasure, snap_to_pixel};
use crate::themes::Theme;

/// Bề dày nét vẽ bằng hình chữ nhật (dp), trước khi snap vào pixel vật lý.
const STROKE_DP: f32 = 1.5;

/// Tỉ lệ cỡ chữ của icon bằng chữ so với cạnh ngắn của `rect`: chừa chỗ cho khoảng trống trên/dưới của dòng.
const GLYPH_FONT_RATIO: f32 = 0.75;

/// Cạnh của dấu `+` và `≡` so với cạnh ngắn của `rect` (10 dp trong ô 16 dp).
const MARK_RATIO: f32 = 0.625;

/// Khoảng cách từ tâm tới thanh trên/dưới của `≡`, so với cạnh ngắn của `rect` (4 dp trong ô 16 dp).
const MENU_STEP_RATIO: f32 = 0.25;

/// Experimental: Tên icon trong bộ tạm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Icon {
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
    /// Experimental: Mọi icon của bộ, theo thứ tự khai báo (để duyệt trong test và bảng mẫu).
    pub const ALL: [Icon; 13] = [
        Icon::Close,
        Icon::Plus,
        Icon::Menu,
        Icon::ChevronRight,
        Icon::ChevronDown,
        Icon::Search,
        Icon::Command,
        Icon::StatusWorking,
        Icon::StatusWaiting,
        Icon::StatusDone,
        Icon::StatusError,
        Icon::StatusIdle,
        Icon::ArrowDown,
    ];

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

    /// Experimental: Như [`Icon::paint`] nhưng snap nét vẽ bằng hình chữ nhật vào lưới pixel vật lý theo
    /// `scale_factor` (pixel vật lý trên dp); giá trị không hợp lệ thì coi là 1. Hình chữ nhật nằm trọn trong
    /// `rect` (sai số làm tròn `f32`); chữ: hộp chữ đo được canh giữa `rect`, gốc của hộp bị kẹp để nằm trong
    /// `rect` nếu số đo lớn hơn `rect`. Nếu toạ độ tính ra không hữu hạn (ví dụ `x + width` tràn) thì không vẽ gì.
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
            let style = TextStyle::new(size).family(theme.typography.family);
            let measured = measure.measure(glyph, &style);
            let (w, h) = (measured.width, measured.height);
            if !(w.is_finite() && h.is_finite() && w >= 0.0 && h >= 0.0) {
                return;
            }
            let origin = Point::new(
                (cx - w / 2.0).clamp(x, right),
                (cy - h / 2.0).clamp(y, bottom),
            );
            if origin.x.is_finite() && origin.y.is_finite() {
                out.push_text(TextPrimitive::new(origin, glyph, color, style));
            }
            return;
        }

        // Vẽ bằng hình chữ nhật: nét dày `STROKE_DP` (tối thiểu một pixel vật lý), dấu cao/rộng `mark`.
        let stroke = snap_to_pixel(STROKE_DP, scale).max(1.0 / scale);
        let mark = side * MARK_RATIO;
        // Cạnh trái/trên của một thanh có tâm `c` và độ dài `len`, đã snap; thanh không vượt `[lo, hi]`.
        let bar = |c: f32, len: f32, lo: f32, hi: f32| -> (f32, f32) {
            let a = snap_to_pixel(c - len / 2.0, scale).max(lo);
            let b = snap_to_pixel(c + len / 2.0, scale).min(hi);
            (a, b.max(a))
        };
        let (x0, x1) = bar(cx, mark, x, x + width);
        let (y0, y1) = bar(cy, mark, y, y + height);
        let mut fill = |left: f32, top: f32, right: f32, bottom: f32| {
            if right > left && bottom > top {
                out.push_rect(RectPrimitive::new(
                    Rect::new(Point::new(left, top), Size::new(right - left, bottom - top)),
                    color,
                ));
            }
        };
        match self {
            Icon::Plus => {
                // Thanh ngang ở giữa; thanh dọc tách thành hai nửa (trên, dưới) để không chồng lên thanh
                // ngang, nên màu có alpha không bị đậm ở giữa.
                let (h0, h1) = bar(cy, stroke, y, y + height);
                let (v0, v1) = bar(cx, stroke, x, x + width);
                fill(x0, h0, x1, h1);
                fill(v0, y0, v1, h0);
                fill(v0, h1, v1, y1);
            }
            Icon::Menu => {
                let step = side * MENU_STEP_RATIO;
                for centre in [cy - step, cy, cy + step] {
                    let (t0, t1) = bar(centre, stroke, y, y + height);
                    fill(x0, t0, x1, t1);
                }
            }
            // Mọi icon còn lại có glyph và đã trả về ở trên.
            _ => {}
        }
    }
}
