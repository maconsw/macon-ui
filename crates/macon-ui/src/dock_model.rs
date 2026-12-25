//! Mô hình thuần của dock (U-DOCK bước D0): cây khung chia mà mỗi lá là một nhóm tab, sửa bằng lệnh.
//!
//! Cây lưu PHẲNG: nhóm và chia nằm trong hai bảng, trỏ nhau bằng `GroupId`/`SplitId`, nên mọi phép duyệt là vòng lặp,
//! không đệ quy theo dữ liệu nạp vào. Không phụ thuộc widget, `Msg` hay engine; chỉ dùng [`Key`] và [`SplitAxis`]. App dùng các kiểu này qua
//! [`crate::widgets::dock`].
//!
//! Bất biến sau mọi thao tác: mỗi khoá đúng một lần; không nhóm rỗng (cây rỗng là không có nút nào); tỉ lệ hữu hạn trong
//! `[MIN_RATIO, MAX_RATIO]`; tab chọn hợp lệ; sâu không quá [`MAX_DEPTH`]. Thao tác trả `Err` không đổi cây. Id của nhóm
//! và chia không bị thao tác đụng tới thì giữ nguyên, và không bao giờ được cấp lại trong một cây.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::id::Key;
use crate::layout_types::SplitAxis;

/// Số tầng tối đa, tính số nút từ gốc tới lá (cây một nhóm là 1 tầng).
pub(crate) const MAX_DEPTH: usize = 32;
pub(crate) const MIN_RATIO: f32 = 0.05;
pub(crate) const MAX_RATIO: f32 = 0.95;
/// Phần của ô mới khi thả vào mép ngoài của dock.
const EDGE_SHARE: f32 = 0.25;

/// Experimental: The id of a tab group in a [`DockTree`]; never reissued within that tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GroupId(u64);

impl GroupId {
    /// Số của id, để làm khoá widget.
    pub(crate) fn number(self) -> u64 {
        self.0
    }
}

/// Experimental: The id of a split in a [`DockTree`]; never reissued within that tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SplitId(u64);

impl SplitId {
    /// Số của id, để làm khoá widget.
    pub(crate) fn number(self) -> u64 {
        self.0
    }
}

/// Experimental: A side of a group or of the whole dock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockSide {
    /// The left side.
    Left,
    /// The right side.
    Right,
    /// The top.
    Top,
    /// The bottom.
    Bottom,
}

/// Experimental: Where to place a panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum DockTarget {
    /// Into group `group`; `index` is the panel's position in the group AFTER the operation.
    Group {
        /// The destination group.
        group: GroupId,
        /// The position in the group after the operation.
        index: usize,
    },
    /// Splits group `group` in two, with the panel on side `side`.
    Beside {
        /// The group being split.
        group: GroupId,
        /// The panel's side.
        side: DockSide,
    },
    /// The outer edge of the whole dock. On an empty tree: creates the first group.
    Edge(DockSide),
}

/// Experimental: A tree edit command. The widget emits it; the app calls [`DockTree::apply`], or ignores it to refuse.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum DockAction {
    /// Selects a panel in its group.
    Activate(Key),
    /// Closes a panel. A group with no panels left is removed and the neighboring pane takes its place.
    Close(Key),
    /// Changes the ratio of a split.
    Resize {
        /// The split being changed.
        split: SplitId,
        /// The first pane's share; a finite number outside `[0.05, 0.95]` is clamped.
        ratio: f32,
    },
    /// Moves a panel elsewhere and selects it.
    Move {
        /// The panel being moved.
        panel: Key,
        /// The new place.
        to: DockTarget,
    },
}

/// Experimental: Why an operation or a [`DockSpec`] was rejected. The tree is unchanged on error.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum DockError {
    /// The key is already in the tree, or repeated in the loaded data.
    DuplicatePanel(Key),
    /// No such panel.
    UnknownPanel(Key),
    /// No such group.
    UnknownGroup(GroupId),
    /// No such split.
    UnknownSplit(SplitId),
    /// Position outside the destination group.
    IndexOutOfRange,
    /// The ratio is not finite, or (in a spec) outside `[0.05, 0.95]`.
    InvalidRatio,
    /// The spec has a group with no panels, or `Empty` as a child of a split.
    EmptyGroup,
    /// The spec selects a tab that does not exist.
    InvalidActive,
    /// The tree is more than 32 levels deep.
    TooDeep,
}

impl fmt::Display for DockError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicatePanel(key) => {
                write!(f, "panel {:?} is already in the dock", key.as_str())
            }
            Self::UnknownPanel(key) => write!(f, "the dock has no panel {:?}", key.as_str()),
            Self::UnknownGroup(id) => write!(f, "the dock has no group {}", id.0),
            Self::UnknownSplit(id) => write!(f, "the dock has no split {}", id.0),
            Self::IndexOutOfRange => f.write_str("index is outside the target group"),
            Self::InvalidRatio => f.write_str("invalid split ratio"),
            Self::EmptyGroup => f.write_str("the layout has a group with no panels"),
            Self::InvalidActive => f.write_str("the layout selects a tab that does not exist"),
            Self::TooDeep => write!(f, "the dock is deeper than {MAX_DEPTH} levels"),
        }
    }
}

impl std::error::Error for DockError {}

/// Experimental: Bare data for the app to store a layout itself. This type's `clone`, `==`, `Debug` and `drop` recurse
/// by depth (derived code); only [`DockTree::from_spec`] guarantees it can cope with an arbitrarily deep spec.
#[derive(Debug, Clone, PartialEq)]
pub enum DockSpec {
    /// No panels; only valid at the root.
    Empty,
    /// A tab group.
    Tabs {
        /// The panels in tab order.
        panels: Vec<Key>,
        /// The position of the selected tab.
        active: usize,
    },
    /// Two panes side by side.
    Split {
        /// The arrangement direction.
        axis: SplitAxis,
        /// The first pane's share, within `[0.05, 0.95]`.
        ratio: f32,
        /// The left or top pane.
        first: Box<DockSpec>,
        /// The right or bottom pane.
        second: Box<DockSpec>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DockNode {
    Group(GroupId),
    Split(SplitId),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DockGroup {
    pub(crate) panels: Vec<Key>,
    pub(crate) active: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct DockSplit {
    pub(crate) axis: SplitAxis,
    pub(crate) ratio: f32,
    pub(crate) first: DockNode,
    pub(crate) second: DockNode,
}

/// Experimental: The layout of a dock, kept by the app: nested split frames, each pane a tab group.
///
/// `==` compares ids and id counters too; to compare layouts compare `to_spec()`.
#[derive(Debug, Clone, PartialEq)]
pub struct DockTree {
    root: Option<DockNode>,
    groups: BTreeMap<GroupId, DockGroup>,
    splits: BTreeMap<SplitId, DockSplit>,
    next_group: u64,
    next_split: u64,
}

impl DockTree {
    /// Experimental: A group containing `panels` in order, with the first panel selected; with no panels the tree is
    /// empty. A repeated key returns [`DockError::DuplicatePanel`].
    pub fn new(panels: impl IntoIterator<Item = Key>) -> Result<Self, DockError> {
        let panels: Vec<Key> = panels.into_iter().collect();
        if panels.is_empty() {
            return Ok(Self::empty());
        }
        Self::from_spec(DockSpec::Tabs { panels, active: 0 })
    }

    fn empty() -> Self {
        Self {
            root: None,
            groups: BTreeMap::new(),
            splits: BTreeMap::new(),
            next_group: 0,
            next_split: 0,
        }
    }

    pub(crate) fn root(&self) -> Option<DockNode> {
        self.root
    }

    pub(crate) fn group(&self, id: GroupId) -> Option<&DockGroup> {
        self.groups.get(&id)
    }

    pub(crate) fn split(&self, id: SplitId) -> Option<&DockSplit> {
        self.splits.get(&id)
    }

    /// Experimental: The group containing `panel`.
    #[must_use]
    pub fn group_of(&self, panel: &Key) -> Option<GroupId> {
        self.groups
            .iter()
            .find(|(_, group)| group.panels.contains(panel))
            .map(|(id, _)| *id)
    }

    /// Experimental: Adds a new panel at `to` and selects it.
    pub fn insert(&mut self, panel: Key, to: DockTarget) -> Result<(), DockError> {
        if self.group_of(&panel).is_some() {
            return Err(DockError::DuplicatePanel(panel));
        }
        let mut next = self.clone();
        next.place(panel, to)?;
        *self = next;
        Ok(())
    }

    /// Experimental: Performs a command. `Ok(true)`: the tree changed.
    pub fn apply(&mut self, action: DockAction) -> Result<bool, DockError> {
        match action {
            DockAction::Activate(panel) => {
                let (id, at) = self.locate(&panel)?;
                let group = self.group_mut(id)?;
                let changed = group.active != at;
                group.active = at;
                Ok(changed)
            }
            DockAction::Close(panel) => {
                let (id, at) = self.locate(&panel)?;
                self.remove(id, at)?;
                Ok(true)
            }
            DockAction::Resize { split, ratio } => {
                let split = self
                    .splits
                    .get_mut(&split)
                    .ok_or(DockError::UnknownSplit(split))?;
                if !ratio.is_finite() {
                    return Err(DockError::InvalidRatio);
                }
                let ratio = ratio.clamp(MIN_RATIO, MAX_RATIO);
                let changed = split.ratio != ratio;
                split.ratio = ratio;
                Ok(changed)
            }
            DockAction::Move { panel, to } => self.move_panel(panel, to),
        }
    }

    /// Experimental: The layout as bare data for saving (no ids).
    #[must_use]
    pub fn to_spec(&self) -> DockSpec {
        enum Step {
            Enter(DockNode),
            Join(DockSplit),
        }
        let mut steps: Vec<Step> = self.root.into_iter().map(Step::Enter).collect();
        let mut built = Vec::new();
        while let Some(step) = steps.pop() {
            match step {
                Step::Enter(DockNode::Group(id)) => {
                    let group = &self.groups[&id];
                    built.push(DockSpec::Tabs {
                        panels: group.panels.clone(),
                        active: group.active,
                    });
                }
                Step::Enter(DockNode::Split(id)) => {
                    let split = self.splits[&id];
                    steps.push(Step::Join(split));
                    steps.push(Step::Enter(split.second));
                    steps.push(Step::Enter(split.first));
                }
                Step::Join(split) => {
                    // Hai con vừa được dựng: con đầu trước, con sau ở đỉnh.
                    let second = built.pop().unwrap_or(DockSpec::Empty);
                    let first = built.pop().unwrap_or(DockSpec::Empty);
                    built.push(DockSpec::Split {
                        axis: split.axis,
                        ratio: split.ratio,
                        first: Box::new(first),
                        second: Box::new(second),
                    });
                }
            }
        }
        built.pop().unwrap_or(DockSpec::Empty)
    }

    /// Experimental: Rebuilds a tree from saved data, with new ids. Checks all invariants; an arbitrarily deep spec
    /// does not overflow the stack.
    ///
    /// Group and split ids restart from 0 in each new tree, and the `Dock` widget takes keys from ids. If the app
    /// replaces the whole tree (loading a layout, resetting) while the user is dragging a divider, the drag may move to
    /// another split on the same axis.
    pub fn from_spec(spec: DockSpec) -> Result<Self, DockError> {
        if spec == DockSpec::Empty {
            return Ok(Self::empty());
        }
        let mut pending = vec![Pending {
            spec,
            parent: None,
            depth: 1,
        }];
        let built = Self::build(&mut pending);
        // Khi lỗi, tháo phần còn lại bằng vòng lặp: để `drop` tự động chạy trên spec sâu thì đệ quy.
        while let Some(Pending { spec, .. }) = pending.pop() {
            if let DockSpec::Split { first, second, .. } = spec {
                for spec in [*first, *second] {
                    pending.push(Pending {
                        spec,
                        parent: None,
                        depth: 0,
                    });
                }
            }
        }
        built
    }

    fn build(pending: &mut Vec<Pending>) -> Result<Self, DockError> {
        let mut tree = Self::empty();
        let mut seen = BTreeSet::new();
        while let Some(Pending {
            spec,
            parent,
            depth,
        }) = pending.pop()
        {
            let node = match spec {
                DockSpec::Empty => return Err(DockError::EmptyGroup),
                DockSpec::Tabs { panels, active } => {
                    if depth > MAX_DEPTH {
                        return Err(DockError::TooDeep);
                    }
                    if panels.is_empty() {
                        return Err(DockError::EmptyGroup);
                    }
                    if active >= panels.len() {
                        return Err(DockError::InvalidActive);
                    }
                    if let Some(twice) = panels.iter().find(|p| !seen.insert((*p).clone())) {
                        return Err(DockError::DuplicatePanel(twice.clone()));
                    }
                    DockNode::Group(tree.add_group(DockGroup { panels, active }))
                }
                DockSpec::Split {
                    axis,
                    ratio,
                    first,
                    second,
                } => {
                    let id = tree.new_split_id();
                    // Chuyển con ra `pending` TRƯỚC mọi kiểm tra, để đường lỗi tháo được chúng. Con đầu lấy ra trước.
                    for (spec, second) in [(*second, true), (*first, false)] {
                        pending.push(Pending {
                            spec,
                            parent: Some((id, second)),
                            depth: depth + 1,
                        });
                    }
                    if depth > MAX_DEPTH {
                        return Err(DockError::TooDeep);
                    }
                    if !(MIN_RATIO..=MAX_RATIO).contains(&ratio) {
                        return Err(DockError::InvalidRatio);
                    }
                    // Hai con tạm; mỗi con được ghi đè khi tới lượt, hoặc cả cây bị bỏ vì lỗi.
                    let unset = DockNode::Split(id);
                    tree.splits.insert(
                        id,
                        DockSplit {
                            axis,
                            ratio,
                            first: unset,
                            second: unset,
                        },
                    );
                    DockNode::Split(id)
                }
            };
            match parent {
                None => tree.root = Some(node),
                Some((id, second)) => {
                    let split = tree
                        .splits
                        .get_mut(&id)
                        .ok_or(DockError::UnknownSplit(id))?;
                    if second {
                        split.second = node;
                    } else {
                        split.first = node;
                    }
                }
            }
        }
        Ok(tree)
    }

    fn add_group(&mut self, group: DockGroup) -> GroupId {
        let id = GroupId(self.next_group);
        self.next_group += 1;
        self.groups.insert(id, group);
        id
    }

    fn new_split_id(&mut self) -> SplitId {
        let id = SplitId(self.next_split);
        self.next_split += 1;
        id
    }

    fn group_mut(&mut self, id: GroupId) -> Result<&mut DockGroup, DockError> {
        self.groups.get_mut(&id).ok_or(DockError::UnknownGroup(id))
    }

    /// Nhóm chứa `panel` và vị trí của nó trong nhóm.
    fn locate(&self, panel: &Key) -> Result<(GroupId, usize), DockError> {
        self.groups
            .iter()
            .find_map(|(id, group)| {
                let at = group.panels.iter().position(|p| p == panel)?;
                Some((*id, at))
            })
            .ok_or_else(|| DockError::UnknownPanel(panel.clone()))
    }

    /// Đổi chỗ đang trỏ tới `old` (gốc hoặc một con) thành `new`.
    fn replace(&mut self, old: DockNode, new: Option<DockNode>) {
        if self.root == Some(old) {
            self.root = new;
            return;
        }
        let Some(new) = new else { return };
        for split in self.splits.values_mut() {
            if split.first == old {
                split.first = new;
            } else if split.second == old {
                split.second = new;
            }
        }
    }

    /// Bỏ bảng ở vị trí `at`; nhóm hết bảng thì anh em của nó chiếm cả chỗ của chia cha.
    fn remove(&mut self, id: GroupId, at: usize) -> Result<(), DockError> {
        let group = self.group_mut(id)?;
        group.panels.remove(at);
        // Bỏ tab đang chọn: tab bên phải trượt vào đúng chỉ số; không có thì lùi sang trái.
        if at < group.active || group.active == group.panels.len() {
            group.active = group.active.saturating_sub(1);
        }
        if !group.panels.is_empty() {
            return Ok(());
        }
        self.groups.remove(&id);
        let gone = DockNode::Group(id);
        let parent = self.splits.iter().find_map(|(split, s)| {
            if s.first == gone {
                Some((*split, s.second))
            } else if s.second == gone {
                Some((*split, s.first))
            } else {
                None
            }
        });
        match parent {
            Some((split, sibling)) => {
                self.splits.remove(&split);
                self.replace(DockNode::Split(split), Some(sibling));
            }
            None => self.replace(gone, None),
        }
        Ok(())
    }

    /// Đặt một bảng chưa có trong cây vào đích rồi kiểm độ sâu. Chỉ gọi trên bản sao: lỗi có thể để cây dở dang.
    fn place(&mut self, panel: Key, to: DockTarget) -> Result<(), DockError> {
        match to {
            DockTarget::Group { group, index } => {
                let group = self.group_mut(group)?;
                if index > group.panels.len() {
                    return Err(DockError::IndexOutOfRange);
                }
                group.panels.insert(index, panel);
                group.active = index;
            }
            DockTarget::Beside { group, side } => {
                self.group_mut(group)?;
                self.split_node(DockNode::Group(group), panel, side, 0.5);
            }
            DockTarget::Edge(side) => match self.root {
                Some(root) => self.split_node(root, panel, side, EDGE_SHARE),
                None => {
                    let group = self.add_group(DockGroup {
                        panels: vec![panel],
                        active: 0,
                    });
                    self.root = Some(DockNode::Group(group));
                }
            },
        }
        if self.depth() > MAX_DEPTH {
            return Err(DockError::TooDeep);
        }
        Ok(())
    }

    /// Thay `node` bằng một chia gồm `node` và nhóm mới chứa `panel`, nhóm mới ở phía `side` với phần `share`.
    fn split_node(&mut self, node: DockNode, panel: Key, side: DockSide, share: f32) {
        let added = DockNode::Group(self.add_group(DockGroup {
            panels: vec![panel],
            active: 0,
        }));
        let id = self.new_split_id();
        // Trỏ lại cha trước khi chèn chia mới, để chia mới không tự trỏ vào mình.
        self.replace(node, Some(DockNode::Split(id)));
        let (axis, added_first) = side.placement();
        let (first, second, ratio) = if added_first {
            (added, node, share)
        } else {
            (node, added, 1.0 - share)
        };
        self.splits.insert(
            id,
            DockSplit {
                axis,
                ratio,
                first,
                second,
            },
        );
    }

    fn depth(&self) -> usize {
        let mut deepest = 0;
        let mut stack: Vec<(DockNode, usize)> = self.root.into_iter().map(|n| (n, 1)).collect();
        while let Some((node, depth)) = stack.pop() {
            deepest = deepest.max(depth);
            if let DockNode::Split(id) = node {
                let split = self.splits[&id];
                stack.push((split.first, depth + 1));
                stack.push((split.second, depth + 1));
            }
        }
        deepest
    }

    fn move_panel(&mut self, panel: Key, to: DockTarget) -> Result<bool, DockError> {
        let (source, at) = self.locate(&panel)?;
        let len = self.group_mut(source)?.panels.len();
        let alone = len == 1;
        match to {
            DockTarget::Group { group, index } if group == source => {
                if index >= len {
                    return Err(DockError::IndexOutOfRange);
                }
                if index == at {
                    return Ok(false);
                }
                let group = self.group_mut(source)?;
                let moved = group.panels.remove(at);
                group.panels.insert(index, moved);
                group.active = index;
                return Ok(true);
            }
            DockTarget::Group { .. } => {}
            DockTarget::Beside { group, side } => {
                self.group_mut(group)?;
                let neighbour = DockNode::Group(group);
                if alone && (group == source || self.is_beside(source, neighbour, side)) {
                    return Ok(false);
                }
            }
            DockTarget::Edge(side) => {
                let there = match self.root {
                    Some(DockNode::Group(_)) => true,
                    Some(DockNode::Split(id)) => {
                        let split = self.splits[&id];
                        let (axis, first) = side.placement();
                        let end = if first { split.first } else { split.second };
                        split.axis == axis && end == DockNode::Group(source)
                    }
                    None => false,
                };
                if alone && there {
                    return Ok(false);
                }
            }
        }
        // Đích nhóm khác, chỉ số sai hay quá sâu đều được `place` báo trên bản sao.
        let mut next = self.clone();
        next.remove(source, at)?;
        next.place(panel, to)?;
        *self = next;
        Ok(true)
    }

    /// Nhóm `source` đã nằm sát `neighbour` ở phía `side`, trong cùng một chia.
    fn is_beside(&self, source: GroupId, neighbour: DockNode, side: DockSide) -> bool {
        let (axis, first) = side.placement();
        let source = DockNode::Group(source);
        let wanted = if first {
            (source, neighbour)
        } else {
            (neighbour, source)
        };
        self.splits
            .values()
            .any(|s| s.axis == axis && (s.first, s.second) == wanted)
    }
}

impl DockSide {
    /// Trục của chia, và phía này có phải ô đầu không.
    fn placement(self) -> (SplitAxis, bool) {
        match self {
            DockSide::Left => (SplitAxis::Row, true),
            DockSide::Right => (SplitAxis::Row, false),
            DockSide::Top => (SplitAxis::Column, true),
            DockSide::Bottom => (SplitAxis::Column, false),
        }
    }
}

/// Một phần spec chờ nạp: `parent` là chia nhận nó và có phải ô sau không.
struct Pending {
    spec: DockSpec,
    parent: Option<(SplitId, bool)>,
    depth: usize,
}

#[cfg(test)]
mod random_tests;
#[cfg(test)]
mod tests;
