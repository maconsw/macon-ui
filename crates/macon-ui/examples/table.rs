//! `Table`: bảng 10.000 tệp với ba cột kéo đổi cỡ được, chọn dòng và một nút trả cột về cỡ mặc định.
//!
//! Chạy: `cargo run -p macon-ui --example table` (cần cửa sổ thật; CI chỉ biên dịch).
//!
//! Kéo vạch ở tiêu đề để đổi cỡ cột, hoặc Tab tới vạch rồi dùng ←/→, Home, End. Nhấp một hàng để chọn; ↑/↓ dời hàng hoạt động,
//! Space chọn nó, Enter hay nhấp đúp mở nó.
//!
//! Để chép sang app của bạn: giữ `columns` trong state, nhận `Msg::Columns` và lưu nguyên giá trị, đưa lại vào `TableColumn`.

use std::sync::Arc;

use macon_ui::components::Element;
use macon_ui::engine::geometry::Size;
use macon_ui::engine::platform::WindowConfig;
use macon_ui::id::Key;
use macon_ui::layouts::{Align, Insets, Length};
use macon_ui::runtime::Ui;
use macon_ui::widgets::table::{Table, TableColumn, TableRow};
use macon_ui::widgets::virtual_list::{RowHeight, VirtualList, VirtualRow};

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    /// Bề rộng mới của mọi cột, dp.
    Columns(Vec<f32>),
    /// Nút "Cỡ mặc định": cách đổi cỡ không cần kéo.
    ResetColumns,
    Select(usize),
    Open(usize),
}

struct File {
    name: String,
    size: String,
    modified: String,
}

struct Files {
    /// `Arc`: closure của các hàng giữ một bản nhân, không chép dữ liệu ở mỗi `view`.
    files: Arc<[File]>,
    columns: Vec<f32>,
    selected: Option<usize>,
    status: String,
}

/// Cột tên là `fill` (trọng số 1), hai cột sau là dp.
const DEFAULT_COLUMNS: [f32; 3] = [1.0, 90.0, 140.0];

impl Files {
    fn new() -> Self {
        let file = |i: usize| File {
            name: format!("tai-lieu-{i:05}.txt"),
            size: format!("{} KB", 1 + i * 37 % 900),
            modified: format!("{:02}/{:02}/2026", 1 + i % 28, 1 + i % 12),
        };
        Self {
            files: (0..10_000).map(file).collect(),
            columns: DEFAULT_COLUMNS.to_vec(),
            selected: None,
            status: "Chưa chọn tệp nào".to_owned(),
        }
    }

    fn table(&self) -> Element<Msg> {
        let columns = vec![
            TableColumn::fill("Tên", self.columns[0]).min(120.0),
            TableColumn::fixed("Cỡ", self.columns[1]),
            TableColumn::fixed("Sửa lúc", self.columns[2]),
        ];
        let (keys, files) = (Arc::clone(&self.files), Arc::clone(&self.files));
        let selected = self.selected;
        let rows = VirtualList::new(
            files.len(),
            RowHeight::Fixed(28.0),
            move |i| Key::new(keys[i].name.as_str()),
            move |i| {
                let file = &files[i];
                let cells = [
                    file.name.as_str(),
                    file.size.as_str(),
                    file.modified.as_str(),
                ];
                let row = TableRow::new(file.name.as_str(), cells, Msg::Select(i))
                    .selected(selected == Some(i))
                    .on_activate(Msg::Open(i));
                VirtualRow::Cells(row)
            },
        )
        .first_selected(selected);
        Element::table(Table::new(columns, rows, Msg::Columns)).with_key("files")
    }
}

impl Ui for Files {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Columns(columns) => self.columns = columns,
            Msg::ResetColumns => self.columns = DEFAULT_COLUMNS.to_vec(),
            Msg::Select(i) => {
                self.selected = Some(i);
                self.status = format!("Đã chọn {}", self.files[i].name);
            }
            Msg::Open(i) => {
                self.selected = Some(i);
                self.status = format!("Đã mở {}", self.files[i].name);
            }
        }
    }

    fn view(&self) -> Element<Msg> {
        let toolbar = Element::row(vec![
            Element::button("Cỡ mặc định", Msg::ResetColumns),
            Element::label(self.status.as_str()),
        ])
        .gap(12.0)
        .align(Align::Center)
        .padding(Insets::all(8.0))
        .width(Length::Fill(1.0));
        // Bảng mặc định đầy phần còn lại của cột: nó cần một chiều cao bị ràng buộc để cuộn.
        Element::column(vec![toolbar, self.table()]).fill()
    }
}

fn main() -> Result<(), macon_ui::engine::Error> {
    macon_ui::app::run(
        WindowConfig::new("Macon UI: table", Size::new(720.0, 480.0)),
        Files::new(),
    )
}
