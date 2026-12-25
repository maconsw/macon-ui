//! Test mô hình tham chiếu ngẫu nhiên cho vòng đời canvas (U-CANVAS, thiết kế lại sau Codex canvas-r3).
//!
//! `Model` là bảng vòng đời ở `changes/U-CANVAS.md` (mục "Vòng đời canvas") viết thành dữ liệu thuần: mỗi canvas có một
//! **đời** (thế hệ do app tự đếm, gắn vào bộ nhận của nó khi `view` dựng canvas), và mô hình nói đời nào nhận
//! `CanvasEvent` nào, theo thứ tự nào. Chuỗi bước ngẫu nhiên (PRNG tự viết, hạt cố định) chạy trên `UiApp` thật với
//! `FakeHost`: nửa số chuỗi qua [`Harness`] (luôn bơm khung sau mỗi sự kiện), nửa kia gọi `UiApp::handle` trực tiếp và
//! **hoãn** ngẫu nhiên các khung đang xin, để sự kiện kế tiếp (ví dụ `ImePreedit`) tới trước `RedrawRequested` như
//! trên vòng lặp thật (Codex canvas-r3). Sau mỗi bước so: dãy sự kiện mỗi đời nhận, widget đang focus,
//! `click_count`, số hẹn giờ đang chờ (chuỗi nhấp còn mở hay không) và `last_error` (khi không còn khung chờ).
//!
//! Cây: nút `/@b`, rồi hai vỏ `/@w0`, `/@w1` (cỡ cố định) mỗi vỏ chứa (hoặc không) canvas `@c`. Vỏ đổi loại `Row` ⇄
//! `Column` (cùng hình học) đặt lại canvas bên trong mà canvas giữ id và loại. Cuối cột là canvas `/@bad` chỉ có
//! `cursor` (không bộ nhận, nên hover nó không phát thông điệp và không dựng lại `view`): nó trả clip quá sâu khi được
//! hover (lỗi vẽ, hết khi con trỏ rời; Codex canvas-r3). App: nút chuyển focus sang canvas `w0` bằng `UiCx::focus` trong `on_message`; khi
//! bật `redirect`, canvas `w0` nhận `FocusGained` thì app chuyển focus sang canvas `w1` (cũng trong `on_message`).
//!
//! Họ lỗi "thứ tự giữa đổi focus do `on_message` và việc giao sự kiện hiện tại" (Codex canvas-r5): `on_key` của phím `f`
//! (`g`) chuyển focus sang `w0` (`w1`) rồi trả `Continue`; `focus_chain` làm `FocusGained` của `w1` chuyển focus sang nút
//! (chuỗi `w0 → w1 → nút`); `bounce` (đếm lùi) làm `FocusGained` của `w1` chuyển focus về `w0` (vòng `w1 → w0 → w1`
//! khi bật cả `redirect`); `Msg::Focus` cho lô nhiều thông điệp lần lượt đổi focus (`UiApp::post`). Mô hình chạy phản
//! ứng của app với `FocusGained` **ngay** trong lần đồng bộ phát ra nó (hàng đợi settle theo chiều sâu), và phím được
//! định tuyến theo focus **sau** khi mọi phản ứng đó xong.
//!
//! Thứ tự **gọi bộ nhận** (Codex canvas-r6): bộ nhận và `on_message` cùng ghi vào một nhật ký chung (`World::trace`,
//! `Arc<Mutex<..>>`); sau mỗi bước, nhật ký phải xen kẽ đúng "bộ nhận gọi cho sự kiện X, rồi `on_message` của X" trước
//! khi bộ nhận nào được gọi lần nữa (cổng giao duy nhất, `UiApp::deliver_input`). Đường chuột có thêm nút phụ và cuộn
//! (tới canvas có bộ nhận đang giữ capture hoặc dưới con trỏ, không theo focus).
//!
//! Canvas của hai vỏ luôn `focusable(true)`; app gắn hoặc gỡ `on_event` của chúng giữa các khung (bước `Listen`, cùng
//! đời), và một phần chuỗi bắt đầu với canvas chưa có bộ nhận. Mô hình theo quy tắc **ghi sau khi giao** (Codex
//! canvas-r4): trạng thái đã báo và cỡ đã báo chỉ được ghi khi đã tới bộ nhận, nên bộ nhận gắn sau nhận `Resized` và
//! `FocusGained` của trạng thái hiện tại trước mọi phím.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use macon_ui::app::{EventScope, UiApp, UiCx, UiError};
use macon_ui::components::Element;
use macon_ui::engine::display_list::RectPrimitive;
use macon_ui::engine::display_list::{ClipGroup, ClipShape, DisplayList, MAX_CLIP_DEPTH};
use macon_ui::engine::geometry::{Color, Point, Rect, Size};
use macon_ui::engine::input::{
    ButtonState, CursorIcon, Key, Modifiers, NamedKey, PointerButton, ScrollDelta,
};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::WidgetId;
use macon_ui::layouts::{Insets, Length};
use macon_ui::runtime::{EventFlow, KeyPress, Ui};
use macon_ui::testing::{FakeHost, FiredTimer, Harness};
use macon_ui::widgets::canvas::{Canvas, CanvasEvent, CanvasPaint};

// ---------------------------------------------------------------------------------------------
// App thật
// ---------------------------------------------------------------------------------------------

const WRAP: [&str; 2] = ["w0", "w1"];
const VIEWPORT: Size = Size::new(300.0, 200.0);

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    /// Sự kiện tới bộ nhận của canvas `slot`, đời `generation`.
    Canvas(usize, u64, CanvasEvent),
    Button,
    /// App chuyển focus (`UiCx::focus`): 0 là nút, `1 + i` là canvas của vỏ `i` (bỏ qua nếu canvas đó không có).
    Focus(u8),
}

#[derive(Debug, Default)]
struct World {
    present: [bool; 2],
    /// Thế hệ (đời) của canvas mỗi vỏ: tăng khi app đặt lại canvas (vỏ đổi loại) hay thêm lại nó.
    generation: [u64; 2],
    row: [bool; 2],
    /// Canvas mỗi vỏ có bộ nhận (`on_event`) không; canvas luôn `focusable(true)`, nên gỡ bộ nhận không đổi focus,
    /// hover hay chuỗi nhấp, chỉ đổi việc sự kiện có tới ai (Codex canvas-r4).
    listening: [bool; 2],
    redirect: bool,
    /// `FocusGained` của `w1` chuyển focus sang nút (chuỗi `w0 → w1 → nút` khi bật cả `redirect`).
    focus_chain: bool,
    /// Còn bao nhiêu lần `FocusGained` của `w1` chuyển focus về `w0` (vòng; ưu tiên hơn `focus_chain`).
    bounce: u8,
    /// `view` trùng khoá (khung lỗi `Reconcile`).
    duplicate: bool,
    /// App đổi focus qua lại ở mỗi `FocusGained` (chỉ test giới hạn đồng bộ dùng).
    ping_pong: bool,
    log: Vec<(usize, u64, CanvasEvent)>,
    /// Nhật ký chung của bộ nhận (ghi lúc được gọi) và `on_message` (ghi khi bắt đầu): thứ tự gọi thật, không phải thứ
    /// tự thông điệp.
    trace: Trace,
}

/// Một lần gọi: bộ nhận của canvas `(vỏ, thế hệ)` với sự kiện, hay `on_message` của thông điệp nó trả.
#[derive(Debug, Clone, PartialEq)]
enum Call {
    Receiver(usize, u64, Ev),
    Update(usize, u64, Ev),
}

type Trace = Arc<Mutex<Vec<Call>>>;

fn record(trace: &Trace, call: Call) {
    trace.lock().expect("nhật ký").push(call);
}

impl World {
    fn new() -> Self {
        Self::listening([true, true])
    }

    fn listening(listening: [bool; 2]) -> Self {
        Self {
            present: [true, true],
            listening,
            ..Self::default()
        }
    }
}

fn bid() -> WidgetId {
    WidgetId::from_keys(["b"])
}

fn cid(slot: usize) -> WidgetId {
    WidgetId::from_keys([WRAP[slot], "c"])
}

fn nested(depth: usize, area: Rect) -> DisplayList {
    let mut list = DisplayList::new();
    list.push_rect(RectPrimitive::new(area, Color::new(0.0, 0.0, 0.0, 1.0)));
    for _ in 0..depth {
        let group = ClipGroup::new(ClipShape::Rect(area), list).expect("clip");
        list = DisplayList::new();
        list.push_clip(group);
    }
    list
}

fn canvas(slot: usize, generation: u64, listening: bool, trace: &Trace) -> Element<Msg> {
    let canvas = Canvas::new(|_| DisplayList::new()).focusable(true);
    let canvas = if listening {
        let trace = Arc::clone(trace);
        canvas.on_event(move |event| {
            record(&trace, Call::Receiver(slot, generation, norm(&event)));
            Some(Msg::Canvas(slot, generation, event))
        })
    } else {
        canvas
    };
    Element::canvas(canvas).with_key("c")
}

/// Canvas chỉ có hình con trỏ: là đích con trỏ (hover, nhấn, capture) nhưng không có bộ nhận, không tương tác, không
/// focus được. Vẽ lỗi khi được hover.
fn bad_canvas() -> Element<Msg> {
    let painter = |p: &CanvasPaint<'_>| {
        if p.hovered {
            nested(MAX_CLIP_DEPTH, p.rect)
        } else {
            DisplayList::new()
        }
    };
    Element::canvas(Canvas::new(painter).cursor(CursorIcon::Text))
        .with_key("bad")
        .width(Length::Fixed(100.0))
        .height(Length::Fixed(20.0))
}

impl Ui for World {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        if let Msg::Canvas(slot, generation, event) = msg {
            self.log.push((slot, generation, event));
        }
    }

    fn view(&self) -> Element<Msg> {
        let mut children = vec![Element::button("b", Msg::Button).with_key("b")];
        if self.duplicate {
            children.push(Element::label("trùng").with_key("b"));
        }
        for (slot, key) in WRAP.iter().enumerate() {
            let inner = if self.present[slot] {
                vec![canvas(
                    slot,
                    self.generation[slot],
                    self.listening[slot],
                    &self.trace,
                )]
            } else {
                Vec::new()
            };
            let wrapper = if self.row[slot] {
                Element::row(inner)
            } else {
                Element::column(inner)
            };
            children.push(
                wrapper
                    .with_key(*key)
                    .width(Length::Fixed(100.0))
                    .height(Length::Fixed(40.0)),
            );
        }
        children.push(bad_canvas());
        Element::column(children)
            .padding(Insets::all(10.0))
            .gap(10.0)
    }

    fn on_key(&mut self, key: &KeyPress, cx: &mut UiCx<'_>) -> EventFlow {
        // `f`/`g`: đổi focus trong `on_key` rồi để phím đi tiếp (Codex canvas-r5, chặn).
        if let (Key::Character(c), false) = (&key.key, key.repeat) {
            let slot = match c.as_str() {
                "f" => Some(0),
                "g" => Some(1),
                _ => None,
            };
            if let Some(slot) = slot.filter(|s| self.present[*s]) {
                cx.focus(&cid(slot));
            }
        }
        EventFlow::Continue
    }

    fn on_message(&mut self, msg: Msg, cx: &mut UiCx<'_>) {
        if let Msg::Canvas(slot, generation, event) = &msg {
            record(&self.trace, Call::Update(*slot, *generation, norm(event)));
        }
        match &msg {
            Msg::Button if self.present[0] => {
                cx.focus(&cid(0));
            }
            Msg::Focus(0) => {
                cx.focus(&bid());
            }
            Msg::Focus(n @ 1..=2) if self.present[usize::from(*n) - 1] => {
                cx.focus(&cid(usize::from(*n) - 1));
            }
            Msg::Canvas(0, _, CanvasEvent::FocusGained) if self.redirect && self.present[1] => {
                cx.focus(&cid(1));
            }
            Msg::Canvas(1, _, CanvasEvent::FocusGained) if self.bounce > 0 && self.present[0] => {
                self.bounce -= 1;
                cx.focus(&cid(0));
            }
            Msg::Canvas(1, _, CanvasEvent::FocusGained) if self.focus_chain => {
                cx.focus(&bid());
            }
            Msg::Canvas(slot, _, CanvasEvent::FocusGained) if self.ping_pong => {
                cx.focus(&cid(1 - slot));
            }
            _ => {}
        }
        self.update(msg);
    }
}

// ---------------------------------------------------------------------------------------------
// Mô hình (bảng vòng đời ở `changes/U-CANVAS.md`, dữ liệu thuần)
// ---------------------------------------------------------------------------------------------

/// Đích con trỏ / focus: nút, canvas của vỏ `i`, hoặc canvas `/@bad` (chỉ có hình con trỏ).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum T {
    B,
    C(usize),
    Bad,
}

/// Chỗ con trỏ: trên nút, trên vỏ `i` (có canvas hay không), trên `/@bad`, hoặc chỗ trống.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Region {
    B,
    C(usize),
    Bad,
    Out,
}

/// `CanvasEvent` rút gọn (toạ độ, cỡ và phím cụ thể đã có test riêng trong `tests/canvas.rs`).
#[derive(Debug, Clone, PartialEq)]
enum Ev {
    Moved,
    Button(ButtonState, u8),
    /// Nút phụ (`click_count` luôn 1).
    Secondary(ButtonState),
    Scroll,
    Left,
    CaptureLost,
    Key(ButtonState),
    Text,
    Preedit,
    ImeEnabled,
    FocusGained,
    FocusLost,
    Window(bool),
    Resized(u32),
    Other(String),
}

fn norm(event: &CanvasEvent) -> Ev {
    match event {
        CanvasEvent::PointerMoved { .. } => Ev::Moved,
        CanvasEvent::PointerButton {
            button: PointerButton::Primary,
            state,
            click_count,
            ..
        } => Ev::Button(*state, *click_count),
        CanvasEvent::PointerButton { state, .. } => Ev::Secondary(*state),
        CanvasEvent::Scroll { .. } => Ev::Scroll,
        CanvasEvent::PointerLeft => Ev::Left,
        CanvasEvent::CaptureLost => Ev::CaptureLost,
        CanvasEvent::Key { state, .. } => Ev::Key(*state),
        CanvasEvent::Text(_) => Ev::Text,
        CanvasEvent::ImePreedit { .. } => Ev::Preedit,
        CanvasEvent::ImeEnabled => Ev::ImeEnabled,
        CanvasEvent::FocusGained => Ev::FocusGained,
        CanvasEvent::FocusLost => Ev::FocusLost,
        CanvasEvent::WindowFocus(yes) => Ev::Window(*yes),
        CanvasEvent::Resized { scale_factor, .. } => Ev::Resized(scale_factor.to_bits()),
        other => Ev::Other(format!("{other:?}")),
    }
}

/// Dãy sự kiện theo từng đời `(vỏ, thế hệ)`.
type Lives = BTreeMap<(usize, u64), Vec<Ev>>;

fn group(log: &[(usize, u64, Ev)]) -> Lives {
    let mut lives = Lives::new();
    for (slot, generation, event) in log {
        lives
            .entry((*slot, *generation))
            .or_default()
            .push(event.clone());
    }
    lives
}

#[derive(Debug, Clone)]
struct Model {
    present: [bool; 2],
    generation: [u64; 2],
    /// Canvas mỗi vỏ có bộ nhận không (`World::listening`).
    listening: [bool; 2],
    pointer: Option<Region>,
    /// Đã `PointerLeft` và chưa có `PointerMoved` hay lần nhấn nút chính nào sau đó (ui#136).
    outside: bool,
    /// Trạng thái runtime (đích hover, widget focus, chủ capture).
    hover: Option<T>,
    focus: Option<T>,
    capture: Option<T>,
    /// Trạng thái **đã báo** (`Seen` của UI), ghi sau khi giao: chỉ canvas có bộ nhận lúc báo mới được ghi (`FocusGained`
    /// phải tới được bộ nhận); mất trạng thái thì luôn xoá (thông báo tới bộ nhận nếu lúc đó có).
    seen_capture: Option<T>,
    seen_hover: Option<T>,
    seen_focus: Option<T>,
    /// Chuỗi nhấp: đích, đời của đích (nút: 0), số đếm.
    chain: Option<(T, u64, u32)>,
    click_count: u32,
    scale: f32,
    /// Scale của `Resized` gần nhất đã **giao** cho mỗi canvas (đời hiện tại).
    last_scale: [Option<f32>; 2],
    redirect: bool,
    focus_chain: bool,
    bounce: u8,
    log: Vec<(usize, u64, Ev)>,
}

impl Model {
    fn new(listening: [bool; 2]) -> Self {
        let mut model = Self {
            present: [true, true],
            generation: [0, 0],
            listening,
            pointer: None,
            outside: false,
            hover: None,
            focus: None,
            capture: None,
            seen_capture: None,
            seen_hover: None,
            seen_focus: None,
            chain: None,
            click_count: 0,
            scale: 1.0,
            last_scale: [None, None],
            redirect: false,
            focus_chain: false,
            bounce: 0,
            log: Vec::new(),
        };
        model.resize_all();
        model
    }

    fn target(&self, region: Region) -> Option<T> {
        match region {
            Region::B => Some(T::B),
            Region::C(i) if self.present[i] => Some(T::C(i)),
            Region::Bad => Some(T::Bad),
            Region::C(_) | Region::Out => None,
        }
    }

    fn life(&self, t: T) -> u64 {
        match t {
            T::B | T::Bad => 0,
            T::C(i) => self.generation[i],
        }
    }

    /// `t` là canvas có bộ nhận (`/@bad` không có bộ nhận; nút không phải canvas).
    fn listens(&self, t: T) -> bool {
        matches!(t, T::C(i) if self.present[i] && self.listening[i])
    }

    /// Giao `event` cho `t`; `true` nếu đã giao (có bộ nhận).
    fn emit(&mut self, t: Option<T>, event: Ev) -> bool {
        match t {
            Some(T::C(i)) if self.listening[i] => {
                self.log.push((i, self.generation[i], event));
                true
            }
            _ => false,
        }
    }

    /// `canvas_transitions`: so trạng thái đã báo với runtime (theo thứ tự capture, hover, focus). Chỉ canvas mới
    /// được so (nút thì coi như không có gì); ghi sau khi giao. `FocusGained` đứng cuối lần đồng bộ, và `on_message` của
    /// nó chạy (cùng lần đồng bộ nó gây ra) trước mọi thông điệp hay sự kiện kế: hàng đợi settle theo chiều sâu.
    fn sync(&mut self) {
        let canvas = |t: Option<T>| t.filter(|t| matches!(t, T::C(_) | T::Bad));
        let want = canvas(self.capture);
        if self.seen_capture != want {
            let old = self.seen_capture.take();
            self.emit(old, Ev::CaptureLost);
            self.seen_capture = want.filter(|t| self.listens(*t));
        }
        let want = canvas(self.hover);
        if self.seen_hover != want {
            let old = self.seen_hover.take();
            self.emit(old, Ev::Left);
            self.seen_hover = want.filter(|t| self.listens(*t));
        }
        let want = canvas(self.focus);
        if self.seen_focus != want {
            let old = self.seen_focus.take();
            self.emit(old, Ev::FocusLost);
            if self.emit(want, Ev::FocusGained) {
                self.seen_focus = want;
                self.focus_gained(want);
            }
        }
    }

    /// `on_message` của `FocusGained` (đã giao cho `t`): phản ứng của app (`World::on_message`, cùng thứ tự ưu tiên),
    /// rồi đồng bộ ngay chuyển trạng thái nó gây ra.
    fn focus_gained(&mut self, t: Option<T>) {
        let next = match t {
            Some(T::C(0)) if self.redirect && self.present[1] => Some(T::C(1)),
            Some(T::C(1)) if self.bounce > 0 && self.present[0] => {
                self.bounce -= 1;
                Some(T::C(0))
            }
            Some(T::C(1)) if self.focus_chain => Some(T::B),
            _ => None,
        };
        if next.is_some() {
            self.focus = next;
            self.sync();
        }
    }

    /// Một thông điệp `Msg::Focus(n)` qua `on_message`, rồi đồng bộ ngay (trước thông điệp kế trong lô).
    fn focus_message(&mut self, n: u8) {
        let t = match n {
            0 => Some(T::B),
            n => Some(usize::from(n) - 1)
                .filter(|i| self.present[*i])
                .map(T::C),
        };
        if t.is_some() {
            self.focus = t;
            self.sync();
        }
    }

    /// Phím `f` (`slot` 0) hay `g` (`slot` 1): `on_key` chuyển focus sang canvas đó, UI settle (kể cả phản ứng của app
    /// với `FocusGained`), **rồi** phím được định tuyến theo focus lúc đó.
    fn focus_key(&mut self, slot: usize) {
        if self.present[slot] {
            self.focus = Some(T::C(slot));
            self.sync();
        }
        self.key();
    }

    /// `canvas_resized`: `Resized` cho canvas có bộ nhận mà scale khác lần đã giao; ghi sau khi giao.
    fn resize_all(&mut self) {
        for i in 0..2 {
            if self.present[i] && self.listening[i] && self.last_scale[i] != Some(self.scale) {
                self.last_scale[i] = Some(self.scale);
                self.log
                    .push((i, self.generation[i], Ev::Resized(self.scale.to_bits())));
            }
        }
    }

    fn moved(&mut self, region: Region) {
        let t = self.target(region);
        self.pointer = Some(region);
        self.outside = false;
        self.hover = t;
        self.sync();
        let to = match self.capture {
            Some(T::C(i)) => Some(T::C(i)),
            Some(T::B | T::Bad) => None,
            None => self.hover.filter(|h| matches!(h, T::C(_))),
        };
        self.emit(to, Ev::Moved);
    }

    /// Nút phụ hay cuộn: canvas có bộ nhận đang giữ capture; không có capture thì canvas có bộ nhận dưới con trỏ. Không
    /// đổi focus, capture hay chuỗi nhấp.
    fn listening_target(&self, region: Region) -> Option<T> {
        self.capture
            .or_else(|| self.target(region))
            .filter(|t| self.listens(*t))
    }

    /// Ghép U7 (r7, `dispatch::sync_pointer_position`): sự kiện có toạ độ (nút phụ, con lăn) ở vị trí **khác** vị trí đã
    /// lưu dời vị trí đó và đồng bộ hover như một lần rê tới đó, trước khi định tuyến; chuyển trạng thái (`PointerLeft`
    /// của canvas vừa thôi hover) được giao trước chính sự kiện.
    fn positioned(&mut self, region: Region) {
        if self.pointer != Some(region) {
            self.pointer = Some(region);
            self.hover = self.target(region);
            self.sync();
        }
    }

    fn secondary(&mut self, region: Region, state: ButtonState) {
        self.positioned(region);
        let t = self.listening_target(region);
        self.emit(t, Ev::Secondary(state));
    }

    fn scroll(&mut self, region: Region) {
        self.positioned(region);
        let t = self.listening_target(region);
        self.emit(t, Ev::Scroll);
    }

    fn left(&mut self) {
        self.pointer = None;
        self.outside = true;
        self.hover = None;
        self.sync();
    }

    fn press(&mut self, region: Region) {
        let t = self.target(region);
        self.pointer = Some(region);
        self.outside = false;
        let stale = self.capture.take();
        match t {
            // Không có đích, hoặc đích không tương tác (chỉ có hình con trỏ): cắt chuỗi nhấp.
            None | Some(T::Bad) => self.chain = None,
            Some(t) => {
                let life = self.life(t);
                let count = match self.chain {
                    Some((ct, cl, n)) if ct == t && cl == life => n + 1,
                    _ => 1,
                };
                self.chain = Some((t, life, count));
                self.click_count = count;
            }
        }
        self.capture = t;
        // Lần nhả trước bị mất và lần nhấn bắt lại đúng canvas đó: `CaptureLost` trước mọi thứ (canvas khác thì
        // `sync` báo, cũng trước mọi thứ).
        if stale.is_some() && stale == t && self.seen_capture == stale {
            self.seen_capture = None;
            self.emit(stale, Ev::CaptureLost);
        }
        self.hover = t;
        if matches!(t, Some(T::B | T::C(_))) {
            self.focus = t;
        }
        self.sync();
        if let Some(T::C(_)) = t {
            let count = u8::try_from(self.click_count).unwrap_or(u8::MAX);
            self.emit(t, Ev::Button(ButtonState::Pressed, count));
        }
    }

    fn release(&mut self, region: Region) {
        // Lần chạm bị huỷ: không áp vị trí nhả, không có lần nhả; `sync` báo `CaptureLost`.
        if self.outside {
            self.capture = None;
            self.chain = None;
            self.sync();
            return;
        }
        let t = self.target(region);
        self.pointer = Some(region);
        self.hover = t;
        let Some(owner) = self.capture.take() else {
            self.sync();
            return;
        };
        // Người dùng tự nhả: không có `CaptureLost`.
        if self.seen_capture == Some(owner) {
            self.seen_capture = None;
        }
        self.sync();
        if let T::C(_) = owner {
            let count = u8::try_from(self.click_count).unwrap_or(u8::MAX);
            self.emit(Some(owner), Ev::Button(ButtonState::Released, count));
        }
        if t == Some(owner) && owner == T::B && self.present[0] {
            self.focus = Some(T::C(0));
            self.sync();
        }
    }

    /// `canvas_window_focus`: theo trạng thái **đã báo**.
    fn window(&mut self, yes: bool) {
        if yes {
            self.emit(self.seen_focus, Ev::Window(true));
            return;
        }
        self.capture = None;
        self.chain = None;
        let lost = self.seen_capture.take();
        if lost.is_some() {
            self.emit(lost, Ev::CaptureLost);
            if self.seen_focus == lost {
                self.emit(lost, Ev::Window(false));
            }
        }
        if self.seen_focus != lost {
            self.emit(self.seen_focus, Ev::Window(false));
        }
    }

    /// Cổng `ready_for_keys`: phím, chữ, IME chỉ tới canvas đang focus mà đời của nó đã được ghi là đã nhận
    /// `FocusGained`.
    fn send_to_focused(&mut self, event: Ev) {
        if let Some(T::C(_)) = self.focus
            && self.seen_focus == self.focus
        {
            self.emit(self.focus, event);
        }
    }

    fn key(&mut self) {
        self.send_to_focused(Ev::Key(ButtonState::Pressed));
        self.send_to_focused(Ev::Key(ButtonState::Released));
    }

    fn tab(&mut self) {
        let order: Vec<T> = [
            Some(T::B),
            self.present[0].then_some(T::C(0)),
            self.present[1].then_some(T::C(1)),
        ]
        .into_iter()
        .flatten()
        .collect();
        let next = match self.focus.and_then(|f| order.iter().position(|o| *o == f)) {
            Some(p) => order[(p + 1) % order.len()],
            None => order[0],
        };
        self.focus = Some(next);
        self.sync();
    }

    /// Đời của canvas `i` kết thúc (`CanvasLife::retire`): trạng thái đã báo thành thông báo mất trạng thái tới bộ
    /// nhận của chính đời đó, chuỗi nhấp trên nó bị huỷ.
    fn end_life(&mut self, i: usize) {
        let c = Some(T::C(i));
        if self.seen_capture == c {
            self.emit(c, Ev::CaptureLost);
            self.seen_capture = None;
        }
        if self.seen_hover == c {
            self.emit(c, Ev::Left);
            self.seen_hover = None;
        }
        if self.seen_focus == c {
            self.emit(c, Ev::FocusLost);
            self.seen_focus = None;
        }
        for state in [&mut self.capture, &mut self.hover, &mut self.focus] {
            if *state == c {
                *state = None;
            }
        }
        if matches!(self.chain, Some((T::C(j), _, _)) if j == i) {
            self.chain = None;
        }
    }

    /// Đời mới của canvas `i`: `Resized` lần đầu (nếu có bộ nhận); con trỏ đang nằm trên nó thì nó được hover lặng lẽ.
    fn begin_life(&mut self, i: usize) {
        self.generation[i] += 1;
        self.last_scale[i] = None;
        self.resize_all();
        self.hover = self.pointer.and_then(|r| self.target(r));
        self.sync();
    }

    fn reset(&mut self, i: usize) {
        self.end_life(i);
        self.begin_life(i);
    }

    fn toggle(&mut self, i: usize) {
        if self.present[i] {
            self.end_life(i);
            self.present[i] = false;
            self.hover = self.pointer.and_then(|r| self.target(r));
            self.sync();
        } else {
            self.present[i] = true;
            self.begin_life(i);
        }
    }

    /// App gắn hoặc gỡ bộ nhận của canvas `i` (cùng đời) ở khung kế. Khung đó báo điều bộ nhận mới chưa được giao:
    /// `Resized` nếu scale khác lần đã giao (hoặc chưa giao lần nào), rồi trạng thái chưa ghi (`FocusGained` nếu đang
    /// focus); gỡ thì không báo gì, và trạng thái đã ghi giữ nguyên.
    fn listen(&mut self, i: usize) {
        self.listening[i] = !self.listening[i];
        self.resize_all();
        self.sync();
    }

    fn focused_id(&self) -> Option<WidgetId> {
        self.focus.map(|t| match t {
            T::B => bid(),
            T::C(i) => cid(i),
            T::Bad => WidgetId::from_keys(["bad"]),
        })
    }

    /// `last_error` sau khi mọi khung đã vẽ: lỗi vẽ đúng khi canvas `/@bad` đang được hover.
    fn paint_error(&self) -> bool {
        self.hover == Some(T::Bad)
    }
}

// ---------------------------------------------------------------------------------------------
// Bước ngẫu nhiên
// ---------------------------------------------------------------------------------------------

/// SplitMix64: PRNG tất định, không phụ thuộc crate ngoài.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

#[derive(Debug, Clone, Copy)]
enum Step {
    Move(Region),
    Press(Region),
    Release(Region),
    Click(Region),
    Leave,
    Advance,
    Reset(usize),
    Toggle(usize),
    /// Vỏ đổi loại trong một khung lỗi layout (viewport NaN), rồi khung hợp lệ: lần dựng lỗi không đổi runtime.
    BadLayoutReset(usize),
    /// Một khung trùng khoá (lỗi `Reconcile`), rồi khung tốt cùng cây cũ.
    BadReconcile,
    Redirect,
    Ime,
    Text,
    ImeOn,
    Key,
    Tab,
    Scale(bool),
    Window(bool),
    /// App gắn hoặc gỡ `on_event` của canvas một vỏ (cùng đời) ở khung kế (Codex canvas-r4).
    Listen(usize),
    /// Phím `f` (vỏ 0) hay `g` (vỏ 1): `on_key` đổi focus sang canvas đó rồi trả `Continue` (Codex canvas-r5).
    FocusKey(usize),
    /// Một lô `Msg::Focus` (2 hoặc 3 thông điệp) qua `UiApp::post` (Codex canvas-r5).
    Batch([u8; 3], usize),
    /// Bật/tắt chuỗi `FocusGained(w1) → nút`.
    Chain,
    /// Đặt `bounce = 1`: lần `FocusGained` kế của `w1` chuyển focus về `w0` (vòng).
    Bounce,
    /// Nhấn rồi nhả nút phụ tại chỗ đó (Codex canvas-r6, đường chuột).
    Secondary(Region),
    /// Cuộn tại chỗ đó (Codex canvas-r6, đường chuột).
    Scroll(Region),
}

fn region(rng: &mut Rng) -> Region {
    match rng.below(5) {
        0 => Region::B,
        1 => Region::C(0),
        2 => Region::C(1),
        3 => Region::Bad,
        _ => Region::Out,
    }
}

fn step(rng: &mut Rng) -> Step {
    let slot = usize::from(rng.below(2) == 1);
    match rng.below(120) {
        0..=9 => Step::Move(region(rng)),
        10..=17 => Step::Press(region(rng)),
        18..=25 => Step::Release(region(rng)),
        26..=35 => Step::Click(region(rng)),
        36..=38 => Step::Leave,
        39..=41 => Step::Advance,
        42..=48 => Step::Reset(slot),
        49..=53 => Step::Toggle(slot),
        54..=55 => Step::BadLayoutReset(slot),
        56 => Step::BadReconcile,
        57..=60 => Step::Redirect,
        61..=67 => Step::Ime,
        68..=70 => Step::Text,
        71..=72 => Step::ImeOn,
        73..=77 => Step::Key,
        78..=86 => Step::Tab,
        87..=90 => Step::Scale(rng.below(2) == 0),
        91..=95 => Step::Listen(slot),
        96..=99 => Step::Window(rng.below(3) != 0),
        100..=103 => Step::FocusKey(slot),
        104..=107 => {
            let mut targets = [0; 3];
            for t in &mut targets {
                *t = u8::try_from(rng.below(3)).expect("< 3");
            }
            Step::Batch(targets, 2 + usize::from(rng.below(2) == 1))
        }
        108..=109 => Step::Chain,
        110..=111 => Step::Bounce,
        112..=115 => Step::Secondary(region(rng)),
        _ => Step::Scroll(region(rng)),
    }
}

// ---------------------------------------------------------------------------------------------
// Bộ chạy: `Harness`, hoặc `UiApp::handle` trực tiếp với khung hoãn
// ---------------------------------------------------------------------------------------------

enum Backend {
    Harness(Box<Harness<World>>),
    Direct {
        app: Box<UiApp<World>>,
        host: Box<FakeHost>,
        /// Scope của lần `handle` gần nhất: `Run::post` thuộc sự kiện đó.
        scope: Option<EventScope>,
    },
}

struct Run {
    backend: Backend,
    rng: Rng,
    /// Còn khung đang xin chưa phát (chỉ ở `Direct`).
    pending: bool,
    points: [Point; 5],
}

fn center(r: Rect) -> Point {
    Point::new(
        r.origin.x + r.size.width / 2.0,
        r.origin.y + r.size.height / 2.0,
    )
}

impl Run {
    fn new(direct: bool, seed: u64, listening: [bool; 2]) -> Self {
        let world = World::listening(listening);
        let backend = if direct {
            Backend::Direct {
                app: Box::new(UiApp::new(world)),
                host: Box::new(FakeHost::new()),
                scope: None,
            }
        } else {
            Backend::Harness(Box::new(Harness::new(world, VIEWPORT)))
        };
        let mut run = Self {
            backend,
            rng: Rng(seed),
            pending: false,
            points: [Point::new(0.0, 0.0); 5],
        };
        if direct {
            // Như `Harness::new`: `Resized` đầu tiên rồi các khung nó xin.
            run.dispatch(PlatformEvent::Resized {
                size: VIEWPORT,
                scale_factor: 1.0,
            });
            run.drain();
        }
        let rect = |id: &WidgetId| {
            run.ui()
                .layout()
                .get(id)
                .map(|node| node.rect)
                .expect("có trong layout")
        };
        let points = [
            center(rect(&bid())),
            center(rect(&WidgetId::from_keys([WRAP[0]]))),
            center(rect(&WidgetId::from_keys([WRAP[1]]))),
            center(rect(&WidgetId::from_keys(["bad"]))),
            Point::new(VIEWPORT.width - 3.0, VIEWPORT.height - 3.0),
        ];
        assert_eq!(
            rect(&cid(0)),
            rect(&WidgetId::from_keys([WRAP[0]])),
            "tiền đề: canvas phủ kín vỏ"
        );
        run.points = points;
        run
    }

    fn ui(&self) -> &UiApp<World> {
        match &self.backend {
            Backend::Harness(h) => h.ui_app(),
            Backend::Direct { app, .. } => app,
        }
    }

    fn host(&self) -> &FakeHost {
        match &self.backend {
            Backend::Harness(h) => h.host(),
            Backend::Direct { host, .. } => host,
        }
    }

    fn app_mut(&mut self) -> &mut World {
        match &mut self.backend {
            Backend::Harness(h) => h.app_mut(),
            Backend::Direct { app, .. } => app.app_mut(),
        }
    }

    fn dispatch(&mut self, event: PlatformEvent) {
        match &mut self.backend {
            Backend::Harness(h) => {
                h.send(event);
            }
            Backend::Direct { app, host, scope } => {
                if event == PlatformEvent::RedrawRequested {
                    host.take_redraw_request();
                }
                *scope = Some(app.handle(event.clone(), host.as_mut()));
                host.end_event(&event);
                self.pending = true;
            }
        }
    }

    fn drain(&mut self) {
        if let Backend::Direct { app, host, scope } = &mut self.backend {
            for _ in 0..64 {
                if !host.take_redraw_request() {
                    self.pending = false;
                    return;
                }
                *scope = Some(app.handle(PlatformEvent::RedrawRequested, host.as_mut()));
                host.end_event(&PlatformEvent::RedrawRequested);
            }
            panic!("app xin khung mãi");
        }
    }

    /// Sự kiện input: `Direct` hoãn khung với xác suất 1/3 (sự kiện kế tiếp tới trước `RedrawRequested`).
    fn input(&mut self, event: PlatformEvent) {
        self.dispatch(event);
        if self.rng.below(3) != 0 {
            self.drain();
        }
    }

    /// `UiApp::post` một lô (như `input`: `Direct` hoãn khung với xác suất 1/3).
    fn post(&mut self, messages: Vec<Msg>) {
        match &mut self.backend {
            Backend::Harness(h) => {
                h.post(messages);
            }
            Backend::Direct { app, host, scope } => {
                let scope = scope.expect("`Run::new` đã gửi `Resized`");
                app.post(scope, messages, host.as_mut());
                self.pending = true;
            }
        }
        if self.rng.below(3) != 0 {
            self.drain();
        }
    }

    fn render(&mut self) {
        self.drain();
        self.dispatch(PlatformEvent::RedrawRequested);
        self.drain();
    }

    fn advance(&mut self, by: Duration) {
        self.drain();
        match &mut self.backend {
            Backend::Harness(h) => {
                h.advance(by);
            }
            Backend::Direct { host, .. } => {
                let fired = host.advance(by);
                for timer in fired {
                    let event = match timer {
                        FiredTimer::Notify(id) => PlatformEvent::Timer(id),
                        FiredTimer::Redraw(_) => PlatformEvent::RedrawRequested,
                        other => panic!("hẹn giờ lạ: {other:?}"),
                    };
                    self.dispatch(event);
                }
                self.drain();
            }
        }
    }

    fn point(&self, region: Region) -> Point {
        match region {
            Region::B => self.points[0],
            Region::C(i) => self.points[1 + i],
            Region::Bad => self.points[3],
            Region::Out => self.points[4],
        }
    }

    fn button(&mut self, state: ButtonState, region: Region) {
        let position = self.point(region);
        self.input(PlatformEvent::PointerButton {
            button: PointerButton::Primary,
            state,
            position,
        });
    }

    fn log(&self) -> Lives {
        let log: Vec<(usize, u64, Ev)> = self
            .ui()
            .app()
            .log
            .iter()
            .map(|(slot, generation, event)| (*slot, *generation, norm(event)))
            .collect();
        group(&log)
    }
}

/// Áp `step` lên cả app thật và mô hình.
fn apply(run: &mut Run, model: &mut Model, step: Step) {
    match step {
        Step::Move(r) => {
            let position = run.point(r);
            run.input(PlatformEvent::PointerMoved { position });
            model.moved(r);
        }
        Step::Press(r) => {
            run.button(ButtonState::Pressed, r);
            model.press(r);
        }
        Step::Release(r) => {
            run.button(ButtonState::Released, r);
            model.release(r);
        }
        Step::Click(r) => {
            apply(run, model, Step::Move(r));
            apply(run, model, Step::Press(r));
            apply(run, model, Step::Release(r));
        }
        Step::Leave => {
            run.input(PlatformEvent::PointerLeft);
            model.left();
        }
        Step::Advance => {
            run.advance(Duration::from_millis(600));
            model.chain = None;
        }
        Step::Reset(i) => {
            if model.present[i] {
                run.drain();
                let app = run.app_mut();
                app.row[i] = !app.row[i];
                app.generation[i] += 1;
                run.render();
                model.reset(i);
            }
        }
        Step::Toggle(i) => {
            run.drain();
            let app = run.app_mut();
            app.present[i] = !app.present[i];
            if app.present[i] {
                app.generation[i] += 1;
            }
            run.render();
            model.toggle(i);
        }
        Step::BadLayoutReset(i) => {
            if model.present[i] {
                run.drain();
                let before = run.log();
                let app = run.app_mut();
                app.row[i] = !app.row[i];
                app.generation[i] += 1;
                run.dispatch(PlatformEvent::Resized {
                    size: Size::new(f32::NAN, VIEWPORT.height),
                    scale_factor: model.scale,
                });
                run.drain();
                assert!(
                    matches!(run.ui().last_error(), Some(UiError::Layout(_))),
                    "khung lỗi layout: {:?}",
                    run.ui().last_error()
                );
                assert_eq!(run.log(), before, "khung lỗi không chốt gì");
                run.dispatch(PlatformEvent::Resized {
                    size: VIEWPORT,
                    scale_factor: model.scale,
                });
                run.drain();
                model.reset(i);
            }
        }
        Step::BadReconcile => {
            run.drain();
            let before = run.log();
            run.app_mut().duplicate = true;
            run.render();
            assert!(
                matches!(run.ui().last_error(), Some(UiError::Reconcile(_))),
                "khung trùng khoá: {:?}",
                run.ui().last_error()
            );
            assert_eq!(run.log(), before, "khung lỗi không chốt gì");
            run.app_mut().duplicate = false;
            run.render();
        }
        Step::Redirect => {
            run.drain();
            let app = run.app_mut();
            app.redirect = !app.redirect;
            model.redirect = !model.redirect;
            run.render();
        }
        Step::Ime => {
            run.input(PlatformEvent::ImePreedit {
                text: "à".into(),
                cursor: Some((0, 2)),
            });
            model.send_to_focused(Ev::Preedit);
        }
        Step::Text => {
            run.input(PlatformEvent::TextInput("x".into()));
            model.send_to_focused(Ev::Text);
        }
        Step::ImeOn => {
            run.input(PlatformEvent::ImeEnabled);
            model.send_to_focused(Ev::ImeEnabled);
        }
        Step::Key => {
            let a = Key::Character("a".into());
            for state in [ButtonState::Pressed, ButtonState::Released] {
                run.input(PlatformEvent::key(
                    a.clone(),
                    state,
                    false,
                    Modifiers::default(),
                ));
            }
            model.key();
        }
        Step::Tab => {
            for state in [ButtonState::Pressed, ButtonState::Released] {
                run.input(PlatformEvent::key(
                    Key::Named(NamedKey::Tab),
                    state,
                    false,
                    Modifiers::default(),
                ));
            }
            model.tab();
        }
        Step::Scale(two) => {
            let scale = if two { 2.0 } else { 1.0 };
            run.drain();
            run.dispatch(PlatformEvent::Resized {
                size: VIEWPORT,
                scale_factor: scale,
            });
            run.drain();
            model.scale = scale;
            model.resize_all();
        }
        Step::Window(yes) => {
            run.input(PlatformEvent::FocusChanged(yes));
            model.window(yes);
        }
        Step::Listen(i) => {
            run.drain();
            let app = run.app_mut();
            app.listening[i] = !app.listening[i];
            run.render();
            model.listen(i);
        }
        Step::FocusKey(i) => {
            let key = Key::Character(if i == 0 { "f" } else { "g" }.into());
            for state in [ButtonState::Pressed, ButtonState::Released] {
                run.input(PlatformEvent::key(
                    key.clone(),
                    state,
                    false,
                    Modifiers::default(),
                ));
            }
            model.focus_key(i);
        }
        Step::Batch(targets, len) => {
            run.post(targets[..len].iter().map(|n| Msg::Focus(*n)).collect());
            for n in &targets[..len] {
                model.focus_message(*n);
            }
        }
        Step::Chain => {
            run.drain();
            let app = run.app_mut();
            app.focus_chain = !app.focus_chain;
            model.focus_chain = !model.focus_chain;
            run.render();
        }
        Step::Bounce => {
            run.drain();
            run.app_mut().bounce = 1;
            model.bounce = 1;
            run.render();
        }
        Step::Secondary(r) => {
            let position = run.point(r);
            for state in [ButtonState::Pressed, ButtonState::Released] {
                run.input(PlatformEvent::PointerButton {
                    button: PointerButton::Secondary,
                    state,
                    position,
                });
                model.secondary(r, state);
            }
        }
        Step::Scroll(r) => {
            let position = run.point(r);
            run.input(PlatformEvent::Scroll {
                delta: ScrollDelta::Lines { x: 0.0, y: 1.0 },
                position,
            });
            model.scroll(r);
        }
    }
}

/// Bất biến của cổng giao (Codex canvas-r6): mỗi lần bộ nhận được gọi, `on_message` của thông điệp nó trả (bộ nhận của
/// `World` luôn trả thông điệp) chạy **ngay sau**, trước khi bộ nhận nào được gọi lần nữa. Trả lỗi ở chỗ lệch đầu tiên.
fn receivers_alternate_with_on_message(trace: &[Call]) -> Result<(), String> {
    let mut calls = trace.iter().enumerate();
    while let Some((i, call)) = calls.next() {
        let Call::Receiver(slot, generation, event) = call else {
            return Err(format!(
                "on_message không ngay sau bộ nhận của nó, ở #{i}: {:?}",
                &trace[i.saturating_sub(4)..trace.len().min(i + 4)]
            ));
        };
        let next = calls.next().map(|(_, c)| c);
        if next != Some(&Call::Update(*slot, *generation, event.clone())) {
            return Err(format!(
                "bộ nhận được gọi trước khi on_message của sự kiện trước chạy, ở #{i}: {:?}",
                &trace[i.saturating_sub(4)..trace.len().min(i + 4)]
            ));
        }
    }
    Ok(())
}

/// Bất biến của bảng thứ tự: đời canvas chỉ nhận phím, chữ và IME giữa `FocusGained` và `FocusLost` của chính nó.
fn keys_only_while_gained(lives: &Lives) -> Result<(), String> {
    for (life, events) in lives {
        let mut gained = false;
        for event in events {
            match event {
                Ev::FocusGained => gained = true,
                Ev::FocusLost => gained = false,
                Ev::Key(ButtonState::Pressed) | Ev::Text | Ev::Preedit | Ev::ImeEnabled
                    if !gained =>
                {
                    return Err(format!(
                        "đời {life:?} nhận {event:?} khi chưa có FocusGained: {events:?}"
                    ));
                }
                _ => {}
            }
        }
    }
    Ok(())
}

fn check(run: &Run, model: &Model, context: &dyn Fn() -> String) {
    let got = run.log();
    let want = group(&model.log);
    assert!(
        got == want,
        "dãy sự kiện mỗi đời khác mô hình\n  thật: {got:?}\n  mô hình: {want:?}\n{}",
        context()
    );
    if let Err(e) = keys_only_while_gained(&got) {
        panic!("{e}\n{}", context());
    }
    let trace = run.ui().app().trace.lock().expect("nhật ký").clone();
    if let Err(e) = receivers_alternate_with_on_message(&trace) {
        panic!("{e}\n{}", context());
    }
    let ui = run.ui();
    assert_eq!(
        ui.settle_error(),
        None,
        "không chuỗi nào chạm giới hạn settle\n{}",
        context()
    );
    assert_eq!(
        ui.runtime().focused().cloned(),
        model.focused_id(),
        "focus\n{}",
        context()
    );
    assert_eq!(
        ui.click_count(),
        model.click_count,
        "click_count\n{}",
        context()
    );
    assert_eq!(
        run.host().pending_timers(),
        usize::from(model.chain.is_some()),
        "hẹn giờ đang chờ (chuỗi nhấp còn mở?)\n{}",
        context()
    );
    if !run.pending {
        let paint = matches!(ui.last_error(), Some(UiError::Paint(_)));
        assert!(
            paint == model.paint_error() && (paint || ui.last_error().is_none()),
            "last_error {:?}, mô hình chờ lỗi vẽ: {}\n{}",
            ui.last_error(),
            model.paint_error(),
            context()
        );
    }
}

const SEQUENCES: u64 = 2400;
const STEPS: usize = 40;
const SEED: u64 = 0x5EED_CA2A_0003;

#[test]
fn random_sequences_match_the_lifecycle_model() {
    for n in 0..SEQUENCES {
        let seed = SEED.wrapping_add(n);
        let direct = n % 2 == 1;
        // Một phần chuỗi bắt đầu với canvas chưa có bộ nhận (focus được, cỡ đã cấp mà chưa giao; Codex canvas-r4).
        let listening = [n % 3 != 0, n % 5 != 0];
        let mut run = Run::new(direct, seed, listening);
        let mut model = Model::new(listening);
        let mut history: Vec<Step> = Vec::new();
        let context = |history: &[Step]| {
            format!("chuỗi {n} (hạt {seed:#x}, direct {direct}), các bước: {history:?}")
        };
        check(&run, &model, &|| context(&history));
        for _ in 0..STEPS {
            let s = step(&mut run.rng);
            history.push(s);
            apply(&mut run, &mut model, s);
            check(&run, &model, &|| context(&history));
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Các ca của Codex canvas-r3, tất định
// ---------------------------------------------------------------------------------------------

/// r3 (1): nhấn canvas, tổ tiên đổi loại (canvas giữ id và loại), nhấn canvas mới trước 500 ms: lần nhấn đầu của canvas
/// mới là lần 1, và hẹn giờ của chuỗi cũ đã bị huỷ.
#[test]
fn a_canvas_reset_by_an_ancestor_kind_change_starts_a_new_click_chain() {
    let mut run = Run::new(false, 1, [true, true]);
    let mut model = Model::new([true, true]);
    for s in [
        Step::Click(Region::C(0)),
        Step::Reset(0),
        Step::Press(Region::C(0)),
    ] {
        apply(&mut run, &mut model, s);
        check(&run, &model, &|| format!("{s:?}"));
    }
    let lives = run.log();
    assert_eq!(
        lives[&(0, 1)].iter().find(|e| matches!(e, Ev::Button(..))),
        Some(&Ev::Button(ButtonState::Pressed, 1)),
        "{lives:?}"
    );
    assert_eq!(run.ui().click_count(), 1);
}

/// r3 (2): `on_message` của `FocusGained` (canvas `w0`, báo ở cuối lần nhấn Tab) chuyển focus sang `w1`; `ImePreedit`
/// tới ngay sau lần nhấn đó, trước `RedrawRequested` và trước lần nhả Tab: `w1` nhận `FocusGained` trước `ImePreedit`,
/// ngay trong sự kiện nhấn Tab.
#[test]
fn ime_sent_before_the_next_frame_reaches_the_canvas_focused_by_on_message_after_focus_gained() {
    let mut app = UiApp::new(World {
        redirect: true,
        ..World::new()
    });
    let mut host = FakeHost::new();
    app.handle(
        PlatformEvent::Resized {
            size: VIEWPORT,
            scale_factor: 1.0,
        },
        &mut host,
    );
    app.handle(PlatformEvent::RedrawRequested, &mut host);
    app.app_mut().log.clear();
    let tab = |state| {
        PlatformEvent::key(
            Key::Named(NamedKey::Tab),
            state,
            false,
            Modifiers::default(),
        )
    };
    for event in [
        tab(ButtonState::Pressed),
        tab(ButtonState::Released),
        tab(ButtonState::Pressed),
    ] {
        app.handle(event, &mut host);
    }
    let log: Vec<(usize, CanvasEvent)> = app
        .app()
        .log
        .iter()
        .map(|(slot, _, e)| (*slot, e.clone()))
        .collect();
    assert_eq!(
        log,
        [
            (0, CanvasEvent::FocusGained),
            (0, CanvasEvent::FocusLost),
            (1, CanvasEvent::FocusGained),
        ],
        "chuyển trạng thái do on_message báo ngay, không đợi sự kiện kế"
    );
    assert!(host.take_redraw_request(), "tiền đề: khung còn chờ");
    app.handle(
        PlatformEvent::ImePreedit {
            text: "à".into(),
            cursor: None,
        },
        &mut host,
    );
    let last = app.app().log.last().cloned();
    assert_eq!(
        last.map(|(slot, _, e)| (slot, e)),
        Some((
            1,
            CanvasEvent::ImePreedit {
                text: "à".into(),
                cursor: None,
            }
        ))
    );
    app.handle(tab(ButtonState::Released), &mut host);
    assert_eq!(app.app().log.len(), 4, "lần nhả Tab không báo gì thêm");
}

/// r3 (3): canvas trả clip quá sâu khi được hover; con trỏ rời (khung không dựng lại `view`): khung hợp lệ xoá lỗi vẽ
/// cũ. Lỗi dựng khung giữ nguyên chừng nào còn vẽ cây dự phòng, kể cả khi cây đó vẽ lỗi.
#[test]
fn a_good_frame_clears_an_old_paint_error_and_a_build_error_stays_while_the_fallback_is_drawn() {
    let mut h = Harness::new(World::new(), VIEWPORT);
    let over = center(h.rect_of(&WidgetId::from_keys(["bad"])).expect("canvas"));
    h.hover(over);
    assert!(matches!(h.ui_app().last_error(), Some(UiError::Paint(_))));
    let views = h.view_count();
    h.hover(Point::new(VIEWPORT.width - 3.0, VIEWPORT.height - 3.0));
    assert_eq!(
        h.view_count(),
        views,
        "tiền đề: khung hover không dựng lại view"
    );
    assert!(
        h.ui_app().last_error().is_none(),
        "khung hợp lệ xoá lỗi vẽ cũ"
    );

    h.hover(over);
    h.app_mut().duplicate = true;
    h.render();
    assert!(
        matches!(h.ui_app().last_error(), Some(UiError::Reconcile(_))),
        "cây dự phòng vẽ lỗi: lỗi gốc vẫn là lỗi dựng khung"
    );
    h.hover(Point::new(VIEWPORT.width - 3.0, VIEWPORT.height - 3.0));
    assert!(matches!(
        h.ui_app().last_error(),
        Some(UiError::Reconcile(_))
    ));
    h.app_mut().duplicate = false;
    h.render();
    assert!(h.ui_app().last_error().is_none());
}

/// Giới hạn đồng bộ: app đổi focus qua lại ở mỗi `FocusGained`. Một sự kiện vẫn kết thúc, và IME tới ngay sau đó
/// chỉ tới canvas đã nhận `FocusGained` của nó (bất biến của bảng thứ tự).
#[test]
fn a_focus_ping_pong_is_bounded_and_keys_never_reach_a_canvas_before_its_focus_gained() {
    let mut app = UiApp::new(World {
        ping_pong: true,
        ..World::new()
    });
    let mut host = FakeHost::new();
    app.handle(
        PlatformEvent::Resized {
            size: VIEWPORT,
            scale_factor: 1.0,
        },
        &mut host,
    );
    app.handle(PlatformEvent::RedrawRequested, &mut host);
    app.app_mut().log.clear();
    for state in [ButtonState::Pressed, ButtonState::Released] {
        app.handle(
            PlatformEvent::key(
                Key::Named(NamedKey::Tab),
                state,
                false,
                Modifiers::default(),
            ),
            &mut host,
        );
    }
    app.handle(
        PlatformEvent::key(
            Key::Named(NamedKey::Tab),
            ButtonState::Pressed,
            false,
            Modifiers::default(),
        ),
        &mut host,
    );
    let gained = app
        .app()
        .log
        .iter()
        .filter(|(_, _, e)| *e == CanvasEvent::FocusGained)
        .count();
    assert!(gained >= 2, "app đã đổi focus qua lại: {gained}");
    // Lỗi rõ ràng thay vì treo: giới hạn tầng là 8, và vòng còn tiếp nên còn việc chưa báo.
    let error = app.settle_error().cloned();
    assert_eq!(error, Some(UiError::SettleLimit { limit: 8 }));
    assert!(
        error.is_some_and(|e| e.to_string().contains("8 levels")),
        "thông điệp lỗi nói rõ giới hạn"
    );
    for event in [
        PlatformEvent::ImePreedit {
            text: "à".into(),
            cursor: None,
        },
        PlatformEvent::TextInput("x".into()),
        PlatformEvent::key(
            Key::Character("a".into()),
            ButtonState::Pressed,
            false,
            Modifiers::default(),
        ),
    ] {
        app.handle(event, &mut host);
    }
    let log: Vec<(usize, u64, Ev)> = app
        .app()
        .log
        .iter()
        .map(|(slot, generation, e)| (*slot, *generation, norm(e)))
        .collect();
    keys_only_while_gained(&group(&log)).unwrap_or_else(|e| panic!("{e}"));
}

// ---------------------------------------------------------------------------------------------
// Bảng thứ tự của Codex canvas-r5 (`changes/U-CANVAS.md`, mục "Bảng thứ tự: sự kiện × nguồn đổi focus"), tất định
// ---------------------------------------------------------------------------------------------

/// Sự kiện được giao (hàng của bảng).
#[derive(Debug, Clone, Copy)]
enum Event {
    Key,
    Text,
    Ime,
    Pointer,
}

/// Nguồn đổi focus (cột của bảng). A, B, C là các đích theo thứ tự đổi.
#[derive(Debug, Clone, Copy)]
enum Source {
    /// `on_message` của `FocusGained` (A = `w0`) gọi `UiCx::focus` (B = `w1`).
    Redirect,
    /// Hai thông điệp liên tiếp trong một lô: focus A (`w0`) rồi B (`w1`).
    Batch,
    /// Chuỗi dài: A (`w0`) → B (`w1`) → C (nút), mỗi bước trong `on_message` của `FocusGained`.
    Chain,
    /// Vòng: A (`w1`) → B (`w0`) → A (`w1`), mỗi bước trong `on_message` của `FocusGained`.
    Loop,
}

/// Chạy một ô của bảng: đặt cờ của app theo `source`, gây đổi focus, rồi giao `event`. Lần đổi focus xảy ra **trong
/// cùng sự kiện** với lần giao khi sự kiện tự gây ra được (phím: `on_key`; con trỏ: lần nhấn focus canvas được nhấn),
/// còn lại (lô thông điệp; chữ và IME không tự đổi focus) ở lần `handle`/`post` ngay trước. Trả dãy sự kiện mỗi vỏ.
fn order_cell(event: Event, source: Source) -> [Vec<Ev>; 2] {
    let mut h = Harness::new(
        World {
            redirect: !matches!(source, Source::Batch),
            focus_chain: matches!(source, Source::Chain),
            bounce: u8::from(matches!(source, Source::Loop)),
            ..World::new()
        },
        VIEWPORT,
    );
    h.app_mut().log.clear();
    // Đích đầu tiên (A) mà sự kiện hay thông điệp đổi focus tới.
    let first = if matches!(source, Source::Loop) { 1 } else { 0 };
    let key = |c: &str, state| {
        PlatformEvent::key(Key::Character(c.into()), state, false, Modifiers::default())
    };
    let trigger = |h: &mut Harness<World>| match source {
        Source::Batch => {
            h.post([Msg::Focus(1), Msg::Focus(2)]);
        }
        _ => {
            h.post([Msg::Focus(u8::try_from(first + 1).expect("nhỏ"))]);
        }
    };
    match event {
        Event::Key => {
            let c = match (source, first) {
                (Source::Batch, _) => "a",
                (_, 0) => "f",
                _ => "g",
            };
            if matches!(source, Source::Batch) {
                trigger(&mut h);
            }
            h.send(key(c, ButtonState::Pressed));
            h.send(key(c, ButtonState::Released));
        }
        Event::Text => {
            trigger(&mut h);
            h.send(PlatformEvent::TextInput("x".into()));
        }
        Event::Ime => {
            trigger(&mut h);
            h.send(PlatformEvent::ImePreedit {
                text: "à".into(),
                cursor: None,
            });
        }
        Event::Pointer => {
            if matches!(source, Source::Batch) {
                trigger(&mut h);
            }
            let position = center(h.rect_of(&cid(first)).expect("canvas"));
            for state in [ButtonState::Pressed, ButtonState::Released] {
                h.send(PlatformEvent::PointerButton {
                    button: PointerButton::Primary,
                    state,
                    position,
                });
            }
        }
    }
    let mut out: [Vec<Ev>; 2] = [Vec::new(), Vec::new()];
    for (slot, _, e) in &h.ui_app().app().log {
        out[*slot].push(norm(e));
    }
    out
}

/// Mỗi ô của bảng thứ tự: ai nhận gì, theo thứ tự. Đột biến "giao trước khi settle" (đích phím chọn trước khi
/// `on_message` của `FocusGained` chạy) làm đỏ các ô phím; "đồng bộ theo lô" (đồng bộ sau cả lô thay vì sau mỗi
/// `on_message`) làm đỏ cột lô và các ô con trỏ.
#[test]
fn the_order_table_holds_for_every_event_and_focus_source() {
    use ButtonState::{Pressed, Released};
    use Ev::{Button, FocusGained as G, FocusLost as L};
    let keys = [Ev::Key(Pressed), Ev::Key(Released)];
    let click = [Button(Pressed, 1), Button(Released, 1)];
    let cat = |parts: &[&[Ev]]| parts.concat();
    // Chuyển trạng thái của từng cột (w0, w1) và đích cuối của focus: `Some(vỏ)` hay `None` (nút).
    let transitions = |source: Source| -> ([Vec<Ev>; 2], Option<usize>) {
        match source {
            Source::Redirect | Source::Batch => ([vec![G, L], vec![G]], Some(1)),
            Source::Chain => ([vec![G, L], vec![G, L]], None),
            Source::Loop => ([vec![G, L], vec![G, L, G]], Some(1)),
        }
    };
    for source in [Source::Redirect, Source::Batch, Source::Chain, Source::Loop] {
        for event in [Event::Key, Event::Text, Event::Ime, Event::Pointer] {
            let ([w0, w1], last) = transitions(source);
            let mut want = [w0, w1];
            match event {
                // Phím, chữ, IME: tới đích cuối (canvas) sau khi mọi chuyển trạng thái đã xong; đích cuối là nút thì
                // không canvas nào nhận.
                Event::Key | Event::Text | Event::Ime => {
                    if let Some(slot) = last {
                        let tail: &[Ev] = match event {
                            Event::Key => &keys,
                            Event::Text => &[Ev::Text],
                            _ => &[Ev::Preedit],
                        };
                        want[slot] = cat(&[&want[slot], tail]);
                    }
                }
                // Con trỏ: tới canvas được nhấn (chủ capture, theo vị trí, không theo focus), sau mọi chuyển trạng thái
                // mà lần nhấn gây ra (kể cả khi `on_message` đã chuyển focus đi nơi khác).
                Event::Pointer => match source {
                    Source::Batch => {
                        // Lô đã để focus ở w1; nhấn w0 chuyển focus về w0 (w0 nhận `FocusGained` lần nữa, w1 mất).
                        want = [cat(&[&want[0], &[G], &click]), cat(&[&want[1], &[L]])];
                    }
                    Source::Loop => want[1] = cat(&[&want[1], &click]),
                    Source::Redirect | Source::Chain => want[0] = cat(&[&want[0], &click]),
                },
            }
            let got = order_cell(event, source);
            assert_eq!(got, want, "ô ({event:?}, {source:?})");
        }
    }
}

/// Codex canvas-r5 (chặn), một ô của bảng viết tường minh: `on_key` focus A, `on_message(FocusGained(A))` focus B. Phím
/// hiện tại tới B (đích tính lúc giao), không tới A.
#[test]
fn a_key_goes_to_the_canvas_that_focus_gained_moved_focus_to() {
    let [w0, w1] = order_cell(Event::Key, Source::Redirect);
    assert_eq!(w0, [Ev::FocusGained, Ev::FocusLost], "A không nhận phím");
    assert_eq!(
        w1,
        [
            Ev::FocusGained,
            Ev::Key(ButtonState::Pressed),
            Ev::Key(ButtonState::Released)
        ],
        "B nhận phím sau FocusGained của nó"
    );
}

/// Codex canvas-r5 (nên sửa), viết tường minh: một lô hai thông điệp lần lượt focus A rồi B. A nhận `FocusGained` rồi
/// `FocusLost` (đồng bộ sau **mỗi** `on_message`), B nhận `FocusGained`.
#[test]
fn each_message_of_a_batch_reports_its_own_focus_change() {
    let mut h = Harness::new(World::new(), VIEWPORT);
    h.app_mut().log.clear();
    h.post([Msg::Focus(1), Msg::Focus(2)]);
    let log: Vec<(usize, Ev)> = h
        .ui_app()
        .app()
        .log
        .iter()
        .map(|(slot, _, e)| (*slot, norm(e)))
        .collect();
    assert_eq!(
        log,
        [
            (0, Ev::FocusGained),
            (0, Ev::FocusLost),
            (1, Ev::FocusGained)
        ]
    );
    assert_eq!(h.ui_app().settle_error(), None);
}

// ---------------------------------------------------------------------------------------------
// Các ca của Codex canvas-r4 (ghi sau khi giao), tất định
// ---------------------------------------------------------------------------------------------

/// Chạy `steps` trên app thật và mô hình (so sau mỗi bước); trả dãy sự kiện mỗi đời.
fn run_steps(listening: [bool; 2], steps: &[Step]) -> Lives {
    let mut run = Run::new(false, 1, listening);
    let mut model = Model::new(listening);
    for (n, s) in steps.iter().enumerate() {
        apply(&mut run, &mut model, *s);
        check(&run, &model, &|| format!("bước {n}: {s:?} trong {steps:?}"));
    }
    run.log()
}

/// r4 (chặn + nên sửa): canvas `focusable(true)` chưa có bộ nhận được cấp cỡ và nhận focus; app gắn bộ nhận khi canvas
/// vẫn focus và cỡ không đổi. Khung gắn báo `Resized` của cỡ hiện tại rồi `FocusGained`, và phím chỉ tới sau đó.
#[test]
fn a_receiver_attached_to_a_focused_canvas_hears_its_size_and_focus_before_any_key() {
    let lives = run_steps(
        [false, true],
        &[Step::Tab, Step::Tab, Step::Key, Step::Listen(0), Step::Key],
    );
    assert_eq!(
        lives.get(&(0, 0)).map(Vec::as_slice),
        Some(
            [
                Ev::Resized(1.0_f32.to_bits()),
                Ev::FocusGained,
                Ev::Key(ButtonState::Pressed),
                Ev::Key(ButtonState::Released),
            ]
            .as_slice()
        ),
        "{lives:?}"
    );
}

/// r4: gỡ rồi gắn lại bộ nhận khi không gì đổi thì không báo lại (trạng thái đã giao vẫn là đã giao); đổi scale trong
/// lúc gỡ thì khung gắn lại báo `Resized` của scale mới.
#[test]
fn reattaching_a_receiver_reports_only_what_changed_while_it_was_gone() {
    let lives = run_steps(
        [true, true],
        &[
            Step::Tab,
            Step::Tab,
            Step::Listen(0),
            Step::Listen(0),
            Step::Listen(0),
            Step::Scale(true),
            Step::Listen(0),
        ],
    );
    assert_eq!(
        lives.get(&(0, 0)).map(Vec::as_slice),
        Some(
            [
                Ev::Resized(1.0_f32.to_bits()),
                Ev::FocusGained,
                Ev::Resized(2.0_f32.to_bits()),
            ]
            .as_slice()
        ),
        "{lives:?}"
    );
}
