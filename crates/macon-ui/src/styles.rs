//! Typed style API, design tokens (color, typography, spacing, radius).
//!
//! Currently available (experimental):
//! - pure functions computing WCAG 2.x contrast for the engine's colors (alpha compositing in linear space, like the
//!   engine);
//! - [`audit_text_contrast`]: walks a `DisplayList` and reports every text run whose contrast against its background
//!   is below the AA threshold (used in the widgets' golden tests).

use std::collections::HashMap;

use crate::engine::display_list::{ClipShape, DisplayList, Primitive, TextPrimitive};
use crate::engine::geometry::{Color, Point, Rect, Size};
use crate::engine::text::{MAX_FONT_DP, Span, TextAlign, TextStyle};
use crate::layout_types::intersect;

/// Experimental: The WCAG 2.x AA minimum contrast ratio for normal text.
pub const WCAG_AA_NORMAL_TEXT: f32 = 4.5;

/// Experimental: The WCAG 2.x AA (criterion 1.4.11) minimum contrast ratio for user interface components
/// and graphical objects (input borders, focus ring, icons).
pub const WCAG_AA_NON_TEXT: f32 = 3.0;

/// Experimental: An opaque color from `0xRRGGBB` (8-bit sRGB per channel).
pub const fn hex(rgb: u32) -> Color {
    Color::rgb(
        ((rgb >> 16) & 0xFF) as f32 / 255.0,
        ((rgb >> 8) & 0xFF) as f32 / 255.0,
        (rgb & 0xFF) as f32 / 255.0,
    )
}

/// Kênh về [0, 1]; NaN coi là `fallback`, vô cực bị kẹp.
fn sanitize(channel: f32, fallback: f32) -> f64 {
    if channel.is_nan() {
        f64::from(fallback)
    } else {
        f64::from(channel.clamp(0.0, 1.0))
    }
}

/// sRGB (đã kẹp về [0, 1]) sang tuyến tính, theo đúng công thức của engine và của WCAG.
fn srgb_to_linear(v: f64) -> f64 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// Tuyến tính sang sRGB, nghịch đảo của [`srgb_to_linear`].
fn linear_to_srgb(l: f64) -> f64 {
    if l <= 0.003_130_8 {
        l * 12.92
    } else {
        1.055 * l.powf(1.0 / 2.4) - 0.055
    }
}

/// Hợp `src` lên `dst` như pipeline `ALPHA_BLENDING` của engine trên bề mặt sRGB: màu hợp trong không gian
/// tuyến tính (`dst` là màu thẳng, không nhân trước alpha), alpha kết quả `sa + da * (1 - sa)`. Alpha NaN
/// coi là đục; kênh màu NaN coi là 0, kênh ngoài [0, 1] bị kẹp.
fn composite(src: Color, dst: Color) -> Color {
    let sa = sanitize(src.a, 1.0);
    let da = sanitize(dst.a, 1.0);
    let mix = |s: f32, d: f32| {
        let (s, d) = (sanitize(s, 0.0), sanitize(d, 0.0));
        // Đục hoặc trong suốt hẳn: lấy nguyên kênh, không đi vòng qua tuyến tính (tránh sai số làm tròn).
        if sa >= 1.0 {
            s as f32
        } else if sa <= 0.0 {
            d as f32
        } else {
            linear_to_srgb(
                (srgb_to_linear(s) * sa + srgb_to_linear(d) * (1.0 - sa)).clamp(0.0, 1.0),
            ) as f32
        }
    };
    Color::new(
        mix(src.r, dst.r),
        mix(src.g, dst.g),
        mix(src.b, dst.b),
        (sa + da * (1.0 - sa)) as f32,
    )
}

/// Experimental: Composites `fg` (with alpha) over `bg`, treated as opaque; the result is opaque (alpha = 1). Channels
/// outside [0, 1] are clamped, NaN in a color channel counts as 0, NaN in alpha counts as opaque.
///
/// Compositing is done in **linear space** and then converted back to sRGB, exactly like the engine: the engine
/// converts sRGB colors to linear before alpha blending on an sRGB surface. So black at α 0.5 over white gives sRGB ≈
/// 0.735 (relative luminance 0.5), not 0.5 as when blending directly on sRGB channels.
pub fn blend_over(fg: Color, bg: Color) -> Color {
    let c = composite(fg, Color::rgb(bg.r, bg.g, bg.b));
    Color::rgb(c.r, c.g, c.b)
}

/// Experimental: The WCAG 2.x relative luminance of a color (alpha ignored), in [0, 1].
pub fn relative_luminance(c: Color) -> f32 {
    let lin = |ch: f32| srgb_to_linear(sanitize(ch, 0.0));
    (0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)) as f32
}

/// Experimental: The WCAG 2.x contrast ratio between `fg` and `bg`, in [1, 21]. An `fg` with alpha is composited
/// over `bg` first (in linear space, see [`blend_over`]); `bg` is treated as opaque.
pub fn contrast_ratio(fg: Color, bg: Color) -> f32 {
    ratio_of_opaque(blend_over(fg, bg), bg)
}

/// Tỉ lệ tương phản WCAG giữa hai màu đã hợp xong (alpha bị bỏ qua), trong [1, 21].
fn ratio_of_opaque(a: Color, b: Color) -> f32 {
    let (l_a, l_b) = (
        f64::from(relative_luminance(a)),
        f64::from(relative_luminance(b)),
    );
    let (hi, lo) = if l_a >= l_b { (l_a, l_b) } else { (l_b, l_a) };
    ((hi + 0.05) / (lo + 0.05)) as f32
}

/// Experimental: A text run with contrast against its background below the threshold, reported by
/// [`audit_text_contrast`].
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ContrastIssue {
    /// The text content.
    pub text: String,
    /// The origin (top-left corner) of the run, in absolute dp (enclosing viewports' origins added).
    pub origin: Point,
    /// The text color (may have alpha).
    pub fg: Color,
    /// The composited (opaque) background color at the probe point giving the worst contrast for this color: one of the
    /// points along the first line (see [`audit_text_contrast`]); the first point is `origin + (1, 1)`, or a point of
    /// the first line where the alignment puts it, or the nearest point inside the clip if the text is partly clipped.
    pub bg: Color,
    /// The measured contrast ratio.
    pub ratio: f32,
    /// The violated threshold ([`WCAG_AA_NORMAL_TEXT`]).
    pub min: f32,
}

impl ContrastIssue {
    /// Experimental: Builds from the fields (the struct is `#[non_exhaustive]`).
    pub const fn new(
        text: String,
        origin: Point,
        fg: Color,
        bg: Color,
        ratio: f32,
        min: f32,
    ) -> Self {
        Self {
            text,
            origin,
            fg,
            bg,
            ratio,
            min,
        }
    }
}

/// Một thứ đã vẽ lên lớp, kèm vùng clip hiệu lực (toạ độ tuyệt đối).
struct Painted {
    rect: Rect,
    clip: Clip,
    paint: Paint,
}

/// Vùng clip hiệu lực (toạ độ tuyệt đối): giao các hình bao, và từng clip bo góc còn cắt góc.
#[derive(Clone, Default)]
struct Clip {
    bounds: Option<Rect>,
    /// (hình, bán kính dp > 0) của mỗi clip bo góc đang bọc.
    rounded: Vec<(Rect, f32)>,
}

impl Clip {
    /// `p` có nằm ngoài mọi góc bị cắt không (không xét [`Clip::bounds`]).
    fn keeps_corner(&self, p: Point) -> bool {
        self.rounded
            .iter()
            .all(|&(r, radius)| in_rounded(r, radius, p))
    }

    fn contains(&self, p: Point) -> bool {
        self.bounds.is_none_or(|b| b.contains(p)) && self.keeps_corner(p)
    }

    /// Clip này giao thêm hình chữ nhật `shape` bo góc `radius` (0 là góc vuông).
    fn narrowed(&self, shape: Rect, radius: f32) -> Clip {
        let mut out = self.clone();
        out.bounds = narrow(self.bounds, shape);
        if radius > 0.0 {
            out.rounded.push((shape, radius));
        }
        out
    }
}

enum Paint {
    /// Rect tô màu (có thể có alpha), bo góc `radius` dp (đã giới hạn như engine; 0 là góc vuông).
    Fill { color: Color, radius: f32 },
    /// Ảnh ghép của một viewport: nền của nó (có thể có alpha) và các rect đã vẽ bên trong.
    Layer {
        background: Color,
        inner: Vec<Painted>,
    },
}

/// Lớp đang duyệt: khung gốc (`below` là `None`) hoặc nội dung một viewport (`below` là lớp chứa nó).
struct Scope<'a> {
    /// Màu xoá của lớp: `clear` đã hợp lên đen với khung gốc, `background` của viewport với viewport.
    base: Color,
    /// Mọi thứ đã vẽ trên lớp này cho tới điểm đang duyệt.
    painted: Vec<Painted>,
    below: Option<&'a Scope<'a>>,
}

/// `p` có nằm trong hình chữ nhật bo góc `radius` (dp) không: ngoài hộp thì không; trong hộp thì phải nằm
/// trong đường tròn bo ở góc nếu `p` rơi vào ô vuông góc. Cùng hình với khoảng cách có dấu của engine.
fn in_rounded(rect: Rect, radius: f32, p: Point) -> bool {
    if !rect.contains(p) {
        return false;
    }
    if radius <= 0.0 {
        return true;
    }
    let (right, bottom) = (
        rect.origin.x + rect.size.width,
        rect.origin.y + rect.size.height,
    );
    // Khoảng cách theo mỗi trục từ `p` vào tâm đường tròn góc gần nhất (0 nếu `p` không ở ô vuông góc).
    let dx = (rect.origin.x + radius - p.x)
        .max(p.x - (right - radius))
        .max(0.0);
    let dy = (rect.origin.y + radius - p.y)
        .max(p.y - (bottom - radius))
        .max(0.0);
    dx * dx + dy * dy <= radius * radius
}

fn inside(r: &Painted, p: Point) -> bool {
    let radius = match r.paint {
        Paint::Fill { radius, .. } => radius,
        Paint::Layer { .. } => 0.0,
    };
    in_rounded(r.rect, radius, p) && r.clip.contains(p)
}

/// Điểm thăm dò của chữ có gốc `origin` dưới `clip`: `origin + (1, 1)` nếu nó nằm trong clip và trong hộp chữ;
/// nếu không thì điểm gần góc trên-trái nhất của phần giao giữa clip và hộp chữ `origin .. origin + extent`.
/// Nếu hộp đó không giao clip nhưng hộp mở rộng về MỌI phía thêm `margin` (xem [`ink_margin`]: glyph có thể
/// nhô khỏi gốc vì bearing âm) có giao, thì lấy góc trên-trái của phần giao đó. `None` nếu cả hai không giao,
/// tức chữ bị clip hết. `extent` là cận trên của hộp chữ (xem [`text_extent_bound`]), nên chữ ngắn ở xa clip
/// không bị thăm dò. Không có clip thì luôn là `origin + (1, 1)`.
fn probe_point(origin: Point, extent: Size, margin: f32, clip: Option<Rect>) -> Option<Point> {
    let probe = Point::new(origin.x + 1.0, origin.y + 1.0);
    let Some(c) = clip else {
        return Some(probe);
    };
    let axis = |probe: f32, origin: f32, extent: f32, lo: f32, size: f32| {
        let hi = (lo + size).min(origin + extent + margin);
        if probe >= lo && probe < hi {
            return Some(probe);
        }
        let start = origin.max(lo);
        if start < hi {
            return Some(start);
        }
        let start = (origin - margin).max(lo);
        (start < hi).then_some(start)
    };
    Some(Point::new(
        axis(probe.x, origin.x, extent.width, c.origin.x, c.size.width)?,
        axis(probe.y, origin.y, extent.height, c.origin.y, c.size.height)?,
    ))
}

fn narrow(clip: Option<Rect>, to: Rect) -> Option<Rect> {
    Some(clip.map_or(to, |c| intersect(c, to)))
}

/// Một điểm của hộp `[x0, y0, x1, y1]` còn hiện qua `clip`, `None` nếu không có. Mỗi clip bo góc là hình lồi,
/// nên bề rộng phần hiện theo `y` là hàm lõm: tìm tam phân ra hàng rộng nhất, đúng với mọi số clip lệch nhau.
fn visible_point(clip: &Clip, [x0, y0, x1, y1]: [f32; 4]) -> Option<Point> {
    // Có clip bo góc thì luôn có hình bao.
    let bounds = clip.bounds?;
    let range = |from: f32, to: f32, lo: f32, size: f32| {
        let start = from.max(lo);
        let end = to.min(lo + size);
        // Mép phải/dưới của hình bao là mở.
        (start < end).then(|| (start, (end - 0.01).max(start)))
    };
    let (left, right) = range(x0, x1, bounds.origin.x, bounds.size.width)?;
    let (mut top, mut bottom) = range(y0, y1, bounds.origin.y, bounds.size.height)?;
    let row = |y: f32| {
        clip.rounded
            .iter()
            .fold((left, right), |(lo, hi), &(r, radius)| {
                let dy = (r.origin.y + radius - y)
                    .max(y - (r.origin.y + r.size.height - radius))
                    .max(0.0);
                let half = (radius * radius - dy * dy).max(0.0).sqrt();
                (
                    lo.max(r.origin.x + radius - half),
                    hi.min(r.origin.x + r.size.width - radius + half),
                )
            })
    };
    let width = |y: f32| {
        let (lo, hi) = row(y);
        hi - lo
    };
    for _ in 0..48 {
        let third = (bottom - top) / 3.0;
        if width(top + third) < width(bottom - third) {
            top += third;
        } else {
            bottom -= third;
        }
    }
    let y = (top + bottom) / 2.0;
    let (lo, hi) = row(y);
    let p = Point::new((lo + hi) / 2.0, y);
    clip.contains(p).then_some(p)
}

/// Dời `first` (từ [`probe_point`]) ra khỏi góc bị clip bo góc cắt, tới chỗ còn hiện gần nó trên đoạn thẳng nối với một
/// điểm hiện được của hộp nhỏ nhất còn giao clip. Hộp nới dần từ `core` (xem [`glyph_core`]: gần chắc có glyph; mép
/// trái cách `origin` một đoạn `core_left`) tới hộp chữ `extent`, rồi hộp đó thêm `margin` mọi phía, nên điểm dời không
/// rời glyph xa hơn mức cần. `None` nếu cả hộp lớn nhất cũng bị cắt hết.
fn uncut_probe(
    first: Point,
    origin: Point,
    (core_left, core): (f32, Size),
    extent: Size,
    margin: f32,
    clip: &Clip,
) -> Option<Point> {
    if clip.keeps_corner(first) {
        return Some(first);
    }
    // `extent` và `margin` có thể vô hạn; chặn lại để nội suy không ra NaN.
    const CAP: f32 = 1.0e7;
    let (w, h) = (extent.width.min(CAP), extent.height.min(CAP));
    let m = margin.min(CAP);
    let (x, y) = (origin.x, origin.y);
    let stages = [
        [
            x + core_left,
            y,
            x + core_left + core.width.min(w),
            y + core.height.min(h),
        ],
        [x, y, x + w, y + h],
        [x - m, y - m, x + w + m, y + h + m],
    ];
    // `t` từ 0 (lõi) qua 1 (hộp chữ) tới 2 (thêm lề); hộp sau luôn chứa hộp trước.
    let grown = |t: f32| {
        let (from, to, f) = if t <= 1.0 {
            (stages[0], stages[1], t)
        } else {
            (stages[1], stages[2], t - 1.0)
        };
        visible_point(
            clip,
            std::array::from_fn(|i| from[i] + (to[i] - from[i]) * f),
        )
    };
    let mut seen = match grown(0.0) {
        Some(p) => p,
        None => {
            let mut best = grown(2.0)?;
            let (mut lo, mut hi) = (0.0_f32, 2.0_f32);
            for _ in 0..32 {
                let mid = (lo + hi) / 2.0;
                match grown(mid) {
                    Some(p) => (best, hi) = (p, mid),
                    None => lo = mid,
                }
            }
            best
        }
    };
    let mut hidden = first;
    for _ in 0..24 {
        let mid = Point::new((hidden.x + seen.x) / 2.0, (hidden.y + seen.y) / 2.0);
        if clip.contains(mid) {
            seen = mid;
        } else {
            hidden = mid;
        }
    }
    Some(seen)
}

/// Màu (có alpha) tại `p` của một lớp: bắt đầu từ `base`, chồng lần lượt những gì đã vẽ chứa `p`.
fn color_at(base: Color, painted: &[Painted], p: Point) -> Color {
    painted
        .iter()
        .filter(|r| inside(r, p))
        .fold(base, |acc, r| match &r.paint {
            Paint::Fill { color, .. } => composite(*color, acc),
            Paint::Layer { background, inner } => composite(color_at(*background, inner, p), acc),
        })
}

/// Màu (có alpha) riêng của từng lớp tại `p`, từ lớp `scope` (trên cùng) xuống khung gốc (cuối). Mỗi lớp quét
/// `painted` của nó đúng một lần; dùng chung cho mọi màu chữ của cùng một đoạn (xem [`resolve`]).
fn layer_colors(scope: &Scope<'_>, p: Point) -> Vec<Color> {
    let mut out = Vec::new();
    let mut at = Some(scope);
    while let Some(s) = at {
        out.push(color_at(s.base, &s.painted, p));
        at = s.below;
    }
    out
}

/// Màu (đục) mà người dùng thấy tại một điểm, đúng thứ tự engine vẽ: viewport vẽ nội dung VÀ chữ vào texture
/// riêng rồi mới blit texture lên lớp chứa nó. `layers` là kết quả của [`layer_colors`]. Nếu `text` là `Some`,
/// một pixel chữ màu đó được vẽ lên lớp trên cùng sau mọi rect đã vẽ (trước khi lớp được ghép xuống dưới); nên
/// chữ bán trong suốt trong viewport bán trong suốt bị suy giảm hai lần, như trên màn hình.
fn resolve(layers: &[Color], text: Option<Color>) -> Color {
    let mut shown: Option<Color> = None;
    for (i, &own) in layers.iter().enumerate().rev() {
        let own = match text {
            Some(t) if i == 0 => composite(t, own),
            _ => own,
        };
        shown = Some(shown.map_or(own, |below| composite(own, below)));
    }
    shown.unwrap_or(Color::BLACK)
}

/// Số ký tự tối đa mà engine mặc định vẽ cho MỘT đoạn chữ: `queue_text` cắt chuỗi ở ranh giới ký tự theo ngân sách
/// instance (mỗi ký tự một instance 64 byte) TRƯỚC khi kiểm span. Ngân sách mặc định `ResourceBudget` là 1 GiB cho
/// GPU và CPU, nên tối đa `(1 << 30) / 64` ký tự khi khung chưa giữ gì khác. Ngân sách thật còn phụ thuộc cấu hình
/// (`ResourceBudget`), atlas, viewport và mọi primitive đã vẽ trước trong khung; audit không biết các giá trị đó,
/// nên dùng mặc định này (xem phần giới hạn của [`audit_text_contrast`]). Rev engine được ghim: `ca8b31a`.
const DEFAULT_MAX_DRAWN_CHARS: usize = (1 << 30) / 64;

/// Phần đầu của `text` mà engine thực sự dàn và vẽ: tối đa `max_chars` ký tự (cắt ở ranh giới ký tự, như
/// `queue_text`).
fn drawn_text(text: &str, max_chars: usize) -> &str {
    match text.char_indices().nth(max_chars) {
        Some((cut, _)) => &text[..cut],
        None => text,
    }
}

/// Span mà engine thực sự dùng để vẽ `text` (khớp `spans_for_draw` của engine): span bắt đầu ở hoặc sau cuối
/// chuỗi bị bỏ, `end` vượt chuỗi bị cắt về cuối chuỗi, rồi kiểm cả tập. Nếu BẤT KỲ span nào sai (ngược, rỗng,
/// lệch ranh giới ký tự, cỡ không hợp lệ, hoặc chồng nhau) thì engine bỏ TOÀN BỘ span và vẽ chữ một kiểu; ở
/// đây trả rỗng tương ứng. Kết quả đã sắp theo `start`.
fn drawn_spans(text: &str, spans: &[Span]) -> Vec<Span> {
    let len = text.len();
    let mut kept: Vec<Span> = spans
        .iter()
        .filter(|s| s.range.start < len)
        .cloned()
        .map(|mut s| {
            s.range.end = s.range.end.min(len);
            s
        })
        .collect();
    let valid = kept.iter().all(|s| {
        let (start, end) = (s.range.start, s.range.end);
        start < end
            && text.is_char_boundary(start)
            && text.is_char_boundary(end)
            && s.size.is_none_or(|z| z.is_finite() && z > 0.0)
    });
    if !valid {
        return Vec::new();
    }
    kept.sort_by_key(|s| s.range.start);
    if kept.windows(2).any(|w| w[0].range.end > w[1].range.start) {
        return Vec::new();
    }
    kept
}

/// Các phần chữ hiển thị, gộp theo màu hiệu lực: màu của `span` ghi đè màu đoạn; phần không thuộc span nào
/// dùng `t.color`. Theo đúng thứ tự của engine: cắt chuỗi theo `max_chars` (xem [`drawn_text`]), rồi kiểm span
/// trên chuỗi ĐÃ CẮT (xem [`drawn_spans`]: một span sai làm mất mọi span), rồi mới tính màu. Phần chỉ có
/// khoảng trắng không được kiểm. Mỗi màu xuất hiện một lần, kèm phần chữ mang màu đó. Trả thêm các span
/// thực sự dùng (để ước lượng cỡ chữ lớn nhất).
fn effective_colors(t: &TextPrimitive, max_chars: usize) -> (Vec<(Color, String)>, Vec<Span>) {
    let shown = drawn_text(&t.text, max_chars);
    let spans = drawn_spans(shown, &t.spans);
    let mut out: Vec<(Color, String)> = Vec::new();
    // Tra màu theo bit f32 của 4 kênh (-0,0 chuẩn hoá thành +0,0): gộp là O(1) mỗi span (cả bước là
    // O(n log n) vì `drawn_spans` sắp span theo `start`) thay vì bình phương khi mỗi span một màu khác nhau.
    let mut index: HashMap<[u32; 4], usize> = HashMap::new();
    let mut add = |color: Color, piece: &str| {
        if piece.trim().is_empty() {
            return;
        }
        let key = [color.r, color.g, color.b, color.a].map(|c| (c + 0.0).to_bits());
        match index.get(&key) {
            Some(&i) => out[i].1.push_str(piece),
            None => {
                index.insert(key, out.len());
                out.push((color, piece.to_owned()));
            }
        }
    };
    let mut cursor = 0;
    for span in &spans {
        add(t.color, &shown[cursor..span.range.start]);
        add(span.color.unwrap_or(t.color), &shown[span.range.clone()]);
        cursor = span.range.end;
    }
    add(t.color, &shown[cursor..]);
    (out, spans)
}

/// Số em tối đa một ký tự có thể rộng (tab, ligature, glyph rộng); cố ý rộng để không bỏ sót chữ chạm clip.
const MAX_ADVANCE_EM: f32 = 4.0;
/// Số em tối đa một dòng có thể cao.
const MAX_LINE_EM: f32 = 2.0;

/// Cận TRÊN của hộp chữ (từ gốc sang phải/xuống) của `shown` khi vẽ với `style` và `spans`, ước lượng từ cỡ chữ
/// lớn nhất (cả `Span::size`, kẹp ở `MAX_FONT_DP` như engine), số ký tự và số dòng; không đo font thật nên
/// luôn lớn hơn hộp thật. Cỡ không hợp lệ thì coi hộp vô hạn (không loại chữ nào).
fn text_extent_bound(shown: &str, style: &TextStyle, spans: &[Span]) -> Size {
    let size = spans
        .iter()
        .filter_map(|s| s.size)
        .fold(style.size, f32::max);
    if !size.is_finite() || size <= 0.0 || !style.size.is_finite() || style.size <= 0.0 {
        return Size::new(f32::INFINITY, f32::INFINITY);
    }
    let size = size.min(MAX_FONT_DP);
    let chars = shown.chars().count().max(1) as f32;
    let lines = if style.max_width.is_some() {
        // Xuống dòng theo chiều rộng: tối đa một ký tự mỗi dòng.
        chars
    } else {
        let breaks = shown.chars().filter(|&c| is_line_break(c)).count();
        breaks as f32 + 1.0
    };
    Size::new(chars * size * MAX_ADVANCE_EM, lines * size * MAX_LINE_EM)
}

fn is_line_break(c: char) -> bool {
    matches!(
        c,
        '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{1c}'..='\u{1e}' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

/// Số em tối thiểu một ký tự thường chiếm theo chiều ngang (chữ hẹp như `i`, `l`); dùng để ước lượng cận DƯỚI
/// chiều rộng dòng đầu, nên các điểm thăm dò dọc dòng nằm trong chữ thật chứ không rơi ra ngoài chữ.
const MIN_ADVANCE_EM: f32 = 0.25;

/// Cận dưới ước lượng (dp) chiều rộng dòng đầu của `shown`: số ký tự trước chỗ ngắt dòng cứng nhân cỡ chữ nhỏ
/// nhất (cả `Span::size`) nhân [`MIN_ADVANCE_EM`]. 0 nếu chữ tự xuống dòng theo `max_width` (không có bố cục
/// nên không biết dòng đầu dài bao nhiêu). Ký tự không chiếm chỗ (dấu kết hợp) làm cận này lớn hơn thật.
fn first_line_min_width(shown: &str, style: &TextStyle, spans: &[Span]) -> f32 {
    if style.max_width.is_some() {
        return 0.0;
    }
    let size = spans
        .iter()
        .filter_map(|s| s.size)
        .fold(style.size, f32::min);
    if !size.is_finite() || size <= 0.0 {
        return 0.0;
    }
    let chars = shown.chars().take_while(|&c| !is_line_break(c)).count();
    chars as f32 * size.min(MAX_FONT_DP) * MIN_ADVANCE_EM
}

/// Hộp (từ gốc) gần chắc nằm trong glyph đầu dòng: rộng bằng [`first_line_min_width`] nhưng ít nhất một ký tự,
/// cao một em của cỡ chữ nhỏ nhất.
fn glyph_core(shown: &str, style: &TextStyle, spans: &[Span]) -> Size {
    let size = spans
        .iter()
        .filter_map(|s| s.size)
        .fold(style.size, f32::min)
        .clamp(0.0, MAX_FONT_DP);
    let width = first_line_min_width(shown, style, spans).max(size * MIN_ADVANCE_EM);
    Size::new(width, size)
}

/// Khung rộng nhất (dp) mà engine còn nhận làm `max_width`; ngoài `0..=` giá trị này là không có khung.
const MAX_WRAP_DP: f32 = 1_000_000.0;

/// Dòng cứng `line` có đọc từ phải sang trái không: theo ký tự có hướng mạnh đầu tiên, như engine. Ước lượng theo
/// khối Unicode (engine không lộ hướng dòng): ký tự cách ly hướng (U+2066..U+2069) không được xét.
fn reads_right_to_left(line: &str) -> bool {
    line.chars()
        .find_map(|c| match c {
            '\u{200e}' => Some(false),
            '\u{200f}' | '\u{61c}' => Some(true),
            _ if !c.is_alphabetic() => None,
            _ => Some(matches!(
                c,
                '\u{590}'..='\u{8ff}'
                    | '\u{fb1d}'..='\u{fdff}'
                    | '\u{fe70}'..='\u{feff}'
                    | '\u{10800}'..='\u{10fff}'
                    | '\u{1e800}'..='\u{1efff}'
            )),
        })
        .unwrap_or(false)
}

/// Cách một dòng nằm trong khung canh lề (xem [`TextAlign`]).
#[derive(Clone, Copy)]
struct LinePlace {
    /// Phần chỗ trống nằm bên trái dòng: 0 là canh trái, 0,5 là giữa, 1 là canh phải.
    side: f32,
    rtl: bool,
}

impl LinePlace {
    fn new(align: TextAlign, line: &str) -> Self {
        let rtl = reads_right_to_left(line);
        let side = match align {
            TextAlign::Left => 0.0,
            TextAlign::Center => 0.5,
            TextAlign::Right => 1.0,
            TextAlign::End if rtl => 0.0,
            TextAlign::End => 1.0,
            // `Start`, và biến thể tương lai của engine.
            _ if rtl => 1.0,
            _ => 0.0,
        };
        Self { side, rtl }
    }

    /// Mép trái (tính từ gốc chữ) của dòng rộng `line` trong khung rộng `frame`. Dòng rộng hơn khung không dời:
    /// bám mép trái, hoặc mép phải nếu đọc từ phải sang trái.
    fn left(self, frame: f32, line: f32) -> f32 {
        let free = frame - line;
        if free >= 0.0 {
            self.side * free
        } else if self.rtl {
            free
        } else {
            0.0
        }
    }
}

/// Vị trí ngang (tính từ gốc chữ) của chữ bị canh lề dời khỏi gốc trong khung `max_width`.
struct Shifted {
    /// Cận ngoài của mọi dòng: mép trái và mép phải.
    left: f32,
    right: f32,
    /// Điểm chắc nằm trong dòng đầu, cách mép dòng 1 dp (hoặc ở giữa dòng).
    probe: f32,
    /// Mép trái của [`glyph_core`].
    core_left: f32,
}

/// `None` nếu mọi dòng bắt đầu ở gốc chữ, hoặc không có khung `max_width` (xem [`probe_width`]). `extent` là
/// [`text_extent_bound`], `core` là [`glyph_core`] của cùng đoạn chữ.
fn shifted_in_frame(shown: &str, style: &TextStyle, extent: Size, core: Size) -> Option<Shifted> {
    let frame = style
        .max_width
        .filter(|w| (0.0..=MAX_WRAP_DP).contains(w))?;
    let places = || {
        shown
            .split(is_line_break)
            .filter(|line| !line.trim().is_empty())
            .map(|line| (LinePlace::new(style.align, line), line))
    };
    if places().all(|(place, _)| place.side == 0.0 && !place.rtl) {
        return None;
    }
    let (first, _) = places().next()?;
    // Cận trên bề rộng một ký tự. Dòng chỉ rộng hơn khung khi khung không chứa nổi một ký tự.
    let glyph = extent.width / shown.chars().count().max(1) as f32;
    let (left, right) = places().fold(
        (f32::INFINITY, f32::NEG_INFINITY),
        |(left, right), (place, line)| {
            let width = (line.chars().count() as f32 * glyph).min(frame.max(glyph));
            let x = place.left(frame, width);
            (left.min(x), right.max(x + width))
        },
    );
    Some(Shifted {
        left,
        right,
        // Như dòng rộng 2 dp: cách mép 1 dp ở hai bên, đúng giữa khi canh giữa.
        probe: first.left(frame, 2.0) + 1.0,
        core_left: first.left(frame, core.width),
    })
}

/// Điểm của khoảng `from..to` (nới thêm `margin` hai phía nếu khoảng đó bị clip hết) còn trong `clip` theo chiều
/// ngang và gần `x` nhất.
fn nearest_visible_x(x: f32, from: f32, to: f32, margin: f32, clip: Option<Rect>) -> f32 {
    let Some(c) = clip else {
        return x;
    };
    for m in [0.0, margin] {
        let start = (from - m).max(c.origin.x);
        let end = (to + m).min(c.origin.x + c.size.width);
        if start < end {
            // Mép phải của clip là mở.
            return x.clamp(start, (end - 0.01).max(start));
        }
    }
    x
}

/// Bề rộng (từ gốc) để thăm dò dọc dòng đầu: [`first_line_min_width`]. Không có khung mà dòng đầu có thể bị dời
/// theo dòng dài nhất thì lấy cận dưới của dòng dài nhất: các điểm vẫn nằm trong hộp chữ, nhưng có thể rơi vào
/// chỗ trống cạnh dòng đầu.
fn probe_width(shown: &str, style: &TextStyle, spans: &[Span]) -> f32 {
    let moved = shown
        .split(is_line_break)
        .any(|line| LinePlace::new(style.align, line).side > 0.0);
    if !moved {
        return first_line_min_width(shown, style, spans);
    }
    shown
        .split(is_line_break)
        .map(|line| first_line_min_width(line, style, spans))
        .fold(0.0, f32::max)
}

/// Các điểm thăm dò của một đoạn chữ: `first` (xem [`probe_point`]) và hai điểm nữa dọc dòng đầu, ở nửa và ở hết
/// cận dưới chiều rộng `width` (xem [`probe_width`]), cùng hàng với `first`. Điểm nằm ngoài clip
/// (phần chữ đó bị cắt, không hiện) hoặc trùng điểm đã có thì bỏ.
fn probe_points(first: Point, origin: Point, width: f32, clip: Option<Rect>) -> Vec<Point> {
    let mut out = vec![first];
    if width > 2.0 {
        for f in [0.5, 1.0] {
            let p = Point::new(origin.x + 1.0 + (width - 2.0) * f, first.y);
            if clip.is_none_or(|c| c.contains(p)) && !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out
}

/// Số em mà hình glyph có thể nhô ra ngoài hộp chữ về mỗi phía: engine đặt glyph tại
/// `origin + glyph.x + slot.left` và `origin + glyph.y - slot.top` (bearing có thể âm, dấu và ký tự cao nhô
/// lên trên dòng), nên hình glyph không nằm gọn trong hộp bắt đầu ở gốc. Một em là ước lượng bảo thủ cho font
/// thường gặp, không phải cận chứng minh được (font trang trí có thể nhô hơn).
const INK_OVERHANG_EM: f32 = 1.0;
/// Làm tròn gốc chữ về pixel nguyên của engine (`round`): tối đa nửa pixel, lấy 1 dp cho chắc.
const ORIGIN_ROUNDING_DP: f32 = 1.0;

/// Lề (dp) thêm vào mọi phía của hộp chữ khi quyết chữ có chạm clip hay không (xem [`probe_point`]). Cỡ chữ
/// không hợp lệ thì lề vô hạn, như hộp vô hạn của [`text_extent_bound`].
fn ink_margin(style: &TextStyle, spans: &[Span]) -> f32 {
    let size = spans
        .iter()
        .filter_map(|s| s.size)
        .fold(style.size, f32::max);
    if !size.is_finite() || size <= 0.0 {
        return f32::INFINITY;
    }
    size.min(MAX_FONT_DP) * INK_OVERHANG_EM + ORIGIN_ROUNDING_DP
}

fn audit_walk(
    list: &DisplayList,
    scope: &mut Scope<'_>,
    offset: Point,
    clip: &Clip,
    max_chars: usize,
    issues: &mut Vec<ContrastIssue>,
) {
    let shift = |r: Rect| {
        Rect::new(
            Point::new(r.origin.x + offset.x, r.origin.y + offset.y),
            r.size,
        )
    };
    for primitive in list.iter_flat() {
        match primitive {
            Primitive::Rect(r) => scope.painted.push(Painted {
                rect: shift(r.rect),
                clip: clip.clone(),
                paint: Paint::Fill {
                    color: r.fill,
                    radius: r.effective_corner_radius(),
                },
            }),
            Primitive::Text(t) => {
                // Engine không dàn và không vẽ chữ có cỡ cơ sở NaN, vô cực hoặc <= 0 (`shape_spans` trả
                // `None`, xem `effective_size`), bất kể span: không có gì hiện ra nên không có gì để đo.
                if !(t.style.size.is_finite() && t.style.size > 0.0) {
                    continue;
                }
                let (colors, spans) = effective_colors(t, max_chars);
                if colors.is_empty() {
                    continue;
                }
                let origin = Point::new(t.origin.x + offset.x, t.origin.y + offset.y);
                let shown = drawn_text(&t.text, max_chars);
                let mut extent = text_extent_bound(shown, &t.style, &spans);
                let margin = ink_margin(&t.style, &spans);
                let core = glyph_core(shown, &t.style, &spans);
                // Góc trên-trái của hộp chữ: là gốc, trừ khi canh lề dời chữ đi.
                let mut corner = origin;
                let mut core_left = 0.0;
                let shifted = shifted_in_frame(shown, &t.style, extent, core);
                if let Some(s) = &shifted {
                    corner.x += s.left;
                    extent.width = s.right - s.left;
                    core_left = s.core_left - s.left;
                }
                let Some(first) = probe_point(corner, extent, margin, clip.bounds)
                    .map(|p| match &shifted {
                        Some(s) => {
                            let (from, to) = (corner.x, corner.x + extent.width);
                            let x = origin.x + s.probe;
                            Point::new(nearest_visible_x(x, from, to, margin, clip.bounds), p.y)
                        }
                        None => p,
                    })
                    .and_then(|p| uncut_probe(p, corner, (core_left, core), extent, margin, clip))
                else {
                    continue;
                };
                let width = probe_width(shown, &t.style, &spans);
                // Nền: pixel không có chữ. Chữ: pixel có chữ, cùng đi qua chuỗi lớp (chữ vào texture viewport
                // trước, rồi texture mới ghép xuống). Ngoài viewport hai cách đo trùng `contrast_ratio`.
                // Màu từng lớp tại mỗi điểm thăm dò tính MỘT lần, dùng chung cho mọi màu hiệu lực của đoạn.
                // Chữ đã vẽ trước đó cố ý không được ghi vào lớp (xem giới hạn của `audit_text_contrast`).
                let backdrops: Vec<(Vec<Color>, Color)> =
                    probe_points(first, origin, width, clip.bounds)
                        .into_iter()
                        .filter(|&p| clip.keeps_corner(p))
                        .map(|p| {
                            let layers = layer_colors(scope, p);
                            let c = resolve(&layers, None);
                            (layers, Color::rgb(c.r, c.g, c.b))
                        })
                        .collect();
                for (color, piece) in colors {
                    // Tương phản xấu nhất qua các điểm; hoà thì giữ điểm đầu.
                    let mut worst: Option<(f32, Color)> = None;
                    for (layers, bg) in &backdrops {
                        let ratio = ratio_of_opaque(resolve(layers, Some(color)), *bg);
                        if worst.is_none_or(|(r, _)| ratio < r) {
                            worst = Some((ratio, *bg));
                        }
                    }
                    if let Some((ratio, bg)) = worst.filter(|&(r, _)| r < WCAG_AA_NORMAL_TEXT) {
                        issues.push(ContrastIssue::new(
                            piece,
                            origin,
                            color,
                            bg,
                            ratio,
                            WCAG_AA_NORMAL_TEXT,
                        ));
                    }
                }
            }
            Primitive::Viewport(v) => {
                // Engine bỏ qua viewport lồng trong viewport và viewport rỗng/không hữu hạn.
                let rect = shift(v.rect);
                let drawable = rect.origin.x.is_finite()
                    && rect.origin.y.is_finite()
                    && rect.size.width.is_finite()
                    && rect.size.height.is_finite()
                    && rect.size.width > 0.0
                    && rect.size.height > 0.0;
                if scope.below.is_some() || !drawable {
                    continue;
                }
                // Toạ độ trong viewport là cục bộ; chỉ phần trong `rect` hiện ra. Nền của viewport (có thể có
                // alpha) được ghép lên nền bên dưới tại TỪNG điểm thăm dò, nên lớp lưu lại để tra theo điểm.
                let inner = {
                    let mut layer = Scope {
                        base: v.background,
                        painted: Vec::new(),
                        below: Some(&*scope),
                    };
                    audit_walk(
                        &v.content,
                        &mut layer,
                        rect.origin,
                        &clip.narrowed(rect, 0.0),
                        max_chars,
                        issues,
                    );
                    layer.painted
                };
                scope.painted.push(Painted {
                    rect,
                    clip: clip.clone(),
                    paint: Paint::Layer {
                        background: v.background,
                        inner,
                    },
                });
            }
            Primitive::Clip(g) => {
                let inner = match g.shape() {
                    ClipShape::Rect(shape) => clip.narrowed(shift(*shape), 0.0),
                    ClipShape::RoundedRect {
                        rect: shape,
                        radius,
                        ..
                    } => clip.narrowed(shift(*shape), *radius),
                    // Hình clip tương lai: chưa biết giao thế nào, giữ nguyên clip hiện tại.
                    _ => clip.clone(),
                };
                audit_walk(g.content(), scope, offset, &inner, max_chars, issues);
            }
            // Biến thể tương lai của engine: chưa biết cách tính nền, bỏ qua.
            _ => {}
        }
    }
}

/// Experimental: Walks `list` in paint order and reports every text run whose contrast against its background is below
/// [`WCAG_AA_NORMAL_TEXT`] (4.5).
///
/// - A run's background is the color at probe point `origin + (1, 1)`: starting from `clear` (the frame clear color)
///   then compositing in turn the rects drawn **before** the run and containing that point. An opaque rect replaces the
///   background; a rect with alpha is composited with [`blend_over`].
/// - A rect only takes effect within its clip area. A run entirely outside the clip (not intersecting the text box from
///   `origin` rightward/downward) is not visible, so it is not reported. A partly clipped run is still checked, at a
///   probe point moved into the intersection with the clip (nearest the top-left corner); `ContrastIssue::bg` is the
///   background at that moved point. The audit has no font to measure with, so the text box is an **upper bound**
///   estimated from the largest font size (including `Span::size`), character count and line count (each character at
///   most 4 em wide, each line at most 2 em tall; text with `max_width` counts as at most one character per line):
///   short text far from the clip is not probed, but text near the clip may still be reported although it does not
///   actually touch the clip. With `max_width` the box is placed where the alignment puts the lines (see below). That
///   box is also expanded on **all sides** by a further 1 em (largest font size) and 1 dp for origin rounding, because
///   the engine places glyphs at `origin + glyph.x + slot.left` and `origin + glyph.y - slot.top`: negative bearings,
///   marks or tall characters put glyph shapes left of/above the origin, so text whose origin is just past the clip
///   edge may still show inside the clip and is not excluded. The 1 em margin is a conservative estimate for common
///   fonts, not a provable bound: a font with glyphs protruding further may still be missed.
/// - **Aligned text** ([`TextAlign`]) with a `max_width` is probed where the alignment puts its first line: 1 dp inside
///   the right edge of `max_width`, or in its middle; `Start` and `End` follow the direction of the line, so
///   right-to-left text with the default `Start` is probed at the right edge. A line wider than `max_width` is not
///   moved, as in the engine. Limitations: the direction is estimated from the Unicode block of the first letter and
///   ignores directional isolates; spaces at the aligned end of a line are part of the line, so the probe can fall on
///   them. Without `max_width` the engine aligns to the longest line, whose width is not known here: when the text has
///   several lines and one may be moved, the points on the first row cover a lower bound of the longest line's width
///   instead of the first line's. They stay inside the text box but may lie beside the first line (over-reporting), and
///   a first line moved beyond that bound is missed when the background changes there.
/// - A viewport is a separate layer (the engine paints its content and text into a texture then composites the texture
///   onto the frame): its background is `background` and the rects inside, composited onto the background below **at
///   each probe point**, so a transparent viewport over a background that varies with position still yields the right
///   color. Text in a viewport is measured in that order: pixels with text and without text both go through the
///   viewport texture before compositing down, so translucent text in a translucent viewport is attenuated twice (text
///   alpha then texture alpha), as on screen. Coordinates inside are local but `origin` in the result is always
///   absolute. Like the engine, a viewport nested in a viewport and empty/non-finite viewports are skipped (including
///   content); the GPU texture size limit is not modeled.
/// - Alpha compositing is in linear space, matching the engine (see [`blend_over`]).
/// - Whitespace-only runs are not checked. Text with alpha is composited onto the background before measuring.
/// - Each effective color of a run is checked separately: `Span::color` overrides the run's `color`, parts in no span
///   use the run's `color`. Each violating color yields one [`ContrastIssue`] whose `text` is the text with that color
///   (`origin` is still the whole run's origin, since there is no layout to locate each part). A run without spans
///   yields exactly one issue with the whole text. Spans follow the engine's rules and order: the engine cuts the
///   string by the instance budget FIRST (at most one character per instance), then checks spans on the cut string:
///   spans starting at or after the cut are dropped, `end` past the string is cut; if a bad span remains (empty, off a
///   character boundary, overlapping, invalid size) the engine drops ALL spans, so here only the run's `color` is used
///   too. Spans starting at or after the cut are dropped individually BEFORE the check, so one bad span (e.g. an empty
///   span at the end of the cut string) does not lose the valid spans before it, whereas on the full string it would
///   make the engine drop the whole set; cutting does not turn a valid set into an invalid one.
///   `ContrastIssue::text` contains only the drawn text.
/// - Limitation on the text budget: the engine's string cut budget depends on runtime configuration (`ResourceBudget`,
///   atlas, viewport, primitives drawn earlier in the frame) that the audit does not know, so the audit uses the
///   engine's default at the pinned rev: `(1 << 30) / 64` = 16,777,216 characters per run (1 GiB budget, 64 bytes
///   per instance, frame holding nothing else). If the app sets a smaller `ResourceBudget` or draws extremely long
///   text, the engine may cut elsewhere and span results may differ from the screen; such an app should check further
///   itself.
/// - The checker errs on the conservative side but is NOT complete, not a per-pixel simulation of the engine: it does
///   not rebuild layout and raster, so an empty result does not guarantee every text pixel passes (see the probing
///   limitation below); the limitations are stated here.
/// - **Applies only to monochrome glyphs (ordinary text).** Color glyphs (emoji, color bitmaps) are drawn by the engine
///   with colors from the atlas and **ignore** `TextPrimitive::color` and `Span::color` (only alpha is used); the audit
///   does not know which font yields which color glyph so it still computes with the run's color: pass or fail for
///   those characters is **not checked** and has no value. A run mixing emoji and ordinary text can still be checked
///   for the ordinary text, but `ContrastIssue::text` may contain the emoji too. Apps with emoji or color characters
///   should check them separately.
/// - **Text overlapping text is not modeled.** Drawn text is not recorded into the background layer (there is no layout
///   to know which pixels have text, also in a composited viewport): text drawn later at the same position is only
///   measured against rects, ignoring earlier text, so the result does not change with the paint order of two
///   overlapping runs. Apps with overlapping text check it themselves.
/// - Performance: the background at each probe point (at most 3) is computed once per run (not per color), so the
///   cost is (number of runs × number of rects drawn before, times at most 3) plus O(n log n) in the number of spans
///   (sorting spans by position, then merging colors with a hash table); there is no spatial index yet for lists with
///   very many rects (see the `bench_*` benches marked `#[ignore]`).
/// - Limitation: there is no layout so the whole text box is not scanned. Each run is probed at most at 3 points on the
///   first line: `origin + (1, 1)` (for aligned text, see above) and two points at half and at the end of a LOWER bound
///   of the first line's width (number of characters before the hard line break × smallest font size × 0.25 em), so the
///   points lie inside real text and cause no over-reporting; each color takes the WORST contrast over those points,
///   and `ContrastIssue::bg` is the background at the worst point. Text beyond the lower bound, later lines, and text
///   wrapping by `max_width` (only the first point probed) are still not scanned: an empty result does **not** prove
///   all text has passing contrast when the background changes within a run. The threshold is [`WCAG_AA_NORMAL_TEXT`]
///   (4.5) for every text size, not yet relaxed to 3.0 for large text (WCAG: ≥ 18 pt or ≥ 14 pt bold), so large text
///   may be reported more strictly than the standard.
/// - Rounded rects are tested against their actual rounded shape (`corner_radius` limited as in the engine): a probe
///   point in a rounded-off corner does not take that rect's color. Only the rect's fill color is considered (borders
///   are not counted; antialiased rounded edges are not modeled, a probe point is treated as fully inside or outside).
///   New engine `Primitive` variants are ignored; canvas content is for the app to check itself.
/// - Rounded clips ([`ClipShape::RoundedRect`](crate::engine::display_list::ClipShape)) are also tested against their
///   actual rounded shape, for rects, viewports and text: probe points in cut-off corners are not used. Text whose
///   first point falls in such a corner is probed at a still-visible place nearby: in the smallest still-visible box,
///   widening from the first glyph's core up to the estimated text box (when the core is entirely cut, the point may be
///   farther than the real glyph, so it may over-report or read a background the glyph does not reach); the other two
///   first-line points are dropped if they fall in a cut corner. Limitations:
///   antialiased edges are not modeled; for shapes over 32768 physical pixels the engine only clips to the bounding
///   box, while the audit (computing in dp, not knowing `scale`) still rounds the corners.
pub fn audit_text_contrast(list: &DisplayList, clear: Color) -> Vec<ContrastIssue> {
    audit_with_char_limit(list, clear, DEFAULT_MAX_DRAWN_CHARS)
}

/// [`audit_text_contrast`] với giới hạn số ký tự vẽ được của mỗi đoạn chữ là `max_chars`.
fn audit_with_char_limit(list: &DisplayList, clear: Color, max_chars: usize) -> Vec<ContrastIssue> {
    let mut issues = Vec::new();
    let mut root = Scope {
        base: blend_over(clear, Color::BLACK),
        painted: Vec::new(),
        below: None,
    };
    audit_walk(
        list,
        &mut root,
        Point::default(),
        &Clip::default(),
        max_chars,
        &mut issues,
    );
    issues
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::geometry::Color;

    fn close(a: f32, b: f32, eps: f32) -> bool {
        (a - b).abs() <= eps
    }

    #[test]
    fn hex_converts_8_bit_channels() {
        let c = hex(0xFF8000);
        assert_eq!(c.r, 1.0);
        assert!(close(c.g, 128.0 / 255.0, 1e-6));
        assert_eq!(c.b, 0.0);
        assert_eq!(c.a, 1.0);
        assert_eq!(hex(0x000000), Color::BLACK);
        assert_eq!(hex(0xFFFFFF), Color::WHITE);
    }

    #[test]
    fn luminance_of_black_and_white() {
        assert_eq!(relative_luminance(Color::BLACK), 0.0);
        assert!(close(relative_luminance(Color::WHITE), 1.0, 1e-6));
    }

    #[test]
    fn luminance_uses_wcag_coefficients() {
        assert!(close(
            relative_luminance(Color::rgb(1.0, 0.0, 0.0)),
            0.2126,
            1e-5
        ));
        assert!(close(
            relative_luminance(Color::rgb(0.0, 1.0, 0.0)),
            0.7152,
            1e-5
        ));
        assert!(close(
            relative_luminance(Color::rgb(0.0, 0.0, 1.0)),
            0.0722,
            1e-5
        ));
    }

    #[test]
    fn contrast_black_on_white_is_21() {
        assert!(close(
            contrast_ratio(Color::BLACK, Color::WHITE),
            21.0,
            1e-3
        ));
        assert!(close(
            contrast_ratio(Color::WHITE, Color::BLACK),
            21.0,
            1e-3
        ));
    }

    #[test]
    fn contrast_of_identical_colors_is_1() {
        let c = hex(0x336699);
        assert!(close(contrast_ratio(c, c), 1.0, 1e-6));
    }

    #[test]
    fn contrast_matches_published_wcag_reference() {
        // #767676 trên trắng là màu xám nhạt nhất đạt AA (4.54:1) cho chữ thường.
        let r = contrast_ratio(hex(0x767676), Color::WHITE);
        assert!(close(r, 4.54, 0.01), "r = {r}");
        assert!(contrast_ratio(hex(0x777777), Color::WHITE) < WCAG_AA_NORMAL_TEXT + 0.05);
        assert!(contrast_ratio(hex(0x959595), Color::WHITE) < WCAG_AA_NORMAL_TEXT);
    }

    #[test]
    fn translucent_foreground_is_composited_in_linear_space_like_the_engine() {
        // Đen α 0,5 trên trắng: tuyến tính 0,5 -> sRGB 1,055 * 0,5^(1/2,4) - 0,055 = 0,7354
        // (không phải 0,5 của phép trộn thẳng trên kênh sRGB).
        let half_black = Color::new(0.0, 0.0, 0.0, 0.5);
        let blended = blend_over(half_black, Color::WHITE);
        for ch in [blended.r, blended.g, blended.b] {
            assert!(close(ch, 0.7354, 1e-4), "{ch}");
        }
        assert_eq!(blended.a, 1.0);
        // Độ sáng tương đối của kết quả đúng 0,5, nên tương phản với trắng là 1,05 / 0,55.
        assert!(close(relative_luminance(blended), 0.5, 1e-4));
        assert!(close(
            contrast_ratio(half_black, Color::WHITE),
            1.05 / 0.55,
            1e-3
        ));
        // Trắng α 0,5 trên đen: cùng tuyến tính 0,5, cùng sRGB 0,7354.
        let lit = blend_over(Color::new(1.0, 1.0, 1.0, 0.5), Color::BLACK);
        assert!(close(lit.r, 0.7354, 1e-4) && close(lit.b, 0.7354, 1e-4));
        // Đen α 0,9 trên trắng: tuyến tính 0,1 -> sRGB 0,3492.
        let dark = blend_over(Color::new(0.0, 0.0, 0.0, 0.9), Color::WHITE);
        assert!(close(dark.g, 0.3492, 1e-4), "{}", dark.g);
    }

    #[test]
    fn opaque_foreground_ignores_background_in_blend() {
        assert_eq!(blend_over(hex(0x123456), Color::WHITE), hex(0x123456));
    }

    #[test]
    fn out_of_range_and_nan_channels_do_not_poison_the_result() {
        let weird = Color::new(f32::NAN, 2.0, -1.0, f32::NAN);
        let r = contrast_ratio(weird, Color::WHITE);
        assert!(r.is_finite() && r >= 1.0, "r = {r}");
        assert!(relative_luminance(Color::new(f32::INFINITY, 0.0, 0.0, 1.0)).is_finite());
    }

    // ---- audit_text_contrast ----

    use crate::engine::display_list::{ClipGroup, RectPrimitive, TextPrimitive, ViewportPrimitive};
    use crate::engine::text::TextStyle;

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::new(Point::new(x, y), Size::new(w, h))
    }

    fn fill(list: &mut DisplayList, r: Rect, c: Color) {
        list.push_rect(RectPrimitive::new(r, c));
    }

    fn text(list: &mut DisplayList, x: f32, y: f32, s: &str, c: Color) {
        list.push_text(TextPrimitive::new(
            Point::new(x, y),
            s,
            c,
            TextStyle::new(14.0),
        ));
    }

    #[test]
    fn audit_text_on_opaque_rect_passes_and_uses_that_rect_as_background() {
        let mut l = DisplayList::new();
        fill(&mut l, rect(0.0, 0.0, 100.0, 30.0), hex(0xFFFFFF));
        text(&mut l, 10.0, 5.0, "ok", hex(0x1C1C1C));
        assert!(audit_text_contrast(&l, hex(0x000000)).is_empty());
        // Cùng chữ đó trên nền `clear` đen thì phải bị báo.
        let mut l = DisplayList::new();
        text(&mut l, 10.0, 5.0, "bad", hex(0x1C1C1C));
        let issues = audit_text_contrast(&l, hex(0x000000));
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].text, "bad");
        assert_eq!(issues[0].bg, hex(0x000000));
        assert!(issues[0].ratio < WCAG_AA_NORMAL_TEXT);
        assert_eq!(issues[0].min, WCAG_AA_NORMAL_TEXT);
    }

    #[test]
    fn audit_text_over_translucent_rect_blends_onto_what_is_below() {
        // Chữ trắng; đen α 0,5 trên trắng hợp trong không gian tuyến tính ra sRGB ≈ 0,735 (độ sáng 0,5,
        // tương phản 1,05 / 0,55 ≈ 1,91 < 4,5): phải báo.
        let mut l = DisplayList::new();
        fill(&mut l, rect(0.0, 0.0, 50.0, 50.0), Color::WHITE);
        fill(
            &mut l,
            rect(0.0, 0.0, 50.0, 50.0),
            Color::new(0.0, 0.0, 0.0, 0.5),
        );
        text(&mut l, 5.0, 5.0, "x", Color::WHITE);
        let issues = audit_text_contrast(&l, Color::WHITE);
        assert_eq!(issues.len(), 1);
        assert!((issues[0].bg.r - 0.7354).abs() < 1e-4);
        assert!((issues[0].ratio - 1.05 / 0.55).abs() < 1e-3);
        // Đen α 0,9: độ sáng nền 0,1 (sRGB ≈ 0,349), tương phản với chữ trắng 1,05 / 0,15 = 7 nên đạt.
        let mut l = DisplayList::new();
        fill(&mut l, rect(0.0, 0.0, 50.0, 50.0), Color::WHITE);
        fill(
            &mut l,
            rect(0.0, 0.0, 50.0, 50.0),
            Color::new(0.0, 0.0, 0.0, 0.9),
        );
        text(&mut l, 5.0, 5.0, "x", Color::WHITE);
        assert!(audit_text_contrast(&l, Color::WHITE).is_empty());
    }

    #[test]
    fn audit_text_outside_every_rect_uses_clear_color() {
        let mut l = DisplayList::new();
        fill(&mut l, rect(0.0, 0.0, 10.0, 10.0), hex(0x000000));
        text(&mut l, 50.0, 50.0, "far", hex(0x1C1C1C));
        let issues = audit_text_contrast(&l, hex(0xFAFAFA));
        assert!(issues.is_empty(), "{issues:?}");
        let issues = audit_text_contrast(&l, hex(0x202020));
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].bg, hex(0x202020));
    }

    #[test]
    fn audit_probe_point_is_origin_plus_one_dp() {
        // Rect đen bắt đầu đúng tại x = 11: điểm thăm dò (10+1, ...) nằm trong rect, còn origin thì không.
        let mut l = DisplayList::new();
        fill(&mut l, rect(11.0, 0.0, 50.0, 50.0), hex(0x000000));
        text(&mut l, 10.0, 5.0, "edge", hex(0x1C1C1C));
        assert_eq!(audit_text_contrast(&l, Color::WHITE).len(), 1);
        // Rect bắt đầu ở x = 11,5: điểm thăm dò (11) chưa vào rect, nền vẫn trắng. Chữ tự xuống dòng
        // (`max_width`) chỉ thăm dò điểm đầu; chữ một dòng còn thăm dò dọc dòng và sẽ chạm rect.
        let mut l = DisplayList::new();
        fill(&mut l, rect(11.5, 0.0, 50.0, 50.0), hex(0x000000));
        l.push_text(TextPrimitive::new(
            Point::new(10.0, 5.0),
            "edge",
            hex(0x1C1C1C),
            TextStyle::new(14.0).with_max_width(100.0),
        ));
        assert!(audit_text_contrast(&l, Color::WHITE).is_empty());
    }

    #[test]
    fn audit_respects_clip_for_rects_and_for_text() {
        let dark = hex(0x000000);
        // Rect đen nằm trong clip nhỏ: chữ ở ngoài clip vẫn thấy nền trắng, không bị báo.
        let mut inner = DisplayList::new();
        fill(&mut inner, rect(0.0, 0.0, 200.0, 200.0), dark);
        let mut l = DisplayList::new();
        l.push_clip(ClipGroup::new(ClipShape::Rect(rect(0.0, 0.0, 20.0, 20.0)), inner).unwrap());
        text(&mut l, 100.0, 100.0, "outside", hex(0x1C1C1C));
        assert!(audit_text_contrast(&l, Color::WHITE).is_empty());
        // Chữ nằm trong clip, trên rect đen cũng trong clip: bị báo.
        let mut inner = DisplayList::new();
        fill(&mut inner, rect(0.0, 0.0, 200.0, 200.0), dark);
        text(&mut inner, 2.0, 2.0, "inside", hex(0x1C1C1C));
        // Chữ nằm ngoài clip (không hiện) dù màu rất tệ: không bị báo.
        text(&mut inner, 100.0, 100.0, "clipped", hex(0x1C1C1C));
        let mut l = DisplayList::new();
        l.push_clip(ClipGroup::new(ClipShape::Rect(rect(0.0, 0.0, 20.0, 20.0)), inner).unwrap());
        let issues = audit_text_contrast(&l, Color::WHITE);
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(issues[0].text, "inside");
    }

    #[test]
    fn audit_overlapping_rects_use_the_last_one_drawn() {
        let mut l = DisplayList::new();
        fill(&mut l, rect(0.0, 0.0, 100.0, 100.0), hex(0x000000));
        fill(&mut l, rect(0.0, 0.0, 100.0, 100.0), hex(0xFFFFFF));
        text(&mut l, 5.0, 5.0, "on top", hex(0x1C1C1C));
        assert!(audit_text_contrast(&l, hex(0x000000)).is_empty());
        // Đảo thứ tự vẽ: rect đen nằm trên nên phải báo.
        let mut l = DisplayList::new();
        fill(&mut l, rect(0.0, 0.0, 100.0, 100.0), hex(0xFFFFFF));
        fill(&mut l, rect(0.0, 0.0, 100.0, 100.0), hex(0x000000));
        text(&mut l, 5.0, 5.0, "under", hex(0x1C1C1C));
        assert_eq!(audit_text_contrast(&l, hex(0xFFFFFF)).len(), 1);
        // Rect vẽ SAU chữ không ảnh hưởng chữ.
        let mut l = DisplayList::new();
        text(&mut l, 5.0, 5.0, "before", hex(0x1C1C1C));
        fill(&mut l, rect(0.0, 0.0, 100.0, 100.0), hex(0x000000));
        assert!(audit_text_contrast(&l, hex(0xFFFFFF)).is_empty());
    }

    #[test]
    fn audit_reports_a_deliberately_low_contrast_pair_once_with_details() {
        let mut l = DisplayList::new();
        fill(&mut l, rect(0.0, 0.0, 100.0, 30.0), hex(0xFFFFFF));
        text(&mut l, 4.0, 6.0, "pale", hex(0x959595)); // 2,99:1
        let issues = audit_text_contrast(&l, hex(0xFFFFFF));
        assert_eq!(issues.len(), 1);
        let i = &issues[0];
        assert_eq!(i.origin, Point::new(4.0, 6.0));
        assert_eq!(i.fg, hex(0x959595));
        assert!(i.ratio < 3.1 && i.ratio > 2.8, "{}", i.ratio);
    }

    #[test]
    fn audit_viewport_content_uses_local_coordinates_and_its_own_background() {
        let mut content = DisplayList::new();
        text(&mut content, 3.0, 4.0, "term", hex(0xE8E8E8));
        let mut l = DisplayList::new();
        fill(&mut l, rect(0.0, 0.0, 400.0, 400.0), hex(0xFFFFFF));
        l.push_viewport(ViewportPrimitive::new(
            rect(100.0, 50.0, 200.0, 100.0),
            hex(0x121212),
            content,
        ));
        assert!(audit_text_contrast(&l, Color::WHITE).is_empty());
        // Cùng nội dung nhưng viewport nền trắng: chữ sáng trên nền sáng, origin báo tuyệt đối.
        let mut content = DisplayList::new();
        text(&mut content, 3.0, 4.0, "term", hex(0xE8E8E8));
        let mut l = DisplayList::new();
        l.push_viewport(ViewportPrimitive::new(
            rect(100.0, 50.0, 200.0, 100.0),
            hex(0xFFFFFF),
            content,
        ));
        let issues = audit_text_contrast(&l, hex(0x121212));
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].origin, Point::new(103.0, 54.0));
    }

    fn text_with_spans(
        list: &mut DisplayList,
        s: &str,
        color: Color,
        spans: Vec<(std::ops::Range<usize>, Option<Color>)>,
    ) {
        let spans = spans
            .into_iter()
            .map(|(range, c)| {
                let mut span = Span::new(range);
                span.color = c;
                span
            })
            .collect();
        list.push_text(
            TextPrimitive::new(Point::new(10.0, 5.0), s, color, TextStyle::new(14.0))
                .with_spans(spans)
                .unwrap(),
        );
    }

    #[test]
    fn audit_checks_span_colors_not_just_the_base_color() {
        // Chữ đen có span #F0F0F0 trên nền trắng: phần span gần như vô hình, phải báo đúng một lần.
        let mut l = DisplayList::new();
        fill(&mut l, rect(0.0, 0.0, 200.0, 30.0), Color::WHITE);
        text_with_spans(
            &mut l,
            "dark pale",
            Color::BLACK,
            vec![(5..9, Some(hex(0xF0F0F0)))],
        );
        let issues = audit_text_contrast(&l, Color::WHITE);
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(issues[0].text, "pale");
        assert_eq!(issues[0].fg, hex(0xF0F0F0));
        assert!(issues[0].ratio < 1.2);
    }

    #[test]
    fn audit_span_override_can_rescue_a_bad_base_color() {
        // Màu cơ sở #F0F0F0 trên trắng tệ, nhưng span phủ hết chữ có chữ đen: không còn phần nào dùng màu tệ.
        let mut l = DisplayList::new();
        fill(&mut l, rect(0.0, 0.0, 200.0, 30.0), Color::WHITE);
        text_with_spans(
            &mut l,
            "abc",
            hex(0xF0F0F0),
            vec![(0..3, Some(Color::BLACK))],
        );
        assert!(audit_text_contrast(&l, Color::WHITE).is_empty());
        // Span chỉ phủ một phần: phần còn lại vẫn dùng màu cơ sở tệ và bị báo.
        let mut l = DisplayList::new();
        fill(&mut l, rect(0.0, 0.0, 200.0, 30.0), Color::WHITE);
        text_with_spans(
            &mut l,
            "abc def",
            hex(0xF0F0F0),
            vec![(0..3, Some(Color::BLACK))],
        );
        let issues = audit_text_contrast(&l, Color::WHITE);
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(issues[0].text, " def");
        assert_eq!(issues[0].fg, hex(0xF0F0F0));
    }

    #[test]
    fn audit_spans_without_color_and_blank_spans_add_no_issue() {
        let mut l = DisplayList::new();
        fill(&mut l, rect(0.0, 0.0, 200.0, 30.0), Color::WHITE);
        // Span chỉ đổi cỡ (không màu) dùng màu cơ sở tốt; span khoảng trắng màu tệ không hiển thị gì.
        text_with_spans(
            &mut l,
            "ab cd",
            Color::BLACK,
            vec![(0..2, None), (2..3, Some(hex(0xF0F0F0)))],
        );
        assert!(audit_text_contrast(&l, Color::WHITE).is_empty());
        // Hai span cùng một màu tệ gộp thành một issue.
        let mut l = DisplayList::new();
        fill(&mut l, rect(0.0, 0.0, 200.0, 30.0), Color::WHITE);
        text_with_spans(
            &mut l,
            "aXbYc",
            Color::BLACK,
            vec![(1..2, Some(hex(0xF0F0F0))), (3..4, Some(hex(0xF0F0F0)))],
        );
        let issues = audit_text_contrast(&l, Color::WHITE);
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(issues[0].text, "XY");
    }

    #[test]
    fn audit_translucent_viewport_blends_per_probe_point_not_at_its_origin() {
        // Nền dưới viewport đổi từ trắng sang đen tại x = 150; viewport trong suốt hẳn trải qua cả hai nửa.
        // Chữ sáng ở nửa trắng bị báo, chữ sáng ở nửa đen thì không (trước đây cả hai dùng nền tại origin).
        let build = |x: f32| {
            let mut content = DisplayList::new();
            text(&mut content, x, 4.0, "t", hex(0xE8E8E8));
            let mut l = DisplayList::new();
            fill(&mut l, rect(0.0, 0.0, 150.0, 200.0), Color::WHITE);
            fill(&mut l, rect(150.0, 0.0, 150.0, 200.0), Color::BLACK);
            l.push_viewport(ViewportPrimitive::new(
                rect(100.0, 50.0, 100.0, 100.0),
                Color::new(1.0, 1.0, 1.0, 0.0),
                content,
            ));
            l
        };
        // Cục bộ x = 10 -> tuyệt đối 110, trên nửa trắng.
        let issues = audit_text_contrast(&build(10.0), Color::BLACK);
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(issues[0].bg, Color::WHITE);
        // Cục bộ x = 60 -> tuyệt đối 160, trên nửa đen.
        assert!(audit_text_contrast(&build(60.0), Color::BLACK).is_empty());
    }

    #[test]
    fn audit_translucent_viewport_composites_in_linear_space_over_what_is_below() {
        // Viewport nền đen α 0,5 trên nền trắng: nền thấy được là sRGB 0,7354 (độ sáng 0,5), tương phản
        // với chữ trắng 1,05 / 0,55; nền viewport không bị coi là đục.
        let mut content = DisplayList::new();
        text(&mut content, 5.0, 5.0, "v", Color::WHITE);
        let mut l = DisplayList::new();
        fill(&mut l, rect(0.0, 0.0, 200.0, 200.0), Color::WHITE);
        l.push_viewport(ViewportPrimitive::new(
            rect(10.0, 10.0, 100.0, 100.0),
            Color::new(0.0, 0.0, 0.0, 0.5),
            content,
        ));
        let issues = audit_text_contrast(&l, Color::WHITE);
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert!((issues[0].bg.r - 0.7354).abs() < 1e-4, "{:?}", issues[0].bg);
        assert!((issues[0].ratio - 1.05 / 0.55).abs() < 1e-3);
    }

    #[test]
    fn audit_text_after_a_viewport_sees_its_pixels() {
        // Chữ ngoài viewport nhưng vẽ sau nó, đè lên vùng viewport: nền là viewport ghép lên nền dưới.
        let mut l = DisplayList::new();
        fill(&mut l, rect(0.0, 0.0, 200.0, 200.0), Color::WHITE);
        l.push_viewport(ViewportPrimitive::new(
            rect(0.0, 0.0, 100.0, 100.0),
            hex(0x000000),
            DisplayList::new(),
        ));
        text(&mut l, 10.0, 10.0, "over", hex(0x1C1C1C));
        assert_eq!(audit_text_contrast(&l, Color::WHITE).len(), 1);
        text(&mut l, 150.0, 150.0, "outside", hex(0x1C1C1C));
        assert_eq!(audit_text_contrast(&l, Color::WHITE).len(), 1);
    }

    #[test]
    fn audit_measures_text_against_rects_only_never_against_earlier_text() {
        // Giới hạn đã công bố: chữ đã vẽ không được ghi vào lớp nền (không có bố cục để biết pixel nào có
        // chữ), nên chữ vẽ sau tại cùng vị trí chỉ được đo với rect, dù vẽ trước hay sau chữ kia.
        // Trắng trên nền trắng luôn bị báo; đen trên nền trắng luôn đạt, bất kể thứ tự vẽ.
        let order = |first_white: bool, viewport: bool| {
            let mut inner = DisplayList::new();
            fill(&mut inner, rect(0.0, 0.0, 100.0, 30.0), Color::WHITE);
            let colors = if first_white {
                [Color::WHITE, Color::BLACK]
            } else {
                [Color::BLACK, Color::WHITE]
            };
            for c in colors {
                text(&mut inner, 10.0, 5.0, "abc", c);
            }
            if !viewport {
                return audit_text_contrast(&inner, Color::WHITE);
            }
            let mut l = DisplayList::new();
            l.push_viewport(ViewportPrimitive::new(
                rect(0.0, 0.0, 100.0, 30.0),
                Color::WHITE,
                inner,
            ));
            audit_text_contrast(&l, Color::WHITE)
        };
        for viewport in [false, true] {
            for first_white in [false, true] {
                let issues = order(first_white, viewport);
                assert_eq!(issues.len(), 1, "{first_white} {viewport}: {issues:?}");
                assert_eq!(issues[0].fg, Color::WHITE);
                assert_eq!(issues[0].bg, Color::WHITE);
            }
        }
    }

    #[test]
    fn audit_uses_the_text_colour_even_for_characters_the_engine_draws_as_colour_glyphs() {
        // Giới hạn đã công bố: glyph màu (emoji, bitmap màu) lấy màu từ atlas và bỏ qua `TextPrimitive::color`,
        // nhưng audit không biết ký tự nào được vẽ bằng glyph màu (tuỳ font), nên vẫn tính theo màu của đoạn
        // chữ như mọi ký tự khác. Test chỉ ghim cách tính đó; kết quả với glyph màu KHÔNG có giá trị kiểm.
        let mut l = white_page();
        text(&mut l, 10.0, 5.0, "😀", Color::WHITE);
        let issues = audit_text_contrast(&l, Color::WHITE);
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(issues[0].text, "😀");
        assert_eq!(issues[0].fg, Color::WHITE);
    }

    #[test]
    fn audit_skips_nested_viewports_like_the_engine() {
        // Viewport trong viewport không được vẽ: chữ tệ bên trong nó không được báo.
        let mut deep = DisplayList::new();
        text(&mut deep, 1.0, 1.0, "never drawn", hex(0xFAFAFA));
        let mut mid = DisplayList::new();
        mid.push_viewport(ViewportPrimitive::new(
            rect(0.0, 0.0, 50.0, 50.0),
            Color::WHITE,
            deep,
        ));
        text(&mut mid, 60.0, 60.0, "drawn", hex(0xFAFAFA));
        let mut l = DisplayList::new();
        l.push_viewport(ViewportPrimitive::new(
            rect(0.0, 0.0, 100.0, 100.0),
            Color::WHITE,
            mid,
        ));
        let issues = audit_text_contrast(&l, Color::BLACK);
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(issues[0].text, "drawn");
    }

    #[test]
    fn audit_skips_empty_and_non_finite_viewports() {
        for r in [
            rect(0.0, 0.0, 0.0, 50.0),
            rect(0.0, 0.0, 50.0, -1.0),
            rect(f32::NAN, 0.0, 50.0, 50.0),
            rect(0.0, 0.0, f32::INFINITY, 50.0),
        ] {
            let mut content = DisplayList::new();
            text(&mut content, 1.0, 1.0, "x", hex(0xFAFAFA));
            let mut l = DisplayList::new();
            l.push_viewport(ViewportPrimitive::new(r, Color::WHITE, content));
            assert!(audit_text_contrast(&l, Color::BLACK).is_empty(), "{r:?}");
        }
    }

    #[test]
    fn audit_checks_text_that_is_only_partly_visible_through_a_clip() {
        let dark = hex(0x000000);
        let clipped = |x: f32, y: f32| {
            let mut inner = DisplayList::new();
            fill(&mut inner, rect(0.0, 0.0, 200.0, 200.0), dark);
            text(&mut inner, x, y, "part", hex(0x1C1C1C));
            let mut l = DisplayList::new();
            l.push_clip(
                ClipGroup::new(ClipShape::Rect(rect(0.0, 0.0, 50.0, 50.0)), inner).unwrap(),
            );
            audit_text_contrast(&l, Color::WHITE)
        };
        // Gốc ở (-10, 5): origin + (1, 1) nằm ngoài clip nhưng chữ kéo vào trong, nên vẫn phải báo.
        assert_eq!(clipped(-10.0, 5.0).len(), 1);
        assert_eq!(clipped(5.0, -10.0).len(), 1);
        // Gốc sát mép phải: origin.x < 50 <= origin.x + 1, vẫn còn lọt một phần vào clip.
        assert_eq!(clipped(49.5, 5.0).len(), 1);
        // Gốc đúng mép phải/dưới của clip: hộp chữ từ gốc không chạm clip, nhưng glyph có thể nhô sang trái/lên
        // trên gốc (bearing âm), nên vẫn báo (không bỏ sót).
        assert_eq!(clipped(50.0, 5.0).len(), 1);
        assert_eq!(clipped(5.0, 50.0).len(), 1);
        // Xa hơn lề nhô của glyph (1 em + làm tròn = 15 dp ở cỡ 14): không hiện gì.
        assert!(clipped(70.0, 5.0).is_empty());
        assert!(clipped(5.0, 70.0).is_empty());
    }

    #[test]
    fn audit_narrows_a_rounded_clip_to_its_bounds() {
        // Rect trắng bị clip bo góc cắt còn 20×20: chữ trắng ở xa nằm trên nền đen, không phải trên rect.
        let mut inner = DisplayList::new();
        fill(&mut inner, rect(0.0, 0.0, 200.0, 200.0), Color::WHITE);
        let mut l = DisplayList::new();
        let shape = ClipShape::rounded_rect(rect(0.0, 0.0, 20.0, 20.0), 4.0);
        l.push_clip(ClipGroup::new(shape, inner).unwrap());
        text(&mut l, 100.0, 100.0, "out", Color::WHITE);
        let issues = audit_text_contrast(&l, hex(0x000000));
        assert!(issues.is_empty(), "{issues:?}");
    }

    /// `content` trong clip bo góc `area`, bán kính `radius`.
    fn rounded_clip(area: Rect, radius: f32, content: DisplayList) -> DisplayList {
        let mut l = DisplayList::new();
        let shape = ClipShape::rounded_rect(area, radius);
        l.push_clip(ClipGroup::new(shape, content).unwrap());
        l
    }

    #[test]
    fn audit_sees_below_a_card_in_the_cut_corner_of_a_rounded_clip() {
        // Thẻ trắng bị clip bo góc: góc đã cắt lộ nền đen, kể cả khi clip bo góc còn bọc thêm một clip vuông.
        let area = rect(0.0, 0.0, 80.0, 80.0);
        let mut card = DisplayList::new();
        fill(&mut card, area, Color::WHITE);
        let mut square = DisplayList::new();
        square.push_clip(ClipGroup::new(ClipShape::Rect(area), card.clone()).unwrap());
        for content in [card, square] {
            let mut l = rounded_clip(area, 40.0, content);
            text(&mut l, 2.0, 2.0, "a", Color::BLACK);
            let issues = audit_text_contrast(&l, Color::BLACK);
            assert_eq!(issues.len(), 1, "{issues:?}");
            assert_eq!(issues[0].bg, Color::BLACK);
        }
    }

    #[test]
    fn audit_cuts_a_viewport_at_the_corners_of_a_rounded_clip() {
        let area = rect(0.0, 0.0, 80.0, 80.0);
        let mut view = DisplayList::new();
        view.push_viewport(ViewportPrimitive::new(
            area,
            Color::WHITE,
            DisplayList::new(),
        ));
        let mut l = rounded_clip(area, 40.0, view);
        text(&mut l, 2.0, 2.0, "a", Color::BLACK);
        let issues = audit_text_contrast(&l, Color::BLACK);
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(issues[0].bg, Color::BLACK);
    }

    #[test]
    fn audit_moves_the_probe_of_text_in_a_cut_corner_into_the_visible_part() {
        // Ô đen nằm trọn trong góc đã cắt nên không hiện: chữ trắng bắt đầu ở góc đó thật ra nằm trên thẻ trắng.
        // Thử cả bốn góc; ở góc phải, gốc nằm sát mép cong nên chữ chạy ra khỏi phần hiện.
        let area = rect(0.0, 0.0, 80.0, 80.0);
        for (corner, origin) in [
            (rect(0.0, 0.0, 6.0, 6.0), (0.0, 0.0)),
            (rect(0.0, 74.0, 6.0, 6.0), (0.0, 72.0)),
            (rect(74.0, 0.0, 6.0, 6.0), (73.0, 2.0)),
            (rect(74.0, 74.0, 6.0, 6.0), (73.0, 72.0)),
        ] {
            let mut inner = DisplayList::new();
            fill(&mut inner, area, Color::WHITE);
            fill(&mut inner, corner, Color::BLACK);
            text(&mut inner, origin.0, origin.1, "abcdefgh", Color::WHITE);
            let l = rounded_clip(area, 40.0, inner);
            let issues = audit_text_contrast(&l, Color::BLACK);
            assert_eq!(issues.len(), 1, "{origin:?}: {issues:?}");
            assert_eq!(issues[0].bg, Color::WHITE, "{origin:?}");
        }
    }

    #[test]
    fn audit_skips_text_that_a_rounded_clip_cuts_away_entirely() {
        let area = rect(0.0, 0.0, 100.0, 100.0);
        let mut inner = DisplayList::new();
        fill(&mut inner, area, Color::WHITE);
        inner.push_text(TextPrimitive::new(
            Point::new(0.0, 0.0),
            "a",
            Color::WHITE,
            TextStyle::new(2.0),
        ));
        let l = rounded_clip(area, 50.0, inner);
        let issues = audit_text_contrast(&l, Color::BLACK);
        assert!(issues.is_empty(), "{issues:?}");
    }

    #[test]
    fn audit_checks_text_visible_through_two_offset_rounded_clips() {
        // Hai hình tròn bán kính 50, tâm (50, 50) và (100, 100): giao nhau quanh (75, 75). Chữ bắt đầu ngoài
        // hình thứ hai nhưng chạy vào phần giao, nên vẫn hiện.
        let card = rect(0.0, 0.0, 200.0, 200.0);
        let mut inner = DisplayList::new();
        fill(&mut inner, card, Color::WHITE);
        text(&mut inner, 55.0, 55.0, "abcdefgh", Color::WHITE);
        let second = rounded_clip(rect(50.0, 50.0, 100.0, 100.0), 50.0, inner);
        let l = rounded_clip(rect(0.0, 0.0, 100.0, 100.0), 50.0, second);
        let issues = audit_text_contrast(&l, Color::BLACK);
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(issues[0].bg, Color::WHITE);
    }

    #[test]
    fn audit_keeps_the_moved_probe_of_short_text_inside_its_glyphs() {
        // Chữ một ký tự trong góc bo lớn: chỉ phần dưới của glyph (x < 35) hiện. Ô đen bắt đầu từ x = 37,
        // ngoài glyph, nên không được tính là nền của chữ.
        let area = rect(0.0, 0.0, 200.0, 200.0);
        let mut inner = DisplayList::new();
        fill(&mut inner, area, Color::WHITE);
        fill(&mut inner, rect(37.0, 0.0, 163.0, 100.0), Color::BLACK);
        inner.push_text(TextPrimitive::new(
            Point::new(30.0, 14.0),
            "i",
            Color::WHITE,
            TextStyle::new(20.0),
        ));
        let l = rounded_clip(area, 100.0, inner);
        let issues = audit_text_contrast(&l, Color::BLACK);
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(issues[0].bg, Color::WHITE);
    }

    #[test]
    fn audit_drops_first_line_probes_that_fall_in_a_cut_corner() {
        // Phần cuối dòng chữ bị góc bo cắt: ô đen chỉ nằm trong góc đó không được tính là nền của chữ.
        let area = rect(0.0, 0.0, 80.0, 80.0);
        let mut inner = DisplayList::new();
        fill(&mut inner, area, Color::WHITE);
        fill(&mut inner, rect(60.0, 0.0, 20.0, 10.0), Color::BLACK);
        text(&mut inner, 50.0, 2.0, "abcdefgh", Color::BLACK);
        let l = rounded_clip(area, 40.0, inner);
        let issues = audit_text_contrast(&l, Color::BLACK);
        assert!(issues.is_empty(), "{issues:?}");
    }

    #[test]
    fn audit_does_not_miss_a_glyph_that_overhangs_left_or_up_into_the_clip() {
        // Engine đặt glyph tại origin + glyph.x + slot.left và origin + glyph.y - slot.top: bearing âm đưa hình
        // glyph sang trái/lên trên gốc. Chữ có gốc ngay sau clip vẫn có thể hiện trong clip, nên không được
        // loại; nền đọc tại điểm dời vào clip (đen), không phải ở gốc (nền trắng ngoài rect).
        let mut inner = DisplayList::new();
        fill(&mut inner, rect(0.0, 0.0, 50.0, 50.0), hex(0x000000));
        text(&mut inner, 52.0, 52.0, "j", hex(0x1C1C1C));
        let mut l = DisplayList::new();
        l.push_clip(ClipGroup::new(ClipShape::Rect(rect(0.0, 0.0, 50.0, 50.0)), inner).unwrap());
        let issues = audit_text_contrast(&l, Color::WHITE);
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(issues[0].bg, hex(0x000000));
        // Cùng chữ nhưng cỡ lớn hơn thì lề nhô rộng hơn: gốc xa hơn vẫn bị thăm dò.
        let mut inner = DisplayList::new();
        fill(&mut inner, rect(0.0, 0.0, 50.0, 50.0), hex(0x000000));
        let mut big = TextPrimitive::new(
            Point::new(70.0, 70.0),
            "j",
            hex(0x1C1C1C),
            TextStyle::new(40.0),
        );
        big.spans = vec![];
        inner.push_text(big);
        let mut l = DisplayList::new();
        l.push_clip(ClipGroup::new(ClipShape::Rect(rect(0.0, 0.0, 50.0, 50.0)), inner).unwrap());
        assert_eq!(audit_text_contrast(&l, Color::WHITE).len(), 1);
    }

    #[test]
    fn probe_point_extends_the_box_by_the_margin_on_every_side() {
        let clip = Some(rect(0.0, 0.0, 50.0, 50.0));
        let boxed = Size::new(10.0, 10.0);
        // Gốc (55, 20) với lề 8: hộp mở rộng bắt đầu ở x = 47, giao clip; thăm dò ở mép trái của phần giao.
        assert_eq!(
            probe_point(Point::new(55.0, 20.0), boxed, 8.0, clip),
            Some(Point::new(47.0, 21.0))
        );
        // Lề không đủ (4): hộp bắt đầu ở x = 51, không giao clip.
        assert_eq!(probe_point(Point::new(55.0, 20.0), boxed, 4.0, clip), None);
        // Cùng lý lẽ theo trục dọc.
        assert_eq!(
            probe_point(Point::new(20.0, 55.0), boxed, 8.0, clip),
            Some(Point::new(21.0, 47.0))
        );
        assert_eq!(probe_point(Point::new(20.0, 55.0), boxed, 4.0, clip), None);
        // Sang phải: hộp 10 rộng + lề 8 kéo tới x = 3 khi gốc ở -15 (lề 5 chỉ tới 0: không giao).
        assert_eq!(
            probe_point(Point::new(-15.0, 20.0), boxed, 8.0, clip),
            Some(Point::new(0.0, 21.0))
        );
        assert_eq!(probe_point(Point::new(-15.0, 20.0), boxed, 5.0, clip), None);
    }

    #[test]
    fn partly_clipped_probe_moves_into_the_visible_part_and_reads_the_backdrop_there() {
        // Rect đen chỉ phủ x >= 0; chữ gốc x = -10 bị clip từ x = 0, nên nền phải đọc tại x = 0 (đen),
        // không phải tại -9 (nền trắng bên ngoài rect).
        let mut inner = DisplayList::new();
        fill(&mut inner, rect(0.0, 0.0, 100.0, 100.0), hex(0x000000));
        text(&mut inner, -10.0, 5.0, "edge", hex(0x1C1C1C));
        let mut l = DisplayList::new();
        l.push_clip(ClipGroup::new(ClipShape::Rect(rect(0.0, 0.0, 50.0, 50.0)), inner).unwrap());
        let issues = audit_text_contrast(&l, Color::WHITE);
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(issues[0].bg, hex(0x000000));
        assert_eq!(issues[0].origin, Point::new(-10.0, 5.0));
        // Hộp clip rỗng: không hiện gì.
        assert_eq!(
            probe_point(
                Point::new(0.0, 0.0),
                Size::new(100.0, 100.0),
                15.0,
                Some(rect(0.0, 0.0, 0.0, 10.0))
            ),
            None
        );
    }

    #[test]
    fn audit_ignores_blank_text_and_empty_lists() {
        assert!(audit_text_contrast(&DisplayList::new(), Color::BLACK).is_empty());
        let mut l = DisplayList::new();
        text(&mut l, 0.0, 0.0, "   ", Color::BLACK);
        assert!(audit_text_contrast(&l, Color::BLACK).is_empty());
    }

    // ---- thứ tự vẽ của viewport, bo góc, span theo quy tắc engine ----

    fn lin(c: Color) -> f64 {
        f64::from(relative_luminance(c))
    }

    #[test]
    fn audit_translucent_text_in_translucent_viewport_is_attenuated_twice() {
        // Chữ trắng α 0,25 trong viewport đen trong suốt hẳn đặt trên nền đen: chữ vào texture trước (α 0,25,
        // màu thẳng 0,25 tuyến tính), rồi texture ghép xuống nhân α thêm lần nữa: độ sáng 0,0625, tương phản
        // 0,1125 / 0,05 = 2,25. Cách đo cũ (hợp chữ lên nền đã ghép) cho 6 và bỏ sót.
        let mut content = DisplayList::new();
        text(
            &mut content,
            5.0,
            5.0,
            "ghost",
            Color::new(1.0, 1.0, 1.0, 0.25),
        );
        let mut l = DisplayList::new();
        l.push_viewport(ViewportPrimitive::new(
            rect(0.0, 0.0, 100.0, 100.0),
            Color::new(0.0, 0.0, 0.0, 0.0),
            content,
        ));
        let issues = audit_text_contrast(&l, Color::BLACK);
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert!((issues[0].ratio - 2.25).abs() < 1e-3, "{}", issues[0].ratio);
        assert_eq!(issues[0].bg, Color::BLACK);
        // Cùng chữ ngoài viewport: hợp thẳng lên nền, không suy giảm đôi, ra 6:1 và đạt.
        let mut l = DisplayList::new();
        text(&mut l, 5.0, 5.0, "ghost", Color::new(1.0, 1.0, 1.0, 0.25));
        assert!(audit_text_contrast(&l, Color::BLACK).is_empty());
    }

    #[test]
    fn audit_viewport_text_is_measured_against_the_viewport_interior_on_a_changing_backdrop() {
        // Viewport nền đen α 0,5, nền dưới trắng ở x < 150 và đen ở x >= 150. Chữ trắng α 0,5 trong viewport:
        // texture: nền tuyến tính 0 / α 0,5; pixel chữ 0,5 / α 0,75.
        // Trên nửa trắng: nền thấy 0,5; chữ thấy 0,5 * 0,75 + 1 * 0,25 = 0,625; tương phản 0,675 / 0,55.
        // Trên nửa đen: nền thấy 0; chữ thấy 0,375; tương phản 0,425 / 0,05 = 8,5 nên đạt.
        let build = |x: f32| {
            let mut content = DisplayList::new();
            text(&mut content, x, 4.0, "t", Color::new(1.0, 1.0, 1.0, 0.5));
            let mut l = DisplayList::new();
            fill(&mut l, rect(0.0, 0.0, 150.0, 200.0), Color::WHITE);
            fill(&mut l, rect(150.0, 0.0, 150.0, 200.0), Color::BLACK);
            l.push_viewport(ViewportPrimitive::new(
                rect(100.0, 50.0, 100.0, 100.0),
                Color::new(0.0, 0.0, 0.0, 0.5),
                content,
            ));
            l
        };
        let issues = audit_text_contrast(&build(10.0), Color::BLACK);
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert!((lin(issues[0].bg) - 0.5).abs() < 1e-4, "{:?}", issues[0].bg);
        assert!(
            (f64::from(issues[0].ratio) - 0.675 / 0.55).abs() < 1e-3,
            "{}",
            issues[0].ratio
        );
        assert!(audit_text_contrast(&build(60.0), Color::BLACK).is_empty());
    }

    #[test]
    fn audit_opaque_text_in_translucent_viewport_shows_its_own_color() {
        // Chữ đục ghi đè texture nên pixel chữ ra đúng màu chữ dù viewport trong suốt: kết quả như ngoài viewport.
        let mut content = DisplayList::new();
        text(&mut content, 5.0, 5.0, "solid", hex(0x1C1C1C));
        let mut l = DisplayList::new();
        fill(&mut l, rect(0.0, 0.0, 200.0, 200.0), Color::BLACK);
        l.push_viewport(ViewportPrimitive::new(
            rect(0.0, 0.0, 100.0, 100.0),
            Color::new(0.0, 0.0, 0.0, 0.0),
            content,
        ));
        let issues = audit_text_contrast(&l, Color::BLACK);
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert!(
            (issues[0].ratio - contrast_ratio(hex(0x1C1C1C), Color::BLACK)).abs() < 1e-4,
            "{}",
            issues[0].ratio
        );
    }

    #[test]
    fn rounded_rect_contains_only_points_inside_the_corner_arc() {
        let r = rect(0.0, 0.0, 100.0, 100.0);
        assert!(in_rounded(r, 20.0, Point::new(50.0, 50.0)));
        assert!(in_rounded(r, 20.0, Point::new(1.0, 50.0)));
        assert!(!in_rounded(r, 20.0, Point::new(1.0, 1.0)));
        assert!(!in_rounded(r, 20.0, Point::new(99.0, 99.0)));
        // Trên cung: (20 - 14,14, 20 - 14,14) cách tâm (20, 20) đúng 20 nên nằm trong.
        assert!(in_rounded(r, 20.0, Point::new(5.9, 5.9)));
        assert!(!in_rounded(r, 20.0, Point::new(5.8, 5.8)));
        // Bán kính 0 là góc vuông; ngoài hộp luôn ngoài.
        assert!(in_rounded(r, 0.0, Point::new(0.0, 0.0)));
        assert!(!in_rounded(r, 20.0, Point::new(-1.0, 50.0)));
    }

    #[test]
    fn audit_probe_in_a_rounded_corner_sees_the_color_below_the_rect() {
        // Rect đen bo góc 20 trên nền trắng; chữ tối ở góc trên-trái: điểm thăm dò (1, 1) nằm ngoài cung bo
        // nên nền là trắng và đạt; cùng chữ ở giữa rect (nền đen) bị báo.
        let build = |x: f32, y: f32, radius: f32| {
            let mut l = DisplayList::new();
            fill(&mut l, rect(0.0, 0.0, 200.0, 200.0), Color::WHITE);
            l.push_rect(
                RectPrimitive::new(rect(0.0, 0.0, 100.0, 100.0), Color::BLACK).rounded(radius),
            );
            text(&mut l, x, y, "c", hex(0x1C1C1C));
            l
        };
        assert!(audit_text_contrast(&build(0.0, 0.0, 20.0), Color::WHITE).is_empty());
        assert_eq!(
            audit_text_contrast(&build(0.0, 0.0, 0.0), Color::WHITE).len(),
            1
        );
        assert_eq!(
            audit_text_contrast(&build(49.0, 49.0, 20.0), Color::WHITE).len(),
            1
        );
        // Bán kính quá lớn bị giới hạn về nửa cạnh ngắn như engine (thành hình tròn): góc vẫn trắng.
        assert!(audit_text_contrast(&build(0.0, 0.0, 1000.0), Color::WHITE).is_empty());
        // Bán kính NaN coi là 0 (góc vuông).
        assert_eq!(
            audit_text_contrast(&build(0.0, 0.0, f32::NAN), Color::WHITE).len(),
            1
        );
    }

    #[test]
    fn audit_probes_along_the_first_line_and_reports_the_worst_backdrop() {
        // Nền trắng tới x = 20, đen từ x = 20; chữ tối cỡ 14 gốc (0, 0).
        let page = |s: &str| {
            let mut l = DisplayList::new();
            fill(&mut l, rect(0.0, 0.0, 400.0, 30.0), Color::WHITE);
            fill(&mut l, rect(20.0, 0.0, 380.0, 30.0), Color::BLACK);
            text(&mut l, 0.0, 0.0, s, hex(0x1C1C1C));
            audit_text_contrast(&l, Color::WHITE)
        };
        // 12 ký tự: cận dưới chiều rộng 12 × 14 × 0,25 = 42 dp, điểm thăm dò ở x = 1, 21, 41: điểm đầu trên
        // nền trắng đạt, nhưng các điểm sau nằm trên nền đen nên bị báo, kèm nền xấu nhất (đen).
        let issues = page("abcdefghijkl");
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].bg, Color::BLACK);
        assert!(issues[0].ratio < WCAG_AA_NORMAL_TEXT);
        // Chữ ngắn (cận dưới 2 ký tự × 3,5 = 7 dp) kết thúc trước chỗ đổi nền: không báo thừa.
        assert!(page("ab").is_empty());
    }

    #[test]
    fn probe_points_skip_points_outside_the_clip_and_duplicates() {
        let origin = Point::new(0.0, 0.0);
        let first = Point::new(1.0, 1.0);
        assert_eq!(
            probe_points(first, origin, 42.0, None),
            vec![first, Point::new(21.0, 1.0), Point::new(41.0, 1.0)]
        );
        // Clip tới x = 30: điểm x = 41 nằm ngoài clip nên bỏ.
        let clip = Some(rect(0.0, 0.0, 30.0, 30.0));
        assert_eq!(
            probe_points(first, origin, 42.0, clip),
            vec![first, Point::new(21.0, 1.0)]
        );
        // Dòng quá ngắn (hoặc tự xuống dòng: rộng 0): chỉ điểm đầu.
        assert_eq!(probe_points(first, origin, 2.0, None), vec![first]);
        assert_eq!(probe_points(first, origin, 0.0, None), vec![first]);
    }

    #[test]
    fn first_line_min_width_stops_at_hard_breaks_and_ignores_wrapped_text() {
        let style = TextStyle::new(10.0);
        assert_eq!(first_line_min_width("abcd", &style, &[]), 10.0);
        assert_eq!(first_line_min_width("ab\ncdefgh", &style, &[]), 5.0);
        // Span nhỏ hơn hạ cận dưới; tự xuống dòng: không biết, trả 0.
        let small = [Span::new(0..1).with_size(4.0)];
        assert_eq!(first_line_min_width("abcd", &style, &small), 4.0);
        assert_eq!(
            first_line_min_width("abcd", &style.with_max_width(50.0), &[]),
            0.0
        );
    }

    #[test]
    fn short_text_far_before_the_clip_is_not_probed_but_long_text_reaching_it_is() {
        let clipped = |x: f32, s: &str| {
            let mut inner = DisplayList::new();
            fill(&mut inner, rect(0.0, 0.0, 200.0, 200.0), hex(0x000000));
            text(&mut inner, x, 5.0, s, hex(0x1C1C1C));
            let mut l = DisplayList::new();
            l.push_clip(
                ClipGroup::new(ClipShape::Rect(rect(0.0, 0.0, 50.0, 50.0)), inner).unwrap(),
            );
            audit_text_contrast(&l, Color::WHITE)
        };
        // Chữ ngắn gốc x = -1000 (14 dp, 4 ký tự: rộng tối đa 224 dp) kết thúc rất xa trước clip: không hiện.
        assert!(clipped(-1000.0, "abcd").is_empty());
        // Gốc x = -10: chữ ngắn lẫn chữ dài đều kéo vào clip, nên vẫn bị báo.
        assert_eq!(clipped(-10.0, "abcd").len(), 1);
        assert_eq!(clipped(-10.0, "a long line of text").len(), 1);
        // Chữ rất dài gốc x = -1000: theo cận trên vẫn có thể chạm clip, nên báo (không bỏ sót).
        assert_eq!(clipped(-1000.0, &"x".repeat(400)).len(), 1);
    }

    #[test]
    fn probe_point_uses_the_text_box_not_an_infinite_one() {
        let clip = Some(rect(0.0, 0.0, 50.0, 50.0));
        let boxed = Size::new(100.0, 20.0);
        // Hộp chữ x = -1000..-900 không giao clip 0..50.
        assert_eq!(
            probe_point(Point::new(-1000.0, 5.0), boxed, 0.0, clip),
            None
        );
        // Hộp chữ y = -100..-80 kết thúc trước clip.
        assert_eq!(probe_point(Point::new(5.0, -100.0), boxed, 0.0, clip), None);
        // Hộp chữ x = -10..90 giao clip: thăm dò dời tới mép clip.
        assert_eq!(
            probe_point(Point::new(-10.0, 5.0), boxed, 0.0, clip),
            Some(Point::new(0.0, 6.0))
        );
        // Hộp vô hạn (cỡ chữ không hợp lệ) giữ hành vi cũ.
        let inf = Size::new(f32::INFINITY, f32::INFINITY);
        assert_eq!(
            probe_point(Point::new(-1000.0, 5.0), inf, f32::INFINITY, clip),
            Some(Point::new(0.0, 6.0))
        );
    }

    #[test]
    fn text_extent_bound_grows_with_span_size_lines_and_wrapping() {
        let style = TextStyle::new(10.0);
        assert_eq!(text_extent_bound("ab", &style, &[]), Size::new(80.0, 20.0));
        // Span lớn hơn làm cỡ chữ lớn nhất tăng (kẹp ở MAX_FONT_DP).
        let big = text_extent_bound("ab", &style, &[Span::new(0..1).with_size(1.0e6)]);
        assert_eq!(big, Size::new(2.0 * MAX_FONT_DP * 4.0, MAX_FONT_DP * 2.0));
        // Xuống dòng cứng tăng chiều cao; có max_width thì tối đa một ký tự mỗi dòng.
        assert_eq!(text_extent_bound("a\nb", &style, &[]).height, 40.0);
        // Engine cũng ngắt dòng ở các dấu tách U+001C..U+001E.
        for separator in ['\u{1c}', '\u{1d}', '\u{1e}'] {
            let shown = format!("a{separator}b");
            assert_eq!(text_extent_bound(&shown, &style, &[]).height, 40.0);
        }
        assert_eq!(
            text_extent_bound("abc", &style.with_max_width(10.0), &[]).height,
            60.0
        );
        // Cỡ chữ không hợp lệ: hộp vô hạn.
        assert!(
            text_extent_bound("ab", &TextStyle::new(f32::NAN), &[])
                .width
                .is_infinite()
        );
        assert!(
            text_extent_bound("ab", &TextStyle::new(0.0), &[])
                .height
                .is_infinite()
        );
    }

    #[test]
    fn audit_validates_spans_on_the_cut_text_like_the_engine() {
        // Chữ đen trên nền trắng; span trắng 0..1 và span rỗng 1..1. Trên chuỗi đầy đủ "ab", span rỗng làm
        // engine bỏ cả tập: chữ đen, đạt. Ngân sách chỉ đủ 1 ký tự: engine cắt thành "a" TRƯỚC, span 1..1 bắt
        // đầu ở cuối chuỗi nên bị bỏ riêng, span trắng 0..1 còn hiệu lực: "a" trắng trên trắng, bị báo.
        let mut l = white_page();
        raw_spans_text(
            &mut l,
            "ab",
            Color::BLACK,
            vec![coloured(0..1, Color::WHITE), coloured(1..1, Color::WHITE)],
        );
        assert!(audit_with_char_limit(&l, Color::WHITE, 2).is_empty());
        let issues = audit_with_char_limit(&l, Color::WHITE, 1);
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(issues[0].text, "a");
        assert_eq!(issues[0].fg, Color::WHITE);
        // Chiều ngược lại: chữ trắng, span đen 0..1 + span rỗng 1..1. Đủ ngân sách: bỏ cả tập, chữ trắng, bị
        // báo. Cắt còn "a": span đen có hiệu lực, đạt.
        let mut l = white_page();
        raw_spans_text(
            &mut l,
            "ab",
            Color::WHITE,
            vec![coloured(0..1, Color::BLACK), coloured(1..1, Color::BLACK)],
        );
        assert_eq!(audit_with_char_limit(&l, Color::WHITE, 2).len(), 1);
        assert!(audit_with_char_limit(&l, Color::WHITE, 1).is_empty());
    }

    #[test]
    fn audit_clips_spans_that_straddle_or_follow_the_cut() {
        // Span trắng 1..4 vắt qua chỗ cắt (còn 2 ký tự): bị cắt còn 1..2, vẫn hợp lệ. Chữ đen "a" đạt, "b"
        // trắng bị báo và issue chỉ chứa phần được vẽ.
        let mut l = white_page();
        raw_spans_text(
            &mut l,
            "abcd",
            Color::BLACK,
            vec![coloured(1..4, Color::WHITE)],
        );
        let issues = audit_with_char_limit(&l, Color::WHITE, 2);
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(issues[0].text, "b");
        // Span hoàn toàn sau chỗ cắt bị bỏ riêng: chỉ còn màu đoạn (đen), đạt. Không cắt thì "d" trắng bị báo.
        let mut l = white_page();
        raw_spans_text(
            &mut l,
            "abcd",
            Color::BLACK,
            vec![coloured(3..4, Color::WHITE)],
        );
        assert!(audit_with_char_limit(&l, Color::WHITE, 2).is_empty());
        assert_eq!(audit_with_char_limit(&l, Color::WHITE, 4).len(), 1);
        // Chỗ cắt ở ranh giới KÝ TỰ, không phải byte: "éa" cắt còn "é" (2 byte), span 0..2 hợp lệ.
        let mut l = white_page();
        raw_spans_text(
            &mut l,
            "éa",
            Color::BLACK,
            vec![coloured(0..2, Color::WHITE)],
        );
        let issues = audit_with_char_limit(&l, Color::WHITE, 1);
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(issues[0].text, "é");
        // Span sai chỉ nằm sau chỗ cắt không làm mất span hợp lệ ở trước nó; không cắt thì mất cả tập.
        let mut l = white_page();
        raw_spans_text(
            &mut l,
            "abcd",
            Color::WHITE,
            vec![coloured(0..2, Color::BLACK), coloured(3..3, Color::BLACK)],
        );
        assert!(audit_with_char_limit(&l, Color::WHITE, 2).is_empty());
        assert_eq!(audit_with_char_limit(&l, Color::WHITE, 4).len(), 1);
    }

    #[test]
    fn drawn_text_cuts_at_a_char_boundary() {
        assert_eq!(drawn_text("éaé", 0), "");
        assert_eq!(drawn_text("éaé", 1), "é");
        assert_eq!(drawn_text("éaé", 2), "éa");
        assert_eq!(drawn_text("éaé", 3), "éaé");
        assert_eq!(drawn_text("éaé", 99), "éaé");
    }

    fn raw_spans_text(list: &mut DisplayList, s: &str, color: Color, spans: Vec<Span>) {
        let mut t = TextPrimitive::new(Point::new(10.0, 5.0), s, color, TextStyle::new(14.0));
        // Gán thẳng trường `spans` (bỏ qua `with_spans`) như dữ liệu sai thật có thể gặp.
        t.spans = spans;
        list.push_text(t);
    }

    fn coloured(range: std::ops::Range<usize>, c: Color) -> Span {
        let mut span = Span::new(range);
        span.color = Some(c);
        span
    }

    fn white_page() -> DisplayList {
        let mut l = DisplayList::new();
        fill(&mut l, rect(0.0, 0.0, 200.0, 30.0), Color::WHITE);
        l
    }

    #[test]
    fn audit_drops_every_span_when_two_spans_overlap_like_the_engine() {
        // Chữ trắng trên nền trắng; hai span đen chồng nhau: engine bỏ CẢ HAI và vẽ chữ trắng. Audit không
        // được mượn span đen thứ nhất để báo đạt.
        let mut l = white_page();
        raw_spans_text(
            &mut l,
            "abcdef",
            Color::WHITE,
            vec![coloured(0..4, Color::BLACK), coloured(2..6, Color::BLACK)],
        );
        let issues = audit_text_contrast(&l, Color::WHITE);
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(issues[0].text, "abcdef");
        assert_eq!(issues[0].fg, Color::WHITE);
        // Span không chồng thì cùng dữ liệu đó đạt cho phần được phủ.
        let mut l = white_page();
        raw_spans_text(
            &mut l,
            "abcdef",
            Color::WHITE,
            vec![coloured(0..3, Color::BLACK), coloured(3..6, Color::BLACK)],
        );
        assert!(audit_text_contrast(&l, Color::WHITE).is_empty());
    }

    #[test]
    fn audit_clips_a_span_past_the_end_but_keeps_it() {
        // end vượt chuỗi bị cắt về cuối chuỗi: span đen phủ "cd", còn "ab" giữ màu trắng và bị báo.
        let mut l = white_page();
        raw_spans_text(
            &mut l,
            "abcd",
            Color::WHITE,
            vec![coloured(2..99, Color::BLACK)],
        );
        let issues = audit_text_contrast(&l, Color::WHITE);
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(issues[0].text, "ab");
        // Span bắt đầu ở hoặc sau cuối chuỗi (kể cả rỗng ở đó) bị bỏ riêng, không làm mất span hợp lệ khác.
        let mut l = white_page();
        raw_spans_text(
            &mut l,
            "ab",
            Color::WHITE,
            vec![
                coloured(0..2, Color::BLACK),
                coloured(2..9, hex(0xF0F0F0)),
                coloured(7..7, hex(0xF0F0F0)),
            ],
        );
        assert!(audit_text_contrast(&l, Color::WHITE).is_empty());
    }

    #[test]
    fn audit_drops_every_span_when_one_cuts_a_character() {
        // "é" dài 2 byte; span 0..1 cắt giữa ký tự nên engine bỏ mọi span (kể cả span đen hợp lệ).
        let mut l = white_page();
        raw_spans_text(
            &mut l,
            "éa",
            Color::WHITE,
            vec![coloured(0..1, Color::BLACK), coloured(2..3, Color::BLACK)],
        );
        let issues = audit_text_contrast(&l, Color::WHITE);
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(issues[0].text, "éa");
    }

    #[test]
    fn audit_drops_every_span_for_an_empty_reversed_or_bad_size_span() {
        let reversed = (3, 2); // cố ý start > end (clippy chặn literal `3..2`)
        let bad: Vec<Span> = vec![
            Span::new(1..1),
            Span::new(reversed.0..reversed.1),
            Span::new(0..2).with_size(f32::NAN),
            Span::new(0..2).with_size(0.0),
            Span::new(0..2).with_size(-1.0),
        ];
        for b in bad {
            let mut l = white_page();
            raw_spans_text(
                &mut l,
                "abcd",
                Color::WHITE,
                vec![coloured(0..4, Color::BLACK), b.clone()],
            );
            let issues = audit_text_contrast(&l, Color::WHITE);
            assert_eq!(issues.len(), 1, "{b:?}: {issues:?}");
            assert_eq!(issues[0].fg, Color::WHITE);
        }
    }

    #[test]
    fn audit_skips_text_the_engine_does_not_draw_for_a_bad_base_size() {
        // Chữ trắng trên nền trắng sẽ bị báo ở cỡ hợp lệ; cỡ NaN, vô cực, 0, âm: engine không vẽ gì nên
        // không báo và không panic (kể cả khi có span).
        for size in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -1.0] {
            for spans in [vec![], vec![coloured(0..2, Color::WHITE)]] {
                let mut l = white_page();
                let mut t = TextPrimitive::new(
                    Point::new(10.0, 5.0),
                    "abcd",
                    Color::WHITE,
                    TextStyle::new(size),
                );
                t.spans = spans;
                l.push_text(t);
                assert!(
                    audit_text_contrast(&l, Color::WHITE).is_empty(),
                    "size {size}"
                );
            }
        }
        let mut l = white_page();
        text(&mut l, 10.0, 5.0, "abcd", Color::WHITE);
        assert_eq!(audit_text_contrast(&l, Color::WHITE).len(), 1);
    }

    fn many_colour_spans(n: usize) -> TextPrimitive {
        let text = "a".repeat(n);
        let spans: Vec<Span> = (0..n)
            .map(|i| coloured(i..i + 1, Color::new(i as f32 / n as f32, 0.0, 0.0, 1.0)))
            .collect();
        let mut t = TextPrimitive::new(Point::default(), &text, Color::BLACK, TextStyle::new(14.0));
        t.spans = spans;
        t
    }

    #[test]
    fn effective_colors_keeps_every_distinct_span_colour() {
        // Kiểm tính đúng với cỡ nhỏ (không đo thời gian: đồng hồ thật làm test flaky trên CI).
        let n = 1_000_usize;
        let t = many_colour_spans(n);
        let (colors, kept) = effective_colors(&t, DEFAULT_MAX_DRAWN_CHARS);
        assert_eq!(colors.len(), n);
        assert_eq!(kept.len(), n);
        assert!(colors.iter().all(|(_, piece)| piece == "a"));
    }

    #[test]
    fn audit_shares_the_backdrop_between_all_colours_of_one_text() {
        // Mỗi màu hiệu lực của một đoạn chữ cho kết quả như khi đoạn đó chỉ có màu ấy: nền tính một lần
        // dùng chung phải cho đúng số cũ (rect đục, rect trong suốt, viewport trong suốt).
        let page = |color: Color, spans: Vec<Span>| {
            let mut l = DisplayList::new();
            fill(&mut l, rect(0.0, 0.0, 200.0, 30.0), hex(0x336699));
            fill(
                &mut l,
                rect(0.0, 0.0, 200.0, 30.0),
                Color::new(1.0, 1.0, 1.0, 0.3),
            );
            let mut inner = DisplayList::new();
            fill(&mut inner, rect(0.0, 0.0, 100.0, 30.0), hex(0x112233));
            let mut t =
                TextPrimitive::new(Point::new(2.0, 2.0), "abc", color, TextStyle::new(14.0));
            t.spans = spans;
            inner.push_text(t);
            l.push_viewport(ViewportPrimitive::new(
                rect(10.0, 0.0, 100.0, 30.0),
                Color::new(0.0, 0.0, 0.0, 0.5),
                inner,
            ));
            audit_text_contrast(&l, Color::WHITE)
        };
        let (c0, c1, c2) = (hex(0x223344), hex(0x443322), hex(0x334455));
        let mixed = page(c0, vec![coloured(1..2, c1), coloured(2..3, c2)]);
        for (color, piece) in [(c0, "a"), (c1, "b"), (c2, "c")] {
            let alone = page(color, vec![]);
            let issue = mixed.iter().find(|i| i.fg == color);
            let alone = alone.first();
            assert_eq!(issue.is_some(), alone.is_some(), "{piece}");
            if let (Some(a), Some(b)) = (issue, alone) {
                assert_eq!(a.ratio, b.ratio, "{piece}");
                assert_eq!(a.bg, b.bg, "{piece}");
                assert_eq!(a.text, piece);
            }
        }
    }

    /// Đo thời gian (chạy tay: `cargo test -p macon-ui --release -- --ignored bench_`): không chạy mặc định vì
    /// phép đo theo đồng hồ thật phụ thuộc tải máy.
    #[test]
    #[ignore = "bench: đo theo đồng hồ thật, chạy tay"]
    fn bench_effective_colors_with_100k_distinct_span_colours() {
        let n = 100_000_usize;
        let t = many_colour_spans(n);
        let start = std::time::Instant::now();
        let (colors, kept) = effective_colors(&t, DEFAULT_MAX_DRAWN_CHARS);
        let took = start.elapsed();
        eprintln!("effective_colors({n} spans): {took:?}");
        assert_eq!(colors.len(), n);
        assert_eq!(kept.len(), n);
        // Chỉ in thời gian; không có ngưỡng vì phụ thuộc tải và tốc độ máy. Bản quét tuyến tính mỗi span
        // (bình phương) cần ~5e9 phép so màu, nên mốc so sánh là hàng giây so với hàng chục mili giây.
    }

    /// Đo cả đường audit: nhiều rect phía trước và nhiều màu span (chạy tay, xem trên).
    #[test]
    #[ignore = "bench: đo theo đồng hồ thật, chạy tay"]
    fn bench_audit_with_many_rects_and_many_span_colours() {
        let mut l = DisplayList::new();
        for i in 0..2_000 {
            fill(&mut l, rect(i as f32 * 0.1, 0.0, 300.0, 30.0), Color::WHITE);
        }
        l.push_text(many_colour_spans(20_000));
        let start = std::time::Instant::now();
        let issues = audit_text_contrast(&l, Color::WHITE);
        eprintln!("audit(2000 rects, 20000 colours): {:?}", start.elapsed());
        assert!(!issues.is_empty());
    }

    #[test]
    fn effective_colors_merges_equal_colours_including_signed_zero() {
        let mut t = TextPrimitive::new(
            Point::default(),
            "abcd",
            Color::new(0.0, 0.0, 0.0, 1.0),
            TextStyle::new(14.0),
        );
        t.spans = vec![coloured(0..1, Color::new(-0.0, 0.0, 0.0, 1.0))];
        let (colors, _) = effective_colors(&t, DEFAULT_MAX_DRAWN_CHARS);
        assert_eq!(colors.len(), 1, "{colors:?}");
        assert_eq!(colors[0].1, "abcd");
    }

    #[test]
    fn drawn_spans_agrees_with_the_engine_validation() {
        // Với span nằm trong chuỗi, tập hợp lệ theo `with_spans` của engine <=> audit giữ nguyên cả tập.
        let text = "aé b";
        let cases: Vec<Vec<Span>> = vec![
            vec![],
            vec![Span::new(0..1)],
            vec![Span::new(0..1), Span::new(1..3), Span::new(3..4)],
            vec![Span::new(0..2)],
            vec![Span::new(2..3)],
            vec![Span::new(0..3), Span::new(2..4)],
            vec![Span::new(2..4), Span::new(0..2)],
            vec![Span::new(1..1)],
            vec![Span::new(0..1).with_size(f32::INFINITY)],
            vec![Span::new(0..1).with_size(12.0)],
        ];
        for spans in cases {
            let ok = TextPrimitive::new(Point::default(), text, Color::BLACK, TextStyle::new(14.0))
                .with_spans(spans.clone())
                .is_ok();
            assert_eq!(
                drawn_spans(text, &spans).len() == spans.len(),
                ok,
                "{spans:?}"
            );
        }
    }

    // ---- Canh lề (#145) ----

    use crate::engine::text::TextSystem;

    const ALIGNS: [TextAlign; 5] = [
        TextAlign::Start,
        TextAlign::Left,
        TextAlign::Center,
        TextAlign::Right,
        TextAlign::End,
    ];

    fn aligned(x: f32, s: &str, width: Option<f32>, align: TextAlign) -> TextPrimitive {
        let mut style = TextStyle::new(14.0).with_align(align);
        if let Some(w) = width {
            style = style.with_max_width(w);
        }
        TextPrimitive::new(Point::new(x, 5.0), s, Color::BLACK, style)
    }

    /// Số lỗi của chữ đen `t` trên trang trắng có các dải đen `bands` (từ x tới x).
    fn issues_over_bands(t: &TextPrimitive, bands: &[(f32, f32)]) -> usize {
        let mut l = DisplayList::new();
        for &(from, to) in bands {
            fill(&mut l, rect(from, 0.0, to - from, 500.0), Color::BLACK);
        }
        l.push_text(t.clone());
        audit_text_contrast(&l, Color::WHITE).len()
    }

    #[test]
    fn audit_probes_aligned_text_where_the_engine_puts_its_first_line() {
        // Vị trí thật lấy từ bố cục của engine: nền đen đúng dưới dòng đầu thì phải báo, nền đen ở mọi chỗ
        // khác thì không. Phông không có chữ Do Thái, nhưng hướng dòng không phụ thuộc glyph.
        let mut fonts = TextSystem::with_font_data(
            include_bytes!("../examples/gallery_render/fonts/BeVietnamPro-Regular.ttf").to_vec(),
        )
        .expect("nạp được phông kèm repo");
        let cases = [
            ("Hello", Some(300.0)),
            ("שלום", Some(300.0)),
            ("12 שלום", Some(300.0)),
            ("one two three four five six", Some(80.0)),
            ("שלום שלום שלום שלום שלום", Some(80.0)),
            // Khung hẹp hơn một ký tự: dòng không dời.
            ("W", Some(3.0)),
            ("ש", Some(3.0)),
            // Một dòng, không có khung: canh lề không dời gì. Giá trị quá lớn cũng là không có khung.
            ("Hello", None),
            ("Hello", Some(f32::INFINITY)),
        ];
        for (s, width) in cases {
            for align in ALIGNS {
                let t = aligned(40.0, s, width, align);
                let layout = fonts.layout_text(s, &t.style, &[]).expect("dàn được");
                let rects = layout.selection_rects(0..s.len()).expect("chọn được");
                let top = rects[0].origin.y;
                let (left, right) = rects
                    .iter()
                    .filter(|r| r.origin.y == top)
                    .fold((f32::INFINITY, f32::NEG_INFINITY), |(l, r), b| {
                        (l.min(b.origin.x), r.max(b.origin.x + b.size.width))
                    });
                let (left, right) = (40.0 + left, 40.0 + right);
                let what = format!("{s:?} {width:?} {align:?}: dòng đầu {left}..{right}");
                assert_eq!(issues_over_bands(&t, &[(left, right)]), 1, "sót, {what}");
                let around = [(-1000.0, left), (right, 2000.0)];
                assert_eq!(issues_over_bands(&t, &around), 0, "báo thừa, {what}");
            }
        }
    }

    #[test]
    fn audit_does_not_drop_aligned_text_as_clipped_when_it_shows_far_from_the_origin() {
        // Khung rộng 1000 dp: chữ ngắn nằm xa gốc, ngoài hộp ước lượng tính từ gốc.
        for (align, s, area) in [
            (TextAlign::Right, "ab", rect(960.0, 0.0, 40.0, 40.0)),
            (TextAlign::End, "ab", rect(960.0, 0.0, 40.0, 40.0)),
            (TextAlign::Center, "ab", rect(480.0, 0.0, 40.0, 40.0)),
            (TextAlign::Start, "שב", rect(960.0, 0.0, 40.0, 40.0)),
        ] {
            let t = aligned(0.0, s, Some(1000.0), align);
            let clipped = |area: Rect| {
                let mut inner = DisplayList::new();
                inner.push_text(t.clone());
                let mut l = DisplayList::new();
                l.push_clip(ClipGroup::new(ClipShape::Rect(area), inner).unwrap());
                audit_text_contrast(&l, Color::BLACK).len()
            };
            assert_eq!(clipped(area), 1, "{align:?} {s:?}");
            // Clip chỉ giữ phần quanh gốc: chữ không hiện nên không báo.
            assert_eq!(clipped(rect(0.0, 0.0, 40.0, 40.0)), 0, "{align:?} {s:?}");
        }
    }

    #[test]
    fn audit_moves_the_probe_of_partly_clipped_aligned_text_to_the_nearest_visible_point() {
        // Chữ canh phải tới x = 200; clip cắt ở 190. Hộp ước lượng rộng hơn chữ nhiều, nên phải đọc nền ở gần
        // mép phải còn hiện (đen), không phải ở mép trái của hộp (trắng).
        let mut inner = DisplayList::new();
        fill(&mut inner, rect(180.0, 0.0, 10.0, 40.0), Color::BLACK);
        inner.push_text(aligned(0.0, "abcd", Some(200.0), TextAlign::Right));
        let mut l = DisplayList::new();
        let shape = ClipShape::Rect(rect(0.0, 0.0, 190.0, 40.0));
        l.push_clip(ClipGroup::new(shape, inner).unwrap());
        assert_eq!(audit_text_contrast(&l, Color::WHITE).len(), 1);
    }

    #[test]
    fn audit_moves_the_probe_of_right_aligned_text_out_of_a_cut_corner() {
        // Chữ canh phải kết thúc trong góc phải đã cắt: điểm dời phải ở phần còn hiện gần đó (đen), không ở
        // nửa trái của thẻ (trắng).
        let area = rect(0.0, 0.0, 200.0, 200.0);
        let mut inner = DisplayList::new();
        fill(&mut inner, area, Color::WHITE);
        fill(&mut inner, rect(120.0, 0.0, 80.0, 60.0), Color::BLACK);
        inner.push_text(aligned(0.0, "abcdefgh", Some(200.0), TextAlign::Right));
        let l = rounded_clip(area, 40.0, inner);
        let issues = audit_text_contrast(&l, Color::WHITE);
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(issues[0].bg, Color::BLACK);
    }

    #[test]
    fn audit_probes_the_width_of_the_longest_line_when_a_shorter_first_line_is_shifted() {
        // Không có khung thì dòng ngắn dời theo dòng dài nhất: 20 ký tự cỡ 14 rộng ít nhất 70 dp.
        let s = "ab\nabcdefghijklmnopqrst";
        let band = [(60.0, 70.0)];
        for align in [TextAlign::Center, TextAlign::Right, TextAlign::End] {
            assert_eq!(issues_over_bands(&aligned(0.0, s, None, align), &band), 1);
        }
        for align in [TextAlign::Start, TextAlign::Left] {
            assert_eq!(issues_over_bands(&aligned(0.0, s, None, align), &band), 0);
        }
    }
}
