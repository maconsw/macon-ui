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
//! - `RedrawRequested` **luôn** gọi `draw`, kể cả khi danh sách vẽ không đổi so với khung trước (chủ dự
//!   án chưa cho áp dụng tối ưu bỏ qua `draw`);
//! - `Woken`, `Frame` và `Timer` của app không tự xin khung mới: app tự hẹn khung qua [`UiCx`].
//!
//! Phát sự kiện input vào widget (hit-test, focus, phím tắt) là việc của U6; trước đó sự kiện input
//! chuyển thẳng tới [`Ui::on_platform_event`]. Chưa hỗ trợ đổi tiêu đề cửa sổ (chờ `set_title` ở engine).

use std::collections::HashSet;
use std::fmt;
use std::time::Duration;

use crate::components::Element;
use crate::engine::Error;
use crate::engine::display_list::DisplayList;
use crate::engine::geometry::{Rect, Size};
use crate::engine::input::CursorIcon;
use crate::engine::platform::{self, App, Context, PlatformEvent, RedrawMode, WindowConfig};
use crate::engine::scheduler::{Proxy, TimerId};
use crate::engine::text::{TextStyle, TextSystem};
use crate::layouts::{LayoutError, LayoutInput, LayoutTree, TextMeasure, layout};
use crate::paint::{PaintError, PaintInput, paint};
use crate::runtime::{EventFlow, ReconcileError, Ui, UiRuntime};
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

/// Experimental: Ngữ cảnh mà [`Ui`] nhận ở `on_message` và `on_platform_event`: hẹn giờ, đánh thức từ luồng
/// nền, thoát, vùng IME. Chỉ `UiApp` dựng được (trường riêng tư).
///
/// Hẹn giờ tạo qua `UiCx` là hẹn giờ **của app**: đến hạn thì app nhận `PlatformEvent::Timer(id)` ở
/// `on_platform_event`. Hẹn giờ nội bộ của UI (như nhận diện nhấp đúp ở U6) không bao giờ tới app.
pub struct UiCx<'a> {
    host: &'a mut dyn UiHost,
    dirty: &'a mut bool,
    ime_area: &'a mut Option<Rect>,
    viewport: Size,
    scale_factor: f32,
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

    /// Experimental: Báo vùng (dp) của con trỏ nhập liệu cho cửa sổ gợi ý của IME. Chỉ chuyển xuống host
    /// khi vùng khác lần đã báo trước; lỗi (vùng không hữu hạn hoặc kích thước âm) không được ghi nhớ.
    pub fn set_ime_cursor_area(&mut self, area: Rect) -> Result<(), Error> {
        if *self.ime_area == Some(area) {
            return Ok(());
        }
        self.host.set_ime_cursor_area(area)?;
        *self.ime_area = Some(area);
        Ok(())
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
/// - `Resized` lưu kích thước và hệ số tỉ lệ, đánh dấu dựng lại, xin **một** khung (rồi chuyển cho
///   [`Ui::on_platform_event`] để app biết thời điểm bắt đầu, ví dụ để lấy `Proxy`);
/// - thông điệp widget qua [`Ui::on_message`]: cả loạt trong một sự kiện chỉ ra **một** khung;
/// - `Woken` và `Frame` chỉ tới `on_platform_event`, KHÔNG tự xin khung; `FocusChanged` cũng vậy (UI chỉ
///   ghi nhớ trạng thái focus của cửa sổ để vẽ);
/// - `Timer(id)` chỉ tới app khi `id` không phải hẹn giờ nội bộ của UI;
/// - `CloseRequested` thoát trừ khi `on_platform_event` trả [`EventFlow::Handled`];
/// - mọi sự kiện đã chuyển cho app đều đánh dấu dựng lại `view` ở khung kế tiếp (app có `&mut self` nên
///   có thể đã đổi trạng thái);
/// - `RedrawRequested` dựng lại (`view`, `reconcile`, `layout`) khi có đánh dấu, luôn `paint` và luôn
///   `draw` đúng một lần. Nếu dựng lỗi, khung giữ cây, layout và state runtime (kể cả capture) của khung tốt cuối (hoặc rỗng) và lỗi nằm ở
///   [`UiApp::last_error`].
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
    ime_area: Option<Rect>,
    present: bool,
    view_count: usize,
    last_error: Option<UiError>,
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
            ime_area: None,
            present: true,
            view_count: 0,
            last_error: None,
        }
    }

    /// Experimental: `false`: không gọi `host.draw` (vẫn chạy `view`, `layout`, `paint`). Dùng cho test
    /// headless thật không cần GPU. Mặc định `true`.
    #[must_use]
    pub fn with_draw(mut self, present: bool) -> Self {
        self.present = present;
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

    /// Experimental: Runtime giữ state widget.
    pub fn runtime(&self) -> &UiRuntime {
        &self.runtime
    }

    /// Experimental: Layout của khung đã dựng gần nhất (rỗng trước khung đầu).
    pub fn layout(&self) -> &LayoutTree {
        &self.layout
    }

    /// Experimental: Số lần `Ui::view` đã được gọi.
    pub fn view_count(&self) -> usize {
        self.view_count
    }

    /// Experimental: Lỗi của lần dựng khung gần nhất (`None` nếu lần đó thành công).
    pub fn last_error(&self) -> Option<&UiError> {
        self.last_error.as_ref()
    }

    /// Experimental: Xử lý một sự kiện nền tảng (quy tắc ở tài liệu của kiểu). `host` là
    /// [`Context`] của engine hoặc [`FakeHost`](crate::testing::FakeHost) trong test.
    pub fn handle(&mut self, event: PlatformEvent, host: &mut dyn UiHost) {
        match &event {
            PlatformEvent::RedrawRequested => self.redraw(host),
            PlatformEvent::Resized { size, scale_factor } => {
                self.size = *size;
                self.scale = *scale_factor;
                self.dirty = true;
                host.request_redraw();
                self.forward(&event, host);
            }
            PlatformEvent::Timer(id) => {
                if self.ui_timers.remove(id) {
                    // Hẹn giờ nội bộ của UI: không tới app (U6 xử lý nhấp đúp ở đây).
                } else {
                    self.forward(&event, host);
                }
            }
            PlatformEvent::CloseRequested => {
                if self.forward(&event, host) == EventFlow::Continue {
                    host.exit();
                }
            }
            PlatformEvent::FocusChanged(focused) => {
                self.window_focused = *focused;
                self.forward(&event, host);
            }
            _ => {
                self.forward(&event, host);
            }
        }
    }

    /// Experimental: Chuyển các thông điệp widget cho [`Ui::on_message`], theo thứ tự, như thể chúng
    /// cùng đến từ **một** sự kiện: có ít nhất một thông điệp thì đánh dấu dựng lại và xin đúng một khung.
    /// U6 dùng khi phát sự kiện widget; [`Harness::post`](crate::testing::Harness::post) dùng trong test.
    pub fn post(&mut self, messages: impl IntoIterator<Item = A::Msg>, host: &mut dyn UiHost) {
        let mut any = false;
        {
            let mut cx = UiCx {
                host: &mut *host,
                dirty: &mut self.dirty,
                ime_area: &mut self.ime_area,
                viewport: self.size,
                scale_factor: self.scale,
            };
            for message in messages {
                any = true;
                self.app.on_message(message, &mut cx);
            }
        }
        if any {
            self.dirty = true;
            host.request_redraw();
        }
    }

    /// Hẹn giờ nội bộ của UI: đến hạn thì `Timer(id)` không tới app.
    #[cfg_attr(not(test), allow(dead_code))] // U6 (nhận diện nhấp đúp) dùng.
    pub(crate) fn set_ui_timer(
        &mut self,
        host: &mut dyn UiHost,
        delay: Duration,
    ) -> Result<TimerId, Error> {
        let id = host.set_timer_after(delay)?;
        self.ui_timers.insert(id);
        Ok(id)
    }

    /// Huỷ một hẹn giờ nội bộ của UI chưa bắn; `false` nếu id không phải hẹn nội bộ đang chờ (id lạ, đã bắn
    /// hoặc đã huỷ). Hẹn của app không bị huỷ ở đây (dùng [`UiCx::cancel_timer`]).
    #[cfg_attr(not(test), allow(dead_code))] // U6 (nhận diện nhấp đúp) dùng.
    pub(crate) fn cancel_ui_timer(&mut self, host: &mut dyn UiHost, id: TimerId) -> bool {
        self.ui_timers.remove(&id) && host.cancel_timer(id)
    }

    /// Chuyển một sự kiện cho `Ui::on_platform_event` và đánh dấu dựng lại.
    fn forward(&mut self, event: &PlatformEvent, host: &mut dyn UiHost) -> EventFlow {
        self.dirty = true;
        let mut cx = UiCx {
            host,
            dirty: &mut self.dirty,
            ime_area: &mut self.ime_area,
            viewport: self.size,
            scale_factor: self.scale,
        };
        self.app.on_platform_event(event, &mut cx)
    }

    fn redraw(&mut self, host: &mut dyn UiHost) {
        if self.dirty {
            self.dirty = false;
            self.last_error = self.rebuild(host).err();
        }
        let painted = self.paint_tree();
        let list = self.list_or_empty(painted);
        if self.present {
            host.draw(list);
        }
    }

    /// Kết quả `paint` thành danh sách để `draw`. Lỗi `paint` ghi vào `last_error` và cho **danh sách rỗng**:
    /// không có danh sách tốt cuối để giữ, vì `rebuild` đã chốt cây và runtime mới trước khi `paint` chạy (khác
    /// lỗi ở `view`/`reconcile`/`layout`, nơi `rebuild` giữ nguyên trạng thái tốt). Hiện không chạm tới qua
    /// API công khai vì `paint` (bản giữ chỗ) luôn trả `Ok`.
    fn list_or_empty(&mut self, painted: Result<DisplayList, PaintError>) -> DisplayList {
        match painted {
            Ok(list) => list,
            Err(e) => {
                self.last_error = Some(e.into());
                DisplayList::new()
            }
        }
    }

    /// `view → reconcile → layout`. Giao dịch: lỗi giữ nguyên cây, layout, theme VÀ runtime (state widget,
    /// pointer capture) của khung trước. `reconcile` chạy trên bản sao của runtime; chỉ khi layout cũng
    /// thành công bản sao mới thay bản cũ (layout có thể đọc state đã reconcile nên không thể chạy trước).
    fn rebuild(&mut self, host: &mut dyn UiHost) -> Result<(), UiError> {
        let theme = self.app.theme();
        let tree = self.app.view();
        self.view_count += 1;
        let mut runtime = self.runtime.clone();
        runtime.reconcile(&tree)?;
        let input = LayoutInput::new(self.size, self.scale, &theme);
        let tree_layout = layout(&tree, &input, &mut HostMeasure(host), &runtime)?;
        self.runtime = runtime;
        self.theme = theme;
        self.layout = tree_layout;
        self.tree = Some(tree);
        Ok(())
    }

    fn paint_tree(&self) -> Result<DisplayList, PaintError> {
        let Some(tree) = &self.tree else {
            return Ok(DisplayList::new());
        };
        let input =
            PaintInput::new(&self.theme, self.scale).with_window_focused(self.window_focused);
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
    fn ui_timers_never_reach_the_app_but_app_timers_do() {
        let mut app = UiApp::new(Silent { seen: Vec::new() });
        let mut host = FakeHost::new();
        let ui_id = app
            .set_ui_timer(&mut host, Duration::from_millis(10))
            .unwrap();
        let app_id = host.set_timer_after(Duration::from_millis(10)).unwrap();
        assert_ne!(ui_id, app_id);
        let fired = host.advance(Duration::from_millis(10));
        assert_eq!(fired.len(), 2);
        for timer in fired {
            if let crate::testing::FiredTimer::Notify(id) = timer {
                app.handle(PlatformEvent::Timer(id), &mut host);
            }
        }
        assert_eq!(app.app().seen, [PlatformEvent::Timer(app_id)]);
        // Một hẹn giờ nội bộ chỉ được nhận diện một lần: id đã dùng thì coi như của app.
        app.handle(PlatformEvent::Timer(ui_id), &mut host);
        assert_eq!(app.app().seen.len(), 2);
    }

    #[test]
    fn a_cancelled_ui_timer_never_fires_and_app_timers_are_left_alone() {
        let mut app = UiApp::new(Silent { seen: Vec::new() });
        let mut host = FakeHost::new();
        let ui_id = app
            .set_ui_timer(&mut host, Duration::from_millis(10))
            .unwrap();
        let app_id = host.set_timer_after(Duration::from_millis(10)).unwrap();
        // Hẹn của app không phải hẹn nội bộ: không huỷ được qua đường này.
        assert!(!app.cancel_ui_timer(&mut host, app_id));
        assert_eq!(host.pending_timers(), 2);
        assert!(app.cancel_ui_timer(&mut host, ui_id));
        assert!(!app.cancel_ui_timer(&mut host, ui_id), "huỷ lần hai");
        assert_eq!(host.pending_timers(), 1);
        let fired = host.advance(Duration::from_millis(10));
        assert_eq!(fired, [crate::testing::FiredTimer::Notify(app_id)]);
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

    #[test]
    fn ui_error_display_and_source_are_set() {
        let err: UiError = LayoutError::InvalidViewport(Size::new(f32::NAN, 0.0)).into();
        assert!(err.to_string().contains("layout"));
        assert!(std::error::Error::source(&err).is_some());
    }
}
