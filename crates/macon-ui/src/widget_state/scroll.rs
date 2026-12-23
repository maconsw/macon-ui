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
    /// Vừa gõ vào ô nhập đang focus này (ui#100): giữ dòng con trỏ trong tầm nhìn. Thực hiện **sau** khi khung đã có chữ mới
    /// và hình học con trỏ của nó, nếu ô còn giữ focus. `refocus`: thay một `Focus` tới chính ô đó, nên cả ô được cuộn vào dù
    /// con trỏ đã thấy được.
    Caret { target: WidgetId, refocus: bool },
}

impl PendingScroll {
    /// Lấy yêu cầu ra lúc chốt khung (quy tắc 4): đích cần cuộn tới, hoặc `None` nếu không có hay yêu cầu do focus mà
    /// đích không còn giữ focus (`focused`: widget đang focus, sau khi focus đang chờ đã được áp). `Caret` ở lại cho
    /// [`take_caret`](Self::take_caret).
    pub(crate) fn take_for_frame(&mut self, focused: Option<&WidgetId>) -> Option<WidgetId> {
        match std::mem::take(self) {
            PendingScroll::None => None,
            PendingScroll::Focus(target) => (focused == Some(&target)).then_some(target),
            PendingScroll::Explicit(target) => Some(target),
            caret @ PendingScroll::Caret { .. } => {
                *self = caret;
                None
            }
        }
    }

    /// Lấy yêu cầu theo con trỏ ra sau khi khung đã dựng: ô và cờ `refocus`, hoặc `None` nếu không có hay ô đã mất focus.
    pub(crate) fn take_caret(&mut self, focused: Option<&WidgetId>) -> Option<(WidgetId, bool)> {
        if !matches!(self, PendingScroll::Caret { .. }) {
            return None;
        }
        match std::mem::take(self) {
            PendingScroll::Caret { target, refocus } => {
                (focused == Some(&target)).then_some((target, refocus))
            }
            PendingScroll::None | PendingScroll::Focus(_) | PendingScroll::Explicit(_) => None,
        }
    }

    /// Yêu cầu đang chờ có cần một lượt layout để thực hiện không. `Caret` thì không: nó dùng layout của khung kế tiếp, và
    /// chỉ xin layout lại khi thật sự phải cuộn (gõ khi con trỏ đang thấy được không tốn thêm lượt nào).
    pub(crate) fn needs_layout(&self) -> bool {
        matches!(self, PendingScroll::Focus(_) | PendingScroll::Explicit(_))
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
    /// focus đang chờ cho widget chưa có), hoặc widget đang focus mà đã cuộn khuất vừa được focus lại (ui#95).
    KeyboardFocus(WidgetId),
    /// Chữ, preedit hay phím vừa đổi state của ô nhập đang focus này (ui#100).
    Typed(WidgetId),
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
            // Quy tắc 2b: gõ phím thay yêu cầu do focus, nhường `scroll_into_view` của app.
            (ScrollIntent::Typed(_), kept @ PendingScroll::Explicit(_)) => kept,
            (ScrollIntent::Typed(target), PendingScroll::Focus(to)) => PendingScroll::Caret {
                refocus: to == target,
                target,
            },
            (
                ScrollIntent::Typed(target),
                PendingScroll::Caret {
                    target: to,
                    refocus,
                },
            ) => PendingScroll::Caret {
                refocus: refocus && to == target,
                target,
            },
            (ScrollIntent::Typed(target), PendingScroll::None) => PendingScroll::Caret {
                target,
                refocus: false,
            },
            // Quy tắc 3: chuột đổi focus, `blur` chỉ huỷ yêu cầu do focus và do gõ.
            (
                ScrollIntent::PointerFocus | ScrollIntent::Blur,
                PendingScroll::Focus(_) | PendingScroll::Caret { .. },
            ) => PendingScroll::None,
            (
                ScrollIntent::PointerFocus | ScrollIntent::Blur,
                kept @ (PendingScroll::None | PendingScroll::Explicit(_)),
            ) => kept,
            // Quy tắc 3b: focus do modal đặt thay yêu cầu do focus (hay không có), nhường `scroll_into_view` của app.
            (
                ScrollIntent::ModalFocus(target),
                PendingScroll::None | PendingScroll::Focus(_) | PendingScroll::Caret { .. },
            ) => PendingScroll::Focus(target),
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

    /// ui#100, quy tắc 2b: hàng `Typed` và cột `Caret` của bảng phân xử.
    #[test]
    fn typing_follows_the_caret_and_yields_to_scroll_into_view() {
        let typed = |pending| ScrollIntent::Typed(w("t")).arbitrate(pending);
        let caret = |refocus| PendingScroll::Caret {
            target: w("t"),
            refocus,
        };
        assert_eq!(typed(PendingScroll::None), caret(false));
        assert_eq!(typed(PendingScroll::Focus(w("t"))), caret(true));
        assert_eq!(typed(PendingScroll::Focus(w("x"))), caret(false));
        assert_eq!(typed(caret(true)), caret(true));
        let explicit = PendingScroll::Explicit(w("b"));
        assert_eq!(typed(explicit.clone()), explicit);

        for intent in [
            ScrollIntent::ThumbPress,
            ScrollIntent::ThumbDrag,
            ScrollIntent::Wheel,
            ScrollIntent::Key,
            ScrollIntent::PointerFocus,
            ScrollIntent::Blur,
        ] {
            assert_eq!(intent.arbitrate(caret(true)), PendingScroll::None);
        }
        assert_eq!(
            ScrollIntent::ModalFocus(w("m")).arbitrate(caret(false)),
            PendingScroll::Focus(w("m"))
        );

        // Lúc chốt layout yêu cầu ở lại; sau đó chỉ ô còn giữ focus nhận nó.
        let mut pending = caret(true);
        assert!(!pending.needs_layout());
        assert_eq!(pending.take_for_frame(Some(&w("t"))), None);
        assert_eq!(pending.clone().take_caret(Some(&w("x"))), None);
        assert_eq!(pending.take_caret(Some(&w("t"))), Some((w("t"), true)));
        assert_eq!(pending, PendingScroll::None);
    }
}
