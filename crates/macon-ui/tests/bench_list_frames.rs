//! Bench (U-LIST-MEASURE, Codex list-measure-r6 #2, r7 #2): thời gian **một** khung của `UiApp` thật (`Harness`) trên
//! **cùng** cây lớn ở ba tình huống, để so bản trước (`main`, chưa đo chữ thật của hàng danh sách) với bản sau. Chỉ dùng
//! API công khai nên chạy được trên cả hai bản; số TRƯỚC/SAU ghi ở `changes/U-LIST-MEASURE.md`.
//!
//! Cây (6.004 node): một `ScrollView` 240 × 200 dp chứa danh sách 1.000 hàng (huy hiệu, chữ chính, chữ phụ, chữ cuối
//! hàng; vài hàng thấy được), rồi 5.000 nhãn trong một cột; cây "chỉ nhãn" thay danh sách bằng 1.000 nhãn (cùng số node,
//! không `ListEntry`). Phông thật (Be Vietnam Pro). Ba tình huống, đo xen kẽ trong cùng vòng:
//!
//! - `unchanged`: khung vẽ lại cây có danh sách không đổi (chỉ mục input không dựng lại, `view` không chạy);
//! - `scroll`: cuộn danh sách (lên/xuống luân phiên trong cùng đoạn, nên hàng thấy được đã đo): layout lại và **dựng lại
//!   chỉ mục input** trong khung;
//! - `rebuild_labels`: trạng thái app đổi (`app_mut`, đánh dấu `view` dựng lại), cây chỉ nhãn: dựng lại cả cây (`view`,
//!   đối chiếu, layout, chỉ mục) trong khung.
//!
//! **Một mẫu là đúng một khung** (Codex list-measure-r7 #2): thao tác được đưa vào app **không** phát khung
//! (`send_before_redraw` cho sự kiện cuộn, `app_mut` cho trạng thái), ngoài phần đo giờ; rồi chỉ khung `render` (một
//! `RedrawRequested`) được đo. Mỗi mẫu kiểm `redraw_count` tăng đúng 1 kể từ **trước** thao tác (thao tác tự vẽ, hay khung
//! xin thêm khung, đều làm mẫu đỏ), mẫu cuộn đổi độ lệch cuộn, mẫu dựng lại chạy `view` đúng một lần và mẫu không đổi
//! không chạy. Test thường `samples_time_exactly_one_frame_each` chạy cùng cách lấy mẫu trên cây nhỏ.
//!
//! Thời gian CHỈ được in, không assert. Chạy:
//! `cargo test --release -p macon-ui --test bench_list_frames -- --ignored --nocapture`.

use std::time::{Duration, Instant};

use macon_ui::components::Element;
use macon_ui::engine::geometry::{Point, Size};
use macon_ui::engine::input::ScrollDelta;
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::engine::text::TextSystem;
use macon_ui::icons::Icon;
use macon_ui::layouts::Length;
use macon_ui::runtime::Ui;
use macon_ui::testing::Harness;
use macon_ui::themes::ColorRole;
use macon_ui::widgets::list::{ListItem, ListView};
use macon_ui::widgets::tabs::StatusBadge;

/// Số khung khởi động (không tính) và số khung đo của mỗi tình huống.
const WARMUP: usize = 30;
const SAMPLES: usize = 400;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Msg {
    Pick,
}

/// Cây đo: danh sách `rows` hàng (`list`) hay `rows` nhãn ở cùng chỗ, rồi `labels` nhãn. `ticks`: trạng thái app không đi
/// vào cây (đổi nó buộc dựng lại cây giống hệt).
struct Big {
    list: bool,
    rows: usize,
    labels: usize,
    ticks: u64,
}

impl Ui for Big {
    type Msg = Msg;

    fn update(&mut self, _: Msg) {}

    fn view(&self) -> Element<Msg> {
        let inner = if self.list {
            let items = (0..self.rows)
                .map(|i| {
                    ListItem::new(format!("r{i}"), format!("phiên {i}: Tiếng Việt"), Msg::Pick)
                        .secondary("phụ")
                        .trailing(format!("({i})"))
                        .leading(
                            StatusBadge::new(Icon::StatusWorking, ColorRole::Success, "đang chạy")
                                .text("chờ"),
                        )
                })
                .collect();
            Element::list(ListView::flat(items))
        } else {
            Element::column(
                (0..self.rows)
                    .map(|i| Element::label(format!("phiên {i}")).with_key(format!("r{i}")))
                    .collect(),
            )
        };
        let labels = Element::column(
            (0..self.labels)
                .map(|i| Element::label(format!("nhãn {i}")).with_key(format!("n{i}")))
                .collect(),
        );
        Element::column(vec![
            Element::scroll_view(vec![inner.with_key("list")])
                .with_key("sv")
                .width(Length::Fixed(240.0))
                .height(Length::Fixed(200.0)),
            labels.with_key("labels"),
        ])
    }
}

fn start(list: bool, (rows, labels): (usize, usize)) -> Harness<Big> {
    let font = TextSystem::with_font_data(
        include_bytes!("../examples/gallery_render/fonts/BeVietnamPro-Regular.ttf").to_vec(),
    )
    .expect("nạp được Be Vietnam Pro");
    let app = Big {
        list,
        rows,
        labels,
        ticks: 0,
    };
    let mut h = Harness::builder(app, Size::new(300.0, 400.0))
        .measure(font)
        .start();
    h.render();
    h
}

/// Độ lệch cuộn đã áp của `ScrollView` (layout của khung gần nhất).
fn offset(h: &Harness<Big>) -> f32 {
    h.layout()
        .nodes()
        .iter()
        .find_map(|n| n.scroll.as_ref())
        .map(|s| s.offset)
        .expect("có ScrollView")
}

/// Một mẫu: `act` đưa thao tác vào app (không đo giờ, không được phát khung), rồi đo **đúng một** khung (`render`).
/// Kiểm `redraw_count` tăng đúng 1 kể từ trước `act`, và `view` chạy đúng `views` lần.
fn sample(h: &mut Harness<Big>, views: usize, act: impl FnOnce(&mut Harness<Big>)) -> Duration {
    let (redraws, before_views) = (h.redraw_count(), h.view_count());
    act(h);
    let t = Instant::now();
    std::hint::black_box(h.render());
    let took = t.elapsed();
    assert_eq!(h.redraw_count(), redraws + 1, "mẫu đo đúng một khung");
    assert_eq!(
        h.view_count(),
        before_views + views,
        "số lần chạy view của mẫu"
    );
    took
}

/// Thời gian mỗi khung (đã sắp) của ba tình huống, và số node của cây.
struct Frames {
    nodes: usize,
    unchanged: Vec<Duration>,
    scroll: Vec<Duration>,
    rebuild_labels: Vec<Duration>,
}

/// Lấy mẫu ba tình huống, xen kẽ, trên cây `size` = (số hàng hay nhãn trong `ScrollView`, số nhãn sau nó).
fn frames(size: (usize, usize), warmup: usize, samples: usize) -> Frames {
    let (mut unchanged, mut scrolled, mut labels) =
        (start(true, size), start(true, size), start(false, size));
    let nodes = unchanged.layout().nodes().len();
    assert_eq!(labels.layout().nodes().len(), nodes, "cùng số node");
    let inside = Point::new(50.0, 100.0);
    let mut step = 0usize;
    // Cuộn 3 dòng xuống 6 lần rồi lên 6 lần: luôn đổi độ lệch cuộn (chỉ mục dựng lại), trong cùng đoạn hàng.
    let mut scroll = |h: &mut Harness<Big>| {
        let lines = if step % 12 < 6 { -3.0 } else { 3.0 };
        step += 1;
        let before = offset(h);
        let took = sample(h, 0, |h| {
            h.send_before_redraw(PlatformEvent::Scroll {
                delta: ScrollDelta::Lines { x: 0.0, y: lines },
                position: inside,
            });
        });
        assert_ne!(offset(h), before, "mẫu cuộn đổi độ lệch cuộn");
        took
    };
    let rebuild = |h: &mut Harness<Big>| sample(h, 1, |h| h.app_mut().ticks += 1);
    for _ in 0..warmup {
        sample(&mut unchanged, 0, |_| {});
        scroll(&mut scrolled);
        rebuild(&mut labels);
    }
    let mut out = Frames {
        nodes,
        unchanged: Vec::new(),
        scroll: Vec::new(),
        rebuild_labels: Vec::new(),
    };
    for _ in 0..samples {
        out.unchanged.push(sample(&mut unchanged, 0, |_| {}));
        out.scroll.push(scroll(&mut scrolled));
        out.rebuild_labels.push(rebuild(&mut labels));
    }
    assert_eq!(
        labels.app().ticks as usize,
        warmup + samples,
        "mỗi mẫu dựng lại đổi trạng thái"
    );
    for v in [&mut out.unchanged, &mut out.scroll, &mut out.rebuild_labels] {
        v.sort();
    }
    out
}

fn pct(v: &[Duration], p: usize) -> Duration {
    v[(v.len() * p / 100).min(v.len() - 1)]
}

/// Cách lấy mẫu của bench trên cây nhỏ (không đo giờ): mỗi mẫu là đúng một khung (kiểm trong [`sample`]).
#[test]
fn samples_time_exactly_one_frame_each() {
    let out = frames((200, 100), 2, 14);
    assert_eq!(out.nodes, 304, "cây nhỏ");
    assert_eq!(
        [
            out.unchanged.len(),
            out.scroll.len(),
            out.rebuild_labels.len()
        ],
        [14; 3]
    );
}

#[test]
#[ignore = "bench: chạy với --release --ignored --nocapture"]
fn bench_list_frames() {
    let out = frames((1000, 5000), WARMUP, SAMPLES);
    assert!(out.nodes > 6000, "{} node", out.nodes);
    for (name, v) in [
        ("unchanged", &out.unchanged),
        ("scroll", &out.scroll),
        ("rebuild_labels", &out.rebuild_labels),
    ] {
        println!(
            "bench {name} ({} nodes, one frame per sample): p50 {:?} p95 {:?} p99 {:?}",
            out.nodes,
            pct(v, 50),
            pct(v, 95),
            pct(v, 99)
        );
    }
}
