//! U-ALLOC b0, tệp dò `alloc_probe_scenes` (kế hoạch `changes/U-ALLOC.md` mục 3.1 (2), 4/O4): các cảnh khác `Flat`, chỉ cho
//! A = `main` và B (`c5fa91e` không có `VirtualList`). Chỉ API công khai. KHÔNG thuộc workspace: xem `ualloc_common/mod.rs`.
//!
//! - `keyed_paint`, `keyed_rebuild_same`, `keyed_rebuild_churn`: cây `Keyed` của `tests/bench_rebuild.rs` (cột 2.500 hàng có
//!   khoá, mỗi hàng nhãn, nút, nhãn), `UiApp` + `FakeHost`, khoảng đếm quanh `handle(RedrawRequested)` như bench; đổi trạng
//!   thái bằng `app_mut()` (xem `alloc_probe_flat.rs`).
//! - `list_unchanged`, `list_scroll`, `list_rebuild_labels`: cây và thao tác của `tests/bench_list_frames.rs` (6.004 node,
//!   phông thật), qua `Harness`; khoảng đếm quanh **một** `render()` (thao tác đưa vào trước, ngoài khoảng đếm). `Harness` giữ
//!   danh sách đã present tới khung sau, nên lượt huỷ danh sách cũ nằm **trong** khoảng đếm của khung sau (không có `dropflt`).
//! - `virtual_wheel`: danh sách ảo 10.000 hàng của `tests/bench_virtual_list.rs`, mỗi khung một nấc con lăn (sáu nấc xuống
//!   rồi sáu nấc lên), qua `Harness`.

mod ualloc_common;

use std::sync::Arc;

use macon_ui::app::UiApp;
use macon_ui::components::Element;
use macon_ui::engine::display_list::DisplayList;
use macon_ui::engine::geometry::{Point, Size};
use macon_ui::engine::input::ScrollDelta;
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::engine::text::TextSystem;
use macon_ui::icons::Icon;
use macon_ui::id::Key;
use macon_ui::layouts::Length;
use macon_ui::runtime::Ui;
use macon_ui::testing::{FakeHost, Harness};
use macon_ui::themes::ColorRole;
use macon_ui::widgets::list::{ListItem, ListView};
use macon_ui::widgets::tabs::StatusBadge;
use macon_ui::widgets::virtual_list::{RowHeight, VirtualList, VirtualRow};

use ualloc_common::{Probe, WARMUP};

#[derive(Debug, Clone, Copy, PartialEq)]
enum Msg {
    Tick,
}

/// Cây `Keyed` của `bench_rebuild.rs` (`Shape::Keyed`).
struct Keyed {
    ticks: u64,
    extra: bool,
}

const N: usize = 10_000;

impl Ui for Keyed {
    type Msg = Msg;

    fn update(&mut self, _msg: Msg) {}

    fn view(&self) -> Element<Msg> {
        let rows = N / 4;
        let row = |i: usize| {
            Element::row(vec![
                Element::label(format!("hàng {i}")),
                Element::button("Mở", Msg::Tick),
                Element::label("chú thích"),
            ])
            .with_key(format!("r{i}"))
        };
        let mut kids: Vec<Element<Msg>> = (0..rows).map(row).collect();
        if self.extra {
            kids.insert(rows / 2, row(usize::MAX));
        }
        Element::column(kids)
    }
}

#[derive(Clone, Copy)]
enum Change {
    None,
    Same,
    Churn,
}

fn keyed(name: &'static str, change: Change) {
    let (probe, frames) = Probe::new(name, N);
    let mut app = UiApp::new(Keyed {
        ticks: 0,
        extra: false,
    });
    let mut host = FakeHost::new();
    let _ = app.handle(
        PlatformEvent::Resized {
            size: Size::new(1280.0, 800.0),
            scale_factor: 1.0,
        },
        &mut host,
    );
    let _ = app.handle(PlatformEvent::RedrawRequested, &mut host);
    host.take_draw();
    assert!(app.last_error().is_none(), "{:?}", app.last_error());
    assert!(app.runtime().len() >= N, "cây có {} widget", app.runtime().len());
    for i in 0..WARMUP + frames {
        match change {
            Change::None => {}
            Change::Same => app.app_mut().ticks += 1,
            Change::Churn => {
                let state = app.app_mut();
                state.extra = !state.extra;
            }
        }
        let views = app.view_count();
        let frame = i.wrapping_sub(WARMUP);
        let (counts, minflt) = probe.window(frame, || {
            let _ = app.handle(PlatformEvent::RedrawRequested, &mut host);
        });
        let views = app.view_count() - views;
        assert!(app.last_error().is_none(), "{:?}", app.last_error());
        let list: DisplayList = host.take_draw().expect("khung có danh sách vẽ");
        if i >= WARMUP {
            probe.dump(frame, &list);
            let shape = ualloc_common::shape(&list);
            let dropflt = probe.drop_list(frame, list);
            let ualloc_common::Counts {
                alloc,
                zalloc,
                realloc,
                dealloc,
                bytes,
                peak,
                live,
            } = counts;
            let (texts, leaves, groups) = shape;
            println!(
                "UALLOC frame scene={name} i={frame} views={views} alloc={alloc} zalloc={zalloc} realloc={realloc} \
                 dealloc={dealloc} bytes={bytes} peak={peak} live={live} minflt={minflt} dropflt={dropflt} T={texts} \
                 L={leaves} G={groups}"
            );
        } else {
            drop(list);
        }
    }
    probe.finish();
}

#[test]
#[ignore = "tệp dò U-ALLOC: chạy qua changes/U-ALLOC/run.py"]
fn keyed_paint() {
    keyed("keyed_paint", Change::None);
}

#[test]
#[ignore = "tệp dò U-ALLOC: chạy qua changes/U-ALLOC/run.py"]
fn keyed_rebuild_same() {
    keyed("keyed_rebuild_same", Change::Same);
}

#[test]
#[ignore = "tệp dò U-ALLOC: chạy qua changes/U-ALLOC/run.py"]
fn keyed_rebuild_churn() {
    keyed("keyed_rebuild_churn", Change::Churn);
}

/// Cây của `bench_list_frames.rs` (`Big`).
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
                    ListItem::new(format!("r{i}"), format!("phiên {i}: Tiếng Việt"), Msg::Tick)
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

/// Kiểm mỗi khung cuộn đổi độ lệch cuộn: độ lệch đọc ở đầu mỗi thao tác (sau khung trước) khác lần đọc trước.
#[derive(Default)]
struct Moved {
    last: Option<f32>,
}

impl Moved {
    fn check(&mut self, now: f32) {
        if let Some(last) = self.last {
            assert_ne!(now, last, "khung cuộn đổi độ lệch cuộn");
        }
        self.last = Some(now);
    }
}

fn offset<A: Ui>(h: &Harness<A>) -> f32
where
    A::Msg: Clone + 'static,
{
    h.layout()
        .nodes()
        .iter()
        .find_map(|n| n.scroll.as_ref())
        .map(|s| s.offset)
        .expect("có ScrollView")
}

/// Khung đo qua `Harness`: `act` trước khoảng đếm, rồi đúng một `render()` trong khoảng đếm.
fn harness_frames<A: Ui>(
    probe: &Probe,
    h: &mut Harness<A>,
    frames: usize,
    mut act: impl FnMut(&mut Harness<A>, usize),
) where
    A::Msg: Clone + 'static,
{
    for i in 0..WARMUP + frames {
        act(h, i);
        let (redraws, views) = (h.redraw_count(), h.view_count());
        let frame = i.wrapping_sub(WARMUP);
        let (counts, minflt) = probe.window(frame, || {
            h.render();
        });
        assert_eq!(h.redraw_count(), redraws + 1, "đúng một khung");
        let views = h.view_count() - views;
        if i >= WARMUP {
            let list = h.presented().expect("đã present");
            probe.dump(frame, list);
            probe.report(frame, views, counts, minflt, None, list);
        }
    }
    probe.finish();
}

fn big(list: bool) -> Harness<Big> {
    let font = TextSystem::with_font_data(
        include_bytes!("../examples/gallery_render/fonts/BeVietnamPro-Regular.ttf").to_vec(),
    )
    .expect("nạp được Be Vietnam Pro");
    let app = Big {
        list,
        rows: 1000,
        labels: 5000,
        ticks: 0,
    };
    let mut h = Harness::builder(app, Size::new(300.0, 400.0))
        .measure(font)
        .start();
    h.render();
    h
}

#[test]
#[ignore = "tệp dò U-ALLOC: chạy qua changes/U-ALLOC/run.py"]
fn list_unchanged() {
    let mut h = big(true);
    let (probe, frames) = Probe::new("list_unchanged", h.layout().nodes().len());
    harness_frames(&probe, &mut h, frames, |_, _| {});
}

#[test]
#[ignore = "tệp dò U-ALLOC: chạy qua changes/U-ALLOC/run.py"]
fn list_scroll() {
    let mut h = big(true);
    let (probe, frames) = Probe::new("list_scroll", h.layout().nodes().len());
    let mut moved = Moved::default();
    harness_frames(&probe, &mut h, frames, |h, step| {
        // Như bench: ba dòng xuống sáu lần rồi lên sáu lần, luôn đổi độ lệch, trong cùng đoạn hàng.
        moved.check(offset(h));
        let lines = if step % 12 < 6 { -3.0 } else { 3.0 };
        h.send_before_redraw(PlatformEvent::Scroll {
            delta: ScrollDelta::Lines { x: 0.0, y: lines },
            position: Point::new(50.0, 100.0),
        });
    });
}

#[test]
#[ignore = "tệp dò U-ALLOC: chạy qua changes/U-ALLOC/run.py"]
fn list_rebuild_labels() {
    let mut h = big(false);
    let (probe, frames) = Probe::new("list_rebuild_labels", h.layout().nodes().len());
    harness_frames(&probe, &mut h, frames, |h, _| h.app_mut().ticks += 1);
}

const ROW: f32 = 28.0;

/// Danh sách ảo của `bench_virtual_list.rs` (`App` với `lazy = true`).
struct Lazy {
    rows: Arc<Vec<u32>>,
}

impl Ui for Lazy {
    type Msg = Msg;

    fn update(&mut self, _: Msg) {}

    fn view(&self) -> Element<Msg> {
        let (keys, rows) = (Arc::clone(&self.rows), Arc::clone(&self.rows));
        let list = VirtualList::new(
            self.rows.len(),
            RowHeight::Fixed(ROW),
            move |i| Key::new(format!("r{}", keys[i])),
            move |i| VirtualRow::Item {
                item: ListItem::new(format!("r{}", rows[i]), format!("Mục {}", rows[i]), Msg::Tick),
                header: None,
            },
        )
        .overscan(4);
        Element::column(vec![
            Element::scroll_view(vec![Element::virtual_list(list).with_key("list")])
                .with_key("sv")
                .width(Length::Fixed(240.0))
                .height(Length::Fixed(280.0)),
            Element::button("Sau", Msg::Tick).with_key("after"),
        ])
        .with_key("main")
    }
}

#[test]
#[ignore = "tệp dò U-ALLOC: chạy qua changes/U-ALLOC/run.py"]
fn virtual_wheel() {
    let app = Lazy {
        rows: Arc::new((0..N as u32).collect()),
    };
    let mut h = Harness::new(app, Size::new(400.0, 400.0));
    h.render();
    let (probe, frames) = Probe::new("virtual_wheel", N);
    let mut moved = Moved::default();
    harness_frames(&probe, &mut h, frames, |h, step| {
        moved.check(offset(h));
        let lines = if step % 12 < 6 { -1.0 } else { 1.0 };
        h.send_before_redraw(PlatformEvent::Scroll {
            delta: ScrollDelta::Lines { x: 0.0, y: lines },
            position: Point::new(100.0, 60.0),
        });
    });
}
