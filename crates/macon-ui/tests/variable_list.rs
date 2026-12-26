//! Test của #158: danh sách ảo có hàng cao khác nhau (`RowHeight::Estimated`, `VirtualRow::content`), và chỗ đang đọc đứng yên
//! khi nội dung phía trên đổi. Thuần CPU: `FakeHost`, bản đo cố định, sự kiện giả.

use std::sync::Arc;

use macon_ui::app::{UiCx, UiFrameStats};
use macon_ui::components::Element;
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::input::ScrollDelta;
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::WidgetId;
use macon_ui::layouts::{Length, ScrollInfo};
use macon_ui::runtime::Ui;
use macon_ui::testing::Harness;
use macon_ui::widgets::list::{ListItem, ListView};
use macon_ui::widgets::rich_text::RichText;
use macon_ui::widgets::virtual_list::{RowHeight, VirtualList, VirtualRow};

const VIEWPORT: Size = Size {
    width: 300.0,
    height: 300.0,
};
const VIEW: f32 = 200.0;
const INSIDE: Point = Point { x: 50.0, y: 50.0 };
const ESTIMATE: f32 = 40.0;

#[derive(Debug, Clone, PartialEq)]
enum Body {
    /// Hộp cao đúng chừng này.
    Tall(f32),
    /// Nhãn xuống dòng theo bề rộng.
    Text(String),
    /// `RichText`, chọn được.
    Rich(String),
    /// Nút cao 40.
    Button,
}

type Item = (u32, Body);

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    /// Đổi dữ liệu: danh sách hàng mới.
    Set(Vec<Item>),
    Lead(f32),
    Width(f32),
    Jump,
    Pressed(u32),
}

struct App {
    items: Arc<Vec<Item>>,
    height: RowHeight,
    follow: bool,
    /// Chiều cao của khối đứng trên danh sách, trong cùng vùng cuộn.
    lead: f32,
    /// Bề rộng của vùng cuộn; vô cực: bằng cửa sổ.
    width: f32,
    index_of: bool,
    log: Vec<Msg>,
}

fn tall(ids: std::ops::Range<u32>) -> Vec<Item> {
    ids.map(|id| (id, Body::Tall(height_of(id)))).collect()
}

/// 20 tới 110, khác hẳn ước lượng ở phần lớn hàng.
fn height_of(id: u32) -> f32 {
    20.0 + (id * 37 % 10) as f32 * 10.0
}

fn app(items: Vec<Item>) -> App {
    App {
        items: Arc::new(items),
        height: RowHeight::Estimated(ESTIMATE),
        follow: false,
        lead: 0.0,
        width: 200.0,
        index_of: false,
        log: Vec::new(),
    }
}

fn area_id() -> WidgetId {
    WidgetId::from_keys(["area"])
}

fn list_id() -> WidgetId {
    WidgetId::from_keys(["area", "list"])
}

fn row_id(id: u32) -> WidgetId {
    list_id().keyed_child(format!("m{id}").into())
}

impl Ui for App {
    type Msg = Msg;

    fn update(&mut self, _: Msg) {}

    fn on_message(&mut self, msg: Msg, cx: &mut UiCx<'_>) {
        match msg {
            Msg::Set(items) => self.items = Arc::new(items),
            Msg::Lead(h) => self.lead = h,
            Msg::Width(w) => self.width = w,
            Msg::Jump => assert!(cx.scroll_to_end(&area_id())),
            Msg::Pressed(_) => self.log.push(msg),
        }
    }

    fn view(&self) -> Element<Msg> {
        let (keys, rows) = (Arc::clone(&self.items), Arc::clone(&self.items));
        let mut list = VirtualList::new(
            rows.len(),
            self.height,
            move |i| format!("m{}", keys[i].0).into(),
            move |i| {
                let (id, body) = &rows[i];
                let content = match body {
                    Body::Tall(h) => Element::column(vec![]).height(Length::Fixed(*h)),
                    Body::Text(text) => Element::label(text.as_str()).wrap(true),
                    Body::Rich(text) => Element::rich_text(RichText::new([text.as_str()])),
                    Body::Button => Element::button("Copy", Msg::Pressed(*id))
                        .height(Length::Fixed(40.0))
                        .with_key("copy"),
                };
                VirtualRow::content(format!("m{id}"), content)
            },
        );
        if self.index_of {
            let items = Arc::clone(&self.items);
            list = list.index_of(move |key| {
                let mut ids = items.iter().map(|item| format!("m{}", item.0));
                ids.position(|id| id == key.as_str())
            });
        }
        let lead = Element::column(vec![])
            .height(Length::Fixed(self.lead))
            .with_key("lead");
        let area = Element::scroll_view(vec![lead, Element::virtual_list(list).with_key("list")])
            .with_key("area")
            .follow_end(self.follow)
            .width(if self.width.is_finite() {
                Length::Fixed(self.width)
            } else {
                Length::Fill(1.0)
            })
            .height(Length::Fixed(VIEW));
        Element::column(vec![area])
    }
}

fn start(app: App) -> Harness<App> {
    let h = Harness::new(app, VIEWPORT);
    check(&h);
    h
}

fn info(h: &Harness<App>) -> ScrollInfo {
    let node = h.layout().get(&area_id()).expect("vùng cuộn");
    node.scroll.expect("cuộn được")
}

fn at_end(h: &Harness<App>) -> bool {
    info(h).offset == info(h).max_offset
}

fn stats(h: &Harness<App>) -> UiFrameStats {
    h.ui_app().frame_stats()
}

/// Cuộn nội dung lên `dy` dp (âm: xem phần dưới).
fn wheel(h: &mut Harness<App>, dy: f32) {
    h.send(PlatformEvent::Scroll {
        delta: ScrollDelta::Points { x: 0.0, y: dy },
        position: INSIDE,
    });
    check(h);
}

fn post(h: &mut Harness<App>, msg: Msg) {
    h.post([msg]);
    check(h);
}

fn top(h: &Harness<App>, id: u32) -> f32 {
    rect(h, id).origin.y
}

fn rect(h: &Harness<App>, id: u32) -> Rect {
    h.rect_of(&row_id(id))
        .unwrap_or_else(|| panic!("hàng {id} không có node"))
}

/// Các hàng thấy được một phần: (khoá, đỉnh, đáy), từ trên xuống.
fn seen(h: &Harness<App>) -> Vec<(u32, f32, f32)> {
    h.app()
        .items
        .iter()
        .filter_map(|&(id, _)| {
            let r = h.rect_of(&row_id(id))?;
            let bottom = r.origin.y + r.size.height;
            (r.origin.y < VIEW && bottom > 0.0).then_some((id, r.origin.y, bottom))
        })
        .collect()
}

/// Mọi chỗ của vùng nhìn thuộc danh sách có hàng, các hàng liền nhau, đúng thứ tự và đúng chiều cao thật.
fn check(h: &Harness<App>) {
    assert_eq!(h.ui_app().last_error(), None);
    let items = &h.app().items;
    let seen = seen(h);
    let list = h.rect_of(&list_id()).expect("danh sách");
    let (from, to) = (
        list.origin.y.max(0.0),
        (list.origin.y + list.size.height).min(VIEW),
    );
    if from >= to {
        return;
    }
    let (first, last) = (seen.first(), seen.last());
    let (first, last) = (first.expect("có hàng"), last.expect("có hàng"));
    assert!(first.1 <= from, "hở phía trên: {from} {seen:?}");
    assert!(last.2 >= to, "hở phía dưới: {to} {seen:?}");
    let at = items.iter().position(|item| item.0 == first.0).unwrap();
    for (k, row) in seen.iter().enumerate() {
        assert_eq!(row.0, items[at + k].0, "sai thứ tự: {seen:?}");
        if k > 0 {
            assert_eq!(row.1, seen[k - 1].2, "không liền nhau: {seen:?}");
        }
        if let Body::Tall(want) = items[at + k].1 {
            assert_eq!(row.2 - row.1, want.max(1.0), "chiều cao hàng {}", row.0);
        }
    }
}

// ---- Chiều cao ----

#[test]
fn rows_take_the_height_of_their_content() {
    let h = start(app(tall(0..6)));
    let mut y = 0.0;
    for id in 0..4 {
        assert_eq!((top(&h, id), rect(&h, id).size.height), (y, height_of(id)));
        y += height_of(id);
    }
}

#[test]
fn a_wrapping_label_gives_its_row_the_height_of_its_lines() {
    let word = |n: usize| Body::Text(vec!["word"; n].join(" "));
    let mut h = start(app(vec![(0, word(1)), (1, word(60)), (2, word(1))]));
    let one = rect(&h, 0).size.height;
    let long = rect(&h, 1).size.height;
    assert!(long > 3.0 * one, "{long} {one}");
    assert_eq!(top(&h, 1), one);
    post(&mut h, Msg::Width(100.0));
    assert!(rect(&h, 1).size.height > long, "hẹp hơn thì cao hơn");
}

/// Câu trả lời dài ra trong khi người dùng đang đọc phía trên nó.
#[test]
fn rich_text_rows_take_the_height_of_their_lines_and_can_grow() {
    let text = |words: u32| Body::Rich(vec!["word"; words as usize].join(" "));
    let mut items: Vec<Item> = (0..100).map(|id| (id, text(1 + id * 7 % 60))).collect();
    let mut h = start(app(items.clone()));
    let one = rect(&h, 0).size.height;
    assert!(rect(&h, 1).size.height > one);
    wheel(&mut h, -1_000.0);
    let before = seen(&h);
    items[before[0].0 as usize - 1].1 = text(90);
    items[99].1 = text(200);
    items.splice(0..0, (200..230).map(|id| (id, text(id % 50))));
    post(&mut h, Msg::Set(items));
    assert_eq!(seen(&h), before);
}

#[test]
fn a_list_that_fits_is_exactly_as_tall_as_its_rows() {
    let h = start(app(tall(0..3)));
    let sum: f32 = (0..3).map(height_of).sum();
    assert_eq!(h.rect_of(&list_id()).unwrap().size.height, sum);
    assert_eq!(info(&h).max_offset, 0.0);
}

#[test]
fn an_empty_list_and_invalid_estimates_work() {
    let empty = start(app(vec![]));
    assert_eq!(empty.rect_of(&list_id()).unwrap().size.height, 0.0);
    for guess in [f32::NAN, f32::INFINITY, -5.0, 0.0, 1.0e9] {
        let mut h = start(App {
            height: RowHeight::Estimated(guess),
            ..app(tall(0..200))
        });
        wheel(&mut h, -500.0);
        assert_eq!(info(&h).offset, 500.0, "{guess}");
    }
}

/// Ước lượng cao gấp trăm lần hàng thật: khung đầu vẫn phủ kín vùng nhìn.
#[test]
fn rows_much_shorter_than_the_estimate_still_fill_the_first_frame() {
    let items = (0..5_000).map(|id| (id, Body::Tall(2.0))).collect();
    let h = start(App {
        height: RowHeight::Estimated(200.0),
        ..app(items)
    });
    assert_eq!(seen(&h).len(), 100);
}

/// Với `Fixed`, hàng nội dung cao đúng chừng đó và phần thừa bị cắt.
#[test]
fn content_rows_of_a_fixed_height_list_are_cut_to_that_height() {
    let h = Harness::new(
        App {
            height: RowHeight::Fixed(30.0),
            ..app(vec![(0, Body::Button), (1, Body::Button)])
        },
        VIEWPORT,
    );
    assert_eq!(rect(&h, 0).size.height, 30.0);
    assert_eq!(top(&h, 1), 30.0);
    let button = h.layout().get(&row_id(0).keyed_child("copy".into()));
    let clip = button.unwrap().clip.expect("bị cắt");
    assert_eq!(clip.size.height, 30.0);
}

// ---- Chi phí ----

#[test]
fn ten_thousand_rows_cost_only_the_visible_ones() {
    let mut h = start(app(tall(0..10_000)));
    let entries = |h: &Harness<App>| {
        let nodes = h.layout().nodes().iter();
        nodes.filter(|node| node.tag == "list_entry").count()
    };
    let budget = |h: &Harness<App>, what: &str| {
        let s = stats(h);
        assert!(entries(h) < 40, "{what}: {} hàng", entries(h));
        assert!(s.row_calls < 80, "{what}: {} row", s.row_calls);
        assert!(s.key_of_calls < 100, "{what}: {} key_of", s.key_of_calls);
        assert_eq!(s.virtual_key_scans, 0, "{what}");
        assert!(s.layout_passes <= 2, "{what}: {} lượt", s.layout_passes);
    };
    budget(&h, "khung đầu");
    for _ in 0..30 {
        wheel(&mut h, -120.0);
        budget(&h, "cuộn");
    }
    let mut items = tall(0..10_001);
    post(&mut h, Msg::Set(items.clone()));
    budget(&h, "thêm ở cuối");
    items.splice(0..0, tall(20_000..20_050));
    post(&mut h, Msg::Set(items));
    budget(&h, "nạp mục cũ");
}

#[test]
fn a_reply_that_grows_at_the_end_costs_one_layout_pass() {
    let mut items = tall(0..10_000);
    let mut h = start(App {
        follow: true,
        ..app(items.clone())
    });
    for step in 1..5 {
        items[9_999].1 = Body::Tall(100.0 + 20.0 * step as f32);
        post(&mut h, Msg::Set(items.clone()));
        assert!(at_end(&h));
        assert_eq!(stats(&h).layout_passes, 1);
    }
}

// ---- Chỗ đang đọc đứng yên ----

/// Danh sách đã cuộn vào giữa, đọc từ hàng 500 tới 599.
fn reading() -> Harness<App> {
    let mut h = start(app(tall(500..600)));
    wheel(&mut h, -1_005.0);
    h
}

#[test]
fn older_rows_added_above_do_not_move_the_reader() {
    let mut h = reading();
    let before = seen(&h);
    for from in [450, 449, 300] {
        post(&mut h, Msg::Set(tall(from..600)));
        assert_eq!(seen(&h), before);
    }
}

/// Đứng ở đầu danh sách: đó là lúc ứng dụng thường nạp tin cũ.
#[test]
fn older_rows_added_while_at_the_top_do_not_move_the_reader() {
    let mut h = start(app(tall(500..600)));
    let before = seen(&h);
    post(&mut h, Msg::Set(tall(450..600)));
    assert_eq!(seen(&h), before);
    // Hàng cũ ở ngay phía trên.
    wheel(&mut h, 30.0);
    assert_eq!(top(&h, 500), 30.0);
}

/// Cuộn lên và nạp tin cũ trong cùng một khung.
#[test]
fn older_rows_that_arrive_with_a_scroll_do_not_move_the_reader() {
    let mut h = reading();
    let (id, y, _) = seen(&h)[1];
    h.send_before_redraw(PlatformEvent::Scroll {
        delta: ScrollDelta::Points { x: 0.0, y: 15.0 },
        position: INSIDE,
    });
    post(&mut h, Msg::Set(tall(400..600)));
    assert_eq!(top(&h, id), y + 15.0);
}

#[test]
fn a_change_of_the_content_above_the_list_does_not_move_the_reader() {
    let mut h = start(App {
        lead: 50.0,
        ..app(tall(500..600))
    });
    wheel(&mut h, -1_005.0);
    let before = seen(&h);
    for lead in [90.0, 0.0] {
        post(&mut h, Msg::Lead(lead));
        assert_eq!(seen(&h), before);
    }
    // Dòng "đang nạp" biến mất cùng lúc tin cũ tới.
    h.post([Msg::Lead(33.0), Msg::Set(tall(470..600))]);
    check(&h);
    assert_eq!(seen(&h), before);
}

#[test]
fn at_the_top_the_content_above_the_list_stays_in_view() {
    let mut h = start(App {
        lead: 50.0,
        ..app(tall(500..600))
    });
    post(&mut h, Msg::Lead(90.0));
    assert_eq!(info(&h).offset, 0.0);
}

#[test]
fn rows_above_that_change_height_or_go_away_do_not_move_the_reader() {
    let mut h = reading();
    let before = seen(&h);
    let first = before[0].0;
    let mut items = tall(500..600);
    // Hàng ngay trên vùng nhìn (có node), rồi một hàng ở xa.
    for id in [first - 1, 501] {
        items[(id - 500) as usize].1 = Body::Tall(333.0);
        post(&mut h, Msg::Set(items.clone()));
        assert_eq!(seen(&h), before, "đổi hàng {id}");
    }
    items.drain(3..10);
    post(&mut h, Msg::Set(items));
    assert_eq!(seen(&h), before, "xoá");
}

#[test]
fn when_the_first_visible_row_goes_away_the_next_one_stays() {
    let mut h = reading();
    let before = seen(&h);
    let gone = [before[0].0, before[1].0];
    let mut items = tall(500..600);
    items.retain(|item| !gone.contains(&item.0));
    post(&mut h, Msg::Set(items));
    assert_eq!(top(&h, before[2].0), before[2].1);
}

#[test]
fn rows_added_below_do_not_move_the_reader() {
    let mut h = reading();
    let before = seen(&h);
    post(&mut h, Msg::Set(tall(500..900)));
    assert_eq!(seen(&h), before);
}

#[test]
fn a_new_width_keeps_the_first_visible_row_in_place() {
    let text = |id: u32| Body::Text(vec!["word"; 5 + (id * 7 % 40) as usize].join(" "));
    let mut h = start(app((0..300).map(|id| (id, text(id))).collect()));
    wheel(&mut h, -3_000.0);
    let (id, y, _) = seen(&h)[0];
    for width in [120.0, 280.0] {
        post(&mut h, Msg::Width(width));
        assert_eq!(top(&h, id), y, "rộng {width}");
    }
}

/// Cuộn lên qua các hàng chưa đo: mỗi nấc dời nội dung đúng chừng con lăn, dù ước lượng sai.
#[test]
fn scrolling_through_unmeasured_rows_moves_by_exactly_the_wheel_step() {
    let mut h = start(App {
        follow: true,
        ..app(tall(0..1_000))
    });
    for _ in 0..200 {
        let before = seen(&h);
        wheel(&mut h, 35.0);
        let after = seen(&h);
        let both = before
            .iter()
            .find_map(|old| Some((old, after.iter().find(|new| new.0 == old.0)?)));
        let (old, new) = both.expect("còn hàng chung");
        assert_eq!(new.1, old.1 + 35.0);
    }
}

/// Nhiều thay đổi trong một khung: hàng còn node khác tình cờ đứng yên chỉ số thì không được thay hàng đang đọc.
#[test]
fn changes_on_both_sides_in_one_frame_do_not_move_the_reader() {
    for index_of in [false, true] {
        for case in 0..4 {
            let mut h = start(App {
                index_of,
                ..app(tall(500..600))
            });
            wheel(&mut h, -1_005.0);
            let before = seen(&h);
            let mut items = tall(500..600);
            let first = (before[0].0 - 500) as usize;
            let below = first + before.len();
            match case {
                // Số hàng không đổi: chèn ngay trên, xoá ngay dưới.
                0 => drop(items.drain(below..below + 1)),
                1 => items.push((900, Body::Tall(70.0))),
                2 => drop(items.pop()),
                _ => items.truncate(below + 1),
            }
            items.splice(first..first, tall(700..703));
            post(&mut h, Msg::Set(items));
            assert_eq!(seen(&h), before, "ca {case}, index_of {index_of}");
        }
    }
}

/// Lịch sử có giới hạn: mỗi tin mới đẩy tin cũ nhất ra, và chỉ tìm quanh chỗ cũ.
#[test]
fn a_history_with_a_limit_does_not_move_the_reader() {
    let mut h = start(app(tall(0..10_000)));
    wheel(&mut h, -3_005.0);
    // Hàng hoạt động ban đầu là hàng đầu, sắp bị xoá: danh sách sẽ quét để tìm nó.
    h.click_at(INSIDE);
    let before = seen(&h);
    for from in 1..20 {
        post(&mut h, Msg::Set(tall(from..10_000 + from)));
        assert_eq!(seen(&h), before);
        assert!(stats(&h).key_of_calls < 200, "{}", stats(&h).key_of_calls);
    }
}

/// Đổi cỡ cửa sổ thật (không qua thông điệp của app).
#[test]
fn resizing_the_window_keeps_the_first_visible_row_in_place() {
    let text = |id: u32| Body::Text(vec!["word"; 5 + (id * 7 % 40) as usize].join(" "));
    let mut h = start(App {
        width: f32::INFINITY,
        ..app((0..300).map(|id| (id, text(id))).collect())
    });
    wheel(&mut h, -3_000.0);
    let (id, y, _) = seen(&h)[0];
    let tall = rect(&h, id).size.height;
    for width in [700.0, 160.0, 450.0, 300.0] {
        h.send(PlatformEvent::Resized {
            size: Size::new(width, 300.0),
            scale_factor: 1.0,
        });
        check(&h);
        let row = rect(&h, id);
        let bottom = row.origin.y + row.size.height;
        assert!(row.origin.y == y || bottom == 0.0, "rộng {width}: {row:?}");
    }
    assert_eq!(rect(&h, id).size.height, tall);
}

/// Tỉ lệ lẻ: hàng nằm trên lưới pixel nên chỗ đọc không trôi sau nhiều lần nạp thêm.
#[test]
fn the_reader_does_not_drift_at_fractional_scales() {
    for scale in [1.25, 1.5, 1.75] {
        let odd = |ids: std::ops::Range<u32>| -> Vec<Item> {
            let height = |id: u32| 20.3 + (id * 37 % 101) as f32 * 0.77;
            ids.map(|id| (id, Body::Tall(height(id)))).collect()
        };
        let mut h = Harness::builder(app(odd(5_000..5_200)), VIEWPORT)
            .scale(scale)
            .start();
        for _ in 0..20 {
            h.send(PlatformEvent::Scroll {
                delta: ScrollDelta::Points { x: 0.0, y: -33.3 },
                position: INSIDE,
            });
        }
        let before = seen(&h);
        for k in 1..=100 {
            h.post([Msg::Set(odd(5_000 - 40 * k..5_200))]);
        }
        let after = seen(&h);
        assert_eq!(after.len(), before.len());
        for (old, new) in before.iter().zip(&after) {
            assert_eq!(old.0, new.0);
            assert!((old.1 - new.1).abs() < 0.02, "{scale}: {old:?} {new:?}");
        }
    }
}

/// Khoá trùng là lỗi của app: khung đó bị bỏ và lỗi được báo; dữ liệu đúng trở lại thì chạy tiếp.
#[test]
fn duplicate_keys_are_reported_and_the_list_recovers() {
    let mut h = reading();
    let before = seen(&h);
    let good = tall(500..600);
    let mut bad = good.clone();
    let at = (before[0].0 - 500) as usize;
    bad[at + 1].0 = bad[at].0;
    h.post([Msg::Set(bad)]);
    assert!(h.ui_app().last_error().is_some());
    post(&mut h, Msg::Set(good.clone()));
    assert_eq!(seen(&h), before);
    // Hai hàng trùng khoá ở xa nhau: hàng gần chỗ cũ được giữ.
    let mut far = good;
    far[95].0 = far[at].0;
    far.splice(0..0, tall(700..720));
    h.post([Msg::Set(far)]);
    assert_eq!(h.ui_app().last_error(), None);
    assert_eq!(top(&h, before[0].0), before[0].1);
}

struct TwoLists {
    lists: [(u32, u32); 2],
}

impl Ui for TwoLists {
    type Msg = [(u32, u32); 2];

    fn update(&mut self, lists: Self::Msg) {
        self.lists = lists;
    }

    fn view(&self) -> Element<Self::Msg> {
        let list = |k: usize| {
            let (from, to) = self.lists[k];
            let list = VirtualList::new(
                (to - from) as usize,
                RowHeight::Estimated(ESTIMATE),
                move |i| format!("m{}", from + i as u32).into(),
                move |i| {
                    let id = from + i as u32;
                    let content = Element::column(vec![]).height(Length::Fixed(height_of(id)));
                    VirtualRow::content(format!("m{id}"), content)
                },
            );
            Element::virtual_list(list).with_key(["one", "two"][k])
        };
        let area = Element::scroll_view(vec![list(0), list(1)])
            .with_key("area")
            .width(Length::Fixed(200.0))
            .height(Length::Fixed(VIEW));
        Element::column(vec![area])
    }
}

/// Hai danh sách trong một vùng cuộn: danh sách đã khuất phía trên không giành chỗ của danh sách đang đọc.
#[test]
fn the_list_that_is_visible_keeps_its_place_when_another_one_is_above_it() {
    let lists = [(100, 110), (500, 600)];
    let mut h = Harness::new(TwoLists { lists }, VIEWPORT);
    h.send(PlatformEvent::Scroll {
        delta: ScrollDelta::Points {
            x: 0.0,
            y: -2_005.0,
        },
        position: INSIDE,
    });
    let tops = |h: &Harness<TwoLists>| -> Vec<(u32, f32)> {
        let list = WidgetId::from_keys(["area", "two"]);
        let row = |id: u32| h.rect_of(&list.keyed_child(format!("m{id}").into()));
        let rows = (300..700).filter_map(|id| Some((id, row(id)?)));
        rows.filter(|(_, r)| r.origin.y < VIEW && r.origin.y + r.size.height > 0.0)
            .map(|(id, r)| (id, r.origin.y))
            .collect()
    };
    let before = tops(&h);
    assert!(before.len() > 1 && before[0].0 > 500, "{before:?}");
    for lists in [
        [(100, 110), (450, 600)],
        [(80, 110), (450, 600)],
        [(80, 115), (400, 600)],
    ] {
        h.post([lists]);
        assert_eq!(tops(&h), before, "{lists:?}");
    }
}

// ---- Bám cuối, nhảy, bàn phím ----

#[test]
fn it_follows_the_end_of_a_list_with_different_heights() {
    let mut h = start(App {
        follow: true,
        ..app(tall(500..1_000))
    });
    let last_bottom = |h: &Harness<App>| seen(h).last().map(|row| (row.0, row.2));
    assert_eq!(last_bottom(&h), Some((999, VIEW)));
    for to in [1_001, 1_002, 1_400] {
        post(&mut h, Msg::Set(tall(500..to)));
        assert_eq!(last_bottom(&h), Some((to - 1, VIEW)));
    }
    // Tin cũ tới khi đang ở cuối: vẫn ở cuối.
    post(&mut h, Msg::Set(tall(0..1_400)));
    assert_eq!(last_bottom(&h), Some((1_399, VIEW)));
    // Đã cuộn lên: tin mới lẫn tin cũ không dời chỗ đọc.
    let mut h = start(App {
        follow: true,
        ..app(tall(500..1_000))
    });
    wheel(&mut h, 60.0);
    let before = seen(&h);
    post(&mut h, Msg::Set(tall(400..1_100)));
    assert_eq!(seen(&h), before);
    wheel(&mut h, -100_000.0);
    assert_eq!(last_bottom(&h), Some((1_099, VIEW)));
}

#[test]
fn scroll_to_end_shows_the_last_row_without_follow_end() {
    let mut h = start(app(tall(0..1_000)));
    post(&mut h, Msg::Jump);
    assert_eq!(seen(&h).last().map(|row| (row.0, row.2)), Some((999, VIEW)));
}

#[test]
fn wheeling_past_the_end_shows_the_last_row() {
    let mut h = start(app(tall(0..1_000)));
    wheel(&mut h, -1.0e6);
    assert_eq!(seen(&h).last().map(|row| (row.0, row.2)), Some((999, VIEW)));
}

#[test]
fn keys_bring_the_whole_active_row_into_view() {
    let shown = |h: &Harness<App>, id: u32| {
        let r = rect(h, id);
        assert!(
            r.origin.y >= 0.0 && r.origin.y + r.size.height <= VIEW,
            "hàng {id}: {r:?}"
        );
        assert_eq!(r.size.height, height_of(id));
    };
    let mut h = start(app(tall(0..1_000)));
    h.press("Tab");
    for id in 1..40 {
        h.press("Down");
        check(&h);
        shown(&h, id);
    }
    h.press("End");
    check(&h);
    shown(&h, 999);
    for id in (900..999).rev() {
        h.press("Up");
        check(&h);
        shown(&h, id);
    }
    h.press("Home");
    check(&h);
    shown(&h, 0);
    assert_eq!(info(&h).offset, 0.0);
}

/// Vùng bám cuối: phím đưa hàng hoạt động ra khỏi cuối thì chỗ đó thắng, kể cả khi các hàng vừa hiện ra còn phải đo.
#[test]
fn keys_leave_the_end_of_an_area_that_follows_it() {
    let mut h = start(App {
        follow: true,
        ..app(tall(0..1_000))
    });
    h.press("Tab").press("End");
    check(&h);
    assert!(at_end(&h));
    for id in (960..999).rev() {
        h.press("Up");
        check(&h);
        let r = rect(&h, id);
        let bottom = r.origin.y + r.size.height;
        assert!(r.origin.y >= 0.0 && bottom <= VIEW, "hàng {id}: {r:?}");
    }
    let before = seen(&h);
    post(&mut h, Msg::Set(tall(0..1_100)));
    assert_eq!(seen(&h), before, "đã rời cuối");
    h.press("Home");
    check(&h);
    assert_eq!((top(&h, 0), info(&h).offset), (0.0, 0.0));
}

#[test]
fn the_active_row_is_kept_by_key_when_older_rows_arrive() {
    let mut h = start(app(tall(500..600)));
    h.press("Tab").press("Down").press("Down");
    post(&mut h, Msg::Set(tall(400..600)));
    assert_eq!(stats(&h).virtual_key_scans, 0, "không phải quét");
    h.press("Down");
    check(&h);
    let state = h.ui_app().runtime().state(&list_id()).expect("danh sách");
    assert_eq!(state.active_item, Some("m503".into()));
}

#[test]
fn a_row_whose_visible_end_is_cut_off_moves_the_rows_below_no_further_than_that() {
    let mut items: Vec<Item> = (0..50).map(|id| (id, Body::Tall(100.0))).collect();
    let mut h = start(app(items.clone()));
    wheel(&mut h, -1_090.0);
    assert_eq!((top(&h, 10), top(&h, 11)), (-90.0, 10.0));
    items[10].1 = Body::Tall(20.0);
    post(&mut h, Msg::Set(items));
    assert_eq!((top(&h, 10), top(&h, 11)), (-20.0, 0.0));
}

/// Hàng vừa khuất hẳn ở mép trên không phải hàng đang đọc.
#[test]
fn rows_inserted_right_at_the_top_edge_do_not_push_the_first_visible_row() {
    let mut items = tall(0..100);
    let mut h = start(app(items.clone()));
    while h.rect_of(&row_id(25)).is_none() {
        wheel(&mut h, -100.0);
    }
    let below = top(&h, 25);
    wheel(&mut h, -below);
    assert_eq!(top(&h, 25), 0.0);
    items.splice(25..25, tall(200..203));
    post(&mut h, Msg::Set(items));
    assert_eq!(top(&h, 25), 0.0);
}

// ---- Widget trong hàng ----

#[test]
fn widgets_in_a_row_work() {
    let items = (0..50).map(|id| (id, Body::Button)).collect();
    let mut h = start(app(items));
    h.click(&row_id(2).keyed_child("copy".into()));
    assert_eq!(h.app().log, [Msg::Pressed(2)]);
}

// ---- Mô hình ngẫu nhiên ----

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

/// Thêm ở đầu, chèn, xoá hay đổi chiều cao; không bao giờ xoá hết.
fn edit(items: &mut Vec<Item>, rng: &mut Rng, fresh: &mut impl FnMut(&mut Rng) -> Item) {
    let at = rng.below(items.len());
    match rng.below(4) {
        0 => {
            let more: Vec<Item> = (0..1 + rng.below(60)).map(|_| fresh(rng)).collect();
            items.splice(0..0, more);
        }
        1 => {
            let more: Vec<Item> = (0..1 + rng.below(5)).map(|_| fresh(rng)).collect();
            items.splice(at..at, more);
        }
        2 => {
            let to = (at + 1 + rng.below(6)).min(items.len());
            if to - at < items.len() {
                items.drain(at..to);
            }
        }
        _ => items[at].1 = Body::Tall(1.0 + rng.below(160) as f32),
    }
}

/// Sau mỗi thao tác: vùng nhìn phủ kín bằng hàng cao đúng (`check`); thao tác dữ liệu không dời hàng đầu tiên còn lại, con
/// lăn dời đúng quãng của nó. Chỉ khi vùng cuộn chạm đầu hay cuối thì chỗ đọc mới được phép dời.
#[test]
fn random_edits_and_scrolls_never_move_the_reader() {
    let mut held = 0;
    for seed in 1..=60u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut next = 1_000;
        let mut items: Vec<Item> = tall(0..(20 + 50 * seed as u32 % 700));
        let mut h = start(App {
            index_of: seed % 2 == 0,
            ..app(items.clone())
        });
        for step in 0..60 {
            let before = seen(&h);
            let mut by = 0.0;
            let mut fresh = |rng: &mut Rng| {
                next += 1;
                (next, Body::Tall(1.0 + rng.below(160) as f32))
            };
            // Một lần cuộn, hay một tới ba thay đổi dữ liệu trong cùng một khung.
            let edits = 1 + rng.below(3);
            match rng.below(7) {
                0..=2 => {
                    by = rng.below(400) as f32 - 200.0;
                    wheel(&mut h, by);
                }
                _ => {
                    for _ in 0..edits {
                        edit(&mut items, &mut rng, &mut fresh);
                    }
                    post(&mut h, Msg::Set(items.clone()));
                }
            }
            let info = info(&h);
            if info.offset <= 0.0 || info.offset >= info.max_offset {
                continue;
            }
            let after = seen(&h);
            let kept = |old: &&(u32, f32, f32)| items.iter().any(|item| item.0 == old.0);
            if let Some(old) = before.iter().find(kept)
                && let Some(new) = after.iter().find(|new| new.0 == old.0)
            {
                assert_eq!(new.1, old.1 + by, "hạt {seed} bước {step}");
                held += 1;
            } else {
                // Hàng chỉ còn thấy phần cuối mà co lại thì vừa khuất hẳn, không đi xa hơn.
                let shrunk = |old: &(u32, f32, f32)| {
                    let row = h.rect_of(&row_id(old.0));
                    old.1 < 0.0 && row.is_some_and(|row| row.origin.y + row.size.height == 0.0)
                };
                let lost = before.iter().find(kept).is_some_and(|old| !shrunk(old));
                assert!(
                    by != 0.0 || !lost,
                    "hạt {seed} bước {step}: mất hàng đang đọc {before:?} {after:?} {info:?}"
                );
            }
        }
    }
    assert!(held > 1_000, "chỉ {held} bước có neo");
}

// ---- Vùng cuộn thường có `follow_end` (giới hạn còn lại của #157) ----

#[derive(Clone, Copy, Debug)]
enum Rows {
    Plain,
    InColumn,
    List,
    Virtual,
}

struct Chat {
    rows: Rows,
    first: u32,
    follow: bool,
}

impl Ui for Chat {
    type Msg = u32;

    fn update(&mut self, first: u32) {
        self.first = first;
    }

    fn view(&self) -> Element<u32> {
        let first = self.first;
        let item = |id: u32| ListItem::new(format!("m{id}"), "x", 0);
        let boxes = || -> Vec<Element<u32>> {
            (first..600)
                .map(|id| {
                    Element::column(vec![])
                        .height(Length::Fixed(height_of(id)))
                        .with_key(format!("m{id}"))
                })
                .collect()
        };
        let content = match self.rows {
            Rows::Plain => boxes(),
            Rows::InColumn => vec![Element::column(boxes())],
            Rows::List => vec![Element::list(ListView::flat(
                (first..600).map(item).collect(),
            ))],
            Rows::Virtual => vec![Element::virtual_list(VirtualList::new(
                (600 - first) as usize,
                RowHeight::Fixed(30.0),
                move |i| format!("m{}", first + i as u32).into(),
                move |i| VirtualRow::Item {
                    item: item(first + i as u32),
                    header: None,
                },
            ))],
        };
        let area = Element::scroll_view(content)
            .with_key("area")
            .follow_end(self.follow)
            .width(Length::Fixed(200.0))
            .height(Length::Fixed(VIEW));
        Element::column(vec![area])
    }
}

/// Đỉnh của các hàng thấy được, theo khoá.
fn tops(h: &Harness<Chat>) -> Vec<(String, f32)> {
    let mut out = Vec::new();
    for node in h.layout().nodes() {
        let name = node.id.to_string();
        let visible = node.rect.origin.y < VIEW && node.rect.origin.y + node.rect.size.height > 0.0;
        if visible && let Some(at) = name.rfind('m').filter(|_| node.id.depth() >= 2) {
            out.push((name[at..].to_owned(), node.rect.origin.y));
        }
    }
    out
}

#[test]
fn an_area_that_follows_its_end_keeps_the_reader_in_place_when_older_content_arrives() {
    for rows in [Rows::Plain, Rows::InColumn, Rows::List, Rows::Virtual] {
        let mut h = Harness::new(
            Chat {
                rows,
                first: 500,
                follow: true,
            },
            VIEWPORT,
        );
        h.send(PlatformEvent::Scroll {
            delta: ScrollDelta::Points { x: 0.0, y: 700.0 },
            position: INSIDE,
        });
        let before = tops(&h);
        assert!(before.len() > 1, "{rows:?}: {before:?}");
        let scroll = h.layout().get(&area_id()).and_then(|node| node.scroll);
        assert!(scroll.is_some_and(|s| s.offset + 700.0 == s.max_offset));
        for first in [450, 449, 520] {
            h.post([first]);
            assert_eq!(tops(&h), before, "{rows:?} từ {first}");
        }
        // Ở đầu vùng cuộn.
        h.send(PlatformEvent::Scroll {
            delta: ScrollDelta::Points { x: 0.0, y: 1.0e6 },
            position: INSIDE,
        });
        let before = tops(&h);
        h.post([300]);
        assert_eq!(tops(&h), before, "{rows:?} ở đầu");
    }
}

/// Không bật `follow_end` thì vùng cuộn thường chạy như trước: giữ độ lệch, không giữ chỗ đọc.
#[test]
fn a_plain_area_keeps_its_offset() {
    let mut h = Harness::new(
        Chat {
            rows: Rows::Plain,
            first: 500,
            follow: false,
        },
        VIEWPORT,
    );
    h.send(PlatformEvent::Scroll {
        delta: ScrollDelta::Points { x: 0.0, y: -700.0 },
        position: INSIDE,
    });
    h.post([450]);
    let node = h.layout().get(&area_id()).unwrap();
    assert_eq!(node.scroll.unwrap().offset, 700.0);
}

#[test]
#[ignore = "bench: chạy với --release --ignored --nocapture"]
fn bench_frames_of_a_long_list() {
    for total in [1_000, 10_000, 100_000, 1_000_000] {
        for height in [RowHeight::Fixed(65.0), RowHeight::Estimated(65.0)] {
            // Không dùng `check`: nó duyệt mọi mục.
            let mut h = Harness::new(
                App {
                    height,
                    ..app(tall(0..total))
                },
                VIEWPORT,
            );
            let scroll = |h: &mut Harness<App>, dy: f32| {
                h.send(PlatformEvent::Scroll {
                    delta: ScrollDelta::Points { x: 0.0, y: dy },
                    position: INSIDE,
                });
            };
            scroll(&mut h, -15_000.0);
            let median = |mut times: Vec<f64>| {
                times.sort_by(f64::total_cmp);
                let mean = times.iter().sum::<f64>() / times.len() as f64;
                format!("{:.0} (trung bình {mean:.0})", times[times.len() / 2])
            };
            let timed = |h: &mut Harness<App>, f: &mut dyn FnMut(&mut Harness<App>)| {
                let start = std::time::Instant::now();
                f(h);
                start.elapsed().as_secs_f64() * 1e6
            };
            let scrolls = (0..200).map(|_| timed(&mut h, &mut |h| scroll(h, -90.0)));
            let scrolls = median(scrolls.collect());
            let older = (0..20u32).map(|k| {
                let first = 2_000_000 - (k + 1) * 50;
                let items = tall(first..2_000_000).into_iter().chain(tall(0..total));
                let mut msg = Some(Msg::Set(items.collect()));
                timed(&mut h, &mut |h| {
                    h.post(msg.take());
                })
            });
            let older = median(older.collect());
            println!("{total:>9} {height:?}: cuộn {scrolls} µs, nạp thêm ở đầu {older} µs");
        }
    }
}
