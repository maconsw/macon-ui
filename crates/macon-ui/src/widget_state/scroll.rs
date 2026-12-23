//! Yêu cầu cuộn vào tầm nhìn đang chờ ([`PendingScroll`]) và bộ phân xử các nguồn cuộn ([`ScrollIntent::arbitrate`]). Quy
//! tắc và bảng ở mục "Phân xử" của tài liệu [`widgets::scroll`](crate::widgets::scroll), nơi cũng thực hiện yêu cầu.

use crate::id::WidgetId;

/// Yêu cầu cuộn vào tầm nhìn đang chờ lần chốt khung kế tiếp (tối đa một cho cả cây; xem mục "Phân xử" của `widgets::scroll`).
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

/// Một nguồn thay đổi độ lệch cuộn, báo cho bộ phân xử **trước** khi đổi gì (xem mục "Phân xử" của `widgets::scroll`).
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
    /// focus đang chờ cho widget chưa có), hoặc widget đang focus mà đã cuộn khuất vừa được focus lại hay gõ vào (ui#95).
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
    /// Bộ phân xử: yêu cầu còn lại sau khi nguồn `self` đến khi `pending` đang chờ (bảng ở mục "Phân xử" của `widgets::scroll`). Hàm thuần,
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
