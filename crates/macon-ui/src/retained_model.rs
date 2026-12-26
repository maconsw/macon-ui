//! Test của arena nút và đường dựng lại "kiểm trước rồi áp" (chỉ biên dịch khi test).
//!
//! - **Mô hình tham chiếu ngẫu nhiên của `reconcile`**: chuỗi cây ngẫu nhiên có seed (thêm, xoá, đổi thứ tự, đổi khoá,
//!   đổi loại, trùng khoá), xen thao tác focus/hover/capture/cuộn, chạy song song trên `UiRuntime` và trên [`Legacy`]
//!   (bản chép nguyên thuật toán `reconcile` trước khi có arena, làm oracle). Sau mỗi bước: cùng kết quả (báo cáo hay
//!   lỗi), cùng state/thế hệ đời/focus/hover/capture/thứ tự cây; bản đồ `NodeId` nhất quán (mỗi `NodeId` sống trỏ đúng
//!   một `WidgetId`, mỗi đời mới có `NodeId` chưa từng cấp, đời đã kết thúc không còn tra được, widget giữ đời thì giữ
//!   `NodeId`), số `NodeId` cấp bằng số widget mới cộng bị đặt lại, arena không rò ô.
//! - **Oracle của `UiApp`**: hai `UiApp` nhận cùng chuỗi sự kiện ngẫu nhiên (đổi cây, đổi cỡ hợp lệ và hỏng, Tab, con
//!   trỏ, cuộn, khung), một dựng lại bằng đường cũ (sao chép runtime, `with_legacy_rebuild`), một bằng đường mới; sau
//!   mỗi sự kiện mọi thứ quan sát được phải bằng nhau. **Giới hạn**: đường cũ ở đây vẫn gọi `UiRuntime::reconcile` hiện
//!   tại và dùng chung `build_frame`/`layout_resolved` với đường mới, nên oracle này chỉ chứng minh thứ tự kiểm/áp và
//!   tính giao dịch, không bắt được lỗi chung của các phần đó. `reconcile` được chứng minh riêng bằng mô hình [`Legacy`]
//!   ở trên (không dùng chung mã với arena); bố cục bằng các ca có kết quả tính tay ở `tests/rebuild_layout.rs`.
//! - **Tiêm lỗi từng bước** của lần dựng lại: trùng khoá (bước kiểm `reconcile`), viewport hỏng (bước kiểm layout), cả
//!   hai, và lỗi vẽ (sau khi chốt): không bước lỗi nào để lại trạng thái nửa vời.

use std::collections::{HashMap, HashSet};

use crate::app::{UiApp, UiError, UiFrameStats};
use crate::capture::PointerCapture;
use crate::components::Element;
use crate::engine::display_list::{
    ClipGroup, ClipShape, DisplayList, MAX_CLIP_DEPTH, RectPrimitive,
};
use crate::engine::geometry::{Color, Point, Rect, Size};
use crate::engine::input::{
    ButtonState, Key as InputKey, Modifiers, NamedKey, PointerButton, ScrollDelta,
};
use crate::engine::platform::PlatformEvent;
use crate::id::{Key, WidgetId};
use crate::layouts::LayoutError;
use crate::retained::NodeId;
use crate::runtime::{ReconcileError, ReconcileReport, Ui, UiRuntime, WidgetState, resolve_ids};
use crate::testing::FakeHost;
use crate::widgets::canvas::Canvas;

/// PRNG `SplitMix64`: xác định theo seed, không thêm phụ thuộc.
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

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
}

// ---------------------------------------------------------------------------------------------
// Cây mô tả ngẫu nhiên
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Column,
    Row,
    Panel,
    Scroll,
    Label,
    Button,
    Canvas,
    /// Canvas mà painter trả clip lồng quá `MAX_CLIP_DEPTH` khi bọc: `paint` lỗi (lỗi sau khi chốt khung).
    BadCanvas,
}

const CONTAINERS: [Kind; 4] = [Kind::Column, Kind::Row, Kind::Panel, Kind::Scroll];
const LEAVES: [Kind; 3] = [Kind::Label, Kind::Button, Kind::Canvas];

/// Độ sâu tối đa của cây sinh ra (chặn theo cấu trúc: mọi hàm duyệt `Spec` đệ quy tối đa chừng này tầng).
const MAX_DEPTH: usize = 5;

#[derive(Debug, Clone, PartialEq)]
struct Spec {
    kind: Kind,
    key: Option<u8>,
    kids: Vec<Spec>,
}

impl Spec {
    fn random(rng: &mut Rng, depth: usize, canvases: bool) -> Self {
        let key = rng.chance(35).then(|| rng.below(5) as u8);
        if depth + 1 >= MAX_DEPTH || rng.chance(45) {
            let kind = if canvases && rng.chance(3) {
                Kind::BadCanvas
            } else {
                LEAVES[rng.below(if canvases { 3 } else { 2 })]
            };
            return Self {
                kind,
                key,
                kids: Vec::new(),
            };
        }
        let n = rng.below(5);
        Self {
            kind: CONTAINERS[rng.below(CONTAINERS.len())],
            key,
            kids: (0..n)
                .map(|_| Self::random(rng, depth + 1, canvases))
                .collect(),
        }
    }

    fn is_container(&self) -> bool {
        CONTAINERS.contains(&self.kind)
    }

    fn count(&self) -> usize {
        1 + self.kids.iter().map(Self::count).sum::<usize>()
    }

    /// Nút thứ `index` theo thứ tự duyệt trước, kèm độ sâu.
    fn nth(&mut self, index: &mut usize, depth: usize) -> Option<(&mut Spec, usize)> {
        if *index == 0 {
            return Some((self, depth));
        }
        *index -= 1;
        for kid in &mut self.kids {
            if let Some(found) = kid.nth(index, depth + 1) {
                return Some(found);
            }
        }
        None
    }

    fn pick(&mut self, rng: &mut Rng) -> (&mut Spec, usize) {
        let mut index = rng.below(self.count());
        self.nth(&mut index, 0).expect("chỉ số trong cây")
    }

    /// Một bước biến đổi ngẫu nhiên: thêm, xoá, đổi thứ tự, đổi khoá, đổi loại, cố ý trùng khoá, hay cây mới hẳn.
    fn mutate(&mut self, rng: &mut Rng, canvases: bool) {
        match rng.below(8) {
            0 => {
                let (node, depth) = self.pick(rng);
                if node.is_container() && depth + 2 < MAX_DEPTH {
                    let at = rng.below(node.kids.len() + 1);
                    node.kids.insert(at, Self::random(rng, depth + 1, canvases));
                }
            }
            1 => {
                let (node, _) = self.pick(rng);
                if !node.kids.is_empty() {
                    let at = rng.below(node.kids.len());
                    node.kids.remove(at);
                }
            }
            2 => {
                let (node, _) = self.pick(rng);
                if node.kids.len() >= 2 {
                    let a = rng.below(node.kids.len());
                    let b = rng.below(node.kids.len());
                    node.kids.swap(a, b);
                }
            }
            3 => {
                let (node, _) = self.pick(rng);
                node.key = rng.chance(60).then(|| rng.below(5) as u8);
            }
            4 => {
                let (node, _) = self.pick(rng);
                node.kind = if node.is_container() {
                    CONTAINERS[rng.below(CONTAINERS.len())]
                } else {
                    LEAVES[rng.below(if canvases { 3 } else { 2 })]
                };
            }
            5 => {
                let (node, _) = self.pick(rng);
                if node.kids.len() >= 2 {
                    let key = Some(rng.below(5) as u8);
                    node.kids[0].key = key;
                    node.kids[1].key = key;
                }
            }
            6 => {
                // Đổi lá thành hộp chứa hay ngược lại (cây con bị bỏ hay mọc mới).
                let (node, depth) = self.pick(rng);
                if node.is_container() {
                    node.kids.clear();
                    node.kind = LEAVES[rng.below(2)];
                } else if depth + 2 < MAX_DEPTH {
                    node.kind = CONTAINERS[rng.below(CONTAINERS.len())];
                    node.kids = vec![Self::random(rng, depth + 1, canvases)];
                }
            }
            _ => *self = Self::random(rng, 0, canvases),
        }
    }

    fn element<Msg: Clone>(&self, press: &Msg) -> Element<Msg> {
        let kids = || self.kids.iter().map(|k| k.element(press)).collect();
        let element = match self.kind {
            Kind::Column => Element::column(kids()),
            Kind::Row => Element::row(kids()),
            Kind::Panel => Element::panel(kids()),
            Kind::Scroll => Element::scroll_view(kids()),
            Kind::Label => Element::label("nhãn"),
            Kind::Button => Element::button("nút", press.clone()),
            Kind::Canvas => Element::canvas(Canvas::new(|p| {
                let mut list = DisplayList::new();
                list.push_rect(RectPrimitive::new(p.rect, Color::new(0.2, 0.4, 0.6, 1.0)));
                list
            })),
            Kind::BadCanvas => Element::canvas(Canvas::new(|p| nested(MAX_CLIP_DEPTH, p.rect))),
        };
        match self.key {
            Some(k) => element.with_key(format!("k{k}")),
            None => element,
        }
    }
}

fn nested(depth: usize, area: Rect) -> DisplayList {
    let mut list = DisplayList::new();
    list.push_rect(RectPrimitive::new(area, Color::new(0.0, 0.0, 0.0, 1.0)));
    for _ in 0..depth {
        let group = ClipGroup::new(ClipShape::Rect(area), list).expect("clip");
        list = DisplayList::new();
        list.push_clip(group);
    }
    list
}

// ---------------------------------------------------------------------------------------------
// Oracle: thuật toán `reconcile` trước arena (chép nguyên, bỏ phần canvas)
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
struct Legacy {
    states: HashMap<WidgetId, (&'static str, WidgetState, u64)>,
    order: Vec<WidgetId>,
    capture: PointerCapture,
    focus: Option<WidgetId>,
    hover: Option<WidgetId>,
    generations: u64,
}

impl Legacy {
    fn reconcile<Msg>(&mut self, root: &Element<Msg>) -> Result<ReconcileReport, ReconcileError> {
        let resolved = resolve_ids(root)?;
        let mut report = ReconcileReport::default();
        let live: HashSet<&WidgetId> = resolved.iter().map(|w| &w.id).collect();
        for id in &self.order {
            if !live.contains(id) {
                self.states.remove(id);
                report.removed.push(id.clone());
            }
        }
        let mut reset_ids: HashSet<WidgetId> = HashSet::new();
        for widget in &resolved {
            let parent_reset = widget
                .id
                .parent()
                .is_some_and(|parent| reset_ids.contains(&parent));
            match self.states.get_mut(&widget.id) {
                Some(entry) if entry.0 == widget.tag && !parent_reset => {}
                Some(entry) => {
                    self.generations += 1;
                    *entry = (widget.tag, WidgetState::default(), self.generations);
                    reset_ids.insert(widget.id.clone());
                    report.reset.push(widget.id.clone());
                }
                None => {
                    self.generations += 1;
                    self.states.insert(
                        widget.id.clone(),
                        (widget.tag, WidgetState::default(), self.generations),
                    );
                    report.added.push(widget.id.clone());
                }
            }
        }
        self.order = resolved.into_iter().map(|w| w.id).collect();
        let mut gone: Vec<WidgetId> = report
            .removed
            .iter()
            .chain(&report.reset)
            .cloned()
            .collect();
        if let Some(owner) = self.capture.owner()
            && !self.states.contains_key(owner)
        {
            gone.push(owner.clone());
        }
        report.capture_cancelled = self.capture.widgets_removed(&gone);
        if self.hover.as_ref().is_some_and(|h| gone.contains(h)) {
            self.hover = None;
        }
        if self.focus.as_ref().is_some_and(|f| gone.contains(f)) {
            report.focus_cleared = self.focus.take();
        }
        Ok(report)
    }

    fn set_focus(&mut self, id: Option<WidgetId>) -> bool {
        let id = id.filter(|i| self.states.contains_key(i));
        if self.focus == id {
            return false;
        }
        if let Some(old) = self.focus.take()
            && let Some(entry) = self.states.get_mut(&old)
        {
            entry.1.focused = false;
            entry.1.focus_visible = false;
        }
        if let Some(new) = &id
            && let Some(entry) = self.states.get_mut(new)
        {
            entry.1.focused = true;
            // Mô hình không có input con trỏ: vòng focus luôn hiện.
            entry.1.focus_visible = true;
        }
        self.focus = id;
        true
    }

    fn set_hover(&mut self, id: Option<WidgetId>) -> bool {
        let id = id.filter(|i| self.states.contains_key(i));
        if self.hover == id {
            return false;
        }
        if let Some(old) = self.hover.take()
            && let Some(entry) = self.states.get_mut(&old)
        {
            entry.1.hovered = false;
            entry.1.hover_part = None;
        }
        if let Some(new) = &id
            && let Some(entry) = self.states.get_mut(new)
        {
            entry.1.hovered = true;
        }
        self.hover = id;
        true
    }
}

/// So mọi trạng thái quan sát được của `rt` với oracle.
fn assert_same(rt: &UiRuntime, legacy: &Legacy, ctx: &str) {
    assert_eq!(rt.len(), legacy.states.len(), "{ctx}: số widget");
    assert_eq!(rt.tree_order(), legacy.order, "{ctx}: thứ tự cây");
    for (id, (tag, state, generation)) in &legacy.states {
        assert_eq!(rt.tag(id), Some(*tag), "{ctx}: loại của {id}");
        assert_eq!(rt.state(id), Some(state), "{ctx}: state của {id}");
        assert_eq!(rt.generation(id), Some(*generation), "{ctx}: đời của {id}");
    }
    assert_eq!(rt.focused(), legacy.focus.as_ref(), "{ctx}: focus");
    assert_eq!(rt.hovered(), legacy.hover.as_ref(), "{ctx}: hover");
    assert_eq!(rt.capture(), &legacy.capture, "{ctx}: capture");
}

fn node_map(rt: &UiRuntime) -> HashMap<WidgetId, NodeId> {
    rt.tree_order()
        .into_iter()
        .map(|id| {
            let node = rt.node_id(&id).expect("widget sống có NodeId");
            (id, node)
        })
        .collect()
}

fn pick_id(rng: &mut Rng, legacy: &Legacy) -> WidgetId {
    if legacy.order.is_empty() || rng.chance(10) {
        WidgetId::root().keyed_child(Key::new("ma"))
    } else {
        legacy.order[rng.below(legacy.order.len())].clone()
    }
}

/// Theo dõi `NodeId` qua các bước của mô hình.
#[derive(Default)]
struct Lives {
    /// Mọi `NodeId` đã từng cấp.
    issued: HashSet<NodeId>,
    /// `NodeId` của các đời đã kết thúc (gỡ hoặc đặt lại).
    ended: Vec<NodeId>,
    /// Số widget sống lớn nhất từng thấy (trần của số ô arena khi không rò).
    peak: usize,
}

impl Lives {
    /// Kiểm sau một lần `reconcile` thành công: `before` là bản đồ trước, `report` là báo cáo.
    fn after_ok(
        &mut self,
        rt: &UiRuntime,
        before: &HashMap<WidgetId, NodeId>,
        report: &ReconcileReport,
        ctx: &str,
    ) {
        let fresh: HashSet<&WidgetId> = report.added.iter().chain(&report.reset).collect();
        for id in report.removed.iter().chain(&report.reset) {
            self.ended.push(before[id]);
        }
        for (id, node) in node_map(rt) {
            assert_eq!(
                rt.node_widget(node),
                Some(&id),
                "{ctx}: {node:?} trỏ đúng {id}"
            );
            if fresh.contains(&id) {
                assert!(
                    self.issued.insert(node),
                    "{ctx}: {id} có NodeId mới chưa từng cấp, {node:?}"
                );
                if let Some(old) = before.get(&id) {
                    assert_ne!(*old, node, "{ctx}: {id} bị đặt lại phải đổi NodeId");
                }
            } else {
                assert_eq!(
                    before.get(&id),
                    Some(&node),
                    "{ctx}: {id} giữ đời thì giữ NodeId"
                );
            }
        }
        for &node in &self.ended {
            assert_eq!(
                rt.node_widget(node),
                None,
                "{ctx}: đời đã kết thúc {node:?} còn tra được"
            );
            assert_eq!(
                rt.segment_key(node, crate::retained::SegmentRole::Node),
                None
            );
        }
        self.observe(rt, ctx);
    }

    fn observe(&mut self, rt: &UiRuntime, ctx: &str) {
        rt.check_nodes().unwrap_or_else(|e| panic!("{ctx}: {e}"));
        self.peak = self.peak.max(rt.len());
        assert!(
            rt.slot_count() <= self.peak,
            "{ctx}: {} ô arena cho tối đa {} widget sống (rò ô)",
            rt.slot_count(),
            self.peak
        );
    }
}

#[test]
fn reconcile_matches_the_reference_model_on_random_tree_sequences() {
    let (mut oks, mut errs, mut resets, mut removals, mut unchanged) = (0, 0, 0, 0, 0);
    for seed in 0..300u64 {
        let mut rng = Rng(seed);
        let mut spec = Spec::random(&mut rng, 0, false);
        let mut rt = UiRuntime::new();
        let mut legacy = Legacy::default();
        let mut lives = Lives::default();
        // Cây của lần `reconcile` thành công gần nhất.
        let mut last_ok: Option<Spec> = None;
        for step in 0..60 {
            let ctx = format!("seed {seed} bước {step}");
            match rng.below(10) {
                0..=5 | 9 => {
                    let same = rng.below(10) == 9;
                    if !same {
                        spec.mutate(&mut rng, false);
                    }
                    let tree = spec.element(&());
                    let before = node_map(&rt);
                    let before_print = rt.fingerprint();
                    let allocs = rt.node_allocs();
                    let got = rt.reconcile(&tree);
                    let want = legacy.reconcile(&tree);
                    assert_eq!(got, want, "{ctx}: kết quả reconcile");
                    match &got {
                        Ok(report) => {
                            oks += 1;
                            resets += usize::from(!report.reset.is_empty());
                            removals += usize::from(!report.removed.is_empty());
                            assert_eq!(
                                rt.node_allocs() - allocs,
                                (report.added.len() + report.reset.len()) as u64,
                                "{ctx}: số NodeId cấp"
                            );
                            if same && last_ok.as_ref() == Some(&spec) {
                                assert_eq!(rt.node_allocs(), allocs, "{ctx}: cây không đổi");
                                // Capture trên id ma vẫn bị huỷ (quy tắc có sẵn), nên chỉ đòi ba danh sách rỗng.
                                assert!(
                                    report.added.is_empty()
                                        && report.removed.is_empty()
                                        && report.reset.is_empty(),
                                    "{ctx}: cây không đổi: {report:?}"
                                );
                                unchanged += 1;
                            }
                            last_ok = Some(spec.clone());
                            lives.after_ok(&rt, &before, report, &ctx);
                        }
                        Err(_) => {
                            errs += 1;
                            assert_eq!(rt.node_allocs(), allocs, "{ctx}: lỗi không cấp nút");
                            assert_eq!(node_map(&rt), before, "{ctx}: lỗi không đổi ánh xạ");
                            assert_eq!(
                                rt.fingerprint(),
                                before_print,
                                "{ctx}: lỗi không đổi runtime"
                            );
                        }
                    }
                }
                6 => {
                    let id = rng.chance(85).then(|| pick_id(&mut rng, &legacy));
                    assert_eq!(
                        rt.set_focus(id.clone()),
                        legacy.set_focus(id),
                        "{ctx}: focus"
                    );
                }
                7 => {
                    let id = rng.chance(85).then(|| pick_id(&mut rng, &legacy));
                    assert_eq!(
                        rt.set_hover(id.clone()),
                        legacy.set_hover(id),
                        "{ctx}: hover"
                    );
                }
                _ => {
                    if rng.chance(50) {
                        let id = pick_id(&mut rng, &legacy);
                        let offset = rng.below(500) as f32;
                        if let Some(s) = rt.state_mut(&id) {
                            s.scroll_offset = offset;
                        }
                        if let Some(e) = legacy.states.get_mut(&id) {
                            e.1.scroll_offset = offset;
                        }
                    } else {
                        let id = pick_id(&mut rng, &legacy);
                        if let Some(owner) = legacy.capture.owner().cloned() {
                            rt.capture_mut().release(&owner);
                            legacy.capture.release(&owner);
                        }
                        assert_eq!(
                            rt.capture_mut().begin(id.clone()),
                            legacy.capture.begin(id),
                            "{ctx}: capture"
                        );
                    }
                }
            }
            assert_same(&rt, &legacy, &ctx);
            lives.observe(&rt, &ctx);
        }
    }
    // Chuỗi ngẫu nhiên phải thật sự phủ các nhánh: thành công, lỗi trùng khoá, đặt lại, gỡ.
    println!(
        "ok {oks}, lỗi {errs}, có đặt lại {resets}, có gỡ {removals}, cây không đổi {unchanged}"
    );
    assert!(
        oks > 3000 && errs > 300 && resets > 300 && removals > 1000 && unchanged > 100,
        "{oks} {errs} {resets} {removals} {unchanged}"
    );
}

#[test]
fn unchanged_tree_allocates_no_nodes_and_keeps_every_node_id() {
    let mut rng = Rng(7);
    for _ in 0..50 {
        let spec = loop {
            let s = Spec::random(&mut rng, 0, false);
            if resolve_ids(&s.element(&())).is_ok() && s.count() > 5 {
                break s;
            }
        };
        let mut rt = UiRuntime::new();
        rt.reconcile(&spec.element(&())).unwrap();
        let map = node_map(&rt);
        let allocs = rt.node_allocs();
        for _ in 0..3 {
            let report = rt.reconcile(&spec.element(&())).unwrap();
            assert_eq!(report, ReconcileReport::default());
            assert_eq!(rt.node_allocs(), allocs);
            assert_eq!(node_map(&rt), map);
        }
    }
}

#[test]
fn churn_reuses_slots_with_higher_generations() {
    let mut rt = UiRuntime::new();
    let list = |keys: std::ops::Range<usize>| {
        Element::<()>::column(
            keys.map(|i| Element::label("x").with_key(format!("k{i}")))
                .collect(),
        )
    };
    rt.reconcile(&list(0..5)).unwrap();
    let first = rt
        .node_id(&WidgetId::root().keyed_child(Key::new("k0")))
        .unwrap();
    for round in 1..200 {
        rt.reconcile(&list(round..round + 5)).unwrap();
        rt.check_nodes().unwrap();
        assert_eq!(
            rt.slot_count(),
            6,
            "vòng {round}: gốc + 5 con, ô được dùng lại"
        );
    }
    assert_eq!(rt.node_widget(first), None);
    let reused = rt
        .tree_order()
        .iter()
        .filter_map(|id| rt.node_id(id))
        .find(|n| n.index() == first.index())
        .expect("ô của k0 đang được dùng lại");
    assert!(reused.generation() > first.generation());
}

#[test]
fn reset_gives_the_whole_subtree_new_node_ids_and_segment_keys_follow_the_life() {
    let mut rt = UiRuntime::new();
    let tree = |outer: fn(Vec<Element<()>>) -> Element<()>| {
        Element::column(vec![
            outer(vec![Element::label("a").with_key("leaf")]).with_key("box"),
        ])
    };
    rt.reconcile(&tree(Element::panel)).unwrap();
    let boxed = WidgetId::root().keyed_child(Key::new("box"));
    let leaf = boxed.keyed_child(Key::new("leaf"));
    let (old_box, old_leaf) = (rt.node_id(&boxed).unwrap(), rt.node_id(&leaf).unwrap());
    let key_before = rt
        .segment_key(old_leaf, crate::retained::SegmentRole::Node)
        .unwrap();
    let report = rt.reconcile(&tree(Element::row)).unwrap();
    assert_eq!(report.reset, [boxed.clone(), leaf.clone()]);
    let (new_box, new_leaf) = (rt.node_id(&boxed).unwrap(), rt.node_id(&leaf).unwrap());
    assert_ne!(old_box, new_box);
    assert_ne!(old_leaf, new_leaf);
    assert_eq!(rt.node_widget(old_leaf), None);
    // Khoá segment là hàm của `WidgetId` và vai trò: đời mới của cùng id có cùng khoá.
    assert_eq!(
        rt.segment_key(new_leaf, crate::retained::SegmentRole::Node),
        Some(key_before)
    );
    assert_eq!(
        key_before,
        crate::retained::segment_key(
            crate::retained::widget_hash(&leaf),
            crate::retained::SegmentRole::Node
        )
    );
    rt.check_nodes().unwrap();
}

// ---------------------------------------------------------------------------------------------
// UiApp: đường dựng lại mới so với đường cũ (sao chép runtime)
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum AppMsg {
    Set(Spec),
    Press,
}

struct SpecApp {
    spec: Spec,
}

impl Ui for SpecApp {
    type Msg = AppMsg;

    fn update(&mut self, msg: AppMsg) {
        if let AppMsg::Set(spec) = msg {
            self.spec = spec;
        }
    }

    fn view(&self) -> Element<AppMsg> {
        self.spec.element(&AppMsg::Press)
    }
}

struct Pair {
    new: UiApp<SpecApp>,
    old: UiApp<SpecApp>,
    new_host: FakeHost,
    old_host: FakeHost,
}

impl Pair {
    fn new(spec: Spec) -> Self {
        Self {
            new: UiApp::new(SpecApp { spec: spec.clone() }),
            old: UiApp::new(SpecApp { spec }).with_legacy_rebuild(),
            new_host: FakeHost::new(),
            old_host: FakeHost::new(),
        }
    }

    fn send(&mut self, event: PlatformEvent, ctx: &str) {
        self.new.handle(event.clone(), &mut self.new_host);
        self.old.handle(event, &mut self.old_host);
        self.compare(ctx);
    }

    fn post(&mut self, msg: AppMsg, ctx: &str) {
        self.new
            .post(self.new.last_scope(), [msg.clone()], &mut self.new_host);
        self.old
            .post(self.old.last_scope(), [msg], &mut self.old_host);
        self.compare(ctx);
    }

    fn compare(&mut self, ctx: &str) {
        let (a, b) = (&self.new, &self.old);
        assert_eq!(
            a.runtime().fingerprint(),
            b.runtime().fingerprint(),
            "{ctx}: runtime"
        );
        assert_eq!(a.layout(), b.layout(), "{ctx}: layout");
        // `{:?}`: lỗi viewport NaN không bằng chính nó theo `PartialEq`.
        assert_eq!(
            format!("{:?}", a.last_error()),
            format!("{:?}", b.last_error()),
            "{ctx}: lỗi"
        );
        assert_eq!(a.view_count(), b.view_count(), "{ctx}: view");
        assert_eq!(a.frame_stats(), b.frame_stats(), "{ctx}: bộ đếm");
        assert_eq!(
            a.interactive_ids(),
            b.interactive_ids(),
            "{ctx}: chỉ mục input"
        );
        assert_eq!(
            self.new_host.take_draw(),
            self.old_host.take_draw(),
            "{ctx}: danh sách vẽ"
        );
        assert_eq!(
            self.new_host.take_redraw_request(),
            self.old_host.take_redraw_request(),
            "{ctx}: xin khung"
        );
        assert_eq!(
            self.new_host.pending_timers(),
            self.old_host.pending_timers(),
            "{ctx}: hẹn giờ"
        );
        a.runtime()
            .check_nodes()
            .unwrap_or_else(|e| panic!("{ctx}: {e}"));
    }
}

fn redraw() -> PlatformEvent {
    PlatformEvent::RedrawRequested
}

fn resized(width: f32, height: f32) -> PlatformEvent {
    PlatformEvent::Resized {
        size: Size::new(width, height),
        scale_factor: 1.0,
    }
}

#[test]
fn rebuild_matches_the_clone_oracle_on_random_event_sequences() {
    let mut errors = HashSet::new();
    for seed in 0..60u64 {
        let mut rng = Rng(1_000 + seed);
        let mut spec = Spec::random(&mut rng, 0, true);
        let mut pair = Pair::new(spec.clone());
        pair.send(resized(320.0, 240.0), &format!("seed {seed} đầu"));
        pair.send(redraw(), &format!("seed {seed} khung đầu"));
        for step in 0..60 {
            let ctx = format!("seed {seed} bước {step}");
            match rng.below(12) {
                0..=3 => {
                    spec.mutate(&mut rng, true);
                    pair.post(AppMsg::Set(spec.clone()), &ctx);
                }
                4 => {
                    let size = match rng.below(6) {
                        0 => Size::new(f32::NAN, 100.0),
                        1 => Size::new(-1.0, 100.0),
                        2 => Size::new(1.0e9, 100.0),
                        3 => Size::new(0.0, 0.0),
                        _ => Size::new(100.0 + rng.below(400) as f32, 80.0 + rng.below(300) as f32),
                    };
                    pair.send(resized(size.width, size.height), &ctx);
                }
                5 => {
                    for state in [ButtonState::Pressed, ButtonState::Released] {
                        let tab = PlatformEvent::key(
                            InputKey::Named(NamedKey::Tab),
                            state,
                            false,
                            Modifiers::default(),
                        );
                        pair.send(tab, &ctx);
                    }
                }
                6 => {
                    let position = Point::new(rng.below(320) as f32, rng.below(240) as f32);
                    pair.send(PlatformEvent::PointerMoved { position }, &ctx);
                }
                7 => {
                    let position = Point::new(rng.below(320) as f32, rng.below(240) as f32);
                    for state in [ButtonState::Pressed, ButtonState::Released] {
                        let event = PlatformEvent::PointerButton {
                            button: PointerButton::Primary,
                            state,
                            position,
                        };
                        pair.send(event, &ctx);
                    }
                }
                8 => {
                    let position = Point::new(rng.below(320) as f32, rng.below(240) as f32);
                    let event = PlatformEvent::Scroll {
                        delta: ScrollDelta::Lines { x: 0.0, y: -3.0 },
                        position,
                    };
                    pair.send(event, &ctx);
                }
                _ => pair.send(redraw(), &ctx),
            }
            if let Some(e) = pair.new.last_error() {
                errors.insert(std::mem::discriminant(e));
            }
        }
    }
    // Phủ cả ba loại lỗi dựng/vẽ.
    assert!(errors.len() >= 3, "các loại lỗi gặp: {}", errors.len());
}

// ---------------------------------------------------------------------------------------------
// Tiêm lỗi từng bước
// ---------------------------------------------------------------------------------------------

fn leaf(kind: Kind, key: u8) -> Spec {
    Spec {
        kind,
        key: Some(key),
        kids: Vec::new(),
    }
}

fn container(kind: Kind, key: Option<u8>, kids: Vec<Spec>) -> Spec {
    Spec { kind, key, kids }
}

/// Cây tốt: cột có khoá gồm hai nút và một `ScrollView` chứa nút.
fn good() -> Spec {
    container(
        Kind::Column,
        None,
        vec![
            leaf(Kind::Button, 0),
            leaf(Kind::Button, 1),
            container(
                Kind::Scroll,
                Some(2),
                vec![leaf(Kind::Button, 0), leaf(Kind::Label, 1)],
            ),
        ],
    )
}

/// Cây sẽ đổi runtime nếu được áp: bỏ nút 0 (gỡ, kể cả widget đang focus), đổi loại `ScrollView` (đặt lại cả cây
/// con), thêm nút 3.
fn changed() -> Spec {
    container(
        Kind::Column,
        None,
        vec![
            leaf(Kind::Button, 1),
            container(Kind::Panel, Some(2), vec![leaf(Kind::Button, 0)]),
            leaf(Kind::Button, 3),
        ],
    )
}

fn with_duplicate(mut spec: Spec) -> Spec {
    spec.kids.push(leaf(Kind::Label, 1));
    spec
}

/// Runtime, layout, chỉ mục input, bản đồ `NodeId`, số `NodeId` đã cấp.
type Snapshot = (
    String,
    String,
    Vec<WidgetId>,
    HashMap<WidgetId, NodeId>,
    u64,
);

/// Ảnh chụp mọi trạng thái quan sát được của một `UiApp` (trừ bộ đếm khung).
fn snapshot(app: &UiApp<SpecApp>) -> Snapshot {
    (
        app.runtime().fingerprint(),
        format!("{:?}", app.layout()),
        app.interactive_ids(),
        node_map(app.runtime()),
        app.runtime().node_allocs(),
    )
}

/// Khung tốt có focus (Tab) và hover, sau một lần cuộn.
fn primed() -> (UiApp<SpecApp>, FakeHost) {
    let mut app = UiApp::new(SpecApp { spec: good() });
    let mut host = FakeHost::new();
    app.handle(resized(200.0, 60.0), &mut host);
    app.handle(redraw(), &mut host);
    for state in [ButtonState::Pressed, ButtonState::Released] {
        let tab = PlatformEvent::key(
            InputKey::Named(NamedKey::Tab),
            state,
            false,
            Modifiers::default(),
        );
        app.handle(tab, &mut host);
    }
    app.handle(
        PlatformEvent::PointerMoved {
            position: Point::new(5.0, 5.0),
        },
        &mut host,
    );
    let scroll = PlatformEvent::Scroll {
        delta: ScrollDelta::Lines { x: 0.0, y: -3.0 },
        position: Point::new(5.0, 50.0),
    };
    app.handle(scroll, &mut host);
    app.handle(redraw(), &mut host);
    assert!(app.last_error().is_none(), "{:?}", app.last_error());
    assert!(app.runtime().focused().is_some(), "Tab đặt focus");
    assert!(app.runtime().hovered().is_some(), "con trỏ trên nút");
    host.take_draw();
    (app, host)
}

/// Lần dựng lỗi ở bước kiểm: không đổi gì, bộ đếm của khung đúng.
fn assert_untouched(app: &UiApp<SpecApp>, before: &Snapshot) {
    assert_eq!(&snapshot(app), before, "dựng lỗi để lại trạng thái nửa vời");
    app.runtime().check_nodes().unwrap();
    let stats = app.frame_stats();
    assert_eq!(
        (
            stats.view_calls,
            stats.rebuilds,
            stats.nodes_reconciled,
            stats.node_allocs
        ),
        (1, 0, 0, 0),
        "{stats:?}"
    );
}

#[test]
fn duplicate_key_fails_before_anything_changes() {
    let (mut app, mut host) = primed();
    let before = snapshot(&app);
    app.post(
        app.last_scope(),
        [AppMsg::Set(with_duplicate(changed()))],
        &mut host,
    );
    app.handle(redraw(), &mut host);
    assert!(
        matches!(app.last_error(), Some(UiError::Reconcile(_))),
        "{:?}",
        app.last_error()
    );
    assert_untouched(&app, &before);
    assert!(host.take_draw().is_some(), "khung tốt cuối vẫn được vẽ");
}

#[test]
fn invalid_viewport_fails_before_reconcile_is_applied() {
    for size in [
        Size::new(f32::NAN, 60.0),
        Size::new(-1.0, 60.0),
        Size::new(1.0e9, 60.0),
    ] {
        let (mut app, mut host) = primed();
        let before = snapshot(&app);
        // Cây mới hợp lệ và sẽ gỡ, đặt lại, thêm widget nếu được áp; viewport hỏng thì không được áp gì.
        app.post(app.last_scope(), [AppMsg::Set(changed())], &mut host);
        app.handle(resized(size.width, size.height), &mut host);
        app.handle(redraw(), &mut host);
        assert!(
            matches!(
                app.last_error(),
                Some(UiError::Layout(LayoutError::InvalidViewport(_)))
            ),
            "{:?}",
            app.last_error()
        );
        assert_untouched(&app, &before);
    }
}

#[test]
fn reconcile_error_wins_over_layout_error_and_changes_nothing() {
    let (mut app, mut host) = primed();
    let before = snapshot(&app);
    app.post(
        app.last_scope(),
        [AppMsg::Set(with_duplicate(changed()))],
        &mut host,
    );
    app.handle(resized(f32::NAN, 60.0), &mut host);
    app.handle(redraw(), &mut host);
    assert!(
        matches!(app.last_error(), Some(UiError::Reconcile(_))),
        "{:?}",
        app.last_error()
    );
    assert_untouched(&app, &before);
}

#[test]
fn a_failed_build_then_a_good_one_matches_the_clone_oracle() {
    let mut pair = Pair::new(good());
    pair.send(resized(200.0, 60.0), "đầu");
    pair.send(redraw(), "khung đầu");
    pair.post(AppMsg::Set(with_duplicate(changed())), "trùng khoá");
    pair.send(redraw(), "khung lỗi trùng khoá");
    pair.send(resized(-1.0, 60.0), "viewport hỏng");
    pair.post(AppMsg::Set(changed()), "cây tốt, viewport hỏng");
    pair.send(redraw(), "khung lỗi layout");
    pair.send(resized(200.0, 60.0), "viewport tốt");
    pair.send(redraw(), "khung phục hồi");
    assert!(pair.new.last_error().is_none());
    let stats = pair.new.frame_stats();
    assert_eq!((stats.rebuilds, stats.view_calls), (1, 1));
    assert!(stats.node_allocs > 0, "cây đổi: có nút mới");
}

/// Lỗi vẽ xảy ra **sau** khi khung đã chốt (hợp đồng có sẵn: danh sách rỗng, runtime mới giữ nguyên): trạng thái sau
/// đó vẫn bằng oracle và nhất quán, và khung kế tiếp (không còn canvas hỏng) vẽ lại bình thường.
#[test]
fn paint_error_after_commit_leaves_a_consistent_runtime() {
    let bad = container(
        Kind::Column,
        None,
        vec![leaf(Kind::Button, 0), leaf(Kind::BadCanvas, 1)],
    );
    let mut pair = Pair::new(good());
    pair.send(resized(200.0, 60.0), "đầu");
    pair.send(redraw(), "khung đầu");
    pair.post(AppMsg::Set(bad), "canvas hỏng");
    pair.send(redraw(), "khung lỗi vẽ");
    assert!(
        matches!(pair.new.last_error(), Some(UiError::Paint(_))),
        "{:?}",
        pair.new.last_error()
    );
    assert_eq!(
        pair.new.frame_stats().rebuilds,
        1,
        "khung đã chốt trước khi vẽ"
    );
    pair.post(AppMsg::Set(good()), "bỏ canvas hỏng");
    pair.send(redraw(), "khung sau");
    assert!(pair.new.last_error().is_none());
}

#[test]
fn frame_stats_count_view_rebuild_and_node_allocations() {
    let mut app = UiApp::new(SpecApp { spec: good() });
    let mut host = FakeHost::new();
    app.handle(resized(200.0, 60.0), &mut host);
    assert_eq!(app.frame_stats(), UiFrameStats::default(), "chưa có khung");
    app.handle(redraw(), &mut host);
    let first = app.frame_stats();
    assert_eq!((first.view_calls, first.rebuilds), (1, 1));
    assert_eq!(first.nodes_reconciled, 6);
    assert_eq!(first.node_allocs, 6, "khung đầu cấp mọi nút");
    // Khung chỉ vẽ: không dựng lại.
    app.handle(redraw(), &mut host);
    assert_eq!(app.frame_stats(), UiFrameStats::default());
    // Dựng lại với cây không đổi: không cấp nút nào.
    for _ in 0..3 {
        app.post(app.last_scope(), [AppMsg::Press], &mut host);
        app.handle(redraw(), &mut host);
        let same = app.frame_stats();
        assert_eq!(
            (
                same.view_calls,
                same.rebuilds,
                same.nodes_reconciled,
                same.node_allocs
            ),
            (1, 1, 6, 0)
        );
    }
    // Đổi cây: gỡ nút 0 và nút 0 trong ScrollView, đặt lại ScrollView (thành Panel, giữ khoá 2) và con của nó, thêm nút 3:
    // cấp = 2 (đặt lại) + 1 (thêm).
    app.post(app.last_scope(), [AppMsg::Set(changed())], &mut host);
    app.handle(redraw(), &mut host);
    let churn = app.frame_stats();
    assert_eq!(
        (churn.rebuilds, churn.nodes_reconciled, churn.node_allocs),
        (1, 5, 3)
    );
}
