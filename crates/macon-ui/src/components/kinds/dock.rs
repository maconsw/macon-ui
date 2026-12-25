//! [`Dock`], [`DockTab`], [`DockParts`]: mô tả của `ElementKind::Dock`. Đường dẫn công khai là `macon_ui::widgets::dock::..`.

use crate::callback::Callback;
use crate::components::Element;
use crate::components::kinds::split::SplitAxis;
use crate::components::kinds::tabs::{StatusBadge, Tab, TabBar};
use crate::dock_model::{DockAction, DockNode, DockTree, GroupId, SplitId};
use crate::engine::geometry::Size;
use crate::id::Key;

/// Tag của node chứa các ô.
pub(crate) const DOCK_TAG: &str = "dock";
/// Cỡ nhỏ nhất mặc định của một nhóm, dp.
const DEFAULT_MIN_GROUP: (f32, f32) = (120.0, 100.0);

/// Experimental: The tab of a panel: title, badge, and whether it has a close button.
#[derive(Debug, Clone, PartialEq)]
pub struct DockTab {
    title: String,
    status: Option<StatusBadge>,
    closable: bool,
}

impl DockTab {
    /// Experimental: A tab with a title, no badge yet, not closable.
    #[must_use]
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            status: None,
            closable: false,
        }
    }

    /// Experimental: A status badge next to the title.
    #[must_use]
    pub fn status(mut self, status: StatusBadge) -> Self {
        self.status = Some(status);
        self
    }

    /// Experimental: Has a close button (and the Delete key, middle mouse button) that emits [`DockAction::Close`].
    #[must_use]
    pub fn closable(mut self, yes: bool) -> Self {
        self.closable = yes;
        self
    }
}

/// Một ô của cây, theo thứ tự duyệt trước nên con luôn đứng sau cha. `child` là chỗ trong danh sách con của node `dock`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum DockCell {
    /// Thanh tab ở `child`, nội dung ở `child + 1`.
    Group { id: GroupId, child: usize },
    /// Vạch ở `child`; `first`, `second` là chỗ của hai ô trong danh sách ô.
    Split {
        id: SplitId,
        axis: SplitAxis,
        ratio: f32,
        first: usize,
        second: usize,
        child: usize,
    },
}

/// Một con của node `dock`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum DockPart<Msg> {
    Tabs(GroupId, TabBar<Msg>),
    Panel(Key, Box<Element<Msg>>),
    Splitter(SplitId, SplitAxis),
}

/// Experimental: The data of [`ElementKind::Dock`](crate::components::ElementKind::Dock), built by [`Element::dock`];
/// apps do not read or construct it directly.
#[derive(Debug, Clone, PartialEq)]
pub struct DockParts<Msg> {
    /// Rỗng khi cây không có bảng nào: con duy nhất (nếu có) chiếm cả dock.
    pub(crate) cells: Vec<DockCell>,
    pub(crate) min_group: Size,
    pub(crate) on_action: Callback<DockAction, Msg>,
}

/// Experimental: A dockable panel frame, built from a [`DockTree`] (see [`crate::widgets::dock`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Dock<Msg> {
    pub(crate) parts: DockParts<Msg>,
    /// Con của node, theo thứ tự cây: ô đầu, vạch, ô sau; mỗi nhóm là thanh tab rồi nội dung.
    pub(crate) children: Vec<DockPart<Msg>>,
    pub(crate) empty: Option<Box<Element<Msg>>>,
}

/// Experimental: The key of the tab bar of group `group` within the `dock` node containing it, so the app can focus it
/// with [`UiCx::focus`](crate::app::UiCx::focus).
#[must_use]
pub fn dock_tabs_key(group: GroupId) -> Key {
    Key::new(format!("macon.dock.tabs.{}", group.number()))
}

/// Experimental: The key of panel `panel`'s content within its `dock` node. Unchanged when the panel changes group.
#[must_use]
pub fn dock_panel_key(panel: &Key) -> Key {
    Key::new(format!("macon.dock.panel.{}", panel.as_str()))
}

/// Khoá của vạch của chia `split`.
pub(crate) fn dock_splitter_key(split: SplitId) -> Key {
    Key::new(format!("macon.dock.splitter.{}", split.number()))
}

impl<Msg> Dock<Msg> {
    /// Experimental: A dock with layout `tree`. `tab` is called for **every** panel, `content` only for the
    /// **selected** panel of each group; both run right here, in tree order. `on_action` turns user commands into
    /// messages: the app calls [`DockTree::apply`] with that command, or ignores it to refuse.
    ///
    /// `on_action` is also called **at construction**, once per tab (`Activate`), plus once more (`Close`) if the tab
    /// is closable, to precreate messages; so it must be a pure function.
    pub fn new(
        tree: &DockTree,
        mut tab: impl FnMut(&Key) -> DockTab,
        mut content: impl FnMut(&Key) -> Element<Msg>,
        on_action: impl Fn(DockAction) -> Msg + Send + Sync + 'static,
    ) -> Self {
        /// Việc còn chờ. `Enter` mang chỗ của ô cha và "là ô đầu" để ghi lại chỗ của ô này.
        enum Step {
            Enter(DockNode, Option<(usize, bool)>),
            Splitter(usize),
        }
        let mut cells: Vec<DockCell> = Vec::new();
        let mut children = Vec::new();
        let mut steps: Vec<Step> = tree
            .root()
            .map(|root| Step::Enter(root, None))
            .into_iter()
            .collect();
        while let Some(step) = steps.pop() {
            let (node, parent) = match step {
                Step::Enter(node, parent) => (node, parent),
                Step::Splitter(cell) => {
                    if let DockCell::Split {
                        id, axis, child, ..
                    } = &mut cells[cell]
                    {
                        *child = children.len();
                        children.push(DockPart::Splitter(*id, *axis));
                    }
                    continue;
                }
            };
            let cell = cells.len();
            if let Some((parent, is_first)) = parent
                && let DockCell::Split { first, second, .. } = &mut cells[parent]
            {
                *(if is_first { first } else { second }) = cell;
            }
            match node {
                DockNode::Group(id) => {
                    let Some(group) = tree.group(id) else {
                        continue;
                    };
                    cells.push(DockCell::Group {
                        id,
                        child: children.len(),
                    });
                    let tabs = group.panels.iter().map(|key| {
                        let DockTab {
                            title,
                            status,
                            closable,
                        } = tab(key);
                        let mut tab = Tab::new(
                            key.clone(),
                            title,
                            on_action(DockAction::Activate(key.clone())),
                        );
                        tab.status = status;
                        tab.on_close = closable.then(|| on_action(DockAction::Close(key.clone())));
                        tab
                    });
                    let bar = TabBar::new(tabs.collect());
                    let active = &group.panels[group.active];
                    children.push(DockPart::Tabs(id, bar.selected(active.clone())));
                    children.push(DockPart::Panel(active.clone(), Box::new(content(active))));
                }
                DockNode::Split(id) => {
                    let Some(split) = tree.split(id) else {
                        continue;
                    };
                    // `first`, `second`, `child` được điền khi các bước dưới đây chạy.
                    cells.push(DockCell::Split {
                        id,
                        axis: split.axis,
                        ratio: split.ratio,
                        first: cell,
                        second: cell,
                        child: 0,
                    });
                    steps.push(Step::Enter(split.second, Some((cell, false))));
                    steps.push(Step::Splitter(cell));
                    steps.push(Step::Enter(split.first, Some((cell, true))));
                }
            }
        }
        let (width, height) = DEFAULT_MIN_GROUP;
        let parts = DockParts {
            cells,
            min_group: Size::new(width, height),
            on_action: Callback::new(on_action),
        };
        Self {
            parts,
            children,
            empty: None,
        }
    }

    /// Experimental: The minimum size of a group (dp), default 120 × 100; never lower than the tab bar plus one
    /// `ControlTokens::min_target`. Only when the dock lacks room for all groups is a group smaller.
    #[must_use]
    pub fn min_group(mut self, size: Size) -> Self {
        self.parts.min_group = size;
        self
    }

    /// Experimental: Content filling the whole dock when no panel remains.
    #[must_use]
    pub fn empty(mut self, element: Element<Msg>) -> Self {
        self.empty = Some(Box::new(element));
        self
    }
}
