//! State mà [`UiRuntime`](crate::runtime::UiRuntime) giữ giữa các khung, theo widget hay cho cả cửa sổ: kiểu dữ liệu cùng các
//! luật thuần trên chính dữ liệu đó. `runtime` giữ và ghi qua setter của nó; `widgets` và `dispatch` đọc khi vẽ và xử lý
//! sự kiện. Module này không biết ai dùng nó.
//!
//! Đường dẫn công khai là `macon_ui::runtime::WidgetState` và `macon_ui::widgets::text_area::AreaCaret` (re-export ở đó).

use crate::id::Key;
use crate::text_edit::TextEditState;

pub(crate) mod canvas;
pub(crate) mod rich_text;
pub(crate) mod scroll;
pub(crate) mod virtual_list;

/// Experimental: Widget-private state kept by the runtime by `WidgetId` (not part of `Element`).
///
/// Has `scroll_offset`, hover/press/focus (U6), the hovered sub-region (U-TABS), the editing state and horizontal
/// scroll offset of the text input field (U8b).
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct WidgetState {
    /// The scroll offset (dp) of a `ScrollView`; for a `TabBar` it is the horizontal scroll offset of the tab strip.
    pub scroll_offset: f32,
    /// The pointer is over the widget.
    pub hovered: bool,
    /// The widget is pressed.
    pub pressed: bool,
    /// The widget holds keyboard focus (same value as [`UiRuntime::focused`](crate::runtime::UiRuntime::focused)).
    pub focused: bool,
    /// The sub-region the pointer is on, when the widget is hovered: for a `TabBar` the index of the tab under the
    /// pointer (the hover layer and that tab's close button). `None` when not hovered, when the pointer is not on a tab
    /// (scroll buttons) and for all widgets without sub-regions.
    pub hover_part: Option<usize>,
    /// The editing state (string, caret, selection, preedit) of a `TextInput`; `None` for all other widgets. The string
    /// is synced with the tree's `value` each time `view` is rebuilt (see [`crate::widgets::text_input`]).
    pub edit: Option<crate::text_edit::TextEditState>,
    /// Horizontal scroll offset (dp) of the text in a `TextInput` at the last paint (keeps the caret in view); 0 for
    /// other widgets.
    pub text_scroll_x: f32,
    /// The active row of a `list` (the row's key, possibly a group header): the row the keyboard points at and the
    /// focus ring is drawn around. Separate from the **selected** item (`ListItem::selected`, kept by the app). A
    /// committed value always points at an existing row (`dispatch::settle_active`); `None` for non-list widgets or an
    /// empty list. Only `set_active_item` changes it (H5).
    pub active_item: Option<Key>,
    /// Vertical scroll offset (dp) of the text in a `TextArea` at the last paint (keeps the caret in view when the
    /// caret changes, the wheel changes it); 0 for other widgets. A non-finite or negative value counts as 0 when
    /// building a frame.
    pub text_scroll_y: f32,
    /// `TextArea`'s own caret state (desired column, side of a soft break, the last bring-caret-into-view; see
    /// [`AreaCaret`]); default for other widgets.
    pub area_caret: AreaCaret,
    /// Cỡ mọi ô (dp) của `split_pane` khi đang kéo, hoặc vừa phát mà app chưa dựng lại; `None`: theo cỡ của app. Chỉ
    /// `UiRuntime::set_split_sizes` đổi nó (H5).
    pub(crate) split_sizes: Option<std::sync::Arc<[f32]>>,
    /// Chỗ mà tab đang kéo sẽ rơi vào (dp của cửa sổ), trên node `dock`; `None` khi không kéo hoặc không có đích. Chỉ
    /// `UiRuntime::set_drop_preview` đổi nó (H5).
    pub(crate) drop_preview: Option<crate::engine::geometry::Rect>,
    /// Vòng focus của widget đang focus có được vẽ không, theo cách focus tới nó và phím đã bấm sau đó (`dispatch`, mục "Vòng
    /// focus"); `false` khi không focus. Chỉ `UiRuntime::set_focus` và `UiRuntime::show_focus_ring` đổi nó (H5).
    pub(crate) focus_visible: bool,
    /// Vùng chọn (rỗng hay không) của `RichText` chọn được; `None` với widget khác. Chỉ `UiRuntime::sync_rich_text`,
    /// `select_text` và `select_all_text` đổi nó (H5).
    pub(crate) rich_text: Option<rich_text::TextSelection>,
    /// Vùng cuộn: vị trí so với cuối nội dung, và giá trị đã báo cho app (mục "Bám cuối" của `widgets::scroll`). Chỉ
    /// `UiRuntime::set_end` đổi nó (H5).
    pub(crate) end: scroll::EndState,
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

/// Experimental: The caret state private to [`TextArea`](crate::widgets::text_area::TextArea) between events
/// (`WidgetState::area_caret`): the desired column of ↑/↓, the side of a soft line break, the last committed
/// bring-caret-into-view. Opaque: only the widget reads and writes it. The desired column and side are tied to the
/// caret byte they were recorded for: if the caret changes by another path (app value change, `UiRuntime::state_mut`)
/// they expire by themselves; non-finite values are ignored.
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
