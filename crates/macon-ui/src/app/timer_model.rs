//! Mô hình ngẫu nhiên của hẹn giờ nội bộ (Codex u8b-r9 #1): đóng lớp lỗi "huỷ hẹn nội bộ không được xác nhận rồi
//! `Timer` của nó lọt tới app" bằng **một** mô hình tham chiếu, thay vì từng ví dụ.
//!
//! - **Host** ([`RaceHost`]): giữ đúng hợp đồng của [`UiHost::cancel_timer`] (engine ghim `d27c7bf`, `changes/U8b.md` r9-1)
//!   nhưng đối địch hết mức hợp đồng cho phép: `TimerId` không tái dùng (cấp từ `Scheduler` thật của engine); mỗi lần huỷ
//!   một hẹn đang chờ, host có thể (theo xác suất của ca) coi hẹn đó **đã bắn** (đưa vào lô chờ giao, trả `false`); hẹn
//!   đã bắn thì huỷ luôn `false`. Sự kiện của lô chờ giao được giao **đúng một lần**, theo thứ tự bất kỳ, xen giữa mọi
//!   thao tác khác (sớm, muộn, sau nhiều lần đổi focus).
//! - **Thao tác** (PRNG `SplitMix64`, seed cố định): Tab, `UiCx::focus`/`blur`, gõ chữ, nhấp nút (hẹn nhấp đúp), nhấp ô,
//!   gỡ/thêm ô hay nút và vô hiệu ô (dựng lại, chuỗi nhấp của nút bị gỡ huỷ ở `rebuild`), đổi chu kỳ nhấp nháy (cả 0:
//!   tắt), cửa sổ mất/được focus, app hẹn và huỷ giờ của nó, bắn một lô hẹn, giao một sự kiện, vẽ khung.
//! - **Mô hình tham chiếu**, kiểm sau **mỗi** thao tác:
//!   1. `Timer` tới app đúng là dãy các hẹn **của app** đã giao, theo thứ tự giao: hẹn nội bộ (nhấp nháy, nhấp đúp) không
//!      bao giờ tới app;
//!   2. tập hẹn nội bộ đã huỷ chưa giao của UI **bằng** tập hẹn nội bộ trong lô chờ giao mà host đã trả `false` khi huỷ:
//!      không mất id (không trần, không LRU), không giữ id đã giao, kích thước bị chặn bởi số sự kiện thật còn chờ;
//!   3. giao sự kiện của hẹn nhấp nháy đã huỷ không đổi pha, không xin/huỷ hẹn nào, không dựng lại `view`; giao hẹn nhấp
//!      nháy đang sở hữu thì đổi pha;
//!   4. host không bao giờ có quá một hẹn nhấp nháy hay một hẹn nhấp đúp đang chờ.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use super::{UiApp, UiCx, UiHost};
use crate::components::Element;
use crate::dispatch::DOUBLE_CLICK;
use crate::engine::Error;
use crate::engine::display_list::DisplayList;
use crate::engine::geometry::{Point, Rect, Size};
use crate::engine::input::{ButtonState, CursorIcon, Key, Modifiers, NamedKey, PointerButton};
use crate::engine::platform::{PlatformEvent, RedrawMode};
use crate::engine::scheduler::{Proxy, Scheduler, TimerId};
use crate::engine::text::TextStyle;
use crate::engine::time::Instant;
use crate::id::WidgetId;
use crate::layouts::Length;
use crate::runtime::{EventFlow, Ui};
use crate::testing::FakeHost;
use crate::themes::Theme;
use crate::widgets::text_input::{CaretMetrics, TextInput};

/// Hạn của giờ do app hẹn (khác mọi hạn nội bộ, để host phân loại).
const APP_DELAY: Duration = Duration::from_millis(1234);
/// Chu kỳ nhấp nháy có thể có (0: tắt); khác `DOUBLE_CLICK`.
const PERIODS: [Duration; 3] = [
    Duration::from_millis(530),
    Duration::from_millis(300),
    Duration::ZERO,
];

/// PRNG `SplitMix64`: xác định theo seed, không thêm phụ thuộc.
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

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Edit(usize, String),
    Press,
    Focus(usize),
    Blur,
    SetTimer,
    CancelTimer,
}

/// App thử: hai ô nhập (có thể gỡ hay vô hiệu), một nút (có thể gỡ), chu kỳ nhấp nháy đổi được; hẹn và huỷ giờ của chính
/// nó; ghi mọi `Timer` tới `on_platform_event`.
struct App {
    values: [String; 2],
    present: [bool; 2],
    disabled: [bool; 2],
    button: bool,
    period: Duration,
    /// Giờ của app còn có thể huỷ.
    own: Vec<TimerId>,
    /// Mọi giờ app đã hẹn.
    created: HashSet<TimerId>,
    seen: Vec<TimerId>,
}

impl App {
    fn new() -> Self {
        Self {
            values: [String::new(), "ab".to_owned()],
            present: [true, true],
            disabled: [false, false],
            button: true,
            period: PERIODS[0],
            own: Vec::new(),
            created: HashSet::new(),
            seen: Vec::new(),
        }
    }
}

fn input_id(i: usize) -> WidgetId {
    WidgetId::from_keys([if i == 0 { "a" } else { "b" }])
}

fn button_id() -> WidgetId {
    WidgetId::from_keys(["btn"])
}

impl Ui for App {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        if let Msg::Edit(i, s) = msg {
            self.values[i] = s;
        }
    }

    fn theme(&self) -> Theme {
        let mut theme = Theme::light();
        theme.motion.caret_blink = self.period;
        theme
    }

    fn on_message(&mut self, msg: Msg, cx: &mut UiCx<'_>) {
        match msg {
            Msg::Focus(i) => {
                cx.focus(&input_id(i));
            }
            Msg::Blur => cx.blur(),
            Msg::SetTimer => {
                if let Ok(id) = cx.set_timer_after(APP_DELAY) {
                    self.own.push(id);
                    self.created.insert(id);
                }
            }
            Msg::CancelTimer => {
                if let Some(id) = self.own.pop() {
                    let _ = cx.cancel_timer(id);
                }
            }
            other => self.update(other),
        }
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, _: &mut UiCx<'_>) -> EventFlow {
        if let PlatformEvent::Timer(id) = event {
            self.seen.push(*id);
        }
        EventFlow::Continue
    }

    fn view(&self) -> Element<Msg> {
        let mut children = Vec::new();
        for i in 0..2 {
            if self.present[i] {
                children.push(
                    Element::text_input(TextInput::new(self.values[i].clone(), move |s| {
                        Msg::Edit(i, s)
                    }))
                    .with_key(if i == 0 { "a" } else { "b" })
                    .width(Length::Fixed(160.0))
                    .disabled(self.disabled[i]),
                );
            }
        }
        if self.button {
            children.push(Element::button("Nút", Msg::Press).with_key("btn"));
        }
        Element::column(children)
    }
}

/// Host giữ đúng hợp đồng hẹn giờ của engine ghim nhưng đối địch trong phạm vi hợp đồng (tài liệu của module).
struct RaceHost {
    inner: FakeHost,
    /// Chỉ để cấp `TimerId` duy nhất (hẹn được huỷ ngay ở đây; hàng đợi thật là `live`/`fired`).
    ids: Scheduler,
    epoch: Instant,
    /// Hẹn đang chờ, kèm hạn (phân loại: app, nhấp đúp, nhấp nháy).
    live: HashMap<TimerId, Duration>,
    /// Hẹn đã bắn, sự kiện chờ giao (giao đúng một lần, thứ tự bất kỳ).
    fired: Vec<TimerId>,
    /// Hẹn mà host đã trả `false` khi huỷ (đã bắn).
    unconfirmed: HashSet<TimerId>,
    delays: HashMap<TimerId, Duration>,
    /// Xác suất (%) một lần huỷ hẹn đang chờ gặp "đã bắn cùng lô".
    race: usize,
    rng: Rng,
}

impl RaceHost {
    fn new(race: usize, seed: u64) -> Self {
        Self {
            inner: FakeHost::new(),
            ids: Scheduler::new(),
            epoch: Instant::now(),
            live: HashMap::new(),
            fired: Vec::new(),
            unconfirmed: HashSet::new(),
            delays: HashMap::new(),
            race,
            rng: Rng(seed),
        }
    }

    fn issue(&mut self, delay: Duration) -> TimerId {
        let id = self.ids.after(self.epoch, delay).expect("cấp id");
        assert!(self.ids.cancel(id));
        assert!(self.delays.insert(id, delay).is_none(), "id không tái dùng");
        id
    }

    /// Bắn hẹn đang chờ `id`: sự kiện của nó vào lô chờ giao.
    fn fire(&mut self, id: TimerId) {
        assert!(self.live.remove(&id).is_some());
        self.fired.push(id);
    }

    fn live_of(&self, delay: impl Fn(Duration) -> bool) -> Vec<TimerId> {
        let mut ids: Vec<TimerId> = self
            .live
            .iter()
            .filter(|(_, d)| delay(**d))
            .map(|(id, _)| *id)
            .collect();
        ids.sort();
        ids
    }
}

impl UiHost for RaceHost {
    fn measure_text(&mut self, text: &str, style: &TextStyle) -> Size {
        self.inner.measure_text(text, style)
    }
    fn request_redraw(&mut self) {
        self.inner.request_redraw();
    }
    fn request_redraw_after(&mut self, delay: Duration) -> Result<TimerId, Error> {
        // UI không dùng; app thử cũng không. Hẹn chỉ để có id duy nhất.
        let id = self.issue(delay);
        self.inner.request_redraw();
        Ok(id)
    }
    fn set_timer_after(&mut self, delay: Duration) -> Result<TimerId, Error> {
        let id = self.issue(delay);
        self.live.insert(id, delay);
        Ok(id)
    }
    fn cancel_timer(&mut self, id: TimerId) -> bool {
        if self.live.contains_key(&id) {
            if self.rng.chance(self.race) {
                // Hẹn đã được lấy khỏi hàng đợi cùng lô với sự kiện đang xử lý: huỷ không được, sự kiện vẫn sẽ tới.
                self.fire(id);
                self.unconfirmed.insert(id);
                return false;
            }
            self.live.remove(&id);
            return true;
        }
        if self.fired.contains(&id) {
            self.unconfirmed.insert(id);
        }
        false
    }
    fn set_redraw_mode(&mut self, mode: RedrawMode) {
        self.inner.set_redraw_mode(mode);
    }
    fn draw(&mut self, list: DisplayList) {
        self.inner.draw(list);
    }
    fn set_cursor(&mut self, icon: CursorIcon) {
        self.inner.set_cursor(icon);
    }
    fn set_ime_cursor_area(&mut self, area: Rect) -> Result<(), Error> {
        self.inner.set_ime_cursor_area(area)
    }
    fn proxy(&self) -> Option<Proxy> {
        None
    }
    fn exit(&mut self) {
        self.inner.exit();
    }
    fn text_generation(&self) -> u64 {
        self.inner.text_generation()
    }
    fn caret_metrics(&mut self) -> Option<&mut dyn CaretMetrics> {
        None
    }
}

struct Rig {
    app: UiApp<App>,
    host: RaceHost,
    /// Dãy `Timer` của app đã giao, theo thứ tự giao (điều 1 của mô hình).
    delivered_app: Vec<TimerId>,
}

impl Rig {
    fn new(race: usize, seed: u64) -> Self {
        let mut rig = Self {
            app: UiApp::new(App::new()).with_draw(false),
            host: RaceHost::new(race, seed),
            delivered_app: Vec::new(),
        };
        rig.send(PlatformEvent::Resized {
            size: Size::new(400.0, 300.0),
            scale_factor: 1.0,
        });
        rig
    }

    /// Một sự kiện, rồi các khung mà UI xin.
    fn send(&mut self, event: PlatformEvent) {
        self.app.handle(event, &mut self.host);
        self.pump();
    }

    fn pump(&mut self) {
        for _ in 0..8 {
            if !self.host.inner.take_redraw_request() {
                return;
            }
            self.app
                .handle(PlatformEvent::RedrawRequested, &mut self.host);
        }
        panic!("UI xin khung liên tục");
    }

    fn post(&mut self, msg: Msg) {
        self.app.post(self.app.last_scope(), [msg], &mut self.host);
        self.pump();
    }

    fn rebuild(&mut self, change: impl FnOnce(&mut App)) {
        change(self.app.app_mut());
        self.send(PlatformEvent::RedrawRequested);
    }

    fn key(&mut self, key: NamedKey) {
        for state in [ButtonState::Pressed, ButtonState::Released] {
            self.send(PlatformEvent::key(
                Key::Named(key),
                state,
                false,
                Modifiers::default(),
            ));
        }
    }

    fn click(&mut self, id: &WidgetId) {
        let Some(node) = self.app.layout().get(id) else {
            return;
        };
        let r = node.rect;
        let position = Point::new(
            r.origin.x + r.size.width / 2.0,
            r.origin.y + r.size.height / 2.0,
        );
        self.send(PlatformEvent::PointerMoved { position });
        for state in [ButtonState::Pressed, ButtonState::Released] {
            self.send(PlatformEvent::PointerButton {
                button: PointerButton::Primary,
                state,
                position,
            });
        }
    }

    fn is_app(&self, id: TimerId) -> bool {
        self.app.app().created.contains(&id)
    }

    /// Giao sự kiện của hẹn đã bắn thứ `k` trong lô chờ giao, và kiểm điều 3 của mô hình.
    fn deliver(&mut self, k: usize, ctx: &str) {
        let id = self.host.fired.remove(k);
        let app_timer = self.is_app(id);
        let stale = self.host.unconfirmed.contains(&id);
        let delay = self.host.delays[&id];
        let blink = !app_timer && delay != DOUBLE_CLICK;
        let visible = self.app.blink.visible();
        let issued = self.host.delays.len();
        let live = self.host.live.clone();
        let views = self.app.view_count();
        if blink {
            assert_eq!(
                self.app.blink.owns_timer(id),
                !stale,
                "{ctx}: hẹn nhấp nháy chưa huỷ là hẹn đang sở hữu, đã huỷ thì không"
            );
        }
        if app_timer {
            self.delivered_app.push(id);
        }
        self.send(PlatformEvent::Timer(id));
        if blink && stale {
            assert_eq!(
                self.app.blink.visible(),
                visible,
                "{ctx}: sự kiện cũ không đổi pha"
            );
            assert_eq!(
                self.host.delays.len(),
                issued,
                "{ctx}: sự kiện cũ không xin hẹn"
            );
            assert_eq!(self.host.live, live, "{ctx}: sự kiện cũ không huỷ hẹn");
            assert_eq!(
                self.app.view_count(),
                views,
                "{ctx}: sự kiện cũ không dựng lại view"
            );
        } else if blink {
            assert_ne!(
                self.app.blink.visible(),
                visible,
                "{ctx}: hẹn đang sở hữu đổi pha"
            );
        }
    }

    /// Điều 1, 2, 4 của mô hình.
    fn check(&self, ctx: &str) {
        assert_eq!(
            self.app.app().seen,
            self.delivered_app,
            "{ctx}: chỉ giờ của app tới app, mỗi giờ một lần, đúng thứ tự giao"
        );
        let expected: HashSet<TimerId> = self
            .host
            .fired
            .iter()
            .copied()
            .filter(|id| self.host.unconfirmed.contains(id) && !self.is_app(*id))
            .collect();
        assert_eq!(
            self.app.ui_timers.cancelled(),
            &expected,
            "{ctx}: tập hẹn nội bộ đã huỷ chưa giao bằng đúng các sự kiện thật còn chờ"
        );
        let created = &self.app.app().created;
        let blinks = self
            .host
            .live_of(|d| d != DOUBLE_CLICK && d != APP_DELAY)
            .len();
        let clicks = self
            .host
            .live
            .iter()
            .filter(|(id, d)| **d == DOUBLE_CLICK && !created.contains(id))
            .count();
        assert!(blinks <= 1, "{ctx}: {blinks} hẹn nhấp nháy đang chờ");
        assert!(clicks <= 1, "{ctx}: {clicks} hẹn nhấp đúp đang chờ");
    }

    /// Một thao tác ngẫu nhiên. `deliver_weight`: trọng số của "giao một sự kiện" (thấp: sự kiện dồn lại, tới muộn).
    fn step(&mut self, rng: &mut Rng, deliver_weight: usize, ctx: &str) {
        let total = 16 + deliver_weight;
        let pick = rng.below(total);
        match pick {
            0 => self.key(NamedKey::Tab),
            1 => self.post(Msg::Focus(rng.below(2))),
            2 => self.post(Msg::Blur),
            3 => self.send(PlatformEvent::TextInput("x".to_owned())),
            4 => self.click(&button_id()),
            5 => self.click(&input_id(rng.below(2))),
            6 => {
                let i = rng.below(2);
                self.rebuild(|a| a.present[i] = !a.present[i]);
            }
            7 => {
                let i = rng.below(2);
                self.rebuild(|a| a.disabled[i] = !a.disabled[i]);
            }
            8 => self.rebuild(|a| a.button = !a.button),
            9 => {
                let period = PERIODS[rng.below(PERIODS.len())];
                self.rebuild(|a| a.period = period);
            }
            10 => {
                let focused = rng.chance(60);
                self.send(PlatformEvent::FocusChanged(focused));
            }
            11 => self.post(Msg::SetTimer),
            12 => self.post(Msg::CancelTimer),
            13 | 14 => {
                // Một lô hẹn đến hạn: vài hẹn đang chờ bất kỳ vào lô chờ giao.
                let mut ids: Vec<TimerId> = self.host.live.keys().copied().collect();
                ids.sort();
                for id in ids {
                    if rng.chance(50) {
                        self.host.fire(id);
                    }
                }
            }
            15 => self.send(PlatformEvent::RedrawRequested),
            _ => {
                if !self.host.fired.is_empty() {
                    let k = rng.below(self.host.fired.len());
                    self.deliver(k, ctx);
                }
            }
        }
        self.check(ctx);
    }

    /// Giao hết lô chờ giao (thứ tự ngẫu nhiên).
    fn drain(&mut self, rng: &mut Rng, ctx: &str) {
        while !self.host.fired.is_empty() {
            let k = rng.below(self.host.fired.len());
            self.deliver(k, ctx);
            self.check(ctx);
        }
    }
}

/// Mô hình ngẫu nhiên: mọi chuỗi thao tác, mọi thứ tự giao, xác suất "đã bắn cùng lô" 0 %, 30 %, 100 %.
#[test]
fn internal_timers_never_reach_the_app_under_any_cancel_race() {
    let mut rng = Rng(0x5EED_0009_0001);
    let mut peak = 0;
    for case in 0..240 {
        let race = [0, 30, 100][case % 3];
        let deliver_weight = [1, 4, 12][(case / 3) % 3];
        let mut rig = Rig::new(race, rng.next());
        for step in 0..120 {
            let ctx = format!("ca {case} (race {race}%, giao {deliver_weight}) bước {step}");
            rig.step(&mut rng, deliver_weight, &ctx);
            peak = peak.max(rig.app.ui_timers.cancelled().len());
        }
        rig.drain(&mut rng, &format!("ca {case} cuối"));
        assert!(
            rig.app.ui_timers.cancelled().is_empty(),
            "ca {case}: giao hết thì tập rỗng"
        );
    }
    // Mô hình phải thực sự dồn nhiều hơn trần cũ (8) sự kiện đã huỷ chưa giao.
    assert!(peak > 8, "đỉnh {peak}: mô hình chưa phủ trường hợp vượt 8");
}

/// Ca cố định: 20 lần đổi focus, mỗi lần hẹn nhấp nháy cũ "đã bắn cùng lô" (host trả `false`), không sự kiện nào được giao
/// giữa chừng; rồi một lần nhấp nút và gỡ nút (hẹn nhấp đúp huỷ ở `rebuild`, cũng `false`). Giao tất cả theo thứ tự ngược:
/// app không thấy giờ nào, pha không đổi, tập về rỗng.
#[test]
fn twenty_unconfirmed_blink_cancels_and_a_retired_click_timer_are_all_consumed() {
    let mut rig = Rig::new(100, 7);
    for n in 0..20 {
        rig.post(Msg::Focus(n % 2));
        rig.check(&format!("đổi focus {n}"));
    }
    assert_eq!(rig.app.ui_timers.cancelled().len(), 19);
    rig.click(&button_id());
    rig.rebuild(|a| a.button = false);
    rig.check("gỡ nút");
    let delays = &rig.host.delays;
    assert!(
        rig.app
            .ui_timers
            .cancelled()
            .iter()
            .any(|id| delays[id] == DOUBLE_CLICK),
        "hẹn nhấp đúp của nút bị gỡ đã huỷ không được xác nhận"
    );
    assert!(rig.app.ui_timers.cancelled().len() > 19);
    while let Some(k) = rig.host.fired.len().checked_sub(1) {
        rig.deliver(k, "giao ngược");
        rig.check("giao ngược");
    }
    assert!(rig.app.app().seen.is_empty());
    assert!(rig.app.ui_timers.cancelled().is_empty());
}
