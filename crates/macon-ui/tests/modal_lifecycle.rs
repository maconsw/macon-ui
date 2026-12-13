//! Vòng đời `restore` của `Modal` (review overlay-r2): mỗi hàng của bảng "Vòng đời `restore`" ở
//! `changes/U-OVERLAY.md` có một test `row_N_...`, rồi một mô hình thuần dữ liệu của bảng được so với `UiApp` thật
//! trên các chuỗi ngẫu nhiên (PRNG tự viết, hạt cố định). Thuần CPU: `Harness` (`FakeHost`), không font, không GPU.
//!
//! Cảnh thử: nền có ba nút `base/w0..w2`; ba modal `m0` (A), `m1` (B), `m2` (C), mỗi modal ba nút
//! `mK/body/w0..w2`. Mỗi nút có thể bị xoá, vô hiệu hoặc ẩn (rộng và cao 0: vùng rỗng, không focus được).

use macon_ui::components::Element;
use macon_ui::engine::geometry::Size;
use macon_ui::id::WidgetId;
use macon_ui::layouts::{Insets, Length};
use macon_ui::runtime::Ui;
use macon_ui::testing::Harness;
use macon_ui::widgets::modal::Modal;

const VIEWPORT: Size = Size {
    width: 400.0,
    height: 300.0,
};
const MODALS: usize = 3;
const PER_LAYER: usize = 3;
const A: usize = 0;
const B: usize = 1;
const C: usize = 2;

// ---------------------------------------------------------------------------------------------
// Cảnh (dữ liệu thuần, dùng chung cho app và mô hình)
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Layer {
    Base,
    Modal(usize),
}

impl Layer {
    fn slot(self) -> usize {
        match self {
            Layer::Base => 0,
            Layer::Modal(m) => m + 1,
        }
    }
}

/// Một nút của cảnh: tầng và số thứ tự trong tầng.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct W {
    layer: Layer,
    n: usize,
}

fn base(n: usize) -> W {
    W {
        layer: Layer::Base,
        n,
    }
}

fn md(m: usize, n: usize) -> W {
    W {
        layer: Layer::Modal(m),
        n,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct WState {
    removed: bool,
    disabled: bool,
    hidden: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Flag {
    Removed,
    Disabled,
    Hidden,
}

#[derive(Debug, Clone, PartialEq)]
enum Op {
    /// Chèn modal vào vị trí `at` (theo thứ tự cây) của danh sách modal.
    Open {
        modal: usize,
        at: usize,
    },
    Close(usize),
    /// Đổi chỗ hai vị trí của danh sách modal.
    Swap(usize, usize),
    Toggle(W, Flag),
    /// Nhiều thay đổi trong **cùng một khung**.
    Batch(Vec<Op>),
}

#[derive(Debug, Clone, Default)]
struct Scene {
    /// Modal đang mở theo thứ tự cây (cái cuối nằm trên cùng).
    modals: Vec<usize>,
    widgets: [[WState; PER_LAYER]; MODALS + 1],
}

impl Scene {
    fn state(&self, w: W) -> WState {
        self.widgets[w.layer.slot()][w.n]
    }

    fn apply(&mut self, op: &Op) {
        match *op {
            Op::Open { modal, at } => {
                if !self.modals.contains(&modal) {
                    let at = at.min(self.modals.len());
                    self.modals.insert(at, modal);
                }
            }
            Op::Close(modal) => self.modals.retain(|&m| m != modal),
            Op::Swap(i, j) => {
                if i < self.modals.len() && j < self.modals.len() {
                    self.modals.swap(i, j);
                }
            }
            Op::Toggle(w, flag) => {
                let s = &mut self.widgets[w.layer.slot()][w.n];
                match flag {
                    Flag::Removed => s.removed = !s.removed,
                    Flag::Disabled => s.disabled = !s.disabled,
                    Flag::Hidden => s.hidden = !s.hidden,
                }
            }
            Op::Batch(ref ops) => ops.iter().for_each(|op| self.apply(op)),
        }
    }

    fn top(&self) -> Layer {
        self.modals.last().map_or(Layer::Base, |&m| Layer::Modal(m))
    }

    /// Nút có trong cây (tầng của nó đang có mặt và nút chưa bị xoá).
    fn in_tree(&self, w: W) -> bool {
        let layer_present = match w.layer {
            Layer::Base => true,
            Layer::Modal(m) => self.modals.contains(&m),
        };
        layer_present && !self.state(w).removed
    }

    /// Nút focus được trong phạm vi hiện tại: thuộc tầng trên cùng, có trong cây, không vô hiệu, không ẩn.
    fn focusable(&self, w: W) -> bool {
        let s = self.state(w);
        w.layer == self.top() && self.in_tree(w) && !s.disabled && !s.hidden
    }

    /// Thứ tự Tab của tầng trên cùng.
    fn order(&self) -> Vec<W> {
        let top = self.top();
        (0..PER_LAYER)
            .map(|n| W { layer: top, n })
            .filter(|&w| self.focusable(w))
            .collect()
    }
}

fn id_of(w: W) -> WidgetId {
    let key = format!("w{}", w.n);
    match w.layer {
        Layer::Base => WidgetId::from_keys(["base".to_owned(), key]),
        Layer::Modal(m) => WidgetId::from_keys([format!("m{m}"), "body".to_owned(), key]),
    }
}

// ---------------------------------------------------------------------------------------------
// App thật
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Apply(Op),
    Noop,
}

struct Life {
    scene: Scene,
}

impl Life {
    fn widgets(&self, layer: Layer) -> Vec<Element<Msg>> {
        (0..PER_LAYER)
            .filter_map(|n| {
                let w = W { layer, n };
                let s = self.scene.state(w);
                if s.removed {
                    return None;
                }
                let button = Element::button(format!("w{n}"), Msg::Noop)
                    .disabled(s.disabled)
                    .with_key(format!("w{n}"));
                Some(if s.hidden {
                    button.width(Length::Fixed(0.0)).height(Length::Fixed(0.0))
                } else {
                    button
                })
            })
            .collect()
    }
}

impl Ui for Life {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        if let Msg::Apply(op) = msg {
            self.scene.apply(&op);
        }
    }

    fn view(&self) -> Element<Msg> {
        let mut layers = vec![
            Element::column(self.widgets(Layer::Base))
                .fill()
                .with_key("base"),
        ];
        for &m in &self.scene.modals {
            let body = Element::column(self.widgets(Layer::Modal(m)))
                .padding(Insets::all(8.0))
                .gap(8.0)
                .with_key("body");
            layers.push(
                Element::modal(Modal::new(body).width(Length::Fixed(160.0)))
                    .with_key(format!("m{m}")),
            );
        }
        Element::stack(layers)
    }
}

fn life() -> Harness<Life> {
    Harness::new(
        Life {
            scene: Scene::default(),
        },
        VIEWPORT,
    )
}

fn apply(h: &mut Harness<Life>, op: Op) {
    h.post([Msg::Apply(op)]);
}

fn open(h: &mut Harness<Life>, modal: usize, at: usize) {
    apply(h, Op::Open { modal, at });
}

fn close(h: &mut Harness<Life>, modal: usize) {
    apply(h, Op::Close(modal));
}

fn toggle(h: &mut Harness<Life>, w: W, flag: Flag) {
    apply(h, Op::Toggle(w, flag));
}

fn focused(h: &Harness<Life>) -> Option<WidgetId> {
    h.focused()
}

fn some(w: W) -> Option<WidgetId> {
    Some(id_of(w))
}

/// Nền có `base/w1` giữ focus (nhấp vào nó).
fn with_canvas_focused() -> Harness<Life> {
    let mut h = life();
    h.click(&id_of(base(1)));
    assert_eq!(focused(&h), some(base(1)));
    h
}

// ---------------------------------------------------------------------------------------------
// Từng hàng của bảng
// ---------------------------------------------------------------------------------------------

#[test]
fn row_1_and_4_opening_a_focuses_its_first_widget_and_closing_returns_to_the_base() {
    let mut h = with_canvas_focused();
    open(&mut h, A, 0);
    assert_eq!(focused(&h), some(md(A, 0)), "hàng 1");
    close(&mut h, A);
    assert_eq!(focused(&h), some(base(1)), "hàng 4");
}

#[test]
fn row_2_and_3_closing_the_top_modal_returns_to_the_widget_it_covered() {
    let mut h = with_canvas_focused();
    open(&mut h, A, 0);
    h.press("Tab");
    assert_eq!(focused(&h), some(md(A, 1)));
    open(&mut h, B, 1);
    assert_eq!(focused(&h), some(md(B, 0)), "hàng 2");
    close(&mut h, B);
    assert_eq!(focused(&h), some(md(A, 1)), "hàng 3");
    close(&mut h, A);
    assert_eq!(focused(&h), some(base(1)));
}

#[test]
fn row_3_a_disabled_target_in_the_lower_modal_falls_back_to_its_first_widget() {
    let mut h = with_canvas_focused();
    open(&mut h, A, 0);
    h.press("Tab");
    open(&mut h, B, 1);
    toggle(&mut h, md(A, 1), Flag::Disabled);
    close(&mut h, B);
    assert_eq!(focused(&h), some(md(A, 0)));
}

#[test]
fn row_4_a_disabled_target_in_the_base_leaves_no_focus() {
    let mut h = with_canvas_focused();
    open(&mut h, A, 0);
    toggle(&mut h, base(1), Flag::Disabled);
    close(&mut h, A);
    assert_eq!(focused(&h), None);
}

/// Phát hiện 1 của overlay-r2: thay A bằng B trong cùng khung từng làm mất đích trả (canvas).
#[test]
fn row_5_replacing_a_with_b_in_one_frame_keeps_the_way_back_to_the_base() {
    let mut h = with_canvas_focused();
    open(&mut h, A, 0);
    apply(
        &mut h,
        Op::Batch(vec![Op::Close(A), Op::Open { modal: B, at: 0 }]),
    );
    assert_eq!(focused(&h), some(md(B, 0)));
    close(&mut h, B);
    assert_eq!(focused(&h), some(base(1)), "B kế thừa đích trả của A");
}

/// Phát hiện 2 của overlay-r2: đổi chỗ `[A,B]` thành `[B,A]` từng làm rơi focus và mất đích trả về nền.
#[test]
fn row_6_swapping_two_open_modals_restores_each_layer_and_the_base() {
    let mut h = with_canvas_focused();
    open(&mut h, A, 0);
    h.press("Tab");
    open(&mut h, B, 1);
    h.press("Tab");
    assert_eq!(focused(&h), some(md(B, 1)));
    apply(&mut h, Op::Swap(0, 1));
    assert_eq!(
        focused(&h),
        some(md(A, 1)),
        "A lên trên cùng: lại focus ở a1"
    );
    close(&mut h, A);
    assert_eq!(focused(&h), some(md(B, 1)), "về b1");
    close(&mut h, B);
    assert_eq!(focused(&h), some(base(1)), "về nền");
}

#[test]
fn row_6_swapping_onto_a_disabled_memory_falls_back_to_the_first_widget() {
    let mut h = with_canvas_focused();
    open(&mut h, A, 0);
    h.press("Tab");
    open(&mut h, B, 1);
    toggle(&mut h, md(A, 1), Flag::Disabled);
    apply(&mut h, Op::Swap(0, 1));
    assert_eq!(focused(&h), some(md(A, 0)));
}

#[test]
fn row_7_opening_a_below_b_keeps_focus_and_closing_b_enters_a_at_its_start() {
    let mut h = with_canvas_focused();
    open(&mut h, B, 0);
    h.press("Tab");
    open(&mut h, A, 0);
    assert_eq!(focused(&h), some(md(B, 1)), "A nằm dưới: không lấy focus");
    close(&mut h, B);
    assert_eq!(focused(&h), some(md(A, 0)));
    close(&mut h, A);
    assert_eq!(focused(&h), some(base(1)));
}

#[test]
fn row_8_closing_the_lower_modal_keeps_focus_and_the_top_returns_to_the_base() {
    let mut h = with_canvas_focused();
    open(&mut h, A, 0);
    open(&mut h, B, 1);
    h.press("Tab");
    close(&mut h, A);
    assert_eq!(focused(&h), some(md(B, 1)));
    close(&mut h, B);
    assert_eq!(focused(&h), some(base(1)));
}

#[test]
fn row_9_two_modals_opening_in_one_frame_focus_the_top_and_walk_down() {
    let mut h = with_canvas_focused();
    apply(
        &mut h,
        Op::Batch(vec![
            Op::Open { modal: A, at: 0 },
            Op::Open { modal: B, at: 1 },
        ]),
    );
    assert_eq!(focused(&h), some(md(B, 0)));
    close(&mut h, B);
    assert_eq!(focused(&h), some(md(A, 0)), "A chưa có ký ức: widget đầu");
    close(&mut h, A);
    assert_eq!(focused(&h), some(base(1)));
}

#[test]
fn row_10_a_removed_target_is_forgotten_even_if_it_comes_back() {
    let mut h = with_canvas_focused();
    open(&mut h, A, 0);
    toggle(&mut h, base(1), Flag::Removed);
    assert_eq!(focused(&h), some(md(A, 0)));
    toggle(&mut h, base(1), Flag::Removed);
    close(&mut h, A);
    assert_eq!(focused(&h), None, "nút cùng id quay lại là nút mới");
    // Cùng luật cho ký ức của một modal dưới.
    let mut h = with_canvas_focused();
    open(&mut h, A, 0);
    h.press("Tab");
    open(&mut h, B, 1);
    toggle(&mut h, md(A, 1), Flag::Removed);
    toggle(&mut h, md(A, 1), Flag::Removed);
    close(&mut h, B);
    assert_eq!(focused(&h), some(md(A, 0)));
}

#[test]
fn row_11_a_disabled_or_hidden_target_is_checked_only_when_returning() {
    for flag in [Flag::Disabled, Flag::Hidden] {
        let mut h = with_canvas_focused();
        open(&mut h, A, 0);
        toggle(&mut h, base(1), flag);
        close(&mut h, A);
        assert_eq!(focused(&h), None, "{flag:?}: còn bị tắt lúc trả");

        let mut h = with_canvas_focused();
        open(&mut h, A, 0);
        toggle(&mut h, base(1), flag);
        toggle(&mut h, base(1), flag);
        close(&mut h, A);
        assert_eq!(focused(&h), some(base(1)), "{flag:?}: đã bật lại");
    }
}

#[test]
fn row_12_other_changes_in_the_base_do_not_move_the_target() {
    let mut h = with_canvas_focused();
    open(&mut h, A, 0);
    apply(
        &mut h,
        Op::Batch(vec![
            Op::Toggle(base(0), Flag::Removed),
            Op::Toggle(base(2), Flag::Hidden),
        ]),
    );
    close(&mut h, A);
    assert_eq!(focused(&h), some(base(1)));
}

// ---------------------------------------------------------------------------------------------
// Mô hình thuần dữ liệu của bảng và so sánh ngẫu nhiên
// ---------------------------------------------------------------------------------------------

/// Bảng "Vòng đời `restore`" viết thành dữ liệu: ký ức của từng tầng (theo định danh tầng, không theo chỉ số) và focus.
#[derive(Debug, Clone, Default)]
struct Model {
    scene: Scene,
    /// Ký ức của các tầng không ở trên cùng (tầng vắng mặt: rỗng).
    memory: std::collections::HashMap<Layer, Option<W>>,
    focus: Option<W>,
}

impl Model {
    fn tab(&mut self) {
        let order = self.scene.order();
        if order.is_empty() {
            return;
        }
        let pos = self.focus.and_then(|f| order.iter().position(|&w| w == f));
        self.focus = Some(match pos {
            Some(p) => order[(p + 1) % order.len()],
            None => order[0],
        });
    }

    fn click(&mut self, w: W) {
        if self.scene.focusable(w) {
            self.focus = Some(w);
        }
    }

    fn frame(&mut self, op: &Op) {
        let before = self.scene.clone();
        let prev_top = before.top();
        self.scene.apply(op);
        let scene = &self.scene;
        let fresh = |m: usize| scene.modals.contains(&m) && !before.modals.contains(&m);
        // `reconcile`: focus trên nút đã rời cây bị bỏ.
        let f = self.focus.filter(|&w| scene.in_tree(w));
        // (1) ký ức của tầng trên cùng cũ là focus hiện tại.
        self.memory.insert(prev_top, f);
        // (2) tầng đã đóng hoặc vừa mở lại mất ký ức; (3) ký ức trỏ tới nút đã rời cây bị xoá.
        self.memory.retain(|layer, _| match *layer {
            Layer::Base => true,
            Layer::Modal(m) => scene.modals.contains(&m) && !fresh(m),
        });
        for memory in self.memory.values_mut() {
            if memory.is_some_and(|w| !scene.in_tree(w)) {
                *memory = None;
            }
        }
        // (4) tầng trên cùng đổi: ký ức của nó nếu còn focus được, không thì widget đầu (modal) / None (nền).
        let top = scene.top();
        let changed = top != prev_top || matches!(top, Layer::Modal(m) if fresh(m));
        let focus = if changed {
            let remembered = self
                .memory
                .get(&top)
                .copied()
                .flatten()
                .filter(|&w| scene.focusable(w));
            remembered.or_else(|| match top {
                Layer::Base => None,
                Layer::Modal(_) => scene.order().first().copied(),
            })
        } else {
            f
        };
        // `settle_focus`: focus ngoài phạm vi hoặc không còn focus được thì bị bỏ.
        self.focus = focus.filter(|&w| scene.focusable(w));
    }
}

/// splitmix64: PRNG tự viết, đủ cho chọn ngẫu nhiên có hạt cố định.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// Một bước của chuỗi: thay đổi cảnh (một khung) hoặc hành động người dùng.
#[derive(Debug, Clone, PartialEq)]
enum Step {
    Frame(Op),
    Tab,
    Click(W),
}

fn random_widget(rng: &mut Rng) -> W {
    let layer = match rng.below(MODALS + 1) {
        0 => Layer::Base,
        k => Layer::Modal(k - 1),
    };
    W {
        layer,
        n: rng.below(PER_LAYER),
    }
}

/// Một thay đổi cảnh ngẫu nhiên, đã bảo đảm có tác dụng nếu có thể (mở modal chưa mở, đóng modal đang mở...).
fn random_op(rng: &mut Rng, scene: &Scene) -> Op {
    let closed: Vec<usize> = (0..MODALS).filter(|m| !scene.modals.contains(m)).collect();
    let n = scene.modals.len();
    loop {
        match rng.below(7) {
            0 | 1 if !closed.is_empty() => {
                return Op::Open {
                    modal: closed[rng.below(closed.len())],
                    at: rng.below(n + 1),
                };
            }
            2 if n > 0 => return Op::Close(scene.modals[rng.below(n)]),
            3 if n > 0 && !closed.is_empty() => {
                let at = rng.below(n);
                return Op::Batch(vec![
                    Op::Close(scene.modals[at]),
                    Op::Open {
                        modal: closed[rng.below(closed.len())],
                        at,
                    },
                ]);
            }
            4 if n > 1 => {
                let i = rng.below(n);
                let j = (i + 1 + rng.below(n - 1)) % n;
                return Op::Swap(i, j);
            }
            5 => {
                let flag = [Flag::Removed, Flag::Disabled, Flag::Hidden][rng.below(3)];
                return Op::Toggle(random_widget(rng), flag);
            }
            6 => {
                // Hai thay đổi bất kỳ trong cùng một khung.
                let first = random_op(rng, scene);
                let mut after = scene.clone();
                after.apply(&first);
                let second = random_op(rng, &after);
                return Op::Batch(vec![first, second]);
            }
            _ => {}
        }
    }
}

fn random_step(rng: &mut Rng, scene: &Scene) -> Step {
    match rng.below(10) {
        0..=2 => Step::Tab,
        3 => Step::Click(random_widget(rng)),
        _ => Step::Frame(random_op(rng, scene)),
    }
}

const SEQUENCES: u64 = 1_200;
const STEPS: usize = 16;
const SEED: u64 = 0x5EED_0E7E_A11A_2026;

/// Chạy một chuỗi trên app thật và mô hình; `Err` mô tả bước đầu tiên lệch.
fn run_sequence(seq: u64) -> Result<(), String> {
    let mut rng = Rng(SEED ^ seq.wrapping_mul(0xA24B_AED4_963E_E407));
    let mut h = life();
    let mut model = Model::default();
    let mut log: Vec<Step> = Vec::new();
    let check = |h: &Harness<Life>, model: &Model, log: &[Step]| -> Result<(), String> {
        let want = model.focus.map(id_of);
        let got = h.focused();
        if got == want {
            Ok(())
        } else {
            Err(format!(
                "chuỗi {seq}, bước {}: focus {got:?}, mô hình {want:?}\nmodal: {:?}\nbước: {log:#?}",
                log.len(),
                model.scene.modals
            ))
        }
    };
    for _ in 0..STEPS {
        let step = random_step(&mut rng, &model.scene);
        log.push(step.clone());
        match &step {
            Step::Frame(op) => {
                model.frame(op);
                h.post([Msg::Apply(op.clone())]);
            }
            Step::Tab => {
                model.tab();
                h.press("Tab");
            }
            Step::Click(w) => {
                // Chỉ nhấp nút đang nhìn thấy được trong phạm vi (nhấp theo id cần vùng nhìn không rỗng).
                if !model.scene.focusable(*w) {
                    log.pop();
                    continue;
                }
                model.click(*w);
                h.click(&id_of(*w));
            }
        }
        check(&h, &model, &log)?;
    }
    // Đóng lần lượt mọi modal còn lại, từ trên xuống: kiểm cả chuỗi trả.
    while let Some(&top) = model.scene.modals.last() {
        let op = Op::Close(top);
        log.push(Step::Frame(op.clone()));
        model.frame(&op);
        h.post([Msg::Apply(op)]);
        check(&h, &model, &log)?;
    }
    Ok(())
}

#[test]
fn the_restore_lifecycle_matches_the_table_model_on_random_sequences() {
    for seq in 0..SEQUENCES {
        if let Err(e) = run_sequence(seq) {
            panic!("{e}");
        }
    }
}

/// Mô hình không rỗng: các chuỗi thật sự đi qua những hàng khó của bảng (thay trong cùng khung, đổi chỗ, mở dưới,
/// xoá đích, đổi thứ tự mà ký ức còn dùng được).
#[test]
fn the_random_sequences_cover_the_hard_rows_of_the_table() {
    let (mut replace, mut swap, mut below, mut removed) = (0, 0, 0, 0);
    for seq in 0..SEQUENCES {
        let mut rng = Rng(SEED ^ seq.wrapping_mul(0xA24B_AED4_963E_E407));
        let mut scene = Scene::default();
        for _ in 0..STEPS {
            if let Step::Frame(op) = random_step(&mut rng, &scene) {
                match &op {
                    Op::Batch(ops) if matches!(ops.as_slice(), [Op::Close(_), Op::Open { .. }]) => {
                        replace += 1;
                    }
                    Op::Swap(..) => swap += 1,
                    Op::Open { at, .. } if *at < scene.modals.len() => below += 1,
                    Op::Toggle(_, Flag::Removed) => removed += 1,
                    _ => {}
                }
                scene.apply(&op);
            }
        }
    }
    for (what, count) in [
        ("thay trong cùng khung", replace),
        ("đổi chỗ", swap),
        ("mở dưới", below),
        ("xoá", removed),
    ] {
        assert!(count >= 100, "{what}: chỉ {count} lần");
    }
}

#[test]
fn the_three_modals_are_distinct_layers() {
    // Kiểm hạ tầng: `C` mở được trên `A` và `B`, id các nút đúng đường dẫn.
    let mut h = with_canvas_focused();
    open(&mut h, A, 0);
    open(&mut h, B, 1);
    open(&mut h, C, 2);
    assert_eq!(focused(&h), some(md(C, 0)));
    assert_eq!(
        h.interactive_ids(),
        [id_of(md(C, 0)), id_of(md(C, 1)), id_of(md(C, 2))]
    );
}
