//! Định nghĩa [`UiCx`]: ngữ cảnh mà trait [`Ui`](crate::runtime::Ui) nhận trong chữ ký, nên kiểu khai báo ở đây; các
//! phương thức của nó cài ở `crate::app` (chúng gọi `dispatch`). `runtime` không gọi phương thức nào của nó.
//!
//! Đường dẫn công khai là `macon_ui::app::UiCx` (`app` re-export).
//!
//! Trường là `pub(crate)` vì `app` không phải module cha của module này, nên không có mức hẹp hơn mà `app` còn dùng được. Quy
//! ước: chỉ `crate::app` dựng `UiCx` và đọc, ghi trường của nó.

use std::fmt;

use crate::engine::geometry::{Rect, Size};
use crate::host::UiHost;
use crate::id::WidgetId;
use crate::keyboard::{FocusIndex, PendingFocus};
use crate::runtime::UiRuntime;

/// Experimental: The context [`Ui`](crate::runtime::Ui) receives in `on_message`, `on_key` and `on_platform_event`:
/// timers, waking from background threads, exit, IME area, focus, clipboard. Only `UiApp` can build it (private
/// fields).
///
/// Timers created through `UiCx` are **the app's** timers: when due, the app receives `PlatformEvent::Timer(id)` in
/// `on_platform_event`. Internal UI timers (such as U6's double-click detection) never reach the app.
pub struct UiCx<'a> {
    pub(crate) host: &'a mut dyn UiHost,
    pub(crate) dirty: &'a mut bool,
    pub(crate) ime_area: &'a mut Option<Rect>,
    pub(crate) viewport: Size,
    pub(crate) scale_factor: f32,
    pub(crate) runtime: &'a mut UiRuntime,
    pub(crate) focus: &'a FocusIndex,
    /// Yêu cầu focus đang chờ: chủ là máy trạng thái bàn phím (`crate::keyboard`), `UiCx` chỉ mượn.
    pub(crate) pending_focus: &'a mut PendingFocus,
    pub(crate) target: Option<&'a WidgetId>,
    /// App đã xin đọc clipboard (`UiCx::request_clipboard_text`) từ sự kiện input gần nhất: câu trả lời tới cả
    /// `on_platform_event`, kể cả khi một ô nhập cũng đã xin. Chủ là `UiApp`.
    pub(crate) clipboard_asked: &'a mut bool,
    /// App đã gọi `UiCx::exit`: `UiApp` không chờ câu trả lời clipboard nào nữa. Chủ là `UiApp`.
    pub(crate) exited: &'a mut bool,
}

impl fmt::Debug for UiCx<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UiCx")
            .field("viewport", &self.viewport)
            .field("scale_factor", &self.scale_factor)
            .finish_non_exhaustive()
    }
}
