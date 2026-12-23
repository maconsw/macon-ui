//! Kéo vạch của `split_pane` (U-SPLIT) và của `dock` (U-DOCK): lần kéo đang giữ, cỡ tạm của các ô, và lúc nào thì báo cho app.
//!
//! App giữ cỡ; runtime chỉ giữ **cỡ tạm** (`WidgetState::split_sizes`) trong hai khoảng: khi đang kéo, và từ lúc phát
//! `on_resize` tới lần dựng lại kế tiếp (app nhận cỡ rồi trả lại qua `view`; app bỏ qua thì cỡ cũ hiện lại). Ngoài hai khoảng
//! đó nó là `None`. Đổi cỡ tạm chỉ xin một khung layout lại, không gọi `view`.
//!
//! | Sự kiện | Cỡ tạm | `on_resize` |
//! |---|---|---|
//! | nhấn vạch ([`press`]) | giữ nguyên | không |
//! | rê ([`drag_to`]) | cỡ theo con trỏ | chỉ khi `live` và cỡ khác lần phát trước |
//! | nhả ([`release`]) | giữ tới lần dựng lại nếu lần phát sau cùng còn chờ nó, không thì bỏ ngay | một lần nếu cỡ khác lần phát trước |
//! | phím trên vạch ([`key`]) | giữ tới lần dựng lại | ngay, nếu cỡ đổi |
//! | mất focus cửa sổ, nhấn mới, mất capture ([`cancel`], [`abandon`]) | về cỡ đã phát nếu còn chờ dựng lại, không thì bỏ | không |
//! | dựng lại ([`settle`]) | giữ của lần đang kéo, bỏ mọi cỡ chờ khác | không |
//!
//! Cỡ theo con trỏ tính từ **điểm neo** (cỡ và toạ độ lúc nhấn), không cộng dồn từng lần rê: kéo quá `min` rồi quay lại thì
//! vạch chỉ rời mép khi con trỏ về tới nó. Điểm neo thuộc **nội dung**: `ScrollView` tổ tiên cuộn khi đang kéo thì đoạn cuộn
//! được cộng vào ([`scrolled`]), nên vạch vẫn ở dưới con trỏ. Con lăn gọi [`drag_to`] ngay; nguồn cuộn khác (phím, code app)
//! có hiệu lực ở lần rê hay lần nhả kế.
//!
//! Vạch của `dock` đi cùng bảng trên, với ba khác biệt ([`Owner::Dock`]): cỡ tạm là **một tỉ lệ** (đúng số sẽ báo cho app, nên
//! layout lúc kéo và sau khi dựng lại là cùng một phép tính), nằm ở state của **chính vạch** (một `dock` có nhiều chia độc lập),
//! và báo bằng `DockAction::Resize`, không có `live`.

use std::sync::Arc;

use super::{Behavior, Env, InputIndex, InputNode, InputState, set_pressed, stored_offset};
use crate::callback::Callback;
use crate::components::ElementKind;
use crate::components::kinds::dock::DockCell;
use crate::components::kinds::split::{SplitAxis, SplitSpec};
use crate::dock_model::{DockAction, MAX_RATIO, MIN_RATIO, SplitId};
use crate::engine::geometry::Point;
use crate::engine::input::{CursorIcon, Key, NamedKey};
use crate::id::WidgetId;
use crate::layouts::dock::DockFrame;
use crate::layouts::split::{SplitFrame, move_divider, pane_extents, resized};
use crate::runtime::{ResolvedTree, UiRuntime, elements};

/// Trạng thái kéo của cửa sổ (nằm trong `InputState`).
#[derive(Debug, Clone, Default)]
pub(super) struct SplitState {
    drag: Option<SplitDrag>,
    /// Các `split_pane` vừa phát `on_resize`: giữ cỡ tạm tới lần dựng lại kế tiếp.
    pending: Vec<WidgetId>,
}

impl SplitState {
    /// `id` là vạch đang được kéo.
    pub(super) fn holds(&self, id: &WidgetId) -> bool {
        self.drag.as_ref().is_some_and(|drag| drag.handle == *id)
    }
}

/// Một lần kéo. Chỉ có hiệu lực khi capture còn thuộc `handle`.
#[derive(Debug, Clone)]
struct SplitDrag {
    /// Node giữ cỡ tạm: `split_pane`, hoặc chính vạch trong `dock`.
    pane: WidgetId,
    handle: WidgetId,
    divider: usize,
    axis: SplitAxis,
    /// Toạ độ con trỏ dọc trục lúc nhấn.
    anchor: f32,
    /// [`scrolled`] lúc nhấn.
    scrolled: f32,
    /// Cỡ mọi ô lúc nhấn.
    base: Arc<[f32]>,
    /// Cỡ app đã biết: cỡ lúc nhấn, rồi cỡ của lần phát sau cùng.
    sent: Arc<[f32]>,
}

/// Một vạch cùng vùng chứa của nó.
struct Handle<'a, Msg> {
    /// Node giữ cỡ tạm ([`SplitDrag::pane`]).
    pane: &'a WidgetId,
    /// Chỗ của vạch trong dãy số của cỡ tạm.
    divider: usize,
    owner: Owner<'a, Msg>,
}

/// Vùng chứa của một vạch, và nghĩa của các số trong cỡ tạm.
enum Owner<'a, Msg> {
    /// `split_pane`: cỡ dp của mọi ô.
    Panes {
        spec: &'a SplitSpec<Msg>,
        frame: &'a SplitFrame,
    },
    /// `dock`: đúng một số, tỉ lệ của ô đầu.
    Dock {
        split: SplitId,
        ratio: f32,
        frame: DockFrame,
        on_action: &'a Callback<DockAction, Msg>,
    },
}

/// Vạch `node` và vùng chứa của nó. `None` với vạch nằm ngoài một `split_pane` hay `dock` (cây dựng tay): vạch đó không làm gì.
fn handle_of<'a, Msg>(
    index: &'a InputIndex<Msg>,
    node: &'a InputNode<Msg>,
) -> Option<Handle<'a, Msg>> {
    let ordinal = index.ordinals[index.position(&node.id)?];
    let parent = &index.nodes[node.parent?];
    if let Behavior::Dock(parts) = &parent.behavior {
        let frame = node.dock?;
        return parts.cells.iter().find_map(|cell| match *cell {
            DockCell::Split {
                id, ratio, child, ..
            } if child == ordinal => Some(Handle {
                pane: &node.id,
                divider: 0,
                owner: Owner::Dock {
                    split: id,
                    ratio,
                    frame,
                    on_action: &parts.on_action,
                },
            }),
            _ => None,
        });
    }
    let Behavior::SplitPane(spec) = &parent.behavior else {
        return None;
    };
    let divider = ordinal / 2;
    let frame = parent.split.as_deref()?;
    (ordinal % 2 == 1 && divider + 1 < spec.panes.len()).then_some(Handle {
        pane: &parent.id,
        divider,
        owner: Owner::Panes { spec, frame },
    })
}

impl<Msg> Handle<'_, Msg> {
    /// Cỡ của `sizes` chia lại cho chỗ của khung hiện tại; `None` khi không cùng số ô.
    fn fit(&self, sizes: &[f32]) -> Option<Vec<f32>> {
        match &self.owner {
            Owner::Panes { spec, frame } => {
                let panes = resized(&spec.panes, sizes)?;
                Some(pane_extents(frame.avail, &panes))
            }
            Owner::Dock { .. } => (sizes.len() == 1).then(|| sizes.to_vec()),
        }
    }

    /// Cỡ mọi ô lúc này: cỡ tạm nếu có, không thì cỡ của app. Khung đã vẽ có thể còn theo một cỡ tạm vừa bỏ, nên khi đó tính
    /// lại từ cỡ của app.
    fn current(&self, runtime: &UiRuntime) -> Vec<f32> {
        let held = runtime
            .state(self.pane)
            .and_then(|state| state.split_sizes.as_deref())
            .and_then(|sizes| self.fit(sizes));
        match (held, &self.owner) {
            (Some(sizes), _) => sizes,
            (None, Owner::Panes { spec, frame }) if frame.held => {
                pane_extents(frame.avail, &spec.panes)
            }
            (None, Owner::Panes { frame, .. }) => frame.extents.clone(),
            (None, Owner::Dock { ratio, .. }) => vec![*ratio],
        }
    }

    /// `sizes` với vạch này dời tới chỗ ô trước nó có cỡ `to(cỡ của ô đó theo sizes)`, dp.
    fn moved(&self, sizes: &[f32], to: impl FnOnce(f32) -> f32) -> Option<Arc<[f32]>> {
        let start = *sizes.get(self.divider)?;
        match &self.owner {
            Owner::Panes { spec, .. } => {
                let mut next = sizes.to_vec();
                move_divider(&mut next, &spec.panes, self.divider, to(start));
                self.fit(&next).map(Arc::from)
            }
            Owner::Dock { frame, .. } => {
                let first = to(frame.first(start));
                Some([moved_ratio(*frame, start, first)].into())
            }
        }
    }

    /// Phát ở mỗi lần cỡ đổi khi đang kéo.
    fn live(&self) -> bool {
        match &self.owner {
            Owner::Panes { spec, .. } => spec.live,
            Owner::Dock { .. } => false,
        }
    }

    /// Thông điệp báo `sizes` cho app.
    fn message(&self, sizes: &[f32]) -> Msg {
        match &self.owner {
            Owner::Panes { spec, .. } => spec.on_resize.call(sizes.to_vec()),
            Owner::Dock {
                split,
                ratio,
                on_action,
                ..
            } => on_action.call(DockAction::Resize {
                split: *split,
                ratio: sizes.first().copied().unwrap_or(*ratio),
            }),
        }
    }
}

/// Tỉ lệ để ô đầu của `frame` có cỡ `first` dp, trong khoảng mà mô hình nhận và không ô nào dưới cỡ nhỏ nhất. Vạch không dời
/// (kể cả vì đã ở mép hay không còn chỗ) thì trả nguyên `ratio`: tỉ lệ app giữ không bị ghi đè vì cửa sổ nhỏ.
fn moved_ratio(frame: DockFrame, ratio: f32, first: f32) -> f32 {
    let DockFrame { avail, mins } = frame;
    let lo = mins[0].max(avail * MIN_RATIO);
    let hi = (avail - mins[1]).min(avail * MAX_RATIO);
    if !first.is_finite() || lo > hi {
        return ratio;
    }
    let first = first.clamp(lo, hi);
    // Nhỏ hơn bước lưới của `DockFrame::first`: không phải một lần dời thấy được.
    if (first - frame.first(ratio)).abs() < 1.0 / 32.0 {
        return ratio;
    }
    (first / avail).clamp(MIN_RATIO, MAX_RATIO)
}

/// Hình con trỏ trên vạch. `axis` là trục xếp ô: `Row` (các cột, vạch dọc) đổi cỡ cột, `Column` đổi cỡ hàng.
pub(super) fn cursor_for(axis: SplitAxis) -> CursorIcon {
    match axis {
        SplitAxis::Row => CursorIcon::ColResize,
        SplitAxis::Column => CursorIcon::RowResize,
    }
}

fn along(axis: SplitAxis, p: Point) -> f32 {
    match axis {
        SplitAxis::Row => p.x,
        SplitAxis::Column => p.y,
    }
}

/// Tổng độ lệch cuộn dọc `axis` của các `ScrollView` chứa `node`. `ScrollView` chỉ cuộn dọc nên trục ngang luôn là 0.
fn scrolled<Msg>(
    index: &InputIndex<Msg>,
    runtime: &UiRuntime,
    node: &InputNode<Msg>,
    axis: SplitAxis,
) -> f32 {
    if axis == SplitAxis::Row {
        return 0.0;
    }
    let parent = |node: &&InputNode<Msg>| node.parent.map(|at| &index.nodes[at]);
    std::iter::successors(Some(node), parent)
        .filter_map(|node| {
            let max = node.scroll?.max_offset;
            Some(stored_offset(runtime, &node.id).clamp(0.0, max))
        })
        .sum()
}

/// Nhấn nút chính lên `node`, sau khi nó đã nhận capture: vạch thì bắt đầu kéo.
pub(super) fn press<Msg>(env: &mut Env<'_, Msg>, node: &InputNode<Msg>, position: Point) {
    let Some(axis) = axis_of(&node.behavior) else {
        return;
    };
    let anchor = along(axis, position);
    let Some(handle) = handle_of(env.index, node).filter(|_| anchor.is_finite()) else {
        return;
    };
    let base: Arc<[f32]> = handle.current(env.runtime).into();
    env.input.split.drag = Some(SplitDrag {
        pane: handle.pane.clone(),
        handle: node.id.clone(),
        divider: handle.divider,
        axis,
        anchor,
        scrolled: scrolled(env.index, env.runtime, node, axis),
        sent: Arc::clone(&base),
        base,
    });
}

/// Con trỏ tới `position` khi đang kéo: đặt cỡ tạm, và với `live` trả thông điệp nếu cỡ đổi. Capture không còn thuộc vạch thì
/// bỏ lần kéo.
pub(super) fn drag_to<Msg>(env: &mut Env<'_, Msg>, position: Point) -> Vec<Msg> {
    let index = env.index;
    let Some(drag) = &mut env.input.split.drag else {
        return Vec::new();
    };
    if env.runtime.capture().owner() != Some(&drag.handle) {
        if cancel(env.runtime, env.input) {
            env.host.request_redraw();
        }
        return Vec::new();
    }
    let at = along(drag.axis, position);
    let Some(node) = index.node(&drag.handle) else {
        return Vec::new();
    };
    let handle =
        handle_of(index, node).filter(|handle| handle.divider == drag.divider && at.is_finite());
    let Some(handle) = handle else {
        return Vec::new();
    };
    let content = scrolled(index, env.runtime, node, drag.axis) - drag.scrolled;
    let moved = |start: f32| start + (at - drag.anchor) + content;
    let Some(sizes) = handle.moved(&drag.base, moved) else {
        return Vec::new();
    };
    if env
        .runtime
        .set_split_sizes(&drag.pane, Some(Arc::clone(&sizes)))
    {
        env.host.request_redraw();
    }
    if handle.live() && sizes != drag.sent {
        drag.sent = Arc::clone(&sizes);
        let pane = drag.pane.clone();
        hold(env.input, pane);
        return vec![handle.message(&sizes)];
    }
    Vec::new()
}

/// Nhả nút chính tại `position`, **trước** khi capture được nhả: vị trí nhả cũng là một lần rê, rồi phát cỡ cuối nếu app chưa
/// biết nó.
pub(super) fn release<Msg>(env: &mut Env<'_, Msg>, position: Point) -> Vec<Msg> {
    let index = env.index;
    let mut messages = drag_to(env, position);
    let Some(drag) = env.input.split.drag.take() else {
        return messages;
    };
    let sizes = env
        .runtime
        .state(&drag.pane)
        .and_then(|state| state.split_sizes.clone());
    if let Some(sizes) = sizes.filter(|sizes| *sizes != drag.sent)
        && let Some(node) = index.node(&drag.handle)
        && let Some(handle) = handle_of(index, node)
    {
        messages.push(handle.message(&sizes));
    }
    if !messages.is_empty() {
        hold(env.input, drag.pane);
    } else if !env.input.split.pending.contains(&drag.pane) {
        env.runtime.set_split_sizes(&drag.pane, None);
    }
    messages
}

/// Quãng dời của một phím mũi tên, dp.
const KEY_STEP: f32 = 16.0;

/// Quãng mà `key` dời vạch, dp (Home/End: xa hơn mọi cỡ, `move_divider` dừng ở mép); `None` nếu vạch không dùng phím này.
pub(super) fn key_step(axis: SplitAxis, key: &Key) -> Option<f32> {
    match (axis, key) {
        (SplitAxis::Row, Key::Named(NamedKey::ArrowLeft))
        | (SplitAxis::Column, Key::Named(NamedKey::ArrowUp)) => Some(-KEY_STEP),
        (SplitAxis::Row, Key::Named(NamedKey::ArrowRight))
        | (SplitAxis::Column, Key::Named(NamedKey::ArrowDown)) => Some(KEY_STEP),
        (_, Key::Named(NamedKey::Home)) => Some(f32::MIN),
        (_, Key::Named(NamedKey::End)) => Some(f32::MAX),
        _ => None,
    }
}

/// Phím đổi cỡ trên vạch đang focus `node`: đặt cỡ tạm và phát ngay. Phím kế tiếp trước khi dựng lại tính từ cỡ tạm đó nên các
/// bước cộng dồn. Vạch đã ở mép, hay đang có lần kéo bằng chuột: nuốt phím, không phát.
pub(super) fn key<Msg>(env: &mut Env<'_, Msg>, node: &InputNode<Msg>, key: &Key) -> Vec<Msg> {
    let step = axis_of(&node.behavior).and_then(|axis| key_step(axis, key));
    let Some((handle, step)) = handle_of(env.index, node).zip(step) else {
        return Vec::new();
    };
    if env.input.split.drag.is_some() {
        return Vec::new();
    }
    let sizes = handle.current(env.runtime);
    let next = handle.moved(&sizes, |start| start + step);
    let Some(next) = next.filter(|next| next[..] != sizes[..]) else {
        return Vec::new();
    };
    env.runtime
        .set_split_sizes(handle.pane, Some(Arc::clone(&next)));
    hold(env.input, handle.pane.clone());
    env.host.request_redraw();
    vec![handle.message(&next)]
}

/// Trục của một vạch; `None` với mọi widget khác.
pub(super) fn axis_of<Msg>(behavior: &Behavior<Msg>) -> Option<SplitAxis> {
    if let Behavior::Splitter(axis) = behavior {
        Some(*axis)
    } else {
        None
    }
}

/// Giữ cỡ tạm của `pane` tới lần dựng lại kế tiếp.
fn hold(input: &mut InputState, pane: WidgetId) {
    if !input.split.pending.contains(&pane) {
        input.split.pending.push(pane);
    }
}

/// Bỏ lần kéo đang giữ, không phát gì: cỡ tạm về cỡ đã phát nếu lần phát đó còn chờ dựng lại, không thì bị bỏ. `true` nếu
/// cỡ tạm vừa đổi (cần một khung).
pub(super) fn cancel(runtime: &mut UiRuntime, input: &mut InputState) -> bool {
    let Some(drag) = input.split.drag.take() else {
        return false;
    };
    let waiting = input.split.pending.contains(&drag.pane);
    runtime.set_split_sizes(&drag.pane, waiting.then_some(drag.sent))
}

/// Sau khi chốt một khung: lần kéo mà vạch vừa mất capture (bị vô hiệu, modal mở, bị cắt hết) thì bị bỏ. `true` nếu cần một
/// khung nữa để cỡ cũ hiện lại.
pub(crate) fn abandon(runtime: &mut UiRuntime, input: &mut InputState) -> bool {
    let lost = input
        .split
        .drag
        .as_ref()
        .is_some_and(|drag| runtime.capture().owner() != Some(&drag.handle));
    lost && cancel(runtime, input)
}

/// Ngay sau khi áp một cây mới từ `view` và **trước** khi layout nó: cỡ chờ đã xong việc (cây mới mang cỡ của app), trừ cỡ
/// của lần đang kéo. Lần kéo bị bỏ, cùng capture, khi vùng chứa hay vạch không còn (hoặc bị đặt lại, `gone`), số ô hay trục đổi.
pub(crate) fn settle<Msg>(
    tree: &ResolvedTree<'_, Msg>,
    gone: &[WidgetId],
    runtime: &mut UiRuntime,
    input: &mut InputState,
) {
    if let Some(drag) = &input.split.drag {
        let same = |kind: &ElementKind<Msg>| match kind {
            ElementKind::SplitPane(spec) => {
                spec.axis == drag.axis && spec.panes.len() == drag.base.len()
            }
            // Vạch của `dock` tự giữ tỉ lệ; khoá của nó là id của chia nên trong cùng một cây, còn vạch là còn đúng chia đó (cây mới: xem `DockTree::from_spec`).
            ElementKind::Splitter(axis) => *axis == drag.axis,
            _ => false,
        };
        let mut widgets = tree.widgets().iter().zip(elements(tree.root()));
        let alive = !gone.contains(&drag.pane)
            && !gone.contains(&drag.handle)
            && widgets.any(|(widget, element)| widget.id == drag.pane && same(element.kind()));
        if !alive {
            let handle = drag.handle.clone();
            runtime.capture_mut().release(&handle);
            set_pressed(runtime, &handle, false);
            let lost = std::slice::from_ref(&handle);
            runtime.canvas_life_mut().click_lost(lost);
            cancel(runtime, input);
        }
    }
    let dragged = input.split.drag.as_ref().map(|drag| &drag.pane);
    for pane in std::mem::take(&mut input.split.pending) {
        if dragged != Some(&pane) {
            runtime.set_split_sizes(&pane, None);
        }
    }
}
