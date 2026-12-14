//! Bench (U-LIST-MEASURE, Codex list-measure-r6 #2): thời gian một khung của `UiApp` thật (`Harness`) trên **cùng** cây
//! lớn ở ba tình huống, để so bản trước (`main`, chưa đo chữ thật của hàng danh sách) với bản sau. Chỉ dùng API công khai
//! nên chạy được trên cả hai bản; số TRƯỚC/SAU ghi ở `changes/U-LIST-MEASURE.md`.
//!
//! Cây (6.004 node): một `ScrollView` 240 × 200 dp chứa danh sách 1.000 hàng (huy hiệu, chữ chính, chữ phụ, chữ cuối
//! hàng; vài hàng thấy được), rồi 5.000 nhãn trong một cột; cây "chỉ nhãn" thay danh sách bằng 1.000 nhãn (cùng số node,
//! không `ListEntry`). Phông thật (Be Vietnam Pro). Ba tình huống, đo xen kẽ trong cùng vòng:
//!
//! - `unchanged`: khung vẽ lại cây có danh sách không đổi (`render`; chỉ mục input không dựng lại);
//! - `scroll`: cuộn danh sách (lên/xuống luân phiên trong cùng đoạn, nên hàng thấy được đã đo) rồi vẽ: layout lại và
//!   **dựng lại chỉ mục input** mỗi khung;
//! - `rebuild_labels`: thông điệp tới app rồi vẽ, cây chỉ nhãn: dựng lại cả cây (`view`, đối chiếu, layout, chỉ mục).
//!
//! Thời gian CHỈ được in, không assert. Chạy:
//! `cargo test --release -p macon-ui --test bench_list_frames -- --ignored --nocapture`.

use std::time::{Duration, Instant};

use macon_ui::components::Element;
use macon_ui::engine::geometry::{Point, Size};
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
    /// Đổi trạng thái app không đi vào cây: buộc dựng lại cây giống hệt.
    Tick,
}

/// Cây đo: danh sách 1.000 hàng (`list`) hay 1.000 nhãn ở cùng chỗ, rồi 5.000 nhãn.
struct Big {
    list: bool,
    ticks: u64,
}

impl Ui for Big {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        if msg == Msg::Tick {
            self.ticks += 1;
        }
    }

    fn view(&self) -> Element<Msg> {
        let inner = if self.list {
            let items = (0..1000)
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
                (0..1000)
                    .map(|i| Element::label(format!("phiên {i}")).with_key(format!("r{i}")))
                    .collect(),
            )
        };
        let labels = Element::column(
            (0..5000)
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

fn start(list: bool) -> Harness<Big> {
    let font = TextSystem::with_font_data(
        include_bytes!("../examples/gallery_render/fonts/BeVietnamPro-Regular.ttf").to_vec(),
    )
    .expect("nạp được Be Vietnam Pro");
    let mut h = Harness::builder(Big { list, ticks: 0 }, Size::new(300.0, 400.0))
        .measure(font)
        .start();
    h.render();
    h
}

fn pct(v: &[Duration], p: usize) -> Duration {
    v[(v.len() * p / 100).min(v.len() - 1)]
}

#[test]
#[ignore = "bench: chạy với --release --ignored --nocapture"]
fn bench_list_frames() {
    let (mut unchanged, mut scrolled, mut labels) = (start(true), start(true), start(false));
    let nodes = unchanged.layout().nodes().len();
    assert!(nodes > 6000, "{nodes} node");
    assert_eq!(labels.layout().nodes().len(), nodes, "cùng số node");
    let inside = Point::new(50.0, 100.0);
    let mut step = 0usize;
    // Cuộn 3 dòng xuống 6 lần rồi lên 6 lần: luôn đổi độ lệch cuộn (chỉ mục dựng lại), trong cùng đoạn hàng.
    let mut scroll = |h: &mut Harness<Big>| {
        let lines = if step % 12 < 6 { -3.0 } else { 3.0 };
        step += 1;
        h.scroll_at(inside, lines);
        std::hint::black_box(h.render());
    };
    for _ in 0..WARMUP {
        unchanged.render();
        scroll(&mut scrolled);
        labels.post([Msg::Tick]);
        labels.render();
    }
    let (mut a, mut b, mut c) = (Vec::new(), Vec::new(), Vec::new());
    for _ in 0..SAMPLES {
        let t = Instant::now();
        std::hint::black_box(unchanged.render());
        a.push(t.elapsed());
        let t = Instant::now();
        scroll(&mut scrolled);
        b.push(t.elapsed());
        let t = Instant::now();
        labels.post([Msg::Tick]);
        std::hint::black_box(labels.render());
        c.push(t.elapsed());
    }
    assert_eq!(
        labels.app().ticks as usize,
        WARMUP + SAMPLES,
        "mỗi khung dựng lại"
    );
    for (name, v) in [
        ("unchanged", &mut a),
        ("scroll", &mut b),
        ("rebuild_labels", &mut c),
    ] {
        v.sort();
        println!(
            "bench {name} ({nodes} nodes): p50 {:?} p95 {:?} p99 {:?}",
            pct(v, 50),
            pct(v, 95),
            pct(v, 99)
        );
    }
}
