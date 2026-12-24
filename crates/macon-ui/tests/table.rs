//! Test của U-TABLE bước 1: hàng nhiều ô (`TableRow`) trong `VirtualList`, qua API công khai.

use macon_ui::components::Element;
use macon_ui::engine::display_list::{DisplayList, Primitive};
use macon_ui::engine::geometry::Size;
use macon_ui::engine::input::NamedKey;
use macon_ui::id::{Key, WidgetId};
use macon_ui::runtime::Ui;
use macon_ui::testing::Harness;
use macon_ui::widgets::table::{TableCell, TableRow};
use macon_ui::widgets::virtual_list::{RowHeight, VirtualList, VirtualRow};

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Select(usize),
    Activate(usize),
}

struct App {
    selected: Option<usize>,
    log: Vec<Msg>,
}

impl Ui for App {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        if let Msg::Select(i) = msg {
            self.selected = Some(i);
        }
        self.log.push(msg);
    }

    fn view(&self) -> Element<Msg> {
        let selected = self.selected;
        Element::virtual_list(
            VirtualList::new(
                100,
                RowHeight::Fixed(28.0),
                |i| Key::new(format!("r{i}")),
                move |i| {
                    VirtualRow::Cells(
                        TableRow::new(
                            format!("r{i}"),
                            [format!("tệp {i}"), "12 KB".to_owned()],
                            Msg::Select(i),
                        )
                        .selected(selected == Some(i))
                        .on_activate(Msg::Activate(i)),
                    )
                },
            )
            .first_selected(selected),
        )
        .with_key("list")
    }
}

fn harness(selected: Option<usize>) -> Harness<App> {
    Harness::new(
        App {
            selected,
            log: Vec::new(),
        },
        Size::new(300.0, 280.0),
    )
}

fn list_id(h: &Harness<App>) -> WidgetId {
    h.layout()
        .nodes()
        .iter()
        .find(|n| n.tag == "virtual_list")
        .expect("có danh sách")
        .id
        .clone()
}

fn texts(list: &DisplayList, out: &mut Vec<String>) {
    for p in list.iter() {
        match p {
            Primitive::Text(t) => out.push(t.text.clone()),
            Primitive::Clip(group) => texts(group.content(), out),
            _ => {}
        }
    }
}

#[test]
fn a_row_accepts_strings_and_cells() {
    let row = TableRow::new("k", ["a", "b"], 1u8);
    assert_eq!(row.cells, vec![TableCell::new("a"), TableCell::from("b")]);
    assert_eq!(row.cells[1].text(), "b");
    let owned = TableRow::new("k", vec![String::from("a")], 1u8);
    assert_eq!(owned.cells[0].text(), "a");
    assert!(!row.selected);
    assert_eq!(row.on_activate, None);
    let row = row.selected(true).on_activate(2);
    assert!(row.selected);
    assert_eq!(row.on_activate, Some(2));
    assert_eq!(VirtualRow::Cells(row).key(), &Key::new("k"));
}

/// `first_selected` phải khớp hàng `Cells` đang chọn: thiếu nhánh thì bản debug panic ở `build_rows`.
#[test]
fn a_selected_cells_row_matches_first_selected() {
    let mut h = harness(Some(3));
    let mut drawn = Vec::new();
    texts(h.render(), &mut drawn);
    assert!(drawn.iter().any(|t| t == "tệp 3"), "{drawn:?}");
}

/// Ngoài bảng, hàng `Cells` chỉ vẽ ô đầu.
#[test]
fn outside_a_table_only_the_first_cell_is_drawn() {
    let mut h = harness(None);
    let mut drawn = Vec::new();
    texts(h.render(), &mut drawn);
    assert!(drawn.iter().any(|t| t == "tệp 0"), "{drawn:?}");
    assert!(!drawn.iter().any(|t| t == "12 KB"), "{drawn:?}");
}

#[test]
fn a_cells_row_selects_and_activates_like_an_item() {
    let mut h = harness(None);
    let row = list_id(&h).keyed_child(Key::new("r2"));
    h.click(&row);
    assert_eq!(h.app().log, vec![Msg::Select(2)]);
    h.key(NamedKey::Enter);
    assert_eq!(h.app().log, vec![Msg::Select(2), Msg::Activate(2)]);
}
