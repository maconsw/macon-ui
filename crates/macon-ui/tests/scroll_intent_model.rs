//! Codex u7-r4: mô hình tham chiếu ngẫu nhiên của **bộ phân xử cuộn** (`ScrollIntent`, bảng ở `widgets/scroll.rs` và
//! `changes/U7.md`) và của định nghĩa duy nhất "có con trượt kéo được" (lưới pixel sau làm tròn).
//!
//! Lớp lỗi lặp lại ở r1 #5, r2 #3, #4, r4 #1: một yêu cầu cuộn **đang chờ** khung kế tiếp giao nhau với một thao tác chuột
//! hay phím đến trước khung đó. `Harness::send` xả khung sau từng sự kiện nên không tạo được giao nhau đó; ở đây `UiApp`
//! chạy thẳng trên `FakeHost` và **khung là một bước ngẫu nhiên riêng**, nên nhiều thao tác dồn vào trước một khung.
//!
//! Mô hình là dữ liệu thuần, viết lại từ quy tắc (không gọi mã của crate ngoài `snap_to_pixel` công khai): độ lệch runtime,
//! focus, yêu cầu cuộn đang chờ (`Pending`), focus đang chờ, lần kéo (điểm neo, giá trị đã ghi, hình học), phím đang giữ, và
//! **khung đã chốt** (độ lệch đã áp, con trượt, thứ tự focus) mà mọi sự kiện giữa hai khung đọc. Mỗi bước so độ lệch
//! runtime, focus và chủ capture; mỗi khung so thêm độ lệch đã áp, độ lệch tối đa và con trượt (có/không, đỉnh, chiều dài).
//!
//! Bước ngẫu nhiên: Tab/Shift+Tab, nhấn/rê/nhả trên thanh cuộn, con lăn, phím cuộn (nhấn, lặp, nhả), `scroll_into_view`,
//! `UiCx::focus`, `blur`, nhấn chuột lên hàng (focus bằng chuột), đổi số hàng, đổi vùng nhìn (kể cả sát ngưỡng một pixel
//! hành trình), đổi scale (1; 1,25; 1,5; 2), bật/tắt `focusable` của `ScrollView`, dựng khung, và một chuỗi "dựng lại lỗi
//! rồi layout lại" (`last_error`). Toạ độ con trỏ có phần lẻ 0,3 dp: không trùng cạnh nào của lưới pixel ở bốn scale.
//!
//! Đột biến đã chạy (mỗi cái làm test này đỏ; số liệu ở `changes/U7.md`): bỏ huỷ yêu cầu khi nhấn con trượt; `DragGeometry`
//! dùng ngưỡng/dung sai riêng; căn theo `rect` thay vì hộp vòng focus; không xoá `last_error` khi layout lại.

use macon_ui::app::{EventScope, UiApp, UiCx};
use macon_ui::components::Element;
use macon_ui::engine::geometry::{Point, Size};
use macon_ui::engine::input::{ButtonState, Key, Modifiers, NamedKey, PointerButton, ScrollDelta};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::WidgetId;
use macon_ui::layouts::{Length, snap_to_pixel};
use macon_ui::runtime::Ui;
use macon_ui::testing::FakeHost;
use macon_ui::themes::Theme;

const VIEWPORT: Size = Size {
    width: 400.0,
    height: 300.0,
};
const ROW_H: f32 = 40.0;
const SV_W: f32 = 200.0;
/// Bề rộng dải thanh cuộn (`controls.scrollbar_width`).
const BAR_W: f32 = 6.0;
/// Độ dày vòng focus (`controls.focus_ring_width`).
const RING: f32 = 2.0;
/// Điểm con lăn: trong `ScrollView`, cách xa thanh cuộn (mọi vùng nhìn của test cao hơn 10 dp).
const WHEEL_AT: Point = Point { x: 90.0, y: 10.3 };
const SCALES: [f32; 4] = [1.0, 1.25, 1.5, 2.0];
/// Vùng nhìn (dp): sát ngưỡng một pixel hành trình của con trượt sàn 24 dp ở các scale (24; 24,5; 24,8; 25; 25,6; 26),
/// và vài cỡ thường.
const VIEWS: [f32; 9] = [24.0, 24.5, 24.8, 25.0, 25.6, 26.0, 60.0, 100.0, 140.0];
const SCROLL_KEYS: [NamedKey; 6] = [
    NamedKey::ArrowUp,
    NamedKey::ArrowDown,
    NamedKey::PageUp,
    NamedKey::PageDown,
    NamedKey::Home,
    NamedKey::End,
];

// ---------------------------------------------------------------------------------------------
// Ứng dụng thử: cột [ScrollView(n nút cao 40), nút "after"]
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Row(usize),
    After,
    Reveal(usize),
    FocusRow(usize),
    Blur,
}

struct App {
    rows: usize,
    view_h: f32,
    focusable: bool,
    duplicate: bool,
}

fn sv() -> WidgetId {
    WidgetId::from_keys(["sv"])
}

fn row(i: usize) -> WidgetId {
    WidgetId::from_keys(["sv".to_owned(), format!("r{i}")])
}

fn after() -> WidgetId {
    WidgetId::from_keys(["after"])
}

impl Ui for App {
    type Msg = Msg;

    fn update(&mut self, _msg: Msg) {}

    fn view(&self) -> Element<Msg> {
        let rows: Vec<Element<Msg>> = (0..self.rows)
            .map(|i| {
                Element::button(format!("row {i}"), Msg::Row(i))
                    .with_key(format!("r{i}"))
                    .width(Length::Fixed(180.0))
                    .height(Length::Fixed(ROW_H))
            })
            .collect();
        let mut children = vec![
            Element::scroll_view(rows)
                .with_key("sv")
                .width(Length::Fixed(SV_W))
                .height(Length::Fixed(self.view_h))
                .focusable(self.focusable),
            Element::button("after", Msg::After).with_key("after"),
        ];
        if self.duplicate {
            children.push(Element::button("after", Msg::After).with_key("after"));
        }
        Element::column(children)
    }

    fn on_message(&mut self, msg: Msg, cx: &mut UiCx<'_>) {
        match msg {
            Msg::Reveal(i) => cx.scroll_into_view(&row(i)),
            Msg::FocusRow(i) => {
                cx.focus(&row(i));
            }
            Msg::Blur => cx.blur(),
            Msg::Row(_) | Msg::After => {}
        }
    }
}

// ---------------------------------------------------------------------------------------------
// PRNG (SplitMix64, tự viết, hạt cố định)
// ---------------------------------------------------------------------------------------------

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())]
    }
}

// ---------------------------------------------------------------------------------------------
// Mô hình
// ---------------------------------------------------------------------------------------------

/// Widget focus được của cây thử.
#[derive(Debug, Clone, Copy, PartialEq)]
enum W {
    Sv,
    Row(usize),
    After,
}

/// Yêu cầu cuộn đang chờ (tối đa một).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Pending {
    None,
    /// Do focus: chỉ thực hiện nếu đích còn giữ focus lúc chốt khung.
    Focus(W),
    /// `scroll_into_view(r{i})`.
    Explicit(usize),
}

/// Con trượt của một khung: đỉnh và chiều dài (dp), hành trình (dp), chiều dài dải (dp).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Thumb {
    top: f32,
    len: f32,
    travel: f32,
    track_len: f32,
}

/// Khung đã chốt: mọi sự kiện giữa hai khung đọc nó (không đọc trạng thái app chưa dựng).
#[derive(Debug, Clone)]
struct Frame {
    rows: usize,
    /// Chiều cao `ScrollView` đã snap (dp).
    view: f32,
    scale: f32,
    focusable: bool,
    max: f32,
    applied: f32,
    thumb: Option<Thumb>,
    order: Vec<W>,
}

/// Hình học mà một lần kéo dùng.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Geometry {
    track_len: f32,
    max: f32,
    span: f32,
}

#[derive(Debug, Clone, Copy)]
struct Drag {
    anchor_y: f32,
    anchor_offset: f32,
    last_y: f32,
    written: f32,
    geometry: Geometry,
}

struct Model {
    // Trạng thái app (chưa dựng).
    rows: usize,
    view_h: f32,
    scale: f32,
    focusable: bool,
    // Runtime và input.
    stored: f32,
    focus: Option<W>,
    pending: Pending,
    pending_focus: Option<usize>,
    capture_sv: bool,
    drag: Option<Drag>,
    /// Phím cuộn đang giữ và đích của lần nhấn là `ScrollView` hay không.
    held: Option<(NamedKey, bool)>,
    frame: Frame,
    line: f32,
    min_target: f32,
}

fn snap(v: f32, scale: f32) -> f32 {
    snap_to_pixel(v, scale)
}

/// Con trượt (định nghĩa: lưới pixel sau làm tròn; chiều dài làm tròn một lần; có khi hành trình ≥ 1 px).
fn thumb_of(
    len: f32,
    view: f32,
    max: f32,
    offset: f32,
    min_target: f32,
    scale: f32,
) -> Option<Thumb> {
    if !(max > 0.0 && len > 0.0) {
        return None;
    }
    let min_len = min_target.min(len);
    let thumb_len = (len * view / (view + max)).clamp(min_len, len);
    let track_px = (len * scale).round();
    let thumb_px = (thumb_len * scale).round();
    let travel_px = track_px - thumb_px;
    if travel_px < 1.0 {
        return None;
    }
    let unit = 1.0 / scale;
    let top_px = (travel_px * (offset / max)).round().clamp(0.0, travel_px);
    Some(Thumb {
        top: top_px * unit,
        len: thumb_px * unit,
        travel: travel_px * unit,
        track_len: len,
    })
}

impl Model {
    /// Độ lệch đã áp của layout cho độ lệch lưu `stored`.
    fn applied_for(stored: f32, max: f32, scale: f32) -> f32 {
        snap(stored.clamp(0.0, max), scale).clamp(0.0, max)
    }

    /// Hàng `i` của khung ở độ lệch đã áp `applied`: (đỉnh, chiều cao) đã snap.
    fn row_rect(i: usize, applied: f32, scale: f32) -> (f32, f32) {
        let y = i as f32 * ROW_H;
        if applied == 0.0 {
            return (y, ROW_H);
        }
        let origin = y + -applied;
        let y1 = snap(origin, scale);
        let y2 = snap(origin + ROW_H, scale);
        (y1, (y2 - y1).max(0.0))
    }

    fn visible(i: usize, applied: f32, view: f32, scale: f32) -> bool {
        let (y1, h) = Self::row_rect(i, applied, scale);
        let top = y1.max(0.0);
        let bottom = (y1 + h).min(view);
        bottom - top > 0.0
    }

    fn order(rows: usize, applied: f32, view: f32, scale: f32, focusable: bool) -> Vec<W> {
        let mut order = Vec::new();
        if focusable {
            order.push(W::Sv);
        }
        order.extend(
            (0..rows)
                .filter(|&i| Self::visible(i, applied, view, scale))
                .map(W::Row),
        );
        order.push(W::After);
        order
    }

    fn new(rows: usize, view_h: f32, scale: f32, focusable: bool) -> Self {
        let theme = Theme::light();
        let mut model = Self {
            rows,
            view_h,
            scale,
            focusable,
            stored: 0.0,
            focus: None,
            pending: Pending::None,
            pending_focus: None,
            capture_sv: false,
            drag: None,
            held: None,
            frame: Frame {
                rows: 0,
                view: 0.0,
                scale,
                focusable,
                max: 0.0,
                applied: 0.0,
                thumb: None,
                order: Vec::new(),
            },
            line: theme.typography.scroll_line_height,
            min_target: theme.controls.min_target,
        };
        model.build_frame();
        model
    }

    /// Một lần dựng khung (`build_frame`): layout, kẹp, focus đang chờ, thực hiện yêu cầu cuộn, layout lại.
    fn build_frame(&mut self) {
        let scale = self.scale;
        let view = snap(self.view_h, scale);
        let rows = self.rows;
        let max = (rows as f32 * ROW_H - view).max(0.0);
        let focusable = self.focusable;
        let mut applied = Self::applied_for(self.stored, max, scale);
        let clamped = self.stored.clamp(0.0, max);
        if self.stored != clamped {
            self.stored = clamped;
        }
        let mut order = Self::order(rows, applied, view, scale, focusable);
        if let Some(i) = self.pending_focus.take()
            && order.contains(&W::Row(i))
        {
            self.focus = Some(W::Row(i));
        }
        if self.focus.is_some_and(|f| !order.contains(&f)) {
            self.focus = None;
        }
        let target = match std::mem::replace(&mut self.pending, Pending::None) {
            Pending::None => None,
            Pending::Focus(w) => (self.focus == Some(w)).then_some(w),
            Pending::Explicit(i) => Some(W::Row(i)),
        };
        if let Some(W::Row(i)) = target
            && i < rows
        {
            let (y1, h) = Self::row_rect(i, applied, scale);
            let (top, height) = if self.focus == Some(W::Row(i)) {
                let b1 = snap(y1 - RING, scale);
                let b2 = snap(y1 + h + RING, scale);
                (b1, (b2 - b1).max(0.0))
            } else {
                (y1, h)
            };
            let top_gap = top - 0.0;
            let bottom_gap = (top + height) - (0.0 + view);
            let need = if top_gap < 0.0 || height > view {
                top_gap
            } else if bottom_gap > 0.0 {
                bottom_gap
            } else {
                0.0
            };
            let wanted = (applied + need).clamp(0.0, max);
            if wanted - applied != 0.0 {
                self.stored = wanted;
                applied = Self::applied_for(self.stored, max, scale);
                order = Self::order(rows, applied, view, scale, focusable);
                if self.focus.is_some_and(|f| !order.contains(&f)) {
                    self.focus = None;
                }
            }
        }
        self.frame = Frame {
            rows,
            view,
            scale,
            focusable,
            max,
            applied,
            thumb: thumb_of(view, view, max, applied, self.min_target, scale),
            order,
        };
    }

    fn geometry(&self) -> Option<Geometry> {
        self.frame.thumb.map(|t| Geometry {
            track_len: t.track_len,
            max: self.frame.max,
            span: t.travel,
        })
    }

    /// Đặt độ lệch (kẹp theo khung).
    fn scroll_to(&mut self, offset: f32) {
        if !offset.is_nan() {
            self.stored = offset.clamp(0.0, self.frame.max);
        }
    }

    fn tab(&mut self, backwards: bool) {
        let order = &self.frame.order;
        let n = order.len();
        let pos = self.focus.and_then(|f| order.iter().position(|w| *w == f));
        let next = match (pos, backwards) {
            (Some(p), false) => (p + 1) % n,
            (Some(p), true) => (p + n - 1) % n,
            (None, false) => 0,
            (None, true) => n - 1,
        };
        let next = order[next];
        self.pending_focus = None;
        if self.focus != Some(next) {
            self.focus = Some(next);
            self.pending = Pending::Focus(next);
        }
    }

    /// Focus bằng chuột: huỷ focus đang chờ và yêu cầu cuộn do focus.
    fn pointer_focus(&mut self, w: W) {
        self.pending_focus = None;
        if matches!(self.pending, Pending::Focus(_)) {
            self.pending = Pending::None;
        }
        self.focus = Some(w);
    }

    /// Nhấn nút chính tại `(x, y)` trong vùng nhìn.
    fn press(&mut self, x: f32, y: f32) {
        self.drag = None;
        self.capture_sv = false;
        let on_track = x >= SV_W - BAR_W && y >= 0.0 && y < self.frame.view;
        if on_track && let Some(thumb) = self.frame.thumb {
            // Thanh cuộn: thao tác trực tiếp huỷ mọi yêu cầu trước khi đổi focus và lấy điểm neo.
            self.pending = Pending::None;
            if self.frame.focusable {
                self.pointer_focus(W::Sv);
            }
            self.capture_sv = true;
            let max = self.frame.max;
            let (anchor_y, anchor_offset) = if y >= thumb.top && y < thumb.top + thumb.len {
                (y, self.stored.clamp(0.0, max))
            } else {
                let span = thumb.travel;
                let top = ((y - thumb.len / 2.0) - 0.0).clamp(0.0, span);
                let offset = top / span * max;
                let centre = 0.0 + top + thumb.len / 2.0;
                self.scroll_to(offset);
                (centre, offset)
            };
            self.drag = Some(Drag {
                anchor_y,
                anchor_offset,
                last_y: y,
                written: self.stored,
                geometry: self.geometry().expect("có con trượt"),
            });
            return;
        }
        // Hàng dưới con trỏ (phần thấy được), hoặc chính `ScrollView` nếu nó focus được.
        let hit_row = (x < 180.0)
            .then(|| {
                (0..self.frame.rows).find(|&i| {
                    let (y1, h) = Self::row_rect(i, self.frame.applied, self.frame.scale);
                    y >= y1.max(0.0) && y < (y1 + h).min(self.frame.view)
                })
            })
            .flatten();
        match hit_row {
            Some(i) => self.pointer_focus(W::Row(i)),
            None if self.frame.focusable => {
                self.pointer_focus(W::Sv);
                self.capture_sv = true;
            }
            None => {}
        }
    }

    fn release(&mut self) {
        self.drag = None;
        self.capture_sv = false;
    }

    fn pointer_moved(&mut self, y: f32) {
        let Some(mut drag) = self.drag else {
            return;
        };
        self.pending = Pending::None;
        let last_y = std::mem::replace(&mut drag.last_y, y);
        self.drag = Some(drag);
        let Some(current) = self.geometry() else {
            return;
        };
        let same = drag.geometry.track_len == current.track_len && drag.geometry.max == current.max;
        if !(same && self.stored == drag.written) {
            drag.anchor_y = last_y;
            drag.anchor_offset = self.stored.clamp(0.0, current.max);
            drag.geometry = current;
        }
        let g = drag.geometry;
        let target = drag.anchor_offset + (y - drag.anchor_y) / g.span * g.max;
        self.scroll_to(target);
        drag.written = self.stored;
        self.drag = Some(drag);
    }

    /// Con lăn `lines` dòng (dương: về đầu). `true` nếu `ScrollView` nhận.
    fn wheel(&mut self, lines: f32) -> bool {
        let change = -(lines * self.line);
        if change == 0.0 {
            return false;
        }
        let max = self.frame.max;
        let offset = self.stored.clamp(0.0, max);
        let can = if change > 0.0 {
            offset < max
        } else {
            offset > 0.0
        };
        if can {
            self.pending = Pending::None;
            self.scroll_to(offset + change);
        }
        can
    }

    fn scroll_key(&mut self, key: NamedKey) {
        let line = self.line.max(0.0);
        let page = (self.frame.view - line).max(line);
        let current = self.stored.clamp(0.0, self.frame.max);
        let target = match key {
            NamedKey::ArrowUp => current - line,
            NamedKey::ArrowDown => current + line,
            NamedKey::PageUp => current - page,
            NamedKey::PageDown => current + page,
            NamedKey::Home => 0.0,
            NamedKey::End => self.frame.max,
            _ => return,
        };
        self.pending = Pending::None;
        self.scroll_to(target);
    }

    fn key_pressed(&mut self, key: NamedKey) {
        let to_sv = self.focus == Some(W::Sv);
        if to_sv {
            self.scroll_key(key);
        }
        self.held = Some((key, to_sv));
    }

    fn key_repeated(&mut self) {
        if let Some((key, true)) = self.held {
            self.scroll_key(key);
        }
    }

    /// `UiCx::focus(r{i})`.
    fn focus_row(&mut self, i: usize) {
        let w = W::Row(i);
        if self.frame.order.contains(&w) {
            self.pending_focus = None;
            if self.focus != Some(w) {
                self.focus = Some(w);
                self.pending = Pending::Focus(w);
            }
        } else if i < self.frame.rows {
            self.pending_focus = None;
        } else {
            self.pending_focus = Some(i);
            self.pending = Pending::Focus(w);
        }
    }

    fn reveal(&mut self, i: usize) {
        self.pending = Pending::Explicit(i);
    }

    fn blur(&mut self) {
        self.pending_focus = None;
        if matches!(self.pending, Pending::Focus(_)) {
            self.pending = Pending::None;
        }
        self.focus = None;
    }
}

// ---------------------------------------------------------------------------------------------
// Bộ chạy thật
// ---------------------------------------------------------------------------------------------

struct Sim {
    app: UiApp<App>,
    host: FakeHost,
    /// Scope của lần `handle` gần nhất: `post` thuộc sự kiện đó.
    scope: Option<EventScope>,
}

impl Sim {
    fn new(app: App, scale: f32) -> Self {
        let mut sim = Self {
            app: UiApp::new(app),
            host: FakeHost::new(),
            scope: None,
        };
        sim.resize(scale);
        sim.frame();
        sim
    }

    fn handle(&mut self, event: PlatformEvent) {
        self.scope = Some(self.app.handle(event, &mut self.host));
    }

    fn frame(&mut self) {
        self.handle(PlatformEvent::RedrawRequested);
    }

    fn resize(&mut self, scale: f32) {
        self.handle(PlatformEvent::Resized {
            size: VIEWPORT,
            scale_factor: scale,
        });
    }

    fn mouse(&mut self, state: ButtonState, p: Point) {
        self.handle(PlatformEvent::PointerButton {
            button: PointerButton::Primary,
            state,
            position: p,
        });
    }

    // Không dựng `Modifiers` bằng literal (struct có thể mở rộng ở engine).
    #[allow(clippy::field_reassign_with_default)]
    fn key(&mut self, key: NamedKey, state: ButtonState, repeat: bool, shift: bool) {
        let mut modifiers = Modifiers::default();
        modifiers.shift = shift;
        self.handle(PlatformEvent::key(
            Key::Named(key),
            state,
            repeat,
            modifiers,
        ));
    }

    fn wheel(&mut self, lines: f32) {
        self.handle(PlatformEvent::Scroll {
            delta: ScrollDelta::Lines { x: 0.0, y: lines },
            position: WHEEL_AT,
        });
    }

    fn post(&mut self, msg: Msg) {
        let scope = self.scope.expect("`Sim::new` đã gửi `Resized`");
        self.app.post(scope, [msg], &mut self.host);
    }

    fn stored(&self) -> f32 {
        self.app
            .runtime()
            .scroll_offset(&sv())
            .expect("sv có trong runtime")
    }

    fn focused(&self) -> Option<W> {
        let id = self.app.runtime().focused()?;
        if *id == sv() {
            return Some(W::Sv);
        }
        if *id == after() {
            return Some(W::After);
        }
        let i = (0..200)
            .find(|&i| *id == row(i))
            .expect("widget focus là một hàng");
        Some(W::Row(i))
    }
}

/// Mọi so sánh của một bước; `framed`: bước vừa dựng khung.
fn check(sim: &Sim, model: &Model, framed: bool, ctx: &str) {
    assert_eq!(sim.stored(), model.stored, "{ctx}: độ lệch runtime");
    assert_eq!(sim.focused(), model.focus, "{ctx}: focus");
    assert_eq!(
        sim.app.runtime().capture().owner() == Some(&sv()),
        model.capture_sv,
        "{ctx}: chủ capture"
    );
    if !framed {
        return;
    }
    let info = sim
        .app
        .layout()
        .get(&sv())
        .and_then(|node| node.scroll)
        .expect("sv là ScrollView");
    assert_eq!(info.max_offset, model.frame.max, "{ctx}: độ lệch tối đa");
    assert_eq!(info.offset, model.frame.applied, "{ctx}: độ lệch đã áp");
    let actual = info.thumb.map(|t| (t.origin.y, t.size.height));
    let expected = model.frame.thumb.map(|t| (t.top, t.len));
    assert_eq!(actual, expected, "{ctx}: con trượt (đỉnh, chiều dài)");
    if let Some(thumb) = info.thumb {
        let travel_px = (info.track.size.height - thumb.size.height) * model.frame.scale;
        assert!(
            travel_px >= 1.0 - 1e-3,
            "{ctx}: con trượt đã vẽ còn ít nhất 1 px hành trình ({travel_px})"
        );
    }
}

/// Một chuỗi: `steps` bước ngẫu nhiên từ hạt `seed`.
fn run_sequence(seed: u64, steps: usize) {
    let mut rng = Rng(seed
        .wrapping_mul(0xA076_1D64_78BD_642F)
        .wrapping_add(0xE703_7ED1_A0B4_28DB));
    let rows = 1 + rng.below(30);
    let view_h = rng.pick(&VIEWS);
    let scale = rng.pick(&SCALES);
    let focusable = rng.below(2) == 0;
    let mut sim = Sim::new(
        App {
            rows,
            view_h,
            focusable,
            duplicate: false,
        },
        scale,
    );
    let mut model = Model::new(rows, view_h, scale, focusable);
    let mut trace: Vec<String> = vec![format!(
        "hạt {seed}: {rows} hàng, vùng nhìn {view_h}, scale {scale}, focusable {focusable}"
    )];
    check(&sim, &model, true, &trace.join(" | "));
    for _ in 0..steps {
        let mut framed = false;
        let what: String;
        match rng.below(40) {
            0..=3 => {
                let back = rng.below(3) == 0;
                what = if back { "Shift+Tab" } else { "Tab" }.to_owned();
                sim.key(NamedKey::Tab, ButtonState::Pressed, false, back);
                sim.key(NamedKey::Tab, ButtonState::Released, false, back);
                model.tab(back);
            }
            4..=6 => {
                let y = rng.below(model.frame.view.floor() as usize) as f32 + 0.3;
                what = format!("nhấn thanh cuộn y={y}");
                let p = Point::new(197.0, y);
                // Rê tới trước (như chuột thật): nếu lần kéo trước chưa nhả thì lần rê này còn kéo.
                sim.handle(PlatformEvent::PointerMoved { position: p });
                model.pointer_moved(p.y);
                sim.mouse(ButtonState::Pressed, p);
                model.press(p.x, p.y);
            }
            7..=9 => {
                let y = rng.below(240) as f32 - 60.0 + 0.3;
                let x = if rng.below(4) == 0 { 60.3 } else { 197.0 };
                what = format!("rê ({x}, {y})");
                sim.handle(PlatformEvent::PointerMoved {
                    position: Point::new(x, y),
                });
                model.pointer_moved(y);
            }
            10 | 11 => {
                what = "nhả".to_owned();
                sim.mouse(ButtonState::Released, Point::new(197.0, 0.3));
                model.release();
            }
            12..=14 => {
                let k = rng.below(7) as f32 - 3.0;
                what = format!("con lăn {k}");
                sim.wheel(k);
                model.wheel(k);
            }
            15..=18 => match model.held {
                Some((key, _)) if rng.below(3) != 0 => {
                    what = format!("lặp {key:?}");
                    sim.key(key, ButtonState::Pressed, true, false);
                    model.key_repeated();
                }
                Some((key, _)) => {
                    what = format!("nhả phím {key:?}");
                    sim.key(key, ButtonState::Released, false, false);
                    model.held = None;
                }
                None => {
                    let key = rng.pick(&SCROLL_KEYS);
                    what = format!("nhấn {key:?}");
                    sim.key(key, ButtonState::Pressed, false, false);
                    model.key_pressed(key);
                }
            },
            19 | 20 => {
                let i = rng.below(model.rows + 4);
                what = format!("scroll_into_view(r{i})");
                sim.post(Msg::Reveal(i));
                model.reveal(i);
            }
            21 | 22 => {
                let i = rng.below(model.rows + 4);
                what = format!("focus(r{i})");
                sim.post(Msg::FocusRow(i));
                model.focus_row(i);
            }
            23 => {
                what = "blur".to_owned();
                sim.post(Msg::Blur);
                model.blur();
            }
            24 | 25 => {
                let y = rng.below(model.frame.view.floor() as usize) as f32 + 0.3;
                what = format!("nhấp hàng y={y}");
                let p = Point::new(90.3, y);
                sim.handle(PlatformEvent::PointerMoved { position: p });
                model.pointer_moved(p.y);
                sim.mouse(ButtonState::Pressed, p);
                sim.mouse(ButtonState::Released, p);
                model.press(p.x, p.y);
                model.release();
            }
            26 => {
                let rows = 1 + rng.below(30);
                what = format!("{rows} hàng");
                sim.app.app_mut().rows = rows;
                model.rows = rows;
            }
            27 => {
                let view_h = rng.pick(&VIEWS);
                what = format!("vùng nhìn {view_h}");
                sim.app.app_mut().view_h = view_h;
                model.view_h = view_h;
            }
            28 => {
                let scale = rng.pick(&SCALES);
                what = format!("scale {scale}");
                sim.resize(scale);
                model.scale = scale;
            }
            29 => {
                let focusable = !model.focusable;
                what = format!("focusable {focusable}");
                sim.app.app_mut().focusable = focusable;
                model.focusable = focusable;
            }
            30..=38 => {
                what = "khung".to_owned();
                sim.frame();
                model.build_frame();
                framed = true;
            }
            _ => {
                what = "dựng lại lỗi, layout lại".to_owned();
                failed_rebuild_then_relayout(
                    &mut sim,
                    &mut model,
                    &format!("{} | {what}", trace.join(" | ")),
                );
                framed = true;
            }
        }
        trace.push(what);
        let ctx = trace.join(" | ");
        check(&sim, &model, framed, &ctx);
    }
}

/// Chuỗi con của r4 #4: dựng khung, `view` trùng khoá (dựng lại lỗi), con lăn (layout lại cây tốt cuối nếu
/// `ScrollView` nhận, không thì dựng lại và lỗi tiếp), rồi sửa `view`. `last_error` theo đúng lần dựng khung gần nhất.
fn failed_rebuild_then_relayout(sim: &mut Sim, model: &mut Model, ctx: &str) {
    sim.frame();
    model.build_frame();
    sim.app.app_mut().duplicate = true;
    sim.frame();
    assert!(sim.app.last_error().is_some(), "{ctx}: dựng lại lỗi");
    let lines = if model.stored < model.frame.max {
        -1.0
    } else {
        1.0
    };
    sim.wheel(lines);
    let consumed = model.wheel(lines);
    sim.frame();
    if consumed {
        model.build_frame();
        assert_eq!(
            sim.app.last_error(),
            None,
            "{ctx}: layout lại (cây tốt cuối) thành công thì không còn lỗi"
        );
    } else {
        assert!(
            sim.app.last_error().is_some(),
            "{ctx}: con lăn tới app, dựng lại vẫn lỗi"
        );
    }
    check(sim, model, true, ctx);
    sim.app.app_mut().duplicate = false;
    sim.frame();
    model.build_frame();
    assert_eq!(sim.app.last_error(), None, "{ctx}: sửa `view` thì hết lỗi");
}

#[test]
fn reference_model_of_the_scroll_arbiter_over_random_interleavings() {
    for seed in 0..2000 {
        run_sequence(seed, 30);
    }
}
