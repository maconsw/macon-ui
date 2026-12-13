//! [`Harness`]: chạy một [`UiApp`] trên [`FakeHost`] với thời gian ảo, thuần CPU (không font, không GPU).

use std::time::{Duration, Instant};

use crate::app::UiApp;
use crate::engine::display_list::DisplayList;
use crate::engine::geometry::{Rect, Size};
use crate::engine::platform::PlatformEvent;
use crate::id::WidgetId;
use crate::layouts::{LayoutTree, TextMeasure};
use crate::runtime::Ui;
use crate::testing::{FakeHost, FiredTimer};

/// Số khung tối đa phát liên tiếp sau một sự kiện: chặn app tự xin khung mãi trong lúc test.
const MAX_CASCADE: usize = 64;

/// Experimental: Bộ chạy test cho UI. Giống engine thật ở các điểm sau:
/// - sau mỗi sự kiện mà host có yêu cầu vẽ (`request_redraw`), `Harness` phát `RedrawRequested` (các yêu
///   cầu gộp thành một); `draw` chỉ được present trong `RedrawRequested` (xem
///   [`FakeHost::end_event`]);
/// - hẹn giờ đến hạn trong [`Harness::advance`] được bắn theo thứ tự; các hẹn `request_redraw_after` đến
///   hạn cùng lúc gộp thành **một** `RedrawRequested`.
///
/// `Harness::new` (hoặc [`HarnessBuilder::start`]) gửi `Resized` đầu tiên **một** lần và dựng khung đầu; các bộ đếm ([`Harness::redraw_count`],
/// [`Harness::view_count`], [`Harness::draw_count`]) tính từ sau khung đó.
pub struct Harness<A: Ui>
where
    A::Msg: Clone + 'static,
{
    app: UiApp<A>,
    host: FakeHost,
    viewport: Size,
    scale: f32,
    presented: Option<DisplayList>,
    redraws: usize,
    draws: usize,
    redraws_base: usize,
    draws_base: usize,
    views_base: usize,
}

impl<A: Ui> Harness<A>
where
    A::Msg: Clone + 'static,
{
    /// Experimental: Khởi động `app` với `viewport` (dp), tỉ lệ 1 và [`FixedAdvanceMeasure`](crate::layouts::FixedAdvanceMeasure) 0,5 em.
    /// Muốn tỉ lệ hay bản đo khác thì dùng [`Harness::builder`] (cấu hình trước, rồi mới gửi `Resized` **một** lần).
    pub fn new(app: A, viewport: Size) -> Self {
        Self::builder(app, viewport).start()
    }

    /// Experimental: Dựng [`HarnessBuilder`] để chọn tỉ lệ và bản đo chữ **trước** `Resized` đầu tiên; hook
    /// khởi tạo của app chỉ chạy đúng một lần, ở [`HarnessBuilder::start`].
    pub fn builder(app: A, viewport: Size) -> HarnessBuilder<A> {
        HarnessBuilder {
            app,
            viewport,
            scale: 1.0,
            host: FakeHost::new(),
        }
    }

    /// Gửi `Resized` và đặt lại bộ đếm: coi khung này là "khung đầu".
    fn start(&mut self) {
        self.send_resized();
        self.redraws_base = self.redraws;
        self.draws_base = self.draws;
        self.views_base = self.app.view_count();
    }

    fn send_resized(&mut self) {
        let event = PlatformEvent::Resized {
            size: self.viewport,
            scale_factor: self.scale,
        };
        self.send(event);
    }

    /// Experimental: Đưa một sự kiện vào app; nếu app xin khung thì phát tiếp `RedrawRequested`. Sau khi app
    /// đã xin thoát ([`Harness::exited`]) thì bỏ qua mọi sự kiện, như vòng lặp headless của engine.
    pub fn send(&mut self, event: PlatformEvent) -> &mut Self {
        self.dispatch(event);
        self.drain_redraws();
        self
    }

    /// Experimental: Đưa thông điệp widget vào app như thể widget vừa phát chúng trong **một** sự kiện
    /// (dùng cho tới khi U6 nối input thật).
    pub fn post(&mut self, messages: impl IntoIterator<Item = A::Msg>) -> &mut Self {
        if !self.host.exited() {
            self.app.post(messages, &mut self.host);
            self.drain_redraws();
        }
        self
    }

    /// Experimental: Tiến thời gian ảo thêm `by`, bước tới **từng hạn** một: đặt đồng hồ ảo đúng hạn kế
    /// tiếp (nếu `<=` đích), bắn các hẹn đến hạn đó theo thứ tự (hẹn của app thành `Timer(id)`; các hẹn vẽ
    /// lại gộp thành một `RedrawRequested`), phát các khung hệ quả rồi mới tiếp tục. Nhờ vậy hẹn đặt trong
    /// hook tính từ hạn vừa bắn và chuỗi hẹn lặp (nhấp nháy con trỏ, nhấp đúp) bắn đủ số lần.
    ///
    /// Khi app đã xin thoát ([`Harness::exited`]) thì dừng ngay, không bắn thêm hẹn hay khung nào.
    ///
    /// # Panics
    /// Nếu `now + by` tràn `Instant` (không thể tiến đủ `by`; tránh để test lặng lẽ chạy tiếp với đồng hồ
    /// đứng yên), nếu app liên tục đặt hẹn đến hạn ngay tại thời điểm hiện tại (quá 64 lần liên tiếp mà
    /// không tiến thời gian), hoặc tự xin khung mãi (xem [`Harness::send`]).
    pub fn advance(&mut self, by: Duration) -> &mut Self {
        let now = self.host.now();
        let target = now.checked_add(by).unwrap_or_else(|| {
            panic!("Harness::advance({by:?}) làm tràn Instant: không thể tiến đủ thời gian ảo")
        });
        let mut stalled = 0;
        while let Some(deadline) = self.host.next_deadline().filter(|d| *d <= target) {
            if self.host.exited() {
                // Như vòng lặp headless của engine: app đã xin thoát thì không phát gì nữa, kể cả hẹn đã đến hạn.
                return self;
            }
            if deadline <= self.host.now() {
                stalled += 1;
                assert!(
                    stalled <= MAX_CASCADE,
                    "app liên tục đặt hẹn giờ đến hạn ngay: quá {MAX_CASCADE} hẹn không tiến thời gian"
                );
            } else {
                stalled = 0;
            }
            self.fire_due(deadline);
        }
        if self.host.exited() {
            return self;
        }
        // Không còn hẹn nào `<= target`: chỉ còn đặt đồng hồ tới đích.
        let rest = self.host.advance_to(target);
        debug_assert!(rest.is_empty(), "còn hẹn đến hạn chưa bắn: {rest:?}");
        self
    }

    /// Đặt đồng hồ ảo tới `deadline`, bắn mọi hẹn đến hạn rồi phát các khung hệ quả.
    fn fire_due(&mut self, deadline: Instant) {
        let mut redraw_due = false;
        for timer in self.host.advance_to(deadline) {
            match timer {
                FiredTimer::Notify(id) => self.dispatch(PlatformEvent::Timer(id)),
                FiredTimer::Redraw(_) => redraw_due = true,
            }
        }
        if redraw_due {
            self.dispatch(PlatformEvent::RedrawRequested);
        }
        self.drain_redraws();
    }

    /// Experimental: Ép một khung (như hệ điều hành yêu cầu vẽ lại) và trả danh sách vừa present. Dùng
    /// sau khi sửa app bằng [`Harness::app_mut`]. Khung này cũng được đếm vào [`Harness::redraw_count`].
    ///
    /// # Panics
    /// Nếu khung không present gì (không `draw`, kể cả khi app đã thoát): tránh trả lại danh sách cũ của khung trước như thể mới.
    pub fn render(&mut self) -> &DisplayList {
        let before = self.draws;
        self.dispatch(PlatformEvent::RedrawRequested);
        self.drain_redraws();
        assert!(
            self.draws > before,
            "RedrawRequested không present danh sách nào"
        );
        self.presented
            .as_ref()
            .expect("đã present thì có danh sách")
    }

    /// Experimental: Danh sách của lần present gần nhất (kể cả khung đầu).
    pub fn presented(&self) -> Option<&DisplayList> {
        self.presented.as_ref()
    }

    /// Experimental: App đã xin thoát (`cx.exit()`) chưa. Từ đó Harness không phát thêm sự kiện, hẹn hay khung.
    pub fn exited(&self) -> bool {
        self.host.exited()
    }

    /// Số `RedrawRequested` đã phát cho app kể từ khung đầu.
    pub fn redraw_count(&self) -> usize {
        self.redraws - self.redraws_base
    }

    /// Số lần `Ui::view` đã chạy kể từ khung đầu.
    pub fn view_count(&self) -> usize {
        self.app.view_count() - self.views_base
    }

    /// Số danh sách được present (có `draw`) kể từ khung đầu.
    pub fn draw_count(&self) -> usize {
        self.draws - self.draws_base
    }

    /// Ứng dụng bên trong.
    pub fn app(&self) -> &A {
        self.app.app()
    }

    /// Ứng dụng bên trong, có thể sửa (đánh dấu `view` dựng lại ở khung kế tiếp; gọi
    /// [`Harness::render`] để thấy ngay).
    pub fn app_mut(&mut self) -> &mut A {
        self.app.app_mut()
    }

    /// `UiApp` bên trong.
    pub fn ui_app(&self) -> &UiApp<A> {
        &self.app
    }

    /// Layout của khung đã dựng gần nhất.
    pub fn layout(&self) -> &LayoutTree {
        self.app.layout()
    }

    /// Rect (dp) của widget trong layout gần nhất.
    pub fn rect_of(&self, id: &WidgetId) -> Option<Rect> {
        self.app.layout().get(id).map(|node| node.rect)
    }

    /// Host giả (thời gian ảo, con trỏ, vùng IME, cờ thoát...).
    pub fn host(&self) -> &FakeHost {
        &self.host
    }

    /// Đưa đúng một sự kiện vào app rồi mô phỏng ranh giới sự kiện của engine.
    fn dispatch(&mut self, event: PlatformEvent) {
        if self.host.exited() {
            return;
        }
        let is_redraw = event == PlatformEvent::RedrawRequested;
        if is_redraw {
            // Như `pump` của engine: xử lý `RedrawRequested` là phục vụ mọi yêu cầu vẽ đang chờ (gộp thành
            // một); yêu cầu phát sinh trong chính khung này mới tạo khung kế tiếp.
            self.host.take_redraw_request();
        }
        self.app.handle(event.clone(), &mut self.host);
        if is_redraw {
            self.redraws += 1;
        }
        if let Some(list) = self.host.end_event(&event) {
            self.draws += 1;
            self.presented = Some(list);
        }
    }

    /// Phát `RedrawRequested` chừng nào host còn yêu cầu vẽ (gộp thành một mỗi vòng).
    fn drain_redraws(&mut self) {
        for _ in 0..MAX_CASCADE {
            if self.host.exited() || !self.host.take_redraw_request() {
                return;
            }
            self.dispatch(PlatformEvent::RedrawRequested);
        }
        panic!("app tự xin khung liên tục: quá {MAX_CASCADE} khung sau một sự kiện");
    }
}

/// Experimental: Cấu hình một [`Harness`] trước khi chạy. Chỉ [`HarnessBuilder::start`] mới gửi `Resized`
/// đầu tiên tới app, nên hook khởi tạo của app chạy đúng một lần dù đã chọn tỉ lệ hay bản đo chữ.
pub struct HarnessBuilder<A: Ui>
where
    A::Msg: Clone + 'static,
{
    app: A,
    viewport: Size,
    scale: f32,
    host: FakeHost,
}

impl<A: Ui> HarnessBuilder<A>
where
    A::Msg: Clone + 'static,
{
    /// Experimental: Đặt hệ số tỉ lệ của `Resized` đầu tiên (mặc định 1).
    #[must_use]
    pub fn scale(mut self, scale: f32) -> Self {
        self.scale = scale;
        self
    }

    /// Experimental: Đặt bản đo chữ của host (mặc định [`FixedAdvanceMeasure`](crate::layouts::FixedAdvanceMeasure) 0,5 em).
    #[must_use]
    pub fn measure(mut self, measure: impl TextMeasure + 'static) -> Self {
        self.host.set_measure(measure);
        self
    }

    /// Experimental: Gửi `Resized` đầu tiên, dựng khung đầu và trả [`Harness`] (bộ đếm tính từ sau khung đó).
    pub fn start(self) -> Harness<A> {
        let mut harness = Harness {
            app: UiApp::new(self.app),
            host: self.host,
            viewport: self.viewport,
            scale: self.scale,
            presented: None,
            redraws: 0,
            draws: 0,
            redraws_base: 0,
            draws_base: 0,
            views_base: 0,
        };
        harness.start();
        harness
    }
}

impl<A: Ui> std::fmt::Debug for Harness<A>
where
    A::Msg: Clone + 'static,
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Harness")
            .field("viewport", &self.viewport)
            .field("scale", &self.scale)
            .field("redraw_count", &self.redraw_count())
            .field("view_count", &self.view_count())
            .field("draw_count", &self.draw_count())
            .finish_non_exhaustive()
    }
}
