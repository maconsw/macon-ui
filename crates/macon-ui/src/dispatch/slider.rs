//! Kéo và phím của `Slider` (U-FORMS).
//!
//! App giữ giá trị; ở đây chỉ có lần kéo đang giữ ([`SliderDrag`]) và giá trị vừa phát mà `view` chưa trả lời
//! ([`Sent`](super::sent::Sent)), không có giá trị tạm nào để vẽ. "Giá trị đổi" là khác giá trị vừa phát đó, chưa có thì khác giá trị của
//! app. Giá trị theo con trỏ tính từ hình của khung hiện tại, không cộng dồn từng lần rê, nên kéo quá một đầu rồi quay lại thì núm chỉ
//! rời đầu đó khi con trỏ về tới nó.
//!
//! | Sự kiện | `on_change` |
//! |---|---|
//! | nhấn trên núm ([`press`]) | không |
//! | nhấn trên rãnh ([`press`]) | ngay, nếu giá trị đổi |
//! | rê ([`drag_to`]), nhả ([`release`]) | nếu khác giá trị đã phát sau cùng của lần kéo |
//! | phím ([`key`]) | ngay, nếu giá trị đổi; không khi đang kéo |
//! | mất focus cửa sổ, nhấn mới, mất capture | không; lần kéo bị bỏ |

use super::{Behavior, Env, InputNode};
use crate::components::kinds::slider::Slider;
use crate::engine::geometry::Point;
use crate::engine::input::Key;
use crate::id::WidgetId;
use crate::widgets::slider::{on_thumb, travel};

/// Lần kéo núm đang giữ. Hoành độ tính từ mép trái của vùng nội dung.
#[derive(Debug, Clone)]
pub(super) struct SliderDrag {
    id: WidgetId,
    /// Con trỏ lúc nhấn, và giá trị lúc đó: con trỏ về đúng chỗ này thì giá trị về đúng số này, kể cả khi nó lệch bước.
    anchor: f32,
    base: f64,
    /// Con trỏ cách tâm núm bao nhiêu lúc nhấn.
    grab: f32,
    /// Giá trị app được biết sau cùng: đã phát, hoặc của app lúc nhấn. Sống qua các lần `view`, khác với `InputState::slider_sent`: app
    /// từ chối thì lần kéo không phát lại cùng một giá trị.
    sent: f64,
}

impl SliderDrag {
    /// Đang kéo núm của widget `id`.
    pub(super) fn holds(&self, id: &WidgetId) -> bool {
        self.id == *id
    }
}

/// Giá trị khi tâm núm ở `centre` trong vùng nội dung rộng `width`; `None` nếu núm không có chỗ để đi.
fn value_at<Msg>(spec: &Slider<Msg>, width: f32, centre: f32) -> Option<f64> {
    let (start, length) = travel(width);
    (length > 0.0).then(|| spec.at(f64::from(centre - start) / f64::from(length)))
}

/// Giá trị mà thao tác kế tiếp trên thanh trượt `id` tính từ đó.
fn latest<Msg>(env: &Env<'_, Msg>, id: &WidgetId, spec: &Slider<Msg>) -> f64 {
    let sent = env.input.slider_sent.get(id);
    sent.unwrap_or_else(|| spec.value())
}

/// Nhấn nút chính tại `position` trên `node` (đã giữ capture): bắt đầu kéo nếu nó là thanh trượt.
pub(super) fn press<Msg>(
    env: &mut Env<'_, Msg>,
    node: &InputNode<Msg>,
    position: Point,
) -> Vec<Msg> {
    let Behavior::Slider(spec) = &node.behavior else {
        return Vec::new();
    };
    let anchor = position.x - node.content.origin.x;
    if !anchor.is_finite() {
        return Vec::new();
    }
    let width = node.content.size.width;
    let (start, length) = travel(width);
    let value = latest(env, &node.id, spec);
    let centre = start + length * spec.fraction(value);
    let (base, grab) = if on_thumb(anchor, centre) {
        (value, anchor - centre)
    } else {
        (value_at(spec, width, anchor).unwrap_or(value), 0.0)
    };
    env.input.slider = Some(SliderDrag {
        id: node.id.clone(),
        anchor,
        base,
        grab,
        sent: base,
    });
    if base == value {
        return Vec::new();
    }
    env.input.slider_sent.set(&node.id, base);
    vec![spec.on_change.call(base)]
}

/// Con trỏ tới `position` khi đang kéo: thông điệp nếu giá trị đổi. Capture không còn thuộc thanh trượt thì bỏ lần kéo.
pub(super) fn drag_to<Msg>(env: &mut Env<'_, Msg>, position: Point) -> Vec<Msg> {
    let index = env.index;
    let Some(drag) = &mut env.input.slider else {
        return Vec::new();
    };
    if env.runtime.capture().owner() != Some(&drag.id) {
        env.input.slider = None;
        return Vec::new();
    }
    let Some(node) = index.node(&drag.id) else {
        return Vec::new();
    };
    let Behavior::Slider(spec) = &node.behavior else {
        return Vec::new();
    };
    let x = position.x - node.content.origin.x;
    if !x.is_finite() {
        return Vec::new();
    }
    let value = if x == drag.anchor {
        drag.base
    } else {
        value_at(spec, node.content.size.width, x - drag.grab).unwrap_or(drag.sent)
    };
    if value == drag.sent {
        return Vec::new();
    }
    drag.sent = value;
    env.input.slider_sent.set(&node.id, value);
    vec![spec.on_change.call(value)]
}

/// Nhả nút chính tại `position`: một lần rê cuối, rồi thôi kéo.
pub(super) fn release<Msg>(env: &mut Env<'_, Msg>, position: Point) -> Vec<Msg> {
    let messages = drag_to(env, position);
    env.input.slider = None;
    messages
}

/// Phím `key` trên thanh trượt `node` (dữ liệu `spec`) đang focus.
pub(super) fn key<Msg>(
    env: &mut Env<'_, Msg>,
    node: &InputNode<Msg>,
    spec: &Slider<Msg>,
    key: &Key,
) -> Vec<Msg> {
    // Lần kéo đã mất capture (cuộn khuất, modal) mà chưa có lần rê hay nhả nào thì không còn chặn phím.
    let owner = env.runtime.capture().owner();
    if env
        .input
        .slider
        .as_ref()
        .is_some_and(|drag| owner == Some(&drag.id))
    {
        return Vec::new();
    }
    let from = latest(env, &node.id, spec);
    let Some(value) = spec.after(from, key).filter(|&value| value != from) else {
        return Vec::new();
    };
    env.input.slider_sent.set(&node.id, value);
    vec![spec.on_change.call(value)]
}
