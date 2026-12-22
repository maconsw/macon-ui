//! [`TableCell`], [`TableRow`]: một hàng nhiều ô của bảng (U-TABLE), mô tả thuần; vẽ ở `crate::widgets::list`.

use crate::id::Key;

/// Experimental: Nội dung một ô của [`TableRow`]. V1: một dòng chữ.
#[derive(Debug, Clone, PartialEq)]
pub struct TableCell {
    pub(crate) text: String,
}

impl TableCell {
    /// Experimental: Ô chữ.
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into() }
    }

    /// Experimental: Chữ của ô.
    pub fn text(&self) -> &str {
        &self.text
    }
}

impl From<String> for TableCell {
    fn from(text: String) -> Self {
        Self::new(text)
    }
}

impl From<&str> for TableCell {
    fn from(text: &str) -> Self {
        Self::new(text)
    }
}

/// Experimental: Một hàng nhiều ô, dữ liệu của `VirtualRow::Cells` và `ListEntry::Cells`.
///
/// Ô thứ `i` nằm trong cột thứ `i`: thiếu ô thì cột đó trống, thừa ô thì bỏ. Ngoài bảng, ô đầu chiếm cả hàng.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct TableRow<Msg> {
    /// Khoá của hàng.
    pub key: Key,
    /// Các ô, theo thứ tự cột.
    pub cells: Vec<TableCell>,
    /// Hàng đang chọn.
    pub selected: bool,
    /// Thông điệp khi chọn hàng.
    pub on_select: Msg,
    /// Thông điệp khi kích hoạt hàng; `None` thì kích hoạt phát `on_select`.
    pub on_activate: Option<Msg>,
}

impl<Msg> TableRow<Msg> {
    /// Experimental: Hàng chưa chọn, không có `on_activate`.
    pub fn new<C: Into<TableCell>>(
        key: impl Into<Key>,
        cells: impl IntoIterator<Item = C>,
        on_select: Msg,
    ) -> Self {
        Self {
            key: key.into(),
            cells: cells.into_iter().map(Into::into).collect(),
            selected: false,
            on_select,
            on_activate: None,
        }
    }

    /// Experimental: Đặt trạng thái chọn.
    #[must_use]
    pub fn selected(mut self, yes: bool) -> Self {
        self.selected = yes;
        self
    }

    /// Experimental: Thông điệp khi kích hoạt (nhấp đúp, Enter).
    #[must_use]
    pub fn on_activate(mut self, msg: Msg) -> Self {
        self.on_activate = Some(msg);
        self
    }
}
