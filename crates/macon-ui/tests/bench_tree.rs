//! R0-BENCH (phần 1): baseline của đường ống `view → reconcile → layout` trên cây 100 / 1.000 / 10.000
//! widget, TRƯỚC khi tối ưu (kế hoạch render tăng dần, Phase 0).
//!
//! Hai nhóm test:
//! - test thường: kiểm CHỈ SỐ XÁC ĐỊNH (kích thước cây, số state của runtime, số nút layout, báo cáo reconcile,
//!   số rect đổi, ước lượng bộ nhớ). Đây là kích thước đầu vào/đầu ra, KHÔNG phải bộ đếm công việc đã làm.
//!   Không phụ thuộc máy nên dùng làm cổng CI về sau;
//! - `baseline_tree_bench` (`#[ignore]`): đo thời gian từng pha (p50/p95/p99 sau khởi động) và in ra. Thời gian
//!   CHỈ được in, không bao giờ assert.
//!
//! Chạy bench: `cargo test --release -p macon-ui --test bench_tree -- --ignored --nocapture`.
//!
//! # Đường ống được mô phỏng
//!
//! **Đây là đường dựng thủ công mô phỏng đường CŨ (baseline R0), KHÔNG phải chi phí của `UiApp::rebuild` hiện tại.**
//! [`rebuild`] lặp lại các bước của `UiApp::rebuild` **trước U-R1**: `view`, nhân bản `UiRuntime`, `reconcile` trên bản
//! sao, `layout`, rồi thay trạng thái cũ (giải phóng cây, runtime và layout của khung trước). Từ U-R1, `UiApp::rebuild`
//! không còn nhân bản runtime ("kiểm trước rồi áp", xem `changes/U-R1.md`), nên pha `clone` ở đây không còn trên đường
//! thật. Chi phí của đường hiện tại đo bằng `tests/bench_rebuild.rs` (bench của U-R1: `UiApp` thật với `FakeHost`). Bench
//! này giữ nguyên để so với số baseline đã ghi. Mỗi pha được bấm giờ riêng. Trong `UiApp` mọi sự kiện nền tảng được
//! chuyển cho app và mọi thông điệp widget đều đánh dấu `dirty`, nên MỌI kịch bản dưới đây (kể cả "không đổi gì") chạy
//! lại toàn bộ đường ống; bench ghi lại chi phí đó của đường cũ.
//!
//! # Giới hạn đã biết
//!
//! - Đo chữ dùng `FixedAdvanceMeasure` (không font, không shaping): phần chữ thật nằm ở R0-PROFILE của engine.
//! - Số lần cấp phát KHÔNG đo được: bộ cấp phát toàn cục tự viết cần `unsafe`, mà workspace đặt
//!   `unsafe_code = "forbid"` (và không được đổi ở WP này). Thay vào đó in tổng số đoạn đường dẫn id
//!   (`id_segments`, mỗi đoạn là một phần tử `Vec` được sao chép khi clone `WidgetId`) và ước lượng bộ nhớ.
//! - Chưa đo `paint`: `paint()` đã vào `main` (U4) nhưng baseline này chưa có pha paint. Xem [`PAINT_SLOT`].

use std::time::{Duration, Instant};

use macon_ui::components::{Element, ElementKind};
use macon_ui::engine::geometry::{Rect, Size};
use macon_ui::id::{Segment, WidgetId};
use macon_ui::layouts::{
    FixedAdvanceMeasure, Insets, LayoutInput, LayoutNode, LayoutTree, Length, layout,
};
use macon_ui::runtime::{ReconcileReport, Ui, UiRuntime, WidgetState};
use macon_ui::themes::Theme;

type El = Element<()>;

/// CHỖ THÊM PAINT (U4 đã vào `main`, bench chưa đo): thêm một trường `paint` vào [`Times`], một mục `"paint"` vào
/// [`PHASES`] và bấm giờ `macon_ui::paint::paint(&tree, &layout, &runtime, &PaintInput::new(&theme, scale))` ngay
/// sau pha `layout` trong [`rebuild`] (trong `UiApp` paint chạy ở MỌI khung, kể cả khi không `dirty`, nên cần
/// thêm một kịch bản "chỉ paint, không rebuild"). Hằng này chỉ để bản in nêu rõ paint chưa được đo.
const PAINT_SLOT: &str = "paint: CHƯA đo (paint() đã vào main nhưng bench chưa có pha paint)";

/// Số widget của các cây đo.
const SIZES: [usize; 3] = [100, 1_000, 10_000];

/// Số tầng của cây "sâu".
const DEEP_LEVELS: usize = 20;

/// Tên các pha theo thứ tự của [`Times::as_array`].
const PHASES: [&str; 5] = ["view", "clone", "reconcile", "layout", "replace"];

// ---------------------------------------------------------------------------------------------
// Mô hình ứng dụng và ba hình dạng cây
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    /// Một `Stack` có `n - 1` con lá.
    Flat,
    /// 20 `Column` lồng nhau, mỗi tầng có một ít lá.
    Deep,
    /// Khung ứng dụng: thanh tab, sidebar, danh sách cuộn, vùng chính.
    App,
}

const SHAPES: [Shape; 3] = [Shape::Flat, Shape::Deep, Shape::App];

impl Shape {
    fn name(self) -> &'static str {
        match self {
            Self::Flat => "phang",
            Self::Deep => "sau",
            Self::App => "khung_ung_dung",
        }
    }
}

/// Mô hình kiểu Elm của bench: `view` là hàm thuần của nó (đúng hợp đồng của `Ui`).
#[derive(Debug, Clone)]
struct Model {
    shape: Shape,
    /// Số widget của cây gốc (chưa tính `extra`).
    n: usize,
    /// "Màu" của một nút. `Element` chưa mang thuộc tính màu (màu nằm ở theme/style, áp lúc paint) nên giá trị
    /// này KHÔNG đi vào cây: đổi nó là đổi trạng thái app mà cây mô tả giữ nguyên.
    accent: u8,
    /// Nhãn thứ `n / 4` mang chữ dài hơn nhiều (đổi kích thước).
    edited: bool,
    /// Số widget thêm vào cuối một vùng chứa.
    extra: usize,
}

impl Model {
    fn base(shape: Shape, n: usize) -> Self {
        Self {
            shape,
            n,
            accent: 0,
            edited: false,
            extra: 0,
        }
    }

    /// Chỉ số (theo thứ tự sinh) của nhãn bị đổi chữ: nằm giữa cây ở cả ba hình dạng.
    fn edit_label(&self) -> usize {
        self.n / 4
    }
}

/// Bộ sinh lá theo thứ tự cố định; đếm nhãn và nút để đặt tên và chọn nhãn bị sửa.
struct Gen<'a> {
    model: &'a Model,
    labels: usize,
    buttons: usize,
    leaves: usize,
}

impl Gen<'_> {
    fn label(&mut self) -> El {
        let i = self.labels;
        self.labels += 1;
        if self.model.edited && i == self.model.edit_label() {
            El::label(format!(
                "mục {i} đã đổi thành một đoạn chữ dài hơn rất nhiều để làm đổi kích thước nhãn"
            ))
        } else {
            El::label(format!("mục {i}"))
        }
    }

    fn button(&mut self) -> El {
        let i = self.buttons;
        self.buttons += 1;
        El::button(format!("Nút {i}"), ())
    }

    /// Lá xen kẽ nhãn (chỉ số chẵn) và nút.
    fn leaf(&mut self) -> El {
        let i = self.leaves;
        self.leaves += 1;
        if i.is_multiple_of(2) {
            self.label()
        } else {
            self.button()
        }
    }
}

/// Widget thêm bởi kịch bản "thêm 1 widget".
fn fresh() -> El {
    El::label("mới")
}

/// Cách chia `n` widget của cây khung ứng dụng: 7 vùng chứa cố định (gốc, thanh tab, thân, sidebar, cột chính,
/// danh sách cuộn, vùng chính) cộng tab, mục sidebar, hàng danh sách (mỗi hàng 4 widget) và nhãn vùng chính.
struct AppCounts {
    tabs: usize,
    side: usize,
    rows: usize,
    area: usize,
}

fn app_counts(n: usize) -> AppCounts {
    let rest = n - 7;
    let tabs = (rest / 20).max(2);
    let side = rest / 5;
    let area0 = rest / 10;
    let rows = (rest - tabs - side - area0) / 4;
    let area = rest - tabs - side - rows * 4;
    AppCounts {
        tabs,
        side,
        rows,
        area,
    }
}

impl Model {
    fn flat(&self, g: &mut Gen<'_>) -> El {
        let mut kids: Vec<El> = (0..self.n - 1).map(|_| g.leaf()).collect();
        kids.extend((0..self.extra).map(|_| fresh()));
        El::stack(kids)
    }

    fn level(&self, k: usize, leaves: usize, g: &mut Gen<'_>) -> El {
        let here = leaves / DEEP_LEVELS + usize::from(k < leaves % DEEP_LEVELS);
        let mut kids: Vec<El> = (0..here).map(|_| g.leaf()).collect();
        if k + 1 < DEEP_LEVELS {
            kids.push(self.level(k + 1, leaves, g));
        } else {
            kids.extend((0..self.extra).map(|_| fresh()));
        }
        El::column(kids)
    }

    fn app(&self, g: &mut Gen<'_>) -> El {
        let c = app_counts(self.n);
        let tabs: Vec<El> = (0..c.tabs).map(|_| g.button()).collect();
        let side: Vec<El> = (0..c.side).map(|_| g.button()).collect();
        let rows: Vec<El> = (0..c.rows)
            .map(|_| {
                El::row(vec![g.label(), g.label(), g.button()])
                    .gap(8.0)
                    .padding(Insets::symmetric(8.0, 4.0))
            })
            .collect();
        let mut area: Vec<El> = (0..c.area).map(|_| g.label()).collect();
        area.extend((0..self.extra).map(|_| fresh()));
        El::column(vec![
            El::row(tabs).gap(4.0),
            El::row(vec![
                El::column(side)
                    .width(Length::Fixed(200.0))
                    .height(Length::Fill(1.0))
                    .gap(2.0),
                El::column(vec![
                    El::scroll_view(rows).height(Length::Fill(1.0)).gap(2.0),
                    El::panel(area).height(Length::Fixed(160.0)).gap(4.0),
                ])
                .width(Length::Fill(1.0))
                .height(Length::Fill(1.0)),
            ])
            .height(Length::Fill(1.0)),
        ])
    }
}

impl Ui for Model {
    type Msg = ();

    fn update(&mut self, _msg: ()) {}

    fn view(&self) -> El {
        // Đọc `accent` như một app thật đọc trạng thái của nó, nhưng cây không có chỗ cho màu.
        let _ = std::hint::black_box(self.accent);
        let mut g = Gen {
            model: self,
            labels: 0,
            buttons: 0,
            leaves: 0,
        };
        match self.shape {
            Shape::Flat => self.flat(&mut g),
            Shape::Deep => self.level(0, self.n - DEEP_LEVELS, &mut g),
            Shape::App => self.app(&mut g),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Đường ống mô phỏng `UiApp::rebuild` của bản trước U-R1 (có nhân bản runtime)
// ---------------------------------------------------------------------------------------------

/// Cửa sổ: kích thước (dp) và hệ số tỉ lệ.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Window {
    size: Size,
    scale: f32,
}

/// Trạng thái `UiApp` giữ giữa các khung.
struct State {
    tree: El,
    runtime: UiRuntime,
    layout: LayoutTree,
}

/// Thời gian từng pha của một lần dựng lại.
#[derive(Debug, Clone, Copy, Default)]
struct Times {
    view: Duration,
    clone: Duration,
    reconcile: Duration,
    layout: Duration,
    /// Thay trạng thái cũ: giải phóng cây, runtime và layout của khung trước.
    replace: Duration,
}

impl Times {
    fn as_array(&self) -> [Duration; 5] {
        [
            self.view,
            self.clone,
            self.reconcile,
            self.layout,
            self.replace,
        ]
    }

    fn total(&self) -> Duration {
        self.as_array().iter().sum()
    }
}

struct Outcome {
    times: Times,
    report: ReconcileReport,
}

/// Một lần `view → clone runtime → reconcile → layout → thay trạng thái`, đúng thứ tự của `UiApp::rebuild` **trước U-R1**
/// (đường hiện tại không clone runtime; đo nó bằng `tests/bench_rebuild.rs`).
fn rebuild(model: &Model, window: Window, theme: &Theme, state: &mut Option<State>) -> Outcome {
    let mut times = Times::default();

    let t = Instant::now();
    let tree = model.view();
    times.view = t.elapsed();

    let t = Instant::now();
    let mut runtime = state
        .as_ref()
        .map_or_else(UiRuntime::default, |s| s.runtime.clone());
    times.clone = t.elapsed();

    let t = Instant::now();
    let report = runtime.reconcile(&tree).expect("reconcile");
    times.reconcile = t.elapsed();

    let input = LayoutInput::new(window.size, window.scale, theme);
    let t = Instant::now();
    let laid =
        layout(&tree, &input, &mut FixedAdvanceMeasure::default(), &runtime).expect("layout");
    times.layout = t.elapsed();

    // PAINT_SLOT: pha paint được thêm ở đây, trước khi thay trạng thái.

    let t = Instant::now();
    let old = state.replace(State {
        tree,
        runtime,
        layout: laid,
    });
    drop(old);
    times.replace = t.elapsed();

    Outcome { times, report }
}

// ---------------------------------------------------------------------------------------------
// Chỉ số xác định
// ---------------------------------------------------------------------------------------------

fn count_nodes(root: &El) -> usize {
    let mut n = 0;
    let mut stack = vec![root];
    while let Some(e) = stack.pop() {
        n += 1;
        stack.extend(e.children());
    }
    n
}

/// Cận dưới ước lượng bộ nhớ của cây mô tả: mỗi phần tử một `size_of::<Element>()` (nằm trong `Vec` con của cha;
/// gốc tính riêng) cộng byte của chuỗi chữ và khóa. Không tính phần dư dung lượng của `Vec`/`String`.
fn est_tree_bytes(root: &El) -> usize {
    let mut bytes = size_of::<El>();
    let mut stack = vec![root];
    while let Some(e) = stack.pop() {
        bytes += std::mem::size_of_val(e.children());
        bytes += match e.kind() {
            ElementKind::Label { text } => text.len(),
            ElementKind::Button { label, .. } => label.len(),
            _ => 0,
        };
        bytes += e.key().map_or(0, |k| k.as_str().len());
        stack.extend(e.children());
    }
    bytes
}

/// Số byte bảng băm: số bucket là luỹ thừa 2 không nhỏ hơn `entries * 8 / 7` (hệ số tải 7/8 của hashbrown),
/// mỗi bucket giữ một ô cộng một byte điều khiển. Là ước lượng, không phải số đo.
fn est_table_bytes(entries: usize, slot: usize) -> usize {
    if entries == 0 {
        return 0;
    }
    (entries * 8 / 7 + 1).next_power_of_two() * (slot + 1)
}

/// Tổng số đoạn đường dẫn của mọi id trong layout (`Σ depth`). Mỗi lần clone `WidgetId` sao chép từng đó
/// `Segment`, nên đây là đơn vị công việc của `resolve_ids`/`reconcile`/`layout` trên id (O(N · độ sâu)).
fn id_segments(layout: &LayoutTree) -> usize {
    layout.nodes().iter().map(|n| n.id.depth()).sum()
}

/// Ước lượng bộ nhớ của `UiRuntime`: bảng `states` (khóa là một `WidgetId`) và `order` (một `WidgetId` nữa
/// cho mỗi nút); phần đuôi `Segment` của mỗi id nằm trên heap. `tag` là `&'static str` (16 byte).
fn est_runtime_bytes(layout: &LayoutTree) -> usize {
    let n = layout.len();
    let segs = id_segments(layout) * size_of::<Segment>();
    let slot = size_of::<WidgetId>() + 16 + size_of::<WidgetState>();
    est_table_bytes(n, slot) + n * size_of::<WidgetId>() + 2 * segs
}

/// Ước lượng bộ nhớ của `LayoutTree`: `Vec<LayoutNode>` (mỗi nút mang một `WidgetId`) cộng bảng `index`
/// (khóa là một `WidgetId` nữa, giá trị `usize`).
fn est_layout_bytes(layout: &LayoutTree) -> usize {
    let n = layout.len();
    let segs = id_segments(layout) * size_of::<Segment>();
    est_table_bytes(n, size_of::<WidgetId>() + size_of::<usize>())
        + n * size_of::<LayoutNode>()
        + 2 * segs
}

fn changed_rects(before: &LayoutTree, after: &LayoutTree) -> usize {
    after
        .nodes()
        .iter()
        .filter(|n| before.get(&n.id).is_none_or(|old| old.rect != n.rect))
        .count()
}

/// Rect của nút gốc (nút đầu theo thứ tự duyệt trước), `None` nếu layout rỗng.
fn root_rect(layout: &LayoutTree) -> Option<Rect> {
    layout.nodes().first().map(|n| n.rect)
}

/// Mọi chỉ số xác định của MỘT lần dựng lại (không phụ thuộc máy). `PartialEq` để test "chạy hai lần cho
/// cùng kết quả".
#[derive(Debug, Clone, PartialEq)]
struct Metrics {
    nodes_before: usize,
    nodes_after: usize,
    /// Số mục state của `UiRuntime` trước và sau khi reconcile (`UiRuntime::len`). Đây là KÍCH THƯỚC quan sát
    /// được của kết quả, không phải bộ đếm công việc: runtime không có bộ đếm số nút đã duyệt.
    runtime_len_before: usize,
    runtime_len_after: usize,
    added: usize,
    removed: usize,
    reset: usize,
    /// Số nút của `LayoutTree` kết quả (kích thước đầu ra, không phải số nút layout đã tính lại).
    layout_len: usize,
    /// Số nút của layout mới có rect khác layout cũ (hoặc mới xuất hiện): mức tối thiểu mà layout tăng dần
    /// phải tính lại về mặt kết quả.
    changed_rects: usize,
    /// Rect của nút GỐC (nút đầu theo thứ tự duyệt trước) trước và sau lần dựng lại; trước là `None` ở khung
    /// đầu (chưa có layout). Khác với `changed_rects` (tổng hợp mọi nút), đây là so sánh trực tiếp rect gốc.
    root_rect_before: Option<Rect>,
    root_rect_after: Option<Rect>,
    /// Cây mô tả mới bằng cây cũ (`PartialEq`).
    tree_equal: bool,
    id_segments: usize,
    est_tree_bytes: usize,
    est_runtime_bytes: usize,
    est_layout_bytes: usize,
}

struct Scenario {
    name: &'static str,
    /// Dựng từ trạng thái rỗng (khung đầu tiên) thay vì từ trạng thái nền.
    cold: bool,
    base: Model,
    next: Model,
    window_base: Window,
    window_next: Window,
}

fn window() -> Window {
    Window {
        size: Size::new(1280.0, 800.0),
        scale: 1.0,
    }
}

fn scenarios(shape: Shape, n: usize) -> Vec<Scenario> {
    let base = Model::base(shape, n);
    let w = window();
    let same = |name, next: Model| Scenario {
        name,
        cold: false,
        base: base.clone(),
        next,
        window_base: w,
        window_next: w,
    };
    let mut recolor = base.clone();
    recolor.accent = 1;
    let mut edit = base.clone();
    edit.edited = true;
    let mut add = base.clone();
    add.extra = 1;
    let mut resize = same("resize", base.clone());
    resize.window_next = Window {
        size: Size::new(1024.0, 700.0),
        scale: 1.0,
    };
    let mut first = same("lan_dau", base.clone());
    first.cold = true;
    vec![
        first,
        same("khong_doi", base.clone()),
        same("doi_mau", recolor),
        same("doi_chu", edit),
        same("them_1", add),
        resize,
    ]
}

/// Chỉ số xác định của vòng đầu và của vòng cuối trong một lượt quan sát (xem [`observe`]).
struct Observed {
    first: Metrics,
    last: Metrics,
}

/// Đưa `state` về điểm xuất phát của kịch bản: trạng thái rỗng (`lan_dau`) hoặc trạng thái nền đã dựng xong
/// (mọi kịch bản còn lại). Bước này không bấm giờ.
fn prepare(sc: &Scenario, theme: &Theme, state: &mut Option<State>) {
    if sc.cold {
        *state = None;
    } else {
        rebuild(&sc.base, sc.window_base, theme, state);
    }
}

/// Lượt QUAN SÁT: lấy chỉ số xác định, KHÔNG cho ra thời gian. Chạy `1 + later` vòng trên cùng một `State`; mọi
/// vòng đều clone cây và layout trước `rebuild` để so sánh trước/sau (việc clone đó làm bẩn bộ nhớ đệm và bộ
/// cấp phát nên không bao giờ được trộn vào mẫu thời gian). `later = 0` chỉ có một vòng (`first == last`);
/// `later > 0` cho vòng cuối chạy sau khi `State` đã được dùng lại.
fn observe(sc: &Scenario, later: usize) -> Observed {
    let theme = Theme::dark();
    let mut state: Option<State> = None;
    let mut first = None;
    let mut last = None;
    for i in 0..=later {
        prepare(sc, &theme, &mut state);
        let before = state
            .as_ref()
            .map(|s| (s.tree.clone(), s.layout.clone(), s.runtime.len()));
        let out = rebuild(&sc.next, sc.window_next, &theme, &mut state);
        let after = state.as_ref().expect("state sau dựng");
        let (tree_before, layout_before, runtime_len_before) = match before {
            Some((t, l, r)) => (Some(t), Some(l), r),
            None => (None, None, 0),
        };
        let empty = LayoutTree::default();
        let m = Metrics {
            nodes_before: tree_before.as_ref().map_or(0, count_nodes),
            nodes_after: count_nodes(&after.tree),
            runtime_len_before,
            runtime_len_after: after.runtime.len(),
            added: out.report.added.len(),
            removed: out.report.removed.len(),
            reset: out.report.reset.len(),
            layout_len: after.layout.len(),
            changed_rects: changed_rects(layout_before.as_ref().unwrap_or(&empty), &after.layout),
            root_rect_before: layout_before.as_ref().and_then(root_rect),
            root_rect_after: root_rect(&after.layout),
            tree_equal: tree_before.as_ref().is_some_and(|t| *t == after.tree),
            id_segments: id_segments(&after.layout),
            est_tree_bytes: est_tree_bytes(&after.tree),
            est_runtime_bytes: est_runtime_bytes(&after.layout),
            est_layout_bytes: est_layout_bytes(&after.layout),
        };
        if i == 0 {
            first = Some(m.clone());
        }
        last = Some(m);
    }
    Observed {
        first: first.expect("ít nhất một vòng"),
        last: last.expect("ít nhất một vòng"),
    }
}

/// Lượt ĐO THỜI GIAN: chạy `warmup + iters` vòng, mỗi vòng đưa trạng thái về điểm xuất phát (không bấm giờ)
/// rồi dựng lại theo kịch bản (bấm giờ từng pha). MỌI vòng được chuẩn bị giống nhau, không vòng nào clone hay
/// lấy chỉ số; chỉ các vòng sau khởi động được trả về.
fn time(sc: &Scenario, warmup: usize, iters: usize) -> Vec<Times> {
    let theme = Theme::dark();
    let mut state: Option<State> = None;
    let mut samples = Vec::with_capacity(iters);
    for i in 0..warmup + iters {
        prepare(sc, &theme, &mut state);
        let out = rebuild(&sc.next, sc.window_next, &theme, &mut state);
        if i >= warmup {
            samples.push(out.times);
        }
    }
    samples
}

// ---------------------------------------------------------------------------------------------
// Test thường: cổng xác định
// ---------------------------------------------------------------------------------------------

fn metrics_of(shape: Shape, n: usize, name: &str) -> Metrics {
    let sc = scenarios(shape, n)
        .into_iter()
        .find(|s| s.name == name)
        .expect("kịch bản");
    observe(&sc, 0).first
}

/// Cây dựng đúng `n` widget và đúng độ sâu mong đợi.
fn check_shape(shape: Shape) {
    for n in SIZES {
        let tree = Model::base(shape, n).view();
        assert_eq!(count_nodes(&tree), n, "{} n={n}", shape.name());
        let m = metrics_of(shape, n, "lan_dau");
        assert_eq!(m.nodes_after, n);
        let max_depth = {
            let theme = Theme::dark();
            let input = LayoutInput::new(window().size, 1.0, &theme);
            let lay = layout(
                &tree,
                &input,
                &mut FixedAdvanceMeasure::default(),
                &UiRuntime::new(),
            )
            .expect("layout");
            lay.nodes().iter().map(|x| x.depth).max().expect("có nút")
        };
        let expected = match shape {
            Shape::Flat => 1,
            Shape::Deep => DEEP_LEVELS as u16,
            Shape::App => 5,
        };
        assert_eq!(max_depth, expected, "{} n={n}: độ sâu", shape.name());
    }
}

/// Quan hệ kích thước mà mọi lần dựng lại phải thoả, đo bằng thứ quan sát được: báo cáo reconcile
/// (`added/removed`), số state của runtime và số nút của layout. Đây KHÔNG phải bộ đếm công việc: runtime không
/// có bộ đếm số nút đã duyệt nên bench không khẳng định "đã duyệt bao nhiêu nút".
fn check_sizes(m: &Metrics, what: &str) {
    assert_eq!(
        m.runtime_len_after, m.nodes_after,
        "{what}: runtime giữ đúng một state mỗi nút"
    );
    assert_eq!(
        m.runtime_len_after,
        m.runtime_len_before + m.added - m.removed,
        "{what}: state mới = cũ + thêm - xoá"
    );
    assert_eq!(
        m.layout_len, m.nodes_after,
        "{what}: layout có một nút mỗi nút cây"
    );
}

/// Mọi kịch bản: số widget vào/ra của reconcile đúng, kích thước kết quả khớp cây, và số rect đổi nằm trong cận
/// mong đợi.
fn check_scenarios(shape: Shape) {
    for n in SIZES {
        let what = |s: &str| format!("{} n={n} {s}", shape.name());

        let first = metrics_of(shape, n, "lan_dau");
        assert_eq!(
            (first.nodes_before, first.nodes_after, first.added),
            (0, n, n),
            "{}",
            what("lan_dau")
        );
        assert_eq!((first.removed, first.reset), (0, 0));
        assert_eq!(first.runtime_len_before, 0);
        check_sizes(&first, &what("lan_dau"));
        assert_eq!(first.changed_rects, n, "khung đầu: mọi nút là mới");

        for name in ["khong_doi", "doi_mau"] {
            let m = metrics_of(shape, n, name);
            assert_eq!((m.added, m.removed, m.reset), (0, 0, 0), "{}", what(name));
            assert_eq!((m.nodes_before, m.nodes_after), (n, n), "{}", what(name));
            assert_eq!(m.runtime_len_before, n, "{}", what(name));
            check_sizes(&m, &what(name));
            assert!(m.tree_equal, "{}: cây phải bằng cây cũ", what(name));
            assert_eq!(m.changed_rects, 0, "{}", what(name));
        }

        let edit = metrics_of(shape, n, "doi_chu");
        assert_eq!((edit.added, edit.removed, edit.reset), (0, 0, 0));
        check_sizes(&edit, &what("doi_chu"));
        assert!(!edit.tree_equal, "{}: chữ phải đổi", what("doi_chu"));
        assert!(
            (1..=n).contains(&edit.changed_rects),
            "{}: {} rect đổi",
            what("doi_chu"),
            edit.changed_rects
        );

        let add = metrics_of(shape, n, "them_1");
        assert_eq!((add.added, add.removed, add.reset), (1, 0, 0));
        assert_eq!((add.nodes_before, add.nodes_after), (n, n + 1));
        assert_eq!((add.runtime_len_before, add.runtime_len_after), (n, n + 1));
        check_sizes(&add, &what("them_1"));
        assert!(add.changed_rects >= 1, "nút mới có rect");

        let resize = metrics_of(shape, n, "resize");
        assert_eq!((resize.added, resize.removed, resize.reset), (0, 0, 0));
        check_sizes(&resize, &what("resize"));
        assert!(resize.tree_equal);
        let (before, after) = (resize.root_rect_before, resize.root_rect_after);
        assert!(before.is_some() && after.is_some(), "{}", what("resize"));
        assert_ne!(before, after, "{}: rect gốc phải đổi", what("resize"));
        assert!(resize.changed_rects >= 1, "{}", what("resize"));
    }
}

#[test]
fn flat_tree_shape_and_scenario_metrics() {
    check_shape(Shape::Flat);
    check_scenarios(Shape::Flat);
}

#[test]
fn deep_tree_shape_and_scenario_metrics() {
    check_shape(Shape::Deep);
    check_scenarios(Shape::Deep);
}

#[test]
fn app_tree_shape_and_scenario_metrics() {
    check_shape(Shape::App);
    check_scenarios(Shape::App);
}

/// Chỉ số của vòng đầu bằng chỉ số của vòng cuối trên CÙNG `State` đã được dùng lại (`observe(.., 2)` chạy 3
/// vòng), và bằng chỉ số của một lần chạy độc lập (`observe(.., 0)`).
#[test]
fn deterministic_metrics_repeat_exactly() {
    for shape in SHAPES {
        for sc in scenarios(shape, 1_000) {
            let single = observe(&sc, 0);
            let reused = observe(&sc, 2);
            let what = format!("{} {}", shape.name(), sc.name);
            assert_eq!(single.first, single.last, "{what}: một vòng");
            assert_eq!(single.first, reused.first, "{what}: vòng đầu");
            assert_eq!(reused.first, reused.last, "{what}: vòng sau khởi động");
        }
    }
}

#[test]
fn memory_estimates_grow_with_the_tree() {
    for shape in SHAPES {
        let mut last: Option<Metrics> = None;
        for n in SIZES {
            let m = metrics_of(shape, n, "khong_doi");
            let what = shape.name();
            assert!(m.est_tree_bytes >= n * size_of::<El>(), "{what} n={n}: cây");
            assert!(m.est_runtime_bytes > n * size_of::<WidgetId>());
            assert!(m.est_layout_bytes > n * size_of::<LayoutNode>());
            if let Some(prev) = &last {
                assert!(
                    m.est_tree_bytes > prev.est_tree_bytes,
                    "{what} n={n}: ước lượng cây phải tăng"
                );
                assert!(
                    m.est_runtime_bytes > prev.est_runtime_bytes,
                    "{what} n={n}: ước lượng runtime phải tăng"
                );
                assert!(
                    m.est_layout_bytes > prev.est_layout_bytes,
                    "{what} n={n}: ước lượng layout phải tăng"
                );
            }
            last = Some(m);
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Bench: thời gian (chỉ in)
// ---------------------------------------------------------------------------------------------

/// (khởi động, số lần đo) theo cỡ cây: cây lớn đo ít lần hơn để bench chạy vài chục giây. Với 40 mẫu, p99 chính
/// là mẫu lớn nhất.
fn rounds(n: usize) -> (usize, usize) {
    if n <= 100 {
        (50, 400)
    } else if n <= 1_000 {
        (20, 150)
    } else {
        (5, 40)
    }
}

fn percentile(sorted: &[Duration], p: f64) -> Duration {
    let rank = (p * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

fn micros(d: Duration) -> f64 {
    d.as_secs_f64() * 1.0e6
}

fn print_row(shape: Shape, n: usize, scenario: &str, phase: &str, mut v: Vec<Duration>) {
    v.sort_unstable();
    println!(
        "RESULT\t{}\t{n}\t{scenario}\t{phase}\t{:.1}\t{:.1}\t{:.1}\t{}",
        shape.name(),
        micros(percentile(&v, 0.50)),
        micros(percentile(&v, 0.95)),
        micros(percentile(&v, 0.99)),
        v.len()
    );
}

#[test]
#[ignore = "bench: chạy với --release --ignored --nocapture"]
fn baseline_tree_bench() {
    println!(
        "ENV\tos={} arch={} cpu_threads={} release={}",
        std::env::consts::OS,
        std::env::consts::ARCH,
        std::thread::available_parallelism().map_or(0, std::num::NonZero::get),
        !cfg!(debug_assertions)
    );
    println!("ENV\t{PAINT_SLOT}");
    println!(
        "ENV\tsize_of Element={} LayoutNode={} WidgetId={} Segment={} WidgetState={}",
        size_of::<El>(),
        size_of::<LayoutNode>(),
        size_of::<WidgetId>(),
        size_of::<Segment>(),
        size_of::<WidgetState>()
    );
    println!("COLUMNS\tRESULT hinh_dang n kich_ban pha p50_us p95_us p99_us so_mau");
    for shape in SHAPES {
        for n in SIZES {
            let (warmup, iters) = rounds(n);
            for sc in scenarios(shape, n) {
                let m = observe(&sc, 0).first;
                let samples = time(&sc, warmup, iters);
                for (i, phase) in PHASES.iter().enumerate() {
                    let v = samples.iter().map(|t| t.as_array()[i]).collect();
                    print_row(shape, n, sc.name, phase, v);
                }
                print_row(
                    shape,
                    n,
                    sc.name,
                    "tong",
                    samples.iter().map(Times::total).collect(),
                );
                println!(
                    "METRICS\t{}\t{n}\t{}\tnodes_before={} nodes_after={} runtime_len_before={} runtime_len_after={} added={} removed={} reset={} layout_len={} changed_rects={} tree_equal={} id_segments={} est_tree_B={} est_runtime_B={} est_layout_B={}",
                    shape.name(),
                    sc.name,
                    m.nodes_before,
                    m.nodes_after,
                    m.runtime_len_before,
                    m.runtime_len_after,
                    m.added,
                    m.removed,
                    m.reset,
                    m.layout_len,
                    m.changed_rects,
                    m.tree_equal,
                    m.id_segments,
                    m.est_tree_bytes,
                    m.est_runtime_bytes,
                    m.est_layout_bytes
                );
            }
        }
    }
}
