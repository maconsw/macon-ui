//! Cầu nối giữa lớp UI và vòng lặp của engine.
//!
//! [`UiHost`] gom mọi thứ UI cần từ môi trường chạy (đo chữ, hẹn giờ, vẽ, con trỏ, IME). Lý do tồn tại:
//! `Context` của engine **không dựng được** từ ngoài engine, nên logic UI nhận `&mut dyn UiHost` thay vì
//! `&mut Context`. Nhờ vậy layout, vẽ, sự kiện và focus đều test được bằng CPU với
//! [`FakeHost`](crate::testing::FakeHost), không cần font hay GPU.
//!
//! [`UiApp`] cài `engine::platform::App` cho một [`Ui`] và là lõi của vòng lặp UI; [`run`] mở cửa sổ và chạy
//! nó. Mỗi khung đi qua đường ống `view → reconcile → layout → paint → draw`:
//! - `view` chỉ chạy **lười**, ở `RedrawRequested` khi có thay đổi (`dirty`), nhiều nhất một lần mỗi khung;
//! - `RedrawRequested` gọi `draw` mỗi khung khi [`UiApp::with_draw`] là `true` (mặc định), kể cả khi danh sách
//!   vẽ không đổi so với khung trước (chủ dự án chưa cho áp dụng tối ưu bỏ qua `draw`); `with_draw(false)`
//!   bỏ lời gọi đó (view, layout và paint vẫn chạy);
//! - `Woken`, `Frame` và `Timer` của app không tự xin khung mới: app tự hẹn khung qua [`UiCx`].
//!
//! Sự kiện input (con trỏ, phím, văn bản, IME) đi vào cây widget trước (hit-test, hover, nhấp, focus, phím
//! tắt; thứ tự đầy đủ ở `dispatch`); phần widget không nhận mới chuyển tới [`Ui::on_platform_event`]. Canvas
//! nhận phần của nó qua bộ nhận riêng (`Canvas::on_event`), không qua `on_platform_event`.
//! Chưa hỗ trợ đổi tiêu đề cửa sổ (chờ `set_title` ở engine).

use std::collections::HashSet;
use std::fmt;
use std::time::Duration;

use crate::components::Element;
use crate::dispatch::{self, Env, FocusIndex, InputIndex, InputState, Routed};
use crate::engine::Error;
use crate::engine::display_list::DisplayList;
use crate::engine::geometry::{Rect, Size};
use crate::engine::input::{ButtonState, CursorIcon};
use crate::engine::platform::{self, App, Context, PlatformEvent, RedrawMode, WindowConfig};
use crate::engine::scheduler::{Proxy, TimerId};
use crate::engine::text::{TextStyle, TextSystem};
use crate::id::WidgetId;
use crate::keyboard::PendingFocus;
use crate::layouts::{LayoutError, LayoutInput, LayoutTree, TextMeasure, layout};
use crate::paint::{PaintError, PaintInput, paint};
use crate::runtime::{EventFlow, KeyPress, ReconcileError, Ui, UiRuntime};
use crate::shortcuts::KeyChord;
use crate::themes::Theme;

/// Experimental: Môi trường mà UI chạy trong đó. `Context` của engine cài trait này (mỗi hàm uỷ quyền
/// một dòng); [`FakeHost`](crate::testing::FakeHost) là bản giả cho test.
///
/// Trait này **không kín** (bên ngoài crate được phép cài), nên method thêm sau này phải có cài đặt mặc
/// định, nếu không sẽ phá mọi `impl` có sẵn.
pub trait UiHost {
    /// Kích thước (dp) của `text` khi dàn theo `style`.
    fn measure_text(&mut self, text: &str, style: &TextStyle) -> Size;
    /// Yêu cầu một khung `RedrawRequested` nữa.
    fn request_redraw(&mut self);
    /// Hẹn một khung `RedrawRequested` sau `delay`. Lỗi `Error::Budget` nếu tràn hạn hoặc quá nhiều hẹn.
    fn request_redraw_after(&mut self, delay: Duration) -> Result<TimerId, Error>;
    /// Hẹn một `PlatformEvent::Timer(id)` sau `delay` (một lần).
    fn set_timer_after(&mut self, delay: Duration) -> Result<TimerId, Error>;
    /// Huỷ hẹn giờ chưa bắn; `false` nếu id lạ, đã bắn hoặc đã huỷ.
    fn cancel_timer(&mut self, id: TimerId) -> bool;
    /// Đổi chế độ vẽ.
    fn set_redraw_mode(&mut self, mode: RedrawMode);
    /// Đặt display list cho khung hiện tại.
    fn draw(&mut self, list: DisplayList);
    /// Đặt hình con trỏ chuột.
    fn set_cursor(&mut self, icon: CursorIcon);
    /// Báo vùng (dp) của con trỏ nhập liệu cho cửa sổ gợi ý của IME. Lỗi nếu vùng không hữu hạn hoặc
    /// kích thước âm.
    fn set_ime_cursor_area(&mut self, area: Rect) -> Result<(), Error>;
    /// Tay cầm để luồng nền đánh thức vòng lặp. `Context`: `Some`; `FakeHost`: `None`.
    fn proxy(&self) -> Option<Proxy>;
    /// Thoát vòng lặp.
    fn exit(&mut self);
}

impl UiHost for Context<'_> {
    fn measure_text(&mut self, text: &str, style: &TextStyle) -> Size {
        Context::measure_text(self, text, style)
    }
    fn request_redraw(&mut self) {
        Context::request_redraw(self);
    }
    fn request_redraw_after(&mut self, delay: Duration) -> Result<TimerId, Error> {
        Context::request_redraw_after(self, delay)
    }
    fn set_timer_after(&mut self, delay: Duration) -> Result<TimerId, Error> {
        Context::set_timer_after(self, delay)
    }
    fn cancel_timer(&mut self, id: TimerId) -> bool {
        Context::cancel_timer(self, id)
    }
    fn set_redraw_mode(&mut self, mode: RedrawMode) {
        Context::set_redraw_mode(self, mode);
    }
    fn draw(&mut self, list: DisplayList) {
        Context::draw(self, list);
    }
    fn set_cursor(&mut self, icon: CursorIcon) {
        Context::set_cursor(self, icon);
    }
    fn set_ime_cursor_area(&mut self, area: Rect) -> Result<(), Error> {
        Context::set_ime_cursor_area(self, area)
    }
    fn proxy(&self) -> Option<Proxy> {
        Some(Context::proxy(self))
    }
    fn exit(&mut self) {
        Context::exit(self);
    }
}

impl TextMeasure for Context<'_> {
    fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
        self.measure_text(text, style)
    }
}

/// Cho phép truyền `&mut dyn UiHost` thẳng vào [`layout`], không cần biết host
/// thật hay giả.
impl TextMeasure for dyn UiHost + '_ {
    fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
        self.measure_text(text, style)
    }
}

impl TextMeasure for TextSystem {
    fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
        TextSystem::measure(self, text, style)
    }
}

// ---------------------------------------------------------------------------------------------
// UiCx
// ---------------------------------------------------------------------------------------------

/// Experimental: Ngữ cảnh mà [`Ui`] nhận ở `on_message`, `on_key` và `on_platform_event`: hẹn giờ, đánh thức
/// từ luồng nền, thoát, vùng IME, focus. Chỉ `UiApp` dựng được (trường riêng tư).
///
/// Hẹn giờ tạo qua `UiCx` là hẹn giờ **của app**: đến hạn thì app nhận `PlatformEvent::Timer(id)` ở
/// `on_platform_event`. Hẹn giờ nội bộ của UI (như nhận diện nhấp đúp ở U6) không bao giờ tới app.
pub struct UiCx<'a> {
    host: &'a mut dyn UiHost,
    dirty: &'a mut bool,
    ime_area: &'a mut Option<Rect>,
    viewport: Size,
    scale_factor: f32,
    runtime: &'a mut UiRuntime,
    focus: &'a FocusIndex,
    /// Yêu cầu focus đang chờ: chủ là máy trạng thái bàn phím (`crate::keyboard`), `UiCx` chỉ mượn.
    pending_focus: &'a mut PendingFocus,
    target: Option<&'a WidgetId>,
}

impl fmt::Debug for UiCx<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UiCx")
            .field("viewport", &self.viewport)
            .field("scale_factor", &self.scale_factor)
            .finish_non_exhaustive()
    }
}

impl UiCx<'_> {
    /// Experimental: Đánh dấu `view` phải dựng lại và xin một khung. Nhiều lần gọi trong cùng một sự kiện
    /// vẫn chỉ ra một khung.
    pub fn request_redraw(&mut self) {
        *self.dirty = true;
        self.host.request_redraw();
    }

    /// Experimental: Đánh dấu `view` phải dựng lại và hẹn một khung sau `delay`. Lỗi `Error::Budget` nếu
    /// tràn hạn hoặc quá nhiều hẹn. Dùng để gộp khung (ví dụ nhiều `Woken` dồn lại thành một khung).
    pub fn request_redraw_after(&mut self, delay: Duration) -> Result<TimerId, Error> {
        *self.dirty = true;
        self.host.request_redraw_after(delay)
    }

    /// Experimental: Hẹn `PlatformEvent::Timer(id)` tới `Ui::on_platform_event` sau `delay` (một lần).
    pub fn set_timer_after(&mut self, delay: Duration) -> Result<TimerId, Error> {
        self.host.set_timer_after(delay)
    }

    /// Experimental: Huỷ hẹn giờ chưa bắn; `false` nếu id lạ, đã bắn hoặc đã huỷ.
    pub fn cancel_timer(&mut self, id: TimerId) -> bool {
        self.host.cancel_timer(id)
    }

    /// Experimental: Đánh dấu `view` phải dựng lại ở khung kế tiếp, KHÔNG tự xin khung.
    pub fn invalidate(&mut self) {
        *self.dirty = true;
    }

    /// Experimental: Tay cầm để luồng nền đánh thức vòng lặp (`Some` khi chạy trên engine thật).
    pub fn proxy(&self) -> Option<Proxy> {
        self.host.proxy()
    }

    /// Experimental: Thoát vòng lặp.
    pub fn exit(&mut self) {
        self.host.exit();
    }

    /// Experimental: Hệ số tỉ lệ hiện tại (pixel vật lý trên dp); 1.0 cho tới khi có `Resized`.
    pub fn scale_factor(&self) -> f32 {
        self.scale_factor
    }

    /// Experimental: Kích thước vùng vẽ (dp) từ `Resized` gần nhất; `0 x 0` cho tới khi có.
    pub fn viewport(&self) -> Size {
        self.viewport
    }

    /// Experimental: Widget đang giữ focus bàn phím (`None` nếu không có), ngay lúc này. Để biết một phím,
    /// `TextInput` hay `Ime*` mà `on_platform_event` vừa nhận được gửi tới widget nào, dùng
    /// [`UiCx::event_target`], không phải hàm này: hai giá trị khác nhau khi focus đã đổi giữa lần nhấn và lần
    /// nhả, hay do chính thông điệp mà lần nhấn phát ra.
    pub fn focused(&self) -> Option<&WidgetId> {
        self.runtime.focused()
    }

    /// Experimental: Widget mà sự kiện đang được xử lý ở `Ui::on_platform_event` được gửi tới: phím, lần
    /// lặp, lần nhả, `TextInput` và `Ime*` do widget "app đóng vai" (focus được, không hành vi riêng)
    /// chuyển tiếp. App đóng vai widget dùng nó để biết đích. Quy tắc: nhấn, lặp và nhả của một phím cùng
    /// đích là widget đã nhận lần nhấn (dù focus đã đổi giữa chừng; widget bị xóa trong lúc giữ thì lần nhả bị
    /// bỏ); `TextInput` đi kèm một lần nhấn tới cùng đích với lần nhấn đó; `Ime*` và văn bản không đi kèm phím
    /// tới widget đang focus. `None` với mọi sự kiện khác, và ngoài `on_platform_event`.
    pub fn event_target(&self) -> Option<&WidgetId> {
        self.target
    }

    /// Experimental: Chuyển focus bàn phím tới widget `id` (xin một khung để vẽ vòng focus). `true` nếu `id`
    /// có trong cây của khung hiện tại, focus được và nằm trong phạm vi focus; khi đó `WidgetState::focused`
    /// và [`UiRuntime::focused`] đổi ngay.
    ///
    /// Nếu `id` **có** trong cây hiện tại nhưng không focus được (vô hiệu, `focusable(false)`, bị cắt hoàn
    /// toàn, hay nằm ngoài phạm vi focus) thì lời gọi bị **từ chối ngay**: trả `false`, focus không đổi, KHÔNG
    /// nhớ gì (khung sau widget có đủ điều kiện thì cũng không tự nhận focus), và yêu cầu đang chờ của một lời
    /// gọi trước (nếu có) bị huỷ: lời gọi sau cùng quyết định. Muốn focus một widget vừa được bật trong cùng
    /// thông điệp thì gọi `focus` ở một sự kiện sau khung đó.
    ///
    /// Chỉ khi `id` **chưa có** trong cây hiện tại (ví dụ widget vừa được thêm bởi chính thông điệp đang xử
    /// lý, nên phải đợi `view` dựng lại) thì lời gọi trả `false` nhưng nhớ yêu cầu tới lần dựng khung kế tiếp:
    /// lúc đó widget xuất hiện và focus được thì nhận focus, không thì yêu cầu bị bỏ. Mọi đường đổi focus khác
    /// đến trước khung đó huỷ yêu cầu (focus không tự nhảy về widget của một yêu cầu cũ): người dùng nhấp chọn
    /// widget focus được, Tab/Shift+Tab, hợp phím thoát focus, mất focus cửa sổ, và `focus` (thành công hay bị
    /// từ chối), `focus_next`, `focus_prev`, `blur`. Gọi `focus` lần nữa cho widget chưa có thì yêu cầu mới
    /// thay yêu cầu cũ.
    pub fn focus(&mut self, id: &WidgetId) -> bool {
        if self.focus.contains(id) {
            self.pending_focus.cancel();
            dispatch::apply_focus(self.runtime, self.host, Some(id.clone()));
            true
        } else if self.runtime.contains(id) {
            // Runtime và chỉ mục focus được chốt cùng một khung: có trong runtime mà không có trong chỉ mục
            // nghĩa là widget tồn tại nhưng không đủ điều kiện nhận focus.
            self.pending_focus.cancel();
            false
        } else {
            self.pending_focus.request(id.clone());
            false
        }
    }

    /// Experimental: Focus widget kế tiếp theo thứ tự cây trong phạm vi focus, quay vòng (như Tab). Không
    /// có widget focus được thì không đổi gì.
    pub fn focus_next(&mut self) {
        self.step_focus(false);
    }

    /// Experimental: Focus widget trước đó theo thứ tự cây, quay vòng (như Shift+Tab).
    pub fn focus_prev(&mut self) {
        self.step_focus(true);
    }

    fn step_focus(&mut self, backwards: bool) {
        self.pending_focus.cancel();
        let next = self.focus.step(self.runtime.focused(), backwards).cloned();
        if next.is_some() {
            dispatch::apply_focus(self.runtime, self.host, next);
        }
    }

    /// Experimental: Bỏ focus (không widget nào giữ focus); phím chỉ còn tới `Ui::on_key`.
    pub fn blur(&mut self) {
        self.pending_focus.cancel();
        dispatch::apply_focus(self.runtime, self.host, None);
    }

    /// Experimental: Báo vùng (dp) của con trỏ nhập liệu cho cửa sổ gợi ý của IME. Chỉ chuyển xuống host
    /// khi vùng khác vùng **cuối cùng thực sự gửi cho host**, dù do app hay do canvas đang focus gửi (một trạng
    /// thái chung); lỗi (vùng không hữu hạn hoặc kích thước âm) không được ghi nhớ.
    pub fn set_ime_cursor_area(&mut self, area: Rect) -> Result<(), Error> {
        dispatch::report_ime_area(self.ime_area, self.host, area)
    }
}

// ---------------------------------------------------------------------------------------------
// UiError
// ---------------------------------------------------------------------------------------------

/// Experimental: Lỗi khi dựng một khung (xem [`UiApp::last_error`]).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum UiError {
    /// Cây `view` không hợp lệ (ví dụ trùng khóa trong cùng cha).
    Reconcile(ReconcileError),
    /// Layout từ chối (ví dụ viewport không hữu hạn).
    Layout(LayoutError),
    /// Vẽ lỗi (nhóm clip không hợp lệ).
    Paint(PaintError),
}

impl fmt::Display for UiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Reconcile(e) => write!(f, "cây view không hợp lệ: {e}"),
            Self::Layout(e) => write!(f, "layout lỗi: {e}"),
            Self::Paint(e) => write!(f, "vẽ lỗi: {e}"),
        }
    }
}

impl std::error::Error for UiError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Reconcile(e) => Some(e),
            Self::Layout(e) => Some(e),
            Self::Paint(e) => Some(e),
        }
    }
}

impl From<ReconcileError> for UiError {
    fn from(e: ReconcileError) -> Self {
        Self::Reconcile(e)
    }
}

impl From<LayoutError> for UiError {
    fn from(e: LayoutError) -> Self {
        Self::Layout(e)
    }
}

impl From<PaintError> for UiError {
    fn from(e: PaintError) -> Self {
        Self::Paint(e)
    }
}

// ---------------------------------------------------------------------------------------------
// UiApp
// ---------------------------------------------------------------------------------------------

/// Số lượt đồng bộ chuyển trạng thái tối đa trong một lần `UiApp::post` (chặn vòng vô hạn khi app đổi focus qua lại
/// ở mỗi `FocusGained`).
const MAX_SETTLE_ROUNDS: usize = 8;

/// Bản đo chữ bọc một `&mut dyn UiHost` (không upcast được `dyn UiHost` sang `dyn TextMeasure`).
struct HostMeasure<'a>(&'a mut dyn UiHost);

impl TextMeasure for HostMeasure<'_> {
    fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
        self.0.measure_text(text, style)
    }
}

/// Experimental: Chạy một [`Ui`] trên vòng lặp của engine: cài `engine::platform::App`.
///
/// Lõi là [`UiApp::handle`], nhận `&mut dyn UiHost` nên test được bằng
/// [`FakeHost`](crate::testing::FakeHost) mà không cần cửa sổ, font hay GPU. Quy tắc:
/// - `Resized` lưu kích thước và hệ số tỉ lệ (tỉ lệ không hữu hạn hoặc không dương bị bỏ, giữ tỉ lệ cũ), đánh
///   dấu dựng lại, xin **một** khung (rồi chuyển cho
///   [`Ui::on_platform_event`] để app biết thời điểm bắt đầu, ví dụ để lấy `Proxy`);
/// - thông điệp widget qua [`Ui::on_message`]: cả loạt trong một sự kiện chỉ ra **một** khung;
/// - input (con trỏ, phím, văn bản, IME) đi vào cây widget trước, theo thứ tự ở `dispatch`; thông điệp
///   widget phát ra qua `on_message`; phím tắt cấp app qua [`Ui::on_key`]; phần widget không nhận mới tới
///   `on_platform_event`. Hover, nhấn, focus đổi thì xin khung mà không dựng lại `view`, trừ phím: mọi lần
///   nhấn phím gọi `on_key` (cần `&mut self`) nên đánh dấu dựng lại, kể cả Tab chỉ đổi focus; `on_key` trả
///   [`EventFlow::Handled`] thì UI xin **một** khung (phím tắt thường đổi trạng thái), trả `Continue` thì
///   không (phím đi tiếp theo thứ tự ở `dispatch`; app tự xin khung nếu đã đổi trạng thái);
/// - `Woken` và `Frame` chỉ tới `on_platform_event`, KHÔNG tự xin khung; `FocusChanged` cũng tới đó, và UI
///   ghi nhớ trạng thái focus của cửa sổ (xin khung khi đổi, vì vòng focus vẽ khác), mất focus thì huỷ capture;
/// - canvas nhận sự kiện của nó qua `Canvas::on_event` (mục "Canvas" ở `dispatch`): thông điệp nó trả về đi qua
///   `on_message` như thông điệp widget khác. Chuyển trạng thái của canvas (focus, hover, capture) được báo ngay trong
///   sự kiện gây ra nó, kể cả đổi do `on_message` (mỗi lượt `on_message` được đồng bộ, tối đa `MAX_SETTLE_ROUNDS`
///   lượt); `Resized` và chuyển trạng thái do chốt khung được báo ngay sau khi khung đó được vẽ;
/// - `Timer(id)` chỉ tới app khi `id` không phải hẹn giờ nội bộ của UI;
/// - `CloseRequested` thoát trừ khi `on_platform_event` trả [`EventFlow::Handled`];
/// - mọi sự kiện đã chuyển cho app đều đánh dấu dựng lại `view` ở khung kế tiếp (app có `&mut self` nên
///   có thể đã đổi trạng thái);
/// - `RedrawRequested` dựng lại (`view`, `reconcile`, `layout`) khi có đánh dấu, luôn `paint` và, khi
///   [`with_draw`](Self::with_draw) là `true` (mặc định), `draw` đúng một lần. Nếu dựng lỗi, khung giữ cây, layout và state runtime (kể cả capture) của khung tốt cuối (hoặc rỗng) và lỗi nằm ở
///   [`UiApp::last_error`]. Lỗi vẽ (`UiError::Paint`) chỉ sống tới khung vẽ thành công kế tiếp.
///
/// Chưa hỗ trợ đổi tiêu đề cửa sổ.
pub struct UiApp<A: Ui> {
    app: A,
    runtime: UiRuntime,
    layout: LayoutTree,
    tree: Option<Element<A::Msg>>,
    theme: Theme,
    size: Size,
    scale: f32,
    window_focused: bool,
    dirty: bool,
    ui_timers: HashSet<TimerId>,
    index: InputIndex<A::Msg>,
    input: InputState,
    present: bool,
    view_count: usize,
    last_error: Option<UiError>,
}

/// Dựng [`Env`] từ các trường rời của `UiApp` (mượn tách nhau nên `self.app` vẫn dùng được).
macro_rules! env {
    ($app:expr, $host:expr) => {
        Env {
            index: &$app.index,
            runtime: &mut $app.runtime,
            input: &mut $app.input,
            host: &mut *$host,
            ui_timers: &mut $app.ui_timers,
        }
    };
}

impl<A: Ui> fmt::Debug for UiApp<A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UiApp")
            .field("size", &self.size)
            .field("scale", &self.scale)
            .field("dirty", &self.dirty)
            .field("present", &self.present)
            .field("view_count", &self.view_count)
            .field("last_error", &self.last_error)
            .finish_non_exhaustive()
    }
}

impl<A: Ui> UiApp<A>
where
    A::Msg: Clone + 'static,
{
    /// Experimental: Bọc `app`. Kích thước ban đầu `0 x 0`, tỉ lệ 1; khung đầu được dựng ở
    /// `RedrawRequested` đầu tiên.
    pub fn new(app: A) -> Self {
        Self {
            app,
            runtime: UiRuntime::new(),
            layout: LayoutTree::default(),
            tree: None,
            theme: Theme::light(),
            size: Size::new(0.0, 0.0),
            scale: 1.0,
            window_focused: true,
            dirty: true,
            ui_timers: HashSet::new(),
            index: InputIndex::default(),
            input: InputState::default(),
            present: true,
            view_count: 0,
            last_error: None,
        }
    }

    /// Experimental: `false`: chỉ không gọi `host.draw`, tức không gửi `DisplayList` tới bộ vẽ; `view`, `layout`
    /// và `paint` vẫn chạy (danh sách vẫn được dựng rồi bỏ). Dùng cho test headless thật không cần GPU.
    /// Mặc định `true`.
    #[must_use]
    pub fn with_draw(mut self, present: bool) -> Self {
        self.present = present;
        self
    }

    /// Experimental: Đổi hợp phím thoát focus (mặc định `Ctrl+Shift+F6`): chuyển focus sang widget focus được
    /// kế tiếp nằm ngoài cây con của widget đang focus, hoặc bỏ focus nếu không còn ai. Là lối thoát khi một
    /// widget giữ Tab (WCAG 2.1.2). `None` tắt hợp phím này (app nên có lối thoát khác).
    #[must_use]
    pub fn with_focus_escape(mut self, chord: Option<KeyChord>) -> Self {
        self.input.focus_escape = chord;
        self
    }

    /// Experimental: Ứng dụng bên trong.
    pub fn app(&self) -> &A {
        &self.app
    }

    /// Experimental: Ứng dụng bên trong, có thể sửa. Coi như trạng thái sẽ đổi: `view` được dựng lại ở
    /// khung kế tiếp (chưa tự xin khung).
    pub fn app_mut(&mut self) -> &mut A {
        self.dirty = true;
        &mut self.app
    }

    /// Chuẩn bị chạy lại trên một engine mới ([`run_scripted_app`](crate::testing::run_scripted_app)): bỏ hẹn giờ
    /// nội bộ của UI (hạn nhấp đúp) và chuỗi nhấp gắn với chúng. Hẹn giờ thuộc engine của lượt trước và đã mất cùng
    /// nó, trong khi `TimerId` đếm lại từ đầu ở engine mới: giữ lại thì id cũ trùng id hẹn giờ của app và UI
    /// nuốt `Timer` của app (hoặc huỷ nhầm hẹn giờ đó khi nhấp). Layout, chỉ mục input, state widget và trạng
    /// thái app được giữ.
    pub(crate) fn begin_rerun(&mut self) {
        self.ui_timers.clear();
        // Hẹn giờ của chuỗi thuộc engine cũ: không huỷ ở host mới.
        let _ = self.runtime.canvas_life_mut().drop_chain();
    }

    /// Experimental: Trả ứng dụng bên trong, bỏ phần còn lại của `UiApp` (runtime, layout, cây đã dựng). Dùng để
    /// lấy lại trạng thái app sau một lần chạy test (xem [`run_scripted`](crate::testing::run_scripted)).
    pub fn into_app(self) -> A {
        self.app
    }

    /// Experimental: Runtime giữ state widget.
    pub fn runtime(&self) -> &UiRuntime {
        &self.runtime
    }

    /// Experimental: Layout của khung đã dựng gần nhất (rỗng trước khung đầu).
    pub fn layout(&self) -> &LayoutTree {
        &self.layout
    }

    /// Experimental: Số lần nhấp liên tiếp của lần nhấn nút chính gần nhất (xem `dispatch`: hẹn giờ 500 ms);
    /// 0 nếu chưa nhấn lần nào.
    pub fn click_count(&self) -> u32 {
        self.runtime.canvas_life().click_count()
    }

    /// Experimental: Mọi widget nhận click hoặc focus (không vô hiệu) của khung đã dựng gần nhất, theo thứ
    /// tự cây. Dùng với [`audit_targets`](crate::testing::audit_targets).
    pub fn interactive_ids(&self) -> Vec<WidgetId> {
        self.index.interactive_ids()
    }

    /// Experimental: Số lần `Ui::view` đã được gọi.
    pub fn view_count(&self) -> usize {
        self.view_count
    }

    /// Experimental: Lỗi của khung vừa vẽ (`None` nếu khung đó dựng và vẽ thành công). Lỗi dựng khung (`Reconcile`,
    /// `Layout`) giữ nguyên tới lần dựng thành công kế tiếp (trong lúc đó khung vẽ cây dự phòng); lỗi vẽ (`Paint`) mất
    /// ngay khi một khung vẽ thành công, kể cả khung không dựng lại `view` (ví dụ chỉ đổi hover).
    pub fn last_error(&self) -> Option<&UiError> {
        self.last_error.as_ref()
    }

    /// Experimental: Xử lý một sự kiện nền tảng (quy tắc ở tài liệu của kiểu). `host` là
    /// [`Context`] của engine hoặc [`FakeHost`](crate::testing::FakeHost) trong test.
    pub fn handle(&mut self, event: PlatformEvent, host: &mut dyn UiHost) {
        // Máy trạng thái thứ tự (bảng ở `changes/U-CANVAS.md`): trạng thái đã báo của canvas khớp runtime TRƯỚC khi
        // sự kiện được định tuyến (chỉ còn lệch nếu lần trước chạm giới hạn đồng bộ) và SAU khi nó xử lý xong (đổi do
        // `on_platform_event`, Tab...). Trong lúc xử lý, mỗi lượt `on_message` được đồng bộ ngay ở `post`.
        self.settle(host);
        self.route(event, host);
        self.settle(host);
    }

    /// Báo cho canvas mọi đổi focus, hover hay capture chưa báo (mỗi lần đổi đúng một lần), rồi đưa thông điệp vào
    /// `on_message` (`post` đồng bộ tiếp những gì `on_message` đổi).
    fn settle(&mut self, host: &mut dyn UiHost) {
        let messages = dispatch::canvas_transitions(
            &self.index,
            None,
            &mut self.runtime,
            &mut self.input,
            host,
        );
        if !messages.is_empty() {
            self.post(messages, host);
        }
    }

    fn route(&mut self, event: PlatformEvent, host: &mut dyn UiHost) {
        dispatch::event_started(&mut self.input, &event);
        match &event {
            PlatformEvent::RedrawRequested => self.redraw(host),
            PlatformEvent::Resized { size, scale_factor } => {
                self.size = *size;
                // Tỉ lệ không hữu hạn hoặc không dương là dữ liệu hỏng của host: bỏ, giữ tỉ lệ cũ (nếu không,
                // `NaN` làm mọi so sánh "đã đổi chưa" luôn sai và khung nào cũng xin thêm khung).
                if scale_factor.is_finite() && *scale_factor > 0.0 {
                    self.scale = *scale_factor;
                }
                self.dirty = true;
                host.request_redraw();
                self.forward(&event, None, host);
            }
            PlatformEvent::Timer(id) => {
                if self.ui_timers.remove(id) {
                    // Hẹn giờ nội bộ của UI (hạn nhấp đúp): không tới app.
                    self.runtime.canvas_life_mut().click_timer_fired(*id);
                } else {
                    self.forward(&event, None, host);
                }
            }
            PlatformEvent::CloseRequested => {
                if self.forward(&event, None, host) == EventFlow::Continue {
                    host.exit();
                }
            }
            PlatformEvent::FocusChanged(focused) => {
                let changed = self.window_focused != *focused;
                self.window_focused = *focused;
                if !*focused {
                    dispatch::window_focus_lost(&mut env!(self, host));
                }
                // Vòng focus vẽ khác theo trạng thái cửa sổ; mất focus còn có thể vừa nhả trạng thái nhấn.
                if changed || !*focused {
                    host.request_redraw();
                }
                let messages = dispatch::canvas_window_focus(&mut env!(self, host), *focused);
                if !messages.is_empty() {
                    self.post(messages, host);
                }
                self.forward(&event, None, host);
            }
            PlatformEvent::ModifiersChanged(modifiers) => {
                self.input.modifiers_changed(*modifiers);
                self.forward(&event, None, host);
            }
            PlatformEvent::PointerMoved { position } => {
                let routed = dispatch::pointer_moved(&mut env!(self, host), &event, *position);
                self.finish(routed, &event, host);
            }
            PlatformEvent::Scroll { position, .. } => {
                let routed = dispatch::scroll(&mut env!(self, host), &event, *position);
                self.finish(routed, &event, host);
            }
            PlatformEvent::PointerLeft => {
                let routed = dispatch::pointer_left(&mut env!(self, host));
                self.finish(routed, &event, host);
            }
            PlatformEvent::PointerButton {
                button,
                state,
                position,
            } => {
                let routed = dispatch::pointer_button(
                    &mut env!(self, host),
                    &event,
                    *button,
                    *state,
                    *position,
                );
                self.finish(routed, &event, host);
            }
            PlatformEvent::Key {
                key,
                physical,
                state,
                repeat,
                modifiers,
                ..
            } => {
                // Nhấn, lặp và nhả của cùng một phím được ghép bằng `physical` (`crate::keyboard`).
                let routed = match state {
                    ButtonState::Pressed => {
                        let press = KeyPress::new(key.clone(), *modifiers, *repeat);
                        if self.run_on_key(&press, host) == EventFlow::Handled {
                            dispatch::key_handled_by_app(
                                &mut env!(self, host),
                                key,
                                *physical,
                                *modifiers,
                                *repeat,
                            );
                            // Phím tắt đã dùng phím: coi như trạng thái app đã đổi, xin khung để nó hiện ra.
                            host.request_redraw();
                            return;
                        }
                        // `on_key` có thể đã đổi focus (`UiCx::focus`) rồi trả `Continue`: canvas nhận chuyển trạng thái
                        // (`FocusLost`, `FocusGained`) TRƯỚC khi phím tới đích mới (vòng đời L7).
                        let lead = dispatch::canvas_transitions(
                            &self.index,
                            None,
                            &mut self.runtime,
                            &mut self.input,
                            host,
                        );
                        let mut routed = dispatch::key_pressed(
                            &mut env!(self, host),
                            key,
                            *physical,
                            *modifiers,
                            *repeat,
                        );
                        routed.messages.splice(0..0, lead);
                        routed
                    }
                    ButtonState::Released => {
                        dispatch::key_released(&mut env!(self, host), key, *physical)
                    }
                };
                self.finish(routed, &event, host);
            }
            PlatformEvent::TextInput(_) => {
                let routed = dispatch::text_input(&mut env!(self, host));
                self.finish(routed, &event, host);
            }
            PlatformEvent::ImeEnabled
            | PlatformEvent::ImeDisabled
            | PlatformEvent::ImePreedit { .. } => {
                let routed = dispatch::ime_to_focused(&mut env!(self, host));
                self.finish(routed, &event, host);
            }
            _ => {
                self.forward(&event, None, host);
            }
        }
    }

    /// Experimental: Chuyển các thông điệp widget cho [`Ui::on_message`], theo thứ tự, như thể chúng
    /// cùng đến từ **một** sự kiện: có ít nhất một thông điệp thì đánh dấu dựng lại và xin đúng một khung.
    /// U6 dùng khi phát sự kiện widget; [`Harness::post`](crate::testing::Harness::post) dùng trong test.
    ///
    /// Sau mỗi lượt, đổi focus, hover hay capture mà `on_message` gây ra (ví dụ `UiCx::focus` khi nhận `FocusGained`)
    /// được báo cho canvas **ngay** (`FocusLost`, `FocusGained`...) và các thông điệp đó đi tiếp vào `on_message`,
    /// tối đa `MAX_SETTLE_ROUNDS` lượt (app đổi focus qua lại mãi thì phần còn lại được báo ở sự kiện kế tiếp; trong
    /// lúc đó phím và IME không tới canvas chưa nhận `FocusGained`).
    pub fn post(&mut self, messages: impl IntoIterator<Item = A::Msg>, host: &mut dyn UiHost) {
        let mut batch: Vec<A::Msg> = messages.into_iter().collect();
        if batch.is_empty() {
            return;
        }
        for round in 1..=MAX_SETTLE_ROUNDS {
            self.on_messages(batch, host);
            if round == MAX_SETTLE_ROUNDS {
                break;
            }
            batch = dispatch::canvas_transitions(
                &self.index,
                None,
                &mut self.runtime,
                &mut self.input,
                host,
            );
            if batch.is_empty() {
                break;
            }
        }
        self.dirty = true;
        host.request_redraw();
    }

    /// Một lượt `on_message` cho `messages`, theo thứ tự.
    fn on_messages(&mut self, messages: Vec<A::Msg>, host: &mut dyn UiHost) {
        let mut cx = UiCx {
            host,
            dirty: &mut self.dirty,
            ime_area: &mut self.input.ime_area,
            viewport: self.size,
            scale_factor: self.scale,
            runtime: &mut self.runtime,
            focus: &self.index.focus,
            pending_focus: &mut self.input.keyboard.pending_focus,
            target: None,
        };
        for message in messages {
            self.app.on_message(message, &mut cx);
        }
    }

    /// Chuyển một sự kiện cho `Ui::on_platform_event` và đánh dấu dựng lại. `target`: widget mà sự kiện được
    /// gửi tới (`UiCx::event_target`).
    fn forward(
        &mut self,
        event: &PlatformEvent,
        target: Option<&WidgetId>,
        host: &mut dyn UiHost,
    ) -> EventFlow {
        self.dirty = true;
        let mut cx = UiCx {
            host,
            dirty: &mut self.dirty,
            ime_area: &mut self.input.ime_area,
            viewport: self.size,
            scale_factor: self.scale,
            runtime: &mut self.runtime,
            focus: &self.index.focus,
            pending_focus: &mut self.input.keyboard.pending_focus,
            target,
        };
        self.app.on_platform_event(event, &mut cx)
    }

    /// Bước 1.1 (và 2) của thứ tự phím: phím tắt cấp app. Như mọi chỗ app có `&mut self`, đánh dấu dựng lại
    /// `view`; xin khung khi `Handled` là việc của `handle`.
    fn run_on_key(&mut self, press: &KeyPress, host: &mut dyn UiHost) -> EventFlow {
        self.dirty = true;
        let mut cx = UiCx {
            host,
            dirty: &mut self.dirty,
            ime_area: &mut self.input.ime_area,
            viewport: self.size,
            scale_factor: self.scale,
            runtime: &mut self.runtime,
            focus: &self.index.focus,
            pending_focus: &mut self.input.keyboard.pending_focus,
            target: None,
        };
        self.app.on_key(press, &mut cx)
    }

    /// Áp kết quả một bước input: thông điệp widget (một sự kiện, một khung) rồi, nếu không widget nào nhận,
    /// chuyển sự kiện gốc cho `on_platform_event`. Sự kiện chuyển tiếp tới một canvas được giao cho bộ nhận của
    /// canvas thay vì cho app.
    fn finish(&mut self, routed: Routed<A::Msg>, event: &PlatformEvent, host: &mut dyn UiHost) {
        let routed = dispatch::deliver_to_canvas(&self.index, &self.input, routed, event);
        if !routed.messages.is_empty() {
            self.post(routed.messages, host);
        }
        if routed.forward {
            self.forward(event, routed.target.as_ref(), host);
        }
    }

    fn redraw(&mut self, host: &mut dyn UiHost) {
        let mut canvas_messages = Vec::new();
        if self.dirty {
            self.dirty = false;
            match self.rebuild(host) {
                Ok(messages) => {
                    self.last_error = None;
                    canvas_messages = messages;
                }
                Err(e) => self.last_error = Some(e),
            }
        }
        let painted = self.paint_tree();
        let list = self.list_or_empty(painted);
        if self.present {
            host.draw(list);
        }
        // Thông điệp canvas của lần chốt khung (`Resized`, chuyển trạng thái): sau khi khung đã vẽ, như một sự
        // kiện (một khung mới để app hiện thay đổi của nó).
        if !canvas_messages.is_empty() {
            self.post(canvas_messages, host);
        }
    }

    /// Kết quả `paint` thành danh sách để `draw`. Lỗi `paint` ghi vào `last_error` và cho **danh sách rỗng**:
    /// không có danh sách tốt cuối để giữ, vì `rebuild` đã chốt cây và runtime mới trước khi `paint` chạy (khác
    /// lỗi ở `view`/`reconcile`/`layout`, nơi `rebuild` giữ nguyên trạng thái tốt). Chạm tới qua API công khai: painter
    /// của một canvas trả danh sách có clip lồng đã ở độ sâu `MAX_CLIP_DEPTH`, nên bọc thêm `ClipGroup` của canvas
    /// thì `paint` trả `PaintError::Clip`.
    ///
    /// `last_error` luôn nói về khung **vừa vẽ**: lần vẽ thành công xoá lỗi `Paint` cũ (canvas trả clip quá sâu khi
    /// được hover rồi trả danh sách hợp lệ khi con trỏ rời đi: khung hover không dựng lại `view`, nên chỉ ở đây mới
    /// biết lỗi đã hết). Lỗi dựng khung (`Reconcile`, `Layout`) giữ nguyên chừng nào khung còn vẽ cây dự phòng, kể cả
    /// khi cây đó vẽ lỗi: nó là nguyên nhân gốc, và chỉ lần dựng thành công kế tiếp mới xoá nó.
    fn list_or_empty(&mut self, painted: Result<DisplayList, PaintError>) -> DisplayList {
        let building_failed = matches!(
            self.last_error,
            Some(UiError::Reconcile(_) | UiError::Layout(_))
        );
        match painted {
            Ok(list) => {
                if !building_failed {
                    self.last_error = None;
                }
                list
            }
            Err(e) => {
                if !building_failed {
                    self.last_error = Some(e.into());
                }
                DisplayList::new()
            }
        }
    }

    /// `view → reconcile → layout`. Giao dịch: lỗi giữ nguyên cây, layout, chỉ mục input, theme VÀ runtime
    /// (state widget, pointer capture, focus) của khung trước. `reconcile` chạy trên bản sao của runtime; chỉ khi layout cũng
    /// thành công bản sao mới thay bản cũ (layout có thể đọc state đã reconcile nên không thể chạy trước).
    ///
    /// Trả thông điệp canvas của khung mới (`Resized`, chuyển trạng thái do chốt khung) để `redraw` đưa vào
    /// `on_message` sau khi vẽ.
    fn rebuild(&mut self, host: &mut dyn UiHost) -> Result<Vec<A::Msg>, UiError> {
        let theme = self.app.theme();
        let tree = self.app.view();
        self.view_count += 1;
        let mut runtime = self.runtime.clone();
        let report = runtime.reconcile(&tree)?;
        let input = LayoutInput::new(self.size, self.scale, &theme);
        let tree_layout = layout(&tree, &input, &mut HostMeasure(host), &runtime)?;
        // Từ đây không còn lỗi nào: chỉ mục input, focus đang chờ và hover được chốt cùng khung.
        let index = InputIndex::build(&tree, &tree_layout, &runtime);
        let wanted = self.input.keyboard.pending_focus.take();
        dispatch::settle_focus(&index.focus, &mut runtime, wanted);
        dispatch::settle_capture(&index, &mut runtime);
        let gone: Vec<WidgetId> = report
            .removed
            .iter()
            .chain(&report.reset)
            .cloned()
            .collect();
        // Đường phím của widget bị gỡ hoặc đặt lại bị quên (máy trạng thái bàn phím, `crate::keyboard`). Mọi trạng thái
        // canvas của chúng đã kết thúc ở `reconcile` (`CanvasLife::retire`); hẹn giờ nhấp đúp của chuỗi bị huỷ ở đó
        // được huỷ ở host ngay khi khung chốt.
        self.input.keyboard.frame_committed(&gone);
        for timer in runtime.canvas_life_mut().take_retired_timers() {
            if self.ui_timers.remove(&timer) {
                host.cancel_timer(timer);
            }
        }
        dispatch::sync_pointer(&index, &mut runtime, &mut self.input, host, false);
        // Canvas: cỡ mới, rồi mất trạng thái của các đời vừa kết thúc (qua bộ nhận của khung trước) và focus/hover/
        // capture đổi do chốt khung.
        let mut canvas_messages = dispatch::canvas_resized(&index, &runtime, self.scale);
        canvas_messages.extend(dispatch::canvas_transitions(
            &index,
            Some(&self.index),
            &mut runtime,
            &mut self.input,
            host,
        ));
        self.index = index;
        self.runtime = runtime;
        self.theme = theme;
        self.layout = tree_layout;
        self.tree = Some(tree);
        Ok(canvas_messages)
    }

    fn paint_tree(&self) -> Result<DisplayList, PaintError> {
        let Some(tree) = &self.tree else {
            return Ok(DisplayList::new());
        };
        let input = PaintInput::new(&self.theme, self.scale)
            .with_focused(self.runtime.focused())
            .with_window_focused(self.window_focused);
        paint(tree, &self.layout, &self.runtime, &input)
    }
}

impl<A: Ui> App for UiApp<A>
where
    A::Msg: Clone + 'static,
{
    fn event(&mut self, event: PlatformEvent, ctx: &mut Context) {
        self.handle(event, ctx);
    }
}

/// Experimental: Mở cửa sổ và chạy `app` tới khi thoát. Tương đương `platform::run(config, UiApp::new(app))`.
///
/// Chưa hỗ trợ đổi tiêu đề cửa sổ sau khi mở (chờ `set_title` ở engine).
pub fn run<A: Ui + 'static>(config: WindowConfig, app: A) -> Result<(), Error>
where
    A::Msg: Clone + 'static,
{
    platform::run(config, UiApp::new(app))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeHost;

    struct Silent {
        seen: Vec<PlatformEvent>,
    }

    impl Ui for Silent {
        type Msg = ();
        fn update(&mut self, _: ()) {}
        fn view(&self) -> Element<()> {
            Element::label("x")
        }
        fn on_platform_event(&mut self, event: &PlatformEvent, _cx: &mut UiCx<'_>) -> EventFlow {
            self.seen.push(event.clone());
            EventFlow::Continue
        }
    }

    #[test]
    fn list_or_empty_swaps_a_paint_error_for_an_empty_list_and_records_it() {
        let mut app = UiApp::new(Silent { seen: Vec::new() });
        assert_eq!(
            app.list_or_empty(Ok(DisplayList::new())),
            DisplayList::new()
        );
        assert!(app.last_error().is_none());
        let list = app.list_or_empty(Err(PaintError::Clip("hỏng".into())));
        assert_eq!(list, DisplayList::new());
        assert!(matches!(app.last_error(), Some(UiError::Paint(_))));
    }

    /// Codex canvas-r3: lần vẽ thành công xoá lỗi vẽ cũ; lỗi dựng khung giữ nguyên dù cây dự phòng vẽ được hay vẽ lỗi.
    #[test]
    fn a_good_paint_clears_an_old_paint_error_but_never_a_build_error() {
        let mut app = UiApp::new(Silent { seen: Vec::new() });
        app.list_or_empty(Err(PaintError::Clip("hỏng".into())));
        app.list_or_empty(Ok(DisplayList::new()));
        assert!(app.last_error().is_none(), "lỗi vẽ cũ bị xoá");

        // Viewport âm (không dùng NaN: NaN khác chính nó nên `assert_eq!` luôn trượt).
        let layout_error: UiError = LayoutError::InvalidViewport(Size::new(-1.0, 0.0)).into();
        app.last_error = Some(layout_error.clone());
        app.list_or_empty(Ok(DisplayList::new()));
        assert_eq!(
            app.last_error(),
            Some(&layout_error),
            "cây dự phòng vẽ được"
        );
        app.list_or_empty(Err(PaintError::Clip("hỏng".into())));
        assert_eq!(app.last_error(), Some(&layout_error), "cây dự phòng vẽ lỗi");
    }

    /// `view` có hoặc không có nhãn thứ hai.
    struct Toggle {
        two: bool,
    }

    impl Ui for Toggle {
        type Msg = ();
        fn update(&mut self, _: ()) {}
        fn view(&self) -> Element<()> {
            let mut children = vec![Element::label("a")];
            if self.two {
                children.push(Element::label("b"));
            }
            Element::column(children)
        }
    }

    fn resized(app: &mut UiApp<Toggle>, host: &mut FakeHost, size: Size) {
        app.handle(
            PlatformEvent::Resized {
                size,
                scale_factor: 1.0,
            },
            host,
        );
        app.handle(PlatformEvent::RedrawRequested, host);
    }

    #[test]
    fn a_failed_rebuild_leaves_runtime_state_and_capture_untouched() {
        let mut app = UiApp::new(Toggle { two: true });
        let mut host = FakeHost::new();
        resized(&mut app, &mut host, Size::new(200.0, 100.0));
        assert!(app.last_error().is_none());
        let b = crate::id::WidgetId::root().positional_child(1);
        app.runtime.state_mut(&b).unwrap().hovered = true;
        app.runtime.capture_mut().begin(b.clone()).unwrap();

        // View bỏ nhãn `b` nhưng viewport không hợp lệ: layout lỗi nên cả khung không được áp dụng.
        app.app_mut().two = false;
        resized(&mut app, &mut host, Size::new(f32::NAN, 10.0));
        assert!(matches!(app.last_error(), Some(UiError::Layout(_))));
        assert!(app.runtime().contains(&b), "state không được dọn khi lỗi");
        assert!(app.runtime().state(&b).unwrap().hovered);
        assert_eq!(app.runtime().capture().owner(), Some(&b));
        assert_eq!(app.layout().len(), 3, "layout khung tốt cuối được giữ");

        // Viewport hợp lệ lại: khung được dựng, `b` mới bị dọn và capture của nó bị huỷ.
        resized(&mut app, &mut host, Size::new(200.0, 100.0));
        assert!(app.last_error().is_none());
        assert!(!app.runtime().contains(&b));
        assert_eq!(app.runtime().capture().owner(), None);
        assert_eq!(app.layout().len(), 2);
    }

    #[test]
    fn an_invalid_viewport_then_a_valid_one_keeps_widget_state_for_a_stable_tree() {
        let mut app = UiApp::new(Toggle { two: true });
        let mut host = FakeHost::new();
        resized(&mut app, &mut host, Size::new(200.0, 100.0));
        let b = crate::id::WidgetId::root().positional_child(1);
        app.runtime.state_mut(&b).unwrap().pressed = true;
        app.runtime.capture_mut().begin(b.clone()).unwrap();
        resized(&mut app, &mut host, Size::new(-1.0, 10.0));
        assert!(matches!(app.last_error(), Some(UiError::Layout(_))));
        resized(&mut app, &mut host, Size::new(200.0, 100.0));
        assert!(app.last_error().is_none());
        assert!(app.runtime().state(&b).unwrap().pressed);
        assert_eq!(app.runtime().capture().owner(), Some(&b));
    }

    /// Một nút "inc" duy nhất: đủ để một cú nhấp đặt hẹn giờ nhấp đúp nội bộ của UI.
    struct OneButton;

    impl Ui for OneButton {
        type Msg = u8;
        fn update(&mut self, _: u8) {}
        fn view(&self) -> Element<u8> {
            Element::column(vec![Element::button("+1", 1).with_key("inc")])
        }
    }

    /// Nhấp vào giữa nút "inc" (rê tới, nhấn, nhả) qua `FakeHost`.
    fn click_inc(app: &mut UiApp<OneButton>, host: &mut FakeHost) {
        let rect = app
            .layout()
            .get(&crate::id::WidgetId::from_keys(["inc"]))
            .expect("nút inc có trong layout")
            .rect;
        let position = crate::engine::geometry::Point::new(
            rect.origin.x + rect.size.width / 2.0,
            rect.origin.y + rect.size.height / 2.0,
        );
        app.handle(PlatformEvent::PointerMoved { position }, host);
        for state in [ButtonState::Pressed, ButtonState::Released] {
            app.handle(
                PlatformEvent::PointerButton {
                    button: crate::engine::input::PointerButton::Primary,
                    state,
                    position,
                },
                host,
            );
        }
    }

    #[test]
    fn a_scripted_run_that_fails_before_the_first_event_leaves_the_ui_timers_and_click_chain() {
        let mut app = UiApp::new(OneButton).with_draw(false);
        let mut host = FakeHost::new();
        app.handle(
            PlatformEvent::Resized {
                size: Size::new(200.0, 100.0),
                scale_factor: 1.0,
            },
            &mut host,
        );
        app.handle(PlatformEvent::RedrawRequested, &mut host);
        click_inc(&mut app, &mut host);
        assert_eq!(app.click_count(), 1);
        assert_eq!(app.ui_timers.len(), 1, "hẹn giờ nhấp đúp đang treo");

        // `duration` tràn `Instant`: engine trả `Error::Budget` trước khi giao sự kiện đầu tiên (và trước cả
        // khi nạp font), nên không cần font hệ thống cho test này.
        let err = crate::testing::run_scripted_app(
            &mut app,
            Size::new(200.0, 100.0),
            Vec::new(),
            Duration::MAX,
        )
        .expect_err("duration tràn Instant");
        assert!(matches!(err, Error::Budget(_)), "{err:?}");
        assert_eq!(app.ui_timers.len(), 1, "lỗi khởi tạo không được bỏ hẹn giờ");

        // Chuỗi nhấp cũng còn: nhấp lần hai (cùng chỗ, chưa hết 500 ms) là lần nhấp thứ hai.
        click_inc(&mut app, &mut host);
        assert_eq!(app.click_count(), 2, "chuỗi nhấp không bị quên");
    }

    #[test]
    fn ui_error_display_and_source_are_set() {
        let err: UiError = LayoutError::InvalidViewport(Size::new(f32::NAN, 0.0)).into();
        assert!(err.to_string().contains("layout"));
        assert!(std::error::Error::source(&err).is_some());
    }
}
