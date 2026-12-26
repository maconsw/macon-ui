//! [`VirtualState`]: phần mà runtime giữ theo **đời** của một node danh sách ảo. Nằm ngoài `WidgetState`: `WidgetState` được
//! so và chép theo từng nút ở mỗi khung, còn phần này chỉ danh sách ảo có.

use std::ops::Range;

use crate::components::kinds::virtual_list::RowGrid;

/// Các hàng đang có node của một danh sách ảo, và chỉ số của hàng hoạt động.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct VirtualState {
    /// Chỉ số của các hàng đang có node: con thứ `k` của danh sách là hàng `rows.start + k`.
    pub rows: Range<usize>,
    /// Lưới hàng của lần áp gần nhất; danh sách đo chiều cao thì gồm cả số đo của lượt layout gần nhất.
    pub grid: RowGrid,
    /// Chỉ số của hàng mà `WidgetState::active_item` trỏ tới, do lần chốt khung, phím hay lần nhấn gần nhất ghi. Dữ liệu
    /// đổi thì nó có thể lệch; `dispatch::settle_active` kiểm lại bằng khoá ở mỗi khung.
    pub active: Option<usize>,
}

/// Số lời gọi closure của các danh sách ảo từ lần đọc gần nhất (`UiRuntime::take_virtual_calls`), cho `UiFrameStats`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct VirtualCalls {
    /// Lời gọi `row`.
    pub row: u64,
    /// Lời gọi `key_of`.
    pub key_of: u64,
    /// Số lần quét `key_of` tìm một khoá.
    pub scans: u64,
}
