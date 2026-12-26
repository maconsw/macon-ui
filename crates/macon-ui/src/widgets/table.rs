//! `Table` (experimental, U-TABLE): a multi-column table, with header dividers dragged to resize columns, and
//! virtualized rows.
//!
//! [`Element::table`] takes a [`Table`]: the [`TableColumn`]s, the rows (a
//! [`VirtualList`](crate::widgets::virtual_list::VirtualList) returning
//! [`VirtualRow::Cells`](crate::widgets::virtual_list::VirtualRow::Cells)) and an `on_resize` message. A runnable
//! example: `examples/table.rs`.
//!
//! ```
//! use macon_ui::components::Element;
//! use macon_ui::id::Key;
//! use macon_ui::widgets::table::{Table, TableColumn, TableRow};
//! use macon_ui::widgets::virtual_list::{RowHeight, VirtualList, VirtualRow};
//!
//! #[derive(Debug, Clone, PartialEq)]
//! enum Msg {
//!     Cols(Vec<f32>),
//!     Select(usize),
//! }
//! // The app keeps `cols`, initialized to `vec![1.0, 90.0]`; `update`: `Msg::Cols(cols) => self.cols = cols`.
//! let (cols, selected) = ([1.0, 90.0], Some(3));
//! let rows = VirtualList::new(
//!     10_000,
//!     RowHeight::Fixed(28.0),
//!     |i| Key::new(format!("file-{i}")),
//!     move |i| {
//!         let cells = [format!("file-{i}.txt"), format!("{i} KB")];
//!         let row = TableRow::new(format!("file-{i}"), cells, Msg::Select(i));
//!         VirtualRow::Cells(row.selected(selected == Some(i)))
//!     },
//! )
//! .first_selected(selected);
//! let columns = vec![
//!     TableColumn::fill("Name", cols[0]).min(120.0),
//!     TableColumn::fixed("Size", cols[1]),
//! ];
//! let table: Element<Msg> = Element::table(Table::new(columns, rows, Msg::Cols));
//! assert_eq!(table.tag(), "table");
//! ```
//!
//! # Column sizes
//!
//! The app keeps the sizes, under exactly the contract of [`SplitPane`](crate::widgets::split): dragging a divider
//! changes only the two adjacent columns, the total stays the same; `on_resize` fires once on release (or on each
//! keyboard move) and delivers the dp width of **every** column. While dragging, the rows follow the header in each
//! frame without `view` running. If the app ignores the message, the old sizes reappear. Sizes include the cell
//! padding: 8 dp on the left, and only the last column and right-aligned columns add 8 dp on the right.
//!
//! Each divider is a Tab stop, before the table body; ←/→, Home, End move it. To move focus straight to the rows, the
//! app calls `UiCx::focus` with [`table_rows_id`]. The keyboard satisfies WCAG 2.1.1; 2.5.7 additionally requires a
//! way to resize with a pointer without dragging: the app provides a button, say "default sizes", that resets the
//! sizes it keeps.
//!
//! # Rows
//!
//! The contract of `VirtualList` is unchanged: `key_of` matches `row`, `first_selected` matches the selected row. A
//! click or Space selects a row, double click or Enter activates it, ↑/↓ only move the active row. Each cell is one
//! line of text, left- or right-aligned per [`TableColumn::align_end`], clipped at the column edge (the start of the
//! text is always kept). A missing cell leaves the column empty, extra cells are dropped. `VirtualRow::Item` and
//! `VirtualRow::Header` in a table take the full width.
//!
//! # Widgets in cells
//!
//! [`TableRow::widget`] puts any element (button, checkbox...) into a column:
//! `row.widget(2, Element::button("Open", Msg::Open(i)))`. It is only built along with its row, that is around the
//! viewport; it sits vertically centred in the row and is clipped to the cell. The row height is still decided by
//! `RowHeight`: buttons and checkboxes need about 36 dp.
//!
//! - **Mouse:** the widget receives its click (the row is not selected), and that row becomes the active row.
//! - **Keyboard:** the list is still one Tab stop. The next Tab goes into the widgets of the **active row**, then out
//!   of the table; Shift+Tab goes back. To reach another row's widgets, return to the list, move with ↑/↓ and then
//!   Tab. If the active row has been taken out of the built range by the wheel, Tab skips it.
//! - **State:** if the focused widget's row scrolls out of the built range, the list receives focus. Text being typed
//!   and scroll offsets inside the widget are lost with the row: values that must be kept are kept by the app.
//! - A table's `disabled` also disables the widgets in cells. A virtual list or table placed in a cell has no
//!   rows, and [`UiApp::last_error`](crate::app::UiApp::last_error) reports it.
//! - Outside a table (a multi-cell row in a bare `VirtualList`) only the column 0 widget is shown, over the whole row.
//!
//! # Sorting
//!
//! For a column with [`TableColumn::sort`] in a table with [`Table::on_sort`] the header is a button (click, Enter,
//! Space; one Tab stop): it emits the column index, the app sorts its own data, picks the next direction and passes
//! the current direction back through `sort`. The table does not sort and remembers nothing. Row keys follow the data
//! so the active row is still the same row after sorting. If a column is narrower than its header the ▴/▾ mark is
//! clipped.
//!
//! # Horizontal scrolling
//!
//! Put the table in [`Element::scroll_row`]: `Element::scroll_row(vec![Element::table(..)]).fill()`. In a wide window
//! the table fills it as usual. Narrower than the sum of the columns (sizes of `fixed` columns, `min` of `fill`
//! columns, and the dividers) the columns keep their sizes and the whole table scrolls horizontally: the header moves
//! with the cells, does not scroll vertically, and the body's vertical scrollbar stays at the viewport edge. Without
//! `scroll_row` the columns shrink starting from the last. A `scroll_row` so short that the horizontal scrollbar
//! covers the header (shorter than header plus scrollbar thickness) has no thumb; the wheel and keys still scroll (the
//! table must be a direct child of `scroll_row`). When space is short, `fill` columns are at `min`: dragging their
//! divider only changes the adjacent column and the table width; for free dragging make every column `fixed`.
//!
//! # Limitations
//!
//! The table must have a bounded height, like `ScrollView`: by default it fills its parent on both axes.

use crate::components::kinds::split::{Pane, SplitAxis, SplitPane};
use crate::components::{Element, ElementKind, SurfaceRole, TextRole, Tone};
use crate::id::{Key, WidgetId};
use crate::layout_types::{Align, Insets, Justify, Length};
use crate::themes::ColorRole;

pub use crate::components::kinds::table::{SortOrder, Table, TableCell, TableColumn, TableRow};

/// Khoá của tiêu đề trong node `table`.
const HEADER_KEY: &str = "macon.table.header";
/// Khoá của vùng cuộn trong node `table`.
const BODY_KEY: &str = "macon.table.body";
/// Khoá của danh sách hàng trong vùng cuộn.
const ROWS_KEY: &str = "macon.table.rows";
/// Đệm trái của mọi ô tiêu đề và đệm phải của ô cuối, dp. Các hàng lấy mép cột từ ô tiêu đề nên không lặp lại số này.
const CELL_PADDING: f32 = 8.0;
/// Đệm của nút sắp xếp ở phía không căn chữ, dp.
const SORT_PADDING: f32 = 24.0;

/// Experimental: Id of the row list in the table `table`, for the app to move focus straight into the body with
/// [`UiCx::focus`](crate::app::UiCx::focus).
#[must_use]
pub fn table_rows_id(table: &WidgetId) -> WidgetId {
    table
        .keyed_child(Key::new(BODY_KEY))
        .keyed_child(Key::new(ROWS_KEY))
}

/// Tiêu đề bấm được: chữ sát đúng mép mà ô của cột căn theo; phần đệm nằm ở phía kia để vùng bấm rộng ít nhất 24 dp.
fn sort_button<Msg>(title: String, order: Option<SortOrder>, end: bool, msg: Msg) -> Element<Msg> {
    let title = match order {
        Some(SortOrder::Ascending) => format!("{title} \u{25B4}"),
        Some(SortOrder::Descending) => format!("{title} \u{25BE}"),
        None => title,
    };
    let (left, right) = if end {
        (SORT_PADDING, 0.0)
    } else {
        (0.0, SORT_PADDING)
    };
    Element::button(title, msg)
        .tone(Tone::Ghost)
        .color(ColorRole::OnSurface)
        .padding(Insets::new(0.0, right, 0.0, left))
}

impl<Msg> Element<Msg> {
    /// Experimental: A table with draggable columns (see [`crate::widgets::table`]). `Fill` on both axes by default.
    #[must_use]
    pub fn table(table: Table<Msg>) -> Self {
        let Table {
            columns,
            rows,
            on_resize,
            header_height,
            on_sort,
        } = table;
        let last = columns.len().saturating_sub(1);
        let panes = columns.into_iter().enumerate().map(|(i, column)| {
            let end = column.end;
            let title = match (column.sort, &on_sort) {
                (Some(order), Some(on_sort)) => {
                    sort_button(column.title, order, end, on_sort.call(i))
                }
                _ => Self::label(column.title),
            };
            let title = title.text_role(TextRole::Caption);
            let right = if i == last || end { CELL_PADDING } else { 0.0 };
            Pane {
                content: Self::row(vec![title])
                    .align(Align::Center)
                    // `layouts` đọc `justify` của ô này để căn các ô cùng cột trong hàng (`ColumnSpan::end`).
                    .justify(if end { Justify::End } else { Justify::Start })
                    .padding(Insets::new(0.0, right, 0.0, CELL_PADDING)),
                fact: column.fact,
            }
        });
        let header = Self::split_pane(SplitPane {
            axis: SplitAxis::Row,
            panes: panes.collect(),
            on_resize,
            live: false,
        });
        let rows = Self::virtual_list(rows).with_key(ROWS_KEY);
        Self::new(ElementKind::Table)
            .fill()
            .with_child(
                header
                    .height(Length::Fixed(header_height))
                    .surface(SurfaceRole::SurfaceVariant)
                    .with_key(HEADER_KEY),
            )
            .with_child(Self::scroll_view(vec![rows]).fill().with_key(BODY_KEY))
    }
}
