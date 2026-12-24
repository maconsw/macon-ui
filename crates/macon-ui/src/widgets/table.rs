//! `Table` (experimental, U-TABLE): bảng nhiều cột, kéo vạch ở tiêu đề để đổi cỡ cột, hàng ảo hoá.
//!
//! [`Element::table`] nhận một [`Table`]: các [`TableColumn`], các hàng (một [`VirtualList`](crate::widgets::virtual_list::VirtualList)
//! trả [`VirtualRow::Cells`](crate::widgets::virtual_list::VirtualRow::Cells)) và thông điệp `on_resize`. Ví dụ chạy được:
//! `examples/table.rs`.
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
//! // App giữ `cols`, khởi tạo `vec![1.0, 90.0]`; `update`: `Msg::Cols(cols) => self.cols = cols`.
//! let (cols, selected) = ([1.0, 90.0], Some(3));
//! let rows = VirtualList::new(
//!     10_000,
//!     RowHeight::Fixed(28.0),
//!     |i| Key::new(format!("tep-{i}")),
//!     move |i| {
//!         let cells = [format!("tep-{i}.txt"), format!("{i} KB")];
//!         let row = TableRow::new(format!("tep-{i}"), cells, Msg::Select(i));
//!         VirtualRow::Cells(row.selected(selected == Some(i)))
//!     },
//! )
//! .first_selected(selected);
//! let columns = vec![
//!     TableColumn::fill("Tên", cols[0]).min(120.0),
//!     TableColumn::fixed("Cỡ", cols[1]),
//! ];
//! let table: Element<Msg> = Element::table(Table::new(columns, rows, Msg::Cols));
//! assert_eq!(table.tag(), "table");
//! ```
//!
//! # Cỡ cột
//!
//! App giữ cỡ, đúng hợp đồng của [`SplitPane`](crate::widgets::split): kéo một vạch chỉ đổi hai cột kề nó, tổng giữ nguyên;
//! `on_resize` phát một lần lúc nhả (hoặc ở mỗi lần dời bằng phím) và đưa bề rộng dp của **mọi** cột. Khi đang kéo, hàng đi theo
//! tiêu đề ở từng khung mà `view` không chạy. App bỏ qua thông điệp thì cỡ cũ hiện lại. Cỡ tính cả đệm của ô: 8 dp bên trái,
//! riêng cột cuối và cột căn phải thêm 8 dp bên phải.
//!
//! Mỗi vạch là một điểm dừng của Tab, đứng trước thân bảng; ←/→, Home, End dời nó. Để đưa focus thẳng vào các hàng, app gọi
//! `UiCx::focus` với [`table_rows_id`]. Bàn phím đáp ứng WCAG 2.1.1; 2.5.7 đòi thêm cách đổi cỡ bằng con trỏ mà không phải kéo:
//! app cấp một nút, chẳng hạn "cỡ mặc định", đặt lại các cỡ nó giữ.
//!
//! # Hàng
//!
//! Hợp đồng của `VirtualList` giữ nguyên: `key_of` khớp `row`, `first_selected` khớp hàng đang chọn. Nhấp hay Space chọn hàng,
//! nhấp đúp hay Enter kích hoạt, ↑/↓ chỉ dời hàng hoạt động. Mỗi ô là một dòng chữ, căn trái
//! hoặc căn phải theo [`TableColumn::align_end`], cắt ở mép cột (luôn giữ phần đầu chữ). Thiếu ô thì cột
//! trống, thừa ô thì bỏ. `VirtualRow::Item` và `VirtualRow::Header` trong bảng chiếm trọn bề ngang.
//!
//! # Widget trong ô
//!
//! [`TableRow::widget`] đặt một phần tử bất kỳ (nút, ô đánh dấu...) vào một cột: `row.widget(2, Element::button("Mở", Msg::Open(i)))`.
//! Nó chỉ được dựng cùng hàng của nó, tức quanh vùng nhìn; nằm giữa hàng theo chiều dọc và bị cắt theo ô. Chiều cao hàng vẫn do
//! `RowHeight` quyết: nút và ô đánh dấu cần khoảng 36 dp.
//!
//! - **Chuột:** widget nhận cú nhấp của nó (hàng không được chọn), và hàng đó thành hàng hoạt động.
//! - **Bàn phím:** danh sách vẫn là một điểm dừng của Tab. Tab kế tiếp vào các widget của **hàng hoạt động**, rồi ra khỏi bảng;
//!   Shift+Tab đi ngược lại. Muốn tới widget của hàng khác thì về danh sách, dời bằng ↑/↓ rồi Tab. Hàng hoạt động đã bị con lăn đưa ra khỏi dải
//!   dựng thì Tab bỏ qua nó.
//! - **State:** widget đang focus mà hàng của nó cuộn ra khỏi dải dựng thì danh sách nhận focus. Chữ đang gõ và độ lệch cuộn trong widget
//!   mất cùng hàng: giá trị cần giữ thì app giữ.
//! - `disabled` của bảng vô hiệu cả widget trong ô. Danh sách ảo hay bảng đặt trong ô không có hàng nào.
//! - Ngoài bảng (hàng nhiều ô trong `VirtualList` trần) chỉ widget của cột 0 hiện, trên cả hàng.
//!
//! # Sắp xếp
//!
//! Cột có [`TableColumn::sort`] trong bảng có [`Table::on_sort`] thì tiêu đề là một nút (nhấp, Enter, Space; một điểm dừng của Tab):
//! nó phát chỉ số cột, app sắp dữ liệu của mình, chọn chiều kế tiếp và đưa chiều đang sắp lại qua `sort`. Bảng không sắp và không
//! nhớ gì. Khoá của hàng đi theo dữ liệu nên hàng hoạt động vẫn là hàng cũ sau khi sắp. Cột hẹp hơn tiêu đề thì dấu ▴/▾ bị cắt.
//!
//! # Cuộn ngang
//!
//! Đặt bảng trong [`Element::scroll_row`]: `Element::scroll_row(vec![Element::table(..)]).fill()`. Cửa sổ rộng thì bảng đầy nó như
//! thường. Hẹp hơn tổng các cột (cỡ của cột `fixed`, `min` của cột `fill`, và các vạch) thì cột giữ cỡ và cả bảng cuộn ngang: tiêu đề
//! đi cùng các ô, không cuộn dọc, và thanh cuộn dọc của thân đứng ở mép vùng nhìn. Không có `scroll_row` thì các cột co lại từ cột
//! cuối. `scroll_row` thấp tới mức thanh cuộn ngang đè lên tiêu đề (thấp hơn tiêu đề cộng bề dày thanh) thì không có con trượt;
//! con lăn và phím vẫn cuộn (bảng phải là con trực tiếp của `scroll_row`). Khi thiếu chỗ, cột `fill` ở `min`: kéo vạch của nó chỉ đổi cột kề nó và bề rộng của bảng; muốn kéo tự do thì mọi cột là
//! `fixed`.
//!
//! # Giới hạn
//!
//! Bảng phải có chiều cao bị ràng buộc, như `ScrollView`: mặc định nó đầy cha ở cả hai trục.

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

/// Experimental: Id của danh sách hàng trong bảng `table`, để app đưa focus thẳng vào thân bằng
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
    /// Experimental: Bảng có cột kéo được (xem [`crate::widgets::table`]). Mặc định `Fill` cả hai trục.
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
