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

/// Experimental: The sort direction shown in a column header ([`TableColumn::sort`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortOrder {
    /// Ascending.
    Ascending,
    /// Descending.
    Descending,
}

/// Experimental: One column of a [`Table`]: header, size and minimum size. Size means the same as in
/// [`Pane`](crate::widgets::split::Pane) and includes the cell padding.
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
    /// Experimental: A column `dp` wide, which keeps its size when the window changes.
    #[must_use]
    pub fn fixed(title: impl Into<String>, dp: f32) -> Self {
        Self::sized(title.into(), PaneSize::Fixed(dp))
    }

    /// Experimental: A column that shares the remaining space by the weight `weight`.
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

    /// Experimental: Minimum width (dp), default 48. A column gets narrower only when the table has no room for every
    /// `min`.
    #[must_use]
    pub fn min(mut self, dp: f32) -> Self {
        self.fact.min = dp;
        self
    }

    /// Experimental: Right-align the header and every cell of the column (numeric columns). Left-aligned by default.
    #[must_use]
    pub fn align_end(mut self) -> Self {
        self.end = true;
        self
    }

    /// Experimental: A sortable column: the header becomes a button that emits [`Table::on_sort`]. `order` is the
    /// direction in which the rows are **currently** sorted by this column (shown as ▴ or ▾ after the header), `None`
    /// when sorted by another column. Without `on_sort` it has no effect.
    #[must_use]
    pub fn sort(mut self, order: Option<SortOrder>) -> Self {
        self.sort = Some(order);
        self
    }
}

/// Experimental: The description of a table, built with [`Element::table`](crate::components::Element::table) (see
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
    /// Experimental: A table with the columns `columns` and the rows `rows`, usually
    /// [`VirtualRow::Cells`](crate::widgets::virtual_list::VirtualRow::Cells). `on_resize` receives the dp width of
    /// **every** column when the user releases a divider or moves it with the keys; the app stores them and passes them
    /// straight into [`TableColumn::fixed`] and [`TableColumn::fill`].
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

    /// Experimental: Header height (dp), default 32.
    #[must_use]
    pub fn header_height(mut self, dp: f32) -> Self {
        self.header_height = dp;
        self
    }

    /// Experimental: The message when the user clicks the header of a column with [`TableColumn::sort`]; the argument
    /// is the column index. The table sorts nothing: the app sorts its data (and picks the next direction) and then
    /// runs `view` again.
    #[must_use]
    pub fn on_sort(mut self, on_sort: impl Fn(usize) -> Msg + Send + Sync + 'static) -> Self {
        self.on_sort = Some(Callback::new(on_sort));
        self
    }
}

/// Experimental: The content of one cell of a [`TableRow`]: one line of text. For buttons, checkboxes... use
/// [`TableRow::widget`].
#[derive(Debug, Clone, PartialEq)]
pub struct TableCell {
    pub(crate) text: String,
}

impl TableCell {
    /// Experimental: A text cell.
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into() }
    }

    /// Experimental: The cell's text.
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

/// Experimental: A row of several cells, the data of `VirtualRow::Cells` and `ListEntry::Cells`.
///
/// Cell `i` is in column `i`: a missing cell leaves that column empty, extra cells are dropped. Outside a table, the
/// first cell takes the whole row.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct TableRow<Msg> {
    /// The row's key.
    pub key: Key,
    /// The cells, in column order.
    pub cells: Vec<TableCell>,
    /// Selected row.
    pub selected: bool,
    /// Message when the row is selected.
    pub on_select: Msg,
    /// Message when the row is activated; if `None`, activation emits `on_select`.
    pub on_activate: Option<Msg>,
    /// Message when a context menu is requested on the row; empty once the row is in the tree
    /// (`widgets::list::entry` moves it to the element).
    pub on_context_menu: Option<Callback<Point, Msg>>,
    /// Cột của từng widget ([`Self::widget`]), cũng là cột của từng con của hàng khi đã vào cây.
    pub(crate) slots: Vec<usize>,
    /// Các widget, song song với `slots`; rỗng khi hàng đã vào cây (`widgets::list::entry` chuyển chúng thành con của hàng).
    pub(crate) widgets: Vec<Element<Msg>>,
}

impl<Msg> TableRow<Msg> {
    /// Experimental: An unselected row, with no `on_activate`.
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

    /// Experimental: Put `widget` (button, checkbox...) into column `column`, replacing the widget already placed in
    /// that column. The widget sits vertically centred in the row, at the column edge like the cell text
    /// ([`TableColumn::align_end`]), and is clipped to the cell. The cell text of the same column is still painted
    /// underneath: leave it empty. For a column outside the table the widget is not shown. See the section "Widgets in
    /// cells" of [`crate::widgets::table`].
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

    /// Experimental: Set the selected state.
    #[must_use]
    pub fn selected(mut self, yes: bool) -> Self {
        self.selected = yes;
        self
    }

    /// Experimental: The message on activation (double click, Enter).
    #[must_use]
    pub fn on_activate(mut self, msg: Msg) -> Self {
        self.on_activate = Some(msg);
        self
    }

    /// Experimental: Set the message for a context menu request on the row (secondary button, ContextMenu key,
    /// Shift+F10); the rules are at [`Element::on_context_menu`](crate::components::Element::on_context_menu). The row
    /// is not selected along with it: the app selects it itself if it wants to.
    #[must_use]
    pub fn on_context_menu(mut self, f: impl Fn(Point) -> Msg + Send + Sync + 'static) -> Self {
        self.on_context_menu = Some(Callback::new(f));
        self
    }
}
