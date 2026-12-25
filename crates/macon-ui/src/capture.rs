//! Quy tắc pointer capture (experimental): kiểu dữ liệu và hàm thuần; `dispatch` nối vào sự kiện con trỏ.
//!
//! Capture là việc một widget nhận mọi sự kiện con trỏ (kể cả khi con trỏ đã ra ngoài nó) từ lúc nhấn
//! đến lúc thả. Quy tắc:
//! - Tại một thời điểm chỉ có một capture; `begin` khi đã có chủ khác là lỗi, không cướp.
//! - Chủ tự nhả bằng `release`; widget khác không nhả hộ được.
//! - Capture bị HỦY khi: widget chủ bị xóa khỏi cây (`widgets_removed`), cửa sổ mất focus
//!   (`window_focus_lost`), có lần nhấn mới trong lúc capture còn (`press_while_captured`, chống kẹt
//!   khi nền tảng không gửi lần nhả ở ngoài cửa sổ), hoặc lần chạm bị hệ thống huỷ (`released_outside`). Các hàm hủy trả về id chủ cũ (nếu có) để nơi gọi báo
//!   "mất capture" cho widget đó (trừ trường hợp widget đã bị xóa).
//!
//! Hợp đồng `PointerLeft` (đổi hành vi ở U6): con trỏ rời cửa sổ KHÔNG hủy capture, vì kéo thanh cuộn,
//! slider hay drag-and-drop ra ngoài cửa sổ vẫn phải tiếp tục và kết thúc bằng lần nhả nút. [`PointerCapture::pointer_left`]
//! giữ lại để nơi gọi không đổi, nhưng luôn trả `None` và không đổi gì. Chưa kiểm trên máy thật việc
//! engine có gửi lần nhả ở ngoài cửa sổ hay không (U2-result, câu 1): nếu không gửi thì lần nhấn kế tiếp (hoặc
//! mất focus cửa sổ) là lối thoát.
//!
//! Lần chạm bị huỷ (ui#136): engine báo nó bằng `PointerLeft` rồi nhả nút chính, không có `PointerMoved` ở giữa. Lần nhả
//! nút chính tới khi con trỏ đang ở ngoài cửa sổ (đã `PointerLeft`, chưa có `PointerMoved` sau đó) vì vậy HỦY capture
//! ([`PointerCapture::released_outside`]) thay vì hoàn tất thao tác. Chuột kéo ra ngoài mà vẫn báo `PointerMoved`, hay đã quay
//! lại, thì lần nhả là lần nhả thường.

use crate::id::WidgetId;
use std::fmt;

/// Experimental: Lỗi khi bắt đầu capture.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum CaptureError {
    /// Đã có widget khác đang giữ capture.
    AlreadyCaptured {
        /// Chủ hiện tại.
        owner: WidgetId,
    },
}

impl fmt::Display for CaptureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyCaptured { owner } => {
                write!(f, "the pointer is already captured by {owner}")
            }
        }
    }
}

impl std::error::Error for CaptureError {}

/// Experimental: Trạng thái pointer capture: không có hoặc một chủ duy nhất.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PointerCapture {
    owner: Option<WidgetId>,
}

impl PointerCapture {
    /// Experimental: Chưa có capture.
    pub fn new() -> Self {
        Self::default()
    }

    /// Experimental: Chủ hiện tại, nếu có.
    pub fn owner(&self) -> Option<&WidgetId> {
        self.owner.as_ref()
    }

    /// Experimental: Bắt đầu capture cho `widget`. Gọi lại bởi chính chủ là hợp lệ (không đổi gì); khi
    /// đã có chủ khác thì trả `AlreadyCaptured` và giữ nguyên chủ cũ. Hàm này KHÔNG kiểm `widget` có trong
    /// cây hay không (nó chỉ giữ dữ liệu); `UiRuntime::reconcile` sẽ hủy capture của widget không còn tồn
    /// tại ở lần reconcile kế tiếp, nên người gọi chỉ nên `begin` với id lấy từ cây hiện tại.
    pub fn begin(&mut self, widget: WidgetId) -> Result<(), CaptureError> {
        match &self.owner {
            Some(owner) if *owner != widget => Err(CaptureError::AlreadyCaptured {
                owner: owner.clone(),
            }),
            _ => {
                self.owner = Some(widget);
                Ok(())
            }
        }
    }

    /// Experimental: Chủ nhả capture bình thường (thả nút). Trả `true` nếu `widget` đúng là chủ và đã
    /// nhả; ngược lại không đổi gì.
    pub fn release(&mut self, widget: &WidgetId) -> bool {
        if self.owner.as_ref() == Some(widget) {
            self.owner = None;
            true
        } else {
            false
        }
    }

    /// Experimental: Hủy capture nếu chủ nằm trong `removed` (widget bị xóa khỏi cây). Trả chủ cũ nếu đã hủy.
    pub fn widgets_removed(&mut self, removed: &[WidgetId]) -> Option<WidgetId> {
        match &self.owner {
            Some(owner) if removed.contains(owner) => self.owner.take(),
            _ => None,
        }
    }

    /// Experimental: Hủy capture khi cửa sổ mất focus. Trả chủ cũ nếu có.
    pub fn window_focus_lost(&mut self) -> Option<WidgetId> {
        self.owner.take()
    }

    /// Experimental: Hủy capture khi có `PointerButton` `Pressed` mới trong lúc capture còn (lần nhả trước
    /// đã bị mất, ví dụ nhả ở ngoài cửa sổ mà nền tảng không báo). Trả chủ cũ nếu có.
    pub fn press_while_captured(&mut self) -> Option<WidgetId> {
        self.owner.take()
    }

    /// Experimental: Hủy capture khi nút chính được nhả lúc con trỏ đang ở ngoài cửa sổ (lần chạm bị hệ thống huỷ, xem
    /// đầu tệp). Trả chủ cũ nếu có.
    pub fn released_outside(&mut self) -> Option<WidgetId> {
        self.owner.take()
    }

    /// Experimental: Cửa sổ nhận `PointerLeft`. Từ U6 KHÔNG hủy capture (xem hợp đồng ở đầu tệp), nên luôn
    /// trả `None` và không đổi gì. Giữ lại để mã gọi cũ biên dịch được.
    pub fn pointer_left(&mut self) -> Option<WidgetId> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::id::{Key, WidgetId};

    fn id(n: usize) -> WidgetId {
        WidgetId::root().positional_child(n)
    }

    #[test]
    fn starts_without_capture() {
        assert_eq!(PointerCapture::new().owner(), None);
    }

    #[test]
    fn begin_sets_owner() {
        let mut c = PointerCapture::new();
        c.begin(id(1)).unwrap();
        assert_eq!(c.owner(), Some(&id(1)));
    }

    #[test]
    fn only_one_capture_at_a_time() {
        let mut c = PointerCapture::new();
        c.begin(id(1)).unwrap();
        assert_eq!(
            c.begin(id(2)),
            Err(CaptureError::AlreadyCaptured { owner: id(1) })
        );
        assert_eq!(c.owner(), Some(&id(1)), "chủ cũ không bị cướp");
    }

    #[test]
    fn begin_again_by_owner_is_idempotent() {
        let mut c = PointerCapture::new();
        c.begin(id(1)).unwrap();
        assert_eq!(c.begin(id(1)), Ok(()));
    }

    #[test]
    fn only_owner_can_release_normally() {
        let mut c = PointerCapture::new();
        c.begin(id(1)).unwrap();
        assert!(!c.release(&id(2)));
        assert_eq!(c.owner(), Some(&id(1)));
        assert!(c.release(&id(1)));
        assert_eq!(c.owner(), None);
        assert!(!c.release(&id(1)), "đã nhả rồi");
    }

    #[test]
    fn can_capture_again_after_release() {
        let mut c = PointerCapture::new();
        c.begin(id(1)).unwrap();
        c.release(&id(1));
        assert_eq!(c.begin(id(2)), Ok(()));
    }

    #[test]
    fn owner_removed_cancels_capture() {
        let mut c = PointerCapture::new();
        c.begin(id(1)).unwrap();
        assert_eq!(c.widgets_removed(&[id(0), id(1)]), Some(id(1)));
        assert_eq!(c.owner(), None);
    }

    #[test]
    fn unrelated_removal_keeps_capture() {
        let mut c = PointerCapture::new();
        c.begin(id(1)).unwrap();
        assert_eq!(c.widgets_removed(&[id(0), id(2)]), None);
        assert_eq!(c.owner(), Some(&id(1)));
    }

    #[test]
    fn removal_with_no_capture_is_a_noop() {
        let mut c = PointerCapture::new();
        assert_eq!(c.widgets_removed(&[id(1)]), None);
    }

    #[test]
    fn removed_keyed_owner_is_matched_by_full_id() {
        let owner = WidgetId::root().keyed_child(Key::new("drag"));
        let mut c = PointerCapture::new();
        c.begin(owner.clone()).unwrap();
        assert_eq!(c.widgets_removed(std::slice::from_ref(&owner)), Some(owner));
    }

    #[test]
    fn window_focus_lost_cancels_capture() {
        let mut c = PointerCapture::new();
        c.begin(id(1)).unwrap();
        assert_eq!(c.window_focus_lost(), Some(id(1)));
        assert_eq!(c.owner(), None);
        assert_eq!(c.window_focus_lost(), None, "lần hai không còn gì để hủy");
    }

    #[test]
    fn pointer_left_no_longer_cancels_capture() {
        let mut c = PointerCapture::new();
        c.begin(id(1)).unwrap();
        assert_eq!(c.pointer_left(), None);
        assert_eq!(
            c.owner(),
            Some(&id(1)),
            "kéo ra ngoài cửa sổ vẫn giữ capture"
        );
        assert_eq!(c.pointer_left(), None);
    }

    #[test]
    fn a_release_outside_the_window_cancels_capture() {
        let mut c = PointerCapture::new();
        c.begin(id(1)).unwrap();
        assert_eq!(c.released_outside(), Some(id(1)));
        assert_eq!(c.owner(), None);
        assert_eq!(c.released_outside(), None);
    }

    #[test]
    fn a_new_press_while_captured_cancels_the_stale_capture() {
        let mut c = PointerCapture::new();
        assert_eq!(c.press_while_captured(), None, "không có gì để hủy");
        c.begin(id(1)).unwrap();
        assert_eq!(c.press_while_captured(), Some(id(1)));
        assert_eq!(c.owner(), None);
        assert_eq!(c.begin(id(2)), Ok(()), "capture mới bắt đầu được");
    }
}
