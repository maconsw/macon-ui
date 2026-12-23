//! State mà [`UiRuntime`](crate::runtime::UiRuntime) giữ giữa các khung, theo widget hay cho cả cửa sổ: kiểu dữ liệu cùng các
//! luật thuần trên chính dữ liệu đó. `runtime` giữ và ghi qua setter của nó; `widgets` và `dispatch` đọc khi vẽ và xử lý
//! sự kiện. Module này không biết ai dùng nó.
//!
//! Đường dẫn công khai là `macon_ui::runtime::WidgetState` và `macon_ui::widgets::text_area::AreaCaret` (re-export ở đó).

use crate::id::Key;
use crate::text_edit::TextEditState;

pub(crate) mod canvas;
pub(crate) mod scroll;
pub(crate) mod virtual_list;

/// Experimental: State riêng của widget do runtime giữ theo `WidgetId` (không nằm trong `Element`).
///
/// Có `scroll_offset`, hover/press/focus (U6), vùng con đang hover (U-TABS), state soạn thảo và độ lệch cuộn ngang của ô
/// nhập văn bản (U8b).
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct WidgetState {
    /// Độ lệch cuộn (dp) của `ScrollView`; với `TabBar` là độ lệch cuộn ngang của dải tab.
    pub scroll_offset: f32,
    /// Con trỏ đang ở trên widget.
    pub hovered: bool,
    /// Widget đang bị nhấn.
    pub pressed: bool,
    /// Widget đang giữ focus bàn phím (cùng giá trị với [`UiRuntime::focused`](crate::runtime::UiRuntime::focused)).
    pub focused: bool,
    /// Vùng con đang được con trỏ trỏ tới, khi widget đang hover: với `TabBar` là chỉ số tab dưới con trỏ (lớp
    /// hover và nút đóng của tab đó). `None` khi không hover, khi con trỏ ở chỗ không phải tab (nút cuộn) và với
    /// mọi widget không có vùng con.
    pub hover_part: Option<usize>,
    /// State soạn thảo (chuỗi, con trỏ, vùng chọn, preedit) của `TextInput`; `None` với mọi widget khác. Chuỗi được đồng
    /// bộ với `value` của cây mỗi lần `view` được dựng lại (xem [`crate::widgets::text_input`]).
    pub edit: Option<crate::text_edit::TextEditState>,
    /// Độ lệch cuộn ngang (dp) của chữ trong `TextInput` ở lần vẽ cuối (giữ con trỏ trong vùng nhìn); 0 với widget khác.
    pub text_scroll_x: f32,
    /// Hàng hoạt động của `list` (khoá của hàng, có thể là tiêu đề nhóm): hàng mà bàn phím đang trỏ tới và vòng focus vẽ
    /// quanh. Tách khỏi mục **chọn** (`ListItem::selected`, do app giữ). Giá trị đã chốt luôn trỏ vào một hàng đang có
    /// (`dispatch::settle_active`); `None` với widget không phải danh sách hoặc danh sách rỗng. Chỉ `set_active_item` đổi
    /// nó (H5).
    pub active_item: Option<Key>,
    /// Độ lệch cuộn dọc (dp) của chữ trong `TextArea` ở lần vẽ cuối (giữ con trỏ trong vùng nhìn khi con trỏ đổi, con lăn
    /// đổi nó); 0 với widget khác. Giá trị không hữu hạn hay âm được coi là 0 khi dựng khung.
    pub text_scroll_y: f32,
    /// Trạng thái con trỏ riêng của `TextArea` (cột mong muốn, phía chỗ ngắt mềm, lần đưa con trỏ vào tầm nhìn; xem
    /// [`AreaCaret`]); mặc định với widget khác.
    pub area_caret: AreaCaret,
    /// Cỡ mọi ô (dp) của `split_pane` khi đang kéo, hoặc vừa phát mà app chưa dựng lại; `None`: theo cỡ của app. Chỉ
    /// `UiRuntime::set_split_sizes` đổi nó (H5).
    pub(crate) split_sizes: Option<std::sync::Arc<[f32]>>,
    /// Chỗ mà tab đang kéo sẽ rơi vào (dp của cửa sổ), trên node `dock`; `None` khi không kéo hoặc không có đích. Chỉ
    /// `UiRuntime::set_drop_preview` đổi nó (H5).
    pub(crate) drop_preview: Option<crate::engine::geometry::Rect>,
}

/// Khoá của lần đưa con trỏ vào tầm nhìn: con trỏ, điểm neo, độ dài chuỗi đã chốt, vị trí con trỏ trong preedit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RevealKey {
    caret: usize,
    anchor: usize,
    len: usize,
    preedit: Option<usize>,
}

impl RevealKey {
    pub(crate) fn of(edit: &TextEditState) -> Self {
        let sel = edit.selection();
        let caret = edit.caret();
        let anchor = if caret == sel.start {
            sel.end
        } else {
            sel.start
        };
        Self {
            caret,
            anchor,
            len: edit.text().len(),
            preedit: edit
                .preedit()
                .map(|p| p.cursor.map_or(p.text.len(), |(_, end)| end)),
        }
    }
}

/// Experimental: Trạng thái con trỏ riêng của [`TextArea`](crate::widgets::text_area::TextArea) giữa các sự kiện (`WidgetState::area_caret`): cột mong muốn
/// của ↑/↓, phía của chỗ ngắt dòng mềm, lần đưa con trỏ vào tầm nhìn đã chốt. Mờ: chỉ widget đọc và ghi. Cột mong muốn và
/// phía gắn với byte con trỏ mà chúng được ghi cho: con trỏ đổi qua đường khác (giá trị app đổi, `UiRuntime::state_mut`)
/// thì chúng tự hết hiệu lực; giá trị không hữu hạn bị bỏ qua.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AreaCaret {
    pub(crate) at: usize,
    pub(crate) goal_x: Option<f32>,
    pub(crate) upstream: bool,
    pub(crate) revealed: Option<RevealKey>,
}

impl AreaCaret {
    /// Cột mong muốn còn hiệu lực cho con trỏ `caret`.
    pub(crate) fn goal(&self, caret: usize) -> Option<f32> {
        self.goal_x.filter(|x| x.is_finite() && self.at == caret)
    }

    /// Cờ upstream còn hiệu lực cho con trỏ `caret`.
    pub(crate) fn upstream(&self, caret: usize) -> bool {
        self.upstream && self.at == caret
    }

    /// Bản ghi lần đưa con trỏ vào tầm nhìn `key` (khung chốt ghi).
    pub(crate) fn with_revealed(mut self, key: RevealKey) -> Self {
        self.revealed = Some(key);
        self
    }

    /// Cột mong muốn `x`, kể cả giá trị không hữu hạn (test quy tắc `NaN`).
    #[cfg(test)]
    pub(crate) fn with_goal_for_test(mut self, x: f32) -> Self {
        self.goal_x = Some(x);
        self
    }

    /// Một giá trị khác mặc định (test phân loại).
    #[cfg(test)]
    pub(crate) fn with_revealed_for_test(self) -> Self {
        self.with_revealed(RevealKey {
            caret: 0,
            anchor: 0,
            len: 0,
            preedit: None,
        })
    }
}
