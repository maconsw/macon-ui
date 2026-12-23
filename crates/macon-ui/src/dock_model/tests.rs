use std::collections::BTreeSet;

use super::*;

fn key(name: &str) -> Key {
    Key::new(name)
}

fn keys(names: &[&str]) -> Vec<Key> {
    names.iter().map(|n| key(n)).collect()
}

fn tabs(names: &[&str], active: usize) -> DockSpec {
    DockSpec::Tabs {
        panels: keys(names),
        active,
    }
}

pub(super) fn split(axis: DockAxis, ratio: f32, first: DockSpec, second: DockSpec) -> DockSpec {
    DockSpec::Split {
        axis,
        ratio,
        first: Box::new(first),
        second: Box::new(second),
    }
}

fn tree(spec: DockSpec) -> DockTree {
    let tree = DockTree::from_spec(spec).expect("spec hợp lệ");
    check_invariants(&tree);
    tree
}

fn group_of(tree: &DockTree, name: &str) -> GroupId {
    tree.group_of(&key(name)).expect("bảng có trong cây")
}

fn root_split(tree: &DockTree) -> SplitId {
    match tree.root() {
        Some(DockNode::Split(id)) => id,
        other => panic!("gốc không phải chia: {other:?}"),
    }
}

fn mv(panel: &str, to: DockTarget) -> DockAction {
    DockAction::Move {
        panel: key(panel),
        to,
    }
}

/// Đi từ gốc bằng ngăn xếp: bảng phẳng không có mục mồ côi, không nút nào dùng hai lần, và mọi bất biến đúng.
pub(super) fn check_invariants(tree: &DockTree) {
    let mut groups = BTreeSet::new();
    let mut splits = BTreeSet::new();
    let mut panels = BTreeSet::new();
    let mut stack: Vec<(DockNode, usize)> = tree.root.into_iter().map(|n| (n, 1)).collect();
    while let Some((node, depth)) = stack.pop() {
        assert!(depth <= MAX_DEPTH, "sâu {depth}");
        match node {
            DockNode::Group(id) => {
                assert!(groups.insert(id), "{id:?} dùng hai lần");
                let group = tree.group(id).expect("nhóm có trong bảng");
                assert!(!group.panels.is_empty(), "nhóm rỗng {id:?}");
                assert!(group.active < group.panels.len(), "tab chọn sai {id:?}");
                for panel in &group.panels {
                    assert!(panels.insert(panel.clone()), "trùng khoá {panel:?}");
                }
            }
            DockNode::Split(id) => {
                assert!(splits.insert(id), "{id:?} dùng hai lần");
                let s = tree.splits[&id];
                assert!(
                    (MIN_RATIO..=MAX_RATIO).contains(&s.ratio),
                    "tỉ lệ {}",
                    s.ratio
                );
                stack.push((s.first, depth + 1));
                stack.push((s.second, depth + 1));
            }
        }
    }
    assert!(groups.iter().eq(tree.groups.keys()), "nhóm mồ côi");
    assert!(splits.iter().eq(tree.splits.keys()), "chia mồ côi");
    assert!(groups.iter().all(|id| id.0 < tree.next_group));
    assert!(splits.iter().all(|id| id.0 < tree.next_split));
}

/// Thao tác phải trả đúng lỗi và không đổi cây (kể cả bộ đếm id).
fn assert_rejected(tree: &mut DockTree, action: DockAction, error: DockError) {
    let before = tree.clone();
    assert_eq!(tree.apply(action.clone()), Err(error), "{action:?}");
    assert_eq!(*tree, before, "{action:?} đã đổi cây");
}

#[test]
fn new_makes_one_group_with_the_first_panel_active() {
    let t = DockTree::new(keys(&["a", "b"])).unwrap();
    check_invariants(&t);
    assert_eq!(t.to_spec(), tabs(&["a", "b"], 0));
    assert_eq!(t.group_of(&key("b")), t.group_of(&key("a")));
    assert_eq!(t.group_of(&key("z")), None);
}

#[test]
fn new_without_panels_is_empty_and_duplicates_are_rejected() {
    let t = DockTree::new([]).unwrap();
    check_invariants(&t);
    assert_eq!(t.root(), None);
    assert_eq!(t.to_spec(), DockSpec::Empty);
    assert_eq!(
        DockTree::new(keys(&["a", "a"])),
        Err(DockError::DuplicatePanel(key("a")))
    );
}

#[test]
fn insert_into_a_group_places_and_selects_the_panel() {
    let mut t = DockTree::new(keys(&["a", "b"])).unwrap();
    let g = group_of(&t, "a");
    t.insert(key("c"), DockTarget::Group { group: g, index: 1 })
        .unwrap();
    check_invariants(&t);
    assert_eq!(t.to_spec(), tabs(&["a", "c", "b"], 1));
}

#[test]
fn insert_on_an_empty_tree_needs_an_edge() {
    let mut t = DockTree::new([]).unwrap();
    let missing = GroupId(0);
    let before = t.clone();
    assert_eq!(
        t.insert(
            key("a"),
            DockTarget::Group {
                group: missing,
                index: 0
            }
        ),
        Err(DockError::UnknownGroup(missing))
    );
    assert_eq!(t, before);
    t.insert(key("a"), DockTarget::Edge(DockSide::Right))
        .unwrap();
    check_invariants(&t);
    assert_eq!(t.to_spec(), tabs(&["a"], 0));
}

#[test]
fn beside_splits_in_half_on_each_side() {
    use DockAxis::{Horizontal, Vertical};
    let cases = [
        (DockSide::Left, Horizontal, true),
        (DockSide::Right, Horizontal, false),
        (DockSide::Top, Vertical, true),
        (DockSide::Bottom, Vertical, false),
    ];
    for (side, axis, new_first) in cases {
        let mut t = DockTree::new(keys(&["a"])).unwrap();
        let g = group_of(&t, "a");
        t.insert(key("b"), DockTarget::Beside { group: g, side })
            .unwrap();
        check_invariants(&t);
        let (a, b) = (tabs(&["a"], 0), tabs(&["b"], 0));
        let (first, second) = if new_first { (b, a) } else { (a, b) };
        assert_eq!(t.to_spec(), split(axis, 0.5, first, second), "{side:?}");
        assert_eq!(group_of(&t, "a"), g, "{side:?}");
    }
}

#[test]
fn an_edge_drop_gives_the_new_pane_a_quarter() {
    use DockAxis::{Horizontal, Vertical};
    let cases = [
        (DockSide::Left, Horizontal, 0.25, true),
        (DockSide::Right, Horizontal, 0.75, false),
        (DockSide::Top, Vertical, 0.25, true),
        (DockSide::Bottom, Vertical, 0.75, false),
    ];
    for (side, axis, ratio, new_first) in cases {
        let old = split(Horizontal, 0.4, tabs(&["a"], 0), tabs(&["b"], 0));
        let mut t = tree(old.clone());
        t.insert(key("c"), DockTarget::Edge(side)).unwrap();
        check_invariants(&t);
        let c = tabs(&["c"], 0);
        let (first, second) = if new_first { (c, old) } else { (old, c) };
        assert_eq!(t.to_spec(), split(axis, ratio, first, second), "{side:?}");
    }
}

#[test]
fn insert_rejects_a_panel_already_in_the_tree() {
    let mut t = DockTree::new(keys(&["a"])).unwrap();
    let before = t.clone();
    assert_eq!(
        t.insert(key("a"), DockTarget::Edge(DockSide::Left)),
        Err(DockError::DuplicatePanel(key("a")))
    );
    assert_eq!(t, before);
}

#[test]
fn activate_reports_whether_it_changed() {
    let mut t = DockTree::new(keys(&["a", "b"])).unwrap();
    assert_eq!(t.apply(DockAction::Activate(key("a"))), Ok(false));
    assert_eq!(t.apply(DockAction::Activate(key("b"))), Ok(true));
    assert_eq!(t.to_spec(), tabs(&["a", "b"], 1));
    assert_rejected(
        &mut t,
        DockAction::Activate(key("z")),
        DockError::UnknownPanel(key("z")),
    );
}

#[test]
fn closing_keeps_or_moves_the_selection() {
    // (chọn, đóng, còn lại, chọn sau đó)
    let cases: [(usize, &str, &[&str], usize); 5] = [
        (1, "b", &["a", "c"], 1),
        (2, "c", &["a", "b"], 1),
        (0, "a", &["b", "c"], 0),
        (2, "a", &["b", "c"], 1),
        (0, "c", &["a", "b"], 0),
    ];
    for (active, closed, rest, after) in cases {
        let mut t = tree(tabs(&["a", "b", "c"], active));
        assert_eq!(t.apply(DockAction::Close(key(closed))), Ok(true));
        check_invariants(&t);
        assert_eq!(
            t.to_spec(),
            tabs(rest, after),
            "đóng {closed} khi chọn {active}"
        );
    }
}

#[test]
fn closing_the_last_panel_of_a_group_gives_its_place_to_the_sibling() {
    let inner = split(DockAxis::Vertical, 0.3, tabs(&["b"], 0), tabs(&["c"], 0));
    let mut t = tree(split(
        DockAxis::Horizontal,
        0.6,
        tabs(&["a"], 0),
        inner.clone(),
    ));
    let (b, c) = (group_of(&t, "b"), group_of(&t, "c"));
    assert_eq!(t.apply(DockAction::Close(key("a"))), Ok(true));
    check_invariants(&t);
    assert_eq!(t.to_spec(), inner);
    assert_eq!((group_of(&t, "b"), group_of(&t, "c")), (b, c));
    assert_eq!(t.apply(DockAction::Close(key("b"))), Ok(true));
    assert_eq!(t.apply(DockAction::Close(key("c"))), Ok(true));
    check_invariants(&t);
    assert_eq!(t.to_spec(), DockSpec::Empty);
    assert_rejected(
        &mut t,
        DockAction::Close(key("c")),
        DockError::UnknownPanel(key("c")),
    );
}

#[test]
fn resize_clamps_finite_ratios_and_rejects_the_rest() {
    let mut t = tree(split(
        DockAxis::Horizontal,
        0.5,
        tabs(&["a"], 0),
        tabs(&["b"], 0),
    ));
    let s = root_split(&t);
    let resize = |ratio| DockAction::Resize { split: s, ratio };
    for (asked, stored) in [(0.3, 0.3), (-4.0, MIN_RATIO), (7.0, MAX_RATIO)] {
        assert_eq!(t.apply(resize(asked)), Ok(true));
        assert_eq!(t.split(s).map(|s| s.ratio), Some(stored));
    }
    assert_eq!(t.apply(resize(2.0)), Ok(false));
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let before = t.clone();
        assert_eq!(t.apply(resize(bad)), Err(DockError::InvalidRatio));
        assert_eq!(t, before);
    }
    let missing = SplitId(99);
    assert_rejected(
        &mut t,
        DockAction::Resize {
            split: missing,
            ratio: 0.5,
        },
        DockError::UnknownSplit(missing),
    );
}

#[test]
fn move_within_a_group_uses_the_final_index() {
    let mut t = tree(tabs(&["a", "b", "c"], 0));
    let g = group_of(&t, "a");
    let to = |index| DockTarget::Group { group: g, index };
    assert_eq!(t.apply(mv("b", to(1))), Ok(false), "đúng chỗ cũ");
    assert_eq!(t.to_spec(), tabs(&["a", "b", "c"], 0));
    assert_eq!(t.apply(mv("a", to(2))), Ok(true));
    assert_eq!(t.to_spec(), tabs(&["b", "c", "a"], 2));
    assert_rejected(&mut t, mv("a", to(3)), DockError::IndexOutOfRange);
}

#[test]
fn move_to_another_group_selects_it_there_and_keeps_the_source_selection() {
    let mut t = tree(split(
        DockAxis::Horizontal,
        0.5,
        tabs(&["a", "b", "c"], 2),
        tabs(&["d"], 0),
    ));
    let (left, right) = (group_of(&t, "a"), group_of(&t, "d"));
    assert_eq!(
        t.apply(mv(
            "a",
            DockTarget::Group {
                group: right,
                index: 1
            }
        )),
        Ok(true)
    );
    check_invariants(&t);
    assert_eq!(
        t.to_spec(),
        split(
            DockAxis::Horizontal,
            0.5,
            tabs(&["b", "c"], 1),
            tabs(&["d", "a"], 1)
        )
    );
    assert_eq!((group_of(&t, "b"), group_of(&t, "a")), (left, right));
    assert_rejected(
        &mut t,
        mv(
            "b",
            DockTarget::Group {
                group: right,
                index: 3,
            },
        ),
        DockError::IndexOutOfRange,
    );
    assert_rejected(
        &mut t,
        mv("z", DockTarget::Edge(DockSide::Left)),
        DockError::UnknownPanel(key("z")),
    );
    let missing = GroupId(99);
    assert_rejected(
        &mut t,
        mv(
            "b",
            DockTarget::Beside {
                group: missing,
                side: DockSide::Left,
            },
        ),
        DockError::UnknownGroup(missing),
    );
}

#[test]
fn a_move_that_recreates_the_same_layout_changes_nothing() {
    let mut t = tree(split(
        DockAxis::Horizontal,
        0.7,
        tabs(&["a"], 0),
        tabs(&["b", "c"], 0),
    ));
    let (a, bc) = (group_of(&t, "a"), group_of(&t, "b"));
    let noops = [
        mv(
            "a",
            DockTarget::Beside {
                group: a,
                side: DockSide::Top,
            },
        ),
        mv(
            "a",
            DockTarget::Beside {
                group: bc,
                side: DockSide::Left,
            },
        ),
        mv("a", DockTarget::Edge(DockSide::Left)),
    ];
    for action in noops {
        let before = t.clone();
        assert_eq!(t.apply(action.clone()), Ok(false), "{action:?}");
        assert_eq!(t, before, "{action:?}");
    }
    let mut single = tree(tabs(&["a"], 0));
    let before = single.clone();
    assert_eq!(
        single.apply(mv("a", DockTarget::Edge(DockSide::Top))),
        Ok(false)
    );
    assert_eq!(single, before);
    // Sang phía kia thì đổi thật.
    assert_eq!(
        t.apply(mv(
            "a",
            DockTarget::Beside {
                group: bc,
                side: DockSide::Right
            }
        )),
        Ok(true)
    );
    assert_eq!(
        t.to_spec(),
        split(
            DockAxis::Horizontal,
            0.5,
            tabs(&["b", "c"], 0),
            tabs(&["a"], 0)
        )
    );
}

#[test]
fn a_panel_can_split_off_its_own_group() {
    let mut t = tree(tabs(&["a", "b"], 0));
    let g = group_of(&t, "a");
    assert_eq!(
        t.apply(mv(
            "b",
            DockTarget::Beside {
                group: g,
                side: DockSide::Bottom
            }
        )),
        Ok(true)
    );
    check_invariants(&t);
    assert_eq!(
        t.to_spec(),
        split(DockAxis::Vertical, 0.5, tabs(&["a"], 0), tabs(&["b"], 0))
    );
    assert_eq!(group_of(&t, "a"), g);
    assert_ne!(group_of(&t, "b"), g);
}

#[test]
fn depth_is_limited_to_max_depth() {
    let mut t = DockTree::new(keys(&["p0"])).unwrap();
    for i in 1..MAX_DEPTH {
        let deepest = group_of(&t, &format!("p{}", i - 1));
        let to = DockTarget::Beside {
            group: deepest,
            side: DockSide::Right,
        };
        t.insert(key(&format!("p{i}")), to).unwrap();
    }
    check_invariants(&t);
    let deepest = group_of(&t, &format!("p{}", MAX_DEPTH - 1));
    let to = DockTarget::Beside {
        group: deepest,
        side: DockSide::Right,
    };
    let before = t.clone();
    assert_eq!(t.insert(key("extra"), to), Err(DockError::TooDeep));
    assert_eq!(
        t.insert(key("extra"), DockTarget::Edge(DockSide::Top)),
        Err(DockError::TooDeep)
    );
    assert_eq!(t, before);
    // Bảng để lại nhóm của nó phía sau: chuyển tới lá sâu nhất thì thêm một tầng.
    let top = DockTarget::Group {
        group: group_of(&t, "p0"),
        index: 1,
    };
    t.insert(key("q"), top).unwrap();
    assert_rejected(&mut t, mv("q", to), DockError::TooDeep);
    // Còn `p0` một mình thì gỡ nó làm cả chuỗi nông đi một tầng, nên cùng đích đó lại được.
    let mut shorter = t.clone();
    assert_eq!(shorter.apply(DockAction::Close(key("q"))), Ok(true));
    assert_eq!(shorter.apply(mv("p0", to)), Ok(true));
    check_invariants(&shorter);
    // Gỡ chính lá sâu nhất trước khi chia lại thì độ sâu không tăng: phải được.
    let parent_leaf = group_of(&t, &format!("p{}", MAX_DEPTH - 2));
    let last = format!("p{}", MAX_DEPTH - 1);
    assert_eq!(
        t.apply(mv(
            &last,
            DockTarget::Beside {
                group: parent_leaf,
                side: DockSide::Bottom
            }
        )),
        Ok(true)
    );
    check_invariants(&t);
    // Đúng MAX_DEPTH tầng thì nạp lại được.
    assert_eq!(
        DockTree::from_spec(t.to_spec()).map(|t2| t2.to_spec()),
        Ok(t.to_spec())
    );
}

#[test]
fn a_spec_round_trip_keeps_the_layout() {
    let spec = split(
        DockAxis::Vertical,
        0.8,
        split(
            DockAxis::Horizontal,
            0.2,
            tabs(&["a", "b"], 1),
            tabs(&["c"], 0),
        ),
        tabs(&["d", "e", "f"], 2),
    );
    assert_eq!(tree(spec.clone()).to_spec(), spec);
    assert_eq!(tree(DockSpec::Empty).to_spec(), DockSpec::Empty);
}

#[test]
fn broken_specs_are_rejected() {
    let ok = || tabs(&["a"], 0);
    let other = || tabs(&["b"], 0);
    let h = DockAxis::Horizontal;
    let dup = || DockError::DuplicatePanel(key("a"));
    let cases = [
        (tabs(&[], 0), DockError::EmptyGroup),
        (tabs(&["a"], 1), DockError::InvalidActive),
        (tabs(&["a", "a"], 0), dup()),
        (split(h, 0.5, ok(), ok()), dup()),
        (split(h, 0.5, DockSpec::Empty, ok()), DockError::EmptyGroup),
        (split(h, 0.5, ok(), DockSpec::Empty), DockError::EmptyGroup),
        (split(h, f32::NAN, ok(), other()), DockError::InvalidRatio),
        (
            split(h, f32::INFINITY, ok(), other()),
            DockError::InvalidRatio,
        ),
        (split(h, 0.04, ok(), other()), DockError::InvalidRatio),
        (split(h, 0.96, ok(), other()), DockError::InvalidRatio),
    ];
    for (spec, error) in cases {
        assert_eq!(DockTree::from_spec(spec.clone()), Err(error), "{spec:?}");
    }
}

#[test]
fn a_very_deep_spec_is_rejected_without_overflowing_the_stack() {
    for left in [true, false] {
        let mut spec = tabs(&["leaf"], 0);
        for i in 0..200_000 {
            let side = tabs(&[&format!("p{i}")], 0);
            let (first, second) = if left { (spec, side) } else { (side, spec) };
            spec = split(DockAxis::Horizontal, 0.5, first, second);
        }
        assert_eq!(DockTree::from_spec(spec), Err(DockError::TooDeep));
    }
}
