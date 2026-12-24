//! `SplitPane`: ba cột kéo được, cột giữa chia tiếp thành hai hàng, và một bảng tự dựng có cột kéo được.
//!
//! Chạy: `cargo run -p macon-ui --example split` (cần cửa sổ thật; CI chỉ biên dịch).
//!
//! Kéo vạch bằng chuột, hoặc Tab tới vạch rồi dùng mũi tên, Home, End. App giữ mọi cỡ: `on_resize` đưa cỡ của tất cả các ô, app
//! lưu lại và đưa thẳng vào `view`.

use macon_ui::components::{Element, SurfaceRole};
use macon_ui::engine::geometry::Size;
use macon_ui::engine::platform::WindowConfig;
use macon_ui::layouts::{Insets, Length};
use macon_ui::runtime::Ui;
use macon_ui::widgets::split::{Pane, SplitPane};

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Msg {
    /// Ba cột của cửa sổ.
    Columns(Vec<f32>),
    /// Bảng và nhật ký trong cột giữa.
    Rows(Vec<f32>),
    /// Các cột của bảng.
    Table(Vec<f32>),
}

pub(crate) struct Panes {
    columns: Vec<f32>,
    rows: Vec<f32>,
    table: Vec<f32>,
}

const HEADER: [&str; 3] = ["Tên", "Loại", "Cỡ"];
const FILES: [[&str; 3]; 4] = [
    ["ban-ke.txt", "Văn bản", "12 KB"],
    ["anh-bia.png", "Ảnh", "340 KB"],
    ["ghi-am.wav", "Âm thanh", "5,1 MB"],
    ["mau-don.pdf", "PDF", "88 KB"],
];
/// Cột của bảng nhận phần còn lại: bảng cần ít nhất một cột như vậy để hàng thẳng với tiêu đề khi cửa sổ đổi cỡ.
const FLEXIBLE: usize = 0;
/// Cỡ tối thiểu của mọi cột trong bảng: khai giống nhau ở tiêu đề và ở hàng.
const CELL_MIN: f32 = 64.0;

/// Nội dung một ô: có đệm, để vòng focus của widget bên trong không bị ô cắt.
fn body(children: Vec<Element<Msg>>, surface: SurfaceRole) -> Element<Msg> {
    Element::column(children)
        .surface(surface)
        .padding(Insets::all(8.0))
        .gap(8.0)
        .width(Length::Fill(1.0))
        .height(Length::Fill(1.0))
}

impl Panes {
    /// Bảng: tiêu đề là `split_pane` với `live(true)`, mỗi hàng là `Element::row` dùng lại đúng các cỡ đó, cách nhau bằng bề
    /// dày của vạch. Vùng chứa hẹp hơn tổng các cột thì tiêu đề co còn hàng thì không, nên hai bên thôi thẳng cột.
    fn table(&self) -> Element<Msg> {
        let header = HEADER.iter().zip(&self.table).enumerate();
        let header = header.map(|(i, (title, &size))| {
            let title = Element::label(*title);
            let pane = if i == FLEXIBLE {
                Pane::fill(title, size)
            } else {
                Pane::fixed(title, size)
            };
            pane.min(CELL_MIN)
        });
        let header = SplitPane::row(header.collect(), Msg::Table).live(true);
        let mut lines = vec![
            Element::split_pane(header)
                .height(Length::Hug)
                .with_key("header"),
        ];
        let gap = self.theme().controls.splitter_size;
        lines.extend(FILES.iter().map(|file| {
            let cells = file.iter().zip(&self.table).enumerate();
            let cells = cells.map(|(i, (text, &size))| {
                let width = if i == FLEXIBLE {
                    Length::Fill(size)
                } else {
                    Length::Fixed(size)
                };
                // `Element::row` không cắt con: vùng cuộn quanh nhãn một dòng cắt chữ ở mép ô.
                Element::scroll_view(vec![Element::label(*text).wrap(false)])
                    .width(width)
                    .min_size(Size::new(CELL_MIN, 0.0))
            });
            Element::row(cells.collect())
                .gap(gap)
                .width(Length::Fill(1.0))
        }));
        body(lines, SurfaceRole::Surface)
    }
}

impl Ui for Panes {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Columns(sizes) => self.columns = sizes,
            Msg::Rows(sizes) => self.rows = sizes,
            Msg::Table(sizes) => self.table = sizes,
        }
    }

    fn view(&self) -> Element<Msg> {
        let log = body(vec![Element::label("Nhật ký")], SurfaceRole::SurfaceVariant);
        let middle = Element::split_pane(SplitPane::column(
            vec![
                Pane::fill(self.table(), self.rows[0]).min(120.0),
                Pane::fixed(log, self.rows[1]).min(60.0),
            ],
            Msg::Rows,
        ))
        .with_key("rows");
        let side = |lines: [&str; 2]| {
            let lines = lines.map(Element::label);
            body(lines.into(), SurfaceRole::SurfaceVariant)
        };
        let folders = side(["Thư mục", "Tài liệu"]);
        let details = side(["Chi tiết", "4 tệp"]);
        Element::split_pane(SplitPane::row(
            vec![
                Pane::fixed(folders, self.columns[0]).min(120.0),
                Pane::fill(middle, self.columns[1]).min(280.0),
                Pane::fixed(details, self.columns[2]).min(120.0),
            ],
            Msg::Columns,
        ))
        .with_key("columns")
    }
}

/// State lúc mở cửa sổ; test `examples_narrow` cũng dựng từ đây.
pub(crate) fn demo() -> Panes {
    Panes {
        columns: vec![200.0, 1.0, 200.0],
        rows: vec![1.0, 140.0],
        table: vec![1.0, 120.0, 90.0],
    }
}

fn main() -> Result<(), macon_ui::engine::Error> {
    macon_ui::app::run(
        WindowConfig::new("Macon UI: split", Size::new(960.0, 540.0)),
        demo(),
    )
}
