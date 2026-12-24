//! Test mô hình tham chiếu ngẫu nhiên của thanh tab (Codex tabs-r3, `changes/U-TABS.md` mục "Bảng trạng thái nhấn").
//!
//! Mô hình (`Model`) là máy trạng thái của bảng, viết riêng bằng dữ liệu thuần: nó không dùng `TabFrame`,
//! `dispatch` hay `UiApp`, chỉ dùng hình học công khai của [`TabStrip`] (`tab_rect`, `close_rect`, nút cuộn, `reveal`:
//! đã có test riêng) và layout (`rect`, `clip`) của thanh do `UiApp` thật tính (layout không phải đối tượng của test
//! này). Mỗi chuỗi sự kiện ngẫu nhiên (PRNG tự viết, hạt cố định) chạy song song trên `UiApp` thật với `FakeHost` (không
//! qua `Harness`, để `RedrawRequested` chỉ tới khi chuỗi chọn: con trỏ, nhấn, nhả có thể tới trước khung kế tiếp) và
//! trên mô hình; sau **mỗi** sự kiện so: danh sách thông điệp (`on_select`, `on_close`), danh sách sự kiện nút/cuộn tới
//! app, độ lệch cuộn (`WidgetState::scroll_offset`, gồm hiệu ứng của nút cuộn và con lăn); sau mỗi khung so thêm vùng
//! đã vẽ (thân tab, nút đóng đã vẽ, nút cuộn, tab hover, độ lệch đã kẹp) và số glyph ×, ◂, ▸ trong `DisplayList`.
//!
//! Sau khi gộp U7, `ScrollView` bọc thanh cuộn được thật (nội dung 36 dp, vùng nhìn `clip_h`). Như layout, độ lệch cuộn
//! của `ScrollView` và hình thanh cuộn của nó là **đầu vào** đọc từ `UiApp` thật (U7 có mô hình riêng,
//! `tests/scroll_intent_model.rs`); mô hình ở đây tự quyết phần giao nhau với thanh tab: con lăn thanh tab không dùng thì
//! đi lên `ScrollView` nếu nó còn cuộn được theo hướng đó (không thì tới app); dải thanh cuộn (khi có con trượt) che thanh
//! tab (không hover, nhấn, nhả, nút giữa, con lăn tab ở đó); độ lệch nào đổi (dải tab hay `ScrollView`) thì khung sau
//! layout lại (không dựng lại `view`): hình học mới, kiểm capture, đưa tab chọn vào dải.

use super::{NEXT_GLYPH_FALLBACK, PREV_GLYPH, Tab, TabBar, TabFrame, TabStrip};
use crate::app::{UiApp, UiCx};
use crate::components::Element;
use crate::engine::display_list::{DisplayList, Primitive};
use crate::engine::geometry::{Point, Rect, Size};
use crate::engine::input::{ButtonState, PointerButton, ScrollDelta};
use crate::engine::platform::PlatformEvent;
use crate::icons::Icon;
use crate::id::WidgetId;
use crate::layouts::Length;
use crate::runtime::{EventFlow, Ui};
use crate::testing::FakeHost;
use crate::themes::Theme;

/// Số chuỗi và số sự kiện mỗi chuỗi.
const SEQUENCES: u64 = 2000;
const STEPS: usize = 40;
/// Hạt cố định (chuỗi `i` dùng hạt suy ra từ nó): lần chạy nào cũng cùng các chuỗi.
const SEED: u64 = 0x7AB5_0003_D1CE_5EED;
const EPS: f32 = 1.0e-3;
const VIEW_H: f32 = 200.0;

/// xorshift64* (không thêm dependency).
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }

    fn pick<T: Copy>(&mut self, v: &[T]) -> T {
        v[self.below(v.len())]
    }

    fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Select(String),
    Close(String),
}

/// Tab có khoá tận cùng bằng `3` không đóng được (nút giữa đi tiếp cho app, không có nút ×).
fn closable(key: &str) -> bool {
    !key.ends_with('3')
}

/// Trạng thái của app thử (kịch bản, không phải đối tượng của test): dùng chung cho app thật và mô hình.
#[derive(Debug, Clone, PartialEq)]
struct Scene {
    keys: Vec<String>,
    selected: Option<String>,
    disabled: bool,
    /// Thanh có trong cây.
    present: bool,
    /// Tổ tiên `w` là `Row` (ngược lại `Column`): đổi là đổi loại tổ tiên tại cùng id, cả cây con bị reset.
    row: bool,
    /// Bề rộng cố định của thanh (`None`: `Fill`).
    bar_w: Option<f32>,
    /// `ScrollView` bọc thanh (cắt theo rect của nó): bề rộng (`None`: `Fill`) và chiều cao.
    clip_w: Option<f32>,
    clip_h: f32,
    /// Đếm để đặt khoá mới không trùng.
    fresh: usize,
}

impl Scene {
    fn random(rng: &mut Rng) -> Self {
        let n = rng.pick(&[3usize, 8, 30]);
        let keys: Vec<String> = (0..n).map(|i| format!("t{i}")).collect();
        let selected = match rng.below(10) {
            0..=4 => keys.last().cloned(),
            5..=7 => Some(keys[rng.below(n)].clone()),
            _ => None,
        };
        Self {
            keys,
            selected,
            disabled: rng.chance(8),
            present: true,
            row: rng.chance(50),
            bar_w: rng.pick(&[
                None,
                None,
                Some(600.0),
                Some(300.0),
                Some(150.0),
                Some(72.0),
                Some(60.0),
            ]),
            clip_w: rng.pick(&[None, None, Some(600.0), Some(450.0), Some(250.0)]),
            clip_h: rng.pick(&[36.0, 36.0, 36.0, 33.0, 30.0, 20.0, 6.0]),
            fresh: 0,
        }
    }

    fn apply(&mut self, msg: &Msg) {
        match msg {
            Msg::Select(key) => self.selected = Some(key.clone()),
            Msg::Close(key) => {
                self.keys.retain(|k| k != key);
                if self.selected.as_ref() == Some(key) {
                    self.selected = None;
                }
            }
        }
    }

    fn selected_index(&self) -> Option<usize> {
        let key = self.selected.as_ref()?;
        self.keys.iter().position(|k| k == key)
    }

    fn view(&self) -> Element<Msg> {
        let tabs = self
            .keys
            .iter()
            .map(|k| {
                let tab = Tab::new(k.as_str(), format!("Tab {k}"), Msg::Select(k.clone()));
                if closable(k) {
                    tab.closable(Msg::Close(k.clone()))
                } else {
                    tab
                }
            })
            .collect();
        let mut bar = TabBar::new(tabs);
        if let Some(key) = &self.selected {
            bar = bar.selected(key.as_str());
        }
        let mut el = Element::tab_bar(bar)
            .with_key("tabs")
            .disabled(self.disabled);
        if let Some(w) = self.bar_w {
            el = el.width(Length::Fixed(w));
        }
        let children = if self.present { vec![el] } else { Vec::new() };
        let sv = Element::scroll_view(children)
            .with_key("sv")
            .width(self.clip_w.map_or(Length::Fill(1.0), Length::Fixed))
            .height(Length::Fixed(self.clip_h));
        let w = if self.row {
            Element::row(vec![sv])
        } else {
            Element::column(vec![sv])
        };
        Element::column(vec![w.with_key("w")])
    }

    /// Một thay đổi ngẫu nhiên của app giữa hai khung.
    fn mutate(&mut self, rng: &mut Rng) {
        match rng.below(12) {
            0..=2 => {
                self.keys.insert(0, format!("n{}", self.fresh));
                self.fresh += 1;
            }
            3 | 4 if !self.keys.is_empty() => {
                let i = rng.below(self.keys.len());
                self.keys.remove(i);
            }
            5..=7 => {
                self.selected = if self.keys.is_empty() || rng.chance(15) {
                    Some("khong-co".to_owned())
                } else {
                    Some(self.keys[rng.below(self.keys.len())].clone())
                };
            }
            8 => self.disabled = !self.disabled,
            9 => self.present = !self.present,
            10 => self.row = !self.row,
            _ => {
                self.bar_w = rng.pick(&[
                    None,
                    Some(600.0),
                    Some(300.0),
                    Some(150.0),
                    Some(72.0),
                    Some(60.0),
                ]);
                self.clip_w = rng.pick(&[None, Some(600.0), Some(450.0), Some(250.0)]);
                self.clip_h = rng.pick(&[36.0, 36.0, 33.0, 30.0, 20.0, 6.0]);
            }
        }
    }
}

fn bar_id() -> WidgetId {
    WidgetId::from_keys(["w", "sv", "tabs"])
}

fn sv_id() -> WidgetId {
    WidgetId::from_keys(["w", "sv"])
}

/// App thử: ghi thông điệp và các sự kiện nút/cuộn tới app.
struct TestApp {
    scene: Scene,
    msgs: Vec<Msg>,
    forwarded: Vec<String>,
}

impl Ui for TestApp {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        self.scene.apply(&msg);
        self.msgs.push(msg);
    }

    fn view(&self) -> Element<Msg> {
        self.scene.view()
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, _cx: &mut UiCx<'_>) -> EventFlow {
        match event {
            PlatformEvent::PointerButton { button, state, .. } => {
                self.forwarded.push(format!("{button:?}:{state:?}"));
            }
            PlatformEvent::Scroll { .. } => self.forwarded.push("scroll".to_owned()),
            _ => {}
        }
        EventFlow::Continue
    }
}

/// `UiApp` thật trên `FakeHost`: mỗi sự kiện đi thẳng vào `handle`; yêu cầu vẽ bị bỏ (chuỗi tự chọn lúc vẽ).
struct Real {
    ui: UiApp<TestApp>,
    host: FakeHost,
    list: Option<DisplayList>,
}

impl Real {
    fn new(scene: Scene) -> Self {
        let mut real = Self {
            ui: UiApp::new(TestApp {
                scene,
                msgs: Vec::new(),
                forwarded: Vec::new(),
            }),
            host: FakeHost::new(),
            list: None,
        };
        real.send(PlatformEvent::Resized {
            size: Size::new(600.0, VIEW_H),
            scale_factor: 1.0,
        });
        real
    }

    fn send(&mut self, event: PlatformEvent) {
        self.ui.handle(event.clone(), &mut self.host);
        if let Some(list) = self.host.end_event(&event) {
            self.list = Some(list);
        }
        self.host.take_redraw_request();
    }

    fn geometry(&self) -> Option<Geometry> {
        let window = self.ui.layout().nodes().first()?.rect;
        self.ui.layout().get(&bar_id()).map(|n| Geometry {
            rect: n.rect,
            clip: n.clip.unwrap_or(n.rect),
            window,
        })
    }

    fn scroll(&self) -> Option<f32> {
        self.ui.runtime().state(&bar_id()).map(|s| s.scroll_offset)
    }

    /// Layout của `ScrollView` bọc thanh (đầu vào, như `geometry`).
    fn sv(&self) -> Option<SvGeometry> {
        let window = self.ui.layout().nodes().first()?.rect;
        self.ui.layout().get(&sv_id()).map(|n| SvGeometry {
            rect: n.rect,
            // Như `Geometry::window`: hit-test của chỉ mục input cắt mọi widget theo cửa sổ (U-OVERLAY, overlay-r3).
            clip: Some(n.clip.map_or(window, |c| inter(c, window))),
            track: n.scroll.map_or(Rect::default(), |s| s.track),
            thumb: n.scroll.is_some_and(|s| s.thumb.is_some()),
            max: n.scroll.map_or(0.0, |s| s.max_offset),
        })
    }

    /// Độ lệch cuộn mà runtime giữ cho `ScrollView` (đầu vào).
    fn sv_offset(&self) -> Option<f32> {
        self.ui.runtime().scroll_offset(&sv_id())
    }
}

// ---------------------------------------------------------------------------------------------
// Mô hình
// ---------------------------------------------------------------------------------------------

/// Layout của thanh trong cây đã dựng.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Geometry {
    rect: Rect,
    clip: Rect,
    /// Cửa sổ (rect của gốc). Hit-test của chỉ mục input cắt mọi widget theo cửa sổ (U-OVERLAY, overlay-r3); khung đã
    /// vẽ thì không (clip của layout).
    window: Rect,
}

/// Layout của `ScrollView` bọc thanh trong cây đã dựng (U7).
#[derive(Debug, Clone, Copy, PartialEq)]
struct SvGeometry {
    /// Hộp và clip (hit-test của chỉ mục: trong `rect` và trong `clip` nếu có). `clip` đã giao cửa sổ, như clip của
    /// chỉ mục input (U-OVERLAY).
    rect: Rect,
    clip: Option<Rect>,
    /// Dải thanh cuộn (sát mép phải) và có con trượt không: có thì dải nhận nút chính và che thanh tab.
    track: Rect,
    thumb: bool,
    max: f32,
}

impl SvGeometry {
    fn contains(&self, p: Point) -> bool {
        self.rect.contains(p) && self.clip.is_none_or(|c| c.contains(p))
    }
}

fn inter(a: Rect, b: Rect) -> Rect {
    let x0 = a.origin.x.max(b.origin.x);
    let y0 = a.origin.y.max(b.origin.y);
    let x1 = (a.origin.x + a.size.width).min(b.origin.x + b.size.width);
    let y1 = (a.origin.y + a.size.height).min(b.origin.y + b.size.height);
    Rect::new(
        Point::new(x0, y0),
        Size::new((x1 - x0).max(0.0), (y1 - y0).max(0.0)),
    )
}

fn area(r: Rect) -> bool {
    r.size.width > 0.0 && r.size.height > 0.0
}

/// `a` nằm trọn trong `b`, cả hai chiều.
fn within(a: Rect, b: Rect) -> bool {
    a.origin.x >= b.origin.x - EPS
        && a.origin.y >= b.origin.y - EPS
        && a.origin.x + a.size.width <= b.origin.x + b.size.width + EPS
        && a.origin.y + a.size.height <= b.origin.y + b.size.height + EPS
}

fn centre(r: Rect) -> Point {
    Point::new(
        r.origin.x + r.size.width / 2.0,
        r.origin.y + r.size.height / 2.0,
    )
}

fn strip_of(scene: &Scene, g: Geometry, raw: f32) -> TabStrip {
    TabStrip::compute(
        g.rect,
        scene.keys.len(),
        96.0,
        220.0,
        raw,
        &Theme::light(),
        1.0,
    )
}

/// Đích của lần nhấn: loại vùng và khoá.
#[derive(Debug, Clone, PartialEq)]
enum Target {
    Tab(String),
    Close(String),
    Prev,
    Next,
}

#[derive(Debug, Clone, PartialEq)]
enum Slot {
    Idle,
    Armed(Target),
    Cancelled,
}

#[derive(Debug, Clone, PartialEq)]
struct ModelTab {
    index: usize,
    key: String,
    body: Rect,
    close: Option<Rect>,
    closable: bool,
}

/// Khung đã vẽ theo mô hình.
#[derive(Debug, Clone)]
struct ModelFrame {
    strip: TabStrip,
    scroll_input: f32,
    tabs: Vec<ModelTab>,
    prev: Option<Rect>,
    next: Option<Rect>,
    hovered: Option<usize>,
    selected: Option<usize>,
    selected_key: Option<String>,
    revealed: bool,
}

impl ModelFrame {
    /// Bảng, mục "vùng đã vẽ": thân = tab ∩ dải ∩ clip; × hiện ⇔ đóng được, (chọn hoặc hover), × ⊆ thân (r4);
    /// nút cuộn hiện ⇔ có nút, dùng được, nút ⊆ clip.
    fn new(scene: &Scene, g: Geometry, raw: f32, hovered: Option<usize>) -> Self {
        let strip = strip_of(scene, g, raw);
        let clip = inter(g.clip, g.rect);
        let view = inter(strip.strip_rect(), clip);
        let selected = scene.selected_index();
        let tabs = scene
            .keys
            .iter()
            .enumerate()
            .filter_map(|(index, key)| {
                let body = inter(strip.tab_rect(index), view);
                if !area(body) {
                    return None;
                }
                let close = strip.close_rect(index);
                let shown = closable(key)
                    && (selected == Some(index) || hovered == Some(index))
                    && area(close)
                    && within(close, body);
                Some(ModelTab {
                    index,
                    key: key.clone(),
                    body,
                    close: shown.then(|| inter(close, body)),
                    closable: closable(key),
                })
            })
            .collect();
        let button = |r: Rect, usable: bool| {
            (strip.has_scroll_buttons() && usable && area(r) && within(r, clip)).then_some(r)
        };
        let prev = button(strip.prev_button(), strip.can_scroll_prev());
        let next = button(strip.next_button(), strip.can_scroll_next());
        let revealed = selected.is_some_and(|s| (strip.reveal(s) - strip.scroll()).abs() <= EPS);
        Self {
            scroll_input: raw,
            tabs,
            prev,
            next,
            hovered,
            selected,
            selected_key: selected.map(|s| scene.keys[s].clone()),
            revealed,
            strip,
        }
    }

    fn body_at(&self, p: Point) -> Option<&ModelTab> {
        self.tabs.iter().find(|t| t.body.contains(p))
    }

    fn target_at(&self, p: Point) -> Option<Target> {
        if self.prev.is_some_and(|r| r.contains(p)) {
            return Some(Target::Prev);
        }
        if self.next.is_some_and(|r| r.contains(p)) {
            return Some(Target::Next);
        }
        if let Some(t) = self
            .tabs
            .iter()
            .find(|t| t.close.is_some_and(|c| c.contains(p)))
        {
            return Some(Target::Close(t.key.clone()));
        }
        self.body_at(p).map(|t| Target::Tab(t.key.clone()))
    }

    fn has(&self, target: &Target) -> bool {
        match target {
            Target::Tab(k) => self.tabs.iter().any(|t| t.key == *k),
            Target::Close(k) => self.tabs.iter().any(|t| t.key == *k && t.close.is_some()),
            Target::Prev => self.prev.is_some(),
            Target::Next => self.next.is_some(),
        }
    }

    /// Vùng cùng loại, cùng khoá chứa `p`.
    fn release_at(&self, target: &Target, p: Point) -> bool {
        match target {
            Target::Tab(k) => self.tabs.iter().any(|t| t.key == *k && t.body.contains(p)),
            Target::Close(k) => self
                .tabs
                .iter()
                .any(|t| t.key == *k && t.close.is_some_and(|c| c.contains(p))),
            Target::Prev => self.prev.is_some_and(|r| r.contains(p)),
            Target::Next => self.next.is_some_and(|r| r.contains(p)),
        }
    }
}

/// `TabBar::wheel`/nút cuộn theo bảng: kẹp vào `[0, max]` theo hướng, `None` nếu không đổi.
fn step_to(strip: &TabStrip, current: f32, wanted: f64) -> Option<f32> {
    let max = strip.max_scroll();
    let next = if wanted.is_nan() || wanted <= 0.0 {
        0.0
    } else if wanted >= f64::from(max) {
        max
    } else {
        wanted as f32
    };
    ((next - current).abs() > EPS).then_some(next)
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Btn {
    Primary,
    Middle,
}

struct Model {
    /// Trạng thái app hiện tại.
    scene: Scene,
    /// Cây của lần dựng cuối và layout của thanh trong đó.
    built: Option<Scene>,
    geometry: Option<Geometry>,
    /// Layout của `ScrollView` bọc thanh ở lần layout cuối.
    sv: Option<SvGeometry>,
    /// Một độ lệch cuộn (dải tab hay `ScrollView`) đã đổi từ lần layout cuối: khung sau layout lại (U7).
    relayout: bool,
    /// `scroll_offset` của state thanh.
    raw: f32,
    pointer: Option<Point>,
    /// Đã `PointerLeft` và chưa có `PointerMoved` hay lần nhấn nút chính nào sau đó (ui#136).
    outside: bool,
    /// Thanh giữ pointer capture.
    captured: bool,
    primary: Slot,
    middle: Slot,
    /// Khung đã vẽ cuối.
    frame: Option<ModelFrame>,
    /// Có gì tới app (thông điệp, sự kiện chuyển tiếp, sửa app) kể từ lần dựng trước: lần vẽ sau dựng lại.
    dirty: bool,
    msgs: Vec<Msg>,
    forwarded: Vec<String>,
    /// Độ phủ của phần giao với U7: số lần con lăn đi lên `ScrollView`, số lần nhấn/con lăn bị thanh cuộn che.
    sv_wheels: usize,
    covered_hits: usize,
}

impl Model {
    fn new(scene: Scene) -> Self {
        Self {
            scene,
            built: None,
            geometry: None,
            sv: None,
            relayout: false,
            raw: 0.0,
            pointer: None,
            outside: false,
            captured: false,
            primary: Slot::Idle,
            middle: Slot::Idle,
            frame: None,
            dirty: true,
            msgs: Vec::new(),
            forwarded: Vec::new(),
            sv_wheels: 0,
            covered_hits: 0,
        }
    }

    fn present(&self) -> bool {
        self.built.as_ref().is_some_and(|b| b.present)
    }

    /// Phần được vẽ của thanh trong cây đã dựng: `rect ∩ clip` của layout (`None`: không có trong cây hay rỗng).
    fn painted(&self) -> Option<Rect> {
        let g = self.geometry.filter(|_| self.present())?;
        Some(inter(g.rect, g.clip)).filter(|r| area(*r))
    }

    /// Phần thấy được của thanh theo chỉ mục input: phần được vẽ giao cửa sổ (`None`: vùng rỗng, không bấm được).
    fn visible(&self) -> Option<Rect> {
        let g = self.geometry?;
        self.painted()
            .map(|r| inter(r, g.window))
            .filter(|r| area(*r))
    }

    /// `p` nằm trên dải thanh cuộn (có con trượt) của `ScrollView`: thanh cuộn vẽ đè nên che thanh tab.
    fn covered(&self, p: Point) -> bool {
        self.sv
            .is_some_and(|sv| sv.thumb && sv.contains(p) && sv.track.contains(p))
    }

    /// Ghi độ lệch của dải tab; đổi (từng bit) thì khung sau layout lại.
    fn set_raw(&mut self, next: f32) {
        if next.to_bits() != self.raw.to_bits() {
            self.relayout = true;
        }
        self.raw = next;
    }

    /// Hit-test của chỉ mục: thanh dưới `p`, không bị vô hiệu và không bị thanh cuộn che (vùng tab).
    fn bar_at(&self, p: Point) -> bool {
        !self.covered(p) && self.bar_at_raw(p)
    }

    /// Hit-test của chỉ mục: thanh dưới `p` và không bị vô hiệu.
    fn bar_at_raw(&self, p: Point) -> bool {
        self.built.as_ref().is_some_and(|b| !b.disabled)
            && self.visible().is_some_and(|r| r.contains(p))
    }

    fn slot(&mut self, b: Btn) -> &mut Slot {
        match b {
            Btn::Primary => &mut self.primary,
            Btn::Middle => &mut self.middle,
        }
    }

    fn cancel(&mut self, b: Btn) {
        let slot = self.slot(b);
        if matches!(slot, Slot::Armed(_)) {
            *slot = Slot::Cancelled;
        }
    }

    fn emit(&mut self, msg: Msg) {
        self.scene.apply(&msg);
        self.msgs.push(msg);
        self.dirty = true;
    }

    fn forward(&mut self, what: &str) {
        self.forwarded.push(what.to_owned());
        self.dirty = true;
    }

    fn press(&mut self, button: PointerButton, p: Point) {
        self.covered_hits += usize::from(self.covered(p) && self.bar_at_raw(p));
        match button {
            PointerButton::Primary => {
                self.captured = false;
                self.cancel(Btn::Middle);
                let hit = self.bar_at(p);
                let target = self
                    .frame
                    .as_ref()
                    .filter(|_| hit)
                    .and_then(|f| f.target_at(p));
                self.primary = target.map_or(Slot::Idle, Slot::Armed);
                self.captured = hit;
            }
            PointerButton::Middle => {
                self.cancel(Btn::Primary);
                let key = self
                    .frame
                    .as_ref()
                    .filter(|_| self.bar_at(p))
                    .and_then(|f| f.body_at(p))
                    .filter(|t| t.closable)
                    .map(|t| t.key.clone());
                match key {
                    Some(k) => self.middle = Slot::Armed(Target::Tab(k)),
                    None => {
                        self.middle = Slot::Idle;
                        self.forward("Middle:Pressed");
                    }
                }
            }
            _ => {
                self.cancel(Btn::Primary);
                self.cancel(Btn::Middle);
                self.forward(&format!("{button:?}:Pressed"));
            }
        }
    }

    fn release(&mut self, button: PointerButton, p: Point) {
        match button {
            PointerButton::Primary => {
                let slot = std::mem::replace(&mut self.primary, Slot::Idle);
                if !std::mem::take(&mut self.captured) || self.outside {
                    return;
                }
                let Slot::Armed(target) = slot else {
                    return;
                };
                let Some(frame) = self.frame.clone().filter(|_| self.bar_at(p)) else {
                    return;
                };
                if !frame.release_at(&target, p) {
                    return;
                }
                let current = frame.strip.clamp_scroll(self.raw);
                let width = f64::from(frame.strip.tab_width());
                match target {
                    Target::Tab(k) => self.emit(Msg::Select(k)),
                    Target::Close(k) => self.emit(Msg::Close(k)),
                    Target::Prev | Target::Next => {
                        let sign = if target == Target::Prev { -1.0 } else { 1.0 };
                        if let Some(next) =
                            step_to(&frame.strip, current, f64::from(current) + sign * width)
                        {
                            self.set_raw(next);
                        }
                    }
                }
            }
            PointerButton::Middle => match std::mem::replace(&mut self.middle, Slot::Idle) {
                Slot::Idle => self.forward("Middle:Released"),
                Slot::Cancelled => {}
                Slot::Armed(target) => {
                    let hit = self.bar_at(p)
                        && self
                            .frame
                            .as_ref()
                            .is_some_and(|f| f.release_at(&target, p));
                    if let (true, Target::Tab(k)) = (hit, target) {
                        self.emit(Msg::Close(k));
                    }
                }
            },
            _ => self.forward(&format!("{button:?}:Released")),
        }
    }

    /// `sv_offset`: độ lệch của `ScrollView` trước sự kiện (đầu vào, đọc từ `UiApp` thật).
    fn wheel(&mut self, p: Point, lines: f32, sv_offset: Option<f32>) {
        self.covered_hits += usize::from(self.covered(p) && self.bar_at_raw(p));
        let scrolled = self.frame.clone().filter(|_| self.bar_at(p)).and_then(|f| {
            let amount = -lines;
            if !f.strip.overflow() || amount == 0.0 {
                return None;
            }
            let current = f.strip.clamp_scroll(self.raw);
            step_to(
                &f.strip,
                current,
                f64::from(current) + f64::from(amount) * 48.0,
            )
        });
        if let Some(next) = scrolled {
            self.set_raw(next);
            return;
        }
        // Thanh tab không dùng: đi lên `ScrollView` (tổ tiên của mọi nút chứa `p` trong nó) nếu còn cuộn được theo hướng
        // đó; dòng là `typography.scroll_line_height`.
        let change = -lines * Theme::light().typography.scroll_line_height;
        let sv_takes = self
            .sv
            .filter(|sv| sv.contains(p) && change != 0.0)
            .is_some_and(|sv| {
                let offset = sv_offset.unwrap_or(0.0).clamp(0.0, sv.max);
                if change > 0.0 {
                    offset < sv.max
                } else {
                    offset > 0.0
                }
            });
        if sv_takes {
            self.sv_wheels += 1;
        } else {
            self.forward("scroll");
        }
    }

    fn focus_lost(&mut self) {
        self.captured = false;
        self.cancel(Btn::Primary);
        self.cancel(Btn::Middle);
        self.dirty = true;
    }

    /// `RedrawRequested`: dựng lại nếu có gì tới app, rồi tab hover, vẽ, chốt khung. `geometry` là layout của thanh
    /// trong cây mới (đọc từ `UiApp` thật sau khung).
    fn redraw(&mut self, geometry: Option<Geometry>, sv: Option<SvGeometry>) {
        let mut gone = false;
        let mut fresh = false;
        // Có layout ở khung này: dựng lại (có gì tới app) hay chỉ layout lại (một độ lệch cuộn đổi, U7).
        let layout_ran = self.dirty || self.relayout;
        self.relayout = false;
        if self.dirty {
            self.dirty = false;
            let new = self.scene.clone();
            let was = self.present();
            let old_row = self.built.as_ref().map(|b| b.row);
            self.built = Some(new.clone());
            let reset = was && new.present && old_row != Some(new.row);
            let removed = was && !new.present;
            let added = !was && new.present;
            if removed || reset || added {
                self.raw = 0.0;
            }
            if removed || reset {
                self.captured = false;
                gone = true;
            }
            fresh = added || reset;
        }
        if layout_ran && let Some(new) = self.built.clone() {
            self.geometry = geometry;
            self.sv = sv;
            // Chủ capture bị vô hiệu hay có vùng rỗng.
            if self.captured && (new.disabled || self.visible().is_none()) {
                self.captured = false;
            }
            // Tab chọn nằm trong dải đã vẽ, trừ độ lệch người dùng đã chọn (bảng, mục "Đưa tab chọn vào dải"). Chạy ở
            // mọi lần layout, kể cả chỉ layout lại (`fresh` rỗng).
            if new.present
                && let Some(s) = new.selected_index()
                && let Some(g) = self.geometry
            {
                let keep = !fresh
                    && self.frame.as_ref().is_some_and(|f| {
                        f.selected_key.as_deref() == Some(new.keys[s].as_str())
                            && f.selected == Some(s)
                            && !(f.revealed && f.scroll_input.to_bits() == self.raw.to_bits())
                    });
                if !keep {
                    self.raw = strip_of(&new, g, self.raw).reveal(s);
                }
            }
        }
        // Tab hover của khung sắp vẽ, rồi khung.
        let visible = self.visible();
        self.frame = match (self.built.clone(), self.geometry, self.painted()) {
            (Some(built), Some(g), Some(_)) => {
                let hovered = self
                    .pointer
                    .filter(|p| {
                        !built.disabled
                            && visible.is_some_and(|v| v.contains(*p))
                            && !self.covered(*p)
                    })
                    .and_then(|p| {
                        ModelFrame::new(&built, g, self.raw, None)
                            .body_at(p)
                            .map(|t| t.index)
                    });
                Some(ModelFrame::new(&built, g, self.raw, hovered))
            }
            _ => None,
        };
        // Chốt khung: lần nhấn mà vùng của đích biến mất (hay thanh hết dùng được) bị huỷ.
        let disabled = self.built.as_ref().is_none_or(|b| b.disabled);
        for b in [Btn::Primary, Btn::Middle] {
            let usable = match self.slot(b).clone() {
                Slot::Armed(t) => {
                    !gone
                        && !disabled
                        && self.visible().is_some()
                        && self.frame.as_ref().is_some_and(|f| f.has(&t))
                        && (b == Btn::Middle || self.captured)
                }
                Slot::Idle | Slot::Cancelled => true,
            };
            if !usable {
                self.cancel(b);
            }
        }
    }

    /// Một điểm "đáng thử" trên hình học hiện tại (nút ×, thân tab, nút cuộn, trong/ngoài thanh).
    fn point(&self, rng: &mut Rng) -> Point {
        let anywhere = Point::new(rng.unit() * 600.0, rng.unit() * 60.0);
        let (Some(built), Some(g)) = (self.built.as_ref(), self.geometry) else {
            return anywhere;
        };
        let n = built.keys.len();
        let strip = strip_of(built, g, self.raw);
        let index = |rng: &mut Rng| match self.frame.as_ref().filter(|f| !f.tabs.is_empty()) {
            Some(f) => f.tabs[rng.below(f.tabs.len())].index,
            None => rng.below(n.max(1)),
        };
        match rng.below(11) {
            0..=3 if n > 0 => centre(strip.close_rect(index(rng))),
            4 | 5 if n > 0 => {
                let tab = strip.tab_rect(index(rng));
                Point::new(tab.origin.x + 20.0, g.rect.origin.y + 18.0)
            }
            6 => {
                let button = if rng.chance(50) {
                    strip.prev_button()
                } else {
                    strip.next_button()
                };
                centre(button)
            }
            7 => Point::new(
                g.rect.origin.x + rng.unit() * g.rect.size.width,
                g.rect.origin.y + rng.unit() * g.rect.size.height,
            ),
            8 => Point::new(300.0, 150.0),
            // Dải thanh cuộn của `ScrollView` (U7), ngang tầm thanh: thanh cuộn che thanh tab.
            10 => match self.sv.filter(|sv| sv.thumb) {
                Some(sv) => Point::new(
                    sv.track.origin.x + rng.unit() * sv.track.size.width,
                    g.rect.origin.y + rng.unit() * g.rect.size.height,
                ),
                None => anywhere,
            },
            _ => anywhere,
        }
    }

    fn event(&self, rng: &mut Rng) -> Ev {
        let at = |rng: &mut Rng| match self.pointer {
            Some(p) if rng.chance(50) => p,
            _ => self.point(rng),
        };
        let buttons = [
            PointerButton::Primary,
            PointerButton::Middle,
            PointerButton::Secondary,
        ];
        match rng.below(100) {
            0..=19 => Ev::Move(self.point(rng)),
            20..=22 => Ev::Leave,
            23..=34 => Ev::Press(PointerButton::Primary, at(rng)),
            35..=46 => Ev::Release(PointerButton::Primary, at(rng)),
            47..=53 => Ev::Press(PointerButton::Middle, at(rng)),
            54..=60 => Ev::Release(PointerButton::Middle, at(rng)),
            61 | 62 => Ev::Press(rng.pick(&buttons), at(rng)),
            63 | 64 => Ev::Release(rng.pick(&buttons), at(rng)),
            80..=87 => {
                let mut scene = self.scene.clone();
                scene.mutate(rng);
                Ev::Change(Box::new(scene))
            }
            88..=91 => Ev::Wheel(self.point(rng), rng.pick(&[-3.0, -1.0, 1.0, 3.0])),
            92 | 93 => Ev::Focus(false),
            94 => Ev::Focus(true),
            95 | 96 => Ev::Resize(rng.pick(&[600.0, 450.0, 250.0, 120.0])),
            _ => Ev::Redraw,
        }
    }
}

#[derive(Debug, Clone)]
enum Ev {
    Move(Point),
    Leave,
    Press(PointerButton, Point),
    Release(PointerButton, Point),
    Redraw,
    /// App đổi trạng thái (một khung sau mới thấy).
    Change(Box<Scene>),
    Wheel(Point, f32),
    Focus(bool),
    Resize(f32),
}

fn apply(real: &mut Real, model: &mut Model, ev: &Ev) {
    let sv_before = real.sv_offset().map(f32::to_bits);
    apply_event(real, model, ev);
    // Độ lệch của `ScrollView` (đầu vào) đổi do sự kiện (con lăn, nhấn/kéo thanh cuộn): khung sau layout lại. Lần vẽ thì
    // không tính: layout của nó tự kẹp độ lệch và chốt luôn.
    if !matches!(ev, Ev::Redraw) && real.sv_offset().map(f32::to_bits) != sv_before {
        model.relayout = true;
    }
}

fn apply_event(real: &mut Real, model: &mut Model, ev: &Ev) {
    // Vị trí con trỏ đã lưu theo mọi sự kiện mang toạ độ (mọi nút, con lăn), ở một chỗ như `dispatch::sync_pointer_position` (U7 r7).
    // Trừ lần nhả nút chính khi con trỏ đang ở ngoài cửa sổ: lần chạm bị huỷ, vị trí nhả không được áp (ui#136).
    match ev {
        Ev::Move(_) | Ev::Press(PointerButton::Primary, _) => model.outside = false,
        Ev::Leave => model.outside = true,
        _ => {}
    }
    match ev {
        Ev::Release(PointerButton::Primary, _) if model.outside => {}
        Ev::Move(p) | Ev::Press(_, p) | Ev::Release(_, p) | Ev::Wheel(p, _) => {
            model.pointer = Some(*p);
        }
        Ev::Leave => model.pointer = None,
        Ev::Redraw | Ev::Change(_) | Ev::Focus(_) | Ev::Resize(_) => {}
    }
    match ev {
        Ev::Move(p) => {
            real.send(PlatformEvent::PointerMoved { position: *p });
        }
        Ev::Leave => {
            real.send(PlatformEvent::PointerLeft);
        }
        Ev::Press(button, p) | Ev::Release(button, p) => {
            let pressed = matches!(ev, Ev::Press(..));
            real.send(PlatformEvent::PointerButton {
                button: *button,
                state: if pressed {
                    ButtonState::Pressed
                } else {
                    ButtonState::Released
                },
                position: *p,
            });
            if pressed {
                model.press(*button, *p);
            } else {
                model.release(*button, *p);
            }
        }
        Ev::Redraw => {
            real.send(PlatformEvent::RedrawRequested);
            model.redraw(real.geometry(), real.sv());
        }
        Ev::Change(scene) => {
            real.ui.app_mut().scene = (**scene).clone();
            model.scene = (**scene).clone();
            model.dirty = true;
        }
        Ev::Wheel(p, lines) => {
            let sv_offset = real.sv_offset();
            real.send(PlatformEvent::Scroll {
                delta: ScrollDelta::Lines { x: 0.0, y: *lines },
                position: *p,
            });
            model.wheel(*p, *lines, sv_offset);
        }
        Ev::Focus(yes) => {
            real.send(PlatformEvent::FocusChanged(*yes));
            if *yes {
                model.dirty = true;
            } else {
                model.focus_lost();
            }
        }
        Ev::Resize(w) => {
            real.send(PlatformEvent::Resized {
                size: Size::new(*w, VIEW_H),
                scale_factor: 1.0,
            });
            model.dirty = true;
        }
    }
}

fn glyphs(list: &DisplayList, out: &mut Vec<String>) {
    for p in list.iter() {
        match p {
            Primitive::Clip(group) => glyphs(group.content(), out),
            Primitive::Text(t) => out.push(t.text.clone()),
            _ => {}
        }
    }
}

/// Khung thật (bỏ các tab của `visible_range` có thân rỗng: chúng không vẽ gì thấy được, không bấm được) so với mô hình.
fn same_frame(real: Option<&TabFrame>, model: Option<&ModelFrame>) -> Result<(), String> {
    let (real, model) = match (real, model) {
        (None, None) => return Ok(()),
        (Some(r), Some(m)) => (r, m),
        (r, m) => {
            return Err(format!(
                "có khung: thật {} / mô hình {}",
                r.is_some(),
                m.is_some()
            ));
        }
    };
    let tabs: Vec<ModelTab> = real
        .tabs
        .iter()
        .filter(|t| area(t.body))
        .map(|t| ModelTab {
            index: t.index,
            key: t.key.as_str().to_owned(),
            body: t.body,
            close: t.close,
            closable: t.closable,
        })
        .collect();
    let checks = [
        ("vùng tab", tabs == model.tabs),
        ("nút ◂", real.prev == model.prev),
        ("nút ▸", real.next == model.next),
        ("tab hover", real.hovered == model.hovered),
        ("độ lệch đã vẽ", real.strip.scroll() == model.strip.scroll()),
        (
            "tab chọn trong dải",
            real.selected_revealed == model.revealed,
        ),
    ];
    match checks.iter().find(|(_, ok)| !ok) {
        None => Ok(()),
        Some((what, _)) => Err(format!(
            "{what}: thật tabs={:?} prev={:?} next={:?} hover={:?} scroll={} \
             / mô hình tabs={:?} prev={:?} next={:?} hover={:?} scroll={}",
            tabs,
            real.prev,
            real.next,
            real.hovered,
            real.strip.scroll(),
            model.tabs,
            model.prev,
            model.next,
            model.hovered,
            model.strip.scroll()
        )),
    }
}

fn compare(real: &Real, model: &Model, drew: bool) -> Result<(), String> {
    let app = real.ui.app();
    if app.msgs != model.msgs {
        return Err(format!(
            "thông điệp: thật {:?} / mô hình {:?}",
            app.msgs, model.msgs
        ));
    }
    if app.forwarded != model.forwarded {
        return Err(format!(
            "tới app: thật {:?} / mô hình {:?}",
            app.forwarded, model.forwarded
        ));
    }
    if model.present() && real.scroll() != Some(model.raw) {
        return Err(format!(
            "scroll_offset: thật {:?} / mô hình {}",
            real.scroll(),
            model.raw
        ));
    }
    if !drew {
        return Ok(());
    }
    same_frame(real.ui.tab_frames().get(&bar_id()), model.frame.as_ref())?;
    let mut texts = Vec::new();
    if let Some(list) = &real.list {
        glyphs(list, &mut texts);
    }
    let count = |g: &str| texts.iter().filter(|t| *t == g).count();
    let close = Icon::Close.glyph().expect("× là chữ");
    let next = Icon::ChevronRight.glyph().unwrap_or(NEXT_GLYPH_FALLBACK);
    let frame = model.frame.as_ref();
    let want_close = frame.map_or(0, |f| f.tabs.iter().filter(|t| t.close.is_some()).count());
    let want_prev = usize::from(frame.is_some_and(|f| f.prev.is_some()));
    let want_next = usize::from(frame.is_some_and(|f| f.next.is_some()));
    let got = (count(close), count(PREV_GLYPH), count(next));
    if got != (want_close, want_prev, want_next) {
        return Err(format!(
            "glyph (×, ◂, ▸) đã vẽ: {got:?} / mô hình {:?}",
            (want_close, want_prev, want_next)
        ));
    }
    Ok(())
}

/// 2000 chuỗi × 40 sự kiện ngẫu nhiên: `UiApp` thật và mô hình cho cùng thông điệp, cùng sự kiện tới app, cùng độ
/// lệch cuộn, cùng vùng đã vẽ. Đột biến đã thử (mỗi cái làm test đỏ) ghi ở `changes/U-TABS.md`.
#[test]
fn random_sequences_match_the_reference_model() {
    let mut seen = [0usize; 4];
    let mut u7 = [0usize; 2];
    for seq in 0..SEQUENCES {
        let mut rng = Rng::new(SEED ^ (seq + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let scene = Scene::random(&mut rng);
        let mut real = Real::new(scene.clone());
        let mut model = Model::new(scene);
        let mut log = vec![format!("{:?}", model.scene)];
        let mut ev = Ev::Redraw;
        for _ in 0..=STEPS {
            log.push(format!("{ev:?}"));
            apply(&mut real, &mut model, &ev);
            let drew = matches!(ev, Ev::Redraw);
            if let Err(why) = compare(&real, &model, drew) {
                panic!("chuỗi {seq}: {why}\nsự kiện:\n{}", log.join("\n"));
            }
            if drew && let Some(f) = &model.frame {
                let hovered_close = f
                    .hovered
                    .is_some_and(|h| f.tabs.iter().any(|t| t.index == h && t.close.is_some()));
                seen[0] += usize::from(hovered_close);
                seen[1] += usize::from(f.prev.is_some() || f.next.is_some());
            }
            seen[2] += usize::from(
                matches!(model.primary, Slot::Cancelled) || matches!(model.middle, Slot::Cancelled),
            );
            ev = model.event(&mut rng);
        }
        seen[3] += model.msgs.len();
        u7[0] += model.sv_wheels;
        u7[1] += model.covered_hits;
    }
    // Chuỗi thật sự đi qua các nhánh đáng kể (không phải 2000 chuỗi không làm gì).
    assert!(
        seen.iter().all(|&n| n > 100),
        "độ phủ: × của tab hover, nút cuộn, lần nhấn bị huỷ, thông điệp = {seen:?}"
    );
    // Phần giao với U7 cũng được đi qua: con lăn lên `ScrollView`, nhấn/con lăn trên thanh tab dưới thanh cuộn.
    assert!(
        u7.iter().all(|&n| n > 20),
        "độ phủ U7: con lăn lên ScrollView, thanh tab bị thanh cuộn che = {u7:?}"
    );
}
