//! `Table`: bảng 10.000 tệp với ba cột kéo đổi cỡ và sắp xếp được, chọn dòng, nút mở trong từng hàng
//! và một nút trả cột về cỡ mặc định. Dòng trạng thái dùng chữ bán đậm (`Element::font_weight`).
//!
//! Chạy: `cargo run -p macon-ui --example table` (cần cửa sổ thật; CI chỉ biên dịch).
//!
//! Bấm một tiêu đề để sắp theo cột đó, bấm lại để đảo chiều. Kéo vạch ở tiêu đề để đổi cỡ cột, hoặc Tab tới vạch rồi dùng ←/→, Home, End. Nhấp một hàng để chọn; ↑/↓ dời hàng hoạt động,
//! Space chọn nó, Enter hay nhấp đúp mở nó; Tab vào nút "Mở" của nó.
//!
//! Thu cửa sổ hẹp lại thì bảng cuộn ngang (touchpad, Shift cùng con lăn, hay thanh cuộn ở mép dưới).
//!
//! Để chép sang app của bạn: giữ `columns` trong state, nhận `Msg::Columns` và lưu nguyên giá trị, đưa lại vào `TableColumn`.

use std::sync::Arc;

use macon_ui::components::Element;
use macon_ui::engine::geometry::Size;
use macon_ui::engine::platform::WindowConfig;
use macon_ui::engine::text::FontWeight;
use macon_ui::id::Key;
use macon_ui::layouts::{Align, Insets, Length};
use macon_ui::runtime::Ui;
use macon_ui::widgets::table::{SortOrder, Table, TableColumn, TableRow};
use macon_ui::widgets::virtual_list::{RowHeight, VirtualList, VirtualRow};

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Msg {
    /// Bề rộng mới của mọi cột, dp.
    Columns(Vec<f32>),
    /// Nút "Cỡ mặc định": cách đổi cỡ không cần kéo.
    ResetColumns,
    /// Bấm tiêu đề của cột này.
    Sort(usize),
    Select(usize),
    Open(usize),
}

#[derive(Clone)]
struct File {
    name: String,
    /// KB.
    size: u32,
    /// Tháng, ngày.
    modified: (usize, usize),
}

pub(crate) struct Files {
    /// `Arc`: closure của các hàng giữ một bản nhân, không chép dữ liệu ở mỗi `view`.
    files: Arc<[File]>,
    columns: Vec<f32>,
    /// Tên tệp đang chọn: sống qua lần sắp xếp, chỉ số thì không.
    selected: Option<String>,
    /// Cột đang sắp và chiều của nó.
    sorted: (usize, SortOrder),
    status: String,
}

/// Cột tên là `fill` (trọng số 1), các cột sau là dp.
const DEFAULT_COLUMNS: [f32; 4] = [1.0, 90.0, 140.0, 80.0];

impl Files {
    pub(crate) fn new() -> Self {
        let file = |i: usize| File {
            name: format!("tai-lieu-{i:05}.txt"),
            size: 1 + (i as u32) * 37 % 900,
            modified: (1 + i % 12, 1 + i % 28),
        };
        Self {
            files: (0..10_000).map(file).collect(),
            columns: DEFAULT_COLUMNS.to_vec(),
            selected: None,
            sorted: (0, SortOrder::Ascending),
            status: "Chưa chọn tệp nào".to_owned(),
        }
    }

    /// Bấm lại cột đang sắp thì đảo chiều, cột khác thì bắt đầu từ tăng dần.
    fn sort(&mut self, column: usize) {
        let order = match self.sorted {
            (at, SortOrder::Ascending) if at == column => SortOrder::Descending,
            _ => SortOrder::Ascending,
        };
        self.sorted = (column, order);
        let mut files = self.files.to_vec();
        files.sort_by(|a, b| {
            let by = match column {
                0 => a.name.cmp(&b.name),
                1 => a.size.cmp(&b.size),
                _ => a.modified.cmp(&b.modified),
            };
            match order {
                SortOrder::Ascending => by,
                SortOrder::Descending => by.reverse(),
            }
        });
        self.files = files.into();
    }

    fn table(&self) -> Element<Msg> {
        let order = |column: usize| (self.sorted.0 == column).then_some(self.sorted.1);
        let columns = vec![
            TableColumn::fill("Tên", self.columns[0])
                .min(120.0)
                .sort(order(0)),
            TableColumn::fixed("Cỡ", self.columns[1])
                .align_end()
                .sort(order(1)),
            TableColumn::fixed("Sửa lúc", self.columns[2]).sort(order(2)),
            TableColumn::fixed("", self.columns[3]),
        ];
        let (keys, files) = (Arc::clone(&self.files), Arc::clone(&self.files));
        let selected = self
            .selected
            .as_ref()
            .and_then(|name| files.iter().position(|file| &file.name == name));
        let rows = VirtualList::new(
            files.len(),
            RowHeight::Fixed(36.0),
            move |i| Key::new(keys[i].name.as_str()),
            move |i| {
                let file = &files[i];
                let cells = [
                    file.name.clone(),
                    format!("{} KB", file.size),
                    format!("{:02}/{:02}/2026", file.modified.1, file.modified.0),
                ];
                let row = TableRow::new(file.name.as_str(), cells, Msg::Select(i))
                    .selected(selected == Some(i))
                    .on_activate(Msg::Open(i))
                    .widget(3, Element::button("Mở", Msg::Open(i)));
                VirtualRow::Cells(row)
            },
        )
        .first_selected(selected);
        let table = Table::new(columns, rows, Msg::Columns).on_sort(Msg::Sort);
        Element::table(table).with_key("files")
    }
}

impl Ui for Files {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Columns(columns) => self.columns = columns,
            Msg::ResetColumns => self.columns = DEFAULT_COLUMNS.to_vec(),
            Msg::Sort(column) => self.sort(column),
            Msg::Select(i) => {
                self.selected = Some(self.files[i].name.clone());
                self.status = format!("Đã chọn {}", self.files[i].name);
            }
            Msg::Open(i) => {
                self.selected = Some(self.files[i].name.clone());
                self.status = format!("Đã mở {}", self.files[i].name);
            }
        }
    }

    fn view(&self) -> Element<Msg> {
        let toolbar = Element::row(vec![
            Element::button("Cỡ mặc định", Msg::ResetColumns),
            Element::label(self.status.as_str()).font_weight(FontWeight::SEMIBOLD),
        ])
        .gap(12.0)
        .align(Align::Center)
        .padding(Insets::all(8.0))
        .width(Length::Fill(1.0));
        // Bảng đầy phần còn lại của cột: nó cần một chiều cao bị ràng buộc để cuộn. `scroll_row` cho nó cuộn ngang khi thiếu chỗ.
        let table = Element::scroll_row(vec![self.table()]).fill();
        Element::column(vec![toolbar, table]).fill()
    }
}

fn main() -> Result<(), macon_ui::engine::Error> {
    macon_ui::app::run(
        WindowConfig::new("Macon UI: table", Size::new(720.0, 480.0)),
        Files::new(),
    )
}
