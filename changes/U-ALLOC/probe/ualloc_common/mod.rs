//! U-ALLOC b0: phần chung của hai tệp dò (`alloc_probe_flat.rs`, `alloc_probe_scenes.rs`). KHÔNG thuộc workspace:
//! `changes/U-ALLOC/run.py` chép thư mục này vào `crates/macon-ui/tests/ualloc_common/` của một bản sao `git archive`, rồi
//! biên dịch với `RUSTFLAGS=--cap-lints=warn` (workspace đặt `unsafe_code = "forbid"`, `GlobalAlloc` là trait `unsafe`).
//!
//! - Bộ cấp phát đếm bọc `System`: đếm theo luồng (`thread_local!` khởi tạo `const`, không cấp phát khi truy cập), chỉ khi
//!   cờ của luồng bật, tức chỉ trong [`Probe::window`].
//! - Lỗi trang: `minflt` (trường 10) của `/proc/thread-self/stat`, đọc bằng `pread` vào bộ đệm trên ngăn xếp (không cấp
//!   phát), ngay ngoài khoảng đếm.
//! - Chế độ (`UALLOC_MODE`, đọc một lần trước khung khởi động): `count` (mặc định) in số; `dump` in thêm `Debug` của danh
//!   sách vẽ mỗi khung (run.py băm SHA-256 rồi thay dòng bằng băm, O4); `mark` gọi `stat` trên đường dẫn đánh dấu
//!   `/UALLOC-MARK/<pha>/<khung>` quanh khung và lượt huỷ danh sách, để `strace` chia lời gọi hệ thống theo khung.
//! - `UALLOC_FRAMES` (chỉ để chạy thử): số khung đo khác 100. Kit từ chối log có số khung khác 100.
//!
//! Định dạng dòng: đầu `changes/U-ALLOC/probe.py`.

#![allow(dead_code)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::fs::File;
use std::io::Write as _;
use std::os::unix::fs::FileExt;

use macon_ui::engine::display_list::{DisplayList, Primitive};

/// Số khung khởi động (không in) và số khung đo, như `tests/bench_rebuild.rs`.
pub const WARMUP: usize = 10;
pub const FRAMES: usize = 100;

struct Counting;

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
    static ALLOC: Cell<u64> = const { Cell::new(0) };
    static ZALLOC: Cell<u64> = const { Cell::new(0) };
    static REALLOC: Cell<u64> = const { Cell::new(0) };
    static DEALLOC: Cell<u64> = const { Cell::new(0) };
    static BYTES: Cell<u64> = const { Cell::new(0) };
    static LIVE: Cell<i64> = const { Cell::new(0) };
    static PEAK: Cell<i64> = const { Cell::new(0) };
}

fn on() -> bool {
    ON.with(Cell::get)
}

fn bump(counter: &'static std::thread::LocalKey<Cell<u64>>, by: u64) {
    counter.with(|c| c.set(c.get() + by));
}

fn live(delta: i64) {
    LIVE.with(|l| {
        let now = l.get() + delta;
        l.set(now);
        PEAK.with(|p| p.set(p.get().max(now)));
    });
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if on() {
            bump(&ALLOC, 1);
            bump(&BYTES, layout.size() as u64);
            live(layout.size() as i64);
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if on() {
            bump(&ALLOC, 1);
            bump(&ZALLOC, 1);
            bump(&BYTES, layout.size() as u64);
            live(layout.size() as i64);
        }
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if on() {
            bump(&DEALLOC, 1);
            live(-(layout.size() as i64));
        }
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if on() {
            bump(&REALLOC, 1);
            bump(&BYTES, new_size as u64);
            live(new_size as i64 - layout.size() as i64);
        }
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

/// Số đếm của một khoảng đếm. `alloc` gồm cả `alloc_zeroed` (`zalloc` là phần đó); `bytes` = byte xin qua `alloc`,
/// `alloc_zeroed` và cỡ mới của `realloc`; `peak` = byte sống lớn nhất trong khoảng trừ lúc bắt đầu; `live` = byte sống lúc
/// kết thúc trừ lúc bắt đầu (âm khi khoảng giải phóng nhiều hơn xin).
#[derive(Debug, Clone, Copy, Default)]
pub struct Counts {
    pub alloc: u64,
    pub zalloc: u64,
    pub realloc: u64,
    pub dealloc: u64,
    pub bytes: u64,
    pub peak: i64,
    pub live: i64,
}

fn start_counting() {
    for c in [&ALLOC, &ZALLOC, &REALLOC, &DEALLOC, &BYTES] {
        c.with(|v| v.set(0));
    }
    LIVE.with(|l| l.set(0));
    PEAK.with(|p| p.set(0));
    ON.with(|o| o.set(true));
}

fn stop_counting() -> Counts {
    ON.with(|o| o.set(false));
    Counts {
        alloc: ALLOC.with(Cell::get),
        zalloc: ZALLOC.with(Cell::get),
        realloc: REALLOC.with(Cell::get),
        dealloc: DEALLOC.with(Cell::get),
        bytes: BYTES.with(Cell::get),
        peak: PEAK.with(Cell::get),
        live: LIVE.with(Cell::get),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Count,
    Dump,
    Mark,
}

/// Lỗi trang nhỏ của luồng: `/proc/thread-self/stat` mở một lần (trên luồng của test), đọc lại bằng `pread` ở vị trí 0.
struct Faults {
    file: File,
}

impl Faults {
    fn open() -> Self {
        let file = File::open("/proc/thread-self/stat").expect("mở /proc/thread-self/stat");
        Self { file }
    }

    fn read(&self) -> u64 {
        let mut buf = [0u8; 1024];
        let n = self.file.read_at(&mut buf, 0).expect("đọc stat");
        let text = std::str::from_utf8(&buf[..n]).expect("stat là ASCII");
        // Tên tiến trình (trường 2) nằm trong ngoặc và có thể chứa dấu cách: đếm trường từ sau ")" cuối. Sau ")" là trường
        // 3, nên trường 10 là phần tử thứ 7.
        let rest = &text[text.rfind(')').expect("có ')'") + 1..];
        let field = rest.split_ascii_whitespace().nth(7).expect("có trường 10");
        field.parse().expect("minflt là số")
    }
}

/// Bộ đo của một cảnh: chế độ, bộ đọc lỗi trang, tên cảnh.
pub struct Probe {
    pub mode: Mode,
    pub scene: &'static str,
    faults: Faults,
}

impl Probe {
    /// In dòng đầu cảnh. Đọc `UALLOC_MODE`, `UALLOC_FRAMES` ở đây (cấp phát), trước mọi khung.
    pub fn new(scene: &'static str, n: usize) -> (Self, usize) {
        let mode = match std::env::var("UALLOC_MODE").as_deref() {
            Ok("dump") => Mode::Dump,
            Ok("mark") => Mode::Mark,
            Ok("count") | Err(std::env::VarError::NotPresent) => Mode::Count,
            other => panic!("UALLOC_MODE lạ: {other:?}"),
        };
        let frames = match std::env::var("UALLOC_FRAMES") {
            Ok(v) => v.parse().expect("UALLOC_FRAMES là số"),
            Err(_) => FRAMES,
        };
        let mode_name = match mode {
            Mode::Count => "count",
            Mode::Dump => "dump",
            Mode::Mark => "mark",
        };
        // Dòng trống trước: libtest in `test <tên> ... ` không xuống dòng trước đầu ra của test.
        println!();
        println!("UALLOC scene name={scene} n={n} warmup={WARMUP} frames={frames} mode={mode_name}");
        let probe = Self {
            mode,
            scene,
            faults: Faults::open(),
        };
        (probe, frames)
    }

    /// Đánh dấu cho `strace` (chế độ `mark`): `stat` trên `/UALLOC-MARK/<pha>/<khung>`, đường dẫn dựng trên ngăn xếp.
    pub fn mark(&self, phase: &str, frame: usize) {
        if self.mode != Mode::Mark {
            return;
        }
        let mut buf = [0u8; 96];
        let len = {
            let mut cur = &mut buf[..];
            write!(cur, "/UALLOC-MARK/{phase}/{frame}").expect("đủ chỗ");
            96 - cur.len()
        };
        let path = std::str::from_utf8(&buf[..len]).expect("ASCII");
        let _ = std::fs::metadata(path);
    }

    /// Chạy `f` trong khoảng đếm: lỗi trang đọc ngay trước khi bật và ngay sau khi tắt bộ đếm. Trả số đếm và lỗi trang.
    pub fn window(&self, frame: usize, f: impl FnOnce()) -> (Counts, u64) {
        self.mark("frame-begin", frame);
        let before = self.faults.read();
        start_counting();
        f();
        let counts = stop_counting();
        let after = self.faults.read();
        self.mark("frame-end", frame);
        (counts, after - before)
    }

    /// Huỷ danh sách vẽ ngoài khoảng đếm (như `host.take_draw()` của bench), trả lỗi trang của lượt huỷ.
    pub fn drop_list(&self, frame: usize, list: DisplayList) -> u64 {
        self.mark("drop-begin", frame);
        let before = self.faults.read();
        drop(list);
        let after = self.faults.read();
        self.mark("drop-end", frame);
        after - before
    }

    /// Chế độ `dump`: một dòng `Debug` của danh sách vẽ (run.py băm và thay dòng).
    pub fn dump(&self, frame: usize, list: &DisplayList) {
        if self.mode == Mode::Dump {
            let mut out = std::io::stdout().lock();
            writeln!(out, "UALLOC dump scene={} i={frame} {list:?}", self.scene).expect("in");
        }
    }

    /// Một dòng số của khung đo `frame` (đếm từ 0, sau khởi động). `dropflt`: lỗi trang của lượt huỷ danh sách, `None`
    /// với cảnh qua `Harness` (danh sách cũ huỷ trong khung kế).
    pub fn report(
        &self,
        frame: usize,
        views: usize,
        counts: Counts,
        minflt: u64,
        dropflt: Option<u64>,
        list: &DisplayList,
    ) {
        let (texts, leaves, groups) = shape(list);
        let Counts {
            alloc,
            zalloc,
            realloc,
            dealloc,
            bytes,
            peak,
            live,
        } = counts;
        let mut out = std::io::stdout().lock();
        write!(
            out,
            "UALLOC frame scene={} i={frame} views={views} alloc={alloc} zalloc={zalloc} realloc={realloc} \
             dealloc={dealloc} bytes={bytes} peak={peak} live={live} minflt={minflt}",
            self.scene
        )
        .expect("in");
        if let Some(d) = dropflt {
            write!(out, " dropflt={d}").expect("in");
        }
        writeln!(out, " T={texts} L={leaves} G={groups}").expect("in");
    }

    pub fn finish(&self) {
        println!("UALLOC end scene={}", self.scene);
    }
}

/// (số `TextPrimitive`, số lệnh lá `Rect`/`Text`, số nhóm `Clip`/`Viewport`/`Segment`) của danh sách, đếm cả nội dung lồng.
/// Đệ quy trên `iter()` (không cấp phát; `iter_flat` cấp phát ngăn xếp).
pub fn shape(list: &DisplayList) -> (usize, usize, usize) {
    let mut acc = (0, 0, 0);
    for p in list.iter() {
        let nested = match p {
            Primitive::Text(_) => {
                acc.0 += 1;
                acc.1 += 1;
                None
            }
            Primitive::Rect(_) => {
                acc.1 += 1;
                None
            }
            Primitive::Clip(group) => Some(group.content()),
            Primitive::Viewport(view) => Some(&*view.content),
            Primitive::Segment(segment) => Some(&**segment.content()),
            _ => panic!("loại lệnh mới: cập nhật tệp dò"),
        };
        if let Some(inner) = nested {
            acc.2 += 1;
            let (t, l, g) = shape(inner);
            acc = (acc.0 + t, acc.1 + l, acc.2 + g);
        }
    }
    acc
}
