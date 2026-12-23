//! Chuỗi thao tác ngẫu nhiên (seed cố định) so với một mô hình tham chiếu viết riêng: cây đệ quy `Ref`, không dùng
//! chung mã sửa cây với `DockTree`. Mỗi nút tham chiếu mang một nhãn; `Ids` kiểm nhãn ↔ id thật không đổi và id mới
//! không trùng id từng có.

use std::collections::{BTreeMap, BTreeSet};

use super::tests::{check_invariants, split};
use super::*;

#[derive(Clone, PartialEq, Debug)]
enum Ref {
    Tabs {
        label: u32,
        keys: Vec<Key>,
        active: usize,
    },
    Split {
        label: u32,
        axis: DockAxis,
        ratio: f32,
        a: Box<Ref>,
        b: Box<Ref>,
    },
}

impl Ref {
    fn spec(&self) -> DockSpec {
        match self {
            Ref::Tabs { keys, active, .. } => DockSpec::Tabs {
                panels: keys.clone(),
                active: *active,
            },
            Ref::Split {
                axis, ratio, a, b, ..
            } => split(*axis, *ratio, a.spec(), b.spec()),
        }
    }

    /// Bố cục bỏ qua tỉ lệ và nhãn: để nhận ra một lần chuyển dựng lại đúng chỗ cũ.
    fn shape(&self) -> String {
        match self {
            Ref::Tabs { keys, active, .. } => format!("{keys:?}@{active}"),
            Ref::Split { axis, a, b, .. } => format!("{axis:?}({},{})", a.shape(), b.shape()),
        }
    }

    fn depth(&self) -> usize {
        match self {
            Ref::Tabs { .. } => 1,
            Ref::Split { a, b, .. } => 1 + a.depth().max(b.depth()),
        }
    }

    fn visit<'a>(&'a self, out: &mut Vec<&'a Ref>) {
        out.push(self);
        if let Ref::Split { a, b, .. } = self {
            a.visit(out);
            b.visit(out);
        }
    }

    /// Con trước, mình sau: `f` được thay cả nút (chia bọc lấy lá cũ) mà không bị duyệt vào nút mới.
    fn visit_mut(&mut self, f: &mut impl FnMut(&mut Ref)) {
        if let Ref::Split { a, b, .. } = self {
            a.visit_mut(f);
            b.visit_mut(f);
        }
        f(self);
    }

    /// Cây sau khi bỏ `panel`; `None` nếu không còn gì.
    fn without(self, panel: &Key) -> Option<Ref> {
        match self {
            Ref::Tabs {
                label,
                mut keys,
                mut active,
            } => {
                if let Some(at) = keys.iter().position(|k| k == panel) {
                    keys.remove(at);
                    if at < active || (active == keys.len() && active > 0) {
                        active -= 1;
                    }
                }
                (!keys.is_empty()).then_some(Ref::Tabs {
                    label,
                    keys,
                    active,
                })
            }
            Ref::Split {
                label,
                axis,
                ratio,
                a,
                b,
            } => match (a.without(panel), b.without(panel)) {
                (Some(a), Some(b)) => Some(Ref::Split {
                    label,
                    axis,
                    ratio,
                    a: Box::new(a),
                    b: Box::new(b),
                }),
                (a, b) => a.or(b),
            },
        }
    }
}

#[derive(Default)]
struct Model {
    root: Option<Ref>,
    labels: u32,
}

impl Model {
    fn label(&mut self) -> u32 {
        self.labels += 1;
        self.labels
    }

    fn nodes(&self) -> Vec<&Ref> {
        let mut out = Vec::new();
        if let Some(root) = &self.root {
            root.visit(&mut out);
        }
        out
    }

    /// (nhãn nhóm, vị trí, số bảng)
    fn find(&self, panel: &Key) -> Option<(u32, usize, usize)> {
        self.nodes().into_iter().find_map(|n| match n {
            Ref::Tabs { label, keys, .. } => keys
                .iter()
                .position(|k| k == panel)
                .map(|at| (*label, at, keys.len())),
            Ref::Split { .. } => None,
        })
    }

    fn group_len(&self, wanted: u32) -> Option<usize> {
        self.nodes().into_iter().find_map(|n| match n {
            Ref::Tabs { label, keys, .. } if *label == wanted => Some(keys.len()),
            _ => None,
        })
    }

    /// Đặt `panel` (chưa có trong cây) vào đích; `group` của đích là nhãn (`None`: nhóm không tồn tại).
    fn place(&mut self, panel: Key, to: Target) -> Result<(), DockError> {
        let fresh = |m: &mut Model, panel: Key| Ref::Tabs {
            label: m.label(),
            keys: vec![panel],
            active: 0,
        };
        match to {
            Target::Group(group, index, id) => {
                let len = group
                    .and_then(|g| self.group_len(g))
                    .ok_or(DockError::UnknownGroup(id))?;
                if index > len {
                    return Err(DockError::IndexOutOfRange);
                }
                self.root.as_mut().unwrap().visit_mut(&mut |n| {
                    if let Ref::Tabs {
                        label,
                        keys,
                        active,
                    } = n
                        && Some(*label) == group
                    {
                        keys.insert(index, panel.clone());
                        *active = index;
                    }
                });
            }
            Target::Beside(group, side, id) => {
                group
                    .and_then(|g| self.group_len(g))
                    .ok_or(DockError::UnknownGroup(id))?;
                let added = fresh(self, panel);
                let split_label = self.label();
                self.root.as_mut().unwrap().visit_mut(&mut |n| {
                    if matches!(n, Ref::Tabs { label, .. } if Some(*label) == group) {
                        *n = beside(split_label, n.clone(), added.clone(), side, 0.5);
                    }
                });
            }
            Target::Edge(side) => {
                let added = fresh(self, panel);
                self.root = Some(match self.root.take() {
                    None => added,
                    Some(old) => beside(self.label(), old, added, side, 0.25),
                });
            }
        }
        if self.root.as_ref().is_some_and(|r| r.depth() > MAX_DEPTH) {
            return Err(DockError::TooDeep);
        }
        Ok(())
    }

    /// Gọi trên bản sao: khi trả `Err` hay `Ok(false)` thì bản sao bị bỏ.
    fn apply(&mut self, op: &Op) -> Result<bool, DockError> {
        match op {
            Op::Insert(panel, to) => {
                if self.find(panel).is_some() {
                    return Err(DockError::DuplicatePanel(panel.clone()));
                }
                self.place(panel.clone(), *to)?;
                Ok(true)
            }
            Op::Activate(panel) => {
                let (group, at, _) = self
                    .find(panel)
                    .ok_or(DockError::UnknownPanel(panel.clone()))?;
                let mut changed = false;
                self.root.as_mut().unwrap().visit_mut(&mut |n| {
                    if let Ref::Tabs { label, active, .. } = n
                        && *label == group
                    {
                        changed = *active != at;
                        *active = at;
                    }
                });
                Ok(changed)
            }
            Op::Close(panel) => {
                self.find(panel)
                    .ok_or(DockError::UnknownPanel(panel.clone()))?;
                self.root = self.root.take().and_then(|r| r.without(panel));
                Ok(true)
            }
            Op::Resize(split_label, value, id) => {
                let mut result = Err(DockError::UnknownSplit(*id));
                if let Some(root) = self.root.as_mut() {
                    root.visit_mut(&mut |n| {
                        if let Ref::Split { label, ratio, .. } = n
                            && Some(*label) == *split_label
                        {
                            result = if value.is_finite() {
                                let next = value.clamp(MIN_RATIO, MAX_RATIO);
                                let changed = *ratio != next;
                                *ratio = next;
                                Ok(changed)
                            } else {
                                Err(DockError::InvalidRatio)
                            };
                        }
                    });
                }
                result
            }
            Op::Move(panel, to) => {
                let (source, at, len) = self
                    .find(panel)
                    .ok_or(DockError::UnknownPanel(panel.clone()))?;
                match *to {
                    Target::Group(Some(group), index, _) if group == source => {
                        if index >= len {
                            return Err(DockError::IndexOutOfRange);
                        }
                        if index == at {
                            return Ok(false);
                        }
                    }
                    Target::Group(group, index, id) => {
                        let len = group
                            .and_then(|g| self.group_len(g))
                            .ok_or(DockError::UnknownGroup(id))?;
                        if index > len {
                            return Err(DockError::IndexOutOfRange);
                        }
                    }
                    Target::Beside(group, _, id) => {
                        group
                            .and_then(|g| self.group_len(g))
                            .ok_or(DockError::UnknownGroup(id))?;
                        if group == Some(source) && len == 1 {
                            return Ok(false);
                        }
                    }
                    Target::Edge(_) => {
                        if self.nodes().len() == 1 && len == 1 {
                            return Ok(false);
                        }
                    }
                }
                let before = self.root.as_ref().unwrap().shape();
                // Cùng nhóm: chỉ đổi chỗ trong `keys`, không gỡ nhóm.
                if let Target::Group(Some(group), index, _) = *to
                    && group == source
                {
                    self.root.as_mut().unwrap().visit_mut(&mut |n| {
                        if let Ref::Tabs {
                            label,
                            keys,
                            active,
                        } = n
                            && *label == group
                        {
                            let moved = keys.remove(at);
                            keys.insert(index, moved);
                            *active = index;
                        }
                    });
                    return Ok(true);
                }
                self.root = self.root.take().and_then(|r| r.without(panel));
                self.place(panel.clone(), *to)?;
                Ok(self.root.as_ref().unwrap().shape() != before)
            }
        }
    }
}

fn beside(label: u32, old: Ref, added: Ref, side: DockSide, share: f32) -> Ref {
    let (axis, new_first) = match side {
        DockSide::Left => (DockAxis::Horizontal, true),
        DockSide::Right => (DockAxis::Horizontal, false),
        DockSide::Top => (DockAxis::Vertical, true),
        DockSide::Bottom => (DockAxis::Vertical, false),
    };
    let (ratio, a, b) = if new_first {
        (share, added, old)
    } else {
        (1.0 - share, old, added)
    };
    Ref::Split {
        label,
        axis,
        ratio,
        a: Box::new(a),
        b: Box::new(b),
    }
}

/// Đích theo nhãn của mô hình, kèm id thật tương ứng (để so lỗi).
#[derive(Clone, Copy, Debug)]
enum Target {
    Group(Option<u32>, usize, GroupId),
    Beside(Option<u32>, DockSide, GroupId),
    Edge(DockSide),
}

impl Target {
    fn real(self) -> DockTarget {
        match self {
            Target::Group(_, index, group) => DockTarget::Group { group, index },
            Target::Beside(_, side, group) => DockTarget::Beside { group, side },
            Target::Edge(side) => DockTarget::Edge(side),
        }
    }
}

#[derive(Debug)]
enum Op {
    Insert(Key, Target),
    Activate(Key),
    Close(Key),
    Resize(Option<u32>, f32, SplitId),
    Move(Key, Target),
}

/// SplitMix64.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % n as u64) as usize
    }
}

#[derive(Default)]
struct Ids {
    groups: BTreeMap<u32, GroupId>,
    splits: BTreeMap<u32, SplitId>,
    seen_groups: BTreeSet<GroupId>,
    seen_splits: BTreeSet<SplitId>,
}

impl Ids {
    fn check(&mut self, model: &Ref, tree: &DockTree, node: DockNode) {
        match (model, node) {
            (Ref::Tabs { label, .. }, DockNode::Group(id)) => match self.groups.get(label) {
                Some(known) => assert_eq!(*known, id, "id nhóm đổi"),
                None => {
                    assert!(self.seen_groups.insert(id), "cấp lại {id:?}");
                    self.groups.insert(*label, id);
                }
            },
            (Ref::Split { label, a, b, .. }, DockNode::Split(id)) => {
                match self.splits.get(label) {
                    Some(known) => assert_eq!(*known, id, "id chia đổi"),
                    None => {
                        assert!(self.seen_splits.insert(id), "cấp lại {id:?}");
                        self.splits.insert(*label, id);
                    }
                }
                let s = *tree.split(id).unwrap();
                self.check(a, tree, s.first);
                self.check(b, tree, s.second);
            }
            other => panic!("lệch loại nút: {other:?}"),
        }
    }
}

fn random_side(rng: &mut Rng) -> DockSide {
    [
        DockSide::Left,
        DockSide::Right,
        DockSide::Top,
        DockSide::Bottom,
    ][rng.below(4)]
}

fn random_target(rng: &mut Rng, model: &Model, ids: &Ids) -> Target {
    let groups: Vec<(u32, usize)> = model
        .nodes()
        .into_iter()
        .filter_map(|n| match n {
            Ref::Tabs { label, keys, .. } => Some((*label, keys.len())),
            Ref::Split { .. } => None,
        })
        .collect();
    let (label, len, id) = if groups.is_empty() || rng.below(12) == 0 {
        (None, 0, GroupId(u64::MAX))
    } else {
        let (label, len) = groups[rng.below(groups.len())];
        (Some(label), len, ids.groups[&label])
    };
    match rng.below(5) {
        0 | 1 => Target::Group(label, rng.below(len + 2), id),
        2 | 3 => Target::Beside(label, random_side(rng), id),
        _ => Target::Edge(random_side(rng)),
    }
}

fn random_op(rng: &mut Rng, model: &Model, ids: &Ids, pool: usize) -> Op {
    let panel = Key::new(format!("p{}", rng.below(pool)));
    match rng.below(10) {
        0..=2 => Op::Insert(panel, random_target(rng, model, ids)),
        3 => Op::Activate(panel),
        4 => Op::Close(panel),
        5 => {
            let splits: Vec<u32> = model
                .nodes()
                .into_iter()
                .filter_map(|n| match n {
                    Ref::Split { label, .. } => Some(*label),
                    Ref::Tabs { .. } => None,
                })
                .collect();
            let (label, id) = if splits.is_empty() || rng.below(10) == 0 {
                (None, SplitId(u64::MAX))
            } else {
                let label = splits[rng.below(splits.len())];
                (Some(label), ids.splits[&label])
            };
            let ratio = [0.05, 0.3, 0.5, 0.95, -1.0, 2.0, f32::NAN, f32::INFINITY][rng.below(8)];
            Op::Resize(label, ratio, id)
        }
        _ => Op::Move(panel, random_target(rng, model, ids)),
    }
}

fn outcome(result: &Result<bool, DockError>) -> &'static str {
    match result {
        Ok(true) => "changed",
        Ok(false) => "unchanged",
        Err(DockError::DuplicatePanel(_)) => "duplicate",
        Err(DockError::UnknownPanel(_)) => "unknown panel",
        Err(DockError::UnknownGroup(_)) => "unknown group",
        Err(DockError::UnknownSplit(_)) => "unknown split",
        Err(DockError::IndexOutOfRange) => "index",
        Err(DockError::InvalidRatio) => "ratio",
        Err(DockError::TooDeep) => "too deep",
        Err(DockError::EmptyGroup | DockError::InvalidActive) => "spec only",
    }
}

#[test]
fn random_operations_match_the_reference_model() {
    const KINDS: [&str; 5] = ["insert", "activate", "close", "resize", "move"];
    let mut covered = BTreeSet::new();
    let mut deepest = 0;
    // (số seed, số khoá, số bước)
    for (seeds, pool, steps) in [(400, 4, 200), (200, 12, 300), (20, 60, 1500)] {
        for seed in 0..seeds {
            let mut rng = Rng(seed + pool as u64 * 1_000_003);
            let mut tree = DockTree::new([]).unwrap();
            let mut model = Model::default();
            let mut ids = Ids::default();
            for step in 0..steps {
                let op = random_op(&mut rng, &model, &ids, pool);
                let mut next = Model {
                    root: model.root.clone(),
                    labels: model.labels,
                };
                let expected = next.apply(&op);
                let before = tree.clone();
                let (kind, actual) = match &op {
                    Op::Insert(panel, to) => {
                        (0, tree.insert(panel.clone(), to.real()).map(|()| true))
                    }
                    Op::Activate(panel) => (1, tree.apply(DockAction::Activate(panel.clone()))),
                    Op::Close(panel) => (2, tree.apply(DockAction::Close(panel.clone()))),
                    Op::Resize(_, ratio, split) => (
                        3,
                        tree.apply(DockAction::Resize {
                            split: *split,
                            ratio: *ratio,
                        }),
                    ),
                    Op::Move(panel, to) => (
                        4,
                        tree.apply(DockAction::Move {
                            panel: panel.clone(),
                            to: to.real(),
                        }),
                    ),
                };
                let at = format!("seed {seed} pool {pool} bước {step}: {op:?}");
                assert_eq!(actual, expected, "{at}");
                covered.insert((KINDS[kind], outcome(&actual)));
                if actual == Ok(true) {
                    model = next;
                } else {
                    assert_eq!(tree, before, "không đổi mà cây khác, {at}");
                }
                check_invariants(&tree);
                assert_eq!(
                    tree.to_spec(),
                    model.root.as_ref().map_or(DockSpec::Empty, Ref::spec),
                    "{at}"
                );
                if let (Some(root), Some(node)) = (&model.root, tree.root()) {
                    ids.check(root, &tree, node);
                    deepest = deepest.max(root.depth());
                }
                if step % 64 == 0 {
                    let loaded = DockTree::from_spec(tree.to_spec()).unwrap();
                    check_invariants(&loaded);
                    assert_eq!(loaded.to_spec(), tree.to_spec(), "{at}");
                }
            }
        }
    }
    // Chống test rỗng: mọi kết cục có thể đạt của mỗi thao tác đều đã xảy ra.
    let reachable = [
        ("insert", "changed"),
        ("insert", "duplicate"),
        ("insert", "unknown group"),
        ("insert", "index"),
        ("activate", "changed"),
        ("activate", "unchanged"),
        ("activate", "unknown panel"),
        ("close", "changed"),
        ("close", "unknown panel"),
        ("resize", "changed"),
        ("resize", "unchanged"),
        ("resize", "unknown split"),
        ("resize", "ratio"),
        ("move", "changed"),
        ("move", "unchanged"),
        ("move", "unknown panel"),
        ("move", "unknown group"),
        ("move", "index"),
    ];
    for want in reachable {
        assert!(
            covered.contains(&want),
            "chưa gặp {want:?} (sâu nhất {deepest})"
        );
    }
    assert!(deepest >= 8, "cây ngẫu nhiên quá nông: {deepest}");
}
