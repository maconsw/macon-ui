//! [`FakeHost`]: môi trường giả cho [`UiHost`], dùng thời gian ảo.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::app::UiHost;
use crate::engine::Error;
use crate::engine::clipboard::{ClipboardError, MAX_CLIPBOARD_TEXT_BYTES};
use crate::engine::display_list::DisplayList;
use crate::engine::geometry::{Rect, Size};
use crate::engine::input::CursorIcon;
use crate::engine::platform::{PlatformEvent, RedrawMode, SystemTheme};
use crate::engine::scheduler::{Proxy, Scheduler, TimerId};
use crate::engine::text::TextStyle;
use crate::layouts::{FixedAdvanceMeasure, TextMeasure};
use crate::widgets::text_input::CaretMetrics;

/// Experimental: Cách clipboard giả của [`FakeHost`] áp một lệnh ghi đã nhận (`Ok`), để test mô phỏng hệ điều hành
/// ([`FakeHost::set_clipboard_write`]). Engine không báo lỗi ghi của hệ điều hành, nên cả ba đều trả `Ok`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum FakeClipboardWrite {
    /// Ghi đúng từng byte (mặc định).
    #[default]
    Store,
    /// Hệ điều hành từ chối mà không báo: nội dung cũ giữ nguyên, đọc lại thấy nội dung cũ. Nội dung cũ đúng bằng chuỗi
    /// đã ghi thì đọc lại vẫn khớp (cắt vẫn xoá, chữ vẫn có trong clipboard): đọc lại xác nhận nội dung lúc đọc.
    Ignore,
    /// Hệ điều hành chuẩn hoá xuống dòng: mỗi `\n` được lưu thành `\r\n`.
    CrLf,
}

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
/// Clipboard trong bộ nhớ (bắt đầu rỗng) theo luật của `Context` được ghim, để test được luật của ô nhập mà không chạm
/// clipboard của hệ thống:
/// - ghi ([`UiHost::set_clipboard_text`]): `Err(TooLarge)` quá `MAX_CLIPBOARD_TEXT_BYTES`; cửa sổ không focus thì lệnh bị bỏ
///   mà vẫn `Ok`, như engine. Khác engine: ghi có hiệu lực ngay (engine áp sau sự kiện; lần ghi cuối thắng ở cả hai), và
///   [`FakeHost::set_clipboard_available`]`(false)` cho `Err(Unavailable)` (host không có clipboard).
///   [`FakeHost::set_clipboard_write`] mô phỏng hệ điều hành bỏ lệnh ghi mà không báo, hay chuẩn hoá xuống dòng;
/// - đọc ([`UiHost::request_clipboard_text`]): chỉ được khi yêu cầu gửi trong lúc xử lý `Key` hay `PointerButton` mà
///   [`FakeHost::begin_event`] đã báo, và cửa sổ có focus (theo `FocusChanged` cuối mà `begin_event` thấy); không thì
///   `Err(NotAllowed)`. Rỗng: `Err(NotText)`; tắt: `Err(Unavailable)`. Thứ tự ưu tiên khi nhiều lỗi cùng đúng: `NotAllowed`
///   (xét lúc xin), rồi `Unavailable`, `TooLarge`, `NotText` (xét lúc lấy câu trả lời): lần xin ngoài cử chỉ hay khi cửa sổ
///   mất focus là `Err(NotAllowed)` cả khi clipboard tắt. Nhiều lần xin trong một sự kiện: một câu trả lời; xin
///   trong lúc xử lý `ClipboardText`: bị bỏ. Câu trả lời lấy bằng [`FakeHost::take_clipboard_answer`];
///   [`Harness`](crate::testing::Harness) giao nó ngay sau sự kiện đã xin, như engine.
///
/// `Debug` chỉ in độ dài của clipboard, không in nội dung.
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
    /// Mọi lần gọi `set_ime_allowed`, theo thứ tự.
    ime_allowed: Vec<bool>,
    redraw_requested: bool,
    exited: bool,
    system_theme: Option<SystemTheme>,
    mode: RedrawMode,
    clipboard: FakeClipboard,
}

/// Clipboard trong bộ nhớ của [`FakeHost`] và cổng cử chỉ, focus của engine (luật ở tài liệu của `FakeHost`).
#[derive(Default)]
struct FakeClipboard {
    text: Option<String>,
    /// [`FakeHost::set_clipboard_available`]`(false)`.
    unavailable: bool,
    /// [`FakeHost::set_clipboard_write`].
    write: FakeClipboardWrite,
    /// Sự kiện đang xử lý là `Key` hay `PointerButton` (đặt ở `begin_event`, xoá ở `end_event`).
    gesture: bool,
    /// Sự kiện đang xử lý là `ClipboardText`: lần xin đọc bị bỏ.
    answering: bool,
    /// `FocusChanged(false)` là lần đổi focus cuối mà `begin_event` thấy.
    unfocused: bool,
    /// Đã xin đọc trong sự kiện này; giá trị: lần xin có được phép không (cử chỉ và cửa sổ có focus).
    read: Option<bool>,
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
            ime_allowed: Vec::new(),
            redraw_requested: false,
            exited: false,
            system_theme: None,
            mode: RedrawMode::OnDemand,
            clipboard: FakeClipboard::default(),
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
        self.clipboard.gesture = false;
        self.clipboard.answering = false;
        let list = self.pending_draw.take()?;
        if matches!(event, PlatformEvent::RedrawRequested) {
            Some(list)
        } else {
            self.redraw_requested = true;
            None
        }
    }

    /// Experimental: Mọi lần gọi [`UiHost::set_ime_allowed`], theo thứ tự. Host giả chỉ ghi lại: nó không tự phát sự kiện
    /// IME nào khi IME bị tắt.
    pub fn ime_allowed_calls(&self) -> &[bool] {
        &self.ime_allowed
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

    /// Experimental: Đặt giá trị của [`UiHost::system_theme`] (mặc định `None`). Không phát sự kiện nào.
    pub fn set_system_theme(&mut self, theme: Option<SystemTheme>) {
        self.system_theme = theme;
    }

    /// Experimental: Chế độ vẽ hiện tại (mặc định `RedrawMode::OnDemand`).
    pub fn redraw_mode(&self) -> RedrawMode {
        self.mode
    }

    /// Experimental: Số hẹn giờ đang chờ.
    pub fn pending_timers(&self) -> usize {
        self.scheduler.len()
    }

    /// Experimental: Mô phỏng đầu một sự kiện của engine: gọi **trước** khi đưa `event` vào UI (cặp với
    /// [`FakeHost::end_event`]). Phần clipboard: `Key` và `PointerButton` là cử chỉ (đọc được tới `end_event`),
    /// `ClipboardText` thì lần xin đọc bị bỏ, `FocusChanged` đặt focus của cửa sổ. Không gọi thì mọi lần đọc là
    /// `Err(NotAllowed)`, như engine ngoài cử chỉ. Ngoài clipboard: `SystemThemeChanged` đặt giá trị của
    /// [`UiHost::system_theme`], như engine. [`Harness`](crate::testing::Harness) gọi nó trước mỗi sự kiện.
    pub fn begin_event(&mut self, event: &PlatformEvent) {
        let clipboard = &mut self.clipboard;
        clipboard.gesture = matches!(
            event,
            PlatformEvent::Key { .. } | PlatformEvent::PointerButton { .. }
        );
        clipboard.answering = matches!(event, PlatformEvent::ClipboardText(_));
        if let PlatformEvent::FocusChanged(focused) = event {
            clipboard.unfocused = !*focused;
        }
        if let PlatformEvent::SystemThemeChanged { theme } = event {
            self.system_theme = Some(*theme);
        }
    }

    /// Experimental: Câu trả lời của lần xin đọc clipboard đang chờ (lấy xong thì xoá), tính từ clipboard **lúc này**;
    /// `None` nếu không có lần xin nào. Engine giao nó bằng `PlatformEvent::ClipboardText` ngay sau sự kiện đã xin. Lỗi
    /// theo thứ tự ưu tiên: `Err(NotAllowed)` nếu lần xin ở ngoài cử chỉ hay khi cửa sổ mất focus (cổng xét lúc xin), rồi
    /// `Err(Unavailable)` nếu clipboard đang tắt ([`set_clipboard_available`](Self::set_clipboard_available)), rồi
    /// `Err(TooLarge)` quá `MAX_CLIPBOARD_TEXT_BYTES`, rồi `Err(NotText)` khi rỗng.
    pub fn take_clipboard_answer(&mut self) -> Option<Result<String, ClipboardError>> {
        let clipboard = &mut self.clipboard;
        let allowed = clipboard.read.take()?;
        Some(if !allowed {
            Err(ClipboardError::NotAllowed)
        } else if clipboard.unavailable {
            Err(ClipboardError::Unavailable)
        } else {
            match &clipboard.text {
                Some(text) if text.len() > MAX_CLIPBOARD_TEXT_BYTES => {
                    Err(ClipboardError::TooLarge { len: text.len() })
                }
                Some(text) if !text.is_empty() => Ok(text.clone()),
                _ => Err(ClipboardError::NotText),
            }
        })
    }

    /// Experimental: Nội dung clipboard trong bộ nhớ (`None` khi chưa có gì).
    pub fn clipboard(&self) -> Option<&str> {
        self.clipboard.text.as_deref()
    }

    /// Experimental: Đặt nội dung clipboard như một chương trình khác vừa chép (không qua cổng nào).
    pub fn put_clipboard(&mut self, text: impl Into<String>) {
        self.clipboard.text = Some(text.into());
    }

    /// Experimental: `false`: host như không có clipboard (nội dung giữ nguyên): ghi `Err(Unavailable)`; đọc
    /// `Err(Unavailable)` khi lần xin qua được cổng cử chỉ và focus, còn lần xin ngoài cử chỉ hay khi cửa sổ mất focus vẫn
    /// `Err(NotAllowed)` (thứ tự ở [`take_clipboard_answer`](Self::take_clipboard_answer)). `true` (mặc định): bình thường.
    pub fn set_clipboard_available(&mut self, available: bool) {
        self.clipboard.unavailable = !available;
    }

    /// Experimental: Cách áp các lệnh ghi đã nhận từ nay ([`FakeClipboardWrite`]; mặc định `Store`). Không đổi lỗi đồng
    /// bộ (`Unavailable`, `TooLarge`) hay luật focus của lệnh ghi.
    pub fn set_clipboard_write(&mut self, mode: FakeClipboardWrite) {
        self.clipboard.write = mode;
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
            .field(
                "clipboard_bytes",
                &self.clipboard.text.as_ref().map(String::len),
            )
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

    fn set_ime_allowed(&mut self, allowed: bool) {
        self.ime_allowed.push(allowed);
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

    fn system_theme(&self) -> Option<SystemTheme> {
        self.system_theme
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

    fn set_clipboard_text(&mut self, text: String) -> Result<(), ClipboardError> {
        let clipboard = &mut self.clipboard;
        if clipboard.unavailable {
            return Err(ClipboardError::Unavailable);
        }
        if text.len() > MAX_CLIPBOARD_TEXT_BYTES {
            return Err(ClipboardError::TooLarge { len: text.len() });
        }
        // Engine: lệnh ghi bị bỏ khi cửa sổ không focus, và lời gọi vẫn `Ok`.
        if !clipboard.unfocused {
            match clipboard.write {
                FakeClipboardWrite::Store => clipboard.text = Some(text),
                FakeClipboardWrite::Ignore => {}
                FakeClipboardWrite::CrLf => clipboard.text = Some(text.replace('\n', "\r\n")),
            }
        }
        Ok(())
    }

    fn request_clipboard_text(&mut self) {
        let clipboard = &mut self.clipboard;
        if !clipboard.answering {
            clipboard.read = Some(clipboard.gesture && !clipboard.unfocused);
        }
    }
}
