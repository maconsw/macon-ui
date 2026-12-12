//! Layout cấp cao dựng trên layout của engine (Split, Dock, Responsive...).
//!
//! Hiện có (experimental): trait đo chữ [`TextMeasure`] và bản đo giả xác định [`FixedAdvanceMeasure`] để
//! test layout không cần font hay GPU; các kiểu layout dùng chung ([`Length`], [`Insets`], [`Align`],
//! [`Justify`], [`LayoutProps`], [`LayoutTree`]); hàm [`layout`] là bản **giữ chỗ** chạy đúng nhưng đơn
//! giản (thuật toán flex thật ở U3).

use std::collections::HashMap;
use std::fmt;

use crate::components::{Element, ElementKind};
use crate::engine::geometry::{Point, Rect, Size};
use crate::engine::text::{MAX_FONT_DP, TextStyle};
use crate::id::WidgetId;
use crate::runtime::{ReconcileError, UiRuntime, resolve_ids};
use crate::themes::Theme;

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

// ---------------------------------------------------------------------------------------------
// Kiểu layout dùng chung (thuật toán thật ở U3)
// ---------------------------------------------------------------------------------------------

/// Experimental: Kích thước của một widget theo một trục.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum Length {
    /// Vừa nội dung (kích thước nội tại cộng padding).
    Hug,
    /// Cố định (dp).
    Fixed(f32),
    /// Chiếm phần còn lại của cha, theo trọng số (≥ 0; trọng số không hợp lệ được U3 coi là 0).
    Fill(f32),
}

/// Experimental: Khoảng đệm bốn cạnh (dp).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[non_exhaustive]
pub struct Insets {
    /// Cạnh trên.
    pub top: f32,
    /// Cạnh phải.
    pub right: f32,
    /// Cạnh dưới.
    pub bottom: f32,
    /// Cạnh trái.
    pub left: f32,
}

impl Insets {
    /// Experimental: Không đệm.
    pub const ZERO: Self = Self::all(0.0);

    /// Experimental: Cùng một giá trị cả bốn cạnh.
    pub const fn all(v: f32) -> Self {
        Self::new(v, v, v, v)
    }

    /// Experimental: `h` cho trái và phải, `v` cho trên và dưới.
    pub const fn symmetric(h: f32, v: f32) -> Self {
        Self::new(v, h, v, h)
    }

    /// Experimental: Theo thứ tự trên, phải, dưới, trái (như CSS).
    pub const fn new(top: f32, right: f32, bottom: f32, left: f32) -> Self {
        Self {
            top,
            right,
            bottom,
            left,
        }
    }

    /// Tổng bề ngang (trái + phải).
    fn horizontal(&self) -> f32 {
        sane(self.left) + sane(self.right)
    }

    /// Tổng bề dọc (trên + dưới).
    fn vertical(&self) -> f32 {
        sane(self.top) + sane(self.bottom)
    }
}

/// Experimental: Căn con theo trục phụ (ngang, khi trục chính là dọc).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum Align {
    /// Về đầu trục.
    #[default]
    Start,
    /// Giữa.
    Center,
    /// Về cuối trục.
    End,
    /// Giãn hết bề rộng của cha.
    Stretch,
}

/// Experimental: Phân bố con theo trục chính.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum Justify {
    /// Dồn về đầu.
    #[default]
    Start,
    /// Dồn về giữa.
    Center,
    /// Dồn về cuối.
    End,
    /// Chia đều khoảng trống giữa các con.
    SpaceBetween,
}

/// Experimental: Thuộc tính layout của một phần tử (nằm ở cấp [`Element`], đặt bằng builder).
///
/// Mặc định: `Hug`, `Hug`, `min = 0x0`, `max = ∞x∞`, không padding, `gap = 0`, `Start`, `Start`.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct LayoutProps {
    /// Kích thước theo chiều ngang.
    pub width: Length,
    /// Kích thước theo chiều dọc.
    pub height: Length,
    /// Kích thước tối thiểu (dp).
    pub min: Size,
    /// Kích thước tối đa (dp); `∞` là không giới hạn.
    pub max: Size,
    /// Khoảng đệm giữa mép phần tử và vùng nội dung.
    pub padding: Insets,
    /// Khoảng cách giữa các con (dp).
    pub gap: f32,
    /// Căn con theo trục phụ.
    pub align: Align,
    /// Phân bố con theo trục chính.
    pub justify: Justify,
}

impl Default for LayoutProps {
    fn default() -> Self {
        Self {
            width: Length::Hug,
            height: Length::Hug,
            min: Size::new(0.0, 0.0),
            max: Size::new(f32::INFINITY, f32::INFINITY),
            padding: Insets::ZERO,
            gap: 0.0,
            align: Align::Start,
            justify: Justify::Start,
        }
    }
}

/// Experimental: Kết quả layout của một widget. Toạ độ là dp tuyệt đối trong cửa sổ.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct LayoutNode {
    /// Id của widget (cùng id với `resolve_ids`).
    pub id: WidgetId,
    /// Tên loại widget (`ElementKind::tag`).
    pub tag: &'static str,
    /// Hình chữ nhật của widget, đã snap vào pixel vật lý.
    pub rect: Rect,
    /// `rect` trừ padding (nơi đặt con).
    pub content: Rect,
    /// Vùng thấy được sau khi cắt theo các tổ tiên cuộn/cắt; `None` là không bị cắt.
    pub clip: Option<Rect>,
    /// Kích thước nội tại, trước khi áp `Length`/`min`/`max`: hộp chữ của nhãn/nút, hoặc kích thước vừa
    /// khít của vùng chứa.
    pub measured: Size,
    /// Kích thước toàn bộ nội dung của các con (dùng để cuộn): bao hộp của rect thật của các con, tính từ góc
    /// `content`; lớn hơn `content` thì có thể cuộn.
    pub content_size: Size,
    /// Chỉ số của cha trong [`LayoutTree::nodes`]; `None` với gốc.
    pub parent: Option<usize>,
    /// Độ sâu (gốc = 0).
    pub depth: u16,
}

impl LayoutNode {
    /// Experimental: Nút gốc đơn giản cho test dựng tay: `content = rect`, không cắt, `measured = rect.size`,
    /// `content_size` bằng 0, không cha, độ sâu 0. Gán các trường công khai để chỉnh tiếp.
    #[must_use]
    pub fn new(id: WidgetId, tag: &'static str, rect: Rect) -> Self {
        Self {
            id,
            tag,
            rect,
            content: rect,
            clip: None,
            measured: rect.size,
            content_size: Size::new(0.0, 0.0),
            parent: None,
            depth: 0,
        }
    }
}

/// Experimental: Kết quả layout cả cây, theo thứ tự duyệt trước, cùng thứ tự với
/// [`resolve_ids`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LayoutTree {
    nodes: Vec<LayoutNode>,
    index: HashMap<WidgetId, usize>,
}

impl LayoutTree {
    /// Experimental: Dựng cây từ các nút đã theo thứ tự duyệt trước (cùng thứ tự với [`resolve_ids`]). Dùng
    /// cho test vẽ/sự kiện muốn dựng tay một `LayoutTree` mà không qua `layout`.
    pub fn from_nodes(nodes: Vec<LayoutNode>) -> Self {
        let index = nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.id.clone(), i))
            .collect();
        Self { nodes, index }
    }

    /// Experimental: Mọi nút theo thứ tự duyệt trước.
    pub fn nodes(&self) -> &[LayoutNode] {
        &self.nodes
    }

    /// Experimental: Nút của widget `id`, nếu có.
    pub fn get(&self, id: &WidgetId) -> Option<&LayoutNode> {
        self.index.get(id).map(|&i| &self.nodes[i])
    }

    /// Experimental: Số nút.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Experimental: Chưa có nút nào.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
}

/// Experimental: Đầu vào của [`layout`].
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct LayoutInput<'a> {
    /// Kích thước vùng vẽ (dp).
    pub viewport: Size,
    /// Hệ số tỉ lệ (pixel vật lý trên dp), dùng để snap.
    pub scale_factor: f32,
    /// Theme (cỡ chữ, khoảng cách...).
    pub theme: &'a Theme,
}

impl<'a> LayoutInput<'a> {
    /// Experimental: Dựng đầu vào layout.
    pub fn new(viewport: Size, scale_factor: f32, theme: &'a Theme) -> Self {
        Self {
            viewport,
            scale_factor,
            theme,
        }
    }
}

/// Experimental: Lỗi của [`layout`].
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum LayoutError {
    /// Cây không dựng được id (ví dụ trùng khóa).
    Reconcile(ReconcileError),
    /// Viewport không hữu hạn hoặc âm.
    InvalidViewport(Size),
}

impl fmt::Display for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Reconcile(e) => write!(f, "không dựng được cây id: {e}"),
            Self::InvalidViewport(s) => write!(
                f,
                "viewport {}x{} phải hữu hạn, không âm và không quá {MAX_DIMENSION}",
                s.width, s.height
            ),
        }
    }
}

impl std::error::Error for LayoutError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Reconcile(e) => Some(e),
            Self::InvalidViewport(_) => None,
        }
    }
}

impl From<ReconcileError> for LayoutError {
    fn from(e: ReconcileError) -> Self {
        Self::Reconcile(e)
    }
}

/// Experimental: Làm tròn `v` (dp) vào lưới pixel vật lý: `round(v * s) / s`. `scale_factor` không hợp lệ
/// (NaN, vô cực, ≤ 0) hoặc kết quả không hữu hạn thì trả nguyên `v`.
pub fn snap_to_pixel(v: f32, scale_factor: f32) -> f32 {
    if !(scale_factor.is_finite() && scale_factor > 0.0) {
        return v;
    }
    let snapped = (v * scale_factor).round() / scale_factor;
    if snapped.is_finite() { snapped } else { v }
}

/// Experimental: Trần (dp) của mọi chiều dài, khoảng đệm, khoảng cách và viewport mà [`layout`] dùng.
/// Giá trị lớn hơn bị kẹp xuống trần này (viewport lớn hơn bị từ chối), nên cộng dồn độ dài/toạ độ của
/// cây không bao giờ tràn thành vô cực; `layout` không bao giờ phát ra rect không hữu hạn. 10 triệu dp
/// lớn hơn mọi màn hình thật nhiều lần mà `f32` vẫn còn độ chính xác cỡ 1 dp.
pub const MAX_DIMENSION: f32 = 1.0e7;

/// Số hữu hạn trong `[0, MAX_DIMENSION]`; giá trị không hợp lệ (NaN, vô cực) thành 0, giá trị quá lớn
/// bị kẹp về `MAX_DIMENSION`.
fn sane(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, MAX_DIMENSION)
    } else {
        0.0
    }
}

/// Kẹp `v` vào `[min, max]`; `min` không hợp lệ coi là 0, `max` NaN coi là không giới hạn, `max < min`
/// thì `min` thắng.
fn clamp_len(v: f32, min: f32, max: f32) -> f32 {
    let min = sane(min);
    let max = if max.is_nan() {
        f32::INFINITY
    } else {
        max.max(min)
    };
    sane(v).max(min).min(max)
}

/// Snap một hình chữ nhật theo hai cạnh (để hai hình kề nhau không hở hay chồng nhau).
fn snap_rect(r: Rect, scale: f32) -> Rect {
    let x1 = snap_to_pixel(r.origin.x, scale);
    let y1 = snap_to_pixel(r.origin.y, scale);
    let x2 = snap_to_pixel(r.origin.x + r.size.width, scale);
    let y2 = snap_to_pixel(r.origin.y + r.size.height, scale);
    Rect::new(
        Point::new(x1, y1),
        Size::new((x2 - x1).max(0.0), (y2 - y1).max(0.0)),
    )
}

/// Giao hai hình chữ nhật (có thể ra hình rỗng).
fn intersect(a: Rect, b: Rect) -> Rect {
    let x1 = a.origin.x.max(b.origin.x);
    let y1 = a.origin.y.max(b.origin.y);
    let x2 = (a.origin.x + a.size.width).min(b.origin.x + b.size.width);
    let y2 = (a.origin.y + a.size.height).min(b.origin.y + b.size.height);
    Rect::new(
        Point::new(x1, y1),
        Size::new((x2 - x1).max(0.0), (y2 - y1).max(0.0)),
    )
}

/// Kích thước nội tại của chính phần tử (hộp chữ với nhãn/nút, 0 với vùng chứa).
///
/// Không có nhánh `_`: thêm biến thể mới ở `ElementKind` phải thêm nhánh đo ở đây (quy tắc điểm nối).
fn intrinsic_size<Msg>(
    element: &Element<Msg>,
    theme: &Theme,
    measure: &mut dyn TextMeasure,
) -> Size {
    let style = theme.typography.body_style();
    let size = match element.kind() {
        ElementKind::Label { text } => measure.measure(text, &style),
        ElementKind::Button { label, .. } => measure.measure(label, &style),
        ElementKind::Panel
        | ElementKind::Row
        | ElementKind::Column
        | ElementKind::Stack
        | ElementKind::ScrollView => Size::new(0.0, 0.0),
    };
    Size::new(sane(size.width), sane(size.height))
}

/// Experimental: Tính layout cho cả cây. **Bản giữ chỗ** (U3 thay bằng thuật toán flex đầy đủ), nhưng
/// chạy đúng và xác định:
///
/// - Gốc đặt ở `(0, 0)` và chiếm `viewport`; như mọi nút, rect của gốc được snap vào pixel vật lý nên
///   viewport phân số có thể bị làm tròn (rộng 10.3 dp ở scale 1.0 cho rect rộng 10.0).
/// - Mọi vùng chứa (kể cả `Row`/`Stack`) xếp con **dọc** từ trên xuống, cách nhau `gap`, trong vùng nội
///   dung (rect trừ padding). `align` căn con theo chiều ngang; `justify` và trọng số của `Fill` chưa có
///   tác dụng.
/// - Chiều ngang: `Fixed(w)` là `w`, `Hug` là vừa nội dung, `Fill(_)` là hết bề rộng nội dung của cha (và
///   `Align::Stretch` giãn con `Hug` ra hết bề rộng). Chiều dọc: `Fill(_)` coi như `Hug`.
/// - Kết quả kẹp theo `min`/`max`, rồi snap vào pixel vật lý. Mọi chiều dài, padding và `gap` được kẹp
///   vào `[0, MAX_DIMENSION]` (giá trị không hợp lệ thành 0), nên rect phát ra luôn hữu hạn.
/// - Padding lớn hơn rect làm vùng nội dung rỗng và nằm trên cạnh rect (không bao giờ ra ngoài rect).
/// - `content_size` là bao hộp của rect thật của các con, tính từ góc vùng nội dung (con `Fill` tính
///   theo bề rộng đã đặt, không phải kích thước "hug").
/// - `ScrollView` cắt (`clip`) con theo rect của nó; `scroll_offset` trong `runtime` chưa được dùng.
///
/// Lỗi: [`LayoutError::InvalidViewport`] nếu viewport không hữu hạn, âm hoặc lớn hơn [`MAX_DIMENSION`]
/// (viewport 0 là hợp lệ);
/// [`LayoutError::Reconcile`] nếu cây trùng khóa. Không panic với đầu vào bất kỳ.
pub fn layout<Msg>(
    root: &Element<Msg>,
    input: &LayoutInput<'_>,
    measure: &mut dyn TextMeasure,
    runtime: &UiRuntime,
) -> Result<LayoutTree, LayoutError> {
    let _ = runtime; // U3 dùng `scroll_offset`.
    let viewport = input.viewport;
    let valid = |v: f32| v.is_finite() && (0.0..=MAX_DIMENSION).contains(&v);
    if !(valid(viewport.width) && valid(viewport.height)) {
        return Err(LayoutError::InvalidViewport(viewport));
    }
    let ids = resolve_ids(root)?;

    // Duyệt trước bằng ngăn xếp tường minh (cùng thứ tự với `resolve_ids`): (phần tử, cha, độ sâu).
    let mut flat: Vec<(&Element<Msg>, Option<usize>, u16)> = Vec::with_capacity(ids.len());
    let mut stack = vec![(root, None, 0u16)];
    while let Some((element, parent, depth)) = stack.pop() {
        let index = flat.len();
        flat.push((element, parent, depth));
        for child in element.children().iter().rev() {
            stack.push((child, Some(index), depth.saturating_add(1)));
        }
    }
    let n = flat.len();
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (i, &(_, parent, _)) in flat.iter().enumerate() {
        if let Some(p) = parent {
            children[p].push(i);
        }
    }

    // Từ dưới lên: kích thước nội tại, phần nội dung của các con xếp dọc, và kích thước "hug" (ngoài).
    let mut intrinsic = vec![Size::new(0.0, 0.0); n];
    let mut stacked = vec![Size::new(0.0, 0.0); n];
    let mut hug = vec![Size::new(0.0, 0.0); n];
    for i in (0..n).rev() {
        let (element, _, _) = flat[i];
        let props = element.layout_props();
        let own = intrinsic_size(element, input.theme, measure);
        let (mut w, mut h) = (0.0f32, 0.0f32);
        for &c in &children[i] {
            w = w.max(hug[c].width);
            h += hug[c].height;
        }
        if children[i].len() > 1 {
            h += sane(props.gap) * (children[i].len() - 1) as f32;
        }
        intrinsic[i] = own;
        stacked[i] = Size::new(w, h);
        // Kích thước ngoài mà cha dùng để xếp: `Fixed` thắng kích thước nội dung, `Hug`/`Fill` vừa nội dung.
        let outer = |len: Length, content: f32, pad: f32, min: f32, max: f32| {
            let base = match len {
                Length::Fixed(v) => v,
                _ => content + pad,
            };
            clamp_len(base, min, max)
        };
        hug[i] = Size::new(
            outer(
                props.width,
                own.width.max(w),
                props.padding.horizontal(),
                props.min.width,
                props.max.width,
            ),
            outer(
                props.height,
                own.height.max(h),
                props.padding.vertical(),
                props.min.height,
                props.max.height,
            ),
        );
    }

    // Từ trên xuống: đặt rect và vùng nội dung.
    let scale = input.scale_factor;
    let mut nodes: Vec<LayoutNode> = Vec::with_capacity(n);
    let mut cursor_y = vec![0.0f32; n];
    for i in 0..n {
        let (element, parent, depth) = flat[i];
        let props = element.layout_props();
        let rect = match parent {
            None => Rect::new(Point::new(0.0, 0.0), viewport),
            Some(p) => {
                let pprops = flat[p].0.layout_props();
                let parent_content = nodes[p].content;
                let width = match props.width {
                    Length::Fixed(w) => w,
                    Length::Fill(_) => parent_content.size.width,
                    Length::Hug if pprops.align == Align::Stretch => parent_content.size.width,
                    Length::Hug => hug[i].width,
                };
                let height = match props.height {
                    Length::Fixed(h) => h,
                    Length::Fill(_) | Length::Hug => hug[i].height,
                };
                let width = clamp_len(width, props.min.width, props.max.width);
                let height = clamp_len(height, props.min.height, props.max.height);
                let free = (parent_content.size.width - width).max(0.0);
                let dx = match pprops.align {
                    Align::Start | Align::Stretch => 0.0,
                    Align::Center => free / 2.0,
                    Align::End => free,
                };
                let origin = Point::new(
                    parent_content.origin.x + dx,
                    parent_content.origin.y + cursor_y[p],
                );
                cursor_y[p] += height + sane(pprops.gap);
                Rect::new(origin, Size::new(width, height))
            }
        };
        let rect = snap_rect(rect, scale);
        let pad = &props.padding;
        let content = snap_rect(
            Rect::new(
                Point::new(
                    (rect.origin.x + sane(pad.left)).min(rect.origin.x + rect.size.width),
                    (rect.origin.y + sane(pad.top)).min(rect.origin.y + rect.size.height),
                ),
                Size::new(
                    (rect.size.width - pad.horizontal()).max(0.0),
                    (rect.size.height - pad.vertical()).max(0.0),
                ),
            ),
            scale,
        );
        let inherited = parent.and_then(|p| nodes[p].clip);
        let clip = match element.kind() {
            ElementKind::ScrollView => Some(inherited.map_or(rect, |c| intersect(c, rect))),
            ElementKind::Label { .. }
            | ElementKind::Button { .. }
            | ElementKind::Panel
            | ElementKind::Row
            | ElementKind::Column
            | ElementKind::Stack => inherited,
        };
        nodes.push(LayoutNode {
            id: ids[i].id.clone(),
            tag: ids[i].tag,
            rect,
            content,
            clip,
            measured: Size::new(
                intrinsic[i].width.max(stacked[i].width) + pad.horizontal(),
                intrinsic[i].height.max(stacked[i].height) + pad.vertical(),
            ),
            content_size: Size::new(0.0, 0.0), // điền sau khi mọi con đã có rect thật
            parent,
            depth,
        });
    }

    // Bao hộp của rect thật của các con (từ góc vùng nội dung của cha), để `content_size` phản ánh
    // đúng cả con `Fill`/`Stretch` và phần dịch của `align`.
    let mut extent = vec![Size::new(0.0, 0.0); n];
    for node in &nodes {
        if let Some(p) = node.parent {
            let origin = nodes[p].content.origin;
            let right = node.rect.origin.x + node.rect.size.width - origin.x;
            let bottom = node.rect.origin.y + node.rect.size.height - origin.y;
            extent[p].width = extent[p].width.max(right);
            extent[p].height = extent[p].height.max(bottom);
        }
    }
    for (node, size) in nodes.iter_mut().zip(extent) {
        node.content_size = size;
    }
    Ok(LayoutTree::from_nodes(nodes))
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
