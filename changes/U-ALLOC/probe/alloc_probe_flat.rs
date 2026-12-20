//! U-ALLOC b0, tệp dò `alloc_probe_flat` (kế hoạch `changes/U-ALLOC.md` mục 3.1 (2)): cấp phát, byte, đỉnh byte sống và lỗi
//! trang của từng khung, cảnh `Flat` của `tests/bench_rebuild.rs` (`Stack` có `N - 1` lá: nhãn và nút xen kẽ). Chỉ dùng API
//! công khai có từ `c5fa91e`, nên chạy được trên C = `c5fa91e`, A = `main` và B. KHÔNG thuộc workspace: xem
//! `ualloc_common/mod.rs`.
//!
//! Một test mỗi cảnh (`run.py` chạy mỗi cảnh trong một tiến trình riêng, `--exact`):
//! - `flat_paint`: `RedrawRequested` không dựng lại, N = 10.000;
//! - `flat_rebuild_same`: `app_mut()` đổi trạng thái không đi vào cây (cây `view` giống hệt), rồi `RedrawRequested`;
//! - `flat_rebuild_churn`: `app_mut()` thêm/bớt bốn nhãn ở giữa, rồi `RedrawRequested`;
//! - `flat1k_paint`: như `flat_paint` với N = 1.000 (đối chiếu số đo N = 1.000 của QC r1);
//! - `sizes`: `size_of` của các kiểu mà kế hoạch dùng để ước lỗi trang.
//!
//! Khác bench: bench đổi trạng thái bằng `post`, mà chữ ký `post` đổi sau `c5fa91e` (thêm `EventScope`); `app_mut()` có ở cả
//! hai bản và cũng đánh dấu dựng lại `view` (`UiApp::app_mut`). Khoảng đếm chỉ quanh `app.handle(RedrawRequested)` như khoảng
//! đo giờ của bench; danh sách vẽ được lấy (`take_draw`) và huỷ ngay sau, ngoài khoảng đếm, như bench.

mod ualloc_common;

use macon_ui::app::UiApp;
use macon_ui::components::{Element, SurfaceRole};
use macon_ui::engine::display_list::{
    ClipGroup, DisplayList, Primitive, RectPrimitive, TextPrimitive,
};
use macon_ui::engine::geometry::Size;
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::engine::text::TextStyle;
use macon_ui::runtime::Ui;
use macon_ui::testing::FakeHost;

use ualloc_common::{Probe, WARMUP};

type El = Element<Msg>;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Msg {
    Tick,
}

/// Cây `Flat` của `bench_rebuild.rs` (`Shape::Flat`), `n` widget.
struct Flat {
    n: usize,
    ticks: u64,
    extra: bool,
}

impl Ui for Flat {
    type Msg = Msg;

    fn update(&mut self, _msg: Msg) {}

    fn view(&self) -> El {
        let mut kids: Vec<El> = (0..self.n - 1)
            .map(|i| {
                if i % 2 == 0 {
                    El::label(format!("mục {i}"))
                } else {
                    El::button(format!("Nút {i}"), Msg::Tick)
                }
            })
            .collect();
        if self.extra {
            for j in 0..4 {
                kids.insert(self.n / 2 + j, El::label("mới"));
            }
        }
        El::stack(kids)
    }
}

#[derive(Clone, Copy)]
enum Change {
    None,
    Same,
    Churn,
}

fn scene(name: &'static str, n: usize, change: Change) {
    let (probe, frames) = Probe::new(name, n);
    let mut app = UiApp::new(Flat {
        n,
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
    assert!(app.runtime().len() >= n, "cây có {} widget", app.runtime().len());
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
            // Số lệnh đọc trước khi huỷ; in sau khi huỷ để lỗi trang của lượt huỷ vào cùng dòng.
            let shape_list = ualloc_common::shape(&list);
            let dropflt = probe.drop_list(frame, list);
            report(&probe, frame, views, counts, minflt, dropflt, shape_list);
        } else {
            drop(list);
        }
    }
    probe.finish();
}

/// Như `Probe::report` nhưng với hình dạng đã đếm trước khi huỷ danh sách.
fn report(
    probe: &Probe,
    frame: usize,
    views: usize,
    counts: ualloc_common::Counts,
    minflt: u64,
    dropflt: u64,
    (texts, leaves, groups): (usize, usize, usize),
) {
    let ualloc_common::Counts {
        alloc,
        zalloc,
        realloc,
        dealloc,
        bytes,
        peak,
        live,
    } = counts;
    println!(
        "UALLOC frame scene={} i={frame} views={views} alloc={alloc} zalloc={zalloc} realloc={realloc} dealloc={dealloc} \
         bytes={bytes} peak={peak} live={live} minflt={minflt} dropflt={dropflt} T={texts} L={leaves} G={groups}",
        probe.scene
    );
}

#[test]
#[ignore = "tệp dò U-ALLOC: chạy qua changes/U-ALLOC/run.py"]
fn flat_paint() {
    scene("flat_paint", 10_000, Change::None);
}

#[test]
#[ignore = "tệp dò U-ALLOC: chạy qua changes/U-ALLOC/run.py"]
fn flat_rebuild_same() {
    scene("flat_rebuild_same", 10_000, Change::Same);
}

#[test]
#[ignore = "tệp dò U-ALLOC: chạy qua changes/U-ALLOC/run.py"]
fn flat_rebuild_churn() {
    scene("flat_rebuild_churn", 10_000, Change::Churn);
}

#[test]
#[ignore = "tệp dò U-ALLOC: chạy qua changes/U-ALLOC/run.py"]
fn flat1k_paint() {
    scene("flat1k_paint", 1_000, Change::None);
}

/// Bản sao hình dạng của `paint::Step` (riêng tư): `Node(&Element, SurfaceRole)` / `Scrollbar { usize, bool, bool }`.
#[allow(dead_code)]
enum StepShape<'e> {
    Node(&'e El, SurfaceRole),
    Scrollbar {
        node: usize,
        pressed: bool,
        disabled: bool,
    },
}

#[test]
#[ignore = "tệp dò U-ALLOC: chạy qua changes/U-ALLOC/run.py"]
fn sizes() {
    // Dòng trống trước: libtest in `test sizes ... ` không xuống dòng.
    println!();
    println!(
        "UALLOC sizes Primitive={} TextPrimitive={} RectPrimitive={} TextStyle={} ClipGroup={} DisplayList={} Step={}",
        size_of::<Primitive>(),
        size_of::<TextPrimitive>(),
        size_of::<RectPrimitive>(),
        size_of::<TextStyle>(),
        size_of::<ClipGroup>(),
        size_of::<DisplayList>(),
        size_of::<StepShape<'static>>(),
    );
}
