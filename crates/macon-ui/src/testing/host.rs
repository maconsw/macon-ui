//! [`FakeHost`]: môi trường giả cho [`UiHost`], dùng thời gian ảo.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::app::UiHost;
use crate::engine::Error;
use crate::engine::clipboard::ClipboardError;
use crate::engine::display_list::DisplayList;
use crate::engine::geometry::{Rect, Size};
use crate::engine::input::CursorIcon;
use crate::engine::platform::{PlatformEvent, RedrawMode};
use crate::engine::scheduler::{Proxy, Scheduler, TimerId};
use crate::engine::text::TextStyle;
use crate::layouts::{FixedAdvanceMeasure, TextMeasure};
use crate::widgets::text_input::CaretMetrics;

/// Experimental: Một hẹn giờ đã đến hạn khi [`FakeHost::advance`] chạy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum FiredTimer {
    /// Hẹn tạo bằng `set_timer_after`: app nhận `PlatformEvent::Timer(id)`.
    Notify(TimerId),
    /// Hẹn tạo bằng `request_redraw_after`: app nhận `PlatformEvent::RedrawRequested`.
    Redraw(TimerId),
}

/// Experimental: Môi trường giả của UI. Đo chữ bằng một [`TextMeasure`] (mặc định
/// [`FixedAdvanceMeasure`]), thời gian ảo chỉ tiến khi gọi [`FakeHost::advance`], ghi lại các lệnh UI đã
/// gửi (vẽ, con trỏ, vùng IME, yêu cầu vẽ lại, thoát, chế độ vẽ).
///
/// Mọi `TimerId` do cùng một `Scheduler` thật của engine cấp nên duy nhất trong một `FakeHost`. `proxy()`
/// luôn `None` (engine không cho dựng `Proxy` từ ngoài).
pub struct FakeHost {
    measure: Box<dyn TextMeasure>,
    caret: Option<Box<dyn CaretMetrics>>,
    /// Thế hệ chữ trả ở [`UiHost::text_generation`]: tăng mỗi lần bản đo chữ hay bản đo con trỏ đổi.
    text_generation: u64,
    now: Instant,
    scheduler: Scheduler,
    kinds: HashMap<TimerId, bool>,
    pending_draw: Option<DisplayList>,
    cursor: CursorIcon,
    ime_area: Option<Rect>,
    redraw_requested: bool,
    exited: bool,
    mode: RedrawMode,
}

impl FakeHost {
    /// Experimental: Host giả với bản đo chữ mặc định ([`FixedAdvanceMeasure::default`]).
    pub fn new() -> Self {
        Self::with_measure(FixedAdvanceMeasure::default())
    }

    /// Experimental: Host giả với bản đo chữ tuỳ chọn.
    pub fn with_measure(m: impl TextMeasure + 'static) -> Self {
        Self {
            measure: Box::new(m),
            caret: None,
            text_generation: 0,
            now: Instant::now(),
            scheduler: Scheduler::new(),
            kinds: HashMap::new(),
            pending_draw: None,
            cursor: CursorIcon::Default,
            ime_area: None,
            redraw_requested: false,
            exited: false,
            mode: RedrawMode::OnDemand,
        }
    }

    /// Đổi bản đo chữ, giữ nguyên mọi trạng thái khác (hẹn giờ, vùng IME, con trỏ...). Thế hệ chữ tăng (kết quả đo
    /// có thể khác cho cùng chuỗi), như [`FakeHost::set_caret_metrics`].
    pub(crate) fn set_measure(&mut self, m: impl TextMeasure + 'static) {
        self.measure = Box::new(m);
        self.bump_text_generation();
    }

    /// Experimental: Đặt bản đo con trỏ mà host trả ở [`UiHost::caret_metrics`] (mặc định không có: `UiApp` đo bằng
    /// [`MeasureCaret`](crate::widgets::text_input::MeasureCaret) trên bản đo chữ của host). Đặt được bất kỳ lúc nào: thế
    /// hệ chữ của host ([`UiHost::text_generation`]) tăng, nên `UiApp` không dùng lại bảng vị trí con trỏ đã đo bằng bản
    /// đo cũ (Codex u8b-r6 #2) mà đo lại ở khung kế.
    pub fn set_caret_metrics(&mut self, metrics: impl CaretMetrics + 'static) {
        self.caret = Some(Box::new(metrics));
        self.bump_text_generation();
    }

    /// Bản đo (chữ hay con trỏ) vừa đổi: mọi kết quả đo đã nhớ theo thế hệ chữ cũ hết hiệu lực.
    fn bump_text_generation(&mut self) {
        self.text_generation = self.text_generation.wrapping_add(1);
    }

    /// Experimental: Thời điểm ảo hiện tại.
    pub fn now(&self) -> Instant {
        self.now
    }

    /// Experimental: Tiến thời gian ảo thêm `by` và trả các hẹn đã đến hạn, theo hạn rồi thứ tự tạo (đã gỡ
    /// khỏi hàng đợi). Nếu `now + by` tràn `Instant` thì thời gian ảo giữ nguyên.
    pub fn advance(&mut self, by: Duration) -> Vec<FiredTimer> {
        let to = self.now.checked_add(by).unwrap_or(self.now);
        self.advance_to(to)
    }

    /// Experimental: Hạn của hẹn giờ sớm nhất còn hiệu lực (`None` nếu không còn hẹn nào).
    pub fn next_deadline(&mut self) -> Option<Instant> {
        self.scheduler.next_deadline()
    }

    /// Experimental: Đưa thời gian ảo tới `to` (không bao giờ lùi: `to` cũ hơn `now` thì giữ `now`) và trả
    /// các hẹn đã đến hạn như [`FakeHost::advance`]. [`Harness::advance`](crate::testing::Harness::advance)
    /// dùng để bước tới từng hạn một.
    pub fn advance_to(&mut self, to: Instant) -> Vec<FiredTimer> {
        self.now = self.now.max(to);
        self.scheduler
            .take_due(self.now)
            .into_iter()
            .map(|id| {
                if self.kinds.remove(&id).unwrap_or(false) {
                    FiredTimer::Redraw(id)
                } else {
                    FiredTimer::Notify(id)
                }
            })
            .collect()
    }

    /// Experimental: Đã có `request_redraw` kể từ lần lấy trước chưa; lấy xong thì xoá cờ.
    pub fn take_redraw_request(&mut self) -> bool {
        std::mem::take(&mut self.redraw_requested)
    }

    /// Experimental: `DisplayList` sẽ được áp dụng: lần `draw` gần nhất chưa lấy. Giống `Context::draw` của
    /// engine, mỗi lần `draw` thay thế lần trước (gọi lần cuối thắng), nên nhiều lần `draw` trong cùng một
    /// sự kiện chỉ còn lệnh cuối. Fake không giữ lịch sử các lần `draw` đã bị thay. Danh sách này chưa phải đã
    /// present: xem [`FakeHost::end_event`].
    pub fn pending_draw(&self) -> Option<&DisplayList> {
        self.pending_draw.as_ref()
    }

    /// Experimental: Lấy `DisplayList` đang chờ (xem [`FakeHost::pending_draw`]) và xoá nó, không xét loại
    /// sự kiện. Đây chỉ là truy cập thô: engine thật không present mọi sự kiện, nên để mô phỏng present
    /// hãy dùng [`FakeHost::end_event`].
    pub fn take_draw(&mut self) -> Option<DisplayList> {
        self.pending_draw.take()
    }

    /// Experimental: Mô phỏng ranh giới cuối một sự kiện của engine (`settle()` của engine): gọi sau khi
    /// đã đưa `event` vào UI. Lệnh `draw` chỉ được present trong `RedrawRequested`: ở đó trả về
    /// `DisplayList` được present (lần `draw` cuối). Ở sự kiện khác, engine không present mà hẹn một
    /// `RedrawRequested`: danh sách bị bỏ, cờ của [`FakeHost::take_redraw_request`] được đặt và trả `None`.
    /// Không có `draw` nào trong sự kiện thì trả `None` (engine giữ khung trước). Fake không mô phỏng
    /// `Context::clear`.
    pub fn end_event(&mut self, event: &PlatformEvent) -> Option<DisplayList> {
        let list = self.pending_draw.take()?;
        if matches!(event, PlatformEvent::RedrawRequested) {
            Some(list)
        } else {
            self.redraw_requested = true;
            None
        }
    }

    /// Experimental: Vùng IME đặt gần nhất.
    pub fn ime_area(&self) -> Option<Rect> {
        self.ime_area
    }

    /// Experimental: Hình con trỏ hiện tại (mặc định `CursorIcon::Default`).
    pub fn cursor(&self) -> CursorIcon {
        self.cursor
    }

    /// Experimental: UI đã gọi `exit` chưa.
    pub fn exited(&self) -> bool {
        self.exited
    }

    /// Experimental: Chế độ vẽ hiện tại (mặc định `RedrawMode::OnDemand`).
    pub fn redraw_mode(&self) -> RedrawMode {
        self.mode
    }

    /// Experimental: Số hẹn giờ đang chờ.
    pub fn pending_timers(&self) -> usize {
        self.scheduler.len()
    }

    /// Experimental: Mô phỏng đầu một sự kiện của engine (cổng cử chỉ và focus cửa sổ của clipboard).
    pub fn begin_event(&mut self, event: &PlatformEvent) {
        let _ = event;
    }

    /// Experimental: Câu trả lời đang chờ của lần xin đọc clipboard trong sự kiện vừa xong.
    pub fn take_clipboard_answer(&mut self) -> Option<Result<String, ClipboardError>> {
        None
    }

    /// Experimental: Nội dung clipboard trong bộ nhớ.
    pub fn clipboard(&self) -> Option<&str> {
        None
    }

    /// Experimental: Đặt nội dung clipboard như một chương trình khác vừa chép.
    pub fn put_clipboard(&mut self, text: impl Into<String>) {
        let _ = text.into();
    }

    /// Experimental: Bật/tắt clipboard của host.
    pub fn set_clipboard_available(&mut self, available: bool) {
        let _ = available;
    }

    fn after(&mut self, delay: Duration, redraw: bool) -> Result<TimerId, Error> {
        let id = self.scheduler.after(self.now, delay)?;
        self.kinds.insert(id, redraw);
        Ok(id)
    }
}

impl Default for FakeHost {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for FakeHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FakeHost")
            .field("pending_timers", &self.scheduler.len())
            .field("pending_draw", &self.pending_draw.is_some())
            .field("cursor", &self.cursor)
            .field("caret_metrics", &self.caret.is_some())
            .field("ime_area", &self.ime_area)
            .field("redraw_requested", &self.redraw_requested)
            .field("exited", &self.exited)
            .field("mode", &self.mode)
            .finish_non_exhaustive()
    }
}

impl TextMeasure for FakeHost {
    fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
        self.measure.measure(text, style)
    }
}

impl UiHost for FakeHost {
    fn measure_text(&mut self, text: &str, style: &TextStyle) -> Size {
        self.measure.measure(text, style)
    }

    fn request_redraw(&mut self) {
        self.redraw_requested = true;
    }

    fn request_redraw_after(&mut self, delay: Duration) -> Result<TimerId, Error> {
        self.after(delay, true)
    }

    fn set_timer_after(&mut self, delay: Duration) -> Result<TimerId, Error> {
        self.after(delay, false)
    }

    fn cancel_timer(&mut self, id: TimerId) -> bool {
        let removed = self.scheduler.cancel(id);
        if removed {
            self.kinds.remove(&id);
        }
        removed
    }

    fn set_redraw_mode(&mut self, mode: RedrawMode) {
        self.mode = mode;
    }

    fn draw(&mut self, list: DisplayList) {
        // Engine: `commands.list = Some(list)` — lần gọi sau ghi đè lần trước.
        self.pending_draw = Some(list);
    }

    fn set_cursor(&mut self, icon: CursorIcon) {
        self.cursor = icon;
    }

    fn set_ime_cursor_area(&mut self, area: Rect) -> Result<(), Error> {
        let finite = [
            area.origin.x,
            area.origin.y,
            area.size.width,
            area.size.height,
        ]
        .iter()
        .all(|v| v.is_finite());
        if !finite || area.size.width < 0.0 || area.size.height < 0.0 {
            return Err(Error::InvalidSize(format!(
                "IME cursor area must be finite with non-negative size: {area:?}"
            )));
        }
        self.ime_area = Some(area);
        Ok(())
    }

    fn proxy(&self) -> Option<Proxy> {
        None
    }

    fn exit(&mut self) {
        self.exited = true;
    }

    fn text_generation(&self) -> u64 {
        self.text_generation
    }

    fn caret_metrics(&mut self) -> Option<&mut dyn CaretMetrics> {
        match &mut self.caret {
            Some(metrics) => Some(metrics.as_mut() as &mut dyn CaretMetrics),
            None => None,
        }
    }
}
