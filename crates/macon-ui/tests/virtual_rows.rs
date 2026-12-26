//! Test của widget nằm trong hàng ảo mà **con lăn** vừa dựng hay vừa bỏ (khung chỉ layout lại, không gọi `view`): ô nhập có
//! chữ và nhận phím ngay.
//! Thuần CPU: `FakeHost`, bản đo cố định, sự kiện giả.

use std::sync::Arc;

use macon_ui::components::Element;
use macon_ui::engine::geometry::{Point, Size};
use macon_ui::engine::input::ScrollDelta;
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::{Key, WidgetId};
use macon_ui::layouts::Length;
use macon_ui::runtime::Ui;
use macon_ui::testing::{Harness, dump_display_list};
use macon_ui::widgets::table::{Table, TableColumn, TableRow};
use macon_ui::widgets::text_area::TextArea;
use macon_ui::widgets::text_input::TextInput;
use macon_ui::widgets::virtual_list::{RowHeight, VirtualList, VirtualRow};

const VIEWPORT: Size = Size {
    width: 300.0,
    height: 200.0,
};
const ROW: f32 = 40.0;
/// Trong danh sách, bên phải mọi canvas.
const BESIDE: Point = Point { x: 250.0, y: 50.0 };

/// Lăn chuột: nội dung lên `dy` dp.
fn wheel<A: Ui>(h: &mut Harness<A>, dy: f32)
where
    A::Msg: Clone + 'static,
{
    h.send(PlatformEvent::Scroll {
        delta: ScrollDelta::Points { x: 0.0, y: -dy },
        position: BESIDE,
    });
}

/// Danh sách `total` hàng trong một vùng cuộn phủ cửa sổ.
fn scrolled<Msg: 'static>(
    total: usize,
    height: RowHeight,
    row: impl Fn(usize) -> Element<Msg> + Send + Sync + 'static,
) -> Element<Msg> {
    let list = VirtualList::new(total, height, key, move |i| {
        VirtualRow::content(key(i), row(i))
    });
    Element::scroll_view(vec![Element::virtual_list(list).with_key("list")])
        .with_key("area")
        .fill()
}

fn key(i: usize) -> Key {
    Key::new(format!("r{i}"))
}

/// Widget khoá `name` nằm trong hàng `row`.
fn in_row<A: Ui>(h: &Harness<A>, row: usize, name: &str) -> Option<WidgetId>
where
    A::Msg: Clone + 'static,
{
    let nodes = h.layout().nodes();
    let keyed = |id: &WidgetId, key: Key| id.parent().is_some_and(|p| p.keyed_child(key) == *id);
    let row = nodes
        .iter()
        .find(|n| n.tag == "list_entry" && keyed(&n.id, key(row)))?;
    let mut inside = nodes.iter().filter(|n| n.id.is_descendant_of(&row.id));
    inside
        .find(|n| keyed(&n.id, Key::new(name)))
        .map(|n| n.id.clone())
}

// ---------------------------------------------------------------------------------------------
// Ô nhập
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
enum Place {
    Fixed,
    Estimated,
    Cell,
}

struct Form {
    names: Arc<Vec<String>>,
    place: Place,
    area: bool,
}

impl Form {
    fn new(place: Place, area: bool) -> Self {
        Self {
            names: Arc::new((0..200).map(|i| format!("name {i}")).collect()),
            place,
            area,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Edit {
    Name(usize, String),
    Cols,
}

impl Ui for Form {
    type Msg = Edit;

    fn update(&mut self, msg: Edit) {
        if let Edit::Name(i, name) = msg {
            Arc::make_mut(&mut self.names)[i] = name;
        }
    }

    fn view(&self) -> Element<Edit> {
        let (names, area) = (Arc::clone(&self.names), self.area);
        let field = move |i: usize| {
            let name = names[i].as_str();
            let field = if area {
                Element::text_area(TextArea::new(name, move |s| Edit::Name(i, s)).rows(1, 1))
            } else {
                Element::text_input(TextInput::new(name, move |s| Edit::Name(i, s)))
            };
            field.with_key("field")
        };
        match self.place {
            Place::Fixed => scrolled(200, RowHeight::Fixed(ROW), field),
            Place::Estimated => scrolled(200, RowHeight::Estimated(90.0), field),
            Place::Cell => {
                let list = VirtualList::new(200, RowHeight::Fixed(ROW), key, move |i| {
                    let row = TableRow::new(key(i), [""], Edit::Cols);
                    VirtualRow::Cells(row.widget(0, field(i)))
                });
                let columns = vec![TableColumn::fill("Name", 1.0)];
                Element::table(Table::new(columns, list, |_| Edit::Cols))
            }
        }
    }
}

fn drawn<A: Ui>(h: &Harness<A>) -> String
where
    A::Msg: Clone + 'static,
{
    dump_display_list(h.presented().expect("đã vẽ"))
}

/// Mọi hàng thấy trọn được vẽ chữ của nó.
fn assert_names_are_drawn(h: &Harness<Form>, what: &str) -> Vec<usize> {
    let drawn = drawn(h);
    let mut seen = Vec::new();
    for i in 0..200 {
        let Some(rect) = in_row(h, i, "field").and_then(|id| h.rect_of(&id)) else {
            continue;
        };
        if rect.origin.y < 40.0 || rect.origin.y + rect.size.height > VIEWPORT.height {
            continue;
        }
        let name = format!("{:?}", h.app().names[i]);
        assert!(drawn.contains(&name), "{what}: hàng {i} trống\n{drawn}");
        seen.push(i);
    }
    assert!(seen.len() >= 2, "{what}: {seen:?}");
    seen
}

#[test]
fn a_field_in_a_row_built_by_the_wheel_shows_its_text_and_takes_the_first_key() {
    for place in [Place::Fixed, Place::Estimated, Place::Cell] {
        for area in [false, true] {
            let what = format!("{place:?}, nhiều dòng: {area}");
            let mut h = Harness::new(Form::new(place, area), VIEWPORT);
            assert_names_are_drawn(&h, &what);
            let views = h.view_count();
            wheel(&mut h, 2_000.0);
            assert_eq!(h.view_count(), views, "{what}: con lăn không gọi view");
            let row = assert_names_are_drawn(&h, &what)[1];
            assert!(row > 10, "{what}: hàng {row}");
            let field = in_row(&h, row, "field").expect("ô");
            let rect = h.rect_of(&field).expect("rect");
            // Cuối dòng đầu của ô: con trỏ ở cuối chữ.
            h.click_at(Point::new(
                rect.origin.x + rect.size.width - 12.0,
                rect.origin.y + rect.size.height.min(30.0) / 2.0,
            ));
            assert_eq!(h.focused(), Some(field), "{what}");
            h.type_text("!");
            assert_eq!(h.app().names[row], format!("name {row}!"), "{what}");
        }
    }
}

/// Dựng thêm hàng không đụng tới ô đã có: chữ IME đang soạn còn nguyên.
#[test]
fn building_rows_keeps_the_text_being_composed_in_another_row() {
    let mut h = Harness::new(Form::new(Place::Fixed, false), VIEWPORT);
    let field = in_row(&h, 5, "field");
    let field = field.expect("hàng 5 trong phần dựng dư");
    wheel(&mut h, 60.0);
    h.click(&field);
    h.ime_preedit("zq", Some((2, 2)));
    let before = in_row(&h, 14, "field");
    assert_eq!(before, None, "hàng 14 chưa dựng");
    let views = h.view_count();
    wheel(&mut h, 120.0);
    assert_eq!(h.view_count(), views);
    assert!(h.ui_app().frame_stats().row_calls > 0, "có dựng hàng");
    assert_eq!(h.focused(), Some(field));
    assert!(drawn(&h).contains("zq"), "{}", drawn(&h));
}
