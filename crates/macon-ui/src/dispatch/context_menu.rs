//! Menu ngữ cảnh ([`Element::on_context_menu`](crate::components::Element::on_context_menu)): nút phải và phím nào xin menu,
//! phần tử nào nhận, và điểm báo cho app. Quy tắc lan ở mục "Menu ngữ cảnh" của `crate::dispatch`.
//!
//! | Sự kiện | Kết quả |
//! |---|---|
//! | nhấn nút phải, có phần tử nhận ([`pointer`]) | thông điệp ngay, `InputState::context_press` bật; app không thấy lần nhấn |
//! | nhả nút phải khi `context_press` | nuốt, kể cả khi con trỏ đã đi nơi khác hay cửa sổ vừa mất focus |
//! | nhấn nút phải khi đang có pointer capture, trên canvas có bộ nhận mà chính nó không đăng ký, hay không ai đăng ký | tới canvas hoặc app |
//! | phím ([`is_key`]) khi canvas có bộ nhận mà chính nó không đăng ký đang focus, hay không ai đăng ký | đi tiếp theo các bước của phím |
//!
//! Canvas có bộ nhận chỉ hỏi đăng ký của **chính nó**: đăng ký của tổ tiên không được lấy mất sự kiện mà bộ nhận đang chờ.

use super::{
    Behavior, Env, InputIndex, InputNode, ListStep, Routed, canvas_of, hit_rect, listening_canvas,
    scrollbar_at, with_rows,
};
use crate::engine::geometry::Point;
use crate::engine::input::{ButtonState, Key, Modifiers, NamedKey};
use crate::id::WidgetId;

/// Nút phải tại `position`; `None` khi menu ngữ cảnh không dùng sự kiện (nó đi tiếp như trước).
pub(super) fn pointer<Msg: Clone>(
    env: &mut Env<'_, Msg>,
    state: ButtonState,
    position: Point,
) -> Option<Routed<Msg>> {
    let held = std::mem::take(&mut env.input.context_press);
    if state == ButtonState::Released {
        return held.then(Routed::consumed);
    }
    let index = env.index;
    if env.runtime.capture().owner().is_some() {
        return None;
    }
    let message = match listening_canvas(index, env.runtime, position) {
        Some(canvas) => own_message(index.node(&canvas)?, position),
        None => {
            let from = match scrollbar_at(index, position) {
                Some(view) => index.position(&view.id),
                None => index.top_at(position),
            }?;
            message(index, from, position)
        }
    }?;
    env.input.context_press = true;
    Some(Routed::messages(vec![message]))
}

/// Phím xin menu ngữ cảnh: ContextMenu, hoặc Shift+F10; không kèm Ctrl/Alt/Logo.
pub(super) fn is_key(key: &Key, modifiers: Modifiers) -> bool {
    !(modifiers.ctrl || modifiers.alt || modifiers.logo)
        && match key {
            Key::Named(NamedKey::ContextMenu) => true,
            Key::Named(NamedKey::F10) => modifiers.shift,
            _ => false,
        }
}

/// Thông điệp của phím xin menu khi `focused` đang focus; điểm là góc dưới trái phần thấy được của nút xuất phát.
pub(super) fn key<Msg: Clone>(env: &mut Env<'_, Msg>, focused: &InputNode<Msg>) -> Option<Msg> {
    let index = env.index;
    if canvas_of(index, &focused.id).is_some_and(|(_, canvas)| canvas.listens()) {
        let from = index.position(&focused.id)?;
        return own_message(focused, corner(index, from)?);
    }
    let from = active_row(env, focused).or_else(|| index.position(&focused.id))?;
    message(index, from, corner(index, from)?)
}

/// Node của hàng hoạt động khi `list` là danh sách; `None` khi hàng không có node (danh sách ảo đã cuộn xa nó).
fn active_row<Msg: Clone>(env: &mut Env<'_, Msg>, list: &InputNode<Msg>) -> Option<usize> {
    if !matches!(list.behavior, Behavior::List(_)) {
        return None;
    }
    let row = with_rows(env.index, list, env.runtime, ListStep::Active)?;
    let id: WidgetId = list.id.keyed_child(row.key);
    env.index.position(&id)
}

/// Nút `from` rồi các tổ tiên của nó, trong phạm vi modal.
fn climb<Msg>(
    index: &InputIndex<Msg>,
    from: usize,
) -> impl Iterator<Item = &InputNode<Msg>> + use<'_, Msg> {
    let lo = index.range().start;
    std::iter::successors(Some(from), move |&at| {
        index.nodes[at].parent.filter(|&parent| parent >= lo)
    })
    .map(|at| &index.nodes[at])
}

fn message<Msg>(index: &InputIndex<Msg>, from: usize, at: Point) -> Option<Msg> {
    climb(index, from)
        .filter(|node| !node.disabled)
        .find_map(|node| own_message(node, at))
}

/// Thông điệp của đăng ký trên chính `node`, không hỏi tổ tiên.
fn own_message<Msg>(node: &InputNode<Msg>, at: Point) -> Option<Msg> {
    node.on_context_menu
        .as_ref()
        .map(|callback| callback.call(at))
}

/// Góc dưới trái phần thấy được của nút `from`; nút không có vùng (đã cuộn khuất) thì của tổ tiên gần nhất có.
fn corner<Msg>(index: &InputIndex<Msg>, from: usize) -> Option<Point> {
    climb(index, from).find(|node| !node.empty).map(|node| {
        let seen = hit_rect(node.rect, node.clip);
        Point::new(seen.origin.x, seen.origin.y + seen.size.height)
    })
}
