//! Primitive vẽ dùng chung: bộ gom lệnh [`Painter`], ngữ cảnh của một nút [`NodeCtx`], lỗi [`PaintError`] và các hàm
//! tiện ích (điều kiện thấy được, hộp vòng focus, bo góc, alpha). Mọi hàm vẽ của `widgets` nhận `Painter`; thứ tự vẽ, clip
//! phẳng và lượt duyệt cây ở [`paint`](crate::paint).
//!
//! Đường dẫn công khai của lỗi là `macon_ui::paint::PaintError` (`paint` re-export).

use std::fmt;

use crate::components::{BorderRole, StyleProps, SurfaceRole};
use crate::engine::display_list::{
    ClipGroup, ClipShape, DisplayList, ImagePrimitive, MAX_CLIP_DEPTH, MAX_ROUNDED_CLIP_DEPTH,
    PathPrimitive, Primitive, RectPrimitive, TextPrimitive,
};
use crate::engine::geometry::{Color, Point, Rect, Size};
use crate::engine::graphics::effect::BoxShadow;
use crate::id::WidgetId;
use crate::layout_types::Insets;
use crate::layouts::{LayoutNode, snap_to_pixel};
use crate::themes::{ColorRole, Theme};

/// Experimental: Error of [`paint`](crate::paint::paint).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum PaintError {
    /// A clip group could not be built (broken geometry or nesting beyond `MAX_CLIP_DEPTH`).
    Clip(String),
    /// A `Canvas` in the tree has no life yet in `runtime`: the caller has not called
    /// [`UiRuntime::reconcile`](crate::runtime::UiRuntime::reconcile) on this tree (or reconciled another tree).
    /// Without a life there is nowhere to keep the cache, and the painter would run on every `paint`, against the
    /// `Canvas` contract (see [`crate::widgets::canvas`]), so `paint` refuses instead of painting.
    NotReconciled(WidgetId),
}

impl fmt::Display for PaintError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Clip(why) => write!(f, "invalid clip group: {why}"),
            Self::NotReconciled(id) => {
                write!(
                    f,
                    "canvas {id} is not in the runtime yet: reconcile the tree before painting"
                )
            }
        }
    }
}

impl std::error::Error for PaintError {}

/// Phần của một nút mà một lệnh vẽ thuộc về (vết vẽ của test, `paint_traced`, chỉ có khi `cfg(test)`): thứ tự phát
/// của các phần là hợp đồng mà oracle của bit invalidation mô hình lại (`invalidation_model`): thân của nút theo thứ tự
/// duyệt trước, thanh cuộn sau mọi hậu duệ của nó, vòng focus, rồi chú thích sau cùng.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PaintPart {
    /// Lệnh của chính nút, phát khi nút được thăm (nền gốc thuộc thân của nút 0).
    Body,
    /// Thanh cuộn của `ScrollView`, hoặc hình xem trước của `dock`, phát sau mọi hậu duệ.
    Scrollbar,
    /// Vòng focus của nút đang focus, phát sau mọi nút.
    Ring,
    /// Chú thích của nút, phát sau cùng.
    Tooltip,
}

/// Một lệnh của vết vẽ: (chỉ số nút layout theo thứ tự duyệt trước, phần của nút, clip của lệnh, lệnh).
#[cfg(test)]
pub(crate) type TracedCommand = (usize, PaintPart, Option<Rect>, Primitive);

/// Vết vẽ của một painter dựng bằng [`Painter::traced`]. Người gọi giữ một bản nên đọc được cả khi duyệt lỗi giữa chừng
/// (painter đã mất theo lỗi).
#[cfg(test)]
pub(crate) type Trace = std::rc::Rc<std::cell::RefCell<Vec<TracedCommand>>>;

#[cfg(test)]
thread_local! {
    /// Test: số lệnh đã ghi vào vết vẽ trên luồng này (chỉ painter của `paint::paint_traced` ghi).
    pub(crate) static TRACED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Test: bộ đếm việc của đường vẽ (`changes/U-ALLOC.md` 3.1 (1)) trên luồng này, tăng ngay tại chỗ làm việc và không
/// cấp phát: mọi trạng thái đếm ([`counts::PaintCounts`], [`counts::HeapMark`]) là `Copy`, nên không giữ được `Vec` hay
/// `String` (thêm một trường như thế thì không biên dịch được). Test đọc bằng [`counts::take`] (đọc rồi đặt lại) ngay trước và sau một lần vẽ.
#[cfg(test)]
pub(crate) mod counts {
    use std::cell::Cell;

    use super::{DisplayList, Primitive};

    /// Số đếm của các lần vẽ kể từ lần `take` trước.
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    pub(crate) struct PaintCounts {
        /// Lần một lệnh được chuyển vào một bộ chứa bên trong `Painter`.
        pub(crate) moved: usize,
        /// Lần `finish` trả danh sách có [`HeapMark`] khác dấu của các lệnh đã nhận: một chuỗi chữ hay nội dung nhóm bị
        /// chép, mất hoặc thừa. KHÔNG phải số lần `Primitive::clone` (xem giới hạn ở [`HeapMark`]).
        pub(crate) heap_changed: usize,
        /// Bộ chứa lệnh do `Painter` tạo.
        pub(crate) buffers: usize,
        /// Độ dài lớn nhất của ngăn xếp duyệt của `paint_into`.
        pub(crate) stack_max: usize,
        /// Lần dung lượng của ngăn xếp duyệt đổi sau một lần đẩy.
        pub(crate) stack_growths: usize,
    }

    thread_local! {
        static PAINT_COUNTS: Cell<PaintCounts> = const {
            Cell::new(PaintCounts { moved: 0, heap_changed: 0, buffers: 0, stack_max: 0, stack_growths: 0 })
        };
    }

    pub(crate) fn bump(f: impl FnOnce(&mut PaintCounts)) {
        PAINT_COUNTS.with(|cell| {
            let mut counts = cell.get();
            f(&mut counts);
            cell.set(counts);
        });
    }

    /// Số đếm kể từ lần gọi trước, rồi đặt lại về 0.
    pub(crate) fn take() -> PaintCounts {
        PAINT_COUNTS.with(Cell::take)
    }

    /// Ghi độ dài và dung lượng của ngăn xếp duyệt ngay sau một lần đẩy (`cap`: dung lượng thấy lần trước).
    pub(crate) fn stack<T>(stack: &Vec<T>, cap: &mut usize) {
        bump(|c| {
            c.stack_max = c.stack_max.max(stack.len());
            c.stack_growths += usize::from(stack.capacity() != *cap);
        });
        *cap = stack.capacity();
    }

    /// Dấu của tập địa chỉ heap mà các lệnh sở hữu riêng: chuỗi chữ khác rỗng, nội dung nhóm clip và viewport (đệ quy).
    /// Chuyển một lệnh giữ nguyên địa chỉ, chép thì cấp phát địa chỉ khác. Dấu là số địa chỉ cùng tổng của chúng đã trộn
    /// bit, không phụ thuộc thứ tự.
    ///
    /// Không thấy: bản chép của lệnh không sở hữu vùng nhớ nào kể trên (`Rect`, chữ rỗng, phần nằm sau `Arc`), và bản
    /// chép tạm bị bỏ trong khi bản gốc vẫn được chuyển. Trường hợp sau chỉ tệp dò cấp phát thấy (3.1 (2)).
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    pub(crate) struct HeapMark {
        blocks: usize,
        sum: u64,
    }

    impl HeapMark {
        /// Cộng mọi địa chỉ mà `primitive` sở hữu.
        pub(crate) fn add(&mut self, primitive: &Primitive) {
            match primitive {
                Primitive::Text(t) if t.text.capacity() > 0 => {
                    self.block(t.text.as_ptr().addr());
                }
                Primitive::Clip(group) => {
                    self.content(group.content());
                    self.list(group.content());
                }
                Primitive::Viewport(viewport) => {
                    self.content(&viewport.content);
                    self.list(&viewport.content);
                }
                _ => {}
            }
        }

        /// Cộng địa chỉ (trong `Box`) của nội dung một nhóm, không cộng các lệnh bên trong.
        pub(crate) fn content(&mut self, content: &DisplayList) {
            self.block(std::ptr::from_ref(content).addr());
        }

        fn list(&mut self, list: &DisplayList) {
            for primitive in list.iter() {
                self.add(primitive);
            }
        }

        fn block(&mut self, addr: usize) {
            // Trộn bit (SplitMix64) để hai tập địa chỉ khác nhau khó có cùng tổng.
            let mut z = (addr as u64).wrapping_add(0x9E37_79B9_7F4A_7C15);
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            self.blocks += 1;
            self.sum = self.sum.wrapping_add(z ^ (z >> 31));
        }
    }

    /// Cộng 1 vào `heap_changed` nếu `out` không mang đúng dấu `received`.
    pub(crate) fn check_heap(received: HeapMark, out: &DisplayList) {
        let mut returned = HeapMark::default();
        returned.list(out);
        bump(|c| c.heap_changed += usize::from(returned != received));
    }
}

/// Widget này có thể phát primitive: rect có diện tích và không bị clip hết (cũng là điều kiện để `UiApp` đo chữ của một
/// hàng danh sách trước khi vẽ, `list::measure_rows`).
pub(crate) fn visible(node: &LayoutNode) -> bool {
    has_area(node.rect) && node.clip.is_none_or(|clip| overlaps(node.rect, clip))
}

/// Độ dày vòng focus (`controls.focus_ring_width`): 0 là không vẽ vòng; âm hay không hữu hạn thì 2 dp.
pub(crate) fn focus_ring_width(theme: &Theme) -> f32 {
    match theme.controls.focus_ring_width {
        w if w.is_finite() && w >= 0.0 => w,
        _ => 2.0,
    }
}

/// Hộp mà vòng focus của widget có `rect` chiếm khi vẽ: `rect` nới ra mỗi phía đúng độ dày vòng, hai cạnh snap vào pixel
/// vật lý. Định nghĩa duy nhất, dùng cho cả vẽ ([`paint`](crate::paint::paint)) và cuộn widget đang focus vào tầm nhìn
/// (`widgets::scroll::reveal`), để cuộn đưa **cả vòng** vào trong clip chứ không chỉ `rect` (Codex u7-r4 #3).
pub(crate) fn focus_ring_box(rect: Rect, theme: &Theme, scale: f32) -> Rect {
    let width = focus_ring_width(theme);
    let x1 = snap_to_pixel(rect.origin.x - width, scale);
    let y1 = snap_to_pixel(rect.origin.y - width, scale);
    let x2 = snap_to_pixel(rect.origin.x + rect.size.width + width, scale);
    let y2 = snap_to_pixel(rect.origin.y + rect.size.height + width, scale);
    Rect::new(
        Point::new(x1, y1),
        Size::new((x2 - x1).max(0.0), (y2 - y1).max(0.0)),
    )
}

/// Hình chữ nhật có diện tích dương và hữu hạn.
pub(crate) fn has_area(rect: Rect) -> bool {
    let finite = [
        rect.origin.x,
        rect.origin.y,
        rect.size.width,
        rect.size.height,
    ]
    .iter()
    .all(|v| v.is_finite());
    finite && rect.size.width > 0.0 && rect.size.height > 0.0
}

/// Hai hình chữ nhật có phần chung có diện tích dương.
pub(crate) fn overlaps(a: Rect, b: Rect) -> bool {
    a.origin.x < b.origin.x + b.size.width
        && b.origin.x < a.origin.x + a.size.width
        && a.origin.y < b.origin.y + b.size.height
        && b.origin.y < a.origin.y + a.size.height
}

/// Khoảng đệm không âm, hữu hạn (giá trị xấu thành 0).
pub(crate) fn non_negative(v: f32) -> f32 {
    if v.is_finite() { v.max(0.0) } else { 0.0 }
}

/// Bán kính bo góc: `style.radius` nếu hợp lệ, ngược lại `default`.
pub(crate) fn corner_radius(style: &StyleProps, default: f32) -> f32 {
    style
        .radius
        .filter(|r| r.is_finite() && *r >= 0.0)
        .unwrap_or(default)
}

/// Nhân alpha của `color` với `factor` (kẹp vào [0, 1]).
pub(crate) fn scale_alpha(color: Color, factor: f32) -> Color {
    Color::new(
        color.r,
        color.g,
        color.b,
        (color.a * factor).clamp(0.0, 1.0),
    )
}

/// Độ sâu lồng clip của `list`: (mọi nhóm, riêng nhóm bo góc). Cùng cách đếm với `ClipGroup::new` của engine, vốn không công
/// khai: đi xuyên segment, không vào viewport (clip bên trong nó tính riêng). Danh sách phẳng thì không duyệt.
fn clip_depths(list: &DisplayList) -> (usize, usize) {
    if list.depth() == 0 {
        return (0, 0);
    }
    list.iter().fold((0, 0), |(all, rounded), primitive| {
        let inner = match primitive {
            Primitive::Clip(group) => group_depths(group),
            Primitive::Segment(segment) => clip_depths(segment.content()),
            _ => (0, 0),
        };
        (all.max(inner.0), rounded.max(inner.1))
    })
}

/// Như [`clip_depths`], tính cả chính nhóm.
fn group_depths(group: &ClipGroup) -> (usize, usize) {
    let (all, rounded) = clip_depths(group.content());
    let round = matches!(group.shape(), ClipShape::RoundedRect { .. });
    (all + 1, rounded + usize::from(round))
}

/// Ngữ cảnh vẽ của một nút layout.
pub(crate) struct NodeCtx<'a> {
    pub(crate) node: &'a LayoutNode,
    pub(crate) style: &'a StyleProps,
    pub(crate) padding: Insets,
    pub(crate) hovered: bool,
    pub(crate) pressed: bool,
    /// Nền gần nhất có vẽ ở các tổ tiên (quyết định màu chữ mặc định).
    pub(crate) backdrop: SurfaceRole,
    /// Vùng clip của tổ tiên, không tính vùng của chính nút: bóng nằm ngoài rect của vùng cuộn.
    pub(crate) outer_clip: Option<Rect>,
}

/// Môi trường của khung mà hàm vẽ canvas đọc (`widgets::canvas::paint`): đúng năm trường cùng tên của
/// [`PaintInput`](crate::paint::PaintInput), để `widgets` không phụ thuộc `paint`. `paint` dựng nó một lần mỗi lượt vẽ.
#[derive(Clone, Copy)]
pub(crate) struct PaintEnv<'a> {
    pub(crate) theme: &'a Theme,
    pub(crate) scale_factor: f32,
    pub(crate) focused: Option<&'a WidgetId>,
    pub(crate) window_focused: bool,
    pub(crate) text_generation: u64,
}

/// Một vùng cắt bo góc và vùng bo góc bao nó (chỉ số trong `Painter::rounds`).
#[derive(Debug, Clone, Copy)]
struct Round {
    rect: Rect,
    radius: f32,
    outer: Option<usize>,
}

/// Nhóm lệnh đang mở của [`Painter`]: vùng clip chữ nhật (có diện tích), vùng cắt bo góc trong cùng, và nội dung.
struct Run {
    clip: Option<Rect>,
    round: Option<usize>,
    content: DisplayList,
}

/// Bộ gom lệnh vẽ, ghi thẳng vào danh sách đích: lệnh liên tiếp cùng vùng clip thành một nhóm (xem phần "Clip phẳng" ở
/// đầu module `paint`).
pub(crate) struct Painter<'a> {
    pub(crate) theme: &'a Theme,
    pub(crate) scale: f32,
    clip: Option<Rect>,
    /// Vùng cắt bo góc trong cùng của các lệnh sau (`Element::clip_children`, ảnh có bán kính).
    round: Option<usize>,
    /// Mọi vùng cắt bo góc của lượt vẽ; rỗng khi cây không dùng.
    rounds: Vec<Round>,
    /// Danh sách đích (cấp trên cùng).
    out: DisplayList,
    /// Nhóm đang mở.
    run: Option<Run>,
    /// Lỗi dựng nhóm clip đầu tiên, trả ở `finish`.
    deferred: Option<PaintError>,
    /// Test: nút đang phát lệnh (chỉ số layout) cùng phần của nó.
    #[cfg(test)]
    owner: (usize, PaintPart),
    /// Test: mọi lệnh đã phát kèm chủ và clip, chỉ khi painter dựng bằng [`Painter::traced`] (`paint::paint_traced`).
    /// `None` ở mọi painter khác (`paint_frames`, kể cả trong test): không ghi, không clone lệnh nào.
    #[cfg(test)]
    trace: Option<Trace>,
    /// Test: dấu heap của các lệnh đã nhận mà không bị bỏ, cùng nội dung các nhóm đã dựng (bộ đếm `heap_changed`).
    #[cfg(test)]
    heap: counts::HeapMark,
}

impl<'a> Painter<'a> {
    pub(crate) fn new(theme: &'a Theme, scale: f32) -> Self {
        #[cfg(test)]
        counts::bump(|c| c.buffers += 1);
        Self {
            theme,
            scale,
            clip: None,
            round: None,
            rounds: Vec::new(),
            out: DisplayList::new(),
            run: None,
            deferred: None,
            #[cfg(test)]
            owner: (0, PaintPart::Body),
            #[cfg(test)]
            trace: None,
            #[cfg(test)]
            heap: counts::HeapMark::default(),
        }
    }

    /// Test: như [`Painter::new`], kèm ghi vết vẽ (`paint::paint_traced`) vào [`Trace`] trả cùng painter.
    #[cfg(test)]
    pub(crate) fn traced(theme: &'a Theme, scale: f32) -> (Self, Trace) {
        let trace = Trace::default();
        let painter = Self {
            trace: Some(Trace::clone(&trace)),
            ..Self::new(theme, scale)
        };
        (painter, trace)
    }

    /// Nút (chỉ số layout) và phần của nó sở hữu các lệnh phát sau đây: chỉ test ghi lại (`paint_traced`); ngoài test
    /// không làm gì.
    #[cfg(test)]
    pub(crate) fn set_owner(&mut self, owner: usize, part: PaintPart) {
        self.owner = (owner, part);
    }

    #[cfg(not(test))]
    pub(crate) fn set_owner(&mut self, _owner: usize, _part: PaintPart) {}

    /// Đặt vùng clip cho các lệnh sau.
    pub(crate) fn set_clip(&mut self, clip: Option<Rect>) {
        self.clip = clip;
    }

    /// Vùng cắt bo góc trong cùng đang áp.
    pub(crate) fn round(&self) -> Option<usize> {
        self.round
    }

    /// Đặt vùng cắt bo góc trong cùng cho các lệnh sau: giá trị của [`Painter::round`] hay [`Painter::add_round`].
    pub(crate) fn set_round(&mut self, round: Option<usize>) {
        self.round = round;
    }

    /// Vùng cắt theo hình của phần tử `ctx` (bán kính `radius`), phía trong viền của nó, nằm trong vùng đang áp. Hình
    /// vuông không viền, hay không còn diện tích, thì trả vùng đang áp: vùng clip chữ nhật đã đủ.
    pub(crate) fn add_round(&mut self, ctx: &NodeCtx<'_>, radius: f32) -> Option<usize> {
        let rect = ctx.node.rect;
        let border = self
            .border_of(self.border_role(ctx.style, BorderRole::None))
            .map_or(0.0, |(width, _)| non_negative(width));
        let inner = Rect::new(
            Point::new(rect.origin.x + border, rect.origin.y + border),
            Size::new(
                rect.size.width - 2.0 * border,
                rect.size.height - 2.0 * border,
            ),
        );
        // Kẹp trước khi trừ viền: bán kính "tròn hẳn" lớn hơn nửa cạnh nhiều lần.
        let half = rect.size.width.min(rect.size.height) / 2.0;
        let radius = (radius.min(half) - border).max(0.0);
        if (radius <= 0.0 && border <= 0.0) || !has_area(inner) {
            return self.round;
        }
        self.rounds.push(Round {
            rect: inner,
            radius,
            outer: self.round,
        });
        Some(self.rounds.len() - 1)
    }

    /// Các vùng cắt bo góc từ `round` ra ngoài, nhiều nhất bằng số nhóm lồng nhau mà engine nhận.
    fn shapes(&self, round: Option<usize>) -> impl Iterator<Item = ClipShape> {
        std::iter::successors(round, |&at| self.rounds.get(at)?.outer)
            .filter_map(|at| self.rounds.get(at))
            .take(MAX_ROUNDED_CLIP_DEPTH)
            .map(|round| ClipShape::rounded_rect(round.rect, round.radius))
    }

    /// Làm tròn vào pixel vật lý.
    pub(crate) fn snap(&self, v: f32) -> f32 {
        snap_to_pixel(v, self.scale)
    }

    /// Thêm hình chữ nhật.
    pub(crate) fn rect(&mut self, rect: RectPrimitive) {
        self.push(Primitive::Rect(rect));
    }

    /// Thêm khung (nền, viền) của phần tử, kèm bóng của bậc nổi nếu có; clip của painter đang là clip của nút.
    pub(crate) fn frame(&mut self, ctx: &NodeCtx<'_>, mut rect: RectPrimitive) {
        let level = self.theme.elevation.level(ctx.style.elevation);
        if level.shadow.is_none() && level.inner_shadow.is_none() {
            self.rect(rect);
            return;
        }
        let faded = |mut shadow: BoxShadow| {
            shadow.color = self.fade(shadow.color, ctx.style.disabled);
            shadow
        };
        if let Some(shadow) = level.shadow.map(faded) {
            rect = rect.with_shadow(shadow);
        }
        if let Some(shadow) = level.inner_shadow.map(faded) {
            rect = rect.with_inner_shadow(shadow);
        }
        self.set_clip(ctx.outer_clip);
        self.rect(rect);
        self.set_clip(ctx.node.clip);
    }

    /// Thêm path.
    pub(crate) fn path(&mut self, path: PathPrimitive) {
        self.push(Primitive::Path(path));
    }

    /// Thêm đoạn chữ.
    pub(crate) fn text(&mut self, text: TextPrimitive) {
        self.push(Primitive::Text(text));
    }

    /// Thêm ảnh.
    pub(crate) fn image(&mut self, image: ImagePrimitive) {
        self.push(Primitive::Image(image));
    }

    /// Thêm một nhóm clip dựng sẵn (canvas): nhóm đã mang vùng clip của riêng nó nên được đặt ở cấp trên
    /// cùng, không bọc thêm clip của nút. Nội dung được chuyển vào, không clone. Trong vùng cắt bo góc thì nhóm được bọc
    /// thêm các vùng đó, từ trong ra, tới khi chạm giới hạn lồng của engine (nội dung của canvas đã dùng một phần): các
    /// vùng ngoài còn lại chỉ cắt theo hình chữ nhật.
    pub(crate) fn clip_group(&mut self, mut group: ClipGroup) {
        let round = self.round.take();
        self.set_clip(None);
        if round.is_some() {
            // `ClipGroup::new` nuốt nội dung khi từ chối, nên tính trước số vùng còn bọc được.
            let (all, rounded) = group_depths(&group);
            let room = MAX_CLIP_DEPTH
                .saturating_sub(all)
                .min(MAX_ROUNDED_CLIP_DEPTH.saturating_sub(rounded));
            let shapes: Vec<ClipShape> = self.shapes(round).take(room).collect();
            for shape in shapes {
                let mut content = DisplayList::new();
                content.push_clip(group);
                group = match ClipGroup::new(shape, content) {
                    Ok(wrapped) => wrapped,
                    Err(e) => {
                        self.deferred
                            .get_or_insert_with(|| PaintError::Clip(e.to_string()));
                        self.round = round;
                        return;
                    }
                };
            }
        }
        self.push(Primitive::Clip(group));
        self.round = round;
    }

    fn push(&mut self, primitive: Primitive) {
        #[cfg(test)]
        if let Some(trace) = &self.trace {
            let command = (self.owner.0, self.owner.1, self.clip, primitive.clone());
            trace.borrow_mut().push(command);
            TRACED.with(|n| n.set(n.get() + 1));
        }
        let (clip, round) = (self.clip, self.round);
        if self
            .run
            .as_ref()
            .is_some_and(|run| run.clip != clip || run.round != round)
        {
            self.close_run();
        }
        let target = match clip {
            None if round.is_none() => &mut self.out,
            Some(clip) if !(clip.size.width > 0.0 && clip.size.height > 0.0) => {
                return; // vùng clip rỗng: mọi thứ trong đó vô hình
            }
            _ => {
                &mut self
                    .run
                    .get_or_insert_with(|| {
                        #[cfg(test)]
                        counts::bump(|c| c.buffers += 1);
                        Run {
                            clip,
                            round,
                            content: DisplayList::new(),
                        }
                    })
                    .content
            }
        };
        #[cfg(test)]
        self.heap.add(&primitive);
        target.push(primitive);
        #[cfg(test)]
        counts::bump(|c| c.moved += 1);
    }

    /// Đóng nhóm đang mở: dựng nhóm clip vào danh sách đích; lỗi đầu tiên được giữ tới `finish`.
    fn close_run(&mut self) {
        let Some(run) = self.run.take() else {
            return;
        };
        // Từ trong ra: vùng chữ nhật, rồi các vùng bo góc.
        let shapes = run.clip.map(ClipShape::Rect);
        let mut group: Result<Option<ClipGroup>, _> = Ok(None);
        let mut content = Some(run.content);
        #[cfg(test)]
        let mut heap = self.heap;
        for shape in shapes.into_iter().chain(self.shapes(run.round)) {
            let inner = content.take().unwrap_or_else(|| {
                let mut list = DisplayList::new();
                if let Ok(Some(group)) = std::mem::replace(&mut group, Ok(None)) {
                    list.push_clip(group);
                }
                list
            });
            group = ClipGroup::new(shape, inner).map(Some);
            #[cfg(test)]
            if let Ok(Some(group)) = &group {
                heap.content(group.content());
            }
            if group.is_err() {
                break;
            }
        }
        match group {
            Ok(Some(group)) => {
                #[cfg(test)]
                {
                    self.heap = heap;
                }
                self.out.push_clip(group);
            }
            Ok(None) => {}
            Err(e) => {
                self.deferred
                    .get_or_insert_with(|| PaintError::Clip(e.to_string()));
            }
        }
    }

    /// Màu của một vai trò nền; `None` với `SurfaceRole::None`.
    pub(crate) fn surface_color(&self, role: SurfaceRole) -> Option<Color> {
        let colors = &self.theme.colors;
        match role {
            SurfaceRole::None => None,
            SurfaceRole::Background => Some(colors.background),
            SurfaceRole::Surface => Some(colors.surface),
            SurfaceRole::SurfaceVariant => Some(colors.surface_variant),
            SurfaceRole::Primary => Some(colors.primary),
            SurfaceRole::Selection => Some(colors.selection),
        }
    }

    /// Vai trò nền của phần tử sau khi tính bậc nổi: nền của bậc thay chỗ trống hay `Surface`, nền khác giữ nguyên.
    pub(crate) fn surface_of(&self, style: &StyleProps) -> SurfaceRole {
        let raised = self.theme.elevation.level(style.elevation).surface;
        match style.surface {
            SurfaceRole::None | SurfaceRole::Surface if raised != SurfaceRole::None => raised,
            own => own,
        }
    }

    /// Vai trò viền của phần tử: của chính nó, không có thì `default` (viền mặc định của loại phần tử), không có nữa thì
    /// của bậc nổi. Bậc không thay viền mặc định: viền `Outline` của nút phụ hay modal cần tương phản ≥ 3:1.
    pub(crate) fn border_role(&self, style: &StyleProps, default: BorderRole) -> BorderRole {
        match (style.border, default) {
            (BorderRole::None, BorderRole::None) => {
                self.theme.elevation.level(style.elevation).border
            }
            (BorderRole::None, default) => default,
            (own, _) => own,
        }
    }

    /// Vai trò nền có màu đặc (alpha 1) trong theme hiện tại.
    fn is_opaque(&self, role: SurfaceRole) -> bool {
        self.surface_color(role).is_some_and(|c| c.a >= 1.0)
    }

    /// Độ dày và màu của một vai trò viền; `None` với `BorderRole::None`.
    pub(crate) fn border_of(&self, role: BorderRole) -> Option<(f32, Color)> {
        let width = self.theme.controls.outline_width;
        match role {
            BorderRole::None => None,
            BorderRole::Decorative => Some((width, self.theme.colors.border)),
            BorderRole::Outline => Some((width, self.theme.colors.outline)),
        }
    }

    /// Màu chữ của nút: màu tường minh, hoặc màu "trên" nền gần nhất; mờ đi khi vô hiệu.
    pub(crate) fn text_color(&self, ctx: &NodeCtx<'_>) -> Color {
        self.text_color_over(ctx.backdrop, ctx.style)
    }

    /// Nền mà chữ của một phần tử thật sự nằm trên: nền riêng `own` nếu đặc, không thì nền `inherited` của tổ tiên.
    /// Nguồn duy nhất của quy tắc này (nhãn và ô nhập đều dùng).
    pub(crate) fn backdrop_over(&self, own: SurfaceRole, inherited: SurfaceRole) -> SurfaceRole {
        if self.is_opaque(own) { own } else { inherited }
    }

    /// Màu chữ trên nền `backdrop`: màu tường minh của `style`, hoặc màu "trên" nền đó ([`Painter::on_color_over`]); mờ
    /// đi khi vô hiệu. Nguồn duy nhất của quy tắc "chữ theo nền" (nhãn, nút và ô nhập).
    pub(crate) fn text_color_over(&self, backdrop: SurfaceRole, style: &StyleProps) -> Color {
        let color = style.color.map_or_else(
            || self.on_color_over(backdrop),
            |role| self.theme.colors.role(role),
        );
        self.fade(color, style.disabled)
    }

    /// Màu "trên" nền `backdrop` (chưa mờ): `on_primary` trên `Primary`, `on_surface` trên các nền bề mặt và vùng
    /// chọn, `on_background` còn lại.
    pub(crate) fn on_color_over(&self, backdrop: SurfaceRole) -> Color {
        let role = match backdrop {
            SurfaceRole::Primary => ColorRole::OnPrimary,
            SurfaceRole::Surface | SurfaceRole::SurfaceVariant | SurfaceRole::Selection => {
                ColorRole::OnSurface
            }
            SurfaceRole::Background | SurfaceRole::None => ColorRole::OnBackground,
        };
        self.theme.colors.role(role)
    }

    /// Mờ `color` theo alpha vô hiệu của theme nếu `disabled`.
    pub(crate) fn fade(&self, color: Color, disabled: bool) -> Color {
        if disabled {
            scale_alpha(color, self.theme.colors.state_layers.disabled)
        } else {
            color
        }
    }

    pub(crate) fn finish(mut self) -> Result<DisplayList, PaintError> {
        self.close_run();
        if let Some(error) = self.deferred {
            return Err(error);
        }
        #[cfg(test)]
        counts::check_heap(self.heap, &self.out);
        Ok(self.out)
    }
}

#[cfg(test)]
mod allocation_group_tests {
    use super::*;
    use crate::engine::display_list::{SegmentKey, SegmentPrimitive};
    use crate::engine::text::TextStyle;

    fn rect(x: f32, width: f32) -> Rect {
        Rect::new(Point::new(x, 0.0), Size::new(width, 10.0))
    }

    fn command() -> RectPrimitive {
        RectPrimitive::new(rect(0.0, 1.0), Color::new(1.0, 0.0, 0.0, 1.0))
    }

    #[test]
    fn clip_runs_preserve_order_and_close_at_finish() {
        let theme = Theme::light();
        let mut painter = Painter::new(&theme, 1.0);
        let a = rect(0.0, 10.0);
        let b = rect(1.0, 10.0);
        for clip in [Some(a), Some(b), Some(a)] {
            painter.set_clip(clip);
            painter.rect(command());
        }
        let actual = painter.finish().expect("nhóm clip hợp lệ");
        let mut expected = DisplayList::new();
        for clip in [a, b, a] {
            let mut content = DisplayList::new();
            content.push(Primitive::Rect(command()));
            expected.push_clip(ClipGroup::new(ClipShape::Rect(clip), content).unwrap());
        }
        assert_eq!(format!("{actual:?}"), format!("{expected:?}"));
    }

    #[test]
    fn equal_signed_zero_clips_share_first_group() {
        let theme = Theme::light();
        let mut painter = Painter::new(&theme, 1.0);
        let first = rect(0.0, 10.0);
        painter.set_clip(Some(first));
        painter.rect(command());
        painter.set_clip(Some(rect(-0.0, 10.0)));
        painter.rect(command());
        let actual = painter.finish().expect("nhóm clip hợp lệ");
        let mut content = DisplayList::new();
        content.push(Primitive::Rect(command()));
        content.push(Primitive::Rect(command()));
        let mut expected = DisplayList::new();
        expected.push_clip(ClipGroup::new(ClipShape::Rect(first), content).unwrap());
        assert_eq!(format!("{actual:?}"), format!("{expected:?}"));
    }

    fn group(clip: Rect, commands: usize) -> Primitive {
        let mut content = DisplayList::new();
        for _ in 0..commands {
            content.push(Primitive::Rect(command()));
        }
        Primitive::Clip(ClipGroup::new(ClipShape::Rect(clip), content).unwrap())
    }

    fn painted(clips: &[Option<Rect>]) -> Result<DisplayList, PaintError> {
        let theme = Theme::light();
        let mut painter = Painter::new(&theme, 1.0);
        for &clip in clips {
            painter.set_clip(clip);
            painter.rect(command());
        }
        painter.finish()
    }

    #[test]
    fn commands_without_clip_stay_at_the_top_level() {
        let a = rect(0.0, 10.0);
        let actual = painted(&[None, None, Some(a), None]).unwrap();
        let expected: Vec<Primitive> = vec![
            Primitive::Rect(command()),
            Primitive::Rect(command()),
            group(a, 1),
            Primitive::Rect(command()),
        ];
        assert_eq!(actual.iter().cloned().collect::<Vec<_>>(), expected);
    }

    /// Clip không diện tích (rộng 0, âm, kích thước NaN) bỏ lệnh của nó; gốc NaN hay vô hạn có diện tích nên dựng nhóm
    /// và lỗi.
    #[test]
    fn clips_without_area_drop_and_non_finite_origins_fail() {
        let a = rect(0.0, 10.0);
        for width in [0.0, -1.0, f32::NAN] {
            let actual = painted(&[Some(a), Some(rect(0.0, width)), Some(a)]).unwrap();
            // Lệnh bị bỏ vẫn đóng nhóm đang mở (clip khác): hai nhóm `a`.
            let expected = [group(a, 1), group(a, 1)];
            assert_eq!(actual.iter().cloned().collect::<Vec<_>>(), expected);
        }
        for x in [f32::NAN, f32::INFINITY] {
            let err = painted(&[Some(a), Some(rect(x, 10.0))]).unwrap_err();
            assert!(matches!(err, PaintError::Clip(_)), "{err:?}");
        }
    }

    #[test]
    fn a_canvas_group_closes_the_open_run() {
        let theme = Theme::light();
        let mut painter = Painter::new(&theme, 1.0);
        let a = rect(0.0, 10.0);
        let canvas = group(rect(2.0, 3.0), 1);
        painter.set_clip(Some(a));
        painter.rect(command());
        let Primitive::Clip(inner) = canvas.clone() else {
            unreachable!()
        };
        painter.clip_group(inner);
        painter.set_clip(Some(a));
        painter.rect(command());
        let actual = painter.finish().unwrap();
        let expected = [group(a, 1), canvas, group(a, 1)];
        assert_eq!(actual.iter().cloned().collect::<Vec<_>>(), expected);
    }

    /// Canvas trong vùng cắt bo góc được chuyển vào các nhóm bọc: chuỗi chữ giữ nguyên địa chỉ, kể cả khi nội dung đã dùng
    /// một phần (hay hết) giới hạn lồng của engine, trực tiếp hoặc trong một segment.
    #[test]
    fn a_canvas_group_in_rounded_clips_is_moved_not_copied() {
        fn text_and_rounds(list: &DisplayList, rounds: usize) -> Option<(usize, usize)> {
            list.iter().find_map(|primitive| match primitive {
                Primitive::Text(t) => Some((t.text.as_ptr().addr(), rounds)),
                Primitive::Clip(group) => {
                    let round = matches!(group.shape(), ClipShape::RoundedRect { .. });
                    text_and_rounds(group.content(), rounds + usize::from(round))
                }
                Primitive::Segment(segment) => text_and_rounds(segment.content(), rounds),
                _ => None,
            })
        }
        let theme = Theme::light();
        let area = rect(0.0, 10.0);
        let cases = (0..=MAX_ROUNDED_CLIP_DEPTH)
            .flat_map(|own| [1, 2].map(|around| (own, around)))
            .flat_map(|(own, around)| [false, true].map(|segment| (own, around, segment)));
        for (own, around, segment) in cases {
            let mut list = DisplayList::new();
            list.push_text(TextPrimitive::new(
                Point::new(0.0, 0.0),
                "chuỗi",
                Color::BLACK,
                TextStyle::new(12.0),
            ));
            for _ in 0..own {
                let shape = ClipShape::rounded_rect(area, 2.0);
                let group = ClipGroup::new(shape, list).unwrap();
                list = DisplayList::new();
                list.push_clip(group);
            }
            if segment {
                let inner = SegmentPrimitive::new(SegmentKey(1), list);
                list = DisplayList::new();
                list.push_segment(inner);
            }
            let (before, _) = text_and_rounds(&list, 0).unwrap();
            let mut painter = Painter::new(&theme, 1.0);
            for outer in [None, Some(0)].into_iter().take(around) {
                painter.rounds.push(Round {
                    rect: area,
                    radius: 3.0,
                    outer,
                });
            }
            painter.set_round(Some(around - 1));
            painter.clip_group(ClipGroup::new(ClipShape::Rect(area), list).unwrap());
            let out = painter.finish().unwrap();
            let (after, rounds) = text_and_rounds(&out, 0).unwrap();
            let want = (own + around).min(MAX_ROUNDED_CLIP_DEPTH);
            assert_eq!(rounds, want, "{own}, {around}, segment {segment}");
            assert_eq!(
                after, before,
                "chuỗi bị chép: {own}, {around}, segment {segment}"
            );
        }
    }

    /// Hết chỗ cho nhóm clip lồng nhau (`MAX_CLIP_DEPTH`): bỏ các vùng bo góc ngoài cùng, không lỗi.
    #[test]
    fn a_deep_canvas_group_in_rounded_clips_stops_at_the_limit() {
        let theme = Theme::light();
        let area = rect(0.0, 10.0);
        for (own, want) in [(MAX_CLIP_DEPTH, 0), (MAX_CLIP_DEPTH - 1, 1)] {
            let mut group = ClipGroup::new(ClipShape::Rect(area), DisplayList::new()).unwrap();
            for _ in 1..own {
                let mut list = DisplayList::new();
                list.push_clip(group);
                group = ClipGroup::new(ClipShape::Rect(area), list).unwrap();
            }
            let mut painter = Painter::new(&theme, 1.0);
            for outer in [None, Some(0)] {
                painter.rounds.push(Round {
                    rect: area,
                    radius: 3.0,
                    outer,
                });
            }
            painter.set_round(Some(1));
            painter.clip_group(group);
            let out = painter.finish().unwrap();
            assert_eq!(out.depth(), own + want);
        }
    }

    #[test]
    fn the_first_failing_group_wins() {
        let a = rect(0.0, 10.0);
        let first = painted(&[Some(rect(f32::NAN, 10.0))]).unwrap_err();
        let second = painted(&[Some(rect(f32::INFINITY, 10.0))]).unwrap_err();
        assert_ne!(first, second, "hai lỗi phân biệt được");
        let both = [
            Some(rect(f32::NAN, 10.0)),
            Some(a),
            Some(rect(f32::INFINITY, 10.0)),
        ];
        assert_eq!(painted(&both).unwrap_err(), first);
    }
}
