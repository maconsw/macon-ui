//! Golden dạng chữ của `Element::table` (ui#96): sáng, tối, đang kéo vạch cột, cột đang sắp căn phải và bảng rộng đã cuộn ngang.

use std::path::PathBuf;

use macon_ui::components::Element;
use macon_ui::engine::geometry::{Point, Size};
use macon_ui::engine::input::{ButtonState, PointerButton, ScrollDelta};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::Key;
use macon_ui::runtime::Ui;
use macon_ui::styles::audit_text_contrast;
use macon_ui::testing::{Harness, assert_golden, dump_display_list};
use macon_ui::themes::Theme;
use macon_ui::widgets::table::{SortOrder, Table, TableColumn, TableRow};
use macon_ui::widgets::virtual_list::{RowHeight, VirtualList, VirtualRow};

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Cols(Vec<f32>),
    Sort(usize),
    Select,
}

/// Bảng [Tên (`fill`, `min` 120), Cỡ (căn phải), Ghi chú] với ba hàng, hàng giữa đang chọn; ghi chú đầu dài hơn cột.
struct App {
    dark: bool,
    sideways: bool,
    by_size: Option<SortOrder>,
}

impl App {
    fn light() -> Self {
        Self {
            dark: false,
            sideways: false,
            by_size: None,
        }
    }
}

impl Ui for App {
    type Msg = Msg;

    fn update(&mut self, _: Msg) {}

    fn view(&self) -> Element<Msg> {
        let columns = vec![
            TableColumn::fill("Tên", 1.0).min(120.0).sort(None),
            TableColumn::fixed("Cỡ", 80.0)
                .align_end()
                .sort(self.by_size),
            TableColumn::fixed("Ghi chú", 100.0),
        ];
        let rows = VirtualList::new(
            3,
            RowHeight::Fixed(28.0),
            |i| Key::new(format!("r{i}")),
            |i| {
                let cells = [
                    ["kế-hoạch.md", "ảnh.png", "a.txt"][i],
                    ["1200", "35", "7"][i],
                    ["một ghi chú dài hơn hẳn bề rộng của cột", "-", "xong"][i],
                ];
                let row = TableRow::new(format!("r{i}"), cells, Msg::Select);
                VirtualRow::Cells(row.selected(i == 1))
            },
        );
        let rows = rows.first_selected(Some(1));
        let table = Element::table(Table::new(columns, rows, Msg::Cols).on_sort(Msg::Sort));
        if self.sideways {
            Element::scroll_row(vec![table]).fill()
        } else {
            Element::column(vec![table]).fill()
        }
    }

    fn theme(&self) -> Theme {
        if self.dark {
            Theme::dark()
        } else {
            Theme::light()
        }
    }
}

const WINDOW: Size = Size::new(400.0, 140.0);

fn golden(h: &mut Harness<App>, name: &str) {
    let clear = h.app().theme().colors.background;
    let list = h.render();
    let issues = audit_text_contrast(list, clear);
    assert!(issues.is_empty(), "{name}: {issues:#?}");
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/table")
        .join(format!("{name}.txt"));
    assert_golden(path, &dump_display_list(list));
}

#[test]
fn golden_table_light() {
    golden(&mut Harness::new(App::light(), WINDOW), "light");
}

#[test]
fn golden_table_dark() {
    let app = App {
        dark: true,
        ..App::light()
    };
    golden(&mut Harness::new(app, WINDOW), "dark");
}

/// Nhấn vạch giữa "Cỡ" và "Ghi chú" (x 292..300) rồi kéo sang phải 30 dp, chưa nhả.
#[test]
fn golden_table_dragging_a_column() {
    let mut h = Harness::new(App::light(), WINDOW);
    let at = Point::new(296.0, 10.0);
    h.hover(at);
    h.send(PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state: ButtonState::Pressed,
        position: at,
    });
    h.hover(Point::new(326.0, 10.0));
    golden(&mut h, "dragging_light");
}

#[test]
fn golden_table_sorted_end_aligned_column() {
    let app = App {
        by_size: Some(SortOrder::Descending),
        ..App::light()
    };
    golden(&mut Harness::new(app, WINDOW), "sorted_light");
}

/// Cửa sổ 240 dp, bảng cần 120 + 80 + 100 + 2 × 8 = 316 dp; đã cuộn ngang 40 dp.
#[test]
fn golden_table_wide_scrolled_sideways() {
    let app = App {
        sideways: true,
        ..App::light()
    };
    let mut h = Harness::new(app, Size::new(240.0, 140.0));
    h.send(PlatformEvent::Scroll {
        delta: ScrollDelta::Points { x: -40.0, y: 0.0 },
        position: Point::new(100.0, 60.0),
    });
    golden(&mut h, "wide_scrolled_light");
}
