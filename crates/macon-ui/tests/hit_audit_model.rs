//! Review overlay-r8: vùng mà `audit_targets` đo **là** vùng mà hit-test dùng, với MỌI nút của cây ngẫu nhiên (PRNG tự
//! viết, hạt cố định). Lần thứ hai cùng một họ lỗi (r6: audit dùng `visible_rect`, không cắt theo cửa sổ; r8: audit dùng
//! vùng của layout, thiếu phép cắt hậu duệ của modal không có vùng với tới được), nên test so **toàn bộ** cây chứ không
//! một trường hợp.
//!
//! Mô hình tham chiếu: với mỗi khung, `audit_targets(app, mọi id, ∞)` trả vùng của mọi nút (∞ nên nút nào cũng "vi
//! phạm" và được báo kèm `region`). Từ các vùng đó, mô hình dự đoán đích con trỏ tại điểm `p` đúng theo quy tắc hit-test
//! đã công bố (mục "Hit-test" ở `dispatch`): trong phạm vi modal trên cùng, nút **sau cùng** theo thứ tự duyệt trước có
//! vùng chứa `p` là nút trên cùng; leo lên tới nút bấm (nút, modal) gần nhất; con trực tiếp của modal chặn việc leo.
//! Dự đoán được so với đích thật (`Harness::hover` rồi `UiRuntime::hovered`). Hệ quả kiểm được: điểm trong vùng audit
//! của một nút trúng nút đó (hoặc nút đứng sau che lên), điểm ngoài vùng không bao giờ trúng nó. Vùng audit lệch vùng
//! hit-test ở bất kỳ nút nào (kể cả `Stack`/`Column` che lên nút khác) là lệch dự đoán ở một điểm lấy mẫu nào đó.
//!
//! Cây gồm `Stack`, `Column`, `Row`, `Panel`, `ScrollView` (cắt con), modal (có khi rộng hoặc cao 0, nội dung `Fixed`
//! tràn ra ngoài), kích thước 0, kích thước tràn cửa sổ và padding đẩy widget ra ngoài cửa sổ. Điểm nằm trên dải thanh
//! cuộn (thanh cuộn thắng widget bên dưới) bị bỏ qua. Thuần CPU: `Harness` (`FakeHost`), không font, không GPU.

use macon_ui::app::UiCx;
use macon_ui::components::Element;
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::id::WidgetId;
use macon_ui::layouts::{Insets, LayoutNode, Length};
use macon_ui::runtime::Ui;
use macon_ui::testing::{Harness, audit_targets};
use macon_ui::widgets::modal::{Modal, Placement};

const VIEWPORT: Size = Size {
    width: 300.0,
    height: 200.0,
};
const TREES: u64 = 1_000;
const RANDOM_POINTS: usize = 40;
const SEED: u64 = 0x6869_7461_7564_6974; // "hitaudit"

// ---------------------------------------------------------------------------------------------
// PRNG
// ---------------------------------------------------------------------------------------------

/// splitmix64 (không thêm dependency).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % n as u64).expect("n nhỏ")
    }

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }

    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())]
    }
}

// ---------------------------------------------------------------------------------------------
// Cây ngẫu nhiên
// ---------------------------------------------------------------------------------------------

type El = Element<()>;

/// Cỡ một trục: không đặt (`Hug`), 0, nhỏ hơn 24, vừa, lớn, tràn cửa sổ, hay `Fill`.
fn length(rng: &mut Rng) -> Option<Length> {
    let fixed = [0.0, 8.0, 20.0, 30.0, 60.0, 150.0, 420.0];
    match rng.below(10) {
        0..=2 => None,
        3 => Some(Length::Fill(1.0)),
        _ => Some(Length::Fixed(rng.pick(&fixed))),
    }
}

fn sized(rng: &mut Rng, mut element: El) -> El {
    if let Some(w) = length(rng) {
        element = element.width(w);
    }
    if let Some(h) = length(rng) {
        element = element.height(h);
    }
    element
}

/// Padding thường 0; đôi khi lớn để đẩy con ra ngoài cửa sổ.
fn padded(rng: &mut Rng, element: El) -> El {
    if !rng.chance(30) {
        return element;
    }
    let side = |rng: &mut Rng| rng.pick(&[0.0, 6.0, 40.0, 180.0, 350.0]);
    let insets = Insets::new(side(rng), side(rng), side(rng), side(rng));
    element.padding(insets)
}

fn button(rng: &mut Rng) -> El {
    sized(rng, Element::button("b", ()))
}

fn children(rng: &mut Rng, depth: usize) -> Vec<El> {
    let n = 1 + rng.below(3);
    (0..n).map(|_| node(rng, depth)).collect()
}

fn node(rng: &mut Rng, depth: usize) -> El {
    if depth == 0 || rng.chance(30) {
        return button(rng);
    }
    let element = match rng.below(5) {
        0 => Element::column(children(rng, depth - 1)),
        1 => Element::row(children(rng, depth - 1)),
        2 => Element::panel(children(rng, depth - 1)),
        3 => Element::scroll_view(children(rng, depth - 1)),
        _ => stack(rng, depth - 1),
    };
    let element = sized(rng, element);
    padded(rng, element)
}

/// `Stack` có thể kết thúc bằng một modal (con cuối, như tài liệu của `widgets::modal` yêu cầu).
fn stack(rng: &mut Rng, depth: usize) -> El {
    let mut layers = children(rng, depth);
    if rng.chance(45) {
        layers.push(modal(rng, depth));
    }
    Element::stack(layers)
}

fn modal(rng: &mut Rng, depth: usize) -> El {
    let content = Element::column(children(rng, depth));
    let content = sized(rng, content);
    let content = padded(rng, content);
    let mut m = Modal::new(content);
    if rng.chance(30) {
        m = m.placement(Placement::TopCenter {
            offset: rng.pick(&[0.0, 30.0, 500.0]),
        });
    }
    let element = Element::modal(m);
    // Modal không có vùng với tới được: rộng hoặc cao 0 (nội dung vẫn tràn ra ngoài), hay đẩy ra ngoài cửa sổ.
    match rng.below(10) {
        0..=1 => element.width(Length::Fixed(0.0)),
        2..=3 => element.height(Length::Fixed(0.0)),
        4 => element.padding(Insets::new(0.0, 0.0, 0.0, 900.0)),
        _ => element,
    }
}

fn tree(rng: &mut Rng) -> El {
    let mut layers: Vec<El> = (0..1 + rng.below(2)).map(|_| node(rng, 3)).collect();
    if rng.chance(60) {
        layers.push(modal(rng, 2));
    }
    Element::stack(layers)
}

struct Fixed(El);

impl Ui for Fixed {
    type Msg = ();
    fn update(&mut self, _: ()) {}
    fn view(&self) -> El {
        self.0.clone()
    }
}

// ---------------------------------------------------------------------------------------------
// Mô hình
// ---------------------------------------------------------------------------------------------

fn inside(r: Rect, p: Point) -> bool {
    p.x >= r.origin.x
        && p.x < r.origin.x + r.size.width
        && p.y >= r.origin.y
        && p.y < r.origin.y + r.size.height
}

fn has_area(r: Rect) -> bool {
    r.size.width > 0.0 && r.size.height > 0.0
}

/// Phạm vi hit-test: cây con của modal đứng sau cùng theo thứ tự duyệt trước; không có modal thì cả cây.
fn scope(nodes: &[LayoutNode]) -> std::ops::Range<usize> {
    let Some(root) = nodes.iter().rposition(|n| n.tag == "modal") else {
        return 0..nodes.len();
    };
    let depth = nodes[root].depth;
    let end = (root + 1..nodes.len())
        .find(|&i| nodes[i].depth <= depth)
        .unwrap_or(nodes.len());
    root..end
}

/// Đích con trỏ mà mô hình dự đoán tại `p`, từ vùng audit `region` của mọi nút.
fn predicted(
    nodes: &[LayoutNode],
    region: &[Rect],
    scope: &std::ops::Range<usize>,
    p: Point,
) -> Option<usize> {
    let top = scope.clone().rev().find(|&i| inside(region[i], p))?;
    let mut current = Some(top);
    while let Some(i) = current {
        if matches!(nodes[i].tag, "button" | "modal") {
            return Some(i);
        }
        let parent = nodes[i].parent;
        if parent.is_some_and(|up| nodes[up].tag == "modal") {
            // Con trực tiếp của modal (nội dung) chặn việc leo lên scrim.
            return None;
        }
        current = parent.filter(|&up| up >= scope.start);
    }
    None
}

/// Điểm nằm trên dải thanh cuộn (có con trượt) của một `ScrollView` nào đó: thanh cuộn thắng widget bên dưới, ngoài
/// phạm vi của mô hình.
fn on_a_scrollbar(nodes: &[LayoutNode], p: Point) -> bool {
    nodes.iter().any(|n| {
        n.scroll
            .as_ref()
            .is_some_and(|s| s.thumb.is_some() && inside(s.track, p))
    })
}

#[derive(Debug, Default)]
struct Stats {
    points: usize,
    on_button: usize,
    on_modal: usize,
    on_nothing: usize,
    /// Điểm nằm trong hộp layout của một nút mà vùng audit thì không (cắt bởi clip, cửa sổ hay modal rỗng).
    cut_away: usize,
    /// Nút là hậu duệ của modal trên cùng có vùng rỗng mà hộp layout lại có phần trong cửa sổ (trường hợp r8).
    void_overflow: usize,
    /// Nút có vùng audit rỗng.
    empty_buttons: usize,
}

/// Điểm lấy mẫu: ngẫu nhiên (cả ngoài cửa sổ), giữa hộp layout và giữa vùng audit của mỗi nút, và sát hai bên mỗi mép
/// vùng audit. Mọi toạ độ lệch lưới nguyên 0,25 dp (layout snap vào pixel nguyên ở tỉ lệ 1), nên không điểm nào nằm
/// đúng trên mép.
fn sample_points(rng: &mut Rng, nodes: &[LayoutNode], region: &[Rect]) -> Vec<Point> {
    let mut points = Vec::new();
    for _ in 0..RANDOM_POINTS {
        let x = rng.below(VIEWPORT.width as usize + 40) as f32 - 20.0 + 0.25;
        let y = rng.below(VIEWPORT.height as usize + 40) as f32 - 20.0 + 0.25;
        points.push(Point::new(x, y));
    }
    let centre = |r: Rect| {
        Point::new(
            (r.origin.x + r.size.width / 2.0).floor() + 0.25,
            (r.origin.y + r.size.height / 2.0).floor() + 0.25,
        )
    };
    for (node, &r) in nodes.iter().zip(region) {
        if node.tag != "button" {
            continue;
        }
        if has_area(node.rect) {
            points.push(centre(node.rect));
        }
        if has_area(r) {
            points.push(centre(r));
            let (x1, y1) = (r.origin.x, r.origin.y);
            let (x2, y2) = (x1 + r.size.width, y1 + r.size.height);
            let (cx, cy) = (centre(r).x, centre(r).y);
            points.extend([
                Point::new(x1 + 0.25, cy),
                Point::new(x1 - 0.75, cy),
                Point::new(x2 - 0.75, cy),
                Point::new(x2 + 0.25, cy),
                Point::new(cx, y1 + 0.25),
                Point::new(cx, y1 - 0.75),
                Point::new(cx, y2 - 0.75),
                Point::new(cx, y2 + 0.25),
            ]);
        }
    }
    points
}

fn check_tree(case: u64, rng: &mut Rng, stats: &mut Stats) {
    let element = tree(rng);
    let mut h = Harness::new(Fixed(element), VIEWPORT);
    let nodes: Vec<LayoutNode> = h.layout().nodes().to_vec();
    let ids: Vec<WidgetId> = nodes.iter().map(|n| n.id.clone()).collect();
    // `min = ∞`: mọi nút đều bị báo, kèm vùng đo của nó, theo đúng thứ tự đầu vào.
    let issues = audit_targets(h.ui_app(), &ids, f32::INFINITY);
    assert_eq!(issues.len(), ids.len(), "cây {case}: mọi nút đều bị báo");
    for (issue, id) in issues.iter().zip(&ids) {
        assert_eq!(&issue.id, id, "cây {case}: thứ tự đầu vào");
        assert_eq!(issue.size, issue.region.size, "cây {case}: {id}");
    }
    let region: Vec<Rect> = issues.iter().map(|issue| issue.region).collect();
    let scope = scope(&nodes);
    let window = Rect::new(Point::new(0.0, 0.0), VIEWPORT);

    for (i, node) in nodes.iter().enumerate() {
        if node.tag != "button" {
            continue;
        }
        if !has_area(region[i]) {
            stats.empty_buttons += 1;
        }
        let in_void_top_modal = scope.start < i
            && i < scope.end
            && nodes[scope.start].tag == "modal"
            && !has_area(region[scope.start]);
        let shows = has_area(node.rect)
            && node.rect.origin.x < window.size.width
            && node.rect.origin.y < window.size.height
            && node.rect.origin.x + node.rect.size.width > 0.0
            && node.rect.origin.y + node.rect.size.height > 0.0;
        if in_void_top_modal && shows {
            stats.void_overflow += 1;
        }
    }

    for p in sample_points(rng, &nodes, &region) {
        if on_a_scrollbar(&nodes, p) {
            continue;
        }
        stats.points += 1;
        if nodes
            .iter()
            .zip(&region)
            .any(|(n, &r)| n.tag == "button" && inside(n.rect, p) && !inside(r, p))
        {
            stats.cut_away += 1;
        }
        let expected = predicted(&nodes, &region, &scope, p);
        h.hover(p);
        let actual = h.ui_app().runtime().hovered().cloned();
        let actual_index = actual.as_ref().map(|id| {
            ids.iter()
                .position(|i| i == id)
                .expect("đích có trong layout")
        });
        if let Some(i) = actual_index {
            // Điểm ngoài vùng audit của một nút không bao giờ trúng nút đó.
            assert!(
                inside(region[i], p),
                "cây {case}: {p:?} trúng {} ngoài vùng audit {:?} (hộp layout {:?})",
                ids[i],
                region[i],
                nodes[i].rect
            );
        }
        assert_eq!(
            actual_index.map(|i| &ids[i]),
            expected.map(|i| &ids[i]),
            "cây {case}: đích tại {p:?}: thật {:?}, mô hình {:?} (vùng audit {:?}, hộp layout {:?})",
            actual_index.map(|i| region[i]),
            expected.map(|i| region[i]),
            expected.or(actual_index).map(|i| region[i]),
            expected.or(actual_index).map(|i| nodes[i].rect),
        );
        match expected.map(|i| nodes[i].tag) {
            Some("button") => stats.on_button += 1,
            Some(_) => stats.on_modal += 1,
            None => stats.on_nothing += 1,
        }
    }
}

#[test]
fn the_audited_region_of_every_node_is_the_region_the_hit_test_uses() {
    let mut rng = Rng(SEED);
    let mut stats = Stats::default();
    for case in 0..TREES {
        check_tree(case, &mut rng, &mut stats);
    }
    // Phủ: mô hình phải thật sự gặp mọi loại trường hợp, không qua vì cây toàn rỗng.
    assert!(stats.points > 5_000, "{stats:?}");
    assert!(stats.on_button > 1_000, "{stats:?}");
    assert!(stats.on_modal > 200, "{stats:?}");
    assert!(stats.on_nothing > 200, "{stats:?}");
    assert!(stats.cut_away > 200, "{stats:?}");
    assert!(stats.void_overflow > 20, "{stats:?}");
    assert!(stats.empty_buttons > 100, "{stats:?}");
}

/// Cây cố định và widget mà thông điệp kế tiếp xin cuộn tới.
struct Reveal {
    tree: El,
    target: Option<WidgetId>,
}

impl Ui for Reveal {
    type Msg = ();
    fn update(&mut self, _: ()) {}
    fn view(&self) -> El {
        self.tree.clone()
    }
    fn on_message(&mut self, _: (), cx: &mut UiCx<'_>) {
        if let Some(target) = &self.target {
            cx.scroll_into_view(target);
        }
    }
}

/// ui#86: vòng Tab gồm **đúng** các nút trong phạm vi mà người dùng thấy được, hoặc thấy được sau khi cuộn tới. Đáp án lấy
/// từ hành vi thật (`UiCx::scroll_into_view` rồi đo vùng bấm), không từ phép tính của chỉ mục.
#[test]
fn the_tab_order_is_exactly_the_buttons_that_scrolling_can_show() {
    let mut rng = Rng(SEED ^ 86);
    let (mut below_the_fold, mut unreachable) = (0, 0);
    for case in 0..TREES {
        let element = tree(&mut rng);
        let fresh = |target: Option<WidgetId>| {
            let app = Reveal {
                tree: element.clone(),
                target,
            };
            Harness::new(app, VIEWPORT)
        };
        let shown = |h: &Harness<Reveal>, id: &WidgetId| {
            has_area(audit_targets(h.ui_app(), std::slice::from_ref(id), f32::INFINITY)[0].region)
        };
        let mut h = fresh(None);
        let nodes: Vec<LayoutNode> = h.layout().nodes().to_vec();
        let mut expected = Vec::new();
        for node in &nodes[scope(&nodes)] {
            if node.tag != "button" {
                continue;
            }
            let before = shown(&h, &node.id);
            let mut scrolled = fresh(Some(node.id.clone()));
            scrolled.post([()]);
            if shown(&scrolled, &node.id) {
                below_the_fold += usize::from(!before);
                expected.push(node.id.clone());
            } else {
                unreachable += 1;
            }
        }
        // Từ không focus gì, đi đủ một vòng; mỗi bước nút đang focus phải thấy được. Modal có thể đã đặt focus lúc mở, nên
        // so theo thứ tự cây chứ không theo điểm bắt đầu.
        let mut visited = Vec::new();
        for _ in 0..expected.len() {
            h.press("Tab");
            let at = h.focused().unwrap_or_else(|| {
                panic!("cây {case}: mất focus sau {visited:?}, đợi {expected:?}")
            });
            assert!(shown(&h, &at), "cây {case}: {at} đang focus mà không thấy");
            visited.push(at);
        }
        if expected.is_empty() {
            h.press("Tab");
            assert_eq!(h.focused(), None, "cây {case}");
        }
        let place = |id: &WidgetId| nodes.iter().position(|n| &n.id == id);
        visited.sort_by_key(place);
        assert_eq!(visited, expected, "cây {case}");
    }
    assert!(
        below_the_fold > 50 && unreachable > 50,
        "đủ cả hai loại: {below_the_fold}, {unreachable}"
    );
}
