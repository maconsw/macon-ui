//! [`Table`], [`TableColumn`], [`TableRow`], [`TableCell`]: mô tả của bảng (U-TABLE). Cây của bảng dựng ở `crate::widgets::table`,
//! hàng vẽ ở `crate::widgets::list`.

use crate::callback::Callback;
use crate::components::Element;
use crate::components::kinds::split::{DEFAULT_MIN, PaneFact, PaneSize};
use crate::components::kinds::virtual_list::VirtualList;
use crate::engine::geometry::Point;
use crate::id::Key;

/// Tên loại của `ElementKind::Table`.
pub(crate) const TABLE_TAG: &str = "table";
/// Chiều cao mặc định của tiêu đề, dp.
const HEADER_HEIGHT: f32 = 32.0;

/// Experimental: Chiều sắp xếp hiện ở tiêu đề của một cột ([`TableColumn::sort`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortOrder {
    /// Tăng dần.
    Ascending,
    /// Giảm dần.
    Descending,
}

/// Experimental: Một cột của [`Table`]: tiêu đề, cỡ và cỡ tối thiểu. Cỡ có nghĩa như ở
/// [`Pane`](crate::widgets::split::Pane) và tính cả đệm của ô.
#[derive(Debug, Clone, PartialEq)]
pub struct TableColumn {
    pub(crate) title: String,
    pub(crate) fact: PaneFact,
    /// Tiêu đề và ô căn mép cuối (phải).
    pub(crate) end: bool,
    /// `Some`: tiêu đề bấm được để sắp xếp, kèm chiều đang sắp.
    pub(crate) sort: Option<Option<SortOrder>>,
}

impl TableColumn {
    /// Experimental: Cột rộng `dp`, giữ cỡ khi cửa sổ đổi.
    #[must_use]
    pub fn fixed(title: impl Into<String>, dp: f32) -> Self {
        Self::sized(title.into(), PaneSize::Fixed(dp))
    }

    /// Experimental: Cột chia phần còn lại theo trọng số `weight`.
    #[must_use]
    pub fn fill(title: impl Into<String>, weight: f32) -> Self {
        Self::sized(title.into(), PaneSize::Fill(weight))
    }

    fn sized(title: String, size: PaneSize) -> Self {
        let min = DEFAULT_MIN;
        Self {
            title,
            fact: PaneFact { size, min },
            end: false,
            sort: None,
        }
    }

    /// Experimental: Bề rộng tối thiểu (dp), mặc định 48. Chỉ khi bảng không đủ chỗ cho mọi `min` thì cột mới hẹp hơn.
    #[must_use]
    pub fn min(mut self, dp: f32) -> Self {
        self.fact.min = dp;
        self
    }

    /// Experimental: Căn phải tiêu đề và mọi ô của cột (cột số). Mặc định căn trái.
    #[must_use]
    pub fn align_end(mut self) -> Self {
        self.end = true;
        self
    }

    /// Experimental: Cột sắp xếp được: tiêu đề thành nút phát [`Table::on_sort`]. `order` là chiều mà các hàng **đang** được sắp
    /// theo cột này (hiện thành ▴ hay ▾ sau tiêu đề), `None` khi đang sắp theo cột khác. Không có `on_sort` thì không có tác
    /// dụng.
    #[must_use]
    pub fn sort(mut self, order: Option<SortOrder>) -> Self {
        self.sort = Some(order);
        self
    }
}

/// Experimental: Mô tả của một bảng, dựng bằng [`Element::table`](crate::components::Element::table) (xem
/// [`crate::widgets::table`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Table<Msg> {
    pub(crate) columns: Vec<TableColumn>,
    pub(crate) rows: VirtualList<Msg>,
    pub(crate) on_resize: Callback<Vec<f32>, Msg>,
    pub(crate) header_height: f32,
    pub(crate) on_sort: Option<Callback<usize, Msg>>,
}

impl<Msg> Table<Msg> {
    /// Experimental: Bảng có các cột `columns` và các hàng `rows`, thường là
    /// [`VirtualRow::Cells`](crate::widgets::virtual_list::VirtualRow::Cells). `on_resize` nhận bề rộng dp của **mọi** cột khi
    /// người dùng nhả vạch hoặc dời vạch bằng phím; app lưu lại và đưa thẳng vào [`TableColumn::fixed`] và
    /// [`TableColumn::fill`].
    #[must_use]
    pub fn new(
        columns: Vec<TableColumn>,
        rows: VirtualList<Msg>,
        on_resize: impl Fn(Vec<f32>) -> Msg + Send + Sync + 'static,
    ) -> Self {
        Self {
            columns,
            rows,
            on_resize: Callback::new(on_resize),
            header_height: HEADER_HEIGHT,
            on_sort: None,
        }
    }

    /// Experimental: Chiều cao của tiêu đề (dp), mặc định 32.
    #[must_use]
    pub fn header_height(mut self, dp: f32) -> Self {
        self.header_height = dp;
        self
    }

    /// Experimental: Thông điệp khi người dùng bấm tiêu đề của một cột có [`TableColumn::sort`]; đối số là chỉ số cột. Bảng không
    /// sắp gì: app sắp dữ liệu của nó (và chọn chiều kế tiếp) rồi `view` lại.
    #[must_use]
    pub fn on_sort(mut self, on_sort: impl Fn(usize) -> Msg + Send + Sync + 'static) -> Self {
        self.on_sort = Some(Callback::new(on_sort));
        self
    }
}

/// Experimental: Nội dung một ô của [`TableRow`]: một dòng chữ. Nút, ô đánh dấu... thì dùng [`TableRow::widget`].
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
    /// Thông điệp khi xin menu ngữ cảnh trên hàng; rỗng khi hàng đã vào cây (`widgets::list::entry` chuyển nó sang phần tử).
    pub on_context_menu: Option<Callback<Point, Msg>>,
    /// Cột của từng widget ([`Self::widget`]), cũng là cột của từng con của hàng khi đã vào cây.
    pub(crate) slots: Vec<usize>,
    /// Các widget, song song với `slots`; rỗng khi hàng đã vào cây (`widgets::list::entry` chuyển chúng thành con của hàng).
    pub(crate) widgets: Vec<Element<Msg>>,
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
            on_context_menu: None,
            slots: Vec::new(),
            widgets: Vec::new(),
        }
    }

    /// Experimental: Đặt `widget` (nút, ô đánh dấu...) vào cột `column`, thay widget đã đặt ở cột đó. Widget nằm giữa hàng theo chiều
    /// dọc, ở mép cột như chữ của ô ([`TableColumn::align_end`]), và bị cắt theo ô. Chữ của ô cùng cột vẫn vẽ bên dưới: để nó
    /// rỗng. Cột ngoài bảng thì widget không hiện. Xem mục "Widget trong ô" của [`crate::widgets::table`].
    #[must_use]
    pub fn widget(mut self, column: usize, widget: Element<Msg>) -> Self {
        match self.slots.iter().position(|&slot| slot == column) {
            Some(at) => self.widgets[at] = widget,
            None => {
                self.slots.push(column);
                self.widgets.push(widget);
            }
        }
        self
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

    /// Experimental: Đặt thông điệp khi xin menu ngữ cảnh trên hàng (nút phụ, phím ContextMenu, Shift+F10); quy tắc ở
    /// [`Element::on_context_menu`](crate::components::Element::on_context_menu). Hàng không được chọn theo: app tự chọn nếu
    /// muốn.
    #[must_use]
    pub fn on_context_menu(mut self, f: impl Fn(Point) -> Msg + Send + Sync + 'static) -> Self {
        self.on_context_menu = Some(Callback::new(f));
        self
    }
}
