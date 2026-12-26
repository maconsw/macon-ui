//! Test của widget nằm trong hàng ảo mà **con lăn** vừa dựng hay vừa bỏ (khung chỉ layout lại, không gọi `view`): ô nhập có
//! chữ và nhận phím ngay, canvas được báo mất trạng thái, danh sách lồng được báo lỗi.
//! Thuần CPU: `FakeHost`, bản đo cố định, sự kiện giả.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use macon_ui::app::UiError;
use macon_ui::components::Element;
use macon_ui::engine::display_list::DisplayList;
use macon_ui::engine::geometry::{Point, Size};
use macon_ui::engine::input::{ButtonState, PointerButton, ScrollDelta};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::{Key, WidgetId};
use macon_ui::layouts::Length;
use macon_ui::runtime::Ui;
use macon_ui::testing::{Harness, dump_display_list};
use macon_ui::widgets::canvas::{Canvas, CanvasEvent};
use macon_ui::widgets::table::{Table, TableColumn, TableRow};
use macon_ui::widgets::text_area::TextArea;
use macon_ui::widgets::text_input::TextInput;
use macon_ui::widgets::virtual_list::{RowHeight, VirtualList, VirtualListError, VirtualRow};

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
    let row = built_row(h, row)?;
    let mut nodes = h.layout().nodes().iter();
    nodes
        .find(|n| n.id.is_descendant_of(&row) && keyed(&n.id, Key::new(name)))
        .map(|n| n.id.clone())
}

/// Hàng `row`, nếu nó đang được dựng.
fn built_row<A: Ui>(h: &Harness<A>, row: usize) -> Option<WidgetId>
where
    A::Msg: Clone + 'static,
{
    let mut nodes = h.layout().nodes().iter();
    nodes
        .find(|n| n.tag == "list_entry" && keyed(&n.id, key(row)))
        .map(|n| n.id.clone())
}

fn keyed(id: &WidgetId, key: Key) -> bool {
    id.parent().is_some_and(|p| p.keyed_child(key) == *id)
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

// ---------------------------------------------------------------------------------------------
// Canvas
// ---------------------------------------------------------------------------------------------

struct Canvases {
    log: Vec<(usize, CanvasEvent)>,
}

impl Ui for Canvases {
    type Msg = (usize, CanvasEvent);

    fn update(&mut self, msg: Self::Msg) {
        self.log.push(msg);
    }

    fn view(&self) -> Element<Self::Msg> {
        scrolled(200, RowHeight::Fixed(ROW), |i| {
            // Không trả lời sự kiện cuộn: trả lời thì có thông điệp, và khung cuộn thành khung dựng lại.
            let canvas = Canvas::new(|_| DisplayList::new())
                .on_event(move |e| (!matches!(e, CanvasEvent::Scroll { .. })).then_some((i, e)));
            Element::canvas(canvas)
                .width(Length::Fixed(100.0))
                .height(Length::Fixed(ROW))
                .with_key("canvas")
        })
    }
}

/// Các thông báo mất trạng thái của khung cuộn đi `dy`, khung chỉ layout lại: `app_mut` cũng đánh dấu dựng lại, nên nhật ký
/// không được xoá mà chỉ đọc từ chỗ cũ.
fn lost_by_wheel(h: &mut Harness<Canvases>, dy: f32) -> Vec<(usize, CanvasEvent)> {
    let (from, views) = (h.app().log.len(), h.view_count());
    h.send_before_redraw(PlatformEvent::Scroll {
        delta: ScrollDelta::Points { x: 0.0, y: -dy },
        position: BESIDE,
    });
    assert_eq!(h.app().log[from..], [], "con lăn chưa phát gì");
    h.send(PlatformEvent::RedrawRequested);
    // Chỉ thông điệp của các thông báo làm `view` chạy lại, một lần.
    assert!(h.view_count() <= views + 1, "{:?}", h.app().log);

    let lost = |e: &CanvasEvent| {
        matches!(
            e,
            CanvasEvent::CaptureLost | CanvasEvent::PointerLeft | CanvasEvent::FocusLost
        )
    };
    let log = h.app().log[from..].iter();
    log.filter(|(_, e)| lost(e)).cloned().collect()
}

#[test]
fn a_focused_canvas_whose_row_is_scrolled_away_hears_that_it_lost_the_focus() {
    let mut h = Harness::new(Canvases { log: Vec::new() }, VIEWPORT);
    let canvas = in_row(&h, 1, "canvas").expect("canvas");
    h.click(&canvas);
    assert_eq!(h.focused(), Some(canvas.clone()));
    h.hover(BESIDE);
    let lost = lost_by_wheel(&mut h, 2_000.0);
    assert_eq!(h.rect_of(&canvas), None, "hàng đã bị bỏ");
    assert_eq!(lost, [(1, CanvasEvent::FocusLost)]);
    // Hàng trở lại là canvas mới: không nghe lại lần mất cũ.
    assert_eq!(lost_by_wheel(&mut h, -2_000.0), []);
}

#[test]
fn a_canvas_dragged_while_its_row_is_scrolled_away_hears_that_it_lost_the_capture() {
    let mut h = Harness::new(Canvases { log: Vec::new() }, VIEWPORT);
    let at = Point::new(20.0, ROW + 10.0);
    h.hover(at);
    h.send(PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state: ButtonState::Pressed,
        position: at,
    });
    // Kéo ra khỏi canvas: hover mất ngay ở đây, capture còn giữ. Con lăn ở ngoài canvas nên tới danh sách.
    h.hover(BESIDE);
    let lost = lost_by_wheel(&mut h, 2_000.0);
    let of = |event| lost.iter().filter(|(i, e)| (*i, e) == (1, &event)).count();
    assert_eq!(of(CanvasEvent::CaptureLost), 1, "{lost:?}");
    assert_eq!(of(CanvasEvent::FocusLost), 1, "{lost:?}");
}

/// Vùng cuộn có ô nhập ở trên một danh sách ảo; cạnh nó là một canvas, chỉ có khi ô còn trống.
struct Search {
    query: String,
    log: Vec<CanvasEvent>,
}

#[derive(Debug, Clone)]
enum SearchMsg {
    Query(String),
    Canvas(CanvasEvent),
}

impl Ui for Search {
    type Msg = SearchMsg;

    fn update(&mut self, msg: SearchMsg) {
        match msg {
            SearchMsg::Query(query) => self.query = query,
            SearchMsg::Canvas(event) => self.log.push(event),
        }
    }

    fn view(&self) -> Element<SearchMsg> {
        let field = TextInput::new(self.query.as_str(), SearchMsg::Query);
        let list = VirtualList::new(200, RowHeight::Fixed(ROW), key, |i| {
            VirtualRow::content(key(i), Element::label(format!("row {i}")))
        });
        let area = Element::scroll_view(vec![
            Element::text_input(field).with_key("field"),
            Element::virtual_list(list).with_key("list"),
        ]);
        let mut parts = vec![area.with_key("area").fill()];
        if self.query.is_empty() {
            let canvas =
                Canvas::new(|_| DisplayList::new()).on_event(|e| Some(SearchMsg::Canvas(e)));
            let canvas = Element::canvas(canvas).width(Length::Fixed(40.0));
            parts.push(canvas.with_key("canvas"));
        }
        Element::row(parts).fill()
    }
}

/// Một khung vừa dựng lại (gỡ canvas) vừa cuộn về con trỏ của ô vừa gõ (dựng hàng mới): lần layout lại không làm mất thông báo
/// mà lần dựng lại vừa xếp.
#[test]
fn a_canvas_removed_in_a_frame_that_also_scrolls_to_the_caret_hears_that_the_pointer_left() {
    let app = Search {
        query: String::new(),
        log: Vec::new(),
    };
    let mut h = Harness::new(app, VIEWPORT);
    let find = |h: &Harness<Search>, tag: &str| {
        let node = h.layout().nodes().iter().find(|n| n.tag == tag);
        node.map(|n| n.id.clone())
    };
    let field = find(&h, "text_input").expect("ô");
    let canvas = find(&h, "canvas").expect("canvas");
    h.click(&field);
    wheel(&mut h, 2_000.0);
    assert_eq!(built_row(&h, 0), None, "hàng đầu đã bị bỏ");
    let rect = h.rect_of(&canvas).expect("canvas đang hiện");
    h.hover(Point::new(rect.origin.x + 5.0, 50.0));
    assert_eq!(h.focused(), Some(field));
    let (from, views) = (h.app().log.len(), h.view_count());

    h.send_before_redraw(PlatformEvent::TextInput("a".to_owned()));
    assert_eq!(h.app().query, "a");
    assert_eq!(h.app().log[from..], [], "canvas còn đó tới khung sau");
    h.send(PlatformEvent::RedrawRequested);

    assert!(h.view_count() > views, "khung dựng lại");
    assert_eq!(h.rect_of(&canvas), None, "canvas đã bị gỡ");
    assert!(built_row(&h, 0).is_some(), "đã cuộn về ô");
    assert_eq!(h.app().log[from..], [CanvasEvent::PointerLeft]);
}

// ---------------------------------------------------------------------------------------------
// Danh sách lồng
// ---------------------------------------------------------------------------------------------

/// Hàng 30 chứa một bảng `inner` hàng.
struct Nested {
    inner: usize,
}

impl Ui for Nested {
    type Msg = usize;

    fn update(&mut self, inner: usize) {
        self.inner = inner;
    }

    fn view(&self) -> Element<usize> {
        let inner = self.inner;
        scrolled(200, RowHeight::Fixed(ROW), move |i| {
            if i != 30 {
                return Element::label(format!("row {i}"));
            }
            let rows = VirtualList::new(inner, RowHeight::Fixed(ROW), key, |i| {
                VirtualRow::Cells(TableRow::new(key(i), ["cell"], 0))
            });
            let columns = vec![TableColumn::fill("Title", 1.0)];
            Element::table(Table::new(columns, rows, |_| 0)).with_key("table")
        })
    }
}

#[test]
fn a_list_nested_in_a_row_is_reported_and_the_frame_is_still_shown() {
    let mut h = Harness::new(Nested { inner: 3 }, VIEWPORT);
    assert_eq!(h.ui_app().last_error(), None, "hàng 30 chưa dựng");
    wheel(&mut h, 28.0 * ROW);
    let nested = in_row(&h, 30, "table").expect("bảng");
    let is_nested = |h: &Harness<Nested>| match h.ui_app().last_error() {
        Some(UiError::VirtualList(VirtualListError::Nested { id })) => id.is_descendant_of(&nested),
        _ => false,
    };
    assert!(is_nested(&h), "{:?}", h.ui_app().last_error());
    let shown = drawn(&h);
    assert!(
        shown.contains("row 29") && shown.contains("Title"),
        "{shown}"
    );
    // Khung dựng lại báo như khung chỉ cuộn.
    h.post([4]);
    assert!(is_nested(&h), "{:?}", h.ui_app().last_error());
    // Bảng không có hàng thì không thiếu gì.
    h.post([0]);
    assert_eq!(h.ui_app().last_error(), None);
    h.post([3]);
    assert!(is_nested(&h));
    wheel(&mut h, -28.0 * ROW);
    assert_eq!(h.ui_app().last_error(), None, "hàng 30 đã bị bỏ");
}

// ---------------------------------------------------------------------------------------------
// Chi phí của khung cuộn ngoài danh sách
// ---------------------------------------------------------------------------------------------

/// Thông điệp đếm số lần nó bị chép.
#[derive(Debug)]
struct Counted(Arc<AtomicUsize>);

impl Clone for Counted {
    fn clone(&self) -> Self {
        self.0.fetch_add(1, Ordering::Relaxed);
        Self(Arc::clone(&self.0))
    }
}

/// Một danh sách cạnh `buttons` nút không liên quan.
struct Beside {
    buttons: usize,
    height: RowHeight,
    copies: Arc<AtomicUsize>,
}

const BUTTONS: usize = 50;

impl Ui for Beside {
    type Msg = Counted;

    fn update(&mut self, _: Counted) {}

    fn view(&self) -> Element<Counted> {
        let buttons = (0..self.buttons)
            .map(|i| Element::button(format!("{i}"), Counted(Arc::clone(&self.copies))))
            .collect();
        let list = scrolled(500, self.height, |i| Element::label(format!("row {i}")));
        Element::column(vec![
            list.height(Length::Fill(1.0)),
            Element::scroll_view(buttons).height(Length::Fixed(40.0)),
        ])
        .fill()
    }
}

/// Khung cuộn dựng hàng mới không chép phần cây ngoài danh sách. Mỗi lần layout dựng một chỉ mục input, và chỉ mục giữ một bản
/// của thông điệp mỗi nút: đó là mọi lần chép được phép.
#[test]
fn building_rows_by_scrolling_does_not_copy_the_rest_of_the_tree() {
    // Ước lượng cao hơn hàng thật nhiều lần: khung phải dựng thêm hàng sau khi đo.
    for height in [RowHeight::Fixed(ROW), RowHeight::Estimated(400.0)] {
        let copies = Arc::new(AtomicUsize::new(0));
        let app = Beside {
            buttons: BUTTONS,
            height,
            copies: Arc::clone(&copies),
        };
        let mut h = Harness::new(app, VIEWPORT);
        let mut applies = 0;
        for step in 0..5 {
            copies.store(0, Ordering::Relaxed);
            wheel(&mut h, 1_000.0);
            let stats = h.ui_app().frame_stats();
            assert_eq!(h.ui_app().last_error(), None);
            assert_eq!(stats.view_calls, 0, "{height:?}, bước {step}: chỉ cuộn");
            assert!(stats.applies > 0, "{height:?}, bước {step}: phải dựng hàng");
            applies = applies.max(stats.applies);
            assert_eq!(
                copies.load(Ordering::Relaxed),
                BUTTONS * stats.layout_passes as usize,
                "{height:?}, bước {step}: {stats:?}"
            );
        }
        let measured = matches!(height, RowHeight::Estimated(_));
        assert_eq!(applies > 1, measured, "{height:?}: nhánh dựng thêm hàng");
    }
}

/// Khung cuộn dựng hàng mới chỉ áp danh sách và các hàng của nó: số nút được áp và được so không đổi theo số nút ngoài danh sách.
#[test]
fn building_rows_by_scrolling_applies_only_the_list_and_its_rows() {
    for height in [RowHeight::Fixed(ROW), RowHeight::Estimated(400.0)] {
        let frames = |buttons: usize| {
            let app = Beside {
                buttons,
                height,
                copies: Arc::default(),
            };
            let mut h = Harness::new(app, VIEWPORT);
            // Lăn xuống rồi lăn lên: dải hàng dài ra và ngắn lại.
            let steps = [1_000.0, 1_000.0, 90.0, -2_000.0, 1_000.0];
            steps.map(|dy| {
                wheel(&mut h, dy);
                assert_eq!(h.ui_app().last_error(), None);
                let s = h.ui_app().frame_stats();
                assert_eq!(s.view_calls, 0, "chỉ cuộn");
                (
                    s.applies,
                    s.nodes_reconciled,
                    s.nodes_classified,
                    s.node_allocs,
                    s.nodes_removed,
                )
            })
        };
        let few = frames(1);
        assert!(few.iter().any(|f| f.0 > 0 && f.3 > 0), "{few:?}");
        assert_eq!(few, frames(500), "{height:?}");
    }
}
