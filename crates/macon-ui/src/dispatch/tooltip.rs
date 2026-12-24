//! Chú thích ([`Element::tooltip`](crate::components::Element::tooltip)): phần tử nào, và lúc nào thì hiện. Hợp đồng cho app ở
//! `//!` của [`crate::widgets::tooltip`]; chỗ đặt và phần vẽ cũng ở đó.
//!
//! **Đích** là phần tử có chú thích mà nguồn thao tác **sau cùng** trỏ tới:
//! - con trỏ (rê thật sự dời, hay nhấn): phần tử trong cùng có chú thích trên đường leo từ nút trên cùng, trong phạm vi modal, kể
//!   cả phần tử vô hiệu; trên dải thanh cuộn thì không có;
//! - Tab, Shift+Tab, hợp phím thoát focus: chính widget vừa nhận focus, tới khi nó mất focus.
//!
//! | Pha | Tới | Khi |
//! |---|---|---|
//! | bất kỳ | `Waiting` | đích đổi sang một phần tử có chú thích (hẹn [`DELAY`]) |
//! | `Waiting` | `Shown` | hẹn đến hạn |
//! | `Waiting`, `Shown` | `Dismissed` | nhấn chuột, cuộn, nhấn phím, cửa sổ mất focus ([`observe`]) |
//!
//! `Dismissed` giữ tới khi đích đổi. Widget của nguồn bàn phím mất focus thì đích quay về con trỏ, cũng ở `Dismissed`. Nhấn, cuộn và mất focus cửa sổ cũng áp cho đích mới do chính sự kiện đó mang tới; nhấn phím thì
//! không, nên Tab hiện chú thích của widget kế. Đang có pointer capture thì đích đứng yên: nhả nút trên chính nó không hiện lại.
//!
//! Không bao giờ nuốt hay đổi sự kiện nào. Mọi thay đổi chỉ xin một khung **vẽ**, không đánh dấu dựng lại; [`sync`] chỉ xin khi
//! điều phải hiện khác điều đã vẽ, nên đứng yên thì không có khung hay hẹn nào.

use std::sync::Arc;
use std::time::Duration;

use super::{Env, InputIndex, InputState, scrollbar_at};
use crate::engine::geometry::Rect;
use crate::engine::input::ButtonState;
use crate::engine::platform::PlatformEvent;
use crate::id::WidgetId;

/// Khoảng con trỏ (hay focus) ở lại một phần tử trước khi chú thích hiện.
pub(crate) const DELAY: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    Waiting,
    Shown,
    Dismissed,
}

/// Trạng thái chú thích của cửa sổ (nằm trong `InputState`).
#[derive(Debug, Clone, Default)]
pub(crate) struct Tooltip {
    /// Widget vừa nhận focus bằng phím, khi đó là nguồn thao tác sau cùng; `None`: con trỏ.
    keyboard: Option<WidgetId>,
    target: Option<WidgetId>,
    /// Chỉ có nghĩa khi có `target`.
    phase: Phase,
    /// Sự kiện đang xử lý ẩn cả đích mới mà nó mang tới.
    hush: bool,
    /// Khung vẽ gần nhất đã tính tới một chú thích đang hiện.
    drawn: bool,
}

impl Tooltip {
    /// Widget nhận focus bằng phím.
    pub(super) fn focused(&mut self, id: Option<WidgetId>) {
        self.keyboard = id;
    }

    /// Phần tử có chú thích đang hiện.
    fn visible(&self) -> Option<&WidgetId> {
        self.target.as_ref().filter(|_| self.phase == Phase::Shown)
    }

    /// Hẹn đã đến hạn.
    pub(crate) fn fired(&mut self) {
        if self.phase == Phase::Waiting {
            self.phase = Phase::Shown;
        }
    }
}

/// Đầu mỗi sự kiện, **trước** khi vị trí con trỏ được cập nhật: đổi nguồn thao tác, và ẩn.
pub(crate) fn observe(input: &mut InputState, event: &PlatformEvent) {
    let tip = &mut input.tooltip;
    match event {
        PlatformEvent::PointerMoved { position } => {
            if input.pointer != Some(*position) {
                tip.keyboard = None;
            }
        }
        PlatformEvent::PointerButton {
            state: ButtonState::Pressed,
            ..
        } => {
            tip.keyboard = None;
            tip.phase = Phase::Dismissed;
            tip.hush = true;
        }
        PlatformEvent::Scroll { .. } | PlatformEvent::FocusChanged(false) => {
            tip.phase = Phase::Dismissed;
            tip.hush = true;
        }
        PlatformEvent::Key {
            state: ButtonState::Pressed,
            ..
        } => tip.phase = Phase::Dismissed,
        _ => {}
    }
}

/// Cuối mỗi sự kiện: [`update`], rồi xin khung khi điều phải hiện khác điều đã vẽ.
pub(crate) fn sync<Msg>(env: &mut Env<'_, Msg>) {
    update(env);
    let tip = &env.input.tooltip;
    if tip.visible().is_some() != tip.drawn {
        env.host.request_redraw();
    }
}

/// Tính lại đích rồi hẹn hay huỷ hẹn cho khớp. Gọi riêng ngay trước khi vẽ: khung đang vẽ chính là khung cần có.
pub(crate) fn update<Msg>(env: &mut Env<'_, Msg>) {
    let hush = std::mem::take(&mut env.input.tooltip.hush);
    // Widget nhận focus bằng phím đã mất focus: focus quay lại nó sau đó (modal đóng) không phải do người dùng dời tới. Con trỏ nằm
    // yên cũng vậy, nên đích mới dưới nó không hiện.
    let lost = env.input.tooltip.keyboard.is_some()
        && env.input.tooltip.keyboard.as_ref() != env.runtime.focused();
    if lost {
        env.input.tooltip.keyboard = None;
    }
    let mut restart = false;
    if hush || env.runtime.capture().owner().is_none() {
        let target = target(env.index, env.input).map(|at| env.index.nodes[at].id.clone());
        let tip = &mut env.input.tooltip;
        if tip.target != target {
            tip.target = target;
            tip.phase = if hush || lost {
                Phase::Dismissed
            } else {
                Phase::Waiting
            };
            restart = true;
        }
    }
    let tip = &env.input.tooltip;
    let waiting = tip.target.is_some() && tip.phase == Phase::Waiting;
    env.ui_timers.keep_tooltip(env.host, waiting, restart);
}

/// Chỉ số của đích hiện tại (bảng ở đầu module).
fn target<Msg>(index: &InputIndex<Msg>, input: &InputState) -> Option<usize> {
    if !index.has_tooltips {
        return None;
    }
    let has = |at: &usize| index.nodes[*at].tooltip.is_some();
    if let Some(id) = &input.tooltip.keyboard {
        let at = index.position(id)?;
        return Some(at).filter(has).filter(|_| index.in_scope(id));
    }
    let p = input.pointer?;
    if scrollbar_at(index, p).is_some() {
        return None;
    }
    let lo = index.range().start;
    std::iter::successors(index.top_at(p), |&at| {
        index.nodes[at].parent.filter(|&parent| parent >= lo)
    })
    .find(has)
}

/// Chú thích của khung sắp vẽ: phần tử, phần thấy được của nó, và chữ. Ghi lại là khung này đã tính tới nó, kể cả khi phần tử
/// không có vùng nào để đặt cạnh (đã cuộn khuất): không xin thêm khung cho tới khi có gì đổi.
pub(crate) fn to_draw<'a, Msg>(
    index: &'a InputIndex<Msg>,
    input: &mut InputState,
) -> Option<(&'a WidgetId, Rect, &'a Arc<str>)> {
    let tip = &mut input.tooltip;
    let node = tip.visible().and_then(|id| index.node(id));
    tip.drawn = tip.visible().is_some();
    let node = node.filter(|node| !node.empty)?;
    Some((&node.id, node.effective_hit_rect(), node.tooltip.as_ref()?))
}
