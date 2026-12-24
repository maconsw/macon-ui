//! Test của widget trong ô (ui#96, `TableRow::widget`) qua API công khai.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use macon_ui::components::Element;
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::input::{NamedKey, ScrollDelta};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::{Key, WidgetId};
use macon_ui::layouts::Length;
use macon_ui::runtime::Ui;
use macon_ui::testing::{Harness, audit_targets};
use macon_ui::widgets::checkbox::Checkbox;
use macon_ui::widgets::table::{Table, TableColumn, TableRow, table_rows_id};
use macon_ui::widgets::virtual_list::{RowHeight, VirtualList, VirtualRow};

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Cols(Vec<f32>),
    Select(usize),
    Check(usize),
    Open(usize),
}

/// Thứ nằm trong cột thứ ba.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Last {
    Button,
    /// Nút rộng 300 dp trong cột 100 dp.
    Wide,
    /// Một danh sách ảo lồng.
    List,
}

struct App {
    /// Hàng theo thứ tự ngược (app vừa sắp lại dữ liệu).
    reversed: bool,
    total: usize,
    last: Last,
    end: bool,
    disabled: bool,
    sideways: bool,
    table: bool,
    checked: Vec<usize>,
    log: Vec<Msg>,
    built: Arc<AtomicUsize>,
}

impl App {
    fn new(total: usize) -> Self {
        Self {
            reversed: false,
            total,
            last: Last::Button,
            end: false,
            disabled: false,
            sideways: false,
            table: true,
            checked: Vec::new(),
            log: Vec::new(),
            built: Arc::default(),
        }
    }
}

const ROW: f32 = 36.0;

fn rows(
    total: usize,
    row: impl Fn(usize) -> VirtualRow<Msg> + Send + Sync + 'static,
) -> VirtualList<Msg> {
    VirtualList::new(
        total,
        RowHeight::Fixed(ROW),
        |i| Key::new(format!("r{i}")),
        row,
    )
}

impl Ui for App {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        if let Msg::Check(i) = msg {
            if self.checked.contains(&i) {
                self.checked.retain(|&at| at != i);
            } else {
                self.checked.push(i);
            }
        }
        self.log.push(msg);
    }

    /// Cột 0 chữ; cột 1 ô đánh dấu `check`; cột 2 nút `open`.
    fn view(&self) -> Element<Msg> {
        let (checked, last, built) = (self.checked.clone(), self.last, Arc::clone(&self.built));
        let (total, reversed) = (self.total, self.reversed);
        let id = move |at: usize| if reversed { total - 1 - at } else { at };
        let key = move |at: usize| Key::new(format!("r{}", id(at)));
        let list = VirtualList::new(total, RowHeight::Fixed(ROW), key, move |at| {
            let i = id(at);
            built.fetch_add(1, Ordering::Relaxed);
            let check = Checkbox::new("", checked.contains(&i), Msg::Check(i));
            let check = Element::checkbox(check).with_key("check");
            let open = Element::button("Mở", Msg::Open(i)).with_key("open");
            let open = match last {
                Last::Button => open,
                Last::Wide => open.width(Length::Fixed(300.0)),
                Last::List => Element::virtual_list(rows(9, |i| {
                    VirtualRow::Cells(TableRow::new(format!("r{i}"), ["x"], Msg::Select(i)))
                })),
            };
            let row = TableRow::new(format!("r{i}"), [format!("tệp {i}")], Msg::Select(i));
            VirtualRow::Cells(row.widget(1, check).widget(2, open))
        });
        let name = TableColumn::fill("Tên", 1.0).min(120.0);
        let action = TableColumn::fixed("Việc", 100.0);
        let action = if self.end { action.align_end() } else { action };
        let columns = vec![name, TableColumn::fixed("Chọn", 80.0), action];
        let body = if self.table {
            Element::table(Table::new(columns, list, Msg::Cols)).disabled(self.disabled)
        } else {
            Element::scroll_view(vec![Element::virtual_list(list).with_key("list")]).fill()
        };
        let body = if self.sideways {
            Element::scroll_row(vec![body]).fill()
        } else {
            body
        };
        Element::column(vec![
            Element::button("trước", Msg::Open(9000)).with_key("before"),
            body.with_key("body"),
            Element::button("sau", Msg::Open(9001)).with_key("after"),
        ])
        .fill()
    }
}

fn start(app: App) -> Harness<App> {
    Harness::new(app, Size::new(420.0, 300.0))
}

/// Widget khoá `name` trong hàng `row`.
fn find(h: &Harness<App>, row: usize, name: &str) -> Option<WidgetId> {
    let row = format!("r{row}");
    let nodes = h.layout().nodes();
    let row = nodes
        .iter()
        .find(|n| n.tag == "list_entry" && keyed(&n.id, &row))?;
    let mut inside = nodes.iter().filter(|n| n.id.is_descendant_of(&row.id));
    inside.find(|n| keyed(&n.id, name)).map(|n| n.id.clone())
}

fn keyed(id: &WidgetId, key: &str) -> bool {
    let parent = id.parent();
    parent.is_some_and(|parent| parent.keyed_child(Key::new(key)) == *id)
}

fn widget(h: &Harness<App>, row: usize, name: &str) -> WidgetId {
    find(h, row, name).unwrap_or_else(|| panic!("hàng {row} không có {name}"))
}

fn rect(h: &Harness<App>, row: usize, name: &str) -> Rect {
    h.rect_of(&widget(h, row, name)).expect("rect")
}

fn list(h: &Harness<App>) -> WidgetId {
    let table = h.layout().nodes().iter().find(|n| n.tag == "table");
    table_rows_id(&table.expect("bảng").id)
}

/// Vùng nội dung của ô tiêu đề thứ `column`.
fn column(h: &Harness<App>, column: usize) -> Rect {
    let nodes = h.layout().nodes();
    let header = nodes
        .iter()
        .find(|n| n.tag == "split_pane")
        .expect("tiêu đề");
    let mut parts = nodes
        .iter()
        .filter(|n| n.id.parent().as_ref() == Some(&header.id) && n.tag != "splitter");
    parts.nth(column).expect("cột").content
}

fn tab(h: &mut Harness<App>, backwards: bool) -> Option<WidgetId> {
    h.press(if backwards { "Shift+Tab" } else { "Tab" });
    h.focused()
}

/// Tab từ nút đầu tới danh sách, qua các vạch của tiêu đề.
fn focus_list(h: &mut Harness<App>) {
    for _ in 0..10 {
        if tab(h, false) == Some(list(h)) {
            return;
        }
    }
    panic!("Tab không tới danh sách");
}

#[test]
fn a_widget_in_a_cell_takes_the_click_and_the_rest_of_the_row_selects() {
    let mut h = start(App::new(20));
    let open = widget(&h, 2, "open");
    h.click(&open);
    assert_eq!(h.app().log, [Msg::Open(2)]);
    let check = widget(&h, 1, "check");
    h.click(&check);
    h.click(&check);
    assert_eq!(h.app().log[1..], [Msg::Check(1), Msg::Check(1)]);
    assert!(h.app().checked.is_empty());
    // Chỗ trống của ô và cột chữ là của hàng.
    let at = rect(&h, 3, "open");
    let beside = Point::new(at.origin.x + at.size.width + 6.0, at.origin.y + 10.0);
    h.click_at(beside);
    h.click_at(Point::new(20.0, at.origin.y + 10.0));
    let selects = h.app().log[3..].iter();
    assert_eq!(selects.filter(|m| **m == Msg::Select(3)).count(), 2);
}

#[test]
fn cell_widgets_sit_in_their_column_and_row_at_every_scale_and_offset() {
    for sideways in [false, true] {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let app = App {
                sideways,
                ..App::new(100_000)
            };
            let width = if sideways { 210.0 } else { 420.0 };
            let builder = Harness::builder(app, Size::new(width, 300.0));
            let mut h = builder.scale(scale).start();
            // Vài khung ở đầu bảng, rồi vài khung quanh cuối bảng 100.000 hàng.
            for (step, y) in [-0.7, -5.3, -1.0e7, 3.3].into_iter().enumerate() {
                h.send(PlatformEvent::Scroll {
                    delta: ScrollDelta::Points { x: -13.3, y },
                    position: Point::new(60.0, 150.0),
                });
                let nodes: Vec<_> = h.layout().nodes().to_vec();
                let mut seen = 0;
                for row in nodes.iter().filter(|n| n.tag == "list_entry") {
                    for (at, name) in [(1, "check"), (2, "open")] {
                        let widget = nodes
                            .iter()
                            .find(|n| n.id.is_descendant_of(&row.id) && keyed(&n.id, name))
                            .expect("widget");
                        let want = column(&h, at);
                        let what = format!("{sideways} x{scale} bước {step} {:?}", widget.id);
                        assert_eq!(widget.rect.origin.x, want.origin.x, "{what}");
                        let middle = |r: Rect| r.origin.y + r.size.height / 2.0;
                        let off = middle(widget.rect) - middle(row.rect);
                        assert!(off.abs() <= 1.01 / scale, "{what}: lệch {off}");
                        seen += 1;
                    }
                }
                assert!(seen >= 10, "{seen}");
            }
        }
    }
}

#[test]
fn an_end_aligned_column_puts_its_widget_at_the_far_edge() {
    let h = start(App {
        end: true,
        ..App::new(20)
    });
    let (at, want) = (rect(&h, 1, "open"), column(&h, 2));
    assert_eq!(at.origin.x + at.size.width, want.origin.x + want.size.width);
}

#[test]
fn a_widget_wider_than_its_column_stays_inside_it() {
    let mut h = start(App {
        last: Last::Wide,
        end: false,
        ..App::new(20)
    });
    let (at, want) = (rect(&h, 1, "open"), column(&h, 2));
    assert_eq!(at.origin.x, want.origin.x);
    let node = h.layout().get(&widget(&h, 1, "open")).expect("nút").clone();
    let clip = node.clip.expect("cắt theo ô");
    assert!(clip.origin.x + clip.size.width <= want.origin.x + want.size.width + 8.01);
    h.click_at(Point::new(at.origin.x + 5.0, at.origin.y + 5.0));
    assert_eq!(h.app().log, [Msg::Open(1)]);
}

#[test]
fn tab_visits_the_widgets_of_the_active_row_only() {
    let mut h = start(App::new(50));
    focus_list(&mut h);
    h.key(NamedKey::ArrowDown);
    h.key(NamedKey::ArrowDown);
    let (check, open) = (widget(&h, 2, "check"), widget(&h, 2, "open"));
    assert_eq!(tab(&mut h, false), Some(check.clone()));
    h.key(NamedKey::Space);
    assert_eq!(h.app().checked, [2]);
    assert_eq!(h.focused(), Some(check.clone()), "giữ focus sau khi đổi");
    assert_eq!(tab(&mut h, false), Some(open.clone()));
    h.key(NamedKey::Enter);
    assert_eq!(h.app().log.last(), Some(&Msg::Open(2)));
    let after = tab(&mut h, false).expect("nút sau");
    assert!(keyed(&after, "after"), "{after}");
    assert_eq!(tab(&mut h, true), Some(open));
    assert_eq!(tab(&mut h, true), Some(check));
    assert_eq!(tab(&mut h, true), Some(list(&h)));
}

#[test]
fn clicking_a_widget_makes_its_row_active() {
    let mut h = start(App::new(50));
    let open = widget(&h, 3, "open");
    h.click(&open);
    assert_eq!(h.focused(), Some(open));
    let check = widget(&h, 3, "check");
    assert_eq!(tab(&mut h, true), Some(check));
    assert_eq!(tab(&mut h, true), Some(list(&h)));
    h.key(NamedKey::ArrowDown);
    assert_eq!(tab(&mut h, false), Some(widget(&h, 4, "check")));
}

#[test]
fn rows_outside_the_view_are_not_built_and_end_costs_the_same_at_any_length() {
    let cost = |total: usize| {
        let mut h = start(App::new(total));
        focus_list(&mut h);
        h.app().built.store(0, Ordering::Relaxed);
        h.key(NamedKey::End);
        let built = h.app().built.load(Ordering::Relaxed);
        assert!(find(&h, total - 1, "open").is_some(), "hàng cuối có widget");
        assert_eq!(find(&h, 0, "open"), None, "hàng đầu không còn dựng");
        assert_eq!(
            tab(&mut h, false),
            Some(widget(&h, total - 1, "check")),
            "Tab vào hàng cuối"
        );
        (built, h.layout().nodes().len())
    };
    let (short, long) = (cost(1_000), cost(100_000));
    assert_eq!(short, long);
    assert!(long.1 < 250, "{long:?}");
}

#[test]
fn a_focused_widget_scrolled_out_of_the_table_gives_focus_to_the_list() {
    let mut h = start(App::new(500));
    let open = widget(&h, 1, "open");
    h.click(&open);
    h.scroll_at(Point::new(60.0, 150.0), -60.0);
    assert_eq!(find(&h, 1, "open"), None, "hàng đã ra khỏi dải dựng");
    assert_eq!(h.focused(), Some(list(&h)));
    // Danh sách vẫn ở hàng 1: mũi tên đi tiếp từ đó.
    h.key(NamedKey::ArrowDown);
    assert_eq!(tab(&mut h, false), Some(widget(&h, 2, "check")));
}

#[test]
fn a_disabled_table_disables_the_widgets_in_its_cells() {
    let mut h = start(App {
        disabled: true,
        ..App::new(20)
    });
    let at = rect(&h, 1, "open");
    h.click_at(Point::new(at.origin.x + 5.0, at.origin.y + 5.0));
    assert!(h.app().log.is_empty(), "{:?}", h.app().log);
    let ids = h.interactive_ids();
    assert!(!ids.contains(&widget(&h, 1, "open")));
}

#[test]
fn a_list_nested_in_a_cell_stays_empty_and_does_not_disturb_the_table() {
    let mut h = start(App {
        last: Last::List,
        ..App::new(500)
    });
    for _ in 0..3 {
        h.scroll_at(Point::new(60.0, 150.0), -9.0);
        let entries = h.layout().nodes().iter().filter(|n| n.tag == "list_entry");
        let owner = list(&h);
        let mut count = 0;
        for entry in entries {
            assert_eq!(entry.id.parent().as_ref(), Some(&owner));
            count += 1;
        }
        assert!(count > 5);
    }
}

#[test]
fn outside_a_table_no_cell_widget_is_reachable() {
    let mut h = start(App {
        table: false,
        ..App::new(20)
    });
    let at = h.rect_of(&widget(&h, 1, "open")).expect("nút");
    let ids = h.interactive_ids();
    assert!(!ids.contains(&widget(&h, 1, "open")), "{at:?}");
    h.render();
}

#[test]
fn cell_widgets_pass_the_target_audit() {
    let h = start(App::new(20));
    // Trừ hàng cuối đang bị mép vùng nhìn cắt.
    let mut ids = h.interactive_ids();
    ids.retain(|id| !id.to_string().contains("r5"));
    assert!(ids.contains(&widget(&h, 4, "open")));
    let issues = audit_targets(h.ui_app(), &ids, 24.0);
    assert!(issues.is_empty(), "{issues:?}");
}

/// Hàng hoạt động đi theo khoá của nó khi app sắp lại dữ liệu, dù hàng đó không còn trong vùng nhìn.
#[test]
fn the_active_row_follows_its_key_when_the_app_sorts() {
    for total in [6, 5_000] {
        let mut h = start(App::new(total));
        focus_list(&mut h);
        h.key(NamedKey::ArrowDown);
        h.key(NamedKey::ArrowDown);
        h.app_mut().reversed = true;
        h.post([Msg::Cols(Vec::new())]);
        assert_eq!(h.focused(), Some(list(&h)));
        // Đứng sau `r2` trong thứ tự mới là `r1`.
        h.key(NamedKey::ArrowDown);
        assert_eq!(tab(&mut h, false), Some(widget(&h, 1, "check")), "{total}");
        h.key(NamedKey::Space);
        assert_eq!(h.app().checked, [1]);
    }
}
