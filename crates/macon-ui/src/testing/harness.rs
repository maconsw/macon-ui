//! [`Harness`]: chạy một [`UiApp`] trên [`FakeHost`] với thời gian ảo, thuần CPU (không font, không GPU).

use std::time::Duration;

use crate::app::{EventScope, UiApp};
use crate::engine::display_list::DisplayList;
use crate::engine::geometry::{Point, Rect, Size};
use crate::engine::input::{ButtonState, Key, Modifiers, NamedKey, PointerButton, ScrollDelta};
use crate::engine::platform::PlatformEvent;
use crate::engine::time::Instant;
use crate::id::WidgetId;
use crate::layouts::{LayoutTree, TextMeasure};
use crate::runtime::Ui;
use crate::shortcuts::{ChordKey, KeyChord};
use crate::testing::{FakeClipboardWrite, FakeHost, FiredTimer};

/// Số khung tối đa phát liên tiếp sau một sự kiện: chặn app tự xin khung mãi trong lúc test.
const MAX_CASCADE: usize = 64;

/// Experimental: Bộ chạy test cho UI. Giống engine thật ở các điểm sau:
/// - sau mỗi sự kiện mà host có yêu cầu vẽ (`request_redraw`), `Harness` phát `RedrawRequested` (các yêu
///   cầu gộp thành một); `draw` chỉ được present trong `RedrawRequested` (xem
///   [`FakeHost::end_event`]);
/// - hẹn giờ đến hạn trong [`Harness::advance`] được bắn theo thứ tự; các hẹn `request_redraw_after` đến
///   hạn cùng lúc gộp thành **một** `RedrawRequested`;
/// - clipboard trong bộ nhớ của [`FakeHost`]: trước mỗi sự kiện `Harness` gọi [`FakeHost::begin_event`] (cổng cử chỉ), và
///   sự kiện nào xin đọc clipboard thì `PlatformEvent::ClipboardText` tới ngay sau nó, trước `RedrawRequested` kế.
///
/// `Harness::new` (hoặc [`HarnessBuilder::start`]) gửi `Resized` đầu tiên **một** lần và dựng khung đầu; các bộ đếm ([`Harness::redraw_count`],
/// [`Harness::view_count`], [`Harness::draw_count`]) tính từ sau khung đó.
pub struct Harness<A: Ui>
where
    A::Msg: Clone + 'static,
{
    app: UiApp<A>,
    host: FakeHost,
    /// Scope của lần `handle` gần nhất (`None` trước `Resized` đầu): `Harness::post` thuộc sự kiện đó.
    scope: Option<EventScope>,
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

    /// Experimental: Đổi hợp phím thoát focus của `UiApp` bên trong (xem [`UiApp::with_focus_escape`]).
    #[must_use]
    pub fn with_focus_escape(self, chord: Option<KeyChord>) -> Self {
        Self {
            app: self.app.with_focus_escape(chord),
            ..self
        }
    }

    /// Experimental: Đưa một sự kiện vào app; nếu app xin khung thì phát tiếp `RedrawRequested`. Sau khi app
    /// đã xin thoát ([`Harness::exited`]) thì bỏ qua mọi sự kiện, như vòng lặp headless của engine.
    pub fn send(&mut self, event: PlatformEvent) -> &mut Self {
        self.dispatch(event);
        self.drain_redraws();
        self
    }

    /// Experimental: Đưa một sự kiện vào app **không** phát `RedrawRequested` sau đó: mô phỏng sự kiện tới trước
    /// khung mà sự kiện trước đã xin (engine giao các sự kiện đang chờ trước khi vẽ). Yêu cầu vẽ còn treo tới
    /// [`Harness::send`] (hay hàm tiện ích dựng trên nó) hoặc [`Harness::render`] kế tiếp.
    pub fn send_before_redraw(&mut self, event: PlatformEvent) -> &mut Self {
        self.dispatch(event);
        self
    }

    /// Experimental: Đưa thông điệp widget vào app như thể widget vừa phát chúng trong **một** sự kiện
    /// (dùng cho tới khi U6 nối input thật).
    ///
    /// Clipboard: `post` chạy **sau** khi sự kiện gần nhất đã kết thúc ở host ([`FakeHost::end_event`]), với scope của lần
    /// `handle` gần nhất. Với host, lần xin đọc của nó (`UiCx::request_clipboard_text`) chịu cổng như một lượt riêng ngoài
    /// mọi sự kiện: không phải cử chỉ, nên câu trả lời là `Err(NotAllowed)` dù ngay sau một phím hay nút chuột (engine cho
    /// đọc khi `App::event` của phím đó gọi `handle` rồi `post`), và câu đó tới riêng, không gộp với câu mà sự kiện trước đã
    /// nhận. Sau một `ClipboardText`, `UiApp` bỏ lần xin của `post` (như engine bỏ lần xin trong `App::event` của câu trả
    /// lời) nên câu đó không tới ai. Muốn đọc trong cùng sự kiện như engine: dùng [`UiApp`] với [`FakeHost`] trực tiếp
    /// ([`FakeHost::begin_event`], [`UiApp::handle`], [`UiApp::post`] với scope nó trả, [`FakeHost::end_event`], rồi
    /// [`FakeHost::take_clipboard_answer`] và `handle(ClipboardText)`).
    pub fn post(&mut self, messages: impl IntoIterator<Item = A::Msg>) -> &mut Self {
        if !self.host.exited()
            && let Some(scope) = self.scope
        {
            self.app.post(scope, messages, &mut self.host);
            // `post` cũng có thể xin đọc clipboard (`UiCx`); câu trả lời tới ngay sau. Host đã đóng sự kiện gần nhất nên lần xin
            // ở ngoài cử chỉ (`Err(NotAllowed)`); `UiApp` ghi nhận nó vào sự kiện của scope (lần `handle` gần nhất), trừ khi sự
            // kiện đó là `ClipboardText`.
            self.deliver_clipboard_answer();
            self.drain_redraws();
        }
        self
    }

    /// Experimental: Nhấp nút chính vào giữa phần nhìn thấy của widget `id`: rê tới, nhấn, nhả. Phần nhìn thấy là vùng
    /// mà hit-test dùng (hộp giao clip của chỉ mục input, clip đó đã cắt theo cửa sổ), nên điểm nhấp
    /// luôn nằm trong cửa sổ và trong vùng hit-test chấp nhận. Nhấp theo toạ độ nên widget khác che lên trên sẽ nhận
    /// thay (đúng như người dùng).
    ///
    /// # Panics
    /// Nếu `id` không có trong cây của khung gần nhất, hoặc phần nhìn thấy rỗng (bị cắt hết, nằm ngoài cửa sổ, hay rộng
    /// hoặc cao 0): thông báo nêu id và vùng của nó. Muốn nhấp một điểm bất kỳ thì dùng [`Harness::click_at`].
    pub fn click(&mut self, id: &WidgetId) -> &mut Self {
        let region = self
            .app
            .effective_hit_rect(id)
            .unwrap_or_else(|| panic!("click: widget {id} không có trong cây của khung gần nhất"));
        let (x1, y1) = (region.origin.x, region.origin.y);
        let (x2, y2) = (x1 + region.size.width, y1 + region.size.height);
        // `!(rộng > 0 && cao > 0)`: NaN cũng là rỗng.
        assert!(
            region.size.width > 0.0 && region.size.height > 0.0,
            "click: widget {id} không có phần nào nhìn thấy trong cửa sổ (hộp ∩ clip ∩ cửa sổ = {region:?})"
        );
        self.click_at(Point::new((x1 + x2) / 2.0, (y1 + y2) / 2.0))
    }

    /// Experimental: Nhấp nút chính tại `p` (dp): rê tới, nhấn, nhả.
    pub fn click_at(&mut self, p: Point) -> &mut Self {
        self.hover(p);
        for state in [ButtonState::Pressed, ButtonState::Released] {
            self.send(PlatformEvent::PointerButton {
                button: PointerButton::Primary,
                state,
                position: p,
            });
        }
        self
    }

    /// Experimental: Nhấn rồi nhả một hợp phím như `"Ctrl+Shift+P"` hay `"Tab"` (cú pháp của
    /// [`KeyChord::parse`]). Chỉ gửi sự kiện phím, KHÔNG gửi `TextInput` (dùng [`Harness::type_text`]). Phím
    /// ký tự kèm Shift được gửi viết hoa, như bàn phím thật.
    ///
    /// # Panics
    /// Nếu `chord` không đọc được.
    // Không dựng `Modifiers` bằng literal (struct có thể mở rộng ở engine).
    #[allow(clippy::field_reassign_with_default)]
    pub fn press(&mut self, chord: &str) -> &mut Self {
        let chord = KeyChord::parse(chord)
            .unwrap_or_else(|e| panic!("press: hợp phím `{chord}` không hợp lệ: {e}"));
        let key = match chord.key() {
            ChordKey::Named(named) => Key::Named(*named),
            ChordKey::Char(c) if chord.shift() => Key::Character(c.to_uppercase()),
            ChordKey::Char(c) => Key::Character(c.clone()),
        };
        let mut modifiers = Modifiers::default();
        modifiers.ctrl = chord.ctrl();
        modifiers.shift = chord.shift();
        modifiers.alt = chord.alt();
        modifiers.logo = chord.logo();
        self.key_event(key, modifiers)
    }

    /// Experimental: Nhấn rồi nhả một phím có tên, không phím bổ trợ.
    pub fn key(&mut self, k: NamedKey) -> &mut Self {
        self.key_event(Key::Named(k), Modifiers::default())
    }

    /// Nhấn rồi nhả: phím vật lý do engine đoán theo bố cục US (`PlatformEvent::key`), cùng giá trị ở hai lần.
    fn key_event(&mut self, key: Key, modifiers: Modifiers) -> &mut Self {
        for state in [ButtonState::Pressed, ButtonState::Released] {
            self.send(PlatformEvent::key(key.clone(), state, false, modifiers));
        }
        self
    }

    /// Experimental: Gõ văn bản (một `TextInput`), như bàn phím hoặc IME đã chốt chữ.
    pub fn type_text(&mut self, s: &str) -> &mut Self {
        self.send(PlatformEvent::TextInput(s.to_owned()))
    }

    /// Experimental: Gửi một `ImePreedit` (chữ đang gõ dở của IME, kèm vùng con trỏ nếu có).
    pub fn ime_preedit(&mut self, text: &str, cursor: Option<(usize, usize)>) -> &mut Self {
        self.send(PlatformEvent::ImePreedit {
            text: text.to_owned(),
            cursor,
        })
    }

    /// Experimental: Rê con trỏ tới `p` (dp).
    pub fn hover(&mut self, p: Point) -> &mut Self {
        self.send(PlatformEvent::PointerMoved { position: p })
    }

    /// Experimental: Cuộn `lines` dòng theo chiều dọc tại `p`. Dấu theo engine/winit: dương là nội dung dời xuống
    /// (xem về đầu), âm là xem xuống cuối; muốn cuộn xuống cuối thì truyền số âm.
    pub fn scroll_at(&mut self, p: Point, lines: f32) -> &mut Self {
        self.send(PlatformEvent::Scroll {
            delta: ScrollDelta::Lines { x: 0.0, y: lines },
            position: p,
        })
    }

    /// Experimental: Đặt nội dung clipboard của host giả ([`FakeHost::put_clipboard`]).
    pub fn put_clipboard(&mut self, text: &str) -> &mut Self {
        self.host.put_clipboard(text);
        self
    }

    /// Experimental: Bật/tắt clipboard của host giả ([`FakeHost::set_clipboard_available`]).
    pub fn set_clipboard_available(&mut self, available: bool) -> &mut Self {
        self.host.set_clipboard_available(available);
        self
    }

    /// Experimental: Cách host giả áp lệnh ghi clipboard ([`FakeHost::set_clipboard_write`]).
    pub fn set_clipboard_write(&mut self, mode: FakeClipboardWrite) -> &mut Self {
        self.host.set_clipboard_write(mode);
        self
    }

    /// Experimental: Cửa sổ nhận hoặc mất focus.
    pub fn window_focus(&mut self, yes: bool) -> &mut Self {
        self.send(PlatformEvent::FocusChanged(yes))
    }

    /// Experimental: Widget đang giữ focus bàn phím.
    pub fn focused(&self) -> Option<WidgetId> {
        self.app.runtime().focused().cloned()
    }

    /// Experimental: Số lần nhấp liên tiếp của lần nhấn gần nhất (hẹn giờ 500 ms ảo).
    pub fn click_count(&self) -> u32 {
        self.app.click_count()
    }

    /// Experimental: Widget người dùng với tới được ở khung gần nhất (xem
    /// [`UiApp::interactive_ids`](crate::app::UiApp::interactive_ids): khi có modal chỉ gồm cây con của modal trên
    /// cùng), để đưa vào [`audit_targets`](crate::testing::audit_targets).
    pub fn interactive_ids(&self) -> Vec<WidgetId> {
        self.app.interactive_ids()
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

    /// Chỉ lượt đo hàng danh sách của một khung vẽ lại (`UiApp::measure_list_rows`, đúng hàm mà `redraw` gọi), không vẽ:
    /// để đo hiệu năng của riêng lượt đó (test trong crate).
    #[cfg(test)]
    pub(crate) fn measure_list_rows(&mut self) {
        self.app.measure_list_rows(&mut self.host);
    }

    /// Test: một `App::event` của engine gọi `handle(event)` rồi `post(messages)` với scope nó trả: host mở sự kiện
    /// (`FakeHost::begin_event`), `handle`, `post`, host đóng sự kiện (`FakeHost::end_event`), rồi câu trả lời clipboard
    /// của cả sự kiện (nếu có), rồi các khung như [`send`](Self::send). Khác [`post`](Self::post) gọi riêng: lần xin đọc của
    /// `post` ở đây nằm trong sự kiện của host (cử chỉ nếu `event` là phím hay nút chuột) và gộp với lần xin của `handle`.
    #[cfg(test)]
    pub(crate) fn send_with_post(
        &mut self,
        event: PlatformEvent,
        messages: impl IntoIterator<Item = A::Msg>,
    ) -> &mut Self {
        self.dispatch_with(event, Some(messages.into_iter().collect()));
        self.drain_redraws();
        self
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
        self.dispatch_with(event, None);
    }

    /// Như [`dispatch`](Self::dispatch); `messages` có thì `post` chúng với scope của `handle`, **trước** khi host đóng sự
    /// kiện (cùng một `App::event`).
    fn dispatch_with(&mut self, event: PlatformEvent, messages: Option<Vec<A::Msg>>) {
        if self.host.exited() {
            return;
        }
        let is_redraw = event == PlatformEvent::RedrawRequested;
        if is_redraw {
            // Như `pump` của engine: xử lý `RedrawRequested` là phục vụ mọi yêu cầu vẽ đang chờ (gộp thành
            // một); yêu cầu phát sinh trong chính khung này mới tạo khung kế tiếp.
            self.host.take_redraw_request();
        }
        self.host.begin_event(&event);
        let scope = self.app.handle(event.clone(), &mut self.host);
        self.scope = Some(scope);
        if let Some(messages) = messages {
            self.app.post(scope, messages, &mut self.host);
        }
        if is_redraw {
            self.redraws += 1;
        }
        if let Some(list) = self.host.end_event(&event) {
            self.draws += 1;
            self.presented = Some(list);
        }
        self.deliver_clipboard_answer();
    }

    /// Như engine: câu trả lời clipboard tới ngay sau sự kiện đã xin, trước khung kế. Xin trong lúc xử lý chính câu trả
    /// lời thì bị bỏ (`FakeHost`), nên không lặp.
    fn deliver_clipboard_answer(&mut self) {
        if let Some(answer) = self.host.take_clipboard_answer() {
            self.dispatch(PlatformEvent::ClipboardText(answer));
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

    /// Experimental: Đặt bản đo con trỏ của host cho ô nhập văn bản ([`FakeHost::set_caret_metrics`]).
    #[must_use]
    pub fn caret_metrics(
        mut self,
        metrics: impl crate::widgets::text_input::CaretMetrics + 'static,
    ) -> Self {
        self.host.set_caret_metrics(metrics);
        self
    }

    /// Experimental: Gửi `Resized` đầu tiên, dựng khung đầu và trả [`Harness`] (bộ đếm tính từ sau khung đó).
    pub fn start(self) -> Harness<A> {
        let mut harness = Harness {
            app: UiApp::new(self.app),
            host: self.host,
            scope: None,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::UiCx;
    use crate::components::Element;
    use crate::engine::clipboard::ClipboardError;
    use crate::runtime::EventFlow;
    use crate::widgets::text_input::TextInput;

    #[derive(Debug, Clone, PartialEq)]
    enum Msg {
        Edit(String),
        Ask,
    }

    /// Một ô nhập; `Msg::Ask` xin đọc clipboard qua `UiCx`; ghi lại mọi câu trả lời tới app.
    #[derive(Default)]
    struct Asker {
        text: String,
        answers: Vec<Result<String, ClipboardError>>,
    }

    impl Ui for Asker {
        type Msg = Msg;

        fn update(&mut self, msg: Msg) {
            if let Msg::Edit(text) = msg {
                self.text = text;
            }
        }

        fn on_message(&mut self, msg: Msg, cx: &mut UiCx<'_>) {
            match msg {
                Msg::Ask => cx.request_clipboard_text(),
                other => self.update(other),
            }
        }

        fn on_platform_event(&mut self, event: &PlatformEvent, _cx: &mut UiCx<'_>) -> EventFlow {
            if let PlatformEvent::ClipboardText(answer) = event {
                self.answers.push(answer.clone());
            }
            EventFlow::Continue
        }

        fn view(&self) -> Element<Msg> {
            Element::text_input(TextInput::new(self.text.clone(), Msg::Edit)).with_key("field")
        }
    }

    /// Ô `ab` có focus, clipboard `XY`.
    fn started() -> Harness<Asker> {
        let app = Asker {
            text: "ab".to_owned(),
            ..Asker::default()
        };
        let mut h = Harness::new(app, Size::new(300.0, 200.0));
        h.put_clipboard("XY");
        h.key(NamedKey::Tab);
        assert!(h.focused().is_some(), "ô có focus");
        h
    }

    /// Lần nhấn và lần nhả của `key`, kèm Ctrl khi `ctrl`.
    // Không dựng `Modifiers` bằng literal (struct có thể mở rộng ở engine).
    #[allow(clippy::field_reassign_with_default)]
    fn key_events(key: Key, ctrl: bool) -> [PlatformEvent; 2] {
        let mut m = Modifiers::default();
        m.ctrl = ctrl;
        [ButtonState::Pressed, ButtonState::Released]
            .map(|state| PlatformEvent::key(key.clone(), state, false, m))
    }

    /// Nên sửa của Codex uclip-r6 (uclip-fix5): `send_with_post` là một `App::event` gọi `handle` rồi `post`: host mở sự
    /// kiện, `handle`, `post`, host đóng sự kiện, rồi câu trả lời. (a) Ctrl+V và `post([xin đọc])`: lần xin của `post` trong
    /// cử chỉ được đọc, và **một** câu trả lời tới cả ô (dán) lẫn app. (b) Phím không xin gì (End) và `post([xin đọc])`: app
    /// nhận câu đọc được.
    #[test]
    fn send_with_post_reads_the_clipboard_in_the_same_event() {
        let cases = [
            ("a", Key::Character("v".into()), true, "abXY"),
            ("b", Key::Named(NamedKey::End), false, "ab"),
        ];
        for (name, key, ctrl, text) in cases {
            let mut h = started();
            let [pressed, released] = key_events(key, ctrl);
            h.send_with_post(pressed, [Msg::Ask]);
            h.send(released);
            assert_eq!(h.app().text, text, "({name}) chữ của ô");
            assert_eq!(
                h.app().answers,
                [Ok("XY".to_owned())],
                "({name}) câu app nhận"
            );
        }
    }

    /// `Harness::post` gọi riêng chạy **sau** khi sự kiện của host đã đóng: với host nó ở ngoài cử chỉ, nên lần xin đọc của
    /// nó bị từ chối (`Err(NotAllowed)`) dù ngay sau một phím, và câu của nó tới riêng, sau câu mà phím đã xin.
    #[test]
    fn a_standalone_post_reads_outside_the_gesture() {
        let mut h = started();
        let [pressed, released] = key_events(Key::Character("v".into()), true);
        h.send(pressed);
        h.post([Msg::Ask]);
        h.send(released);
        assert_eq!(h.app().text, "abXY");
        assert_eq!(h.app().answers, [Err(ClipboardError::NotAllowed)]);
    }
}
