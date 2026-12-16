//! `ScrollView` dọc (U7): vẽ thanh cuộn, và hai bước chốt khung của cuộn (ghi độ lệch đã kẹp về runtime, thực hiện
//! yêu cầu "cuộn vào tầm nhìn").
//!
//! # Mô hình
//!
//! - **Trạng thái:** `WidgetState::scroll_offset` (dp, độ lệch của nội dung so với đỉnh vùng nhìn) nằm trong
//!   [`UiRuntime`]; chỉ setter `set_scroll_offset` đổi nó. `layout` đọc nó, kẹp vào `[0, max_offset]`, snap vào
//!   pixel vật lý và dời mọi hậu duệ lên đúng chừng đó ([`LayoutNode::scroll`](crate::layouts::LayoutNode::scroll)).
//!   Hình học trong `LayoutTree` (`rect`, `content`, `clip`) vì vậy đã là hình học **trên màn**: hit-test, vẽ và
//!   cắt dùng thẳng nó, không có phép đổi toạ độ nào khác.
//! - **Nguồn đổi:** con lăn (`dispatch::scroll`), phím khi `ScrollView` có focus, kéo thanh cuộn (capture), và
//!   `UiCx::scroll_into_view` / focus bằng phím (yêu cầu thực hiện ở `apply_request`). Mỗi lần đổi chỉ xin một khung
//!   **layout lại** (không dựng lại `view`: `UiRuntime::needs_relayout`). Mọi nguồn báo qua **một** bộ phân xử,
//!   `ScrollIntent::arbitrate` (bảng ở mục "Phân xử" dưới đây).
//!
//! # Phân xử (Codex u7-r1 #5, r2 #3, #4, r4 #1)
//!
//! Một lớp lỗi đã lặp lại bốn vòng: yêu cầu cuộn **đang chờ** khung kế tiếp (do focus tự sinh, hay `scroll_into_view`)
//! giao nhau với một thao tác chuột/phím đến trước khung đó. Cách chữa chung: mọi nguồn đổi độ lệch báo một
//! `ScrollIntent` **trước** khi đổi gì (với lần kéo: trước khi lấy điểm neo), và **một** hàm quyết định yêu cầu đang
//! chờ (`PendingScroll`, tối đa một cho cả cây) còn sống hay không. Quy tắc:
//!
//! 1. **Thao tác trực tiếp** (nhấn con trượt/dải, rê khi kéo, con lăn mà một `ScrollView` nhận, phím mà một `ScrollView`
//!    dùng) huỷ **mọi** yêu cầu đang chờ (cả do focus lẫn tường minh): người dùng vừa tự chọn chỗ xem, ý định sau cùng
//!    thắng. Con lăn hay phím không `ScrollView` nào nhận không phải thao tác cuộn.
//! 2. **Focus đổi bằng bàn phím/app** (Tab, Shift+Tab, hợp phím thoát, `UiCx::focus*`, kể cả `focus` cho widget chưa có)
//!    thay yêu cầu đang chờ bằng `Focus(đích)`; **`scroll_into_view`** thay nó bằng `Explicit(đích)`: giữa các yêu cầu
//!    tự động, lời gọi sau cùng thắng theo thứ tự gọi.
//! 3. **Focus đổi bằng chuột** và **`blur`** chỉ huỷ `Focus(_)`; `Explicit` giữ nguyên (không phải thao tác cuộn).
//!
//!    **(3b) Focus do modal đặt** (U-OVERLAY: widget ban đầu khi modal mở, đích trả về khi modal đóng; báo lúc chốt
//!    khung, sau focus đang chờ, và chỉ khi widget đó còn giữ focus) thay `None` và `Focus(_)` bằng `Focus(đích)`:
//!    `Focus(X)` đang chờ với X ≠ đích sẽ bị bỏ ở quy tắc 4 vì X không giữ focus, nên thay nó không mất gì;
//!    `Explicit(B)` giữ nguyên, vì `scroll_into_view` là lời gọi tường minh của app trong cùng lượt cập nhật còn focus
//!    của modal là mặc định.
//! 4. **Lúc chốt khung**: `Focus(X)` chỉ thực hiện khi X **đang giữ focus** (sau khi focus đang chờ đã được áp);
//!    `Explicit(B)` khi B có trong khung; rồi yêu cầu bị xoá (không chờ khung sau).
//! 5. **Lần kéo đang diễn ra** không đổi các quy tắc trên; nó chỉ **neo lại** (điểm neo = toạ độ lần rê trước, độ lệch =
//!    độ lệch runtime) ở lần rê kế tiếp khi độ lệch runtime khác giá trị lần kéo đã ghi (một nguồn khác đã đổi nó: con
//!    lăn, phím, yêu cầu đã thực hiện, kẹp khi nội dung co) hay hình học của con trượt đổi. Nhờ vậy nội dung không bao giờ
//!    nhảy ở lần rê.
//!
//! | nguồn mới \ đang chờ | không có | `Focus(X)` | `Explicit(B)` | khi đang kéo (thêm) |
//! |---|---|---|---|---|
//! | nhấn con trượt/dải (`ThumbPress`) | không có | **huỷ** (trước điểm neo) | **huỷ** | lần kéo cũ bị bỏ, lần mới neo tại chỗ nhấn |
//! | rê khi kéo (`ThumbDrag`) | — | huỷ | huỷ | neo lại nếu độ lệch/hình học đã đổi |
//! | con lăn được nhận (`Wheel`) | không có | huỷ | huỷ | áp; lần rê sau neo lại |
//! | phím cuộn (`Key`, nhấn và lặp) | không có | huỷ | huỷ | áp; lần rê sau neo lại |
//! | focus đổi bằng phím/app (`KeyboardFocus(Y)`) | `Focus(Y)` | `Focus(Y)` | `Focus(Y)` | thực hiện ở khung kế tiếp; lần rê sau neo lại |
//! | focus đổi bằng chuột (`PointerFocus`) | không có | huỷ | giữ `Explicit(B)` | (nhấn mới đã kết thúc lần kéo) |
//! | `blur` (`Blur`) | không có | huỷ | giữ `Explicit(B)` | như cột trái |
//! | `scroll_into_view(C)` (`ScrollIntoView(C)`) | `Explicit(C)` | `Explicit(C)` | `Explicit(C)` | thực hiện ở khung kế tiếp; lần rê sau neo lại |
//! | focus do modal đặt (`ModalFocus(M)`, lúc chốt khung) | `Focus(M)` | `Focus(M)` | giữ `Explicit(B)` | thực hiện ngay ở khung đó; lần rê sau neo lại |
//! | chốt khung | — | cuộn X nếu X còn focus, rồi xoá | cuộn B nếu B có, rồi xoá | lần rê sau neo lại nếu có cuộn |
//! - **Thanh cuộn** (ADR 0017 H4: lớp vẽ ngoài thứ tự cây): con trượt rộng `controls.scrollbar_width` (6 dp) sát mép
//!   phải, vẽ **sau** mọi hậu duệ của `ScrollView` (đè lên nội dung) và trước vòng focus; chỉ có khi nội dung dài hơn
//!   vùng nhìn và con trượt còn ít nhất một pixel vật lý hành trình trong dải. Màu `outline` (đạt tương phản thành phần
//!   giao diện 3:1), `text_secondary` khi đang nhấn (kéo).
//!   Đầu vào vẽ của nó: `LayoutNode::scroll`, `rect`, `clip`, `WidgetState::pressed`, `StyleProps::disabled`.

use crate::engine::display_list::RectPrimitive;
use crate::id::WidgetId;
use crate::layouts::{LayoutNode, LayoutTree};
use crate::painter::{Painter, focus_ring_box};
use crate::runtime::UiRuntime;
use crate::themes::Theme;
use crate::widgets::list;

/// Yêu cầu cuộn vào tầm nhìn đang chờ lần chốt khung kế tiếp (tối đa một cho cả cây; xem mục "Phân xử").
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) enum PendingScroll {
    /// Không có.
    #[default]
    None,
    /// Do focus bằng bàn phím/app tự sinh: chỉ thực hiện khi đích còn giữ focus lúc chốt khung.
    Focus(WidgetId),
    /// `UiCx::scroll_into_view`: thực hiện khi đích có trong khung.
    Explicit(WidgetId),
}

impl PendingScroll {
    /// Lấy yêu cầu ra lúc chốt khung (quy tắc 4): đích cần cuộn tới, hoặc `None` nếu không có hay yêu cầu do focus mà
    /// đích không còn giữ focus (`focused`: widget đang focus, sau khi focus đang chờ đã được áp).
    pub(crate) fn take_for_frame(&mut self, focused: Option<&WidgetId>) -> Option<WidgetId> {
        match std::mem::take(self) {
            PendingScroll::None => None,
            PendingScroll::Focus(target) => (focused == Some(&target)).then_some(target),
            PendingScroll::Explicit(target) => Some(target),
        }
    }

    /// Có yêu cầu nào đang chờ không.
    pub(crate) fn is_some(&self) -> bool {
        !matches!(self, PendingScroll::None)
    }
}

/// Một nguồn thay đổi độ lệch cuộn, báo cho bộ phân xử **trước** khi đổi gì (xem mục "Phân xử").
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ScrollIntent {
    /// Nhấn nút chính trên con trượt hay dải (bắt đầu kéo).
    ThumbPress,
    /// Rê con trỏ trong một lần kéo còn hiệu lực.
    ThumbDrag,
    /// Con lăn/touchpad mà một `ScrollView` nhận.
    Wheel,
    /// Phím cuộn (nhấn hay lặp) mà một `ScrollView` dùng.
    Key,
    /// Focus vừa đổi sang widget này bằng bàn phím hay app (Tab, Shift+Tab, hợp phím thoát, `UiCx::focus*`, kể cả
    /// focus đang chờ cho widget chưa có).
    KeyboardFocus(WidgetId),
    /// Focus vừa đổi bằng chuột (nhấn widget focus được).
    PointerFocus,
    /// `UiCx::blur`.
    Blur,
    /// `UiCx::scroll_into_view`.
    ScrollIntoView(WidgetId),
    /// Focus vừa được modal đặt lúc chốt khung (U-OVERLAY: widget ban đầu khi modal mở, đích trả về khi modal đóng) và
    /// widget đó vẫn giữ focus sau focus đang chờ (quy tắc 3b).
    ModalFocus(WidgetId),
}

impl ScrollIntent {
    /// Bộ phân xử: yêu cầu còn lại sau khi nguồn `self` đến khi `pending` đang chờ (bảng ở mục "Phân xử"). Hàm thuần,
    /// không có nhánh `_`: thêm nguồn mới phải chọn hàng của nó.
    pub(crate) fn arbitrate(self, pending: PendingScroll) -> PendingScroll {
        match (self, pending) {
            // Quy tắc 1: thao tác trực tiếp huỷ mọi yêu cầu đang chờ.
            (
                ScrollIntent::ThumbPress
                | ScrollIntent::ThumbDrag
                | ScrollIntent::Wheel
                | ScrollIntent::Key,
                _,
            ) => PendingScroll::None,
            // Quy tắc 2: lời gọi sau cùng thắng.
            (ScrollIntent::KeyboardFocus(target), _) => PendingScroll::Focus(target),
            (ScrollIntent::ScrollIntoView(target), _) => PendingScroll::Explicit(target),
            // Quy tắc 3: chuột đổi focus, `blur` chỉ huỷ yêu cầu do focus.
            (ScrollIntent::PointerFocus | ScrollIntent::Blur, PendingScroll::Focus(_)) => {
                PendingScroll::None
            }
            (
                ScrollIntent::PointerFocus | ScrollIntent::Blur,
                kept @ (PendingScroll::None | PendingScroll::Explicit(_)),
            ) => kept,
            // Quy tắc 3b: focus do modal đặt thay yêu cầu do focus (hay không có), nhường `scroll_into_view` của app.
            (ScrollIntent::ModalFocus(target), PendingScroll::None | PendingScroll::Focus(_)) => {
                PendingScroll::Focus(target)
            }
            (ScrollIntent::ModalFocus(_), kept @ PendingScroll::Explicit(_)) => kept,
        }
    }
}

/// Vẽ con trượt của `node` (không vẽ gì khi `node` không cuộn được). Gọi sau khi đã vẽ mọi hậu duệ của `node`, với
/// vùng clip của `node` đã đặt.
pub(crate) fn paint_scrollbar(
    painter: &mut Painter<'_>,
    node: &LayoutNode,
    pressed: bool,
    disabled: bool,
) {
    let Some(thumb) = node.scroll.and_then(|scroll| scroll.thumb) else {
        return;
    };
    let colors = &painter.theme.colors;
    let base = if pressed {
        colors.text_secondary
    } else {
        colors.outline
    };
    let color = painter.fade(base, disabled);
    painter.rect(RectPrimitive::new(thumb, color).rounded(thumb.size.width / 2.0));
}

/// Ghi độ lệch đã kẹp của layout về runtime: `scroll_offset` lỗi thời (nội dung co lại, đổi cỡ) hoặc không hợp lệ
/// (NaN) được đưa về khoảng `[0, max_offset]`. Chỉ ghi khi **phải kẹp**, không ghi giá trị đã snap: chuyển động
/// nhỏ hơn một pixel vật lý (touchpad) phải được cộng dồn chứ không bị làm tròn mất.
pub(crate) fn sync_offsets(runtime: &mut UiRuntime, layout: &LayoutTree) {
    for node in layout.nodes() {
        let Some(scroll) = node.scroll else {
            continue;
        };
        let Some(stored) = runtime.scroll_offset(&node.id) else {
            continue;
        };
        let clamped = if stored.is_nan() {
            0.0
        } else {
            stored.clamp(0.0, scroll.max_offset)
        };
        if stored != clamped {
            runtime.set_scroll_offset(&node.id, clamped);
        }
    }
}

/// Thực hiện yêu cầu "cuộn vào tầm nhìn" đang chờ (nếu có) trên `layout` của khung vừa tính: với mỗi `ScrollView` tổ
/// tiên của đích, từ trong ra ngoài, cuộn **ít nhất có thể** để hộp của đích nằm trong `rect` của nó (đích cao hơn
/// vùng nhìn thì căn đỉnh), kẹp vào `[0, max_offset]`; rồi dời hộp theo phần đã cuộn để tính tiếp cho tổ tiên ngoài
/// hơn. Trả `true` nếu có độ lệch nào đổi (layout phải tính lại). Đích không có trong `layout` thì yêu cầu bị bỏ; yêu
/// cầu do focus sinh ra mà đích đã mất focus cũng bị bỏ (`UiRuntime::take_scroll_request`).
///
/// "Hộp của đích" là hộp **sẽ được vẽ**: đích đang giữ focus (mọi yêu cầu do focus, và `scroll_into_view` tới widget
/// đang focus) thì là hộp vòng focus (`painter::focus_ring_box`: `rect` nới bằng độ dày vòng, snap), vì vòng được vẽ dưới
/// clip của tổ tiên và căn theo `rect` sẽ cắt mất cạnh vòng nằm sát mép (Codex u7-r4 #3); widget không focus thì là
/// `rect`. Phần vòng nằm ngoài giới hạn cuộn (đích ở sát đầu/cuối nội dung) không thể đưa vào được.
///
/// Ngoại lệ: đích là một danh sách (`ListView`, U-LIST) đang giữ focus thì hộp là **hàng hoạt động** của nó
/// (`list::active_row`, hộp `list::ring_box`: chính `rect` của hàng, vì vòng của danh sách vẽ bên trong hàng), cùng hàm với
/// vòng đã vẽ; danh sách không tự cuộn, dời mục hoạt động chỉ báo `ScrollIntent::KeyboardFocus(danh sách)`. Danh sách chưa có
/// hàng hoạt động (rỗng) thì dùng hộp vòng focus của chính node.
pub(crate) fn apply_request(
    runtime: &mut UiRuntime,
    layout: &LayoutTree,
    theme: &Theme,
    scale: f32,
) -> bool {
    let Some(target) = runtime.take_scroll_request() else {
        return false;
    };
    let Some(node) = layout.get(&target) else {
        return false;
    };
    let nodes = layout.nodes();
    let mut rect = if runtime.focused() == Some(&target) {
        // Danh sách: hộp là hàng hoạt động (cùng hàm với vòng focus đã vẽ, `list::active_row`/`ring_box`), không phải cả
        // danh sách (cao hàng nghìn dp).
        let active = runtime.state(&target).and_then(|s| s.active_item.as_ref());
        match list::active_row(layout, node, active) {
            Some(row) => list::ring_box(row.rect),
            None => focus_ring_box(node.rect, theme, scale),
        }
    } else {
        node.rect
    };
    let mut moved = false;
    let mut current = node.parent;
    while let Some(index) = current {
        let ancestor = &nodes[index];
        if let Some(scroll) = ancestor.scroll {
            let view = ancestor.rect;
            let top_gap = rect.origin.y - view.origin.y;
            let bottom_gap =
                (rect.origin.y + rect.size.height) - (view.origin.y + view.size.height);
            let need = if top_gap < 0.0 || rect.size.height > view.size.height {
                top_gap
            } else if bottom_gap > 0.0 {
                bottom_gap
            } else {
                0.0
            };
            let target_offset = (scroll.offset + need).clamp(0.0, scroll.max_offset);
            let applied = target_offset - scroll.offset;
            if applied != 0.0 {
                runtime.set_scroll_offset(&ancestor.id, target_offset);
                rect.origin.y -= applied;
                moved = true;
            }
        }
        current = ancestor.parent;
    }
    moved
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(name: &str) -> WidgetId {
        WidgetId::from_keys([name])
    }

    /// Gộp U7 × U-OVERLAY, quy tắc 3b: focus do modal đặt thay `None` và `Focus(_)`, nhường `Explicit` của app.
    #[test]
    fn modal_focus_replaces_focus_requests_and_yields_to_scroll_into_view() {
        let modal = || ScrollIntent::ModalFocus(w("m"));
        assert_eq!(
            modal().arbitrate(PendingScroll::None),
            PendingScroll::Focus(w("m"))
        );
        assert_eq!(
            modal().arbitrate(PendingScroll::Focus(w("x"))),
            PendingScroll::Focus(w("m"))
        );
        assert_eq!(
            modal().arbitrate(PendingScroll::Explicit(w("b"))),
            PendingScroll::Explicit(w("b"))
        );
        // Yêu cầu do modal là yêu cầu do focus: chỉ thực hiện khi đích còn giữ focus lúc chốt khung.
        let mut pending = modal().arbitrate(PendingScroll::None);
        assert_eq!(pending.clone().take_for_frame(Some(&w("m"))), Some(w("m")));
        assert_eq!(pending.take_for_frame(Some(&w("x"))), None);
    }
}
