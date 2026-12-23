//! Test của `Element::table` (U-TABLE bước 2) qua API công khai: ô của hàng thẳng với tiêu đề, kéo vạch đổi cỡ cột.

use macon_ui::components::{Element, ElementKind};
use macon_ui::engine::display_list::{DisplayList, Primitive, TextPrimitive};
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::input::{ButtonState, CursorIcon, NamedKey, PointerButton, ScrollDelta};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::{Key, WidgetId};
use macon_ui::layouts::{FixedAdvanceMeasure, Insets, LayoutNode, Length, TextMeasure};
use macon_ui::runtime::Ui;
use macon_ui::styles::audit_text_contrast;
use macon_ui::testing::{Harness, audit_targets};
use macon_ui::themes::Theme;
use macon_ui::widgets::split::{Pane, SplitPane};
use macon_ui::widgets::table::{SortOrder, Table, TableColumn, TableRow, table_rows_id};
use macon_ui::widgets::virtual_list::{RowHeight, VirtualList, VirtualRow};

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Cols(Vec<f32>),
    Select(usize),
}

/// Chỗ đặt bảng trong cửa sổ.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Place {
    Alone,
    Padded,
    /// Hai bảng cạnh nhau, cùng cỡ cột.
    Two,
    /// Trong ô thứ hai của một `SplitPane`.
    InPane,
    /// Trong một `scroll_row`: thiếu chỗ thì cuộn ngang.
    Sideways,
}

struct App {
    cols: Vec<f32>,
    count: usize,
    total: usize,
    place: Place,
    disabled: bool,
    ignore: bool,
    dark: bool,
    selected: Option<usize>,
    sent: Vec<Vec<f32>>,
    picked: Vec<usize>,
}

impl App {
    fn new(count: usize) -> Self {
        let mut cols = vec![90.0; count];
        if let Some(first) = cols.first_mut() {
            *first = 1.0;
        }
        Self {
            cols,
            count,
            total: 100,
            place: Place::Alone,
            disabled: false,
            ignore: false,
            dark: false,
            selected: None,
            sent: Vec::new(),
            picked: Vec::new(),
        }
    }

    fn at(place: Place) -> Self {
        Self {
            place,
            ..Self::new(3)
        }
    }

    /// Cột đầu `fill` (`min` 60), các cột sau `fixed`. Chữ của ô: cột, hàng, rồi một đuôi dài để luôn bị cắt.
    fn table(&self) -> Element<Msg> {
        let columns = self.cols.iter().enumerate().map(|(c, &size)| {
            if c == 0 {
                TableColumn::fill(format!("H{c}"), size).min(60.0)
            } else {
                TableColumn::fixed(format!("H{c}"), size)
            }
        });
        let (count, selected) = (self.count, self.selected);
        let rows = VirtualList::new(
            self.total,
            RowHeight::Fixed(28.0),
            |r| Key::new(format!("r{r}")),
            move |r| {
                let cells = (0..count).map(|c| format!("{c}:{r} {}", "x".repeat(200)));
                let row = TableRow::new(format!("r{r}"), cells, Msg::Select(r));
                VirtualRow::Cells(row.selected(selected == Some(r)))
            },
        );
        let rows = rows.first_selected(selected);
        Element::table(Table::new(columns.collect(), rows, Msg::Cols)).disabled(self.disabled)
    }
}

impl Ui for App {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Cols(cols) => {
                if !self.ignore {
                    self.cols.clone_from(&cols);
                }
                self.sent.push(cols);
            }
            Msg::Select(row) => {
                self.selected = Some(row);
                self.picked.push(row);
            }
        }
    }

    fn view(&self) -> Element<Msg> {
        let table = self.table();
        match self.place {
            Place::Alone => Element::column(vec![table]).fill(),
            Place::Padded => Element::column(vec![table.padding(Insets::all(11.0))]).fill(),
            Place::Two => Element::row(vec![table, self.table()]).fill(),
            Place::InPane => Element::split_pane(SplitPane::row(
                vec![
                    Pane::fixed(Element::label("trái"), 101.0),
                    Pane::fill(table, 1.0),
                ],
                Msg::Cols,
            )),
            Place::Sideways => Element::scroll_row(vec![table]).fill(),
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

const WINDOW: Size = Size {
    width: 616.0,
    height: 240.0,
};

/// Một khung dựng lại sau khung đầu, để danh sách dùng vùng nhìn thật.
fn start(app: App) -> Harness<App> {
    Harness::new(app, WINDOW)
}

fn tables(h: &Harness<App>) -> Vec<WidgetId> {
    let nodes = h.layout().nodes().iter();
    nodes
        .filter(|n| n.tag == "table")
        .map(|n| n.id.clone())
        .collect()
}

/// Tiêu đề của bảng: con đầu của nó.
fn header<'a>(h: &'a Harness<App>, table: &WidgetId) -> &'a LayoutNode {
    let nodes = h.layout().nodes().iter();
    let mut inside = nodes.filter(|n| n.id.is_descendant_of(table));
    inside.find(|n| n.tag == "split_pane").expect("tiêu đề")
}

/// Vùng nội dung của các ô tiêu đề (`cells`) hay các vạch.
fn header_parts(h: &Harness<App>, table: &WidgetId, cells: bool) -> Vec<Rect> {
    let id = header(h, table).id.clone();
    let nodes = h.layout().nodes().iter();
    let parts = nodes.filter(|n| n.id.parent().as_ref() == Some(&id));
    parts
        .filter(|n| (n.tag == "splitter") != cells)
        .map(|n| n.content)
        .collect()
}

fn collect<'a>(list: &'a DisplayList, out: &mut Vec<&'a TextPrimitive>) {
    for p in list.iter() {
        match p {
            Primitive::Text(t) => out.push(t),
            Primitive::Clip(group) => collect(group.content(), out),
            _ => {}
        }
    }
}

fn left(r: Rect) -> f32 {
    r.origin.x
}

fn right(r: Rect) -> f32 {
    r.origin.x + r.size.width
}

/// Mọi ô đang vẽ bắt đầu đúng mép trái và không quá mép phải của cột tiêu đề; mỗi cột có ít nhất một ô. Trả bề rộng các cột.
fn assert_lined_up(h: &mut Harness<App>, what: &str) -> Vec<f32> {
    let ids = tables(h);
    let columns: Vec<Vec<Rect>> = ids.iter().map(|id| header_parts(h, id, true)).collect();
    let bounds: Vec<Rect> = ids.iter().map(|id| h.rect_of(id).expect("bảng")).collect();
    let mut texts = Vec::new();
    collect(h.render(), &mut texts);
    let mut seen: Vec<Vec<usize>> = columns.iter().map(|c| vec![0; c.len()]).collect();
    let mut measure = FixedAdvanceMeasure::default();
    for t in texts {
        let Some((column, _)) = t.text.split_once(':') else {
            continue;
        };
        let column: usize = column.parse().expect("ô ghi số cột");
        let table = bounds
            .iter()
            .position(|b| t.origin.x >= left(*b) && t.origin.x < right(*b));
        let table = table.expect("ô nằm trong một bảng");
        let want = columns[table][column];
        assert_eq!(t.origin.x, left(want), "{what}: mép trái của {:?}", t.text);
        let end = t.origin.x + measure.measure(&t.text, &t.style).width;
        assert!(end <= right(want) + 0.01, "{what}: {end} quá {want:?}");
        seen[table][column] += 1;
    }
    for count in seen.iter().flatten() {
        assert!(*count > 0, "{what}: có cột không vẽ ô nào: {seen:?}");
    }
    let widths = columns[0].iter().map(|c| c.size.width);
    widths.collect()
}

fn pointer(h: &mut Harness<App>, state: ButtonState, position: Point) {
    h.send(PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state,
        position,
    });
}

/// Nhấn giữa vạch `divider` của bảng đầu; trả điểm nhấn.
fn grab(h: &mut Harness<App>, divider: usize) -> Point {
    let table = tables(h).remove(0);
    let bar = header_parts(h, &table, false)[divider];
    let at = Point::new(left(bar) + bar.size.width / 2.0, bar.origin.y + 10.0);
    h.hover(at);
    pointer(h, ButtonState::Pressed, at);
    at
}

/// Điểm trong hàng thấy được thứ `row` của bảng đầu (chưa cuộn).
fn row_point(h: &Harness<App>, row: usize) -> Point {
    let table = tables(h).remove(0);
    let list = h.rect_of(&table_rows_id(&table)).expect("danh sách hàng");
    Point::new(left(list) + 20.0, list.origin.y + 28.0 * row as f32 + 14.0)
}

#[test]
fn the_tree_is_a_header_over_a_scrolled_virtual_list() {
    let table = App::new(3).table();
    assert_eq!(table.tag(), "table");
    let props = table.layout_props();
    assert_eq!(props.width, Length::Fill(1.0));
    assert_eq!(props.height, Length::Fill(1.0));
    let [header, body] = table.children() else {
        panic!("bảng có hai con");
    };
    assert_eq!(header.tag(), "split_pane");
    assert_eq!(header.children().len(), 5, "ba ô và hai vạch");
    assert_eq!(header.layout_props().height, Length::Fixed(32.0));
    assert_eq!(body.tag(), "scroll_view");
    assert_eq!(body.children()[0].tag(), "virtual_list");

    let h = start(App::new(3));
    let id = tables(&h).remove(0);
    let list = h.layout().get(&table_rows_id(&id)).expect("danh sách hàng");
    assert_eq!(list.tag, "virtual_list");
}

#[test]
fn the_header_height_can_be_set() {
    let rows = VirtualList::new(
        0,
        RowHeight::Fixed(28.0),
        |_| Key::new("k"),
        |_| VirtualRow::Cells(TableRow::new("k", ["a"], ())),
    );
    let table = Table::new(vec![TableColumn::fill("A", 1.0)], rows, |_| ());
    let table = Element::table(table.header_height(40.0));
    let height = table.children()[0].layout_props().height;
    assert_eq!(height, Length::Fixed(40.0));
}

#[test]
fn cells_line_up_with_the_header_at_every_scale() {
    for scale in [1.0, 1.25, 1.5, 1.75] {
        for place in [Place::Alone, Place::Padded, Place::Two, Place::InPane] {
            let mut h = Harness::builder(App::at(place), WINDOW)
                .scale(scale)
                .start();
            let what = format!("{place:?} ở tỉ lệ {scale}");
            assert_lined_up(&mut h, &what);
            let at = row_point(&h, 2);
            h.scroll_at(at, 7.0);
            assert_lined_up(&mut h, &format!("{what}, đã cuộn"));
        }
    }
}

#[test]
fn any_number_of_columns_draws() {
    for count in [0, 1, 2, 20] {
        let window = Size::new(2400.0, 240.0);
        let mut h = Harness::new(App::new(count), window);
        assert_eq!(assert_lined_up(&mut h, "số cột").len(), count);
        let at = row_point(&h, 1);
        h.click_at(at);
        assert_eq!(h.app().picked, [1], "{count} cột vẫn chọn được hàng");
    }
}

#[test]
fn rows_with_too_few_or_too_many_cells_draw_what_fits() {
    for cells in [1, 5] {
        let mut app = App::new(3);
        app.count = cells;
        let mut h = start(app);
        let mut texts = Vec::new();
        collect(h.render(), &mut texts);
        let drawn = texts.iter().filter(|t| t.text.contains(":0 ")).count();
        assert_eq!(drawn, cells.min(3));
    }
}

#[test]
fn only_the_rows_near_the_viewport_are_built() {
    let mut app = App::new(6);
    app.total = 100_000;
    let h = start(app);
    let nodes = h.layout().nodes().iter();
    let rows = nodes.filter(|n| n.tag == "list_entry").count();
    assert!((7..60).contains(&rows), "{rows} hàng");
}

/// Hàng đi theo tiêu đề ở mọi khung kéo mà không gọi `view`.
#[test]
fn dragging_a_column_moves_header_and_cells_without_view() {
    let mut h = start(App::new(3));
    let before = assert_lined_up(&mut h, "trước khi kéo");
    let from = grab(&mut h, 0);
    let views = h.view_count();
    for step in 1..=20 {
        let by = step as f32;
        let position = Point::new(from.x - by, from.y);
        h.send(PlatformEvent::PointerMoved { position });
        let stats = h.ui_app().frame_stats();
        assert_eq!((stats.view_calls, stats.rebuilds), (0, 0));
        assert_eq!(stats.layout_passes, 1);
        let now = assert_lined_up(&mut h, "đang kéo");
        assert_eq!(now, [before[0] - by, before[1] + by, before[2]]);
    }
    assert_eq!(h.view_count(), views);
    assert!(h.app().sent.is_empty());
}

#[test]
fn a_header_divider_shows_the_column_resize_cursor() {
    let mut h = start(App::new(3));
    let from = grab(&mut h, 0);
    assert_eq!(h.host().cursor(), CursorIcon::ColResize);
    let position = row_point(&h, 2);
    h.send(PlatformEvent::PointerMoved { position });
    assert_eq!(h.host().cursor(), CursorIcon::ColResize, "đang kéo");
    pointer(&mut h, ButtonState::Released, from);
    h.hover(position);
    assert_eq!(h.host().cursor(), CursorIcon::Pointer, "hàng chọn được");
}

#[test]
fn release_sends_all_widths_once() {
    let mut h = start(App::new(3));
    let from = grab(&mut h, 1);
    let to = Point::new(from.x - 30.0, from.y);
    h.send(PlatformEvent::PointerMoved { position: to });
    pointer(&mut h, ButtonState::Released, to);
    // 616 dp trừ hai vạch 8 dp: cột đầu 420, hai cột sau 90; cỡ tính cả đệm của ô.
    assert_eq!(h.app().sent, [[420.0, 60.0, 120.0]]);
    let shown = assert_lined_up(&mut h, "sau khi nhả");
    assert_eq!(shown, [412.0, 52.0, 104.0]);
}

#[test]
fn ignoring_the_resize_restores_the_columns() {
    let mut app = App::new(3);
    app.ignore = true;
    let mut h = start(app);
    let before = assert_lined_up(&mut h, "trước");
    let from = grab(&mut h, 0);
    let to = Point::new(from.x - 50.0, from.y);
    h.send(PlatformEvent::PointerMoved { position: to });
    assert_ne!(assert_lined_up(&mut h, "đang kéo"), before);
    pointer(&mut h, ButtonState::Released, to);
    assert_eq!(assert_lined_up(&mut h, "sau"), before);
}

#[test]
fn scrolling_while_dragging_keeps_cells_aligned() {
    let mut h = start(App::new(3));
    let from = grab(&mut h, 0);
    let body = row_point(&h, 3);
    for step in 1..=6 {
        let position = Point::new(from.x - 9.0 * step as f32, from.y);
        h.send(PlatformEvent::PointerMoved { position });
        assert_lined_up(&mut h, "kéo");
        h.scroll_at(body, 3.0);
        assert_lined_up(&mut h, "cuộn khi đang kéo");
    }
}

/// Vạch tiêu đề không lấy focus của thân; hàng đang chọn giữ nguyên.
#[test]
fn dragging_a_header_divider_keeps_the_body_focus() {
    let mut h = start(App::new(3));
    let rows = table_rows_id(&tables(&h).remove(0));
    let at = row_point(&h, 2);
    h.click_at(at);
    assert_eq!(h.focused(), Some(rows.clone()));
    let from = grab(&mut h, 0);
    let to = Point::new(from.x - 40.0, from.y);
    h.send(PlatformEvent::PointerMoved { position: to });
    pointer(&mut h, ButtonState::Released, to);
    assert_eq!(h.app().sent.len(), 1);
    assert_eq!(h.focused(), Some(rows));
    h.key(NamedKey::ArrowDown);
    h.key(NamedKey::Enter);
    assert_eq!(h.app().picked, [2, 3], "hàng hoạt động sống qua lần kéo");
}

#[test]
fn a_header_divider_resizes_from_the_keyboard() {
    let mut h = start(App::new(3));
    h.key(NamedKey::Tab);
    h.key(NamedKey::ArrowLeft);
    assert_eq!(h.app().sent, [[404.0, 106.0, 90.0]]);
    assert_lined_up(&mut h, "sau phím");
}

#[test]
fn a_disabled_table_neither_resizes_nor_selects() {
    let mut app = App::new(3);
    app.disabled = true;
    let mut h = start(app);
    let before = assert_lined_up(&mut h, "vô hiệu");
    let from = grab(&mut h, 0);
    let to = Point::new(from.x - 40.0, from.y);
    h.send(PlatformEvent::PointerMoved { position: to });
    pointer(&mut h, ButtonState::Released, to);
    let at = row_point(&h, 1);
    h.click_at(at);
    h.key(NamedKey::Tab);
    assert_eq!(h.focused(), None);
    assert!(h.app().sent.is_empty() && h.app().picked.is_empty());
    assert_eq!(assert_lined_up(&mut h, "vẫn vậy"), before);
    // `disabled(false)` gỡ vô hiệu của mọi phần.
    let mut app = App::new(3);
    app.disabled = true;
    let enabled = app.table().disabled(false);
    let mut all = vec![&enabled];
    while let Some(element) = all.pop() {
        assert!(!element.style_props().disabled, "{}", element.tag());
        all.extend(element.children());
    }
}

#[test]
fn the_header_text_has_enough_contrast() {
    for dark in [false, true] {
        let mut app = App::new(3);
        app.dark = dark;
        app.selected = Some(1);
        let background = app.theme().colors.background;
        let mut h = start(app);
        let issues = audit_text_contrast(h.render(), background);
        assert!(issues.is_empty(), "{issues:#?}");
    }
}

/// Bảng dựng tay không đúng dạng: không panic, hàng vẽ như ngoài bảng (ô đầu chiếm cả hàng).
#[test]
fn hand_made_tables_do_not_panic() {
    struct Hand(usize);
    impl Ui for Hand {
        type Msg = Msg;
        fn update(&mut self, _: Msg) {}
        fn view(&self) -> Element<Msg> {
            let list = || {
                Element::virtual_list(VirtualList::new(
                    3,
                    RowHeight::Fixed(28.0),
                    |r| Key::new(format!("r{r}")),
                    |r| {
                        VirtualRow::Cells(TableRow::new(
                            format!("r{r}"),
                            ["a", "b"],
                            Msg::Select(r),
                        ))
                    },
                ))
            };
            let split = |first, second| {
                let panes = vec![Pane::fill(first, 1.0), Pane::fill(second, 1.0)];
                Element::split_pane(SplitPane::row(panes, Msg::Cols))
            };
            let table = Element::new(ElementKind::Table).fill();
            match self.0 {
                0 => table,
                1 => table.with_child(list()),
                2 => table.with_child(Element::label("x")).with_child(list()),
                // Danh sách nằm trong chính tiêu đề, trước ô cuối của nó.
                3 => table.with_child(split(list(), Element::label("x"))),
                _ => {
                    let panes = vec![Pane::fill(Element::label("x"), 1.0)];
                    let column = Element::split_pane(SplitPane::column(panes, Msg::Cols));
                    table.with_child(column).with_child(list())
                }
            }
        }
    }
    for shape in 0..5 {
        let mut h = Harness::new(Hand(shape), WINDOW);
        let mut texts = Vec::new();
        collect(h.render(), &mut texts);
        let drawn = |cell: &str| texts.iter().filter(|t| t.text == cell).count();
        assert_eq!(drawn("b"), 0, "dạng {shape}");
        assert_eq!(drawn("a"), if shape == 0 { 0 } else { 3 }, "dạng {shape}");
    }
}

// ---------------------------------------------------------------------------------------------
// ui#96: bảng cuộn ngang
// ---------------------------------------------------------------------------------------------

/// Mười cột cần 60 + 9 × 90 + 9 vạch × 8 = 942 dp trong cửa sổ 616 dp.
fn wide() -> Harness<App> {
    let mut app = App::new(10);
    app.place = Place::Sideways;
    start(app)
}

fn sideways(h: &mut Harness<App>, dp: f32) {
    h.send(PlatformEvent::Scroll {
        delta: ScrollDelta::Points { x: -dp, y: 0.0 },
        position: Point::new(300.0, 100.0),
    });
}

/// Mọi ô đang vẽ bắt đầu đúng mép trái cột tiêu đề của nó, và mọi cột có phần nội dung lộ ra đều có ô được vẽ.
fn assert_wide_lined_up(h: &mut Harness<App>, what: &str) {
    let table = tables(h).remove(0);
    let columns = header_parts(h, &table, true);
    let mut texts = Vec::new();
    collect(h.render(), &mut texts);
    let mut seen = vec![false; columns.len()];
    for t in texts {
        if let Some((column, _)) = t.text.split_once(':') {
            let column: usize = column.parse().expect("ô ghi số cột");
            assert_eq!(t.origin.x, left(columns[column]), "{what}: {:?}", t.text);
            seen[column] = true;
        }
    }
    for (column, rect) in columns.iter().enumerate() {
        // Một chữ rộng 7 dp ở cỡ `Body`: cột lộ ra hẹp hơn thế có thể không vẽ gì.
        let shown = right(*rect).min(WINDOW.width) - left(*rect).max(0.0);
        assert!(shown < 20.0 || seen[column], "{what}: cột {column} trống");
    }
}

fn row_offset(h: &Harness<App>) -> f32 {
    let mut nodes = h.layout().nodes().iter();
    let row = nodes.find(|n| n.tag == "scroll_row").expect("vùng cuộn");
    row.scroll.expect("trạng thái cuộn").offset
}

#[test]
fn a_narrow_window_scrolls_the_columns_instead_of_shrinking_them() {
    let mut h = wide();
    let table = tables(&h).remove(0);
    assert_eq!(h.rect_of(&table).unwrap().size.width, 942.0);
    let top = header(&h, &table).rect.origin.y;
    for step in 0..12 {
        assert_wide_lined_up(&mut h, &format!("bước {step}"));
        sideways(&mut h, 37.0);
        h.scroll_at(Point::new(300.0, 100.0), -1.0);
        assert_eq!(
            header(&h, &table).rect.origin.y,
            top,
            "tiêu đề không cuộn dọc"
        );
    }
    assert_eq!(row_offset(&h), 326.0);
}

#[test]
fn a_wide_window_fills_the_table_without_scrolling() {
    let mut app = App::new(3);
    app.place = Place::Sideways;
    let mut h = start(app);
    let widths = assert_lined_up(&mut h, "đủ chỗ");
    let mut alone = start(App::new(3));
    assert_eq!(widths, assert_lined_up(&mut alone, "không cuộn"));
}

#[test]
fn a_divider_drags_in_a_table_scrolled_sideways() {
    let mut h = wide();
    sideways(&mut h, 200.0);
    let from = grab(&mut h, 4);
    let to = Point::new(from.x + 25.0, from.y);
    h.send(PlatformEvent::PointerMoved { position: to });
    assert_wide_lined_up(&mut h, "đang kéo");
    // Cuộn ngang khi đang kéo: vạch vẫn ở dưới con trỏ.
    h.send(PlatformEvent::Scroll {
        delta: ScrollDelta::Points { x: -10.0, y: 0.0 },
        position: to,
    });
    assert_wide_lined_up(&mut h, "cuộn khi đang kéo");
    let table = tables(&h).remove(0);
    let bar = header_parts(&h, &table, false)[4];
    assert_eq!(left(bar) + bar.size.width / 2.0, to.x);
    let before = header_parts(&h, &table, true);
    pointer(&mut h, ButtonState::Released, to);
    assert_eq!(header_parts(&h, &table, true), before, "nhả không xê dịch");
    let sent = &h.app().sent[0];
    assert_eq!((sent[4], sent[5]), (125.0, 55.0));
}

/// Kéo cột rộng ra quá mép vùng nhìn: vạch khuất đi cùng cột nhưng lần kéo vẫn còn.
#[test]
fn a_divider_dragged_out_of_sight_keeps_its_drag() {
    let mut app = App::new(3);
    app.cols = vec![1.0, 300.0, 400.0];
    app.place = Place::Sideways;
    let mut h = start(app);
    let table = tables(&h).remove(0);
    let from = grab(&mut h, 1);
    for by in [100.0, 260.0, 300.0] {
        let position = Point::new(from.x + by, from.y);
        h.send(PlatformEvent::PointerMoved { position });
    }
    assert!(left(header_parts(&h, &table, false)[1]) > WINDOW.width);
    pointer(
        &mut h,
        ButtonState::Released,
        Point::new(from.x + 300.0, from.y),
    );
    assert_eq!(h.app().sent, [[60.0, 600.0, 100.0]]);
}

/// Cột `fill` đang ở `min` nhường chỗ cho cột cố định: khung lúc kéo và khung sau khi nhả vẫn là một.
#[test]
fn dragging_the_fill_column_does_not_jump_on_release() {
    let mut h = wide();
    let from = grab(&mut h, 0);
    for by in [10.0, 25.0, -5.0, 30.0] {
        let position = Point::new(from.x + by, from.y);
        h.send(PlatformEvent::PointerMoved { position });
        assert_wide_lined_up(&mut h, "kéo cột đầu");
    }
    let table = tables(&h).remove(0);
    let before = header_parts(&h, &table, true);
    pointer(
        &mut h,
        ButtonState::Released,
        Point::new(from.x + 30.0, from.y),
    );
    assert_eq!(header_parts(&h, &table, true), before);
}

// ---------------------------------------------------------------------------------------------
// ui#87: cột căn phải, sắp xếp theo tiêu đề
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum SortMsg {
    Cols(Vec<f32>),
    Sort(usize),
    Select,
}

/// Bảng [tên, cỡ (căn phải), ghi chú (không sắp được)]; app tự sắp theo thông điệp.
struct Sorted {
    cols: [f32; 3],
    files: Vec<(&'static str, u32)>,
    by: Option<(usize, SortOrder)>,
    end: bool,
}

impl Sorted {
    fn new() -> Self {
        Self {
            cols: [150.0, 90.0, 120.0],
            files: vec![("b", 7), ("a", 1200), ("c", 35)],
            by: None,
            end: true,
        }
    }
}

impl Ui for Sorted {
    type Msg = SortMsg;

    fn update(&mut self, msg: SortMsg) {
        match msg {
            SortMsg::Cols(cols) => self.cols.copy_from_slice(&cols),
            SortMsg::Sort(column) => {
                let order = match self.by {
                    Some((at, SortOrder::Ascending)) if at == column => SortOrder::Descending,
                    _ => SortOrder::Ascending,
                };
                self.by = Some((column, order));
                match column {
                    0 => self.files.sort_by_key(|f| f.0),
                    _ => self.files.sort_by_key(|f| f.1),
                }
                if order == SortOrder::Descending {
                    self.files.reverse();
                }
            }
            SortMsg::Select => {}
        }
    }

    fn view(&self) -> Element<SortMsg> {
        let order = |c: usize| self.by.filter(|by| by.0 == c).map(|by| by.1);
        let mut size = TableColumn::fixed("Size", self.cols[1]).sort(order(1));
        if self.end {
            size = size.align_end();
        }
        let columns = vec![
            TableColumn::fixed("Name", self.cols[0]).sort(order(0)),
            size,
            TableColumn::fixed("Note", self.cols[2]),
        ];
        let (keys, files) = (self.files.clone(), self.files.clone());
        let rows = VirtualList::new(
            files.len(),
            RowHeight::Fixed(28.0),
            move |i| Key::new(keys[i].0),
            move |i| {
                let (name, size) = files[i];
                let cells = [name.to_owned(), format!("{size}"), "-".to_owned()];
                VirtualRow::Cells(TableRow::new(name, cells, SortMsg::Select))
            },
        );
        Element::table(Table::new(columns, rows, SortMsg::Cols).on_sort(SortMsg::Sort))
    }
}

/// Mọi đoạn chữ đang vẽ: chữ, mép trái, mép phải.
fn drawn(h: &mut Harness<Sorted>) -> Vec<(String, f32, f32)> {
    let mut texts = Vec::new();
    collect(h.render(), &mut texts);
    let mut measure = FixedAdvanceMeasure::default();
    let texts = texts.into_iter().map(|t| {
        let width = measure.measure(&t.text, &t.style).width;
        (t.text.to_string(), t.origin.x, t.origin.x + width)
    });
    texts.collect()
}

fn find(texts: &[(String, f32, f32)], text: &str) -> (f32, f32) {
    let found = texts.iter().find(|t| t.0 == text);
    let found = found.unwrap_or_else(|| panic!("không vẽ {text:?}: {texts:?}"));
    (found.1, found.2)
}

/// Nút sắp xếp trong tiêu đề, theo thứ tự cột.
fn sort_buttons(h: &Harness<Sorted>) -> Vec<WidgetId> {
    let nodes = h.layout().nodes().iter();
    nodes
        .filter(|n| n.tag == "button")
        .map(|n| n.id.clone())
        .collect()
}

#[test]
fn an_end_aligned_column_lines_its_cells_and_title_up_at_the_right_edge() {
    let mut h = Harness::new(Sorted::new(), WINDOW);
    let texts = drawn(&mut h);
    let (_, edge) = find(&texts, "1200");
    for text in ["7", "35", "Size"] {
        let (_, end) = find(&texts, text);
        // Gốc chữ snap xuống lưới pixel, nên mép phải lệch dưới một pixel.
        assert!((end - edge).abs() < 1.0, "{text}: {end}, mép {edge}");
    }
    assert!(find(&texts, "7").0 > find(&texts, "1200").0);
    assert_eq!(
        find(&texts, "a").0,
        find(&texts, "b").0,
        "cột khác căn trái"
    );
    assert_eq!(find(&texts, "Name").0, find(&texts, "a").0);
    // Bỏ căn phải: hàng vẽ lại dù không node nào của nó đổi.
    h.app_mut().end = false;
    h.render();
    let texts = drawn(&mut h);
    assert_eq!(find(&texts, "7").0, find(&texts, "1200").0);
    assert_eq!(find(&texts, "Size").0, find(&texts, "7").0);
}

#[test]
fn a_header_title_sorts_by_pointer_and_by_keyboard_and_shows_the_order() {
    let mut h = Harness::new(Sorted::new(), WINDOW);
    let order = |h: &mut Harness<Sorted>| {
        let texts = drawn(h).into_iter().map(|t| t.0);
        let names = texts.filter(|t| ["a", "b", "c"].contains(&t.as_str()));
        names.collect::<Vec<_>>().concat()
    };
    assert_eq!(order(&mut h), "bac");
    let buttons = sort_buttons(&h);
    assert_eq!(buttons.len(), 2, "cột không gọi `sort` không bấm được");
    h.click(&buttons[0]);
    assert_eq!(order(&mut h), "abc");
    find(&drawn(&mut h), "Name \u{25B4}");
    h.click(&buttons[0]);
    assert_eq!(order(&mut h), "cba");
    find(&drawn(&mut h), "Name \u{25BE}");
    // Nút của cột cỡ: đi bằng Tab, kích hoạt bằng Enter; dấu ở cột cũ mất.
    while h.focused().as_ref() != Some(&buttons[1]) {
        h.press("Tab");
    }
    h.key(NamedKey::Enter);
    assert_eq!(order(&mut h), "bca", "theo cỡ tăng: 7, 35, 1200");
    let texts = drawn(&mut h);
    find(&texts, "Size \u{25B4}");
    find(&texts, "Name");
}

#[test]
fn sort_buttons_are_large_enough_to_press() {
    let h = Harness::new(Sorted::new(), WINDOW);
    let buttons = sort_buttons(&h);
    assert_eq!(buttons.len(), 2);
    let issues = audit_targets(h.ui_app(), &buttons, 24.0);
    assert!(issues.is_empty(), "{issues:?}");
}

#[test]
fn a_column_with_sort_but_no_on_sort_is_a_plain_title() {
    let rows = VirtualList::new(
        0,
        RowHeight::Fixed(28.0),
        |_| Key::new("k"),
        |_| VirtualRow::Cells(TableRow::new("k", ["a"], ())),
    );
    let column = TableColumn::fill("A", 1.0).sort(Some(SortOrder::Ascending));
    let table = Element::table(Table::new(vec![column], rows, |_| ()));
    let cell = &table.children()[0].children()[0];
    assert_eq!(cell.children()[0].tag(), "label");
}
