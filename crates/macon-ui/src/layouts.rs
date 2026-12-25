//! Layout cấp cao dựng trên layout của engine (Split, Dock, Responsive...).
//!
//! Hiện có (experimental): trait đo chữ [`TextMeasure`] và bản đo giả xác định [`FixedAdvanceMeasure`] để
//! test layout không cần font hay GPU; các kiểu layout dùng chung ([`Length`], [`Insets`], [`Align`],
//! [`Justify`], [`LayoutProps`], [`LayoutTree`]); hàm [`layout`] là thuật toán flex một trục (U3).

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use self::dock::{DockFrame, Docked};
use self::split::{Split, SplitFrame};
use crate::components::kinds::checkbox::box_slot;
use crate::components::kinds::list::ListEntry;
use crate::components::kinds::popup::Anchor;
use crate::components::kinds::split::SplitAxis;
use crate::components::kinds::switch::track_slot;
use crate::components::kinds::virtual_list::RowGrid;
use crate::components::kinds::{progress, slider};
use crate::components::{Element, ElementKind};
use crate::engine::geometry::{Point, Rect, Size};
use crate::engine::text::{MAX_FONT_DP, TextStyle};
use crate::id::{Segment, WidgetId};
use crate::layout_types::{ColumnSpan, intersect, sane};
use crate::runtime::{ReconcileError, ResolvedTree, ResolvedWidget, UiRuntime};
use crate::themes::Theme;

pub use crate::host::TextMeasure;
pub use crate::layout_types::{Align, Insets, Justify, LayoutProps, Length, MAX_DIMENSION};

pub(crate) mod dock;
pub(crate) mod split;

/// Hệ số chiều cao dòng so với cỡ chữ; khớp hằng nội bộ của engine (`text/style.rs`).
pub(crate) const LINE_HEIGHT_FACTOR: f32 = 1.25;

/// Chiều cao một dòng chữ của `style` (hệ số của engine; cỡ không hợp lệ: 0).
pub(crate) fn line_height(style: &TextStyle) -> f32 {
    let h = style.size * LINE_HEIGHT_FACTOR;
    if h.is_finite() && h > 0.0 { h } else { 0.0 }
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

/// Experimental: Trạng thái cuộn của một `ScrollView` (dọc) hay `ScrollRow` (ngang) sau layout, và hình thanh cuộn của nó. Các
/// trường mô tả theo `ScrollView`; với `ScrollRow` thì trục dọc và ngang đổi chỗ cho nhau.
///
/// Mọi toạ độ là dp tuyệt đối trong cửa sổ, đã snap vào pixel vật lý, và đã tính độ lệch cuộn của các
/// `ScrollView` tổ tiên (nếu có).
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct ScrollInfo {
    /// Experimental: Trục cuộn: `Column` với `ScrollView`, `Row` với `ScrollRow`.
    pub axis: SplitAxis,
    /// Độ lệch cuộn đã áp (dp): đã kẹp vào `[0, max_offset]` và snap vào pixel vật lý. Con của `ScrollView`
    /// được dời lên đúng bằng giá trị này.
    pub offset: f32,
    /// Độ lệch cuộn tối đa: `max(0, content_size.height - content.size.height)`. 0 là không cuộn được.
    pub max_offset: f32,
    /// Dải dọc của thanh cuộn: sát mép phải của `rect`, rộng `controls.scrollbar_width` (không quá `rect`),
    /// cao bằng `rect`. Luôn có, kể cả khi không cuộn được. Trong một vùng cuộn theo trục kia thì nó sát mép vùng nhìn của vùng đó
    /// khi mép của `rect` ở ngoài, nên luôn thấy được.
    pub track: Rect,
    /// Con trượt trong `track`; `None` khi không cuộn được (`max_offset == 0`), `track` rỗng, hoặc con trượt
    /// không còn ít nhất một pixel vật lý hành trình trong `track` (ví dụ `track` không dài hơn
    /// `controls.min_target`): khi đó không có gì để kéo, thanh cuộn không vẽ và không nhận nhấn, còn con lăn và
    /// phím vẫn cuộn. Dài tỉ lệ với phần nhìn thấy của nội dung, không ngắn hơn `controls.min_target`, làm tròn
    /// thành một số nguyên pixel vật lý **không đổi theo độ lệch**; đỉnh của nó cũng nằm trên lưới pixel.
    pub thumb: Option<Rect>,
    /// Hành trình của con trượt (dp): `track` trừ chiều dài con trượt, đúng một số nguyên (≥ 1) pixel vật lý khi có
    /// `thumb`, 0 khi không. Cùng một phép tính quyết định có `thumb` (vẽ, nhận nhấn) và hình học của lần kéo.
    pub(crate) travel: f32,
}

/// Con trượt của một dải: định nghĩa **duy nhất** của "có con trượt kéo được", dùng cho cả vẽ, nhận nhấn và kéo
/// (`dispatch::DragGeometry` đọc [`ScrollInfo::travel`], không tự kiểm lại). Mọi đại lượng tính trên lưới pixel vật
/// lý **sau** làm tròn: dải `track_px` và con trượt `thumb_px` là số nguyên pixel, hành trình `travel_px = track_px −
/// thumb_px` cũng vậy, và có con trượt khi và chỉ khi `travel_px ≥ 1` (so số nguyên, không có dung sai). Chiều dài con
/// trượt làm tròn **một lần**, không theo độ lệch, nên con trượt đã vẽ không đổi dài khi cuộn và không bao giờ phủ kín
/// dải. `scale` không hợp lệ (không snap được): dùng lưới 1 dp.
#[derive(Debug, Clone, Copy, PartialEq)]
struct ThumbMetrics {
    /// Dp trên một pixel vật lý (`1 / scale`).
    unit: f32,
    axis: SplitAxis,
    /// Toạ độ đỉnh dải, theo pixel (số nguyên).
    track_top_px: f32,
    thumb_px: f32,
    travel_px: f32,
}

impl ThumbMetrics {
    /// `track` đã snap, `view` (chiều cao vùng nội dung) và `max` (độ lệch tối đa) của khung; `None` nếu không có
    /// con trượt kéo được.
    fn of(
        axis: SplitAxis,
        track: Rect,
        view: f32,
        max: f32,
        min_target: f32,
        scale: f32,
    ) -> Option<Self> {
        let scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        let len = axis.extent(track.size);
        if !(max > 0.0 && track.size.width > 0.0 && track.size.height > 0.0) {
            return None;
        }
        let min_len = sane(min_target).min(len);
        let thumb_len = (len * view / (view + max)).clamp(min_len, len);
        let track_px = (len * scale).round();
        let thumb_px = (thumb_len * scale).round();
        let travel_px = track_px - thumb_px;
        (travel_px >= 1.0).then_some(Self {
            unit: 1.0 / scale,
            axis,
            track_top_px: (axis.along(track.origin) * scale).round(),
            thumb_px,
            travel_px,
        })
    }

    /// Con trượt ở độ lệch `offset` trong `[0, max]`: đỉnh làm tròn vào pixel, chiều dài `thumb_px` cố định.
    fn rect(self, track: Rect, offset: f32, max: f32) -> Rect {
        let top_px = (self.travel_px * (offset / max))
            .round()
            .clamp(0.0, self.travel_px);
        // Chiều cao `thumb_px × unit` (không phải hiệu hai cạnh): cùng một số `f32` ở mọi độ lệch.
        let top = (self.track_top_px + top_px) * self.unit;
        let len = self.thumb_px * self.unit;
        match self.axis {
            SplitAxis::Row => Rect::new(
                Point::new(top, track.origin.y),
                Size::new(len, track.size.height),
            ),
            SplitAxis::Column => Rect::new(
                Point::new(track.origin.x, top),
                Size::new(track.size.width, len),
            ),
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
    /// `max_width` để paint dàn chữ của nhãn `wrap`, theo bề rộng **chưa snap** mà layout đã dùng để tính chiều
    /// cao (bề rộng `content` đã snap có thể lệch một pixel, đủ làm đổi số dòng). `None`: nút dựng tay hay không
    /// phải nhãn `wrap`.
    pub(crate) wrap_width: Option<f32>,
    /// Vùng thấy được sau khi cắt theo các tổ tiên cuộn/cắt; `None` là không bị cắt.
    pub clip: Option<Rect>,
    /// Chính nút này cắt con theo `rect` của nó (`ScrollView`, ô của `split_pane` và `dock`, thanh tab): `clip` không nói được
    /// tổ tiên nào đã cắt.
    pub(crate) clips: bool,
    /// Kích thước nội tại cộng padding hiệu lực, trước khi áp `Length`/`min`/`max`: hộp chữ (chưa xuống
    /// dòng) của nhãn/nút, hoặc kích thước vừa khít của các con.
    pub measured: Size,
    /// Kích thước toàn bộ nội dung của các con (dùng để cuộn): bao hộp của rect thật của các con, tính từ góc
    /// `content`; lớn hơn `content` thì có thể cuộn. Với `ScrollView` đây là bao hộp **chưa cuộn** (độ lệch
    /// cuộn không làm đổi nó), nên `content_size.height - content.size.height` là độ lệch cuộn tối đa.
    pub content_size: Size,
    /// Trạng thái cuộn đã áp và hình thanh cuộn của `ScrollView`; `None` với mọi widget khác.
    pub scroll: Option<ScrollInfo>,
    /// Phép chia đã áp của `split_pane`; `None` với mọi widget khác.
    pub(crate) split: Option<Arc<SplitFrame>>,
    /// Phép chia đã áp của một vạch trong `dock`; `None` với mọi widget khác.
    pub(crate) dock: Option<DockFrame>,
    /// Chỉ số của cha trong [`LayoutTree::nodes`]; `None` với gốc.
    pub parent: Option<usize>,
    /// Độ sâu (gốc = 0).
    pub depth: u16,
    /// Mép các cột của hàng nhiều ô trong bảng; `None` với mọi node khác (hiện luôn `None`: U-TABLE bước 2 đặt).
    pub(crate) columns: Option<Arc<[ColumnSpan]>>,
    /// Có tổ tiên cuộn ngang (`ScrollRow`): mép trái của `clip` có thể nằm giữa nội dung của nút.
    pub(crate) slides: bool,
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
            wrap_width: None,
            clip: None,
            clips: false,
            measured: rect.size,
            content_size: Size::new(0.0, 0.0),
            scroll: None,
            split: None,
            dock: None,
            parent: None,
            depth: 0,
            columns: None,
            slides: false,
        }
    }

    /// `clip` mà chữ của một hàng danh sách phải vừa. Trong vùng cuộn ngang nó không giới hạn bên trái: hàng cuộn sang trái thì chữ
    /// bị cắt ở mép vùng nhìn (lúc vẽ, theo `clip`) như mọi nội dung cuộn, chứ không bị bỏ vì chữ cái đầu đã khuất.
    pub(crate) fn text_clip(&self) -> Option<Rect> {
        let clip = self.clip?;
        let left = self.rect.origin.x.min(clip.origin.x);
        if !self.slides {
            return Some(clip);
        }
        let width = clip.origin.x + clip.size.width - left;
        Some(Rect::new(
            Point::new(left, clip.origin.y),
            Size::new(width, clip.size.height),
        ))
    }
}

/// Experimental: Kết quả layout cả cây, theo thứ tự duyệt trước, cùng thứ tự với
/// [`resolve_ids`](crate::runtime::resolve_ids).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LayoutTree {
    nodes: Vec<LayoutNode>,
    index: HashMap<WidgetId, usize>,
}

impl LayoutTree {
    /// Experimental: Dựng cây từ các nút đã theo thứ tự duyệt trước (cùng thứ tự với [`resolve_ids`](crate::runtime::resolve_ids)). Dùng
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
            Self::Reconcile(e) => write!(f, "could not build the id tree: {e}"),
            Self::InvalidViewport(s) => write!(
                f,
                "viewport {}x{} must be finite, non-negative and at most {MAX_DIMENSION}",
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

/// Sàn chiều cao (dp) của nút khi chiều cao là `Hug`/`Fill`. Bằng `controls.control_height` của chuẩn nhìn
/// (mục 3.2 kế hoạch UI); đổi sang đọc từ theme khi U-TOKENS vào `main`.
const BUTTON_MIN_HEIGHT: f32 = 32.0;

/// Sai số (dp) khi quyết định chữ có cần xuống dòng: bề rộng nội dung nhỏ hơn bề rộng chữ chưa xuống dòng
/// quá ngưỡng này mới đo lại có `max_width`.
const WRAP_EPS: f32 = 1.0e-3;

/// Cách một vùng chứa xếp con.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Trục chính dọc (`Column`, `Panel`, `ScrollView`).
    Vertical,
    /// Trục chính ngang (`Row`).
    Horizontal,
    /// Chồng lớp (`Stack`; con của nhãn/nút cũng xếp kiểu này).
    Overlay,
    /// Lưới hàng (`VirtualList`): cỡ và chỗ của các con do lưới quyết, không do chính chúng.
    Rows,
    /// Ô và vạch xen kẽ (`SplitPane`): cỡ dọc trục do [`split::Split`] chia, trục kia đầy vùng nội dung.
    Split(SplitAxis),
    /// Widget trong các ô của một hàng (`ListEntry::Cells`): mỗi con có hộp của ô tiêu đề cùng cột ([`cell_boxes`]).
    Cells,
    /// Thanh tab, nội dung và vạch của mọi ô (`Dock`): chỗ của từng con do [`dock::Docked`] tính.
    Dock,
}

/// Đặc tính layout của một loại phần tử: nơi duy nhất mà widget mới phải khai báo (quy tắc điểm nối).
#[derive(Debug, Clone, Copy)]
struct KindLayout<'a> {
    mode: Mode,
    /// Chữ nội tại (nhãn, nút).
    text: Option<&'a str>,
    /// Chữ được xuống dòng khi bề rộng hẹp.
    wrap: bool,
    /// Được co về bề rộng nội dung của cha khi tự nhiên rộng hơn (nhãn xuống dòng, vùng chứa có con).
    /// Nút không co: chữ nút không xuống dòng nên co sẽ làm chữ tràn khỏi nút.
    shrinkable: bool,
    /// Padding mặc định khi `Element::padding` chưa được gọi.
    padding: Insets,
    /// Sàn chiều cao khi chiều cao không `Fixed`.
    min_height: f32,
    /// Cắt con theo rect của chính nó (vùng cuộn).
    clips: bool,
    /// Giữ con trong rect của chính nó (lớp phủ): con nhỏ hơn rect không bao giờ ra ngoài, con lớn hơn bám mép
    /// trên/trái; padding không ép con cao `Fill` thấp hơn chiều cao tự nhiên của nó. Chỉ áp cho cách xếp `Overlay`.
    contains: bool,
    /// Trục cuộn con theo `WidgetState::scroll_offset` (có thanh cuộn).
    scrolls: Option<SplitAxis>,
    /// Số dòng chữ của lá (`TextArea`): chiều cao tối thiểu = số dòng × chiều cao dòng của kiểu chữ + đệm dọc.
    rows: Option<usize>,
    /// Chỗ dành trước chữ, trong vùng nội dung (ô vuông của `Checkbox`, rãnh của `Switch`). Không phải padding: `Element::padding` thay padding
    /// mặc định và sẽ xoá mất nó.
    lead: f32,
    /// Ảnh: cỡ tự nhiên (dp). Trục `Hug` theo tỉ lệ của nó khi trục kia đã định.
    image: Option<Size>,
}

/// Đặc tính layout của `kind`.
///
/// Không có nhánh `_`: thêm biến thể mới ở `ElementKind` phải thêm nhánh ở đây.
fn kind_layout<'a, Msg>(kind: &'a ElementKind<Msg>, theme: &Theme) -> KindLayout<'a> {
    let base = KindLayout {
        mode: Mode::Overlay,
        text: None,
        wrap: false,
        shrinkable: true,
        padding: Insets::ZERO,
        min_height: 0.0,
        clips: false,
        contains: false,
        scrolls: None,
        rows: None,
        lead: 0.0,
        image: None,
    };
    match kind {
        ElementKind::Label { text } => KindLayout {
            text: Some(text),
            wrap: true,
            ..base
        },
        ElementKind::Button { label, .. } => KindLayout {
            text: Some(label),
            shrinkable: false,
            padding: Insets::symmetric(theme.spacing.md, theme.spacing.xs),
            min_height: BUTTON_MIN_HEIGHT,
            ..base
        },
        ElementKind::Panel => KindLayout {
            mode: Mode::Vertical,
            padding: Insets::all(theme.spacing.md),
            ..base
        },
        ElementKind::Row => KindLayout {
            mode: Mode::Horizontal,
            ..base
        },
        ElementKind::Column | ElementKind::Table => KindLayout {
            mode: Mode::Vertical,
            ..base
        },
        ElementKind::Stack | ElementKind::Canvas { .. } => base,
        ElementKind::ScrollView => KindLayout {
            mode: Mode::Vertical,
            clips: true,
            scrolls: Some(SplitAxis::Column),
            ..base
        },
        ElementKind::ScrollRow => KindLayout {
            mode: Mode::Horizontal,
            clips: true,
            scrolls: Some(SplitAxis::Row),
            ..base
        },
        // Lớp phủ: xếp con kiểu `Stack`; đầy vùng và căn nội dung nhờ thuộc tính layout do `Element::modal` đặt.
        // Nội dung bị kẹp vào vùng phủ: `TopCenter` với `offset` lớn không đẩy nó ra ngoài cửa sổ. Không cắt con
        // (`clips: false`): nội dung lớn hơn vùng phủ tràn về phải/dưới và vẫn được vẽ. Modal không có vùng với tới được
        // (rect rỗng, ngoài cửa sổ) thì chỉ mục input cắt mọi hậu duệ của nó (`dispatch::InputIndex::build`, overlay-r7).
        ElementKind::Modal { .. } => KindLayout {
            contains: true,
            ..base
        },
        // Như `Modal`; nội dung không lớn hơn vùng phủ, rồi dời tới cạnh neo khi đặt rect ([`popup_origin`]).
        ElementKind::Popup { .. } => KindLayout {
            contains: true,
            ..base
        },
        // Lá cao `tab_bar_height`; các tab là vùng con của chính node (xem `widgets::tabs`), cắt theo rect.
        ElementKind::TabBar(_) => KindLayout {
            clips: true,
            min_height: theme.controls.tab_bar_height,
            ..base
        },
        // Lá cao `control_height` (chữ một dòng căn giữa theo chiều dọc); chữ không làm ô rộng ra (`Element::text_input`
        // đặt bề rộng `Fill`), nên layout không đọc `value`: đổi chữ chỉ vẽ lại. Chữ dài hơn vùng nội dung cuộn ngang
        // trong ô (`widgets::text_input`), cắt theo vùng nội dung lúc vẽ.
        ElementKind::TextInput(_) => KindLayout {
            padding: Insets::symmetric(theme.spacing.sm, 0.0),
            min_height: theme.controls.control_height,
            ..base
        },
        // Vùng chứa xếp hàng theo cột; mỗi hàng là lá cao `list_row_height` (xem `widgets::list`).
        ElementKind::List => KindLayout {
            mode: Mode::Vertical,
            ..base
        },
        ElementKind::ListEntry(entry) => KindLayout {
            mode: match entry {
                ListEntry::Cells(row) if !row.slots.is_empty() => Mode::Cells,
                ListEntry::Cells(_)
                | ListEntry::Header(_)
                | ListEntry::Item { .. }
                | ListEntry::Menu(_)
                | ListEntry::Separator(_) => base.mode,
            },
            // Mục của menu có bề rộng tự nhiên: menu rộng theo nhãn dài nhất.
            text: match entry {
                ListEntry::Menu(item) => Some(&item.label),
                _ => None,
            },
            padding: match entry {
                ListEntry::Menu(_) => Insets::symmetric(theme.spacing.md, 0.0),
                _ => base.padding,
            },
            min_height: match entry {
                ListEntry::Separator(_) => 2.0 * theme.spacing.xs + theme.controls.outline_width,
                _ => theme.controls.list_row_height,
            },
            ..base
        },
        // Cao `số hàng × chiều cao hàng`, không phụ thuộc con: các con chỉ là vài hàng quanh vùng nhìn.
        ElementKind::VirtualList(_) => KindLayout {
            mode: Mode::Rows,
            ..base
        },
        ElementKind::SplitPane(spec) => KindLayout {
            mode: Mode::Split(spec.axis),
            ..base
        },
        ElementKind::Splitter(_) => base,
        ElementKind::Dock(_) => KindLayout {
            mode: Mode::Dock,
            ..base
        },
        // Lá cao theo số đoạn của chữ hiển thị kẹp vào `[min_rows, max_rows]` (`TextArea::layout_rows`); chữ không làm ô
        // rộng ra (`Fill`) và dòng mềm không làm ô cao thêm: layout không đo chữ. Nội dung cao hơn cuộn trong ô.
        ElementKind::TextArea(area) => KindLayout {
            padding: Insets::symmetric(theme.spacing.sm, theme.spacing.xs),
            rows: Some(area.layout_rows()),
            ..base
        },
        // Lá cao `control_height`: ô vuông trong `lead`, rồi nhãn một dòng. Đệm ngang giữ vòng focus (ngoài rect) cách ô
        // và nhãn.
        ElementKind::Checkbox(checkbox) => KindLayout {
            text: Some(&checkbox.label),
            shrinkable: false,
            padding: Insets::symmetric(theme.spacing.xs, 0.0),
            min_height: theme.controls.control_height,
            lead: box_slot(theme),
            ..base
        },
        // Như `Checkbox`, với rãnh thay cho ô vuông.
        ElementKind::Switch(switch) => KindLayout {
            text: Some(&switch.label),
            shrinkable: false,
            padding: Insets::symmetric(theme.spacing.xs, 0.0),
            min_height: theme.controls.control_height,
            lead: track_slot(theme),
            ..base
        },
        // Lá không chữ: `lead` là bề rộng tự nhiên.
        ElementKind::ProgressBar(_) => KindLayout {
            min_height: progress::HEIGHT,
            lead: progress::NATURAL_WIDTH,
            ..base
        },
        ElementKind::RadioGroup(_) => KindLayout {
            mode: Mode::Vertical,
            ..base
        },
        ElementKind::Slider(_) => KindLayout {
            padding: Insets::symmetric(theme.spacing.xs, 0.0),
            min_height: theme.controls.control_height,
            lead: slider::NATURAL_WIDTH,
            ..base
        },
        // Như `Checkbox`.
        ElementKind::Radio(radio) => KindLayout {
            text: Some(&radio.label),
            shrinkable: false,
            padding: Insets::symmetric(theme.spacing.xs, 0.0),
            min_height: theme.controls.control_height,
            lead: box_slot(theme),
            ..base
        },
        ElementKind::Image(image) => KindLayout {
            image: Some(image.source.natural_size()),
            ..base
        },
    }
}

/// Padding hiệu lực của `element`: padding đã đặt bằng `Element::padding` nếu có, ngược lại padding mặc
/// định của loại widget (`kind_layout`); đã kẹp vào `[0, MAX_DIMENSION]`.
///
/// Nguồn sự thật duy nhất: layout dùng nó để tính `measured`/`content`, paint dùng nó để suy ra hộp chữ của
/// nút (`measured` trừ padding), nên hai bên không bao giờ lệch nhau.
pub(crate) fn effective_padding<Msg>(element: &Element<Msg>, theme: &Theme) -> Insets {
    let pad = if element.has_explicit_padding() {
        element.layout_props().padding
    } else {
        kind_layout(element.kind(), theme).padding
    };
    sane_insets(pad)
}

/// Mọi thứ layout cần biết về một phần tử, đã làm sạch.
struct Item<'a> {
    /// Xếp con về cuối trục ngang bất kể `props.justify`: ô của một cột căn phải.
    end: bool,
    props: &'a LayoutProps,
    mode: Mode,
    text: Option<&'a str>,
    /// Kiểu chữ theo `StyleProps::text` (cùng kiểu với chữ do `paint` vẽ).
    text_style: TextStyle,
    /// Chữ xuống dòng theo bề rộng: nhãn có `StyleProps::wrap`.
    wrap: bool,
    shrinkable: bool,
    /// Padding hiệu lực (đã kẹp vào `[0, MAX_DIMENSION]`).
    pad: Insets,
    /// Sàn chiều cao khi không `Fixed`.
    floor: f32,
    clips: bool,
    contains: bool,
    scrolls: Option<SplitAxis>,
    /// Chỗ dành trước chữ (`KindLayout::lead`).
    lead: f32,
    /// Xem [`KindLayout::image`].
    image: Option<Size>,
}

fn zero() -> Size {
    Size::new(0.0, 0.0)
}

fn sane_insets(p: Insets) -> Insets {
    Insets::new(sane(p.top), sane(p.right), sane(p.bottom), sane(p.left))
}

/// Kích thước ngoài của một phần tử theo một trục: `Fixed` thắng nội dung; `Hug`/`Fill` vừa nội dung (không
/// nhỏ hơn `floor`); rồi kẹp theo `min`/`max`.
fn outer_extent(len: Length, content: f32, floor: f32, min: f32, max: f32) -> f32 {
    let base = match len {
        Length::Fixed(v) => sane(v),
        Length::Hug | Length::Fill(_) => content.max(floor),
    };
    clamp_len(base, min, max)
}

/// Kích thước theo trục phụ: `Fixed` giữ nguyên, `Fill` đầy `avail`, `Hug` lấy `hug` (đã tính sẵn: kích
/// thước nội dung, hoặc `avail` nếu cha `Stretch`). `Hug`/`Fill` không nhỏ hơn `floor`; rồi kẹp theo
/// `min`/`max` (`max` tường minh thắng `floor`, như ở [`outer_extent`]).
fn cross_extent(len: Length, floor: f32, min: f32, max: f32, hug: f32, avail: f32) -> f32 {
    let base = match len {
        Length::Fixed(v) => sane(v),
        Length::Fill(_) => avail.max(floor),
        Length::Hug => hug.max(floor),
    };
    clamp_len(base, min, max)
}

/// Cạnh còn lại của ảnh cỡ tự nhiên `natural` khi một cạnh nội dung là `known`: `of` là cạnh tự nhiên cùng trục với
/// `known`, `other` là cạnh cần tìm. Ảnh rỗng thì 0.
fn by_ratio(known: f32, of: f32, other: f32) -> f32 {
    if of > 0.0 {
        sane(known * other / of)
    } else {
        0.0
    }
}

/// Kích thước chung của các con theo cách xếp `mode` (chưa tính padding của cha).
fn combine(mode: Mode, kids: impl Iterator<Item = Size>, gap: f32) -> Size {
    let (mut sum_w, mut sum_h, mut max_w, mut max_h, mut count) =
        (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0usize);
    for s in kids {
        sum_w += s.width;
        sum_h += s.height;
        max_w = max_w.max(s.width);
        max_h = max_h.max(s.height);
        count += 1;
    }
    let gaps = gap * count.saturating_sub(1) as f32;
    match mode {
        Mode::Vertical => Size::new(max_w, sum_h + gaps),
        Mode::Horizontal => Size::new(sum_w + gaps, max_h),
        Mode::Overlay | Mode::Rows | Mode::Split(_) | Mode::Dock => Size::new(max_w, max_h),
        // Hàng cao và rộng cố định, không theo widget trong ô.
        Mode::Cells => zero(),
    }
}

/// Lưới của danh sách ảo ở nút `at` (`grids`: theo thứ tự nút; mọi nút [`Mode::Rows`] có mặt).
fn grid_at(grids: &[(usize, RowGrid)], at: usize) -> RowGrid {
    let found = grids.binary_search_by_key(&at, |&(node, _)| node);
    grids[found.expect("mọi danh sách ảo có lưới")].1
}

/// Vị trí trong `splits` (theo thứ tự nút) của `split_pane` ở nút `at`; mọi nút [`Mode::Split`] có mặt.
fn split_at(splits: &[Split<'_>], at: usize) -> usize {
    let found = splits.binary_search_by_key(&at, |split| split.node);
    found.expect("mọi split_pane có phép chia")
}

/// Vị trí trong `docks` (theo thứ tự nút) của `dock` ở nút `at`; mọi nút [`Mode::Dock`] có mặt.
fn dock_at(docks: &[Docked<'_>], at: usize) -> usize {
    let found = docks.binary_search_by_key(&at, |dock| dock.node);
    found.expect("mọi dock có phép chia")
}

/// Một con trên trục chính.
#[derive(Debug, Clone, Copy)]
struct Flex {
    /// Kích thước ngoài đã biết (`Fixed`/`Hug`); 0 với con `Fill`.
    basis: f32,
    /// Trọng số chia chỗ còn lại (> 0 chỉ với con `Fill` hợp lệ).
    weight: f32,
    min: f32,
    max: f32,
}

/// Trọng số `Fill` hợp lệ: số hữu hạn dương; NaN, vô cực và giá trị không dương thành 0. Khác với chiều dài,
/// trọng số là hệ số nên không bị kẹp vào `MAX_DIMENSION` (tỉ lệ giữa các giá trị hữu hạn lớn được giữ;
/// `distribute` cộng và chia trong `f64` nên không tràn).
fn weight_of(w: f32) -> f32 {
    if w.is_finite() && w > 0.0 { w } else { 0.0 }
}

/// Con trên trục chính. `floor` là sàn mặc định của loại phần tử (0 trừ chiều cao nút): con `Hug`/`Fill`
/// không nhỏ hơn `floor`, trừ khi `max` tường minh nhỏ hơn; con `Fixed` bỏ qua `floor`.
fn flex_of(len: Length, basis: f32, floor: f32, min: f32, max: f32) -> Flex {
    let floor_min = |min: f32| min.max(floor.min(max));
    match len {
        Length::Fill(w) => Flex {
            basis: 0.0,
            weight: weight_of(w),
            min: floor_min(min),
            max,
        },
        Length::Fixed(_) => Flex {
            basis,
            weight: 0.0,
            min,
            max,
        },
        Length::Hug => Flex {
            basis,
            weight: 0.0,
            min: floor_min(min),
            max,
        },
    }
}

/// Phần `free` của con có trọng số `weight` trong tổng `total` (tính bằng `f64` để tổng trọng số không tràn).
fn share(free: f32, weight: f32, total: f64) -> f32 {
    (f64::from(free) * (f64::from(weight) / total)) as f32
}

/// Chia `avail` cho các con trên trục chính: con có `basis` lấy đúng cỡ đó, phần còn lại (sau khi trừ
/// `gap`) chia cho con `Fill` theo trọng số. Con vi phạm `min`/`max` bị đóng băng ở giá trị đã kẹp rồi
/// chia lại phần còn lại cho các con chưa đóng băng (mỗi vòng đóng băng ít nhất một con nên dừng sau tối
/// đa `n + 1` vòng). Con `Fill` trọng số 0 lấy `min`. Không đủ chỗ thì con `Fill` lấy `min` (chỗ còn lại
/// không âm).
fn distribute(items: &[Flex], avail: f32, gap: f32) -> Vec<f32> {
    let n = items.len();
    let mut sizes: Vec<f32> = items
        .iter()
        .map(|f| {
            if f.weight > 0.0 {
                clamp_len(0.0, f.min, f.max)
            } else {
                clamp_len(f.basis, f.min, f.max)
            }
        })
        .collect();
    let mut frozen: Vec<bool> = items.iter().map(|f| f.weight <= 0.0).collect();
    let gaps = gap * n.saturating_sub(1) as f32;
    for _ in 0..=n {
        let mut total = 0.0f64;
        let mut used = gaps;
        for i in 0..n {
            if frozen[i] {
                used += sizes[i];
            } else {
                total += f64::from(items[i].weight);
            }
        }
        if total <= 0.0 {
            break;
        }
        let free = (avail - used).max(0.0);
        let mut violation = 0.0f32;
        let mut clamped = vec![0.0f32; n];
        for i in 0..n {
            if frozen[i] {
                continue;
            }
            let target = share(free, items[i].weight, total);
            clamped[i] = clamp_len(target, items[i].min, items[i].max);
            violation += clamped[i] - target;
        }
        let settle_all = violation == 0.0;
        for i in 0..n {
            if frozen[i] {
                continue;
            }
            let target = share(free, items[i].weight, total);
            let v = clamped[i] - target;
            if settle_all || (violation > 0.0 && v > 0.0) || (violation < 0.0 && v < 0.0) {
                sizes[i] = clamped[i];
                frozen[i] = true;
            }
        }
        if settle_all {
            break;
        }
    }
    sizes
}

/// (khoảng dịch đầu, khoảng thêm giữa các con) khi còn `free` chỗ trống trên trục chính và có `k` con.
fn justify_offsets(justify: Justify, free: f32, k: usize) -> (f32, f32) {
    let free = free.max(0.0);
    match justify {
        Justify::Start => (0.0, 0.0),
        Justify::Center => (free / 2.0, 0.0),
        Justify::End => (free, 0.0),
        Justify::SpaceBetween if k > 1 => (0.0, free / (k - 1) as f32),
        Justify::SpaceBetween => (0.0, 0.0),
    }
}

/// Dịch của con trên trục phụ khi còn `free` chỗ trống (không âm: con lớn hơn chỗ thì bắt đầu ở mép).
fn align_offset(align: Align, free: f32) -> f32 {
    let free = free.max(0.0);
    match align {
        Align::Start | Align::Stretch => 0.0,
        Align::Center => free / 2.0,
        Align::End => free,
    }
}

/// Độ lệch cuộn mà layout áp cho độ lệch `stored` trong runtime: kẹp vào `[0, max]` (NaN thành 0) và snap vào pixel vật lý.
pub(crate) fn effective_offset(stored: f32, max: f32, scale: f32) -> f32 {
    if stored.is_nan() {
        0.0
    } else {
        snap_to_pixel(stored.clamp(0.0, max), scale).clamp(0.0, max)
    }
}

/// Rect của hàng `at` trong danh sách ảo có vùng nội dung `content` (đã cuộn và snap) trên lưới `grid`. Định nghĩa duy nhất
/// cho hàng có node và cho hộp của hàng hoạt động không có node, nên hai nơi luôn trùng. Cộng bằng `f64`: hàng trong vùng
/// nhìn của một danh sách dài có `content.y` và đỉnh hàng lớn ngược dấu.
pub(crate) fn virtual_row_rect(content: Rect, grid: RowGrid, at: usize, scale: f32) -> Rect {
    let edge = |at| (f64::from(content.origin.y) + grid.top(at)) as f32;
    let (top, bottom) = (edge(at), edge(at + 1));
    let y1 = snap_to_pixel(top, scale);
    let y2 = snap_to_pixel(bottom, scale);
    Rect::new(
        Point::new(content.origin.x, y1),
        Size::new(content.size.width, (y2 - y1).max(0.0)),
    )
}

/// Tịnh tiến `r`.
fn translate(r: Rect, by: Point) -> Rect {
    Rect::new(Point::new(r.origin.x + by.x, r.origin.y + by.y), r.size)
}

/// Hai rect có chung một phần diện tích (chạm cạnh không tính).
fn overlaps(a: Rect, b: Rect) -> bool {
    a.origin.x < b.origin.x + b.size.width
        && b.origin.x < a.origin.x + a.size.width
        && a.origin.y < b.origin.y + b.size.height
        && b.origin.y < a.origin.y + a.size.height
}

/// Hình thanh cuộn của `ScrollView` có `rect` (đã dời theo tổ tiên cuộn), độ lệch `offset` trong `[0, max]`, vùng
/// nhìn (`content`) cao `view`. Con trượt dài `track * view / (view + max)`, không ngắn hơn `controls.min_target`, và chỉ
/// có khi còn ít nhất một pixel vật lý hành trình (định nghĩa duy nhất ở [`ThumbMetrics`]).
fn scroll_info(
    axis: SplitAxis,
    rect: Rect,
    offset: f32,
    max: f32,
    view: f32,
    theme: &Theme,
    scale: f32,
) -> ScrollInfo {
    let thick = sane(theme.controls.scrollbar_width);
    let (x, y, w, h) = (
        rect.origin.x,
        rect.origin.y,
        rect.size.width,
        rect.size.height,
    );
    let track = match axis {
        SplitAxis::Row => {
            let thick = thick.min(h);
            Rect::new(Point::new(x, y + h - thick), Size::new(w, thick))
        }
        SplitAxis::Column => {
            let thick = thick.min(w);
            Rect::new(Point::new(x + w - thick, y), Size::new(thick, h))
        }
    };
    let track = snap_rect(track, scale);
    // Không có con trượt (không tràn, dải rỗng, hay dải ≤ `min_target` nên không còn một pixel hành trình): không vẽ,
    // không nhận nhấn, không capture; con lăn và phím vẫn cuộn.
    let metrics = ThumbMetrics::of(axis, track, view, max, theme.controls.min_target, scale);
    ScrollInfo {
        axis,
        offset,
        max_offset: max,
        track,
        thumb: metrics.map(|m| m.rect(track, offset, max)),
        travel: metrics.map_or(0.0, |m| m.travel_px * m.unit),
    }
}

/// Experimental: Tính layout cho cả cây (flex một trục, U3). Xác định: cùng đầu vào cho cùng kết quả.
///
/// # Thuật toán
///
/// Bốn lượt trên cây duyệt trước (không đệ quy, nên cây sâu không tràn ngăn xếp):
///
/// 1. **Đo tự nhiên** (dưới lên): hộp chữ chưa xuống dòng của nhãn/nút, kích thước vừa khít của vùng chứa.
/// 2. **Bề rộng** (trên xuống): `Fixed` lấy cỡ cố định; `Hug` lấy cỡ tự nhiên; phần còn lại của trục chính
///    chia cho `Fill` theo trọng số.
/// 3. **Chiều cao theo bề rộng** (dưới lên): nhãn xuống dòng theo bề rộng nội dung đã định (`max_width` =
///    bề rộng, chỉ khi hẹp hơn chữ).
/// 4. **Chiều cao và vị trí** (trên xuống): chia trục chính dọc, căn trục phụ, `justify`.
///
/// Rect được tính bằng số thực rồi snap vào pixel vật lý ở cạnh (xem [`snap_to_pixel`]), nên hai cạnh kề
/// nhau luôn trùng nhau, không có khe hở hay chồng nhau, và quan hệ chứa nhau được giữ.
///
/// # Quy ước theo loại
///
/// - `Column`, `Panel`, `ScrollView`: trục chính dọc. `Row`, `ScrollRow`: trục chính ngang. `Stack`: chồng lớp.
///   `Label` và `Button` cũng xếp con (nếu có) kiểu `Stack`, trong vùng nội dung.
/// - Trục chính: con `Fixed` lấy cỡ đó, con `Hug` lấy cỡ tự nhiên (không co lại khi thiếu chỗ), phần còn
///   lại (sau `gap`) chia cho con `Fill(w)` theo trọng số `w`; con vi phạm `min`/`max` bị đóng băng rồi
///   chia lại. Trọng số không hợp lệ (NaN, âm, vô cực) coi là 0 (con lấy `min`); trọng số hữu hạn không bị kẹp
///   vào `MAX_DIMENSION` nên tỉ lệ giữa chúng luôn được giữ. Thiếu chỗ thì con `Fill`
///   lấy `min` và nội dung tràn ra ngoài (xem `content_size`).
/// - Với vùng chứa `Hug`, con `Fill` góp cỡ tự nhiên của nó vào kích thước vừa khít của cha (nên cha
///   không xẹp về 0).
/// - `justify` chỉ có tác dụng khi không con nào là `Fill` (trọng số > 0) và còn chỗ trống; thiếu chỗ thì
///   con xếp từ đầu như `Start`.
/// - Trục phụ: `Align::Start`/`Center`/`End` đặt con theo mép tương ứng; `Stretch` giãn con `Hug` ra hết
///   bề rộng/cao của vùng nội dung (con `Fixed` giữ nguyên). Con `Fill` trên trục phụ luôn đầy vùng nội
///   dung (trọng số không có nghĩa). Theo **chiều ngang**, con `Hug` là nhãn có `wrap` hoặc vùng chứa có con của
///   `Column`/`Panel`/`ScrollView`/`Stack` bị co về bề rộng vùng nội dung khi tự nhiên rộng hơn (để chữ
///   xuống dòng); nút và lá không con giữ cỡ tự nhiên; `Row` không co con theo trục chính.
/// - `Stack`: mỗi con theo `Length` của nó trên từng trục; `align` căn theo chiều ngang, `justify` căn
///   theo chiều dọc (`SpaceBetween` như `Start`).
/// - `Label`: đo chữ theo `StyleProps::text_style` (vai trò chữ, độ đậm, kiểu nghiêng; cùng kiểu với chữ do `paint` vẽ); chỉ khi
///   `StyleProps::wrap` (mặc định tắt) và bề rộng nội dung hẹp hơn chữ thì đo lại với
///   `max_width` = bề rộng nội dung để xuống dòng (kể cả khi bề rộng nội dung là 0: khi đó `max_width` = 0
///   và chiều cao do bản đo quyết định; `FixedAdvanceMeasure` coi 0 là không xuống dòng). `Button`: chữ theo `StyleProps::text_style` cộng padding mặc định
///   `spacing.md` ngang và `spacing.xs` dọc, chiều cao `Hug`/`Fill` không nhỏ hơn 32 dp (cỡ điều khiển
///   của chuẩn nhìn) ở mọi trục xếp (chia `Fill` trên trục chính dọc, `Stretch` và `Fill` trên trục phụ,
///   `Stack`); `Fixed` hay `min` tường minh được tôn trọng, còn `max` tường minh nhỏ hơn 32 dp thắng sàn. Chữ của nút không xuống dòng.
/// - `Panel`: như `Column`, padding mặc định `spacing.md` khi `Element::padding` chưa được gọi (gọi
///   `padding(Insets::ZERO)` để bỏ). Các loại khác mặc định không padding.
/// - `Modal`: xếp con kiểu `Stack`; `Element::modal` đặt sẵn `Fill` hai trục (đầy vùng nội dung của `Stack` cha) cùng
///   `align`/`justify`/`padding` theo `Placement`, nên nội dung được căn mà không cần luật riêng (xem `widgets::modal`).
///   Luật riêng duy nhất: con bị **kẹp vào rect của nút `modal`** (con nhỏ hơn không ra ngoài dù padding lớn; con lớn
///   hơn bám mép trên/trái và tràn về phải/dưới).
/// - `Popup`: nội dung không lớn hơn rect của nút `popup` (kể cả `Fixed`) và không hẹp hơn neo khi `match_width`; đặt cạnh neo
///   theo rect đã cuộn của neo, lật và kẹp như ở `widgets::popup`. `align`, `justify`, `padding` của nó không đổi chỗ đặt.
/// - `ScrollView`: như `Column` và cắt (`clip`) con theo rect của nó, rồi dời mọi hậu duệ lên đúng
///   `WidgetState::scroll_offset` của nó (đọc từ `runtime`). Độ lệch được kẹp vào `[0, max_offset]` (NaN là 0;
///   `max_offset` là chiều cao nội dung chưa cuộn trừ chiều cao vùng nội dung, không âm) và snap vào pixel vật
///   lý, nên cạnh mọi rect vẫn nằm trên lưới pixel; độ lệch đã áp và hình thanh cuộn nằm ở
///   [`LayoutNode::scroll`]. Độ lệch 0 cho đúng kết quả như khi chưa có cuộn. Cuộn lồng nhau cộng dồn. Chiều cao
///   của `ScrollView` phải bị ràng buộc (`Fixed`, `Fill` trong cha có chiều cao, hoặc `max`): `Hug` thì nó cao
///   bằng nội dung và không có gì để cuộn.
/// - `ScrollRow`: như `ScrollView` theo trục ngang, xếp con như `Row`. Khác `Row`: con `Fill` không hẹp hơn bề rộng tự nhiên của nó.
/// - `TabBar`: lá cao `controls.tab_bar_height` khi chiều cao `Hug`/`Fill` (sàn chiều cao như nút), cắt theo rect
///   của nó; không có kích thước tự nhiên theo chiều rộng (`Element::tab_bar` đặt sẵn `Fill(1.0)`). Các tab là
///   vùng con do `widgets::tabs::TabStrip` tính, không phải nút layout. `scroll_offset` của nó (độ lệch ngang của dải
///   tab) layout không đọc: không có `LayoutNode::scroll`, và dời theo một `ScrollView` tổ tiên như mọi hậu duệ (rect và
///   clip của nó đã cuộn; vẽ và hit-test của các tab dựng từ chính hai giá trị đó).
/// - `VirtualList`: cao `số hàng × chiều cao hàng` (cộng padding), không theo con; con thứ `k` là hàng `đầu dải + k` (dải hàng
///   đang có node nằm trong `runtime`), rộng bằng vùng nội dung và đặt ở `chỉ số × chiều cao hàng`. `gap`, `align` và
///   `justify` của danh sách không có tác dụng. `content_size` là cỡ của cả danh sách.
/// - `Checkbox`: ô vuông `controls.icon_size` và khoảng `spacing.sm` trước nhãn một dòng, cao ít nhất `controls.control_height`
///   (sàn như nút), đệm ngang mặc định `spacing.xs` (chỗ cho vòng focus). Nhãn không xuống dòng.
/// - `Switch`: như `Checkbox`, chỗ trước nhãn là rãnh rộng `2 × controls.icon_size` và khoảng `spacing.sm`.
/// - `ProgressBar`: rộng 160 dp và cao 8 dp khi app không đặt cỡ.
/// - `Slider`: rộng 160 dp cộng đệm ngang `spacing.xs` và cao `controls.control_height` khi app không đặt cỡ.
/// - `RadioGroup`: xếp các mục như `Column`; mỗi mục (`Radio`) như `Checkbox`.
/// - `Table`: xếp con như `Column`. Các hàng của danh sách ảo trong nó nhận mép cột từ các ô của tiêu đề.
/// - `SplitPane`: ô và vạch xen kẽ dọc trục của nó; vạch dày `controls.splitter_size`, các ô chia phần còn lại theo cỡ khai
///   trong `Pane` (hợp đồng ở [`widgets::split`](crate::widgets::split)). Trên trục kia mọi con đầy vùng nội dung. Mỗi ô cắt
///   (`clip`) nội dung theo rect của nó. `width`, `height`, `min`, `max` của nội dung ô, và `gap`, `align`, `justify` của
///   `SplitPane` không có tác dụng. Cỡ tự nhiên dọc trục là tổng cỡ khai (ô `fill` góp `min`) cộng các vạch.
/// - `Dock`: thanh tab, nội dung và vạch của mọi ô là con trực tiếp, đặt theo cây chia và tỉ lệ (hợp đồng ở
///   [`widgets::dock`](crate::widgets::dock)). Mỗi con cắt theo rect của nó; thuộc tính layout của các con, và `gap`, `align`,
///   `justify` của `Dock` không có tác dụng. Cỡ tự nhiên là cỡ nhỏ nhất của cả cây.
/// - Gốc đặt ở `(0, 0)` và chiếm đúng `viewport` (bỏ qua `Length`/`min`/`max` của gốc); như mọi nút,
///   rect của gốc được snap vào pixel vật lý.
///
/// # Trường của [`LayoutNode`]
///
/// - `measured`: kích thước tự nhiên (hộp chữ chưa xuống dòng hoặc kích thước vừa khít của con) cộng
///   padding hiệu lực, **chưa** áp `Length`/`min`/`max`.
/// - `content_size`: bao hộp của rect (đã snap) của các con, tính từ góc `content`; lớn hơn `content`
///   nghĩa là nội dung tràn.
/// - Padding lớn hơn rect làm vùng nội dung rỗng và nằm trên cạnh rect.
///
/// Mọi chiều dài, padding và `gap` được kẹp vào `[0, MAX_DIMENSION]` (giá trị không hợp lệ thành 0),
/// nên rect phát ra luôn hữu hạn.
///
/// # Lỗi
///
/// [`LayoutError::InvalidViewport`] nếu viewport không hữu hạn, âm hoặc lớn hơn [`MAX_DIMENSION`]
/// (viewport 0 là hợp lệ: gốc cỡ 0, con `Fill` và con rỗng cũng cỡ 0 trừ khi `min_size` buộc lớn hơn; còn
/// con `Fixed` giữ cỡ của nó và tràn ra ngoài, nút `Hug`/`Fill` giữ sàn chiều cao 32 dp); [`LayoutError::Reconcile`] nếu cây trùng khóa. Không
/// panic với đầu vào bất kỳ.
pub fn layout<Msg>(
    root: &Element<Msg>,
    input: &LayoutInput<'_>,
    measure: &mut dyn TextMeasure,
    runtime: &UiRuntime,
) -> Result<LayoutTree, LayoutError> {
    let input = check_layout_input(*input)?;
    let tree = ResolvedTree::resolve(root)?;
    Ok(layout_resolved(&tree, &input, measure, runtime))
}

/// Đầu vào layout đã qua [`check_layout_input`]: chỉ dựng được qua hàm đó, nên [`layout_resolved`] nhận nó thì không
/// còn lỗi nào để trả.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CheckedLayoutInput<'a>(LayoutInput<'a>);

impl<'a> CheckedLayoutInput<'a> {
    /// Đầu vào đã kiểm.
    pub(crate) fn get(&self) -> &LayoutInput<'a> {
        &self.0
    }
}

/// Mọi điều kiện lỗi của layout không phụ thuộc cây (viewport không hữu hạn, âm hoặc quá [`MAX_DIMENSION`]); lỗi còn lại
/// của [`layout`] là trùng khoá, do [`ResolvedTree::resolve`] kiểm. Dùng chung cho `layout` và cho bước "kiểm" của
/// `UiApp::rebuild` (kiểm hết trước khi đổi runtime), nên hai nơi không thể lệch nhau.
pub(crate) fn check_layout_input(
    input: LayoutInput<'_>,
) -> Result<CheckedLayoutInput<'_>, LayoutError> {
    let viewport = input.viewport;
    let valid = |v: f32| v.is_finite() && (0.0..=MAX_DIMENSION).contains(&v);
    if !(valid(viewport.width) && valid(viewport.height)) {
        return Err(LayoutError::InvalidViewport(viewport));
    }
    Ok(CheckedLayoutInput(input))
}

/// Mép các cột cho hàng của danh sách ảo `list`: vùng nội dung của từng ô trong tiêu đề (con đầu, `split_pane` hàng ngang) của
/// `table` tổ tiên gần nhất. Tiêu đề đứng trước thân trong thứ tự duyệt trước nên `nodes` đã có nó. `None` khi danh sách ngoài
/// bảng, hoặc bảng dựng tay không đúng dạng đó.
fn table_columns<Msg>(
    flat: &[(&Element<Msg>, Option<usize>, u16)],
    children: &[Vec<usize>],
    nodes: &[LayoutNode],
    list: usize,
) -> Option<Arc<[ColumnSpan]>> {
    header_cells(flat, children, list)?
        .map(|cell| {
            // Chưa có node: danh sách nằm trong chính tiêu đề.
            let content = nodes.get(cell)?.content;
            let left = content.origin.x;
            Some(ColumnSpan {
                left,
                right: left + content.size.width,
                end: flat[cell].0.layout_props().justify == Justify::End,
            })
        })
        .collect()
}

/// Các ô tiêu đề (nút, theo thứ tự cột) của bảng chứa danh sách `list`; `None` như ở [`table_columns`].
fn header_cells<'a, Msg>(
    flat: &[(&Element<Msg>, Option<usize>, u16)],
    children: &'a [Vec<usize>],
    list: usize,
) -> Option<impl Iterator<Item = usize> + 'a> {
    let mut ancestors = std::iter::successors(flat[list].1, |&at| flat[at].1);
    let table = ancestors.find(|&at| matches!(flat[at].0.kind(), ElementKind::Table))?;
    let header = *children[table].first()?;
    let ElementKind::SplitPane(spec) = flat[header].0.kind() else {
        return None;
    };
    let cells = children[header].iter().step_by(2).take(spec.panes.len());
    (spec.axis == SplitAxis::Row).then(|| cells.copied())
}

/// Hộp của các widget trong ô: (con của hàng, nút mà nó lấy bề ngang), theo thứ tự nút. Trong bảng đó là ô tiêu đề cùng cột; ngoài
/// bảng ô đầu là cả hàng. Con không có mặt ở đây (cột không có, hay hàng dựng tay có con thừa) thì có cỡ 0.
fn cell_boxes<Msg>(
    flat: &[(&Element<Msg>, Option<usize>, u16)],
    children: &[Vec<usize>],
    items: &[Item<'_>],
) -> Vec<(usize, usize)> {
    let mut boxes = Vec::new();
    // Các hàng của một danh sách dùng chung ô tiêu đề.
    let mut shared: Option<(usize, Option<Vec<usize>>)> = None;
    for (row, &(element, parent, _)) in flat.iter().enumerate() {
        let (Mode::Cells, ElementKind::ListEntry(ListEntry::Cells(spec))) =
            (items[row].mode, element.kind())
        else {
            continue;
        };
        let header = parent.and_then(|list| {
            if shared.as_ref().is_none_or(|&(at, _)| at != list) {
                let cells = header_cells(flat, children, list);
                shared = Some((list, cells.map(Iterator::collect)));
            }
            shared.as_ref().and_then(|(_, cells)| cells.as_ref())
        });
        for (&child, &column) in children[row].iter().zip(&spec.slots) {
            let source = match header {
                Some(cells) => cells.get(column).copied(),
                None => (column == 0).then_some(row),
            };
            boxes.extend(source.map(|source| (child, source)));
        }
    }
    boxes
}

/// Nút mà con `child` của một hàng lấy bề ngang (`boxes`: [`cell_boxes`]).
fn cell_box(boxes: &[(usize, usize)], child: usize) -> Option<usize> {
    let found = boxes.binary_search_by_key(&child, |&(node, _)| node);
    found.ok().map(|at| boxes[at].1)
}

/// Một `popup` của cây (`node`: chỉ số nút).
struct Anchored {
    node: usize,
    /// `None`: không tìm thấy neo, hay điểm neo không hữu hạn.
    target: Option<Target>,
    match_width: bool,
}

/// Neo đã tìm thấy.
#[derive(Clone, Copy)]
enum Target {
    /// Nút đứng trước popup trong cây.
    Node(usize),
    Point(Point),
}

impl Anchored {
    fn new(node: usize, anchor: &Anchor, match_width: bool, ids: &[ResolvedWidget]) -> Self {
        let target = match anchor {
            Anchor::Widget(key) => ids[..node]
                .iter()
                .rposition(|w| matches!(w.id.path().last(), Some(Segment::Keyed(k)) if k == key))
                .map(Target::Node),
            Anchor::Point(p) => (p.x.is_finite() && p.y.is_finite()).then_some(Target::Point(*p)),
        };
        Self {
            node,
            target,
            match_width,
        }
    }
}

/// Popup ở nút `at`, nếu nút đó là popup (`popups`: theo thứ tự nút).
fn popup_at(popups: &[Anchored], at: usize) -> Option<&Anchored> {
    let found = popups.binary_search_by_key(&at, |popup| popup.node);
    found.ok().map(|found| &popups[found])
}

/// Sai số cho phép khi xét nội dung popup có vừa một phía của neo không: nhỏ hơn một pixel ở mọi scale thật.
const POPUP_FIT_EPS: f32 = 0.01;

/// Góc trên trái của nội dung cỡ `size` cạnh `anchor`, trong `region`: dưới neo và trùng mép trái; không đủ chỗ dưới mà đủ chỗ
/// trên thì lật lên; rồi kẹp vào `region` (`size` không lớn hơn nó). `None`: giữa `region`.
pub(crate) fn popup_origin(
    region: Rect,
    size: Size,
    anchor: Option<Rect>,
    gap: f32,
    scale: f32,
) -> Point {
    let snap = |v| snap_to_pixel(v, scale);
    let (left, top) = (region.origin.x, region.origin.y);
    // Mép trái/trên xa nhất mà nội dung còn nằm trong vùng.
    let last = Point::new(
        left + (region.size.width - size.width).max(0.0),
        top + (region.size.height - size.height).max(0.0),
    );
    let Some(anchor) = anchor else {
        return Point::new(snap((left + last.x) / 2.0), snap((top + last.y) / 2.0));
    };
    let below = snap(anchor.origin.y + anchor.size.height + gap);
    let above = snap(anchor.origin.y - gap - size.height);
    let flips = below > last.y + POPUP_FIT_EPS && above >= top - POPUP_FIT_EPS;
    let y = if flips { above } else { below };
    Point::new(
        snap(anchor.origin.x).min(last.x).max(left),
        y.min(last.y).max(top),
    )
}

/// Thân của [`layout`] trên cây đã gán id (dùng lại id của `tree`, không phân giải lại) và đầu vào đã kiểm: không có
/// đường lỗi.
pub(crate) fn layout_resolved<Msg>(
    tree: &ResolvedTree<'_, Msg>,
    input: &CheckedLayoutInput<'_>,
    measure: &mut dyn TextMeasure,
    runtime: &UiRuntime,
) -> LayoutTree {
    let input = input.get();
    let viewport = input.viewport;
    let root = tree.root();
    let ids = tree.widgets();
    let theme = input.theme;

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
    // Lưới hàng để riêng: gần như mọi cây có không hay một danh sách ảo, nên nút thường không mang gì cho nó.
    let mut grids: Vec<(usize, RowGrid)> = Vec::new();
    let mut splits: Vec<Split<'_>> = Vec::new();
    let mut docks: Vec<Docked<'_>> = Vec::new();
    let mut popups: Vec<Anchored> = Vec::new();
    let mut items: Vec<Item<'_>> = flat
        .iter()
        .enumerate()
        .map(|(i, &(element, _, _))| {
            if let ElementKind::VirtualList(list) = element.kind() {
                grids.push((i, RowGrid::of(list, theme.controls.min_target)));
            }
            if let ElementKind::SplitPane(spec) = element.kind() {
                let held = runtime
                    .state(&ids[i].id)
                    .and_then(|s| s.split_sizes.as_deref());
                splits.push(Split::new(i, spec, held, theme.controls.splitter_size));
            }
            if let ElementKind::Dock(parts) = element.kind() {
                // Tỉ lệ giữ tạm nằm ở state của chính vạch.
                let held = |child: usize| {
                    let splitter = *children[i].get(child)?;
                    let state = runtime.state(&ids[splitter].id)?;
                    state.split_sizes.as_deref()?.first().copied()
                };
                docks.push(Docked::new(i, parts, &theme.controls, held));
            }
            if let ElementKind::Popup {
                anchor,
                match_width,
                ..
            } = element.kind()
            {
                popups.push(Anchored::new(i, anchor, *match_width, ids));
            }
            let k = kind_layout(element.kind(), theme);
            let props = element.layout_props();
            let text_style = element.style_props().text_style(&theme.typography);
            let pad = effective_padding(element, theme);
            let floor = match k.rows {
                Some(rows) => rows as f32 * line_height(&text_style) + pad.vertical(),
                None => k.min_height,
            };
            Item {
                props,
                mode: k.mode,
                text: k.text,
                text_style,
                wrap: k.wrap && element.style_props().wrap,
                shrinkable: k.shrinkable,
                pad,
                floor: sane(floor),
                clips: k.clips,
                contains: k.contains,
                scrolls: k.scrolls,
                lead: sane(k.lead),
                image: k.image,
                end: false,
            }
        })
        .collect();
    // Các vạch đang kéo trong một `scroll_row` (`Split::held_width`).
    let in_row = |i: usize| {
        std::iter::successors(flat[i].1, |&at| flat[at].1)
            .any(|at| matches!(flat[at].0.kind(), ElementKind::ScrollRow))
    };
    // Nội dung tràn khỏi ô không vẽ và không bấm được sang ô bên cạnh.
    for split in &splits {
        for (slot, &c) in children[split.node].iter().enumerate() {
            items[c].clips |= split.is_pane(slot) || slot >= split.slots();
        }
    }
    for dock in &docks {
        for &c in &children[dock.node] {
            items[c].clips = true;
        }
    }
    // Ô chứa widget có đệm ngang và chiều căn của ô tiêu đề cùng cột, và cắt widget tràn.
    let cell_boxes = cell_boxes(&flat, &children, &items);
    for cell in 0..n {
        let row = flat[cell].1.filter(|&p| items[p].mode == Mode::Cells);
        items[cell].clips |= row.is_some();
    }
    for &(cell, source) in &cell_boxes {
        if flat[cell].1 != Some(source) {
            let Insets { left, right, .. } = items[source].pad;
            items[cell].pad = Insets {
                left,
                right,
                ..Insets::ZERO
            };
            items[cell].end = flat[source].0.layout_props().justify == Justify::End;
        }
    }
    let items = items;
    let gap_of = |i: usize| sane(items[i].props.gap);

    // Lượt 1 (dưới lên): kích thước tự nhiên.
    let mut own = vec![zero(); n]; // hộp chữ chưa xuống dòng
    let mut measured = vec![zero(); n]; // tự nhiên + padding, chưa áp Length/min/max
    let mut nat = vec![zero(); n]; // kích thước ngoài khi chưa bị cha ép
    for i in (0..n).rev() {
        let it = &items[i];
        let p = it.props;
        let text = match it.text {
            Some(t) => {
                let s = measure.measure(t, &it.text_style);
                Size::new(sane(s.width), sane(s.height))
            }
            None => zero(),
        };
        let kids = match it.mode {
            Mode::Rows => Size::new(0.0, grid_at(&grids, i).extent()),
            mode @ Mode::Split(_) => {
                let split = &splits[split_at(&splits, i)];
                let panes = children[i].iter().take(split.slots()).step_by(2);
                let natural = split.natural(combine(mode, panes.map(|&c| nat[c]), 0.0));
                match split.held_width() {
                    Some(width) if in_row(i) => Size::new(width, natural.height),
                    _ => natural,
                }
            }
            Mode::Dock => docks[dock_at(&docks, i)].natural(),
            mode => combine(mode, children[i].iter().map(|&c| nat[c]), gap_of(i)),
        };
        let picture = it.image.unwrap_or_else(zero);
        measured[i] = Size::new(
            (text.width + it.lead).max(picture.width).max(kids.width) + it.pad.horizontal(),
            text.height.max(picture.height).max(kids.height) + it.pad.vertical(),
        );
        let mut width = outer_extent(p.width, measured[i].width, 0.0, p.min.width, p.max.width);
        let mut content_height = measured[i].height;
        if let Some(image) = it.image {
            match (p.width, p.height) {
                // Chỉ cao đã định: rộng theo tỉ lệ từ chiều cao đã kẹp.
                (Length::Hug, Length::Fixed(_)) => {
                    let height = outer_extent(
                        p.height,
                        measured[i].height,
                        it.floor,
                        p.min.height,
                        p.max.height,
                    );
                    let inner = (height - it.pad.vertical()).max(0.0);
                    let inner = by_ratio(inner, image.height, image.width).max(kids.width);
                    width = outer_extent(
                        p.width,
                        inner + it.pad.horizontal(),
                        0.0,
                        p.min.width,
                        p.max.width,
                    );
                }
                // Cao `Hug` theo bề rộng (đã định, hoặc đã kẹp theo `min`/`max`).
                (_, Length::Hug) => {
                    let inner = (width - it.pad.horizontal()).max(0.0);
                    let tall = by_ratio(inner, image.width, image.height);
                    content_height = tall.max(kids.height) + it.pad.vertical();
                    // Rộng cũng `Hug` mà `max.height` kẹp cao: co rộng theo cao đã kẹp (`min.width` vẫn thắng).
                    let limit = (p.max.height - it.pad.vertical()).max(0.0);
                    if p.width == Length::Hug && tall > limit {
                        let inner = by_ratio(limit, image.height, image.width).max(kids.width);
                        width = outer_extent(
                            p.width,
                            inner + it.pad.horizontal(),
                            0.0,
                            p.min.width,
                            p.max.width,
                        );
                    }
                }
                _ => {}
            }
        }
        nat[i] = Size::new(
            width,
            outer_extent(
                p.height,
                content_height,
                it.floor,
                p.min.height,
                p.max.height,
            ),
        );
        own[i] = text;
    }

    // Lượt 2 (trên xuống): bề rộng.
    let mut w = vec![0.0f32; n];
    w[0] = viewport.width;
    for i in 0..n {
        let it = &items[i];
        let cw = (w[i] - it.pad.horizontal()).max(0.0);
        match it.mode {
            Mode::Horizontal => {
                let flex: Vec<Flex> = children[i]
                    .iter()
                    .map(|&c| {
                        let p = items[c].props;
                        // Trong vùng cuộn ngang, thiếu chỗ thì cuộn chứ không ép con `Fill`.
                        let floor = if it.scrolls.is_some() {
                            nat[c].width
                        } else {
                            0.0
                        };
                        flex_of(p.width, nat[c].width, floor, p.min.width, p.max.width)
                    })
                    .collect();
                for (&c, size) in children[i].iter().zip(distribute(&flex, cw, gap_of(i))) {
                    w[c] = size;
                }
            }
            Mode::Split(axis) => {
                let at = split_at(&splits, i);
                if axis == SplitAxis::Row {
                    splits[at].divide(cw);
                }
                let split = &splits[at];
                for (slot, &c) in children[i].iter().enumerate() {
                    w[c] = match axis {
                        SplitAxis::Row => split.extent(slot),
                        SplitAxis::Column if slot < split.slots() => cw,
                        SplitAxis::Column => 0.0,
                    };
                }
            }
            Mode::Dock => {
                let at = dock_at(&docks, i);
                docks[at].divide(SplitAxis::Row, cw);
                for (slot, &c) in children[i].iter().enumerate() {
                    w[c] = docks[at].span(SplitAxis::Row, slot).1;
                }
            }
            Mode::Cells => {
                for &c in &children[i] {
                    w[c] = cell_box(&cell_boxes, c).map_or(0.0, |source| w[source]);
                }
            }
            Mode::Vertical | Mode::Overlay | Mode::Rows => {
                let stretch = it.props.align == Align::Stretch;
                for &c in &children[i] {
                    let p = items[c].props;
                    // Chỉ nhãn (chữ xuống dòng được), ảnh và vùng chứa có con mới co lại cho vừa; nút (kể cả nút
                    // có con) giữ bề rộng chữ.
                    let picture = items[c].image.is_some();
                    let can_shrink = items[c].shrinkable
                        && (items[c].wrap || picture || !children[c].is_empty());
                    // `Stretch` không giãn ảnh `Hug`: ảnh nhỏ không được phóng theo cha.
                    let hug = if stretch && !picture {
                        cw
                    } else if can_shrink {
                        nat[c].width.min(cw)
                    } else {
                        nat[c].width
                    };
                    w[c] = cross_extent(p.width, 0.0, p.min.width, p.max.width, hug, cw);
                }
                if let Some(popup) = popup_at(&popups, i) {
                    // Neo đứng trước popup nên bề rộng của nó đã định.
                    let least = match popup.target {
                        Some(Target::Node(anchor)) if popup.match_width => w[anchor],
                        _ => 0.0,
                    };
                    for &c in &children[i] {
                        w[c] = w[c].max(least).min(w[i]);
                    }
                }
            }
        }
    }

    // Lượt 3 (dưới lên): chiều cao theo bề rộng đã định (nhãn xuống dòng).
    let mut hh = vec![0.0f32; n];
    let mut wrap_width = vec![None; n];
    for i in (0..n).rev() {
        let it = &items[i];
        let p = it.props;
        let cw = (w[i] - it.pad.horizontal()).max(0.0);
        let narrower = cw + WRAP_EPS < own[i].width;
        if it.wrap {
            // Không xuống dòng thì `max_width` không được nhỏ hơn chữ (kể cả trong khoảng `WRAP_EPS`).
            wrap_width[i] = Some(if narrower { cw } else { cw.max(own[i].width) });
        }
        let own_h = match it.text {
            Some(t) if it.wrap && narrower => {
                sane(measure.measure(t, &it.text_style.with_max_width(cw)).height)
            }
            _ => own[i].height,
        };
        // Ảnh: cao `Hug` theo bề rộng đã định; cao khác thì góp cỡ tự nhiên.
        let own_h = match it.image {
            Some(image) if p.height == Length::Hug => by_ratio(cw, image.width, image.height),
            Some(image) => image.height,
            None => own_h,
        };
        let kids_h = match it.mode {
            Mode::Rows => grid_at(&grids, i).extent(),
            mode @ Mode::Split(_) => {
                let split = &splits[split_at(&splits, i)];
                let panes = children[i].iter().take(split.slots()).step_by(2);
                let cross = combine(mode, panes.map(|&c| Size::new(0.0, hh[c])), 0.0);
                split.natural(cross).height
            }
            Mode::Dock => docks[dock_at(&docks, i)].natural().height,
            mode => {
                let kids = children[i].iter().map(|&c| Size::new(0.0, hh[c]));
                combine(mode, kids, gap_of(i)).height
            }
        };
        hh[i] = outer_extent(
            p.height,
            own_h.max(kids_h) + it.pad.vertical(),
            it.floor,
            p.min.height,
            p.max.height,
        );
    }

    // Lượt 4 (trên xuống): chiều cao và vị trí.
    let mut h = vec![0.0f32; n];
    let mut x = vec![0.0f32; n];
    let mut y = vec![0.0f32; n];
    h[0] = viewport.height;
    for i in 0..n {
        let it = &items[i];
        let p = it.props;
        let cx = x[i] + it.pad.left.min(w[i]);
        let cy = y[i] + it.pad.top.min(h[i]);
        let cw = (w[i] - it.pad.horizontal()).max(0.0);
        let ch = (h[i] - it.pad.vertical()).max(0.0);
        let gap = gap_of(i);
        let kids = &children[i];
        let k = kids.len();
        let gaps = gap * k.saturating_sub(1) as f32;
        match it.mode {
            Mode::Vertical => {
                let flex: Vec<Flex> = kids
                    .iter()
                    .map(|&c| {
                        let q = items[c].props;
                        flex_of(q.height, hh[c], items[c].floor, q.min.height, q.max.height)
                    })
                    .collect();
                let sizes = distribute(&flex, ch, gap);
                let has_fill = flex.iter().any(|f| f.weight > 0.0);
                let used = sizes.iter().sum::<f32>() + gaps;
                let (lead, extra) = if has_fill {
                    (0.0, 0.0)
                } else {
                    justify_offsets(p.justify, ch - used, k)
                };
                let mut cursor = cy + lead;
                for (&c, size) in kids.iter().zip(sizes) {
                    h[c] = size;
                    y[c] = cursor;
                    x[c] = cx + align_offset(p.align, cw - w[c]);
                    cursor += size;
                    cursor += gap + extra;
                }
            }
            Mode::Horizontal => {
                let has_fill = kids.iter().any(
                    |&c| matches!(items[c].props.width, Length::Fill(wt) if weight_of(wt) > 0.0),
                );
                let used = kids.iter().map(|&c| w[c]).sum::<f32>() + gaps;
                let (lead, extra) = if has_fill {
                    (0.0, 0.0)
                } else {
                    let justify = if it.end { Justify::End } else { p.justify };
                    justify_offsets(justify, cw - used, k)
                };
                let stretch = p.align == Align::Stretch;
                let mut cursor = cx + lead;
                for &c in kids {
                    let q = items[c].props;
                    x[c] = cursor;
                    cursor += w[c];
                    cursor += gap + extra;
                    let hug = if stretch && items[c].image.is_none() {
                        ch
                    } else {
                        hh[c]
                    };
                    h[c] = cross_extent(
                        q.height,
                        items[c].floor,
                        q.min.height,
                        q.max.height,
                        hug,
                        ch,
                    );
                    y[c] = cy + align_offset(p.align, ch - h[c]);
                }
            }
            Mode::Overlay => {
                let popup = popup_at(&popups, i).is_some();
                for &c in kids {
                    let q = items[c].props;
                    // Lớp phủ (`contains`): padding là chỗ đặt (offset của `TopCenter`), không được lấn vào cỡ của nội
                    // dung. `Fill` đầy phần còn lại nhưng không thấp hơn chiều cao tự nhiên của con (tối đa cả rect
                    // của nút); phép kẹp bên dưới rồi đưa nội dung lên cho vừa rect.
                    let avail = if it.contains {
                        ch.max(hh[c].min(h[i]))
                    } else {
                        ch
                    };
                    h[c] = cross_extent(
                        q.height,
                        items[c].floor,
                        q.min.height,
                        q.max.height,
                        hh[c],
                        avail,
                    );
                    if popup {
                        h[c] = h[c].min(h[i]);
                    }
                    x[c] = cx + align_offset(p.align, cw - w[c]);
                    let vertical = match p.justify {
                        Justify::Start | Justify::SpaceBetween => 0.0,
                        Justify::Center => (ch - h[c]).max(0.0) / 2.0,
                        Justify::End => (ch - h[c]).max(0.0),
                    };
                    y[c] = cy + vertical;
                    if it.contains {
                        // Kẹp vào rect của chính nút (không phải vùng nội dung: padding là chỗ đặt, không phải lề).
                        x[c] = x[c].min(x[i] + w[i] - w[c]).max(x[i]);
                        y[c] = y[c].min(y[i] + h[i] - h[c]).max(y[i]);
                    }
                }
            }
            Mode::Split(axis) => {
                let at = split_at(&splits, i);
                if axis == SplitAxis::Column {
                    splits[at].divide(ch);
                }
                let split = &splits[at];
                let (mut next_x, mut next_y) = (cx, cy);
                for (slot, &c) in kids.iter().enumerate() {
                    (x[c], y[c]) = (next_x, next_y);
                    match axis {
                        SplitAxis::Row => {
                            h[c] = if slot < split.slots() { ch } else { 0.0 };
                            next_x += w[c];
                        }
                        SplitAxis::Column => {
                            h[c] = split.extent(slot);
                            next_y += h[c];
                        }
                    }
                }
            }
            Mode::Dock => {
                let at = dock_at(&docks, i);
                docks[at].divide(SplitAxis::Column, ch);
                for (slot, &c) in kids.iter().enumerate() {
                    let (top, height) = docks[at].span(SplitAxis::Column, slot);
                    x[c] = cx + docks[at].span(SplitAxis::Row, slot).0;
                    (y[c], h[c]) = (cy + top, height);
                }
            }
            // Rect của các hàng tính từ `content` của danh sách ở lượt đặt rect (`virtual_row_rect`); ở đây hàng nằm ở y = 0, để
            // widget trong ô của nó có toạ độ dọc tính từ đỉnh hàng (f32 của cả danh sách dài không đủ chính xác).
            Mode::Rows => {
                let height = grid_at(&grids, i).top(1) as f32;
                for &c in kids {
                    (x[c], h[c]) = (cx, height);
                }
            }
            Mode::Cells => {
                for &c in kids {
                    if let Some(source) = cell_box(&cell_boxes, c) {
                        (x[c], y[c], h[c]) = (x[source], cy, ch);
                    }
                }
            }
        }
    }

    // Đặt rect: snap theo cạnh (chưa tính cuộn), bao hộp của con, rồi cuộn và clip theo tổ tiên.
    let scale = input.scale_factor;
    let rects: Vec<Rect> = (0..n)
        .map(|i| {
            snap_rect(
                Rect::new(Point::new(x[i], y[i]), Size::new(w[i], h[i])),
                scale,
            )
        })
        .collect();
    let contents: Vec<Rect> = (0..n)
        .map(|i| {
            let it = &items[i];
            snap_rect(
                Rect::new(
                    Point::new(x[i] + it.pad.left.min(w[i]), y[i] + it.pad.top.min(h[i])),
                    Size::new(
                        (w[i] - it.pad.horizontal()).max(0.0),
                        (h[i] - it.pad.vertical()).max(0.0),
                    ),
                ),
                scale,
            )
        })
        .collect();

    // Bao hộp của rect thật (chưa cuộn) của các con, từ góc vùng nội dung của cha. Cuộn tịnh tiến cha và con
    // cùng một lượng nên không đổi bao hộp của widget nào, trừ chính `ScrollView` (nó không dời theo độ lệch
    // của mình): vì vậy bao hộp được tính trước khi cuộn và là kích thước nội dung "chưa cuộn" của nó.
    let mut extent = vec![zero(); n];
    for (i, &(_, parent, _)) in flat.iter().enumerate() {
        if let Some(p) = parent {
            let origin = contents[p].origin;
            let right = rects[i].origin.x + rects[i].size.width - origin.x;
            let bottom = rects[i].origin.y + rects[i].size.height - origin.y;
            extent[p].width = extent[p].width.max(right);
            extent[p].height = extent[p].height.max(bottom);
        }
    }
    // Các hàng chưa có rect ở đây: bao hộp của danh sách ảo là cả lưới.
    for &(i, grid) in &grids {
        extent[i] = Size::new(contents[i].size.width, grid.extent());
    }

    // `child_shift[i]`: độ dời của các con của `i`, cộng dồn độ lệch của mọi `ScrollView` tổ tiên và của chính `i`; với
    // `popup` là độ dời đưa nội dung tới cạnh neo. Duyệt trước nên cha luôn có giá trị trước con.
    let still = Point::new(0.0, 0.0);
    let mut child_shift = vec![still; n];
    let mut nodes: Vec<LayoutNode> = Vec::with_capacity(n);
    // Mép cột của danh sách ảo vừa gặp: tính một lần, các hàng của nó dùng chung.
    let mut columns: Option<(usize, Option<Arc<[ColumnSpan]>>)> = None;
    for i in 0..n {
        let it = &items[i];
        let (_, parent, depth) = flat[i];
        let shift = parent.map_or(still, |p| child_shift[p]);
        let list = parent.filter(|&p| !grids.is_empty() && items[p].mode == Mode::Rows);
        let (rect, content) = if let Some(p) = list {
            let first = runtime
                .virtual_state(&ids[p].id)
                .map_or(0, |state| state.rows.start);
            let row = virtual_row_rect(
                nodes[p].content,
                grid_at(&grids, p),
                first + children[p].binary_search(&i).unwrap_or(0),
                scale,
            );
            (row, row)
        } else if shift == still {
            (rects[i], contents[i])
        } else {
            (
                snap_rect(translate(rects[i], shift), scale),
                snap_rect(translate(contents[i], shift), scale),
            )
        };
        child_shift[i] = match list {
            Some(_) => Point::new(shift.x, rect.origin.y),
            None => shift,
        };
        let scroll = if let Some(axis) = it.scrolls {
            let view = axis.extent(contents[i].size);
            let max = (axis.extent(extent[i]) - view).max(0.0);
            // Độ lệch lưu trong runtime có thể lỗi thời (đổi cỡ, nội dung co lại) hoặc không hợp lệ: kẹp ở
            // đây nên layout luôn hợp lệ; `UiApp` ghi giá trị đã kẹp về runtime sau layout.
            let stored = runtime
                .state(&ids[i].id)
                .map_or(0.0, |state| state.scroll_offset);
            let offset = effective_offset(stored, max, scale);
            child_shift[i] = axis.shifted(shift, -offset);
            // Thanh cuộn đứng trong vùng nhìn của vùng cuộn theo trục kia gần nhất.
            let mut frame = rect;
            let mut outer = std::iter::successors(parent, |&at| flat[at].1);
            if let Some(at) = outer.find(|&at| items[at].scrolls.is_some_and(|a| a != axis)) {
                let seen = nodes[at].rect;
                let (end, seen_end) = (
                    Point::new(
                        rect.origin.x + rect.size.width,
                        rect.origin.y + rect.size.height,
                    ),
                    Point::new(
                        seen.origin.x + seen.size.width,
                        seen.origin.y + seen.size.height,
                    ),
                );
                match axis {
                    SplitAxis::Column if seen_end.x < end.x => {
                        frame.size.width = (seen_end.x - rect.origin.x).max(0.0);
                    }
                    SplitAxis::Row if seen_end.y < end.y => {
                        frame.size.height = (seen_end.y - rect.origin.y).max(0.0);
                    }
                    SplitAxis::Row | SplitAxis::Column => {}
                }
            }
            let mut info = scroll_info(axis, frame, offset, max, view, theme, scale);
            // Vùng cuộn ngang thấp tới mức thanh đè lên tiêu đề của bảng con: bỏ con trượt như khi dải quá ngắn
            // (con lăn và phím vẫn cuộn).
            let covers_header = axis == SplitAxis::Row
                && children[i].iter().any(|&table| {
                    matches!(flat[table].0.kind(), ElementKind::Table)
                        && children[table].first().is_some_and(|&header| {
                            let header = snap_rect(translate(rects[header], shift), scale);
                            overlaps(info.track, header)
                        })
                });
            if covers_header {
                (info.thumb, info.travel) = (None, 0.0);
            }
            Some(info)
        } else {
            None
        };
        if let (Some(popup), Some(&content)) = (popup_at(&popups, i), children[i].first()) {
            // Neo đứng trước popup nên đã có rect (đã cuộn).
            let (anchor, gap) = match popup.target {
                Some(Target::Node(at)) => (Some(nodes[at].rect), sane(theme.spacing.xs)),
                Some(Target::Point(at)) => (Some(Rect::new(at, zero())), 0.0),
                None => (None, 0.0),
            };
            let content = rects[content];
            let at = popup_origin(rect, content.size, anchor, gap, scale);
            child_shift[i] = Point::new(at.x - content.origin.x, at.y - content.origin.y);
        }
        let inherited = parent.and_then(|p| nodes[p].clip);
        let clip = if it.clips {
            Some(inherited.map_or(rect, |c| intersect(c, rect)))
        } else {
            inherited
        };
        let row_columns = list.and_then(|p| {
            if columns.as_ref().is_none_or(|&(at, _)| at != p) {
                columns = Some((p, table_columns(&flat, &children, &nodes, p)));
            }
            columns.as_ref().and_then(|(_, spans)| spans.clone())
        });
        nodes.push(LayoutNode {
            id: ids[i].id.clone(),
            tag: ids[i].tag,
            rect,
            content,
            // Rect của hàng là cả bề rộng danh sách, không phải `w[i]` của lượt 2: paint lấy bề rộng `content`.
            wrap_width: if list.is_some() { None } else { wrap_width[i] },
            clip,
            clips: it.clips,
            measured: measured[i],
            content_size: extent[i],
            scroll,
            split: matches!(it.mode, Mode::Split(_))
                .then(|| splits[split_at(&splits, i)].frame.clone())
                .flatten(),
            dock: parent
                .filter(|&p| items[p].mode == Mode::Dock)
                .and_then(|p| {
                    let slot = children[p].binary_search(&i).ok()?;
                    docks[dock_at(&docks, p)].frame(slot)
                }),
            parent,
            depth,
            columns: row_columns,
            slides: parent
                .is_some_and(|p| nodes[p].slides || items[p].scrolls == Some(SplitAxis::Row)),
        });
    }
    LayoutTree::from_nodes(nodes)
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

    // ---- Danh sách ảo ----

    use crate::components::ElementKind;
    use crate::components::kinds::list::{ListEntry, ListItem};
    use crate::components::kinds::virtual_list::{RowGrid, RowHeight, VirtualList, VirtualRow};

    type El = Element<()>;

    /// Cột [nhãn cao 10, `ScrollView` cao 280 chứa danh sách ảo `total` hàng cao `height`, nhãn], danh sách có node cho
    /// các hàng `rows`, cuộn tới `offset`.
    fn virtual_layout(
        total: usize,
        height: f32,
        rows: std::ops::Range<usize>,
        offset: f32,
        scale: f32,
    ) -> LayoutTree {
        let mut list = El::virtual_list(VirtualList::new(
            total,
            RowHeight::Fixed(height),
            |i| crate::id::Key::new(format!("k{i}")),
            |i| VirtualRow::Item {
                item: ListItem::new(format!("k{i}"), "x", ()),
                header: None,
            },
        ))
        .with_key("l");
        for i in rows.clone() {
            let entry = ListEntry::Item {
                item: ListItem::new(format!("k{i}"), "x", ()),
                grouped: false,
            };
            list = list.with_child(
                El::new(ElementKind::ListEntry(entry))
                    .with_key(format!("k{i}"))
                    .width(Length::Fill(1.0)),
            );
        }
        let tree = El::column(vec![
            El::label("a").height(Length::Fixed(10.0)),
            El::scroll_view(vec![list])
                .with_key("sv")
                .height(Length::Fixed(280.0)),
            El::label("b"),
        ]);
        let theme = Theme::light();
        let mut runtime = UiRuntime::new();
        runtime.reconcile(&tree).unwrap();
        let sv = WidgetId::root().keyed_child("sv".into());
        runtime.set_scroll_offset(&sv, offset);
        let grid = RowGrid {
            height,
            total: total.min(357_142),
        };
        runtime.materialized(&sv.keyed_child("l".into()), rows, grid);
        let input = LayoutInput::new(Size::new(200.0, 400.0), scale, &theme);
        layout(&tree, &input, &mut m(), &runtime).unwrap()
    }

    fn list_node(layout: &LayoutTree) -> &LayoutNode {
        let id = WidgetId::root()
            .keyed_child("sv".into())
            .keyed_child("l".into());
        layout.get(&id).unwrap()
    }

    #[test]
    fn a_virtual_list_is_as_tall_as_total_times_row_height() {
        for (total, want) in [(0, 0.0), (10, 280.0), (10_000, 280_000.0)] {
            let tree = virtual_layout(total, 28.0, 0..total.min(14), 0.0, 1.0);
            assert_eq!(list_node(&tree).rect.size.height, want, "{total} hàng");
            let sv = tree
                .get(&WidgetId::root().keyed_child("sv".into()))
                .unwrap();
            assert_eq!(sv.content_size.height, want, "{total} hàng");
        }
    }

    #[test]
    fn the_list_size_ignores_its_children() {
        let outside = |rows| {
            let tree = virtual_layout(10_000, 28.0, rows, 5_000.0, 1.0);
            tree.nodes()
                .iter()
                .filter(|n| n.tag != "list_entry")
                .map(|n| (n.id.clone(), n.rect, n.content_size, n.scroll))
                .collect::<Vec<_>>()
        };
        let reference = outside(170..200);
        assert_eq!(reference.len(), 5);
        assert_eq!(outside(0..0), reference, "không hàng nào");
        assert_eq!(outside(0..1), reference, "một hàng ở đầu");
        assert_eq!(outside(9_990..10_000), reference, "mười hàng cuối");
    }

    #[test]
    fn virtual_rows_sit_at_index_times_height_and_keep_the_list_height() {
        // Cao 40 (khác `list_row_height` 28): hàng cao đúng `height`, không theo sàn của `list_entry`.
        for (height, scale, offset) in [
            (28.0, 1.0, 0.0),
            (40.0, 1.0, 3_000.0),
            (24.0, 1.5, 1_234.5),
            (25.3, 1.25, 2_000.0),
        ] {
            let tree = virtual_layout(10_000, height, 100..130, offset, scale);
            let list = list_node(&tree);
            let rows: Vec<_> = tree
                .nodes()
                .iter()
                .filter(|n| n.tag == "list_entry")
                .collect();
            assert_eq!(rows.len(), 30);
            for (k, row) in rows.iter().enumerate() {
                let want = f64::from(list.rect.origin.y) + (100 + k) as f64 * f64::from(height);
                let gap = (f64::from(row.rect.origin.y) - want).abs();
                assert!(
                    gap <= 0.51 / f64::from(scale),
                    "cao {height}, hàng {}: {} cần {want}",
                    100 + k,
                    row.rect.origin.y
                );
                let tall = (row.rect.size.height - height).abs();
                assert!(tall <= 1.01 / scale, "hàng cao {}", row.rect.size.height);
                assert_eq!(row.rect.size.width, list.rect.size.width);
                assert_eq!(row.clip, list.clip);
            }
            // Hai hàng kề nhau không hở, không chồng.
            for pair in rows.windows(2) {
                let end = pair[0].rect.origin.y + pair[0].rect.size.height;
                assert!((end - pair[1].rect.origin.y).abs() < 1.0e-2, "cao {height}");
            }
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
        let wrapped = |t: &str, w: f32| m().measure(t, &st().with_max_width(w));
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
            m().measure("abcdefghij", &st().with_max_width(20.0)),
            Size::new(20.0, 37.5)
        );
    }

    #[test]
    fn wrapping_respects_hard_newlines() {
        assert_eq!(
            m().measure("ab\ncd", &st().with_max_width(100.0)),
            Size::new(10.0, 25.0)
        );
    }

    #[test]
    fn max_width_narrower_than_one_glyph_still_fits_one_column() {
        assert_eq!(
            m().measure("abc", &st().with_max_width(1.0)),
            Size::new(5.0, 37.5)
        );
    }

    #[test]
    fn invalid_max_width_means_no_wrapping() {
        for w in [f32::NAN, 0.0, -5.0, f32::INFINITY] {
            assert_eq!(
                m().measure("aaaa bbbb", &st().with_max_width(w)),
                Size::new(45.0, 12.5),
                "max_width = {w}"
            );
        }
    }

    #[test]
    fn family_does_not_change_the_fake_result() {
        let a = m().measure("abc", &st().with_family(FontFamily::Monospace));
        assert_eq!(a, m().measure("abc", &st().with_family(FontFamily::Serif)));
    }

    #[test]
    fn is_deterministic_and_usable_through_dyn() {
        let mut fake = m();
        let measure: &mut dyn TextMeasure = &mut fake;
        let first = measure.measure("hello world", &st().with_max_width(30.0));
        let second = measure.measure("hello world", &st().with_max_width(30.0));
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
            st().with_max_width(f32::NAN),
            st().with_max_width(1e30),
            st().with_max_width(f32::MIN_POSITIVE),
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
            let s = m().measure(text, &st().with_max_width(max_width));
            assert!(
                s.width.is_finite() && s.height.is_finite() && s.width >= 0.0 && s.height >= 0.0,
                "{text:?} => {s:?}"
            );
        }
        // Khoảng trắng treo cuối dòng đầy không tạo thêm dòng.
        let one = m().measure("aaaa", &st().with_max_width(20.0));
        let hung = m().measure("aaaa ", &st().with_max_width(20.0));
        assert_eq!(one, hung);
    }

    /// Codex u7-r4 #2: con trượt có kéo được hay không là **một** phép tính trên pixel sau làm tròn. Ca của r4: dải
    /// 31 px, con trượt tỉ lệ 30,0005 px (hành trình thật 0,9995 px), độ lệch ở giữa. Phép kiểm cũ (trước snap, dung sai
    /// 1e-3) nhận con trượt rồi snap hai cạnh thành `0..31` (phủ kín dải, hành trình 0, kéo bị từ chối). Nay con trượt
    /// làm tròn chiều dài một lần (30 px) nên hành trình đúng 1 px ở mọi độ lệch, và `travel` (cái lần kéo dùng) bằng
    /// đúng dải trừ con trượt đã vẽ.
    #[test]
    fn the_thumb_and_its_drag_travel_come_from_one_pixel_grid_definition() {
        let theme = Theme::light();
        let rect = Rect::new(Point::new(0.0, 0.0), Size::new(200.0, 31.0));
        let view = 31.0_f32;
        let max = view * view / 30.0005 - view;
        for scale in [1.0_f32, 1.25, 1.5, 2.0] {
            let rect = snap_rect(rect, scale);
            let view = rect.size.height;
            for offset in [0.0, max / 4.0, max / 2.0, max * 0.75, max] {
                let info = scroll_info(SplitAxis::Column, rect, offset, max, view, &theme, scale);
                let Some(thumb) = info.thumb else {
                    assert_eq!(info.travel, 0.0, "không con trượt thì không hành trình");
                    continue;
                };
                let travel_px = (info.track.size.height - thumb.size.height) * scale;
                assert!(
                    travel_px >= 1.0 - 1e-4,
                    "scale {scale}, độ lệch {offset}: con trượt đã vẽ không phủ kín dải ({travel_px} px)"
                );
                assert!(
                    (travel_px - travel_px.round()).abs() < 1e-4,
                    "số nguyên pixel"
                );
                assert!(
                    (info.travel * scale - travel_px).abs() < 1e-4,
                    "hành trình của lần kéo là hành trình đã vẽ"
                );
                let first = scroll_info(SplitAxis::Column, rect, 0.0, max, view, &theme, scale)
                    .thumb
                    .unwrap();
                assert_eq!(
                    thumb.size.height, first.size.height,
                    "chiều dài không đổi theo độ lệch"
                );
            }
        }
        // Con trượt tỉ lệ 30,4 px trong dải 31 px (scale 1): trước làm tròn chỉ còn 0,6 px hành trình (quy tắc cũ: không có
        // con trượt), sau làm tròn là 30 px nên đúng 1 px. Quyết định theo số liệu **sau** làm tròn: có con trượt.
        let max = 31.0_f32 * 31.0 / 30.4 - 31.0;
        let info = scroll_info(SplitAxis::Column, rect, max / 2.0, max, 31.0, &theme, 1.0);
        assert_eq!(info.thumb.map(|t| t.size.height), Some(30.0));
        assert_eq!(info.travel, 1.0);
        // Dải đúng bằng con trượt sàn (`min_target`): không có con trượt, ở mọi scale.
        for scale in [1.0_f32, 1.25, 1.5, 2.0] {
            let rect = Rect::new(Point::new(0.0, 0.0), Size::new(200.0, 24.0));
            let info = scroll_info(SplitAxis::Column, rect, 0.0, 500.0, 24.0, &theme, scale);
            assert_eq!(info.thumb, None);
            assert_eq!(info.travel, 0.0);
        }
    }
}
