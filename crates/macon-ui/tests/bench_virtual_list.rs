//! Bench của U-VIRTUAL-LIST (thiết kế §5.5): thời gian khung của một danh sách ảo 300, 10.000 và 100.000 hàng, trên `UiApp`
//! thật (`Harness`), chỉ API công khai. Cây như `bench_list_rows` (`tests/list.rs`): cột gồm một `ScrollView` chứa danh sách
//! và một nút, đo chữ giả của `FakeHost`, nên so được với số của `ListView` ở đó.
//!
//! **Một mẫu đo đúng khung nó nói**: sự kiện được đưa vào bằng `send_before_redraw` rồi đúng một `render`; quanh mỗi mẫu kiểm
//! `redraw_count`, `view_count`, độ lệch cuộn trước và sau. Đặt lại trạng thái (Home, kéo về đỉnh...) nằm ngoài phần đo giờ. Mẫu
//! không thoả điều kiện thì bench hỏng, không bị bỏ qua. Test thường `samples_time_exactly_the_frames_they_claim` chạy cùng
//! cách lấy mẫu trên ít mẫu.
//!
//! **"Một lần nhấn ↓"** = nhấn và nhả của **cùng** lần lặp, cộng lại thành một mẫu; phân vị tính trên dãy tổng đó.
//!
//! Thời gian CHỈ được in, không assert. Chạy:
//! `cargo test --release -p macon-ui --test bench_virtual_list -- --ignored --nocapture`.

use std::sync::Arc;
use std::time::{Duration, Instant};

use macon_ui::app::UiFrameStats;
use macon_ui::components::Element;
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::input::{
    ButtonState, Key as InputKey, Modifiers, NamedKey, PointerButton, ScrollDelta,
};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::{Key, WidgetId};
use macon_ui::layouts::{Length, ScrollInfo};
use macon_ui::runtime::Ui;
use macon_ui::testing::Harness;
use macon_ui::widgets::list::{ListItem, ListView};
use macon_ui::widgets::virtual_list::{RowHeight, VirtualList, VirtualRow};

const ROW: f32 = 28.0;
const OVERSCAN: usize = 4;
/// Số mẫu khởi động (không tính) và số mẫu đo của mỗi tình huống.
const WARMUP: usize = 30;
const SAMPLES: usize = 400;

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Select(u32),
    Activate(u32),
    After,
}

struct App {
    /// `true`: `VirtualList`; `false`: `ListView` (mốc).
    lazy: bool,
    /// Số của mỗi hàng: khoá là `r<số>`.
    rows: Arc<Vec<u32>>,
    /// Chỉ số của hàng chọn.
    first: Option<usize>,
    view_h: f32,
}

impl App {
    fn new(lazy: bool, n: usize, view_h: f32) -> Self {
        Self {
            lazy,
            rows: Arc::new((0..n as u32).collect()),
            first: None,
            view_h,
        }
    }
}

fn item(id: u32, selected: bool) -> ListItem<Msg> {
    ListItem::new(format!("r{id}"), format!("Mục {id}"), Msg::Select(id))
        .selected(selected)
        .on_activate(Msg::Activate(id))
}

impl Ui for App {
    type Msg = Msg;

    fn update(&mut self, _: Msg) {}

    fn view(&self) -> Element<Msg> {
        let first = self.first;
        let list = if self.lazy {
            let (keys, rows) = (Arc::clone(&self.rows), Arc::clone(&self.rows));
            let list = VirtualList::new(
                self.rows.len(),
                RowHeight::Fixed(ROW),
                move |i| Key::new(format!("r{}", keys[i])),
                move |i| VirtualRow::Item {
                    item: item(rows[i], first == Some(i)),
                    header: None,
                },
            )
            .overscan(OVERSCAN)
            .first_selected(first);
            Element::virtual_list(list)
        } else {
            let items = self.rows.iter().enumerate();
            Element::list(ListView::flat(
                items.map(|(i, id)| item(*id, first == Some(i))).collect(),
            ))
        };
        Element::column(vec![
            Element::scroll_view(vec![list.with_key("list")])
                .with_key("sv")
                .width(Length::Fixed(240.0))
                .height(Length::Fixed(self.view_h)),
            Element::button("Sau", Msg::After).with_key("after"),
        ])
        .with_key("main")
    }
}

fn start(app: App) -> Harness<App> {
    let window = Size::new(400.0, app.view_h + 120.0);
    Harness::new(app, window)
}

fn view_id() -> WidgetId {
    WidgetId::from_keys(["sv"])
}

fn list_id() -> WidgetId {
    WidgetId::from_keys(["sv", "list"])
}

fn scroll(h: &Harness<App>) -> ScrollInfo {
    h.layout()
        .get(&view_id())
        .and_then(|node| node.scroll)
        .expect("sv cuộn được")
}

fn offset(h: &Harness<App>) -> f32 {
    scroll(h).offset
}

/// Khoá của hàng hoạt động (`r<số>`).
fn active(h: &Harness<App>) -> String {
    let state = h
        .ui_app()
        .runtime()
        .state(&list_id())
        .expect("có danh sách");
    let key = state.active_item.as_ref().expect("có hàng hoạt động");
    key.as_str().to_owned()
}

/// Số hàng có node.
fn live_rows(h: &Harness<App>) -> usize {
    let nodes = h.layout().nodes().iter();
    nodes.filter(|node| node.tag == "list_entry").count()
}

fn key_event(key: NamedKey, state: ButtonState) -> PlatformEvent {
    PlatformEvent::key(InputKey::Named(key), state, false, Modifiers::default())
}

fn button(state: ButtonState, position: Point) -> PlatformEvent {
    PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state,
        position,
    }
}

fn near(a: f32, b: f32, what: &str) {
    assert!((a - b).abs() <= 1.0, "{what}: {a} khác {b}");
}

/// Kết quả của một tình huống.
struct Out {
    times: Vec<Duration>,
    /// Bộ đếm của khung đo cuối cùng.
    stats: UiFrameStats,
    rows: usize,
}

/// Đúng một khung, do `event` xin: `view` chạy `views` lần. Đo cả lúc xử lý sự kiện.
fn frame(h: &mut Harness<App>, event: PlatformEvent, views: usize) -> Duration {
    let (redraws, view) = (h.redraw_count(), h.view_count());
    let t = Instant::now();
    h.send_before_redraw(event);
    h.render();
    let time = t.elapsed();
    assert_eq!(h.redraw_count() - redraws, 1, "một mẫu là một khung");
    assert_eq!(h.view_count() - view, views, "số lần gọi view");
    assert_eq!(h.ui_app().last_error(), None);
    time
}

/// Lặp `sample` (trả thời gian và bộ đếm của khung đo) `warmup + samples` lần, bỏ phần khởi động.
fn collect(
    h: &mut Harness<App>,
    (warmup, samples): (usize, usize),
    mut sample: impl FnMut(&mut Harness<App>) -> (Duration, UiFrameStats),
) -> Out {
    let mut times = Vec::with_capacity(samples);
    let mut stats = UiFrameStats::default();
    for i in 0..warmup + samples {
        let (time, seen) = sample(h);
        stats = seen;
        if i >= warmup {
            times.push(time);
        }
    }
    times.sort();
    Out {
        times,
        stats,
        rows: live_rows(h),
    }
}

fn focused(app: App) -> Harness<App> {
    let mut h = start(app);
    h.press("Tab");
    assert_eq!(h.focused(), Some(list_id()), "Tab vào danh sách");
    h
}

/// ↓ từ đầu danh sách tới khi hàng hoạt động nằm sát mép dưới và vùng nhìn đã cuộn: mỗi ↓ sau đó cuộn đúng một hàng.
fn to_the_bottom_edge(h: &mut Harness<App>) {
    h.key(NamedKey::Home);
    near(offset(h), 0.0, "Home");
    while offset(h) == 0.0 {
        h.key(NamedKey::ArrowDown);
    }
}

/// Một mẫu = nhấn ↓ (một khung) + nhả ↓ (sự kiện đó không xin khung nào).
fn down(app: App, counts: (usize, usize)) -> Out {
    let lazy = app.lazy;
    let last = format!("r{}", app.rows.last().expect("có hàng"));
    let mut h = focused(app);
    to_the_bottom_edge(&mut h);
    collect(&mut h, counts, |h| {
        if active(h) == last {
            to_the_bottom_edge(h);
        }
        let (from, was) = (offset(h), active(h));
        let press = frame(h, key_event(NamedKey::ArrowDown, ButtonState::Pressed), 1);
        let stats = h.ui_app().frame_stats();
        near(offset(h) - from, ROW, "↓ cuộn một hàng");
        assert_ne!(active(h), was, "↓ dời hàng hoạt động");
        // Không phải dựng thêm hàng: overscan đã chứa hàng kế. Layout hai lượt vì yêu cầu cuộn vào tầm nhìn.
        assert_eq!((stats.applies, stats.layout_passes), (1, 2), "{stats:?}");
        if lazy {
            assert_eq!(stats.virtual_key_scans, 0);
        }
        let redraws = h.redraw_count();
        let t = Instant::now();
        h.send(key_event(NamedKey::ArrowDown, ButtonState::Released));
        let release = t.elapsed();
        assert_eq!(h.redraw_count() - redraws, 0, "nhả phím không xin khung");
        (press + release, stats)
    })
}

/// Một mẫu = nhấn End từ đầu danh sách (một khung, có lần áp thứ hai).
fn end(app: App, counts: (usize, usize)) -> Out {
    let mut h = focused(app);
    collect(&mut h, counts, |h| {
        h.key(NamedKey::Home);
        assert_eq!(offset(h), 0.0);
        let time = frame(h, key_event(NamedKey::End, ButtonState::Pressed), 1);
        let stats = h.ui_app().frame_stats();
        let info = scroll(h);
        assert!(info.max_offset > 0.0);
        assert_eq!(info.offset, info.max_offset);
        assert_eq!((stats.applies, stats.layout_passes), (2, 2), "{stats:?}");
        h.send(key_event(NamedKey::End, ButtonState::Released));
        (time, stats)
    })
}

/// Một mẫu = con lăn một nấc (một khung, không gọi `view`).
fn wheel(app: App, counts: (usize, usize)) -> Out {
    let mut h = focused(app);
    let notch = h.app().theme().typography.scroll_line_height;
    collect(&mut h, counts, |h| {
        let info = scroll(h);
        if info.offset + notch > info.max_offset {
            h.key(NamedKey::Home);
            // Nhả Home đánh dấu dựng lại `view` mà không xin khung: vẽ nốt ở đây, ngoài mẫu.
            h.render();
            assert_eq!(offset(h), 0.0);
        }
        let from = offset(h);
        let event = PlatformEvent::Scroll {
            delta: ScrollDelta::Lines { x: 0.0, y: -1.0 },
            position: Point::new(100.0, 60.0),
        };
        let time = frame(h, event, 0);
        near(offset(h) - from, notch, "một nấc");
        (time, h.ui_app().frame_stats())
    })
}

/// Một mẫu = một lần dời con trượt từ đỉnh tới 9/10 danh sách (một khung, không gọi `view`).
fn thumb(app: App, counts: (usize, usize)) -> Out {
    let target = (app.rows.len() * 9 / 10) as f32 * ROW;
    let mut h = start(app);
    let centre = |r: Rect| {
        Point::new(
            r.origin.x + r.size.width / 2.0,
            r.origin.y + r.size.height / 2.0,
        )
    };
    collect(&mut h, counts, |h| {
        let info = scroll(h);
        assert_eq!(info.offset, 0.0);
        let rect = info.thumb.expect("có con trượt");
        let from = centre(rect);
        let free = info.track.size.height - rect.size.height;
        let to = Point::new(from.x, from.y + free * target / info.max_offset);
        h.hover(from);
        h.send(button(ButtonState::Pressed, from));
        let time = frame(h, PlatformEvent::PointerMoved { position: to }, 0);
        let stats = h.ui_app().frame_stats();
        // Con trượt dừng ở pixel nguyên, mỗi pixel là nhiều dp nội dung.
        let pixel = info.max_offset / free;
        assert!((offset(h) - target).abs() <= pixel, "kéo tới {}", offset(h));
        assert_eq!((stats.applies, stats.layout_passes), (1, 1), "{stats:?}");
        h.hover(from);
        h.send(button(ButtonState::Released, from));
        (time, stats)
    })
}

/// Một mẫu = cửa sổ mới: tạo `UiApp`, nhận cỡ cửa sổ, vẽ khung đầu. Dữ liệu dựng ngoài phần đo.
fn first_frame(lazy: bool, n: usize, view_h: f32, (warmup, samples): (usize, usize)) -> Out {
    let mut out = None;
    let mut times = Vec::with_capacity(samples);
    for i in 0..warmup + samples {
        let app = App::new(lazy, n, view_h);
        let t = Instant::now();
        let h = start(app);
        let time = t.elapsed();
        assert_eq!(h.ui_app().view_count(), 1, "khung đầu gọi view một lần");
        assert!(live_rows(&h) > 0);
        if i >= warmup {
            times.push(time);
        }
        out = Some((h.ui_app().frame_stats(), live_rows(&h)));
    }
    times.sort();
    let (stats, rows) = out.expect("có mẫu");
    Out { times, stats, rows }
}

/// Một mẫu = khung dựng lại sau khi app xoá hàng hoạt động (giữa danh sách), không có `index_of`: danh sách phải quét khoá
/// của mọi hàng mới biết nó đã mất, rồi về hàng chọn (chính là hàng kế ở cùng chỉ số, nên mẫu sau lặp lại được).
fn delete_active(mut app: App, counts: (usize, usize)) -> Out {
    let at = app.rows.len() / 2;
    app.first = Some(at);
    let mut h = start(app);
    collect(&mut h, counts, |h| {
        assert_eq!(active(h), format!("r{}", h.app().rows[at]));
        Arc::make_mut(&mut h.app_mut().rows).remove(at);
        let redraws = h.redraw_count();
        let t = Instant::now();
        h.render();
        let time = t.elapsed();
        assert_eq!(h.redraw_count() - redraws, 1);
        assert_eq!(active(h), format!("r{}", h.app().rows[at]));
        let stats = h.ui_app().frame_stats();
        assert_eq!(stats.virtual_key_scans, 1, "{stats:?}");
        assert!(stats.key_of_calls >= h.app().rows.len() as u64, "{stats:?}");
        assert!(stats.row_calls <= live_rows(h) as u64, "{stats:?}");
        (time, stats)
    })
}

fn pct(times: &[Duration], q: usize) -> Duration {
    times[(times.len() * q / 100).min(times.len() - 1)]
}

/// Cách lấy mẫu của bench, ít mẫu, không đo giờ: mỗi hàm tự kiểm rằng mẫu đúng là khung nó nói.
#[test]
fn samples_time_exactly_the_frames_they_claim() {
    let counts = (2, 8);
    for view_h in [280.0, 800.0] {
        let app = |lazy, n| App::new(lazy, n, view_h);
        let most = (view_h / ROW).ceil() as usize + 3 + 2 * OVERSCAN;
        for (name, out) in [
            ("down", down(app(true, 1_000), counts)),
            ("end", end(app(true, 1_000), counts)),
            ("wheel", wheel(app(true, 1_000), counts)),
            ("thumb", thumb(app(true, 1_000), counts)),
            ("first_frame", first_frame(true, 1_000, view_h, counts)),
            ("delete_active", delete_active(app(true, 1_000), counts)),
        ] {
            assert_eq!(out.times.len(), 8, "{name}");
            let most = if name == "first_frame" {
                most + 5
            } else {
                most
            };
            assert!(out.rows <= most, "{name}: {} hàng có node", out.rows);
        }
        // Hết danh sách thì ↓ và con lăn bắt đầu lại từ đầu.
        let short = (view_h / ROW) as usize + 3;
        assert_eq!(wheel(app(true, short), counts).times.len(), 8);
        assert_eq!(down(app(true, 40), counts).times.len(), 8);
        let full = down(app(false, 60), counts);
        assert_eq!((full.times.len(), full.rows), (8, 60), "ListView");
    }
}

#[test]
#[ignore = "bench: chạy với --release --ignored --nocapture"]
fn bench_virtual_list() {
    let counts = (WARMUP, SAMPLES);
    let print = |name: &str, n: usize, view_h: f32, out: &Out| {
        let s = out.stats;
        println!(
            "bench {name} n={n} view={view_h}: p50 {:?} p95 {:?} p99 {:?}; rows {} applies {} layouts {} views {} \
             reconciled {} allocs {} classified {} row {} key_of {}",
            pct(&out.times, 50),
            pct(&out.times, 95),
            pct(&out.times, 99),
            out.rows,
            s.applies,
            s.layout_passes,
            s.view_calls,
            s.nodes_reconciled,
            s.node_allocs,
            s.nodes_classified,
            s.row_calls,
            s.key_of_calls,
        );
    };
    for view_h in [280.0, 800.0] {
        print(
            "list_view_down",
            300,
            view_h,
            &down(App::new(false, 300, view_h), counts),
        );
        for n in [300, 10_000, 100_000] {
            let app = || App::new(true, n, view_h);
            print("down", n, view_h, &down(app(), counts));
            print("end", n, view_h, &end(app(), counts));
            print("wheel", n, view_h, &wheel(app(), counts));
            print("thumb", n, view_h, &thumb(app(), counts));
            print(
                "first_frame",
                n,
                view_h,
                &first_frame(true, n, view_h, counts),
            );
            if n > 300 {
                print("delete_active", n, view_h, &delete_active(app(), counts));
            }
        }
    }
}
