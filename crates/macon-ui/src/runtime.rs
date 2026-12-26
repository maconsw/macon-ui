//! The UI runtime core (experimental).
//!
//! # Identity and reconcile rules
//! 1. The root element has id `WidgetId::root()` (the root's key, if any, is ignored).
//! 2. A child with a `key` is identified by `(parent path, key)`: moving it within the same parent does NOT change its
//!    id, so state is kept.
//! 3. A child without a `key` is identified by `(parent path, index among keyless siblings)`: inserting or
//!    removing a keyless sibling shifts the ids of the keyless siblings after it (state shifts by position).
//!    Keyed siblings are not counted in this index.
//! 4. The id includes the parent path: if a keyless parent shifts position, its whole subtree changes id. For the
//!    state of a whole subtree to survive moves, give the parent a `key`.
//! 5. A widget changing kind at the same id has its state reset, and ALL of its subtree is reset too (including
//!    children with the same id and same kind), as when the parent is rebuilt from scratch. A capture owner inside that
//!    subtree is cancelled.
//! 6. Two children of one parent with the same `key` is a typed error [`ReconcileError::DuplicateKey`] (no panic) and
//!    the runtime keeps the old state. Conversely, two different branches may have the same `key` (ids still differ
//!    because the parent paths differ); wherever a widget is looked up by a SINGLE key (like `Modal::initial_focus`),
//!    that place defines the scope and how to choose among multiple matches, without implicitly relying on tree order.
//!
//! Internally, each widget lifetime is an arena node with internal identity `NodeId` (`crate::retained`); `WidgetId`
//! and the rules above are unchanged.
//!
//! This module has NO layout, painting or `DisplayList` building. When U5 adds `DisplayList` building: the project
//! owner requires that the "skip `draw` if the `DisplayList` equals the previous frame" optimization NOT yet be applied
//! in Beta.

use crate::components::kinds::split::SPLITTER_TAG;
use crate::components::kinds::virtual_list::RowGrid;
use crate::components::{Element, ElementKind};
use crate::engine::input::{Key as InputKey, Modifiers};
use crate::engine::platform::PlatformEvent;
use crate::id::{Key, WidgetId};
use crate::invalidation::{
    FRESH, Invalidation, InvalidationCounts, classify, classify_state, same_child_keys,
};
use crate::retained::{Arena, NodeId, SegmentRole, widget_hash};
use crate::runtime::cx::UiCx;
use crate::themes::Theme;
use crate::widget_state::rich_text::TextSelection;
use crate::widget_state::scroll::{EndState, Hold, PendingScroll, ScrollIntent};
use crate::widget_state::virtual_list::{VirtualCalls, VirtualState};
use std::collections::HashSet;
use std::fmt;

pub use crate::widget_state::WidgetState;

pub(crate) mod cx;

/// Tag của canvas ([`Element::tag`] của `ElementKind::Canvas`): nút có painter đọc focus của cửa sổ (`seal_frame_bits`).
const CANVAS_TAG: &str = "canvas";

/// Experimental: An error while building the id tree/reconciling.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ReconcileError {
    /// Two children of the same parent have the same `key`.
    DuplicateKey {
        /// The id of the parent containing the children with duplicate keys.
        parent: WidgetId,
        /// The duplicated key.
        key: Key,
    },
}

impl fmt::Display for ReconcileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateKey { parent, key } => {
                write!(
                    f,
                    "duplicate key `{}` under the same parent {parent}",
                    key.as_str()
                )
            }
        }
    }
}

impl std::error::Error for ReconcileError {}

/// Experimental: A widget in the tree after ids are assigned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedWidget {
    /// The stable id.
    pub id: WidgetId,
    /// The widget kind name (`ElementKind::tag`).
    pub tag: &'static str,
}

/// Experimental: Assigns a `WidgetId` to every element of the tree in pre-order (parent before children, children
/// in order), applying the rules at the top of the module. This traversal uses an explicit stack so it is not
/// recursive.
///
/// Practical limit: each `WidgetId` carries the whole path so cost grows with the square of depth (about
/// 1.5 s in debug for 3000 nested levels), and `Element`'s `Clone`/`Drop`/`PartialEq`/`Debug` are recursive,
/// so a tree tens of thousands of levels deep can overflow the stack elsewhere. Beta only supports trees a few
/// hundred levels deep; real interfaces are much shallower.
pub fn resolve_ids<Msg>(root: &Element<Msg>) -> Result<Vec<ResolvedWidget>, ReconcileError> {
    Ok(ResolvedTree::resolve(root)?.widgets)
}

/// Như [`resolve_ids`] nhưng giữ cả phần tử của mỗi id (cùng thứ tự duyệt trước); `dispatch` dựng chỉ mục
/// input từ đây để id có đúng một nơi định nghĩa.
pub(crate) fn resolve_elements<Msg>(
    root: &Element<Msg>,
) -> Result<Vec<(WidgetId, &Element<Msg>)>, ReconcileError> {
    let mut out = Vec::new();
    walk(root, |id, element, _| out.push((id, element)))?;
    Ok(out)
}

/// Các phần tử của cây `root` theo thứ tự duyệt trước, cùng thứ tự với [`ResolvedTree::widgets`]; không gán id.
pub(crate) fn elements<Msg>(root: &Element<Msg>) -> impl Iterator<Item = &Element<Msg>> {
    Preorder::new(root)
}

/// [`walk_from`] cho cả cây `root`.
fn walk<'e, Msg>(
    root: &'e Element<Msg>,
    visit: impl FnMut(WidgetId, &'e Element<Msg>, Option<usize>),
) -> Result<(), ReconcileError> {
    walk_from(root, WidgetId::root(), visit)
}

/// Duyệt trước cây con `top` có id `id` (ngăn xếp tường minh, không đệ quy), gán id theo quy tắc ở đầu module và gọi `visit(id,
/// phần tử, chỉ số của cha theo thứ tự duyệt)` cho từng phần tử, `top` có chỉ số 0 và không có cha. Trùng khoá thì dừng ngay với
/// lỗi (nơi gọi bỏ những gì đã thăm). Nơi định nghĩa id **duy nhất** (`resolve_ids`, `resolve_elements`, `ResolvedTree`,
/// `ResolvedIds::refill` đều đi qua đây).
fn walk_from<'e, Msg>(
    top: &'e Element<Msg>,
    id: WidgetId,
    mut visit: impl FnMut(WidgetId, &'e Element<Msg>, Option<usize>),
) -> Result<(), ReconcileError> {
    let mut count = 0usize;
    let mut stack = vec![(top, id, None)];
    while let Some((element, id, parent)) = stack.pop() {
        let here = count;
        count += 1;
        let mut seen: HashSet<&Key> = HashSet::new();
        let mut unkeyed = 0usize;
        let mut children = Vec::with_capacity(element.children().len());
        for child in element.children() {
            let child_id = match child.key() {
                Some(key) => {
                    if !seen.insert(key) {
                        return Err(ReconcileError::DuplicateKey {
                            parent: id,
                            key: key.clone(),
                        });
                    }
                    id.keyed_child(key.clone())
                }
                None => {
                    unkeyed += 1;
                    id.positional_child(unkeyed - 1)
                }
            };
            children.push((child, child_id, Some(here)));
        }
        visit(id, element, parent);
        stack.extend(children.into_iter().rev());
    }
    Ok(())
}

/// Cây đã gán id và **đã kiểm** (không trùng khoá), chưa áp vào runtime: kết quả bước "kiểm" của `reconcile`
/// ([`UiRuntime::apply`] là bước "áp"). Giữ tham chiếu tới chính cây đã phân giải, nên layout dùng lại đúng các id này
/// (`layouts::layout_resolved`) mà không thể ghép nhầm id của cây khác.
#[derive(Debug)]
pub(crate) struct ResolvedTree<'e, Msg> {
    root: &'e Element<Msg>,
    /// Id và loại theo thứ tự duyệt trước (cha trước con).
    widgets: Vec<ResolvedWidget>,
    /// Chỉ số (trong `widgets`) của cha mỗi phần tử; `None` với gốc. Cha luôn đứng trước con.
    parents: Vec<Option<usize>>,
}

impl<'e, Msg> ResolvedTree<'e, Msg> {
    /// Gán id cho mọi phần tử của `root` (quy tắc ở đầu module); lỗi trùng khoá giống hệt [`resolve_ids`]. Không đổi gì
    /// ngoài kết quả trả về.
    pub(crate) fn resolve(root: &'e Element<Msg>) -> Result<Self, ReconcileError> {
        let mut widgets = Vec::new();
        let mut parents = Vec::new();
        walk(root, |id, element, parent| {
            widgets.push(ResolvedWidget {
                id,
                tag: element.tag(),
            });
            parents.push(parent);
        })?;
        Ok(Self {
            root,
            widgets,
            parents,
        })
    }

    /// Cây đã phân giải.
    pub(crate) fn root(&self) -> &'e Element<Msg> {
        self.root
    }

    /// Id và loại theo thứ tự duyệt trước.
    pub(crate) fn widgets(&self) -> &[ResolvedWidget] {
        &self.widgets
    }

    /// Trả cây lại cho nơi gọi, giữ id đã gán.
    pub(crate) fn into_ids(self) -> ResolvedIds {
        ResolvedIds {
            widgets: self.widgets,
            parents: self.parents,
        }
    }
}

/// Id đã gán của một cây ([`ResolvedTree`]) mà không giữ cây, để cây được đổi tại chỗ (`virtual_list::fill`) giữa hai lần dùng.
#[derive(Debug)]
pub(crate) struct ResolvedIds {
    widgets: Vec<ResolvedWidget>,
    parents: Vec<Option<usize>>,
}

impl ResolvedIds {
    /// Ghép lại với `root`: phải là chính cây đã phân giải ra các id này, chưa đổi (hoặc đã hoàn tác mọi thay đổi).
    pub(crate) fn of<Msg>(self, root: &Element<Msg>) -> ResolvedTree<'_, Msg> {
        debug_assert_eq!(
            elements(root).count(),
            self.widgets.len(),
            "id của cây khác"
        );
        ResolvedTree {
            root,
            widgets: self.widgets,
            parents: self.parents,
        }
    }

    /// Đưa id về đúng `tree`, cây của các id này sau khi `rows` bị thay ([`OldRows::replace`]): chỉ gán id cho hàng mới, phần còn lại
    /// giữ nguyên. Trả đoạn của từng danh sách, theo thứ tự cây. Trùng khoá trong hàng mới thì trả lỗi và không đổi gì.
    pub(crate) fn refill<Msg>(
        &mut self,
        tree: &Element<Msg>,
        rows: &OldRows<Msg>,
    ) -> Result<Vec<RowSpan>, ReconcileError> {
        // Duyệt cây như trước khi thay hàng, để vị trí khớp với các id đang giữ.
        let before = Preorder {
            stack: vec![tree],
            rows: Some(rows),
        };
        let lists = before
            .enumerate()
            .filter(|(_, element)| rows.replaced(element).is_some());
        let mut filled = Vec::with_capacity(rows.0.len());
        for (at, list) in lists.take(rows.0.len()) {
            let mut widgets = Vec::new();
            let mut parents = Vec::new();
            walk_from(list, self.widgets[at].id.clone(), |id, element, parent| {
                // Danh sách đã có id.
                if let Some(parent) = parent {
                    let tag = element.tag();
                    widgets.push(ResolvedWidget { id, tag });
                    parents.push(Some(at + parent));
                }
            })?;
            filled.push((at, widgets, parents));
        }
        let mut spans = Vec::with_capacity(filled.len());
        // Từ cuối lên, để vị trí của các danh sách phía trước còn đúng.
        for (list, widgets, parents) in filled.into_iter().rev() {
            let first = list + 1;
            let inside = |parent: &Option<usize>| parent.is_some_and(|parent| parent >= list);
            let old = self.parents[first..]
                .iter()
                .take_while(|p| inside(p))
                .count();
            let new = widgets.len();
            for parent in self.parents[first + old..].iter_mut().flatten() {
                if *parent > list {
                    *parent = *parent - old + new;
                }
            }
            drop(self.widgets.splice(first..first + old, widgets));
            drop(self.parents.splice(first..first + old, parents));
            spans.push(RowSpan { list, old, new });
        }
        spans.reverse();
        Ok(spans)
    }
}

/// Đoạn con (thứ tự duyệt trước) của một danh sách ảo vừa được thay hàng, cho [`UiRuntime::apply_rows`].
#[derive(Debug, Clone, Copy)]
pub(crate) struct RowSpan {
    /// Vị trí của danh sách trong cây **cũ**; các con cháu của nó nằm ngay sau.
    list: usize,
    /// Số con cháu trước khi thay.
    old: usize,
    /// Số con cháu sau khi thay.
    new: usize,
}

/// Con cũ của các danh sách ảo vừa được thay hàng **ngay trên cây** (`virtual_list::fill`): để so với hàng mới lúc áp
/// ([`UiRuntime::apply_rows`]), hay để hoàn tác khi hàng mới bị từ chối. Danh sách được nhận ra bằng địa chỉ của phần tử, đúng chừng nào cây chưa bị
/// đổi hay chuyển chỗ; địa chỉ chỉ dùng để so.
#[derive(Debug)]
pub(crate) struct OldRows<Msg>(Vec<(*const Element<Msg>, Vec<Element<Msg>>)>);

impl<Msg> OldRows<Msg> {
    pub(crate) fn new() -> Self {
        Self(Vec::new())
    }

    /// Thay con của `list` bằng `rows` và nhớ con cũ.
    pub(crate) fn replace(&mut self, list: &mut Element<Msg>, rows: Vec<Element<Msg>>) {
        let old = std::mem::replace(list.children_mut(), rows);
        self.0.push((std::ptr::from_ref(list), old));
    }

    /// Đưa mọi danh sách của `tree` về con cũ.
    pub(crate) fn restore(mut self, tree: &mut Element<Msg>) {
        let mut stack = vec![tree];
        while let Some(element) = stack.pop() {
            if self.0.is_empty() {
                break;
            }
            let here = std::ptr::from_ref(&*element);
            match self.0.iter().position(|(list, _)| *list == here) {
                Some(at) => *element.children_mut() = self.0.swap_remove(at).1,
                None => stack.extend(element.children_mut()),
            }
        }
        debug_assert!(self.0.is_empty(), "danh sách không còn trong cây");
    }

    /// Con cũ của `element` nếu nó vừa được thay con.
    fn replaced(&self, element: &Element<Msg>) -> Option<&[Element<Msg>]> {
        if !matches!(element.kind(), ElementKind::VirtualList(_)) {
            return None;
        }
        let old = self.0.iter().find(|(list, _)| std::ptr::eq(*list, element));
        old.map(|(_, rows)| rows.as_slice())
    }
}

/// Các phần tử của cây theo thứ tự duyệt trước, từng phần tử một, **cùng thứ tự** với [`walk`] (lấy ra một phần tử, rồi
/// đẩy con của nó theo thứ tự ngược), nhưng không gán id (không cấp phát `WidgetId`): phần tử thứ `i` là phần tử của
/// widget thứ `i` mà `walk` đã thăm trên cùng cây.
///
/// Cấp phát: chỉ ngăn xếp duyệt (`vec![root]`, lớn lên tới số phần tử chờ thăm lớn nhất); không thu danh sách.
struct Preorder<'e, Msg> {
    stack: Vec<&'e Element<Msg>>,
    /// Duyệt cây như trước khi các hàng này bị thay ([`ResolvedIds::refill`]).
    rows: Option<&'e OldRows<Msg>>,
}

impl<'e, Msg> Preorder<'e, Msg> {
    fn new(root: &'e Element<Msg>) -> Self {
        Self {
            stack: vec![root],
            rows: None,
        }
    }
}

impl<'e, Msg> Iterator for Preorder<'e, Msg> {
    type Item = &'e Element<Msg>;

    fn next(&mut self) -> Option<Self::Item> {
        let element = self.stack.pop()?;
        let children = match self.rows {
            Some(rows) => rows.replaced(element).unwrap_or(element.children()),
            None => element.children(),
        };
        self.stack.extend(children.iter().rev());
        Some(element)
    }
}

/// Phần tử của cây **cũ** theo vị trí duyệt trước, cho bước áp ([`UiRuntime::apply`]).
///
/// Mặc định đi **song song** với cây mới (`Walk`): khi bước áp ở phần tử mới thứ `i`, `here` là phần tử cũ ở vị trí `i`,
/// đúng phần tử cũ của một nút không dời chỗ (`Node::pos == i`), không thu danh sách nào. Lần đầu cần vị trí khác `i`
/// (nút dời chỗ: chèn, xoá hay đổi thứ tự phía trước nó) thì thu cả cây cũ một lần (`Indexed`) và tra theo chỉ số từ đó.
enum OldElements<'e, Msg> {
    Walk {
        tree: &'e Element<Msg>,
        rest: Preorder<'e, Msg>,
        /// Phần tử cũ ở vị trí hiện tại; `None` khi cây cũ đã hết.
        here: Option<&'e Element<Msg>>,
        /// Số phần tử cũ đã đi qua.
        seen: usize,
    },
    Indexed(Vec<&'e Element<Msg>>),
}

impl<'e, Msg> OldElements<'e, Msg> {
    fn new(tree: &'e Element<Msg>) -> Self {
        Self::Walk {
            rest: Preorder::new(tree),
            tree,
            here: None,
            seen: 0,
        }
    }

    /// Sang vị trí kế: gọi đúng một lần cho mỗi phần tử mới, theo thứ tự (lần đầu: vị trí 0).
    fn advance(&mut self) {
        if let Self::Walk {
            rest, here, seen, ..
        } = self
        {
            *here = rest.next();
            *seen += usize::from(here.is_some());
        }
    }

    /// Phần tử cũ ở vị trí `pos` khi bước áp đang ở vị trí `i` (`capacity`: số phần tử dự kiến của cây cũ).
    fn at(&mut self, pos: usize, i: usize, capacity: usize) -> Option<&'e Element<Msg>> {
        match self {
            Self::Walk { here, .. } if pos == i => *here,
            Self::Walk { tree, .. } => {
                let mut all = Vec::with_capacity(capacity);
                all.extend(Preorder::new(tree));
                let found = all.get(pos).copied();
                *self = Self::Indexed(all);
                found
            }
            Self::Indexed(all) => all.get(pos).copied(),
        }
    }

    /// Cây cũ có đúng `expected` phần tử: đi nốt phần chưa đi, dừng ngay khi quá `expected`.
    fn has_len(self, expected: usize) -> bool {
        match self {
            Self::Walk { rest, seen, .. } => {
                seen + rest.take(expected.saturating_sub(seen) + 1).count() == expected
            }
            Self::Indexed(all) => all.len() == expected,
        }
    }
}

/// Experimental: The result of [`Ui::on_platform_event`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum EventFlow {
    /// The app did not handle the event: `UiApp` follows the default behavior (e.g. exits on `CloseRequested`).
    Continue,
    /// The app has finished handling it: `UiApp` does nothing more (e.g. does NOT exit on `CloseRequested`).
    Handled,
}

/// Experimental: One key press, as received by [`Ui::on_key`].
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct KeyPress {
    /// The key.
    pub key: InputKey,
    /// The modifier keys held.
    pub modifiers: Modifiers,
    /// `true` if it is a repeat from holding the key.
    pub repeat: bool,
}

impl KeyPress {
    /// Experimental: A press of `key` with `modifiers`.
    pub fn new(key: InputKey, modifiers: Modifiers, repeat: bool) -> Self {
        Self {
            key,
            modifiers,
            repeat,
        }
    }
}

/// Experimental: An Elm-style application model (tentative name): application state lives in `self`, widgets emit
/// `Msg`, `update` changes state, `view` rebuilds the whole description tree from state.
///
/// `view` must be a pure function of state (no I/O, no dependence on time); widgets' own state
/// (scroll, hover...) does NOT live here but in [`UiRuntime`]. Run it on the engine loop with
/// [`run`](crate::app::run) or [`UiApp`](crate::app::UiApp).
///
/// Methods with default implementations (`theme`, `on_message`, `on_platform_event`, `on_key`) may be added later
/// without breaking existing apps.
pub trait Ui {
    /// The messages widgets can emit.
    type Msg;

    /// Updates application state according to one message.
    fn update(&mut self, msg: Self::Msg);

    /// Builds the description tree from the current state.
    fn view(&self) -> Element<Self::Msg>;

    /// The theme used for layout and painting. Asked every time `view` is rebuilt. Default: [`Theme::light`].
    fn theme(&self) -> Theme {
        Theme::light()
    }

    /// A message from a widget. By default calls [`Ui::update`]. Override to use `cx` (timers, proxy, exit).
    fn on_message(&mut self, msg: Self::Msg, cx: &mut UiCx<'_>) {
        let _ = cx;
        self.update(msg);
    }

    /// App-level shortcuts: every key PRESS (including repeats) goes through here BEFORE the focused widget, even when
    /// that widget keeps all keys ([`KeyCapture::ALL`](crate::components::KeyCapture::ALL)); that is the way out so
    /// `Ctrl+Shift+P` (command palette) or `Ctrl+Shift+T` (new tab) always work in a terminal. Return
    /// [`EventFlow::Handled`] to stop the key from going elsewhere. The full order is at `dispatch`. Default
    /// `Continue`. Use [`Shortcuts`](crate::shortcuts::Shortcuts) for matching.
    ///
    /// Frames: after every call, `view` is rebuilt at the next frame, unless the key afterwards only makes a
    /// `ScrollView` scroll (U7: layout/paint only) and `on_key` did not mark itself (`cx.invalidate`,
    /// `cx.request_redraw*`). If it returns `Handled` the UI **requests a frame itself** so state changes show at once,
    /// with no need for `cx.request_redraw`. If it returns `Continue` the UI requests no extra frame for `on_key` (the
    /// key goes on to widgets or `on_platform_event`): if state was changed yet `Continue` is returned, the app must
    /// call `cx.request_redraw` itself.
    fn on_key(&mut self, key: &KeyPress, cx: &mut UiCx<'_>) -> EventFlow {
        let _ = (key, cx);
        EventFlow::Continue
    }

    /// Platform events the UI does not handle itself: `Woken`, non-UI `Timer`, `CloseRequested`,
    /// `FocusChanged`, `Frame` and `Resized` (after the UI has stored the size); secondary mouse button, scroll that no
    /// `ScrollView` takes (the wheel over a `ScrollView` that can still scroll is handled by the UI and does not come
    /// here) and `ModifiersChanged` (except the middle button on a closable tab and scroll used by the tab bar: section
    /// "Thanh tab" at `dispatch`); plus keys, `TextInput`, `Ime*` and key releases forwarded by the widget that
    /// **receives them** (only "app-played" widgets, not buttons; use `UiCx::event_target` to know the target). Pointer
    /// movement and the primary button no longer come here: the UI handles them all. What goes to a canvas (keys, text,
    /// IME of the receiving canvas; secondary button and scroll over a canvas with a receiver) goes to
    /// `Canvas::on_event`, not here; what goes to a text input field (`TextInput`: keys, text, IME, key releases) is
    /// handled by the field and does not come here either. `ClipboardText` comes here **only** when the app requested
    /// in exactly the event right before it (`UiCx::request_clipboard_text`), even if an input field also requested
    /// (paste, or cut's confirmation read: the UI handles the field's part). An answer arriving after another event
    /// (a late-answering host), or that nobody in the UI requested (the app called the host itself), is dropped: it
    /// does not come here. The app applies updates to its own state; after this call `view` will be rebuilt at the next
    /// frame, but the app must schedule the frame ITSELF (`cx.request_redraw` or `cx.request_redraw_after` to coalesce
    /// frames): `Woken` does not request a frame by itself.
    fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
        let _ = (event, cx);
        EventFlow::Continue
    }
}

/// Experimental: The result of one `reconcile` (lists in pre-order of the corresponding tree).
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct ReconcileReport {
    /// Newly appearing widgets (default state).
    pub added: Vec<WidgetId>,
    /// Widgets that disappeared; their state has been cleaned up.
    pub removed: Vec<WidgetId>,
    /// Widgets keeping their old id but changing kind, or with an ancestor changing kind; state has been reset to
    /// default.
    pub reset: Vec<WidgetId>,
    /// The pointer capture owner cancelled because the widget was removed, changed kind, had an ancestor change kind,
    /// or is not in the new tree (including ids that never existed).
    pub capture_cancelled: Option<WidgetId>,
    /// The focused widget that lost focus because it was removed or reset (changed kind, or an ancestor changed kind).
    pub focus_cleared: Option<WidgetId>,
}

/// Một đời nút trong arena của [`UiRuntime`] (xem `crate::retained`).
#[derive(Debug, Clone)]
struct Node {
    /// Id của widget mà đời này thuộc về (ánh xạ ngược của `UiRuntime::index`).
    id: WidgetId,
    tag: &'static str,
    state: WidgetState,
    /// Thế hệ của đời widget này: cấp mới mỗi khi widget xuất hiện hoặc bị đặt lại (xem `UiRuntime::life`).
    generation: u64,
    /// Băm của `id` (`retained::widget_hash`), tính một lần lúc cấp đời: gốc của khoá segment của nút.
    segment_hash: u64,
    /// Lần áp `reconcile` gần nhất thấy nút này trong cây (`UiRuntime::epoch`): nút không được thấy ở lần áp hiện tại
    /// là nút bị gỡ.
    seen: u64,
    /// Vị trí (thứ tự duyệt trước) của nút trong cây đã áp gần nhất: chỉ số phần tử cũ của nó ở lần áp kế tiếp.
    pos: usize,
    /// Bit invalidation của nút trong khung bit `bits_frame` (xem [`Node::mark`]).
    bits: Invalidation,
    /// Khung bit (`UiRuntime::bits_frame`) mà `bits` thuộc về; khác khung hiện tại thì `bits` coi như rỗng.
    bits_frame: u64,
    /// State của nút lúc khung trước được vẽ (`UiRuntime::seal_frame_bits`): mốc so của `classify_state`. `None`: mốc là
    /// state mặc định (`UiRuntime::blank`; đời mới, chưa lần chép nào). Nằm ngoài nút (hộp, cấp ở lần chép đầu của đời)
    /// để `Node` nhỏ: mọi lượt duyệt arena của đường dựng lại đụng ít bộ nhớ hơn.
    painted: Option<Box<WidgetState>>,
    /// Nút đang có mục trong `UiRuntime::unpainted` (bật khi ghi mục, tắt khi `commit_painted`/`discard_painted` rút
    /// bộ đệm): mỗi nút tối đa một mục, dù state được ghi trước hay sau khi chốt bit.
    queued: bool,
    /// State có thể đã khác mốc "đã vẽ": bật ở mọi lần mượn state để ghi (`UiRuntime::node_mut` và các setter ghi
    /// thẳng vào nút), chỉ tắt khi state **bằng** mốc theo `PartialEq` (`seal_frame_bits` thấy bằng, hay `commit_painted`
    /// vừa chép state thành mốc). Bất biến: cờ tắt ⇒ `state == mốc` (`debug_assert` ở `seal_frame_bits`), nên chốt bit bỏ
    /// qua phép so state của nút. State chứa `NaN` không bao giờ bằng mốc, kể cả bản chép của chính nó, nên cờ giữ bật:
    /// nút nhận bit và được chép ở mọi khung tới khi `NaN` bị thay (quy tắc `NaN` ở [`crate::invalidation`]).
    touched: bool,
}

impl Node {
    /// Hợp `bits` vào bit của nút trong khung bit `frame`. Bit của khung cũ bị bỏ trước (đặt lại O(1) mỗi khung, không
    /// phải duyệt cây khi mở khung).
    fn mark(&mut self, frame: u64, bits: Invalidation) {
        if self.bits_frame != frame {
            self.bits = Invalidation::NONE;
            self.bits_frame = frame;
        }
        self.bits |= bits;
    }
}

/// Experimental: The UI runtime: holds widget state by `WidgetId`, pointer capture, the focused widget, the hovered
/// widget, the stack of open modals with their focus return targets (U-OVERLAY), U7's two pieces of scroll state: the
/// pending scroll-into-view request (focus-generated or from the app, `UiCx::scroll_into_view`; only the arbiter in
/// `crate::widgets::scroll` changes it) and the needs-relayout flag, plus widget lifetime generations and per-lifetime
/// canvas state (U-CANVAS, `CanvasLife`). NO layout/paint logic.
///
/// Not generic over `Msg` (unlike the name `UiRuntime<Msg>` in the brief): the runtime stores no `Msg`, only
/// `reconcile` looks at the `Element<Msg>` tree, so putting a type parameter on the struct would force an extra
/// `PhantomData` field carrying no data.
#[derive(Debug, Clone, Default)]
pub struct UiRuntime {
    /// Ánh xạ `WidgetId -> NodeId` của các widget đang sống; chỉ bước áp của `reconcile` (`apply`) đổi nó.
    index: std::collections::HashMap<WidgetId, NodeId>,
    /// Các đời nút đang sống (state, loại, thế hệ đời) theo `NodeId`.
    nodes: Arena<Node>,
    /// Nút của cây đã reconcile gần nhất, theo thứ tự duyệt trước.
    order: Vec<NodeId>,
    /// Số lần áp `reconcile` (đánh dấu nút được thấy, `Node::seen`).
    epoch: u64,
    /// Tổng số `NodeId` đã cấp (mỗi widget mới hoặc bị đặt lại một lần): bộ đếm `UiFrameStats::node_allocs`.
    node_allocs: u64,
    /// Bộ đệm dùng lại giữa các lần áp (tránh cấp phát mỗi khung): `NodeId` cũ của từng phần tử cây mới, cờ đặt lại.
    scratch_found: Vec<Option<NodeId>>,
    scratch_reset: Vec<bool>,
    /// Khung bit hiện tại: tăng ở `begin_frame_bits` (mỗi khung của `UiApp`, mỗi `reconcile` công khai); bit của nút
    /// thuộc khung khác coi như rỗng.
    bits_frame: u64,
    /// Số nút mà lần áp gần nhất đã xét (`UiFrameStats::nodes_reconciled`).
    reconciled: u64,
    /// Số nút giữ đời được so bằng `invalidation::classify` ở lần áp gần nhất (`UiFrameStats::nodes_classified`).
    classified: u64,
    /// `NodeId` của các đời kết thúc (gỡ, hoặc đời cũ của nút bị đặt lại) trong khung bit hiện tại, theo thứ tự thu hồi.
    retired_nodes: Vec<NodeId>,
    /// Nút mà mốc "đã vẽ" (`Node::painted`) có thể đã khác state, chờ lần vẽ của khung có kết quả: vẽ thành công thì
    /// state của chúng thành mốc (`commit_painted`), vẽ lỗi thì mốc giữ nguyên (`discard_painted`). Bộ đệm dùng lại.
    /// Ghi mục: `seal_frame_bits` (state khác mốc) và các setter của state mà `UiApp` ghi **sau** khi vẽ
    /// (`set_text_scroll_x`, `set_text_scroll_y`, `set_area_caret`; chúng ghi mục cả khi được gọi trước khi vẽ); mỗi nút
    /// tối đa một mục (`Node::queued`).
    unpainted: Vec<NodeId>,
    /// `WidgetState::default()`: mốc "đã vẽ" của nút chưa có bản chụp (`Node::painted` là `None`). Không bao giờ đổi.
    blank: WidgetState,
    /// Test: tổng số lần `commit_painted` chép state thành mốc (mỗi mục của `unpainted` một lần).
    #[cfg(test)]
    painted_copies: u64,
    capture: crate::capture::PointerCapture,
    focus: Option<WidgetId>,
    /// Lần input gần nhất là con trỏ (chuột hay chạm), không phải bàn phím; chưa có input nào thì `false`. Quyết định
    /// `WidgetState::focus_visible` của mọi lần đổi focus ([`Self::set_focus`]).
    pointer_last: bool,
    /// Widget đang focus nhận focus từ con trỏ và từ đó người dùng chưa tự đặt hàng hoạt động nào (phím, nhấn, rê): ở menu thì
    /// mục đầu đang hoạt động mà chưa có dấu gì cho thấy (`dispatch::list_navigate`).
    row_untouched: bool,
    /// `RichText` đang giữ vùng chọn của cửa sổ (có thể đã rời cây).
    text_owner: Option<WidgetId>,
    hover: Option<WidgetId>,
    /// Modal đang mở (U-OVERLAY), theo **thứ tự cây** (thứ tự duyệt trước, không phải thứ tự mở): phần tử cuối là
    /// modal trên cùng. Dựng lại mỗi khung từ cây; chỉ `dispatch::settle_overlays` ghi.
    overlays: Vec<OverlayEntry>,
    /// Thế hệ cấp gần nhất (tăng dần, không bao giờ dùng lại trong một runtime và các bản clone của nó).
    generations: u64,
    /// Mọi trạng thái gắn theo đời canvas (bộ nhớ đệm lệnh vẽ, cỡ, vùng IME, focus/hover/capture đã báo, chuỗi nhấp);
    /// mỗi bản clone có bảng riêng.
    canvas: crate::widget_state::canvas::CanvasLife,
    /// Yêu cầu cuộn vào tầm nhìn đang chờ lần chốt khung kế tiếp (do focus hay do app); chỉ bộ phân xử
    /// [`ScrollIntent::arbitrate`] đổi nó (`scroll_intent`).
    scroll_pending: PendingScroll,
    /// Có thay đổi cuộn chưa được layout phản ánh: khung kế tiếp phải layout lại (không dựng lại `view`).
    relayout: bool,
    /// Chỗ phải giữ yên của từng vùng cuộn, cho các lượt layout của khung đang dựng; rỗng giữa hai khung.
    holds: Vec<(WidgetId, Hold)>,
    /// Phần theo đời của các danh sách ảo đang sống (hàng nào có node, chỉ số hàng hoạt động). Mục chết cùng đời node.
    virtuals: std::collections::HashMap<WidgetId, VirtualState>,
    /// Chữ mà IME đang soạn dở lúc ô mất focus hay bị gỡ, theo thứ tự, chờ `UiApp` chốt ([`Self::take_interrupted`]).
    interrupted: Interrupted,
    /// Số lời gọi closure của các danh sách ảo chưa được đọc vào bộ đếm của một khung.
    virtual_calls: VirtualCalls,
}

/// Các phiên soạn bị ngắt đang chờ chốt: ô (theo đời) và chữ dở. `Debug` chỉ in số mục: chữ có thể là của ô che
/// (`TextInput::masked`).
#[derive(Clone, Default)]
struct Interrupted(Vec<(crate::widget_state::canvas::Life, String)>);

impl fmt::Debug for Interrupted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Interrupted({})", self.0.len())
    }
}

/// An open modal and the focus return target for when it closes. Stored in [`UiRuntime`] to survive across frames; a
/// failed frame build does not change it, like all runtime state (all errors are checked before the runtime is changed,
/// `UiApp::rebuild`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OverlayEntry {
    /// Id của nút `modal`.
    pub modal: WidgetId,
    /// Đích trả focus khi modal này đóng: ký ức của **tầng ngay dưới** nó theo thứ tự cây hiện tại (modal ngay dưới,
    /// hoặc nền nếu nó là modal dưới cùng), tức widget giữ focus lần cuối khi tầng đó ở trên cùng. `None`: tầng dưới
    /// chưa có ký ức (chưa từng ở trên cùng, hoặc widget đã rời cây). Giá trị đi theo tầng chứ không theo modal: thay
    /// hay đổi chỗ modal thì `restore` được tính lại (xem `dispatch::settle_overlays`).
    pub restore: Option<WidgetId>,
}

impl UiRuntime {
    /// Experimental: An empty runtime.
    pub fn new() -> Self {
        Self::default()
    }

    /// Experimental: Syncs state with a new tree: new widgets have default state, remaining widgets keep state,
    /// widgets changing kind at the same id (and their whole subtree) are reset, vanished widgets are cleaned up (and
    /// their capture cancelled).
    /// New and reset widgets begin a new **lifetime** (new generation); the lifetime of a removed or reset widget
    /// ends right here, along with all canvas state attached to it.
    ///
    /// Two steps: **check** (assign ids, detect duplicate keys; changes nothing) then **apply** (cannot fail). Errors
    /// only occur in the check step, so on `Err` the runtime is unchanged.
    pub fn reconcile<Msg>(
        &mut self,
        root: &Element<Msg>,
    ) -> Result<ReconcileReport, ReconcileError> {
        let resolved = ResolvedTree::resolve(root)?;
        // Không có cây cũ để so: nút giữ đời nhận bit siêu tập (`invalidation::FRESH`), trong một khung bit mới.
        self.begin_frame_bits();
        Ok(self.apply(&resolved, None))
    }

    /// Như [`reconcile`](Self::reconcile) (không mở khung bit mới) nhưng phân loại thay đổi của từng nút giữ đời so với
    /// `old`, cây đã áp lần trước (đường dựng lại cũ của `UiApp`, oracle trong test).
    #[cfg(test)]
    pub(crate) fn reconcile_from<Msg>(
        &mut self,
        root: &Element<Msg>,
        old: Option<&Element<Msg>>,
    ) -> Result<ReconcileReport, ReconcileError> {
        let resolved = ResolvedTree::resolve(root)?;
        Ok(self.apply(&resolved, old))
    }

    /// Bước **áp** của [`reconcile`](Self::reconcile) với cây đã kiểm: không có đường lỗi. Chi phí O(N) phép tra
    /// `WidgetId` cộng O(N) phép phân loại nông (không clone runtime); cây không đổi thì không cấp `NodeId` nào
    /// (`node_allocs` không tăng) và không cấp phát bộ nhớ cho nút (các bộ đệm dùng lại; chỉ báo cáo rỗng, và khi có
    /// `old`, mỗi lần áp: hai ngăn xếp duyệt [`Preorder`], một cho cây cũ và một cho cây mới, đi song song với lượt (3);
    /// cộng một danh sách tham chiếu phần tử của cây cũ, chỉ khi có nút dời chỗ, [`OldElements`]).
    ///
    /// Ba lượt: (1) tra `NodeId` hiện có của từng phần tử cây mới và đánh dấu nút được thấy; (2) gỡ nút không được thấy,
    /// theo thứ tự duyệt trước của cây **cũ** (ô arena thu hồi, thế hệ ô tăng, ánh xạ bị xoá, `NodeId` ghi vào
    /// `retired_nodes`); (3) theo thứ tự duyệt trước của cây mới: giữ nút cùng loại mà cha không bị đặt lại, đặt lại nút
    /// đổi loại hay có cha bị đặt lại (đời cũ thu hồi, cấp `NodeId` mới), thêm nút mới.
    ///
    /// **Bit invalidation** (khung bit hiện tại, ADR 0017 QĐ-2, QĐ-5 (A)): nút giữ đời nhận
    /// `invalidation::classify(phần tử cũ, phần tử mới)`; nút mới và nút bị đặt lại nhận `invalidation::FRESH`. Phần tử
    /// cũ của nút là phần tử ở vị trí `Node::pos` của `old` theo thứ tự duyệt trước; `old` phải là cây của lần áp trước.
    /// Không có `old`, hay `old` không khớp lần áp trước (khác số nút, hoặc phần tử ở vị trí đó khác loại), thì nút giữ
    /// đời nhận `FRESH` (siêu tập an toàn) và không được tính là đã phân loại.
    pub(crate) fn apply<Msg>(
        &mut self,
        tree: &ResolvedTree<'_, Msg>,
        old: Option<&Element<Msg>>,
    ) -> ReconcileReport {
        let mut report = ReconcileReport::default();
        let widgets = tree.widgets();
        let before_len = self.order.len();
        // Chỉ ô đang focus có thể đang soạn; đọc trước khi nút bị gỡ hay đặt lại.
        let composing = self.focus.as_ref().and_then(|id| self.composition_of(id));
        // Phần tử cũ và mới theo thứ tự duyệt trước, đi song song với lượt (3), chỉ khi có cây cũ để so
        // (`reconcile` công khai không có). Khung cuộn không đi qua đây: hàng mới của danh sách ảo được áp bằng `apply_rows`.
        let mut after = old.is_some().then(|| Preorder::new(tree.root()));
        let mut before = old.map(OldElements::new);
        self.classified = 0;
        self.reconciled = widgets.len() as u64;
        self.epoch += 1;
        let frame = self.bits_frame;
        let mut found = std::mem::take(&mut self.scratch_found);
        self.find_live(widgets, &mut found);
        let mut order = std::mem::take(&mut self.order);
        self.remove_unseen(&order, &mut report);
        order.clear();
        // Duyệt trước: cha được xử lý trước con, nên cha đã bị đặt lại thì con thấy ngay qua `reset`.
        let mut reset = std::mem::take(&mut self.scratch_reset);
        reset.clear();
        reset.resize(widgets.len(), false);
        for (i, widget) in widgets.iter().enumerate() {
            if let Some(before) = before.as_mut() {
                before.advance();
            }
            let element = after.as_mut().and_then(Iterator::next);
            let parent_reset = tree.parents[i].is_some_and(|parent| reset[parent]);
            let (node, was) = self.place(widget, found[i], i, parent_reset, &mut report);
            reset[i] = was.is_none();
            if let Some(pos) = was {
                // Phần tử cũ của nút: vị trí của nó trong cây đã áp lần trước.
                let pair = before
                    .as_mut()
                    .and_then(|elements| elements.at(pos, i, before_len))
                    .zip(element);
                self.classify_kept(node, pair);
            }
            order.push(node);
        }
        // Cây cũ không khớp lần áp trước (khác số nút): nút giữ đời nhận `FRESH` và không được tính là đã phân loại. Số nút
        // của cây cũ chỉ biết sau khi đi hết nó, nên bit đã phân loại ở trên được hợp thêm `FRESH`: vì `classify` chỉ trả
        // bit trong `FRESH` (`debug_assert` ở trên), kết quả giống hệt việc không phân loại. Nút mới và nút bị đặt lại đã
        // mang `FRESH` trong khung bit này (`new_node`), nên hợp thêm không đổi chúng.
        if before.is_some_and(|before| !before.has_len(before_len)) {
            self.classified = 0;
            for &node in &order {
                if let Some(n) = self.nodes.get_mut(node) {
                    n.mark(frame, FRESH);
                }
            }
        }
        self.order = order;
        self.scratch_found = found;
        self.scratch_reset = reset;
        self.end_lives(&mut report, composing);
        report
    }

    /// Như [`apply`](Self::apply) khi cây mới chỉ khác cây của lần áp trước ở hàng của vài danh sách ảo, vừa được thay ngay trên cây
    /// (`rows`: hàng cũ; `spans`: đoạn của từng danh sách, từ [`ResolvedIds::refill`]). Kết quả giống `apply` với cây cũ, nhưng chỉ
    /// xét các danh sách đó và con cháu của chúng: phần còn lại của cây là chính nó, nên không nút nào ở đó đổi đời hay nhận bit. Nút
    /// đứng sau hàng chỉ được ghi lại vị trí (`Node::pos`), khi số hàng đổi.
    pub(crate) fn apply_rows<Msg>(
        &mut self,
        tree: &ResolvedTree<'_, Msg>,
        rows: &OldRows<Msg>,
        spans: &[RowSpan],
    ) -> ReconcileReport {
        let old_rows: usize = spans.iter().map(|span| span.old).sum();
        let new_rows: usize = spans.iter().map(|span| span.new).sum();
        if self.order.len() + new_rows != tree.widgets().len() + old_rows {
            debug_assert!(false, "cây không phải cây của lần áp trước");
            return self.apply(tree, None);
        }
        let mut report = ReconcileReport::default();
        let composing = self.focus.as_ref().and_then(|id| self.composition_of(id));
        self.classified = 0;
        self.reconciled = (spans.len() + new_rows) as u64;
        self.epoch += 1;
        let frame = self.bits_frame;
        let mut found = std::mem::take(&mut self.scratch_found);
        let mut reset = std::mem::take(&mut self.scratch_reset);
        let mut order = std::mem::take(&mut self.order);
        let lists = elements(tree.root())
            .filter_map(|element| rows.replaced(element).map(|old| (element, old)));
        // Số con cháu mới và cũ của các danh sách đã xét: `order` tới đây đã theo cây mới.
        let (mut gained, mut lost) = (0, 0);
        for (span, (list, old)) in spans.iter().zip(lists) {
            let at = span.list + gained - lost;
            let first = at + 1;
            let widgets = &tree.widgets()[first..first + span.new];
            self.find_live(widgets, &mut found);
            self.remove_unseen(&order[first..first + span.old], &mut report);
            let before: Vec<_> = old.iter().flat_map(elements).collect();
            let after = list.children().iter().flat_map(elements);
            reset.clear();
            reset.resize(span.new, false);
            let mut nodes = Vec::with_capacity(span.new);
            for (i, (widget, element)) in widgets.iter().zip(after).enumerate() {
                // Danh sách giữ đời, nên hàng (cha là danh sách) không bị đặt lại theo cha.
                let parent = tree.parents[first + i].and_then(|parent| parent.checked_sub(first));
                let parent_reset = parent.is_some_and(|parent| reset[parent]);
                let (node, was) =
                    self.place(widget, found[i], first + i, parent_reset, &mut report);
                reset[i] = was.is_none();
                if let Some(pos) = was {
                    let old = pos.checked_sub(span.list + 1).and_then(|i| before.get(i));
                    self.classify_kept(node, old.map(|old| (*old, element)));
                }
                nodes.push(node);
            }
            drop(order.splice(first..first + span.old, nodes));
            // Của chính danh sách, chỉ dãy con có thể đổi.
            self.classified += 1;
            if !same_child_keys(old, list.children())
                && let Some(n) = self.nodes.get_mut(order[at])
            {
                n.mark(frame, Invalidation::STRUCTURE);
            }
            gained += span.new;
            lost += span.old;
        }
        if spans.iter().any(|span| span.old != span.new) {
            let first = spans.first().map_or(0, |span| span.list);
            for (i, &node) in order.iter().enumerate().skip(first) {
                if let Some(n) = self.nodes.get_mut(node) {
                    n.pos = i;
                }
            }
        }
        self.order = order;
        self.scratch_found = found;
        self.scratch_reset = reset;
        self.end_lives(&mut report, composing);
        report
    }

    /// Lượt (1) của [`apply`](Self::apply): nút đang có của từng widget vào `found`, và đánh dấu chúng được thấy ở lần áp này.
    fn find_live(&mut self, widgets: &[ResolvedWidget], found: &mut Vec<Option<NodeId>>) {
        found.clear();
        for widget in widgets {
            let hit = self.index.get(&widget.id).copied();
            let live = hit.and_then(|node| self.nodes.get_mut(node).map(|n| (node, n)));
            found.push(live.map(|(node, n)| {
                n.seen = self.epoch;
                node
            }));
        }
    }

    /// Lượt (2) của [`apply`](Self::apply): gỡ các nút của `nodes` không được thấy ở lần áp này.
    fn remove_unseen(&mut self, nodes: &[NodeId], report: &mut ReconcileReport) {
        for &node in nodes {
            if self.nodes.get(node).is_some_and(|n| n.seen != self.epoch)
                && let Some(gone) = self.nodes.remove(node)
            {
                self.index.remove(&gone.id);
                self.retired_nodes.push(node);
                report.removed.push(gone.id);
            }
        }
    }

    /// Lượt (3) của [`apply`](Self::apply) cho một widget ở vị trí `pos`, `found` là nút đang có của nó: giữ, đặt lại hay thêm nút.
    /// Trả nút, và vị trí của nó trong cây cũ nếu nó giữ đời.
    fn place(
        &mut self,
        widget: &ResolvedWidget,
        found: Option<NodeId>,
        pos: usize,
        parent_reset: bool,
        report: &mut ReconcileReport,
    ) -> (NodeId, Option<usize>) {
        if let Some(node) = found
            && let Some(n) = self.nodes.get_mut(node)
            && n.tag == widget.tag
            && !parent_reset
        {
            return (node, Some(std::mem::replace(&mut n.pos, pos)));
        }
        let ended = found.and_then(|node| self.nodes.remove(node).map(|ended| (node, ended)));
        let fresh = match ended {
            Some((node, ended)) => {
                self.retired_nodes.push(node);
                report.reset.push(widget.id.clone());
                self.new_node(ended.id, widget.tag, pos)
            }
            None => {
                report.added.push(widget.id.clone());
                self.new_node(widget.id.clone(), widget.tag, pos)
            }
        };
        self.index.insert(widget.id.clone(), fresh);
        (fresh, None)
    }

    /// Đánh dấu bit cho nút giữ đời `node` theo phần tử cũ và mới của nó; không có, hay phần tử cũ khác loại với nút, thì `FRESH`.
    fn classify_kept<Msg>(&mut self, node: NodeId, pair: Option<(&Element<Msg>, &Element<Msg>)>) {
        let frame = self.bits_frame;
        let Some(n) = self.nodes.get_mut(node) else {
            return;
        };
        let bits = match pair.filter(|(old, _)| old.tag() == n.tag) {
            Some((old, new)) => {
                self.classified += 1;
                classify(old, new)
            }
            None => FRESH,
        };
        // Lượt sửa của `apply` khi cây cũ khác số nút dựa vào điều này.
        debug_assert!(FRESH.contains(bits), "classify ngoài FRESH: {bits:?}");
        n.mark(frame, bits);
    }

    /// Cuối một lần áp: dọn mọi thứ gắn với các đời vừa kết thúc trong `report`. `composing`: phiên soạn của ô focus lúc đầu lần áp.
    fn end_lives(
        &mut self,
        report: &mut ReconcileReport,
        composing: Option<(crate::widget_state::canvas::Life, String)>,
    ) {
        let mut gone: Vec<WidgetId> = report
            .removed
            .iter()
            .chain(&report.reset)
            .cloned()
            .collect();
        // Chủ capture không có trong cây mới (kể cả id chưa từng tồn tại) cũng bị hủy.
        if let Some(owner) = self.capture.owner()
            && !self.index.contains_key(owner)
        {
            gone.push(owner.clone());
        }
        // Đời của mọi id bị gỡ hoặc đặt lại (kể cả vì tổ tiên đổi loại, khi chính nó giữ id và loại) kết thúc: một
        // lời gọi cho mọi trạng thái canvas (lệnh vẽ, cỡ, IME, đã báo, chuỗi nhấp; `CanvasLife::retire`).
        self.canvas.retire(&gone);
        if !self.virtuals.is_empty() {
            for id in &gone {
                self.virtuals.remove(id);
            }
        }
        report.capture_cancelled = self.capture.widgets_removed(&gone);
        if self.hover.as_ref().is_some_and(|h| gone.contains(h)) {
            self.hover = None;
        }
        if self.focus.as_ref().is_some_and(|f| gone.contains(f)) {
            report.focus_cleared = self.focus.take();
            self.interrupted.0.extend(composing);
        }
    }

    /// Cấp một đời nút mới cho `id` ở vị trí `pos` của cây đang áp (state mặc định, thế hệ đời mới, băm khoá segment
    /// tính tại đây một lần, bit `FRESH` trong khung bit hiện tại; state "đã vẽ" là mặc định: đời mới chưa được vẽ).
    fn new_node(&mut self, id: WidgetId, tag: &'static str, pos: usize) -> NodeId {
        self.generations += 1;
        self.node_allocs += 1;
        let segment_hash = widget_hash(&id);
        self.nodes.insert(Node {
            id,
            tag,
            state: WidgetState::default(),
            generation: self.generations,
            segment_hash,
            seen: self.epoch,
            pos,
            bits: FRESH,
            bits_frame: self.bits_frame,
            painted: None,
            queued: false,
            touched: false,
        })
    }

    /// Mở một khung bit mới: bit của mọi nút (kể cả nút không có trong lần áp kế) coi như rỗng, danh sách đời đã kết
    /// thúc bị xoá. O(1). `UiApp` gọi ở đầu mỗi `RedrawRequested`.
    pub(crate) fn begin_frame_bits(&mut self) {
        self.bits_frame += 1;
        self.retired_nodes.clear();
    }

    /// Số nút mà lần áp gần nhất đã xét.
    pub(crate) fn reconciled(&self) -> u64 {
        self.reconciled
    }

    /// Số nút giữ đời được so bằng `invalidation::classify` ở lần áp gần nhất.
    pub(crate) fn classified(&self) -> u64 {
        self.classified
    }

    /// Hợp `PAINT` vào bit của `id` trong khung bit hiện tại (nguồn vẽ nằm ngoài `WidgetState`, ví dụ khung chữ của ô
    /// nhập, `UiApp::seal_invalidation`). Phải gọi **trước** [`seal_frame_bits`](Self::seal_frame_bits) của khung để bộ
    /// đếm tính nó. `id` không có trong runtime thì không làm gì.
    pub(crate) fn mark_paint(&mut self, id: &WidgetId) {
        let frame = self.bits_frame;
        if let Some(&node) = self.index.get(id)
            && let Some(n) = self.nodes.get_mut(node)
        {
            n.mark(frame, Invalidation::PAINT);
        }
    }

    /// Chốt bit của khung hiện tại, **ngay trước khi vẽ**, và trả số nút mang từng bit. Với mỗi nút của cây:
    /// - hợp `env` (thay đổi môi trường của khung, `invalidation::classify_env`, toàn cây; `UiApp` truyền
    ///   `invalidation::FRESH` khi chưa có lần vẽ thành công nào làm mốc);
    /// - `WidgetState` khác state **đã vẽ** (mốc của lần vẽ thành công gần nhất) thì hợp
    ///   `invalidation::classify_state(đã vẽ, hiện tại)`. Bắt được mọi đường đổi state (setter, `state_mut`), kể cả đổi
    ///   giữa hai khung mà không dựng lại `view` (hover, nhấn, cuộn): mọi đường đó mượn nút để ghi và bật
    ///   `Node::touched`, và chỉ nút có cờ được so (nút không cờ có state bằng mốc; state có `NaN` giữ cờ, nên cho bit ở
    ///   mọi khung, như khi so mọi nút). Mốc **không** đổi ở đây: nút được ghi
    ///   vào `unpainted`, và chỉ [`commit_painted`](Self::commit_painted), sau khi vẽ thành công, mới chép state thành mốc;
    /// - `focus_ring` (focus của cửa sổ đổi) thì nút đang focus nhận `PAINT` (vòng focus chỉ vẽ khi cửa sổ có focus), và
    ///   **mọi** canvas cũng vậy: painter của canvas nhận `window_focused` (`CanvasPaint::window_focused`, trong khoá đệm).
    ///
    /// O(N) bước (bit, bộ đếm); phép so state chỉ ở nút có `Node::touched`. Cấp phát ở đây: chỉ `unpainted.push`, một
    /// lượt cho mỗi nút có state đổi mà chưa có mục, cộng
    /// một lượt cho mỗi nút chưa có mục mà một setter ghi mục ([`set_text_scroll_x`](Self::set_text_scroll_x),
    /// [`set_text_scroll_y`](Self::set_text_scroll_y), [`set_area_caret`](Self::set_area_caret)) đổi state (nút đã có mục
    /// thì không ghi lần nữa, `Node::queued`: mỗi nút tối đa một mục mỗi khung). `unpainted` giữ dung lượng giữa các khung
    /// (`commit_painted` và `discard_painted` rút bằng `drain(..)`, giữ dung lượng), nên chỉ cấp phát khi
    /// **số mục** trong một khung vượt mức cao nhất đã có; khung không có mục nào thì không cấp phát. Lần chép thành mốc ở
    /// `commit_painted` cấp phát riêng (xem đó).
    pub(crate) fn seal_frame_bits(
        &mut self,
        env: Invalidation,
        focus_ring: bool,
    ) -> InvalidationCounts {
        let frame = self.bits_frame;
        let focused = self
            .focus
            .as_ref()
            .filter(|_| focus_ring)
            .and_then(|id| self.index.get(id).copied());
        let mut counts = InvalidationCounts::default();
        for &node in &self.order {
            let Some(n) = self.nodes.get_mut(node) else {
                continue;
            };
            let mut bits = env;
            // Vạch của `dock` đổi tỉ lệ giữ tạm (chỉ vạch của `dock` giữ nó; `split_pane` giữ ở chính nó).
            let mut held_ratio = false;
            let painted = n.painted.as_deref().unwrap_or(&self.blank);
            debug_assert!(
                n.touched || n.state == *painted,
                "{}: state khác mốc mà không có cờ",
                n.id
            );
            if n.touched {
                if n.state != *painted {
                    bits |= classify_state(painted, &n.state);
                    held_ratio =
                        n.tag == SPLITTER_TAG && n.state.split_sizes != painted.split_sizes;
                    if !n.queued {
                        n.queued = true;
                        self.unpainted.push(node);
                    }
                } else {
                    n.touched = false;
                }
            }
            // Focus của cửa sổ: vòng focus của nút đang focus, và painter của mọi canvas (`CanvasPaint::window_focused`
            // là đầu vào của nó, nằm trong khoá đệm).
            if focused == Some(node) || (focus_ring && n.tag == CANVAS_TAG) {
                bits |= Invalidation::PAINT;
            }
            n.mark(frame, bits);
            counts.add(n.bits);
            // Chỗ của các ô do node `dock` tính. Cha đứng trước con trong `order` nên đã được đánh dấu và đếm.
            if held_ratio
                && let Some(parent) = n.id.parent()
                && let Some(&parent) = self.index.get(&parent)
                && let Some(p) = self.nodes.get_mut(parent)
                && !p.bits.contains(Invalidation::LAYOUT)
            {
                p.mark(frame, Invalidation::LAYOUT);
                counts.layout += 1;
            }
        }
        counts
    }

    /// Sau một lần vẽ **thành công**: state hiện tại của mọi nút trong `unpainted` (state khác mốc lúc chốt bit, và state
    /// mà khung chữ ghi sau khi vẽ: độ lệch cuộn ngang/dọc, khoá con trỏ đã đưa vào tầm nhìn) thành mốc "đã vẽ" của khung
    /// sau. Gọi sau `UiApp::commit_text_frames` (giá trị đã vẽ nằm trong state) và trước mọi thay đổi state của khung sau.
    ///
    /// Một lần chép mỗi mục (mỗi nút tối đa một mục). Cấp phát: `WidgetState` dùng `Clone` dẫn xuất, nên `clone_from` là
    /// bản mặc định (`*painted = state.clone()`), **không** dùng lại dung lượng của bản chụp cũ: mỗi lần chép một state có
    /// state soạn thảo (`edit`, chứa chuỗi) cấp phát chuỗi mới. Lần chép đầu của một đời cấp thêm hộp của bản chụp
    /// (`Node::painted`); các lần sau chép vào hộp đó.
    ///
    /// Cờ `Node::touched` chỉ tắt khi state bằng bản vừa chép: khác nhau chỉ có thể do `NaN`, và khi đó khung sau phải so
    /// (và cho bit) tiếp. Phép so này chỉ ở nút có mục, không ở lượt duyệt O(N) của mỗi khung.
    pub(crate) fn commit_painted(&mut self) {
        for node in self.unpainted.drain(..) {
            if let Some(n) = self.nodes.get_mut(node) {
                debug_assert!(n.queued, "unpainted: mục trùng của {}", n.id);
                n.queued = false;
                match &mut n.painted {
                    Some(painted) => (**painted).clone_from(&n.state),
                    None => n.painted = Some(Box::new(n.state.clone())),
                }
                n.touched = n.painted.as_deref() != Some(&n.state);
                #[cfg(test)]
                {
                    self.painted_copies += 1;
                }
            }
        }
    }

    /// Tổng số lần chép state thành mốc "đã vẽ" (test: một lần mỗi nút mỗi khung).
    #[cfg(test)]
    pub(crate) fn painted_copies(&self) -> u64 {
        self.painted_copies
    }

    /// Sau một lần vẽ **lỗi** (không có gì được vẽ) hay vẽ trên layout cũ: mốc "đã vẽ" giữ nguyên; nút còn khác mốc được
    /// `seal_frame_bits` của khung sau ghi mục lại.
    pub(crate) fn discard_painted(&mut self) {
        for node in self.unpainted.drain(..) {
            if let Some(n) = self.nodes.get_mut(node) {
                debug_assert!(n.queued, "unpainted: mục trùng của {}", n.id);
                n.queued = false;
            }
        }
    }

    /// Ghi nút `node` (state vừa đổi qua một setter) vào `unpainted` nếu nó chưa có mục: state đó thành mốc "đã vẽ" cùng
    /// lần vẽ thành công kế tiếp. Dùng cho state mà `UiApp` ghi **sau** khi vẽ (giá trị lần vẽ đó đã dùng), để nó không
    /// thành một thay đổi "mới" ở khung sau; gọi trước khi vẽ cũng đúng (khung kế vẫn so state với mốc lúc chốt bit).
    fn queue_painted(&mut self, node: NodeId) {
        if let Some(n) = self.nodes.get_mut(node)
            && !n.queued
        {
            n.queued = true;
            self.unpainted.push(node);
        }
    }

    /// Độ dài và dung lượng của bộ đệm `unpainted` (test: dung lượng dùng lại giữa các khung).
    #[cfg(test)]
    pub(crate) fn unpainted_buffer(&self) -> (usize, usize) {
        (self.unpainted.len(), self.unpainted.capacity())
    }

    /// Bit invalidation của đời `node` trong khung bit hiện tại (`NONE` nếu đời đã kết thúc hay chưa được đánh dấu ở
    /// khung này).
    #[cfg(test)]
    pub(crate) fn invalidation(&self, node: NodeId) -> Invalidation {
        self.nodes
            .get(node)
            .filter(|n| n.bits_frame == self.bits_frame)
            .map_or(Invalidation::NONE, |n| n.bits)
    }

    /// `NodeId` của các đời đã kết thúc trong khung bit hiện tại (gỡ, hay đời cũ của nút bị đặt lại).
    #[cfg(test)]
    pub(crate) fn retired_nodes(&self) -> &[NodeId] {
        &self.retired_nodes
    }

    fn node(&self, id: &WidgetId) -> Option<&Node> {
        self.index.get(id).and_then(|&node| self.nodes.get(node))
    }

    /// Nút của `id`, mượn để ghi state: bật `Node::touched` (state có thể khác mốc từ đây).
    fn node_mut(&mut self, id: &WidgetId) -> Option<&mut Node> {
        let node = *self.index.get(id)?;
        let n = self.nodes.get_mut(node)?;
        n.touched = true;
        Some(n)
    }

    /// Tổng số `NodeId` đã cấp từ khi tạo runtime (mỗi widget mới hoặc bị đặt lại ở `reconcile` một lần).
    pub(crate) fn node_allocs(&self) -> u64 {
        self.node_allocs
    }

    /// `NodeId` của đời hiện tại của widget `id`, nếu runtime đang theo dõi nó. Nơi gắn bộ nhớ đệm theo nút về sau.
    #[allow(
        dead_code,
        reason = "chưa có bộ nhớ đệm theo nút; test dùng để kiểm ánh xạ"
    )]
    pub(crate) fn node_id(&self, id: &WidgetId) -> Option<NodeId> {
        self.index.get(id).copied()
    }

    /// Widget của đời `node`, nếu đời đó còn sống (`None` khi đã bị gỡ hoặc đặt lại, kể cả khi ô đã được dùng lại).
    #[allow(
        dead_code,
        reason = "chưa có bộ nhớ đệm theo nút; test dùng để kiểm ánh xạ"
    )]
    pub(crate) fn node_widget(&self, node: NodeId) -> Option<&WidgetId> {
        self.nodes.get(node).map(|n| &n.id)
    }

    /// Khoá segment của vai trò `role` của đời `node` (băm của `WidgetId` tính một lần lúc cấp đời, trộn với vai trò);
    /// `None` nếu đời đã kết thúc.
    pub(crate) fn segment_key(&self, node: NodeId, role: SegmentRole) -> Option<u64> {
        self.nodes
            .get(node)
            .map(|n| crate::retained::segment_key(n.segment_hash, role))
    }

    /// Kiểm bất biến của bản đồ nút (test): mỗi mục ánh xạ trỏ tới một đời sống mang đúng id đó; số đời sống bằng số mục
    /// ánh xạ và bằng số nút của cây cuối; `order` gồm các đời sống, không lặp; focus và hover (nếu có) đang được theo
    /// dõi; arena không rò ô (`Arena::check`).
    #[cfg(test)]
    pub(crate) fn check_nodes(&self) -> Result<(), String> {
        self.nodes.check()?;
        for (id, &node) in &self.index {
            match self.nodes.get(node) {
                Some(n) if &n.id == id => {}
                Some(n) => return Err(format!("{id} trỏ tới đời của {}", n.id)),
                None => return Err(format!("{id} trỏ tới đời đã kết thúc {node:?}")),
            }
        }
        if self.nodes.len() != self.index.len() || self.order.len() != self.index.len() {
            return Err(format!(
                "{} đời sống, {} mục ánh xạ, {} nút trong thứ tự cây",
                self.nodes.len(),
                self.index.len(),
                self.order.len()
            ));
        }
        let mut distinct = HashSet::new();
        for &node in &self.order {
            if self.nodes.get(node).is_none() || !distinct.insert(node) {
                return Err(format!("thứ tự cây có {node:?} chết hoặc lặp"));
            }
        }
        for id in self.focus.iter().chain(&self.hover) {
            if !self.index.contains_key(id) {
                return Err(format!("focus/hover {id} không được theo dõi"));
            }
        }
        Ok(())
    }

    /// Số ô arena đã cấp (test: không rò ô dưới vòng quay thêm/gỡ).
    #[cfg(test)]
    pub(crate) fn slot_count(&self) -> usize {
        self.nodes.slot_count()
    }

    /// Id của cây đã reconcile gần nhất theo thứ tự duyệt trước (test).
    #[cfg(test)]
    pub(crate) fn tree_order(&self) -> Vec<WidgetId> {
        self.order
            .iter()
            .filter_map(|&node| self.nodes.get(node).map(|n| n.id.clone()))
            .collect()
    }

    /// Loại của widget `id` (test).
    #[cfg(test)]
    pub(crate) fn tag(&self, id: &WidgetId) -> Option<&'static str> {
        self.node(id).map(|n| n.tag)
    }

    /// Ảnh chụp có thứ tự ổn định của mọi trạng thái runtime (test): so hai runtime, hay một runtime trước/sau một lần
    /// dựng lỗi. Không gồm `NodeId` (nội bộ) và các bộ đệm dùng lại.
    #[cfg(test)]
    pub(crate) fn fingerprint(&self) -> String {
        let mut nodes: Vec<String> = self
            .order
            .iter()
            .filter_map(|&node| self.nodes.get(node))
            .map(|n| format!("{} {} {} {:?}", n.id, n.tag, n.generation, n.state))
            .collect();
        nodes.sort();
        format!(
            "nodes={nodes:#?}\ncapture={:?}\nfocus={:?}\nhover={:?}\noverlays={:?}\ngenerations={}\nscroll={:?}\nrelayout={}\ncanvas={}\nvirtuals={:?}",
            self.capture,
            self.focus,
            self.hover,
            self.overlays,
            self.generations,
            self.scroll_pending,
            self.relayout,
            self.canvas.fingerprint(),
            self.virtuals
                .iter()
                .map(|(id, state)| (id.to_string(), state))
                .collect::<std::collections::BTreeMap<_, _>>(),
        )
    }

    /// Experimental: The number of widgets with state.
    pub fn len(&self) -> usize {
        self.index.len()
    }

    /// Experimental: No widgets yet.
    pub fn is_empty(&self) -> bool {
        self.index.is_empty()
    }

    /// Experimental: Whether the widget is tracked by the runtime.
    pub fn contains(&self, id: &WidgetId) -> bool {
        self.index.contains_key(id)
    }

    /// Experimental: A widget's state.
    pub fn state(&self, id: &WidgetId) -> Option<&WidgetState> {
        self.node(id).map(|n| &n.state)
    }

    /// Experimental: A widget's mutable state.
    pub fn state_mut(&mut self, id: &WidgetId) -> Option<&mut WidgetState> {
        self.node_mut(id).map(|n| &mut n.state)
    }

    /// Experimental: The pointer capture state.
    pub fn capture(&self) -> &crate::capture::PointerCapture {
        &self.capture
    }

    /// Experimental: Mutable pointer capture (the caller does `begin`/`release`/cancel by event).
    pub fn capture_mut(&mut self) -> &mut crate::capture::PointerCapture {
        &mut self.capture
    }

    /// Chữ IME đang soạn ở ô nhập `id`, nếu có.
    pub(crate) fn composing_text(&self, id: &WidgetId) -> Option<String> {
        let edit = self.state(id)?.edit.as_ref()?;
        edit.preedit().map(|p| p.text.clone())
    }

    /// Đời của ô `id` cùng chữ IME đang soạn ở nó.
    fn composition_of(&self, id: &WidgetId) -> Option<(crate::widget_state::canvas::Life, String)> {
        self.life(id).zip(self.composing_text(id))
    }

    /// Ngắt phiên soạn đang mở ở ô `id`, nếu có: gỡ preedit khỏi ô, chữ dở chờ ở [`Self::take_interrupted`].
    pub(crate) fn interrupt_composition(&mut self, id: &WidgetId) {
        let Some(composing) = self.composition_of(id) else {
            return;
        };
        if let Some(mut edit) = self.state(id).and_then(|s| s.edit.clone()) {
            edit.apply(crate::text_edit::EditCommand::ClearPreedit);
            self.set_edit(id, Some(edit));
        }
        self.interrupted.0.push(composing);
    }

    /// Lấy phiên soạn bị ngắt sớm nhất chưa xử lý: ô (theo đời) và chữ dở của nó.
    pub(crate) fn take_interrupted(
        &mut self,
    ) -> Option<(crate::widget_state::canvas::Life, String)> {
        (!self.interrupted.0.is_empty()).then(|| self.interrupted.0.remove(0))
    }

    /// Đời hiện tại của widget `id` (id và thế hệ), nếu runtime đang theo dõi nó.
    pub(crate) fn life(&self, id: &WidgetId) -> Option<crate::widget_state::canvas::Life> {
        self.generation(id)
            .map(|generation| crate::widget_state::canvas::Life {
                id: id.clone(),
                generation,
            })
    }

    /// Thế hệ của đời hiện tại của widget `id`: cấp mới mỗi khi `reconcile` thấy nó xuất hiện hoặc đặt lại nó.
    pub(crate) fn generation(&self, id: &WidgetId) -> Option<u64> {
        self.node(id).map(|n| n.generation)
    }

    /// Trạng thái theo đời canvas (`paint` ghi bộ nhớ đệm qua `&UiRuntime`).
    pub(crate) fn canvas_life(&self) -> &crate::widget_state::canvas::CanvasLife {
        &self.canvas
    }

    /// Trạng thái theo đời canvas, có thể sửa (`dispatch`: đã báo, chuỗi nhấp).
    pub(crate) fn canvas_life_mut(&mut self) -> &mut crate::widget_state::canvas::CanvasLife {
        &mut self.canvas
    }

    /// Experimental: The widget holding keyboard focus, if any. Dropped (to `None`) when the widget is removed from the
    /// tree or reset at the next `reconcile`.
    pub fn focused(&self) -> Option<&WidgetId> {
        self.focus.as_ref()
    }

    /// Experimental: The pressable widget the pointer is over (disabled ones do not count), if any.
    pub fn hovered(&self) -> Option<&WidgetId> {
        self.hover.as_ref()
    }

    /// Ngăn xếp modal đang mở (xem [`OverlayEntry`]).
    pub(crate) fn overlays_mut(&mut self) -> &mut Vec<OverlayEntry> {
        &mut self.overlays
    }

    /// Đặt widget focus (cập nhật `WidgetState::focused`); `true` nếu có đổi. Id không có trong runtime bị
    /// coi như `None`.
    ///
    /// Setter **duy nhất** của focus, nên cũng là chỗ duy nhất gỡ preedit của ô nhập văn bản vừa mất focus (U8b r4):
    /// gỡ **ngay lúc** focus rời ô, không đợi cuối lô thông điệp, nên rời ô rồi quay lại cùng ô trong một lô (hai
    /// `on_message` gọi `UiCx::blur` rồi `UiCx::focus`) cũng vậy. Chữ dở không mất: nó chờ ở
    /// [`Self::take_interrupted`] để `UiApp` chốt vào đúng ô đó (ui#66).
    ///
    /// Vòng focus của widget mới hiện khi và chỉ khi lần input gần nhất không phải con trỏ (#150): mọi đường đổi focus (Tab,
    /// nhấp, `UiCx::focus`, modal mở hay đóng) theo cùng một quy tắc.
    pub(crate) fn set_focus(&mut self, id: Option<WidgetId>) -> bool {
        let id = id.filter(|i| self.index.contains_key(i));
        if self.focus == id {
            return false;
        }
        if let Some(old) = self.focus.take() {
            if let Some(entry) = self.node_mut(&old) {
                entry.state.focused = false;
                entry.state.focus_visible = false;
            }
            self.interrupt_composition(&old);
        }
        if let Some(new) = &id
            && let Some(entry) = self.node_mut(new)
        {
            entry.state.focused = true;
        }
        self.focus = id;
        self.row_untouched = self.pointer_last;
        self.show_focus_ring(!self.pointer_last);
        true
    }

    /// Bật hay tắt vòng focus của widget đang focus (`WidgetState::focus_visible`); `true` nếu có đổi (bit `PAINT`).
    pub(crate) fn show_focus_ring(&mut self, yes: bool) -> bool {
        if self.focus.is_none() || self.focus_visible() == yes {
            return false;
        }
        let focus = self.focus.clone();
        match focus.and_then(|id| self.node_mut(&id)) {
            Some(entry) => {
                entry.state.focus_visible = yes;
                true
            }
            None => false,
        }
    }

    /// Vòng focus của widget đang focus có hiện không; không có focus thì `false`.
    pub(crate) fn focus_visible(&self) -> bool {
        self.focus
            .as_ref()
            .and_then(|id| self.state(id))
            .is_some_and(|state| state.focus_visible)
    }

    /// Focus đến từ con trỏ và người dùng chưa tự đặt hàng hoạt động nào từ lúc đó.
    pub(crate) fn row_untouched(&self) -> bool {
        self.row_untouched
    }

    /// Người dùng vừa đặt hàng hoạt động.
    pub(crate) fn touch_row(&mut self) {
        self.row_untouched = false;
    }

    /// Ghi lại cách nhập vừa dùng: con trỏ (`true`) hay bàn phím.
    pub(crate) fn set_pointer_last(&mut self, pointer: bool) {
        self.pointer_last = pointer;
    }

    /// Experimental: The scroll offset (dp) the runtime holds for widget `id`, `None` if the widget is not in the
    /// runtime. For a `ScrollView` it is the value `layout` will apply at the next frame (after clamping to
    /// `[0, max_offset]`); after each frame is built, the value is already within that range. The **applied** offset
    /// (clamped and snapped to physical pixels) of the built frame is in
    /// [`LayoutNode::scroll`](crate::layouts::LayoutNode::scroll).
    pub fn scroll_offset(&self, id: &WidgetId) -> Option<f32> {
        self.node(id).map(|e| e.state.scroll_offset)
    }

    /// Đặt độ lệch cuộn (`WidgetState::scroll_offset`) của `id`: setter duy nhất của nó (H5), cho cả `ScrollView`
    /// (U7) lẫn dải tab của `TabBar` (U-TABS); `true` nếu có đổi. Có đổi thì khung kế tiếp phải layout lại
    /// (`needs_relayout`; với `TabBar` là siêu tập an toàn, như hàng `LAYOUT | PAINT` của `invalidation`). Id không có
    /// trong runtime: không làm gì.
    pub(crate) fn set_scroll_offset(&mut self, id: &WidgetId, offset: f32) -> bool {
        let Some(entry) = self.node_mut(id) else {
            return false;
        };
        // So từng bit: `NaN` thay `NaN` (cùng bit) không phải đổi, `0.0` thay `-0.0` là đổi. NaN ghi vào một `ScrollView`
        // vẫn đặt cờ layout lại, và lần layout đó kẹp nó về 0 (`scroll::sync_offsets`).
        if entry.state.scroll_offset.to_bits() == offset.to_bits() {
            return false;
        }
        entry.state.scroll_offset = offset;
        self.relayout = true;
        true
    }

    /// Vị trí so với cuối của vùng cuộn `id` (mặc định nếu không có trong runtime).
    pub(crate) fn end(&self, id: &WidgetId) -> EndState {
        self.node(id)
            .map_or_else(EndState::default, |n| n.state.end)
    }

    /// Đặt vị trí so với cuối của vùng cuộn `id`. Không xin layout: `away` chỉ đổi cùng độ lệch hay ngay trong một khung.
    pub(crate) fn set_end(&mut self, id: &WidgetId, end: EndState) {
        if self.end(id) != end
            && let Some(entry) = self.node_mut(id)
        {
            entry.state.end = end;
        }
    }

    /// `UiCx::scroll_to_end`: đưa vùng cuộn `id` về cuối ở lượt layout kế tiếp (độ lệch vô cực, layout kẹp về cuối của nội
    /// dung lúc đó) và cho nó bám cuối lại. `false` nếu `id` không phải vùng cuộn.
    pub(crate) fn scroll_to_end(&mut self, id: &WidgetId) -> bool {
        let scrolls = |tag| matches!(tag, "scroll_view" | "scroll_row");
        if !self.node(id).is_some_and(|n| scrolls(n.tag)) {
            return false;
        }
        self.scroll_intent(ScrollIntent::ScrollToEnd);
        self.set_scroll_offset(id, f32::INFINITY);
        self.set_end(
            id,
            EndState {
                away: false,
                ..self.end(id)
            },
        );
        true
    }

    /// Báo một nguồn thay đổi cuộn cho bộ phân xử ([`ScrollIntent::arbitrate`], bảng ở `crate::widgets::scroll`): mọi
    /// nguồn (con lăn, phím, nhấn/kéo thanh cuộn, focus đổi, `blur`, `scroll_into_view`) gọi hàm này **trước** khi đổi độ
    /// lệch. Còn yêu cầu đang chờ cần layout ([`PendingScroll::needs_layout`]) thì khung kế tiếp phải layout lại để thực
    /// hiện nó.
    pub(crate) fn scroll_intent(&mut self, intent: ScrollIntent) {
        self.scroll_pending = intent.arbitrate(std::mem::take(&mut self.scroll_pending));
        if self.scroll_pending.needs_layout() {
            self.relayout = true;
        }
    }

    /// Lấy (và xoá) yêu cầu cuộn đang chờ lúc chốt khung: đích cần cuộn tới, hoặc `None` nếu không có hay yêu cầu do
    /// focus mà đích không còn giữ focus ([`PendingScroll::take_for_frame`]).
    pub(crate) fn take_scroll_request(&mut self) -> Option<WidgetId> {
        self.scroll_pending.take_for_frame(self.focus.as_ref())
    }

    /// Lấy (và xoá) yêu cầu giữ con trỏ của ô vừa gõ trong tầm nhìn, sau khi khung đã dựng ([`PendingScroll::take_caret`]).
    pub(crate) fn take_caret_request(&mut self) -> Option<(WidgetId, bool)> {
        self.scroll_pending.take_caret(self.focus.as_ref())
    }

    /// Có đổi cuộn chưa được layout phản ánh không.
    pub(crate) fn needs_relayout(&self) -> bool {
        self.relayout
    }

    /// Layout vừa được tính theo state hiện tại.
    pub(crate) fn clear_relayout(&mut self) {
        self.relayout = false;
    }

    /// Đặt widget hover (cập nhật `WidgetState::hovered`); `true` nếu có đổi.
    pub(crate) fn set_hover(&mut self, id: Option<WidgetId>) -> bool {
        let id = id.filter(|i| self.index.contains_key(i));
        if self.hover == id {
            return false;
        }
        if let Some(old) = self.hover.take()
            && let Some(entry) = self.node_mut(&old)
        {
            entry.state.hovered = false;
            entry.state.hover_part = None;
        }
        if let Some(new) = &id
            && let Some(entry) = self.node_mut(new)
        {
            entry.state.hovered = true;
        }
        self.hover = id;
        true
    }

    /// Đặt state soạn thảo (`WidgetState::edit`) của `id`: setter duy nhất của nó (H5); `true` nếu có đổi. Chỉ đổi vẽ
    /// (hàng `PAINT` của `invalidation`), không xin layout lại. Id không có trong runtime: không làm gì.
    pub(crate) fn set_edit(
        &mut self,
        id: &WidgetId,
        edit: Option<crate::text_edit::TextEditState>,
    ) -> bool {
        match self.node_mut(id) {
            Some(entry) if entry.state.edit != edit => {
                entry.state.edit = edit;
                true
            }
            _ => false,
        }
    }

    /// Đặt độ lệch cuộn ngang của chữ (`WidgetState::text_scroll_x`) của `id`: setter duy nhất của nó (H5); `true` nếu có
    /// đổi (so từng bit, như `set_scroll_offset`). Chỉ đổi vẽ, không xin layout lại. `UiApp` gọi nó **sau** khi vẽ, với
    /// độ lệch mà lần vẽ đó đã dùng (khung của ô một dòng và ô nhiều dòng): nút đổi được ghi vào `unpainted`
    /// ([`queue_painted`](Self::queue_painted)) để giá trị này thành mốc "đã vẽ" (`commit_painted`), không thành một thay
    /// đổi "mới" ở khung sau. Nút đã có mục (state khác mốc lúc chốt bit, hay một setter khác của cùng khung) không được
    /// ghi lần nữa: mỗi nút một mục, một lần chép.
    pub(crate) fn set_text_scroll_x(&mut self, id: &WidgetId, x: f32) -> bool {
        let Some(&node) = self.index.get(id) else {
            return false;
        };
        match self.nodes.get_mut(node) {
            Some(entry) if entry.state.text_scroll_x.to_bits() != x.to_bits() => {
                entry.state.text_scroll_x = x;
                entry.touched = true;
                self.queue_painted(node);
                true
            }
            _ => false,
        }
    }

    /// Đặt độ lệch cuộn dọc của chữ (`WidgetState::text_scroll_y`) của `id`: setter duy nhất của nó (H5); `true` nếu có
    /// đổi (so từng bit). Chỉ đổi vẽ, không xin layout lại. Người gọi: con lăn trên ô nhiều dòng (trước khi vẽ: khung kế
    /// so state với mốc) và `UiApp::commit_text_frames` (**sau** khi vẽ, độ lệch khung đó đã vẽ). Như
    /// [`set_text_scroll_x`](Self::set_text_scroll_x): nút đổi được ghi vào `unpainted`, mỗi nút một mục.
    pub(crate) fn set_text_scroll_y(&mut self, id: &WidgetId, y: f32) -> bool {
        let Some(&node) = self.index.get(id) else {
            return false;
        };
        match self.nodes.get_mut(node) {
            Some(entry) if entry.state.text_scroll_y.to_bits() != y.to_bits() => {
                entry.state.text_scroll_y = y;
                entry.touched = true;
                self.queue_painted(node);
                true
            }
            _ => false,
        }
    }

    /// Đặt trạng thái con trỏ của ô nhiều dòng (`WidgetState::area_caret`) của `id`: setter duy nhất của nó (H5); `true`
    /// nếu có đổi. Chỉ đổi vẽ. Người gọi: sự kiện của ô (`text_area::respond`, trước khi vẽ) và
    /// `UiApp::commit_text_frames` (**sau** khi vẽ: khoá con trỏ mà khung đó đã đưa vào tầm nhìn). Như
    /// [`set_text_scroll_x`](Self::set_text_scroll_x): nút đổi được ghi vào `unpainted`, mỗi nút một mục.
    pub(crate) fn set_area_caret(
        &mut self,
        id: &WidgetId,
        caret: crate::widget_state::AreaCaret,
    ) -> bool {
        let Some(&node) = self.index.get(id) else {
            return false;
        };
        match self.nodes.get_mut(node) {
            Some(entry) if entry.state.area_caret != caret => {
                entry.state.area_caret = caret;
                entry.touched = true;
                self.queue_painted(node);
                true
            }
            _ => false,
        }
    }

    /// Đặt cỡ tạm của các ô (`WidgetState::split_sizes`) của `split_pane` `id`: setter duy nhất của nó (H5); `true` nếu có
    /// đổi, và khi đó khung kế tiếp phải layout lại. Id không có trong runtime: không làm gì.
    pub(crate) fn set_split_sizes(
        &mut self,
        id: &WidgetId,
        sizes: Option<std::sync::Arc<[f32]>>,
    ) -> bool {
        match self.node_mut(id) {
            Some(entry) if entry.state.split_sizes != sizes => {
                entry.state.split_sizes = sizes;
                self.relayout = true;
                true
            }
            _ => false,
        }
    }

    /// Đặt hình xem trước của lần kéo tab (`WidgetState::drop_preview`) trên `dock` `id`: setter duy nhất của nó (H5); `true` nếu có
    /// đổi (bit `PAINT`; layout không đọc nó).
    pub(crate) fn set_drop_preview(
        &mut self,
        id: &WidgetId,
        preview: Option<crate::engine::geometry::Rect>,
    ) -> bool {
        match self.node_mut(id) {
            Some(entry) if entry.state.drop_preview != preview => {
                entry.state.drop_preview = preview;
                true
            }
            _ => false,
        }
    }

    /// Vùng chọn của `RichText` `id` theo chữ `text` của khung vừa dựng (`None`: không chọn được): giữ hay bỏ theo
    /// [`TextSelection::on_text`].
    pub(crate) fn sync_rich_text(&mut self, id: &WidgetId, text: Option<&std::sync::Arc<str>>) {
        let Some(state) = self.state(id) else {
            return;
        };
        let next = match (&state.rich_text, text) {
            (Some(old), Some(text)) if std::sync::Arc::ptr_eq(&old.text, text) => return,
            (None, None) => return,
            (Some(old), Some(text)) => Some(old.on_text(text)),
            (None, Some(text)) => Some(TextSelection::new(text.clone())),
            (Some(_), None) => None,
        };
        if let Some(entry) = self.node_mut(id) {
            entry.state.rich_text = next;
        }
    }

    /// Đặt vùng chọn của `RichText` `id` từ `anchor` tới `caret` (byte, ranh giới grapheme của chữ), và bỏ vùng chọn của phần
    /// tử khác: cả cửa sổ có nhiều nhất một vùng chọn. `true` nếu có đổi.
    pub(crate) fn select_text(&mut self, id: &WidgetId, anchor: usize, caret: usize) -> bool {
        let Some(old) = self.state(id).and_then(|state| state.rich_text.as_ref()) else {
            return false;
        };
        let next = TextSelection {
            anchor,
            caret,
            ..old.clone()
        };
        let changed = next != *old;
        self.put_selection(id, next) | changed
    }

    /// Chọn cả chữ của `RichText` `id`; `false` nếu `id` không phải `RichText` chọn được.
    pub(crate) fn select_all_text(&mut self, id: &WidgetId) -> bool {
        let all = self.state(id).and_then(|state| state.rich_text.as_ref());
        let Some(all) = all.map(TextSelection::all) else {
            return false;
        };
        self.put_selection(id, all);
        true
    }

    /// Ghi vùng chọn của `id`; `true` nếu phải bỏ vùng chọn của phần tử khác.
    fn put_selection(&mut self, id: &WidgetId, selection: TextSelection) -> bool {
        let other = self.text_owner.take().filter(|other| other != id);
        let mut cleared = false;
        if let Some(entry) = other.as_ref().and_then(|other| self.node_mut(other))
            && let Some(old) = &mut entry.state.rich_text
        {
            cleared = old.selected().is_some();
            *old = old.collapsed();
        }
        self.text_owner = Some(id.clone());
        if let Some(entry) = self.node_mut(id) {
            entry.state.rich_text = Some(selection);
        }
        cleared
    }

    /// Đặt hàng hoạt động (`WidgetState::active_item`) của danh sách `id`; `true` nếu có đổi (cho bit `PAINT`: vòng focus
    /// của hàng). Không cần layout lại: hình học không phụ thuộc nó. Chỉ có hiệu lực với widget có trong runtime.
    pub(crate) fn set_active_item(&mut self, id: &WidgetId, active: Option<Key>) -> bool {
        match self.node_mut(id) {
            Some(entry) if entry.state.active_item != active => {
                entry.state.active_item = active;
                true
            }
            _ => false,
        }
    }

    /// Phần theo đời của danh sách ảo `id`; `None` khi `id` không phải danh sách ảo đã áp.
    pub(crate) fn virtual_state(&self, id: &WidgetId) -> Option<&VirtualState> {
        self.virtuals.get(id)
    }

    /// Chỗ vùng cuộn `id` phải giữ yên trong khung đang dựng.
    pub(crate) fn hold(&self, id: &WidgetId) -> Option<&Hold> {
        self.holds
            .iter()
            .find_map(|(of, hold)| (of == id).then_some(hold))
    }

    /// Đặt chỗ phải giữ yên cho các lượt layout sau của khung đang dựng; mỗi vùng cuộn lấy mục đầu tiên của nó.
    pub(crate) fn set_holds(&mut self, holds: Vec<(WidgetId, Hold)>) {
        self.holds = holds;
    }

    /// Ghi lưới của danh sách ảo `id` với chiều cao hàng mà lượt layout vừa rồi đo được.
    pub(crate) fn set_row_grid(&mut self, id: &WidgetId, grid: &RowGrid) {
        if let Some(state) = self.virtuals.get_mut(id) {
            state.grid = grid.clone();
        }
    }

    /// Ghi các hàng `rows` mà lần áp vừa rồi đã cấp node cho danh sách ảo `id`, trên lưới `grid`. Chỉ số hàng hoạt động dời theo
    /// `shift` (hàng `i` cũ nay là hàng `i + shift`); nó vẫn được kiểm bằng khoá (`VirtualState::active`).
    pub(crate) fn materialized(
        &mut self,
        id: &WidgetId,
        rows: std::ops::Range<usize>,
        grid: RowGrid,
        shift: isize,
    ) {
        debug_assert!(self.index.contains_key(id), "danh sách ảo chưa áp: {id}");
        let active = self.virtuals.get(id).and_then(|state| state.active);
        let active = active.and_then(|at| at.checked_add_signed(shift));
        self.virtuals
            .insert(id.clone(), VirtualState { rows, grid, active });
    }

    /// Đặt chỉ số của hàng hoạt động của danh sách ảo `id` (đi cùng [`set_active_item`](Self::set_active_item)).
    pub(crate) fn set_virtual_active(&mut self, id: &WidgetId, active: Option<usize>) {
        if let Some(state) = self.virtuals.get_mut(id) {
            state.active = active;
        }
    }

    /// Cộng số lời gọi closure của một danh sách ảo.
    pub(crate) fn count_virtual_calls(&mut self, calls: VirtualCalls) {
        let VirtualCalls { row, key_of, scans } = calls;
        self.virtual_calls.row += row;
        self.virtual_calls.key_of += key_of;
        self.virtual_calls.scans += scans;
    }

    /// Lấy ra số lời gọi đã cộng, đặt lại về 0.
    pub(crate) fn take_virtual_calls(&mut self) -> VirtualCalls {
        std::mem::take(&mut self.virtual_calls)
    }

    /// Đặt vùng con đang được trỏ (`WidgetState::hover_part`) của widget **đang hover**; `true` nếu có đổi.
    /// Không có widget hover thì không làm gì (`set_hover` đã xoá vùng con của widget cũ).
    pub(crate) fn set_hover_part(&mut self, part: Option<usize>) -> bool {
        let Some(node) = self.hover.as_ref().and_then(|id| self.index.get(id)) else {
            return false;
        };
        match self.nodes.get_mut(*node) {
            Some(entry) if entry.state.hover_part != part => {
                entry.state.hover_part = part;
                entry.touched = true;
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::Element;
    use crate::id::{Key, WidgetId};

    type El = Element<()>;

    fn ids(root: &El) -> Vec<String> {
        resolve_ids(root)
            .expect("không trùng khóa")
            .iter()
            .map(|w| w.id.to_string())
            .collect()
    }

    /// I7: phần theo đời của danh sách ảo chết cùng đời node (gỡ, hay đặt lại cùng id), và giữ qua lần áp giữ đời.
    #[test]
    fn virtual_state_dies_with_the_list_life() {
        use crate::components::kinds::virtual_list::{RowHeight, VirtualList, VirtualRow};
        use crate::widgets::list::ListHeader;

        let list = || {
            let rows = VirtualList::new(
                100,
                RowHeight::Fixed(28.0),
                |i| Key::new(format!("k{i}")),
                |i| VirtualRow::Header(ListHeader::new(format!("k{i}"), "x")),
            );
            El::column(vec![El::virtual_list(rows).with_key("l")])
        };
        let id = WidgetId::root().keyed_child("l".into());
        let grid = RowGrid {
            height: 28.0,
            total: 100,
            table: None,
        };
        let mut rt = UiRuntime::new();
        rt.reconcile(&list()).unwrap();
        assert_eq!(rt.virtual_state(&id), None, "chưa vật chất hoá");
        rt.materialized(&id, 5..20, grid.clone(), 0);
        rt.set_virtual_active(&id, Some(7));
        rt.reconcile(&list()).unwrap();
        let state = rt.virtual_state(&id).expect("giữ đời thì giữ");
        assert_eq!((state.rows.clone(), state.active), (5..20, Some(7)));
        rt.materialized(&id, 6..21, grid.clone(), 0);
        let state = rt.virtual_state(&id).expect("còn");
        assert_eq!((state.rows.clone(), state.active), (6..21, Some(7)));
        // Đặt lại: cùng id, loại khác.
        rt.reconcile(&El::column(vec![El::label("x").with_key("l")]))
            .unwrap();
        assert_eq!(rt.virtual_state(&id), None, "đổi loại");
        rt.reconcile(&list()).unwrap();
        assert_eq!(rt.virtual_state(&id), None, "đời mới bắt đầu rỗng");
        rt.materialized(&id, 5..20, grid, 0);
        rt.reconcile(&El::column(vec![])).unwrap();
        assert_eq!(rt.virtual_state(&id), None, "bị gỡ");
    }

    /// Hàng ngẫu nhiên: khoá, loại, thứ tự và con đều đổi giữa các lần; đôi khi trùng khoá.
    fn random_rows(below: &mut impl FnMut(usize) -> usize) -> Vec<El> {
        let mut keys: Vec<usize> = (0..7).collect();
        for i in (1..keys.len()).rev() {
            keys.swap(i, below(i + 1));
        }
        keys.truncate(below(7));
        if below(12) == 0 && !keys.is_empty() {
            keys.push(keys[0]);
        }
        let mut row = |k: usize| {
            let text = format!("{}", below(2));
            let element = match below(4) {
                0 => El::button(text, ()),
                1 => El::label(text),
                _ => {
                    let cells =
                        (0..below(3)).map(|i| El::label(text.clone()).with_key(i.to_string()));
                    El::column(vec![El::row(cells.collect()), El::label("x")])
                }
            };
            // Vài hàng không khoá: id theo vị trí.
            if k == 6 {
                element
            } else {
                element.with_key(k.to_string())
            }
        };
        keys.into_iter().map(&mut row).collect()
    }

    /// Thay con của vài danh sách ảo của `tree`.
    fn replace_rows(tree: &mut El, below: &mut impl FnMut(usize) -> usize) -> OldRows<()> {
        let mut old = OldRows::new();
        let mut stack = vec![tree];
        while let Some(element) = stack.pop() {
            if matches!(element.kind(), ElementKind::VirtualList(_)) {
                if below(3) > 0 {
                    old.replace(element, random_rows(below));
                }
            } else {
                stack.extend(element.children_mut().iter_mut().rev());
            }
        }
        old
    }

    /// `apply_rows` so với `apply` cả cây trên bản sao của cây cũ: cùng báo cáo, state, đời, thứ tự, vị trí và bit của mọi nút; id sau
    /// `refill` bằng id phân giải lại từ đầu. Xen kẽ có lần áp cả cây với phần ngoài danh sách đổi, dựa vào vị trí mà `apply_rows` ghi.
    #[test]
    fn applying_only_the_replaced_rows_equals_applying_the_whole_tree() {
        use crate::components::kinds::virtual_list::{RowHeight, VirtualList, VirtualRow};
        let list = || {
            let key = |i: usize| Key::new(i.to_string());
            let row = move |i: usize| VirtualRow::content(key(i), El::label("r"));
            El::virtual_list(VirtualList::new(9, RowHeight::Fixed(10.0), key, row))
        };
        let (a, b, c) = (list(), list(), list());
        let view = |extra: usize| {
            let mut children: Vec<El> = (0..extra).map(|i| El::label(i.to_string())).collect();
            children.extend([
                El::scroll_view(vec![a.clone()]).with_key("a"),
                El::column(vec![El::button("b", ()), b.clone(), El::label("sau")]).with_key("b"),
                c.clone().with_key("c"),
                El::label("chân").with_key("chân"),
            ]);
            El::column(children)
        };
        let (mut rejected, mut kept, mut reset, mut unfocused) = (0, 0, 0, 0);
        for seed in 1..=60u64 {
            let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let mut below = |n: usize| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                usize::try_from((state >> 33) % n as u64).unwrap()
            };
            let mut tree = view(1);
            let (mut whole, mut part) = (UiRuntime::new(), UiRuntime::new());
            whole.reconcile(&tree).unwrap();
            part.reconcile(&tree).unwrap();
            for step in 0..25 {
                let ctx = format!("hạt {seed} bước {step}");
                let before = tree.clone();
                whole.begin_frame_bits();
                part.begin_frame_bits();
                let (want, got) = if below(4) == 0 {
                    tree = view(below(3));
                    let resolved = ResolvedTree::resolve(&tree).unwrap();
                    let want = whole.apply(&resolved, Some(&before));
                    (want, part.apply(&resolved, Some(&before)))
                } else {
                    let mut ids = ResolvedTree::resolve(&tree).unwrap().into_ids();
                    let old = replace_rows(&mut tree, &mut below);
                    let filled = ids.refill(&tree, &old);
                    let spans = match (filled, ResolvedTree::resolve(&tree)) {
                        (Ok(spans), Ok(_)) => spans,
                        (Err(got), Err(want)) => {
                            assert_eq!(got, want, "{ctx}");
                            old.restore(&mut tree);
                            assert_eq!(ids.widgets, resolve_ids(&tree).unwrap(), "{ctx}");
                            rejected += 1;
                            continue;
                        }
                        (got, want) => panic!("{ctx}: {got:?}, {:?}", want.err()),
                    };
                    let resolved = ResolvedTree::resolve(&tree).unwrap();
                    assert_eq!(ids.widgets, resolved.widgets, "{ctx}");
                    assert_eq!(ids.parents, resolved.parents, "{ctx}");
                    let want = whole.apply(&resolved, Some(&before));
                    let got = part.apply_rows(&ids.of(&tree), &old, &spans);
                    let rows: usize = spans.iter().map(|span| span.new + 1).sum();
                    assert_eq!(part.reconciled(), rows as u64, "{ctx}");
                    kept += usize::from(part.classified() > spans.len() as u64);
                    (want, got)
                };
                assert_eq!(got, want, "{ctx}");
                reset += got.reset.len();
                unfocused += usize::from(got.focus_cleared.is_some());
                assert_eq!(part.fingerprint(), whole.fingerprint(), "{ctx}");
                assert_eq!(part.check_nodes(), Ok(()), "{ctx}");
                let nodes = |runtime: &UiRuntime| -> Vec<_> {
                    let nodes = runtime.order.iter().enumerate();
                    nodes
                        .map(|(i, &node)| {
                            let n = runtime.nodes.get(node).unwrap();
                            assert_eq!(n.pos, i, "{ctx}: {}", n.id);
                            (n.id.clone(), n.tag, runtime.invalidation(node))
                        })
                        .collect()
                };
                assert_eq!(nodes(&part), nodes(&whole), "{ctx}");
                // Focus và hover vào nút bất kỳ, để lần sau có thể mất.
                let order = whole.tree_order();
                let (focus, hover) = (&order[below(order.len())], &order[below(order.len())]);
                for runtime in [&mut whole, &mut part] {
                    runtime.set_focus(Some(focus.clone()));
                    runtime.set_hover(Some(hover.clone()));
                }
            }
        }
        for seen in [rejected, kept, reset, unfocused] {
            assert!(seen > 20, "{rejected} {kept} {reset} {unfocused}");
        }
    }

    #[test]
    fn lone_root_gets_root_id() {
        let w = resolve_ids(&El::label("x")).unwrap();
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].id, WidgetId::root());
        assert_eq!(w[0].tag, "label");
    }

    #[test]
    fn root_key_does_not_change_root_id() {
        let w = resolve_ids(&El::label("x").with_key("k")).unwrap();
        assert!(w[0].id.is_root());
    }

    #[test]
    fn unkeyed_children_are_identified_by_position_in_preorder() {
        let tree = El::column(vec![
            El::label("a"),
            El::row(vec![El::label("b")]),
            El::label("c"),
        ]);
        assert_eq!(ids(&tree), ["/", "/#0", "/#1", "/#1/#0", "/#2"]);
    }

    #[test]
    fn keyed_children_are_identified_by_key() {
        let tree = El::column(vec![
            El::label("a").with_key("a"),
            El::label("b").with_key("b"),
        ]);
        assert_eq!(ids(&tree), ["/", "/@a", "/@b"]);
    }

    #[test]
    fn position_counts_only_unkeyed_siblings() {
        let tree = El::column(vec![
            El::label("k").with_key("k"),
            El::label("u0"),
            El::label("m").with_key("m"),
            El::label("u1"),
        ]);
        assert_eq!(ids(&tree), ["/", "/@k", "/#0", "/@m", "/#1"]);
    }

    #[test]
    fn reordering_keyed_siblings_keeps_the_same_ids() {
        let a = El::column(vec![
            El::label("1").with_key("one"),
            El::label("2").with_key("two"),
        ]);
        let b = El::column(vec![
            El::label("2").with_key("two"),
            El::label("1").with_key("one"),
        ]);
        let mut ia = ids(&a);
        let mut ib = ids(&b);
        assert_ne!(ia, ib, "thứ tự duyệt khác nhau");
        ia.sort();
        ib.sort();
        assert_eq!(ia, ib);
    }

    #[test]
    fn duplicate_key_in_same_parent_is_a_typed_error() {
        let tree = El::column(vec![
            El::label("a").with_key("dup"),
            El::label("b"),
            El::label("c").with_key("dup"),
        ]);
        let err = resolve_ids(&tree).unwrap_err();
        assert_eq!(
            err,
            ReconcileError::DuplicateKey {
                parent: WidgetId::root(),
                key: Key::new("dup"),
            }
        );
        assert!(err.to_string().contains("dup"));
    }

    #[test]
    fn duplicate_key_is_reported_with_its_nested_parent() {
        let tree = El::column(vec![
            El::row(vec![
                El::label("a").with_key("d"),
                El::label("b").with_key("d"),
            ])
            .with_key("r"),
        ]);
        match resolve_ids(&tree).unwrap_err() {
            ReconcileError::DuplicateKey { parent, key } => {
                assert_eq!(parent.to_string(), "/@r");
                assert_eq!(key, Key::new("d"));
            }
        }
    }

    #[test]
    fn same_key_under_different_parents_is_fine() {
        let tree = El::column(vec![
            El::row(vec![El::label("a").with_key("x")]).with_key("p"),
            El::row(vec![El::label("b").with_key("x")]).with_key("q"),
        ]);
        assert_eq!(ids(&tree), ["/", "/@p", "/@p/@x", "/@q", "/@q/@x"]);
    }
}

#[cfg(test)]
mod runtime_tests {
    use super::*;
    use crate::components::Element;
    use crate::id::{Key, WidgetId};

    type El = Element<()>;

    fn kid(k: &str) -> WidgetId {
        WidgetId::root().keyed_child(Key::new(k))
    }

    fn pos(n: usize) -> WidgetId {
        WidgetId::root().positional_child(n)
    }

    fn scroll_of(rt: &UiRuntime, id: &WidgetId) -> f32 {
        rt.state(id).expect("có state").scroll_offset
    }

    fn set_scroll(rt: &mut UiRuntime, id: &WidgetId, v: f32) {
        rt.state_mut(id).expect("có state").scroll_offset = v;
    }

    fn keyed_list(keys: &[&str]) -> El {
        El::column(
            keys.iter()
                .map(|k| El::scroll_view(vec![]).with_key(*k))
                .collect(),
        )
    }

    #[test]
    fn new_runtime_is_empty() {
        let rt = UiRuntime::new();
        assert_eq!(rt.len(), 0);
        assert!(rt.is_empty());
        assert_eq!(rt.capture().owner(), None);
    }

    #[test]
    fn first_reconcile_adds_every_widget_with_default_state() {
        let mut rt = UiRuntime::new();
        let report = rt.reconcile(&keyed_list(&["a", "b"])).unwrap();
        assert_eq!(report.added, [WidgetId::root(), kid("a"), kid("b")]);
        assert!(report.removed.is_empty() && report.reset.is_empty());
        assert_eq!(rt.len(), 3);
        assert_eq!(rt.state(&kid("a")), Some(&WidgetState::default()));
    }

    #[test]
    fn reconciling_same_tree_again_changes_nothing() {
        let mut rt = UiRuntime::new();
        let tree = keyed_list(&["a"]);
        rt.reconcile(&tree).unwrap();
        set_scroll(&mut rt, &kid("a"), 7.0);
        let report = rt.reconcile(&tree).unwrap();
        assert_eq!(report, ReconcileReport::default());
        assert_eq!(scroll_of(&rt, &kid("a")), 7.0);
    }

    #[test]
    fn keyed_widget_keeps_state_when_reordered_in_same_parent() {
        let mut rt = UiRuntime::new();
        rt.reconcile(&keyed_list(&["a", "b", "c"])).unwrap();
        set_scroll(&mut rt, &kid("a"), 1.0);
        set_scroll(&mut rt, &kid("b"), 2.0);
        set_scroll(&mut rt, &kid("c"), 3.0);
        let report = rt.reconcile(&keyed_list(&["c", "a", "b"])).unwrap();
        assert_eq!(report, ReconcileReport::default());
        assert_eq!(scroll_of(&rt, &kid("a")), 1.0);
        assert_eq!(scroll_of(&rt, &kid("b")), 2.0);
        assert_eq!(scroll_of(&rt, &kid("c")), 3.0);
    }

    #[test]
    fn unkeyed_widget_state_stays_with_the_position() {
        let mut rt = UiRuntime::new();
        let two = |a: &str, b: &str| El::column(vec![El::label(a), El::label(b)]);
        rt.reconcile(&two("x", "y")).unwrap();
        set_scroll(&mut rt, &pos(0), 9.0);
        rt.reconcile(&two("y", "x")).unwrap();
        assert_eq!(
            scroll_of(&rt, &pos(0)),
            9.0,
            "state theo vị trí, không theo nội dung"
        );
        assert_eq!(scroll_of(&rt, &pos(1)), 0.0);
    }

    #[test]
    fn inserting_before_an_unkeyed_sibling_shifts_its_state_by_position() {
        let mut rt = UiRuntime::new();
        rt.reconcile(&El::column(vec![El::label("a")])).unwrap();
        set_scroll(&mut rt, &pos(0), 4.0);
        let report = rt
            .reconcile(&El::column(vec![El::label("new"), El::label("a")]))
            .unwrap();
        assert_eq!(report.added, [pos(1)]);
        assert_eq!(scroll_of(&rt, &pos(0)), 4.0);
        assert_eq!(scroll_of(&rt, &pos(1)), 0.0);
    }

    #[test]
    fn vanished_widget_state_is_cleaned_at_next_reconcile() {
        let mut rt = UiRuntime::new();
        rt.reconcile(&keyed_list(&["a", "b"])).unwrap();
        set_scroll(&mut rt, &kid("b"), 5.0);
        let report = rt.reconcile(&keyed_list(&["a"])).unwrap();
        assert_eq!(report.removed, [kid("b")]);
        assert!(!rt.contains(&kid("b")));
        assert_eq!(rt.state(&kid("b")), None);
        assert_eq!(rt.len(), 2);
    }

    #[test]
    fn removing_a_subtree_removes_all_descendant_state() {
        let mut rt = UiRuntime::new();
        let with = El::column(vec![
            El::panel(vec![El::label("l"), El::row(vec![El::label("m")])]).with_key("p"),
        ]);
        rt.reconcile(&with).unwrap();
        assert_eq!(rt.len(), 5);
        let report = rt.reconcile(&El::column(vec![])).unwrap();
        assert_eq!(report.removed.len(), 4);
        assert_eq!(rt.len(), 1);
    }

    #[test]
    fn widget_that_returns_after_removal_starts_with_fresh_state() {
        let mut rt = UiRuntime::new();
        rt.reconcile(&keyed_list(&["a"])).unwrap();
        set_scroll(&mut rt, &kid("a"), 8.0);
        rt.reconcile(&keyed_list(&[])).unwrap();
        rt.reconcile(&keyed_list(&["a"])).unwrap();
        assert_eq!(scroll_of(&rt, &kid("a")), 0.0);
    }

    #[test]
    fn kind_change_at_same_id_resets_state() {
        let mut rt = UiRuntime::new();
        rt.reconcile(&El::column(vec![El::scroll_view(vec![]).with_key("w")]))
            .unwrap();
        set_scroll(&mut rt, &kid("w"), 6.0);
        let report = rt
            .reconcile(&El::column(vec![El::panel(vec![]).with_key("w")]))
            .unwrap();
        assert_eq!(report.reset, [kid("w")]);
        assert!(report.added.is_empty() && report.removed.is_empty());
        assert_eq!(scroll_of(&rt, &kid("w")), 0.0);
    }

    #[test]
    fn duplicate_key_is_an_error_and_leaves_runtime_untouched() {
        let mut rt = UiRuntime::new();
        rt.reconcile(&keyed_list(&["a", "b"])).unwrap();
        set_scroll(&mut rt, &kid("a"), 3.0);
        rt.capture_mut().begin(kid("b")).unwrap();
        let err = rt.reconcile(&keyed_list(&["a", "a"])).unwrap_err();
        assert!(matches!(err, ReconcileError::DuplicateKey { .. }));
        assert_eq!(rt.len(), 3);
        assert!(rt.contains(&kid("b")), "state cũ không bị dọn khi lỗi");
        assert_eq!(scroll_of(&rt, &kid("a")), 3.0);
        assert_eq!(rt.capture().owner(), Some(&kid("b")));
    }

    #[test]
    fn capture_is_cancelled_when_its_widget_is_removed() {
        let mut rt = UiRuntime::new();
        rt.reconcile(&keyed_list(&["a", "b"])).unwrap();
        rt.capture_mut().begin(kid("b")).unwrap();
        let report = rt.reconcile(&keyed_list(&["a"])).unwrap();
        assert_eq!(report.capture_cancelled, Some(kid("b")));
        assert_eq!(rt.capture().owner(), None);
    }

    #[test]
    fn capture_on_an_id_that_never_existed_is_cancelled_by_next_reconcile() {
        let mut rt = UiRuntime::new();
        rt.reconcile(&keyed_list(&["a"])).unwrap();
        rt.capture_mut().begin(kid("ghost")).unwrap();
        let report = rt.reconcile(&keyed_list(&["a"])).unwrap();
        assert_eq!(report.capture_cancelled, Some(kid("ghost")));
        assert_eq!(rt.capture().owner(), None);
    }

    #[test]
    fn parent_kind_change_resets_whole_subtree() {
        let tree = |outer: fn(Vec<El>) -> El| {
            outer(vec![
                El::column(vec![El::scroll_view(vec![]).with_key("deep")]).with_key("mid"),
            ])
            .with_key("top")
        };
        let mut rt = UiRuntime::new();
        let root = |inner: El| El::column(vec![inner]);
        rt.reconcile(&root(tree(El::panel))).unwrap();
        let deep = WidgetId::root()
            .keyed_child(Key::new("top"))
            .keyed_child(Key::new("mid"))
            .keyed_child(Key::new("deep"));
        set_scroll(&mut rt, &deep, 9.0);
        rt.capture_mut().begin(deep.clone()).unwrap();
        let report = rt.reconcile(&root(tree(El::column))).unwrap();
        assert_eq!(
            report.reset.len(),
            3,
            "cha đổi loại kéo theo cả hai con: {report:?}"
        );
        assert!(report.reset.contains(&deep));
        assert_eq!(scroll_of(&rt, &deep), 0.0, "state con bị đặt lại");
        assert_eq!(report.capture_cancelled, Some(deep));
    }

    #[test]
    fn unchanged_parent_keeps_children_state() {
        let mut rt = UiRuntime::new();
        let t = || {
            El::column(vec![
                El::panel(vec![El::scroll_view(vec![]).with_key("w")]).with_key("p"),
            ])
        };
        rt.reconcile(&t()).unwrap();
        let w = WidgetId::root()
            .keyed_child(Key::new("p"))
            .keyed_child(Key::new("w"));
        set_scroll(&mut rt, &w, 4.0);
        let report = rt.reconcile(&t()).unwrap();
        assert!(report.reset.is_empty());
        assert_eq!(scroll_of(&rt, &w), 4.0);
    }

    #[test]
    fn capture_is_kept_when_other_widgets_are_removed() {
        let mut rt = UiRuntime::new();
        rt.reconcile(&keyed_list(&["a", "b"])).unwrap();
        rt.capture_mut().begin(kid("a")).unwrap();
        let report = rt.reconcile(&keyed_list(&["a"])).unwrap();
        assert_eq!(report.capture_cancelled, None);
        assert_eq!(rt.capture().owner(), Some(&kid("a")));
    }

    #[test]
    fn capture_is_cancelled_when_its_widget_changes_kind() {
        let mut rt = UiRuntime::new();
        rt.reconcile(&El::column(vec![El::scroll_view(vec![]).with_key("w")]))
            .unwrap();
        rt.capture_mut().begin(kid("w")).unwrap();
        let report = rt
            .reconcile(&El::column(vec![El::panel(vec![]).with_key("w")]))
            .unwrap();
        assert_eq!(report.capture_cancelled, Some(kid("w")));
    }

    #[test]
    fn focus_is_cleared_when_the_focused_widget_is_removed_or_reset() {
        let mut rt = UiRuntime::new();
        rt.reconcile(&keyed_list(&["a", "b"])).unwrap();
        assert!(rt.set_focus(Some(kid("b"))));
        assert!(!rt.set_focus(Some(kid("b"))), "không đổi");
        assert_eq!(rt.focused(), Some(&kid("b")));
        assert!(rt.state(&kid("b")).unwrap().focused);
        assert!(!rt.state(&kid("a")).unwrap().focused);
        let report = rt.reconcile(&keyed_list(&["a"])).unwrap();
        assert_eq!(report.focus_cleared, Some(kid("b")));
        assert_eq!(rt.focused(), None);

        rt.reconcile(&El::column(vec![El::scroll_view(vec![]).with_key("w")]))
            .unwrap();
        rt.set_focus(Some(kid("w")));
        let report = rt
            .reconcile(&El::column(vec![El::panel(vec![]).with_key("w")]))
            .unwrap();
        assert_eq!(
            report.focus_cleared,
            Some(kid("w")),
            "đổi loại cũng bỏ focus"
        );
        assert!(!rt.state(&kid("w")).unwrap().focused);
    }

    #[test]
    fn focus_and_hover_survive_an_unrelated_reconcile_and_ignore_unknown_ids() {
        let mut rt = UiRuntime::new();
        let tree = keyed_list(&["a", "b"]);
        rt.reconcile(&tree).unwrap();
        rt.set_focus(Some(kid("a")));
        rt.set_hover(Some(kid("b")));
        assert_eq!(rt.hovered(), Some(&kid("b")));
        assert!(rt.state(&kid("b")).unwrap().hovered);
        let report = rt.reconcile(&tree).unwrap();
        assert_eq!(report.focus_cleared, None);
        assert_eq!(rt.focused(), Some(&kid("a")));
        assert_eq!(rt.hovered(), Some(&kid("b")));
        assert!(rt.set_focus(Some(kid("ghost"))), "a mất focus");
        assert_eq!(rt.focused(), None, "id lạ coi như bỏ focus");
        assert!(!rt.state(&kid("a")).unwrap().focused);
        rt.reconcile(&keyed_list(&["a"])).unwrap();
        assert_eq!(rt.hovered(), None, "hover của widget bị xóa cũng bị bỏ");
    }

    #[test]
    fn state_count_does_not_grow_with_churn() {
        let mut rt = UiRuntime::new();
        for round in 0..200 {
            let keys: Vec<String> = (round..round + 5).map(|i| format!("k{i}")).collect();
            let refs: Vec<&str> = keys.iter().map(String::as_str).collect();
            rt.reconcile(&keyed_list(&refs)).unwrap();
            assert_eq!(rt.len(), 6, "vòng {round}: root + 5 con, không rò state");
        }
    }

    /// Bản chụp "đã vẽ" nằm ngoài nút (`Node::painted` là hộp), nên `Node` không mang hai `WidgetState`: mọi lượt duyệt
    /// arena của đường dựng lại đụng ít bộ nhớ hơn. In cỡ để ghi chú đo dùng (`--nocapture`).
    #[test]
    fn a_node_holds_one_widget_state() {
        let (node, state) = (size_of::<Node>(), size_of::<WidgetState>());
        println!("size_of::<Node>() = {node}, size_of::<WidgetState>() = {state}");
        assert!(node < 2 * state, "Node {node} B, WidgetState {state} B");
    }

    /// Mọi đường ghi `WidgetState` bật `Node::touched` (chốt bit chỉ so state của nút có cờ): sau một lần chốt mốc, ghi
    /// qua từng đường làm khung kế mang bit trên đúng nút đó, và khung sau nữa (mốc đã chép) không mang bit. Gồm
    /// `set_hover_part` trên nút **vẫn** hover từ khung trước (con trỏ sang tab khác của cùng thanh, `commit_hover`):
    /// đường đó không qua `node_mut`, nên chỉ cờ do chính nó bật báo state đổi.
    #[test]
    fn every_state_write_reaches_the_next_seal() {
        use crate::text_edit::TextEditState;
        use crate::widgets::text_area::AreaCaret;
        type Write = fn(&mut UiRuntime, &WidgetId);
        let writes: [(&str, Write); 12] = [
            ("state_mut", |rt, id| {
                rt.state_mut(id).expect("có state").pressed = true;
            }),
            ("set_focus", |rt, id| {
                assert!(rt.set_focus(Some(id.clone())))
            }),
            ("show_focus_ring", |rt, id| {
                rt.set_focus(Some(id.clone()));
                assert!(rt.show_focus_ring(false));
            }),
            ("set_hover", |rt, id| {
                assert!(rt.set_hover(Some(id.clone())))
            }),
            ("set_hover_part", |rt, _| {
                assert!(rt.set_hover_part(Some(1)))
            }),
            ("set_scroll_offset", |rt, id| {
                assert!(rt.set_scroll_offset(id, 5.0));
            }),
            ("set_edit", |rt, id| {
                assert!(rt.set_edit(id, Some(TextEditState::new("a"))));
            }),
            ("set_active_item", |rt, id| {
                assert!(rt.set_active_item(id, Some(Key::new("x"))));
            }),
            ("set_text_scroll_x", |rt, id| {
                assert!(rt.set_text_scroll_x(id, 5.0));
            }),
            ("set_text_scroll_y", |rt, id| {
                assert!(rt.set_text_scroll_y(id, 5.0));
            }),
            ("set_area_caret", |rt, id| {
                assert!(rt.set_area_caret(id, AreaCaret::default().with_revealed_for_test()));
            }),
            ("set_split_sizes", |rt, id| {
                assert!(rt.set_split_sizes(id, Some([1.0, 2.0].into())));
            }),
        ];
        let id = pos(0);
        let seal = |rt: &mut UiRuntime| {
            rt.begin_frame_bits();
            rt.seal_frame_bits(Invalidation::NONE, false);
            let bits = bits_of(rt, &id);
            rt.commit_painted();
            bits
        };
        for (name, write) in writes {
            let mut rt = UiRuntime::new();
            rt.reconcile(&El::column(vec![El::scroll_view(vec![])]))
                .unwrap();
            if name == "set_hover_part" {
                // Nút đã hover từ khung trước: mốc có `hovered`.
                assert!(rt.set_hover(Some(id.clone())));
            }
            rt.seal_frame_bits(FRESH, true);
            rt.commit_painted();
            assert_eq!(seal(&mut rt), Invalidation::NONE, "{name}: mở đầu");
            write(&mut rt, &id);
            assert_ne!(seal(&mut rt), Invalidation::NONE, "{name}: ghi");
            assert_eq!(seal(&mut rt), Invalidation::NONE, "{name}: mốc đã chép");
        }
    }

    /// Tỉ lệ tạm của dock nằm ở state của vạch, còn chỗ của các ô do node `dock` tính: ghi hay bỏ tỉ lệ đó đánh dấu
    /// `LAYOUT` cho cả `dock` (quy tắc 4 của `invalidation`), và bộ đếm tính mỗi nút một lần.
    #[test]
    fn a_held_dock_ratio_marks_layout_on_the_dock() {
        use crate::widgets::dock::{Dock, DockSide, DockTab, DockTarget, DockTree};
        const LAYOUT: Invalidation = Invalidation::LAYOUT;
        let mut tree = DockTree::new([Key::new("a")]).expect("cây");
        let group = tree.group_of(&Key::new("a")).expect("nhóm");
        tree.insert(
            Key::new("b"),
            DockTarget::Beside {
                group,
                side: DockSide::Right,
            },
        )
        .expect("chia");
        let dock = Dock::new(&tree, |_| DockTab::new("x"), |_| El::label("x"), |_| ());
        let mut rt = UiRuntime::new();
        rt.reconcile(&El::dock(dock)).unwrap();
        let root = WidgetId::root();
        // Thứ tự cây: thanh tab, nội dung, vạch, thanh tab, nội dung.
        let splitter = rt
            .order
            .iter()
            .filter_map(|&n| rt.nodes.get(n))
            .find(|n| n.tag == SPLITTER_TAG)
            .map(|n| n.id.clone())
            .expect("vạch");
        rt.seal_frame_bits(FRESH, true);
        rt.commit_painted();
        for sizes in [Some([0.25].into()), Some([0.75].into()), None] {
            assert!(rt.set_split_sizes(&splitter, sizes));
            rt.begin_frame_bits();
            let counts = rt.seal_frame_bits(Invalidation::NONE, false);
            assert_eq!(bits_of(&rt, &splitter), LAYOUT);
            assert_eq!(bits_of(&rt, &root), LAYOUT);
            assert_eq!(counts.layout, 2);
            rt.commit_painted();
        }
        rt.begin_frame_bits();
        let counts = rt.seal_frame_bits(Invalidation::NONE, false);
        assert_eq!(
            (bits_of(&rt, &root), counts.layout),
            (Invalidation::NONE, 0)
        );
    }

    /// Quy tắc `NaN` của `invalidation` ("`NaN` không bằng chính nó nên luôn cho bit") đúng ở mọi khung, không chỉ ở khung
    /// ghi (Codex ur2-opt2-r1 #1): `NaN` ở từng trường số của `WidgetState`, qua `state_mut` và qua setter của trường, cho
    /// đúng hàng của `classify_state` ở mỗi lần chốt bit dù không ai ghi lại, mỗi khung một lần chép; vẽ lỗi cũng vậy. Ghi
    /// lại giá trị hữu hạn: một khung có bit, rồi rỗng. Cùng kết quả khi `debug_assert` bật (không panic) và tắt.
    #[test]
    fn a_nan_state_carries_its_bits_in_every_frame() {
        use crate::widgets::text_area::AreaCaret;
        const PAINT: Invalidation = Invalidation::PAINT;
        const LAYOUT_PAINT: Invalidation = Invalidation::LAYOUT.union(PAINT);
        type Write = fn(&mut UiRuntime, &WidgetId, f32);
        let writes: [(&str, Write, Invalidation); 8] = [
            (
                "state_mut.scroll_offset",
                |rt, id, v| rt.state_mut(id).expect("có state").scroll_offset = v,
                LAYOUT_PAINT,
            ),
            (
                "state_mut.text_scroll_x",
                |rt, id, v| rt.state_mut(id).expect("có state").text_scroll_x = v,
                PAINT,
            ),
            (
                "state_mut.text_scroll_y",
                |rt, id, v| rt.state_mut(id).expect("có state").text_scroll_y = v,
                PAINT,
            ),
            (
                "state_mut.area_caret",
                |rt, id, v| {
                    rt.state_mut(id).expect("có state").area_caret =
                        AreaCaret::default().with_goal_for_test(v);
                },
                PAINT,
            ),
            (
                "set_scroll_offset",
                |rt, id, v| assert!(rt.set_scroll_offset(id, v)),
                LAYOUT_PAINT,
            ),
            (
                "set_text_scroll_x",
                |rt, id, v| assert!(rt.set_text_scroll_x(id, v)),
                PAINT,
            ),
            (
                "set_text_scroll_y",
                |rt, id, v| assert!(rt.set_text_scroll_y(id, v)),
                PAINT,
            ),
            (
                "set_area_caret",
                |rt, id, v| {
                    assert!(rt.set_area_caret(id, AreaCaret::default().with_goal_for_test(v)));
                },
                PAINT,
            ),
        ];
        let id = pos(0);
        let seal = |rt: &mut UiRuntime| {
            rt.begin_frame_bits();
            rt.seal_frame_bits(Invalidation::NONE, false);
            bits_of(rt, &id)
        };
        for (name, write, want) in writes {
            let mut rt = UiRuntime::new();
            rt.reconcile(&El::column(vec![El::scroll_view(vec![])]))
                .unwrap();
            rt.seal_frame_bits(FRESH, true);
            rt.commit_painted();
            write(&mut rt, &id, f32::NAN);
            for frame in 0..3 {
                let copies = rt.painted_copies();
                assert_eq!(seal(&mut rt), want, "{name}: khung {frame}");
                rt.commit_painted();
                assert_eq!(rt.painted_copies() - copies, 1, "{name}: khung {frame}");
            }
            assert_eq!(seal(&mut rt), want, "{name}: khung vẽ lỗi");
            rt.discard_painted();
            assert_eq!(seal(&mut rt), want, "{name}: sau vẽ lỗi");
            rt.commit_painted();
            write(&mut rt, &id, 5.0);
            assert_eq!(seal(&mut rt), want, "{name}: giá trị hữu hạn");
            rt.commit_painted();
            assert_eq!(seal(&mut rt), Invalidation::NONE, "{name}: mốc đã chép");
        }
    }

    /// Cột các nhãn có khoá `(khoá, chữ)`.
    fn keyed_labels(items: &[(&str, &str)]) -> El {
        El::column(
            items
                .iter()
                .map(|&(key, text)| El::label(text).with_key(key))
                .collect(),
        )
    }

    /// Bit của widget `id` trong khung bit hiện tại.
    fn bits_of(rt: &UiRuntime, id: &WidgetId) -> Invalidation {
        rt.invalidation(rt.node_id(id).expect("có nút"))
    }

    /// Bước áp so mỗi nút giữ đời với phần tử cũ ở **vị trí cũ** của nó (`Node::pos`), không với phần tử cũ ở cùng vị trí
    /// với nó trong cây mới: `c` và `b` đổi chỗ, chỉ chữ của `b` đổi.
    #[test]
    fn a_moved_node_is_classified_against_its_own_old_element() {
        let old = keyed_labels(&[("a", "1"), ("b", "2"), ("c", "3")]);
        let new = keyed_labels(&[("a", "1"), ("c", "3"), ("b", "2 đổi")]);
        let mut rt = UiRuntime::new();
        rt.reconcile(&old).unwrap();
        rt.begin_frame_bits();
        rt.reconcile_from(&new, Some(&old)).unwrap();
        assert_eq!(rt.classified(), 4);
        assert_eq!(bits_of(&rt, &WidgetId::root()), classify(&old, &new));
        assert_eq!(bits_of(&rt, &kid("a")), Invalidation::NONE);
        assert_eq!(bits_of(&rt, &kid("c")), Invalidation::NONE, "c không đổi");
        let b = classify(&old.children()[1], &new.children()[2]);
        assert_ne!(b, Invalidation::NONE, "chữ của b đổi");
        assert_eq!(bits_of(&rt, &kid("b")), b);
    }

    /// Cây cũ khác số nút với lần áp trước (không phải cây của lần áp đó): mọi nút giữ đời nhận `FRESH`, không nút nào được
    /// tính là đã phân loại, kể cả khi phần tử ở vị trí cũ của nút cùng loại; cây cũ ngắn hơn hay dài hơn, nút không dời
    /// chỗ (không khoá) hay dời chỗ (đổi thứ tự có khoá).
    #[test]
    fn an_old_tree_of_another_size_gives_fresh_bits() {
        let applied = keyed_labels(&[("a", "1"), ("b", "2"), ("c", "3")]);
        let cases = [
            (
                "ngắn hơn",
                keyed_labels(&[("a", "1"), ("b", "2")]),
                &applied,
            ),
            ("chỉ gốc", El::column(vec![]), &applied),
            (
                "dài hơn",
                keyed_labels(&[("a", "1"), ("b", "2"), ("c", "3"), ("d", "4")]),
                &applied,
            ),
        ];
        let moved = keyed_labels(&[("a", "1"), ("c", "3"), ("b", "2")]);
        let moved_cases = [
            (
                "dời chỗ, ngắn hơn",
                keyed_labels(&[("a", "1"), ("b", "2")]),
                &moved,
            ),
            (
                "dời chỗ, dài hơn",
                keyed_labels(&[("a", "1"), ("b", "2"), ("c", "3"), ("d", "4")]),
                &moved,
            ),
        ];
        for (name, old, new) in cases.iter().chain(&moved_cases) {
            let mut rt = UiRuntime::new();
            rt.reconcile(&applied).unwrap();
            rt.begin_frame_bits();
            let report = rt.reconcile_from(*new, Some(old)).unwrap();
            assert!(
                report.added.is_empty() && report.removed.is_empty() && report.reset.is_empty()
            );
            assert_eq!(rt.classified(), 0, "{name}");
            for id in [WidgetId::root(), kid("a"), kid("b"), kid("c")] {
                assert_eq!(bits_of(&rt, &id), FRESH, "{name}: {id}");
            }
        }
        // Đối chứng: cây cũ đúng là cây đã áp thì mọi nút được phân loại (cây không đổi: không bit nào).
        let mut rt = UiRuntime::new();
        rt.reconcile(&applied).unwrap();
        rt.begin_frame_bits();
        rt.reconcile_from(&applied, Some(&applied)).unwrap();
        assert_eq!(rt.classified(), 4);
        for id in [WidgetId::root(), kid("a"), kid("b"), kid("c")] {
            assert_eq!(bits_of(&rt, &id), Invalidation::NONE, "{id}");
        }
    }
}

#[cfg(test)]
mod ui_tests {
    use super::*;
    use crate::components::{Element, ElementKind};

    #[derive(Debug, Clone, PartialEq)]
    enum Msg {
        Inc,
        Reset,
    }

    struct Counter {
        n: u32,
    }

    impl Ui for Counter {
        type Msg = Msg;

        fn update(&mut self, msg: Msg) {
            match msg {
                Msg::Inc => self.n += 1,
                Msg::Reset => self.n = 0,
            }
        }

        fn view(&self) -> Element<Msg> {
            let mut children = vec![
                Element::label(format!("n = {}", self.n)),
                Element::button("+", Msg::Inc).with_key("inc"),
            ];
            if self.n > 0 {
                children.push(Element::button("reset", Msg::Reset).with_key("reset"));
            }
            Element::column(children)
        }
    }

    fn press(tree: &Element<Msg>, key: &str) -> Option<Msg> {
        tree.children()
            .iter()
            .find(|c| c.key().is_some_and(|k| k.as_str() == key))
            .and_then(|c| match c.kind() {
                ElementKind::Button { on_press, .. } => on_press.clone(),
                _ => None,
            })
    }

    #[test]
    fn view_is_a_pure_function_of_model() {
        let c = Counter { n: 2 };
        assert_eq!(c.view(), c.view());
    }

    #[test]
    fn message_round_trip_updates_model_and_view() {
        let mut app = Counter { n: 0 };
        let mut rt = UiRuntime::new();
        rt.reconcile(&app.view()).unwrap();
        assert_eq!(rt.len(), 3);

        let msg = press(&app.view(), "inc").expect("nút + có thông điệp");
        app.update(msg);
        assert_eq!(app.n, 1);

        let report = rt.reconcile(&app.view()).unwrap();
        assert_eq!(report.added.len(), 1, "nút reset xuất hiện");
        assert_eq!(rt.len(), 4);

        app.update(press(&app.view(), "reset").unwrap());
        assert_eq!(app.n, 0);
        let report = rt.reconcile(&app.view()).unwrap();
        assert_eq!(report.removed.len(), 1, "nút reset biến mất, state bị dọn");
        assert_eq!(rt.len(), 3);
    }

    #[test]
    fn widget_state_survives_model_updates() {
        let mut app = Counter { n: 0 };
        let mut rt = UiRuntime::new();
        rt.reconcile(&app.view()).unwrap();
        let inc = WidgetId::root().keyed_child("inc".into());
        rt.state_mut(&inc).unwrap().hovered = true;
        app.update(Msg::Inc);
        rt.reconcile(&app.view()).unwrap();
        assert!(rt.state(&inc).unwrap().hovered);
    }

    /// Giới hạn đã ghi trong tài liệu: cây vài trăm tầng vẫn phân giải đúng (không panic, không tràn).
    #[test]
    fn a_few_hundred_levels_deep_tree_resolves() {
        let depth = 300;
        let mut tree = Element::<()>::label("leaf");
        for _ in 0..depth {
            tree = Element::<()>::column(vec![tree]);
        }
        let resolved = resolve_ids(&tree).expect("không có key trùng");
        assert_eq!(resolved.len(), depth + 1);
        let mut rt = UiRuntime::default();
        rt.reconcile(&tree).expect("reconcile cây sâu");
        assert_eq!(rt.len(), depth + 1);
    }
}
