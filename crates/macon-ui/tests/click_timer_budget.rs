//! Chuỗi nhấp khi host hết ngân sách hẹn giờ (Codex list-r2 #1). Hẹn giờ nhấp đúp cũ còn chiếm một chỗ của ngân sách nên hàm
//! chuyển của chuỗi phải **huỷ trước, xin sau**: xin trước thì host đầy từ chối, chuỗi về `Idle` và lần nhấn kế tiếp tính lại
//! từ 1 dù chỗ của hẹn giờ cũ đáng ra dùng lại được.
//!
//! `BudgetHost` bọc `FakeHost` và từ chối `set_timer_after` khi số hẹn giờ đang chờ đã bằng ngân sách. Cùng một kịch bản chạy
//! cho cả bốn loại widget dùng chung cơ chế (canvas có bộ nhận, nút, thanh tab, hàng danh sách), rồi một mô hình ngẫu nhiên
//! (PRNG tự viết, hạt cố định) với ngân sách đổi giữa các lần nhấp so với một mô hình tham chiếu tối thiểu. Thuần CPU: không
//! font, không GPU.

use std::time::Duration;

use macon_ui::app::{UiApp, UiHost};
use macon_ui::components::Element;
use macon_ui::engine::Error;
use macon_ui::engine::display_list::DisplayList;
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::input::{ButtonState, CursorIcon, PointerButton};
use macon_ui::engine::platform::{PlatformEvent, RedrawMode};
use macon_ui::engine::scheduler::{Proxy, TimerId};
use macon_ui::engine::text::TextStyle;
use macon_ui::id::WidgetId;
use macon_ui::layouts::Length;
use macon_ui::runtime::Ui;
use macon_ui::testing::{FakeHost, FiredTimer};
use macon_ui::widgets::canvas::Canvas;
use macon_ui::widgets::list::{ListItem, ListSection, ListView};
use macon_ui::widgets::tabs::{Tab, TabBar};

const VIEWPORT: Size = Size {
    width: 400.0,
    height: 400.0,
};

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Button,
    Canvas,
    Tab,
    Row,
}

/// Một widget của mỗi loại, cùng một cây.
struct App;

impl Ui for App {
    type Msg = Msg;

    fn update(&mut self, _: Msg) {}

    fn view(&self) -> Element<Msg> {
        let canvas = Canvas::new(|_| DisplayList::new()).on_event(|_| Some(Msg::Canvas));
        let tabs = TabBar::new(vec![Tab::new("t1", "Một", Msg::Tab)]).selected("t1");
        let list = ListView::new(vec![ListSection::new(
            "s",
            vec![ListItem::new("r1", "Mục", Msg::Row)],
        )]);
        Element::column(vec![
            Element::button("Nút", Msg::Button).with_key("button"),
            Element::canvas(canvas)
                .with_key("canvas")
                .width(Length::Fixed(60.0))
                .height(Length::Fixed(30.0)),
            Element::tab_bar(tabs).with_key("tabs"),
            Element::list(list)
                .with_key("list")
                .width(Length::Fixed(240.0)),
        ])
        .with_key("main")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Canvas,
    Button,
    Tab,
    List,
}

const KINDS: [Kind; 4] = [Kind::Canvas, Kind::Button, Kind::Tab, Kind::List];

impl Kind {
    fn id(self) -> WidgetId {
        match self {
            Kind::Canvas => WidgetId::from_keys(["canvas"]),
            Kind::Button => WidgetId::from_keys(["button"]),
            Kind::Tab => WidgetId::from_keys(["tabs"]),
            Kind::List => WidgetId::from_keys(["list", "r1"]),
        }
    }
}

/// `FakeHost` có ngân sách hẹn giờ: `set_timer_after` lỗi khi số hẹn giờ đang chờ đã bằng `budget`.
struct BudgetHost {
    inner: FakeHost,
    budget: usize,
}

impl UiHost for BudgetHost {
    fn measure_text(&mut self, text: &str, style: &TextStyle) -> Size {
        self.inner.measure_text(text, style)
    }
    fn request_redraw(&mut self) {
        self.inner.request_redraw();
    }
    fn request_redraw_after(&mut self, delay: Duration) -> Result<TimerId, Error> {
        self.inner.request_redraw_after(delay)
    }
    fn set_timer_after(&mut self, delay: Duration) -> Result<TimerId, Error> {
        if self.inner.pending_timers() >= self.budget {
            return Err(Error::Budget(format!(
                "timer budget {} is full",
                self.budget
            )));
        }
        self.inner.set_timer_after(delay)
    }
    fn cancel_timer(&mut self, id: TimerId) -> bool {
        self.inner.cancel_timer(id)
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
}

struct Rig {
    app: UiApp<App>,
    host: BudgetHost,
}

impl Rig {
    fn new(budget: usize) -> Self {
        let mut rig = Self {
            app: UiApp::new(App),
            host: BudgetHost {
                inner: FakeHost::new(),
                budget,
            },
        };
        rig.send(PlatformEvent::Resized {
            size: VIEWPORT,
            scale_factor: 1.0,
        });
        rig
    }

    /// Một sự kiện, rồi các khung mà app xin.
    fn send(&mut self, event: PlatformEvent) {
        self.app.handle(event, &mut self.host);
        for _ in 0..8 {
            if !self.host.inner.take_redraw_request() {
                return;
            }
            self.app
                .handle(PlatformEvent::RedrawRequested, &mut self.host);
        }
        panic!("app xin khung liên tục");
    }

    /// Điểm nhấp: trong hàng/tab/nút/canvas (tab: trong tab đầu, không phải khoảng trống của thanh).
    fn point(&self, kind: Kind) -> Point {
        let rect = self
            .app
            .layout()
            .get(&kind.id())
            .unwrap_or_else(|| {
                let ids: Vec<String> = self
                    .app
                    .layout()
                    .nodes()
                    .iter()
                    .map(|n| n.id.to_string())
                    .collect();
                panic!(
                    "{kind:?} không có trong layout {ids:?}, lỗi {:?}",
                    self.app.last_error()
                )
            })
            .rect;
        let x = match kind {
            Kind::Tab => rect.origin.x + 30.0,
            _ => rect.origin.x + rect.size.width / 2.0,
        };
        Point::new(x, rect.origin.y + rect.size.height / 2.0)
    }

    fn click(&mut self, kind: Kind) {
        let p = self.point(kind);
        self.send(PlatformEvent::PointerMoved { position: p });
        for state in [ButtonState::Pressed, ButtonState::Released] {
            self.send(PlatformEvent::PointerButton {
                button: PointerButton::Primary,
                state,
                position: p,
            });
        }
    }

    /// Tiến thời gian ảo và giao các hẹn giờ đến hạn như vòng lặp engine.
    fn advance(&mut self, by: Duration) {
        for fired in self.host.inner.advance(by) {
            match fired {
                FiredTimer::Notify(id) => self.send(PlatformEvent::Timer(id)),
                FiredTimer::Redraw(_) => self.send(PlatformEvent::RedrawRequested),
                _ => {}
            }
        }
    }

    fn count(&self) -> u32 {
        self.app.click_count()
    }

    fn pending(&self) -> usize {
        self.host.inner.pending_timers()
    }
}

/// Ngân sách đầy (bằng đúng số hẹn giờ đang dùng: 1, của chuỗi): nhấp liên tiếp vẫn đếm 1, 2, 3, 4 và luôn đúng một hẹn giờ.
#[test]
fn a_full_timer_budget_does_not_break_the_click_chain() {
    for kind in KINDS {
        let mut rig = Rig::new(1);
        for expected in 1..=4 {
            rig.click(kind);
            assert_eq!(rig.count(), expected, "{kind:?}: lần nhấp {expected}");
            assert_eq!(rig.pending(), 1, "{kind:?}: một hẹn giờ của chuỗi");
            rig.advance(Duration::from_millis(100));
        }
        // Chuỗi vẫn hết hạn đúng hạn và trả chỗ.
        rig.advance(Duration::from_millis(500));
        assert_eq!(rig.pending(), 0, "{kind:?}");
        rig.click(kind);
        assert_eq!(rig.count(), 1, "{kind:?}: quá hạn về 1");
    }
}

/// Ngân sách 0: không có chuỗi nào (mọi lần nhấp là lần 1), không có hẹn giờ mồ côi.
#[test]
fn an_empty_timer_budget_counts_every_click_as_one_and_leaves_no_timer() {
    for kind in KINDS {
        let mut rig = Rig::new(0);
        for _ in 0..3 {
            rig.click(kind);
            assert_eq!(rig.count(), 1, "{kind:?}");
            assert_eq!(rig.pending(), 0, "{kind:?}");
        }
    }
}

/// Hết ngân sách giữa chừng: chuỗi đang mở bị huỷ và về `Idle` (không giữ hẹn giờ mồ côi); mở lại ngân sách thì đếm lại từ 1.
#[test]
fn losing_the_budget_midway_drops_the_chain_without_an_orphan_timer() {
    for kind in KINDS {
        let mut rig = Rig::new(1);
        rig.click(kind);
        rig.click(kind);
        assert_eq!(rig.count(), 2, "{kind:?}");
        rig.host.budget = 0;
        rig.click(kind);
        assert_eq!(
            rig.pending(),
            0,
            "{kind:?}: hẹn giờ cũ đã huỷ, mới không có"
        );
        rig.host.budget = 1;
        rig.click(kind);
        assert_eq!(rig.count(), 1, "{kind:?}: chuỗi đã về Idle");
        assert_eq!(rig.pending(), 1, "{kind:?}");
    }
}

/// PRNG xorshift64* tự viết (hạt cố định), không phụ thuộc ngoài.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// Mô hình tham chiếu: nhấp vào cùng widget trong 500 ms sau cú nhấp trước **có chuỗi** thì đếm tiếp, không thì 1. Sau cú nhấp
/// chuỗi chỉ còn nếu ngân sách `>= 1` (hẹn giờ cũ đã huỷ nên luôn xin được một chỗ).
#[derive(Default)]
struct Model {
    chain: Option<(Kind, u32, u64)>,
    now: u64,
}

impl Model {
    fn click(&mut self, kind: Kind, budget: usize) -> u32 {
        let count = match self.chain {
            Some((last, n, deadline)) if last == kind && self.now < deadline => n + 1,
            _ => 1,
        };
        self.chain = (budget >= 1).then_some((kind, count, self.now + 500));
        count
    }
}

#[test]
fn random_clicks_with_a_random_timer_budget_match_the_model() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    for case in 0..40 {
        let mut rig = Rig::new(1);
        let mut model = Model::default();
        for step in 0..40 {
            let kind = KINDS[rng.below(4) as usize];
            // Phần lớn là đúng đầy (1), đôi khi 0 hoặc rộng rãi (3).
            let budget = [1, 1, 1, 0, 3][rng.below(5) as usize];
            rig.host.budget = budget;
            rig.click(kind);
            let expected = model.click(kind, budget);
            assert_eq!(
                rig.count(),
                expected,
                "ca {case} bước {step}: {kind:?} ngân sách {budget}"
            );
            assert!(rig.pending() <= 1, "ca {case} bước {step}: hẹn giờ mồ côi");
            let gap = [10, 100, 250, 499, 500, 700][rng.below(6) as usize];
            rig.advance(Duration::from_millis(gap));
            model.now += gap;
        }
    }
}
