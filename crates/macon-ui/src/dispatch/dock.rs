//! Kéo thả tab của `dock` (ui#96), và phím tương ứng khi thanh tab đang focus.
//!
//! Lần kéo bắt đầu từ lần nhấn thân tab mà thanh tab đã nhận (`TabPresses`), khi con trỏ rời điểm nhấn quá [`THRESHOLD`]; trước đó
//! nó vẫn là cú nhấp. Bố cục là của app: kéo chỉ ghi **hình xem trước** (`WidgetState::drop_preview` của node `dock`, không gọi
//! `view`), và lúc nhả phát một `DockAction::Move`.
//!
//! | Chỗ thả (xét theo thứ tự) | Đích |
//! |---|---|
//! | mép ngoài của dock (dải [`EDGE`] bên trong, riêng mép trên [`TOP_EDGE`] vì thanh tab ở đó; [`OUTSIDE`] bên ngoài) | `Edge` |
//! | thanh tab của một nhóm (thắng mép trái, phải, dưới) | `Group`, chỗ chèn theo nửa tab |
//! | nội dung của một nhóm, cách một cạnh dưới một phần tư | `Beside` |
//! | giữa nội dung | `Group`, cuối thanh |
//!
//! Chỗ cũ của tab, vạch, và ngoài dock thì không có đích: không hình, nhả không phát gì. Lần kéo bị bỏ khi lần nhấn không còn hiệu lực
//! (thanh mất capture, tab biến mất, nhấn nút khác, cửa sổ mất focus, dock vô hiệu) hoặc bằng Esc ([`escape`]).

use super::{
    Behavior, Env, InputIndex, InputNode, InputState, PressSlot, TabButton, user_focus_visible,
};
use crate::components::kinds::dock::{DockCell, DockParts};
use crate::components::kinds::tabs::TabBar;
use crate::dock_model::{DockAction, DockSide, DockTarget, GroupId};
use crate::engine::geometry::{Point, Rect, Size};
use crate::engine::input::{Key, Modifiers, NamedKey, PhysicalKey};
use crate::id::{Key as PanelKey, WidgetId};
use crate::keyboard::KeyDest;
use crate::runtime::UiRuntime;
use crate::widgets::tabs::{TabFrames, TabTarget};

/// Con trỏ phải rời điểm nhấn quá chừng này (dp) thì lần nhấn mới thành lần kéo.
const THRESHOLD: f32 = 6.0;
/// Bề dày (dp) của dải mép ngoài ở trong dock.
const EDGE: f32 = 16.0;
/// Như [`EDGE`], cho mép trên.
const TOP_EDGE: f32 = 6.0;
/// Con trỏ ra ngoài dock tới chừng này (dp) vẫn là mép đó.
const OUTSIDE: f32 = 24.0;
/// Khoảng cách tới cạnh, theo phần của nội dung, mà thả ở đó là chia đôi nhóm.
const SPLIT_SHARE: f32 = 0.25;
/// Phần của dock mà hình xem trước của `Edge` phủ (tỉ lệ của `DockTree` cho ô mới ở mép).
const EDGE_SHARE: f32 = 0.25;
/// Bề rộng (dp) của vạch chỉ chỗ chèn trong thanh tab.
const CARET: f32 = 3.0;

/// Lần kéo tab đang giữ (nằm trong `InputState`).
#[derive(Debug, Clone)]
pub(super) struct TabDrag {
    dock: WidgetId,
    bar: WidgetId,
    panel: PanelKey,
    /// Điểm nhấn.
    from: Point,
    /// Đã quá ngưỡng: không còn là cú nhấp.
    moving: bool,
}

/// Một nhóm của `dock` trong chỉ mục.
struct Group<'a, Msg> {
    id: GroupId,
    node: &'a InputNode<Msg>,
    bar: &'a TabBar<Msg>,
    content: Rect,
}

/// Dock (không vô hiệu) là cha của thanh tab `bar`.
fn dock_of<'a, Msg>(
    index: &'a InputIndex<Msg>,
    bar: &InputNode<Msg>,
) -> Option<(usize, &'a InputNode<Msg>, &'a DockParts<Msg>)> {
    let at = bar.parent?;
    let node = &index.nodes[at];
    match &node.behavior {
        Behavior::Dock(parts) if !node.disabled => Some((at, node, parts)),
        _ => None,
    }
}

/// Các nhóm của dock ở chỉ số `dock`, theo thứ tự cây.
fn groups<'a, Msg>(
    index: &'a InputIndex<Msg>,
    dock: usize,
    parts: &'a DockParts<Msg>,
) -> Vec<Group<'a, Msg>> {
    let inside = &index.nodes[dock + 1..index.nodes[dock].end];
    let children: Vec<_> = inside.iter().filter(|n| n.parent == Some(dock)).collect();
    let cells = parts.cells.iter().filter_map(|cell| match *cell {
        DockCell::Group { id, child } => {
            let (node, content) = (*children.get(child)?, children.get(child + 1)?.rect);
            match &node.behavior {
                Behavior::TabBar(bar) => Some(Group {
                    id,
                    node,
                    bar,
                    content,
                }),
                _ => None,
            }
        }
        DockCell::Split { .. } => None,
    });
    cells.collect()
}

fn right(r: Rect) -> f32 {
    r.origin.x + r.size.width
}

fn bottom(r: Rect) -> f32 {
    r.origin.y + r.size.height
}

/// Phần `share` của `r` ở phía `side`.
fn side_of(r: Rect, side: DockSide, share: f32) -> Rect {
    let (w, h) = (r.size.width * share, r.size.height * share);
    let Point { x, y } = r.origin;
    match side {
        DockSide::Left => Rect::new(r.origin, Size::new(w, r.size.height)),
        DockSide::Right => Rect::new(Point::new(right(r) - w, y), Size::new(w, r.size.height)),
        DockSide::Top => Rect::new(r.origin, Size::new(r.size.width, h)),
        DockSide::Bottom => Rect::new(Point::new(x, bottom(r) - h), Size::new(r.size.width, h)),
    }
}

/// Cạnh của `r` gần `p` nhất và khoảng cách tới nó (âm khi `p` ở ngoài cạnh đó), theo đơn vị `unit(cạnh)`.
fn nearest(r: Rect, p: Point, unit: impl Fn(DockSide) -> f32) -> (DockSide, f32) {
    let sides = [
        (DockSide::Left, p.x - r.origin.x),
        (DockSide::Right, right(r) - p.x),
        (DockSide::Top, p.y - r.origin.y),
        (DockSide::Bottom, bottom(r) - p.y),
    ];
    let scaled = sides.map(|(side, d)| (side, d / unit(side)));
    let first = scaled[0];
    scaled
        .into_iter()
        .fold(first, |a, b| if b.1 < a.1 { b } else { a })
}

/// Đích và hình xem trước khi thả `panel` tại `p` (bảng ở đầu tệp).
fn target_at<Msg>(
    index: &InputIndex<Msg>,
    frames: &TabFrames,
    (dock, parts): (usize, &DockParts<Msg>),
    panel: &PanelKey,
    p: Point,
) -> Option<(DockTarget, Rect)> {
    let area = index.nodes[dock].rect;
    let groups = groups(index, dock, parts);
    let place = |group: &Group<'_, Msg>| {
        let mut tabs = group.bar.tabs().iter();
        tabs.position(|tab| tab.key == *panel)
    };
    let source = groups.iter().find(|group| place(group).is_some())?;
    let lone = source.bar.tabs().len() == 1;

    let outer = |side| match side {
        DockSide::Top => TOP_EDGE,
        DockSide::Left | DockSide::Right | DockSide::Bottom => EDGE,
    };
    let (side, depth) = nearest(area, p, outer);
    // `depth < 1`: trong dải của cạnh đó, hay ở ngoài nó. NaN không vào nhánh nào.
    let beyond = -depth * outer(side);
    if beyond > OUTSIDE {
        return None;
    }
    let over_bar = groups.iter().find(|group| group.node.rect.contains(p));
    if depth < 1.0 && (over_bar.is_none() || side == DockSide::Top) {
        // Bảng duy nhất của cả dock: mép nào cũng là chỗ cũ.
        let preview = side_of(area, side, EDGE_SHARE);
        return (!lone || groups.len() > 1).then_some((DockTarget::Edge(side), preview));
    }
    if let Some(group) = over_bar {
        let strip = &frames.get(&group.node.id)?.strip;
        let count = group.bar.tabs().len();
        let middle = |i: usize| {
            let tab = strip.tab_rect(i);
            tab.origin.x + tab.size.width / 2.0
        };
        let slot = (0..count).take_while(|&i| middle(i) <= p.x).count();
        let index = match place(group) {
            // Gỡ tab khỏi chỗ cũ thì các tab sau nó lùi một chỗ.
            Some(old) if slot > old => slot - 1,
            _ => slot,
        };
        if place(group) == Some(index) {
            return None;
        }
        let x = if slot < count {
            strip.tab_rect(slot).origin.x
        } else {
            right(strip.tab_rect(count.checked_sub(1)?))
        };
        let (bar, tabs) = (group.node.rect, strip.strip_rect());
        let x = (x - CARET / 2.0)
            .min(right(tabs) - CARET)
            .max(tabs.origin.x);
        let caret = Rect::new(
            Point::new(x, bar.origin.y),
            Size::new(CARET, bar.size.height),
        );
        let to = DockTarget::Group {
            group: group.id,
            index,
        };
        return Some((to, caret));
    }
    let group = groups.iter().find(|group| group.content.contains(p))?;
    let own = place(group);
    let content = group.content;
    let (side, share) = nearest(content, p, |side| match side {
        DockSide::Left | DockSide::Right => content.size.width,
        DockSide::Top | DockSide::Bottom => content.size.height,
    });
    if share < SPLIT_SHARE {
        let bar = group.node.rect;
        let whole = Rect::new(
            bar.origin,
            Size::new(bar.size.width, bottom(content) - bar.origin.y),
        );
        let to = DockTarget::Beside {
            group: group.id,
            side,
        };
        return (own.is_none() || !lone).then_some((to, side_of(whole, side, 0.5)));
    }
    let count = group.bar.tabs().len();
    let index = if own.is_some() { count - 1 } else { count };
    let to = DockTarget::Group {
        group: group.id,
        index,
    };
    (own != Some(index)).then_some((to, content))
}

/// Nhấn nút chính lên `node`, sau khi nó đã nhận capture: thân một tab của `dock` thì có thể thành lần kéo.
pub(super) fn press<Msg>(env: &mut Env<'_, Msg>, node: &InputNode<Msg>, position: Point) {
    let Some((bar, TabTarget::Tab(panel))) = env.input.presses.armed(TabButton::Primary) else {
        return;
    };
    let Some((_, dock, _)) = dock_of(env.index, node).filter(|_| *bar == node.id) else {
        return;
    };
    env.input.tab_drag = Some(TabDrag {
        dock: dock.id.clone(),
        bar: node.id.clone(),
        panel: panel.clone(),
        from: position,
        moving: false,
    });
}

/// Lần nhấn đã sinh ra lần kéo còn hiệu lực không.
fn alive(runtime: &UiRuntime, input: &InputState, drag: &TabDrag) -> bool {
    let armed = input.presses.armed(TabButton::Primary);
    armed.is_some_and(|(bar, target)| {
        *bar == drag.bar && matches!(target, TabTarget::Tab(key) if *key == drag.panel)
    }) && runtime.capture().owner() == Some(&drag.bar)
}

/// Đích tại `position` của lần kéo đang giữ (đã quá ngưỡng), kèm thông điệp sẽ phát nếu nhả ở đó.
fn drop_at<Msg>(env: &Env<'_, Msg>, position: Point) -> Option<(Msg, Rect)> {
    let drag = env.input.tab_drag.as_ref().filter(|drag| drag.moving)?;
    let (dock, _, parts) = dock_of(env.index, env.index.node(&drag.bar)?)?;
    let (to, preview) = target_at(env.index, env.frames, (dock, parts), &drag.panel, position)?;
    let panel = drag.panel.clone();
    let msg = parts.on_action.call(DockAction::Move { panel, to });
    Some((msg, preview))
}

/// Con trỏ tới `position`: quá ngưỡng thì bắt đầu kéo; đang kéo thì đổi hình xem trước.
pub(super) fn drag_to<Msg>(env: &mut Env<'_, Msg>, position: Point) {
    if settle(env.runtime, env.input) {
        env.host.request_redraw();
    }
    let Some(drag) = &mut env.input.tab_drag else {
        return;
    };
    let (dx, dy) = (position.x - drag.from.x, position.y - drag.from.y);
    drag.moving |= dx.hypot(dy) > THRESHOLD;
    let dock = drag.dock.clone();
    let preview = drop_at(env, position).map(|(_, preview)| preview);
    if env.runtime.set_drop_preview(&dock, preview) {
        env.host.request_redraw();
    }
}

/// Nhả nút chính tại `position`, trước khi capture và lần nhấn được nhả. `Some`: đó là lần thả (có thể không phát gì), không phải cú
/// nhấp.
pub(super) fn release<Msg>(env: &mut Env<'_, Msg>, position: Point) -> Option<Vec<Msg>> {
    drag_to(env, position);
    let dropped = drop_at(env, position).map(|(msg, _)| msg);
    let moving = env.input.tab_drag.as_ref().is_some_and(|drag| drag.moving);
    if cancel(env.runtime, env.input) {
        env.host.request_redraw();
    }
    moving.then(|| dropped.into_iter().collect())
}

/// Bỏ lần kéo đang giữ, không phát gì. `true` nếu hình xem trước vừa mất (cần một khung).
pub(super) fn cancel(runtime: &mut UiRuntime, input: &mut InputState) -> bool {
    let drag = input.tab_drag.take();
    drag.is_some_and(|drag| runtime.set_drop_preview(&drag.dock, None))
}

/// Bỏ lần kéo nếu lần nhấn của nó không còn hiệu lực ([`alive`]); gọi sau khi chốt một khung và trước mỗi bước kéo. `true` nếu cần
/// một khung.
pub(crate) fn settle(runtime: &mut UiRuntime, input: &mut InputState) -> bool {
    let drag = input.tab_drag.as_ref();
    drag.is_some_and(|drag| !alive(runtime, input, drag)) && cancel(runtime, input)
}

/// Esc khi đang kéo tab: bỏ lần kéo, và lần nhả sau đó không phải cú nhấp. `true` thì không ai khác nhận lần nhấn hay lần lặp này,
/// kể cả app; các lần lặp sau đó của phím cũng vậy, tới khi nhả.
pub(crate) fn escape<Msg>(
    env: &mut Env<'_, Msg>,
    key: &Key,
    physical: PhysicalKey,
    modifiers: Modifiers,
    repeat: bool,
) -> bool {
    if repeat && env.input.keyboard.is_muted(physical, key) {
        return true;
    }
    let moving = env.input.tab_drag.as_ref().is_some_and(|drag| drag.moving);
    if !moving || *key != Key::Named(NamedKey::Escape) {
        return false;
    }
    env.input.presses.cancel(TabButton::Primary);
    debug_assert!(!matches!(
        env.input.presses.primary,
        PressSlot::Armed { .. }
    ));
    cancel(env.runtime, env.input);
    env.host.request_redraw();
    // Phím giữ từ trước lần kéo giữ đích cũ cho lần nhả.
    if !repeat {
        env.input
            .keyboard
            .pressed(physical, key, modifiers, KeyDest::App);
    }
    env.input.keyboard.mute(physical, key);
    true
}

/// Phím trên thanh tab `node` của một dock, cho tab đang chọn: Ctrl+Shift+←/→ dời nó một chỗ trong thanh, quá đầu mút thì sang nhóm kế
/// (focus đi theo); Alt+Shift+mũi tên tách nó về phía đó của nhóm. `None`: không phải phím của dock.
pub(super) fn key<Msg>(
    env: &mut Env<'_, Msg>,
    node: &InputNode<Msg>,
    key: &Key,
    modifiers: Modifiers,
) -> Option<Vec<Msg>> {
    let Behavior::TabBar(bar) = &node.behavior else {
        return None;
    };
    let side = match key {
        Key::Named(NamedKey::ArrowLeft) => DockSide::Left,
        Key::Named(NamedKey::ArrowRight) => DockSide::Right,
        Key::Named(NamedKey::ArrowUp) => DockSide::Top,
        Key::Named(NamedKey::ArrowDown) => DockSide::Bottom,
        _ => return None,
    };
    if !modifiers.shift || modifiers.logo || modifiers.ctrl == modifiers.alt {
        return None;
    }
    let (dock, _, parts) = dock_of(env.index, node)?;
    let groups = groups(env.index, dock, parts);
    let own = groups.iter().position(|group| group.node.id == node.id)?;
    let (at, count) = (bar.selected_index()?, bar.tabs().len());
    let group = groups[own].id;
    let (to, focus) = if modifiers.alt {
        let to = DockTarget::Beside { group, side };
        ((count > 1).then_some(to), None)
    } else {
        let inside = |index| (Some(DockTarget::Group { group, index }), None);
        let across = |next: Option<&Group<'_, Msg>>, end: bool| match next {
            Some(next) => {
                let index = if end { next.bar.tabs().len() } else { 0 };
                let group = next.id;
                let to = DockTarget::Group { group, index };
                (Some(to), Some(next.node.id.clone()))
            }
            None => (None, None),
        };
        match side {
            DockSide::Left if at > 0 => inside(at - 1),
            DockSide::Left => across(own.checked_sub(1).and_then(|i| groups.get(i)), true),
            DockSide::Right if at + 1 < count => inside(at + 1),
            DockSide::Right => across(groups.get(own + 1), false),
            DockSide::Top | DockSide::Bottom => return None,
        }
    };
    let Some(to) = to else {
        return Some(Vec::new());
    };
    let panel = bar.tabs()[at].key.clone();
    let msg = parts.on_action.call(DockAction::Move { panel, to });
    if focus.is_some() {
        user_focus_visible(env, focus);
    }
    Some(vec![msg])
}
