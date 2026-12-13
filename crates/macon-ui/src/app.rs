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
//! - độ lệch cuộn đổi (con lăn, thanh cuộn, phím, `UiCx::scroll_into_view`) thì khung kế tiếp chỉ **layout lại** trên
//!   cây đã dựng (`UiRuntime::needs_relayout`), không gọi `view`;
//! - `RedrawRequested` gọi `draw` mỗi khung khi [`UiApp::with_draw`] là `true` (mặc định), kể cả khi danh sách
//!   vẽ không đổi so với khung trước (chủ dự án chưa cho áp dụng tối ưu bỏ qua `draw`); `with_draw(false)`
//!   bỏ lời gọi đó (view, layout và paint vẫn chạy);
//! - `Woken`, `Frame` và `Timer` của app không tự xin khung mới: app tự hẹn khung qua [`UiCx`].
//!
//! Sự kiện input (con trỏ, phím, văn bản, IME) đi vào cây widget trước (hit-test, hover, nhấp, focus, phím
//! tắt; thứ tự đầy đủ ở `dispatch`); phần widget không nhận mới chuyển tới [`Ui::on_platform_event`].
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
use crate::paint::{PaintError, PaintInput, paint_frames};
use crate::runtime::{EventFlow, KeyPress, ReconcileError, Ui, UiRuntime};
use crate::shortcuts::KeyChord;
use crate::themes::Theme;
use crate::widgets::scroll::{self, ScrollIntent};
use crate::widgets::tabs::TabFrames;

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
            dispatch::apply_focus_visible(self.runtime, self.host, Some(id.clone()));
            true
        } else if self.runtime.contains(id) {
            // Runtime và chỉ mục focus được chốt cùng một khung: có trong runtime mà không có trong chỉ mục
            // nghĩa là widget tồn tại nhưng không đủ điều kiện nhận focus.
            self.pending_focus.cancel();
            false
        } else {
            self.pending_focus.request(id.clone());
            // Quyền cuộn của focus đang chờ tính từ lúc gọi (bộ phân xử, `crate::widgets::scroll`): chỉ thực hiện nếu
            // widget nhận được focus ở khung kế tiếp và không có ý định cuộn nào đến sau.
            self.runtime
                .scroll_intent(ScrollIntent::KeyboardFocus(id.clone()));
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
            dispatch::apply_focus_visible(self.runtime, self.host, next);
        }
    }

    /// Experimental: Cuộn để widget `id` hiện trong mọi `ScrollView` tổ tiên của nó ở khung kế tiếp (cuộn ít nhất có
    /// thể; đích cao hơn vùng nhìn thì căn đỉnh), và xin khung đó (chỉ layout lại, không dựng lại `view` trừ khi app
    /// đã đánh dấu). Dùng sau khi thêm mục mới vào danh sách để đưa nó vào tầm nhìn: widget vừa được thêm bởi chính
    /// thông điệp đang xử lý được cuộn tới ở khung dựng ngay sau đó.
    ///
    /// Một khung chỉ thực hiện **yêu cầu cuối cùng**; `id` không có trong khung đó thì yêu cầu bị bỏ (không chờ). Widget
    /// không nằm trong `ScrollView` nào thì không có gì để cuộn. Focus bằng Tab hay `focus*` tự xin việc này; giữa yêu cầu
    /// tường minh này và yêu cầu do focus tự sinh, **lời gọi sau cùng** thắng theo thứ tự gọi API: gọi sau một `focus` cho
    /// widget chưa có (yêu cầu focus đang chờ) thì focus vẫn được thực hiện ở khung kế tiếp nhưng không cuộn tới widget
    /// đó; gọi trước `focus`/`focus_next`/`focus_prev` thì cuộn của focus thắng. Yêu cầu tường minh không bị đổi focus
    /// (chuột, `blur`) huỷ, nhưng bị thao tác cuộn trực tiếp của người dùng đến sau nó và trước khung đó huỷ (nhấn hay kéo
    /// thanh cuộn, con lăn hay phím mà một `ScrollView` nhận): người dùng vừa tự chọn chỗ xem.
    pub fn scroll_into_view(&mut self, id: &WidgetId) {
        self.runtime
            .scroll_intent(ScrollIntent::ScrollIntoView(id.clone()));
        self.host.request_redraw();
    }

    /// Experimental: Bỏ focus (không widget nào giữ focus); phím chỉ còn tới `Ui::on_key`. Yêu cầu cuộn do focus đang chờ
    /// (Tab, `focus*` trước đó, chưa có khung) bị huỷ cùng focus; `scroll_into_view` tường minh vẫn giữ.
    pub fn blur(&mut self) {
        self.pending_focus.cancel();
        self.runtime.scroll_intent(ScrollIntent::Blur);
        dispatch::apply_focus(self.runtime, self.host, None);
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

/// Layout `tree`, chốt state phụ thuộc layout và dựng chỉ mục input của **một** khung: dùng chung cho `rebuild` (cây
/// mới) và `relayout` (cùng cây, chỉ độ lệch cuộn đổi). `size_scale` là (viewport, scale). Chỉ lần layout đầu mới có
/// thể lỗi, và nó chạy trước mọi thay đổi `runtime`/`input` (lỗi giữ nguyên cả hai).
///
/// Thứ tự: layout (đọc độ lệch cuộn trong `runtime`) → ghi độ lệch đã kẹp về `runtime` → chỉ mục input → ngăn xếp
/// modal (focus vào modal vừa mở, trả về khi modal đóng: `dispatch::settle_overlays`) → focus đang chờ, capture → focus
/// do modal đặt mà còn giữ được thì xin cuộn vào tầm nhìn (`ScrollIntent::ModalFocus`) → thực hiện yêu cầu cuộn vào tầm
/// nhìn (`scroll_into_view`, focus bằng phím, focus do modal); nếu có độ lệch đổi thì layout và chỉ mục tính lại một lần
/// với độ lệch mới (rồi focus/capture chốt lại) → quên phím của widget đã mất hay ra ngoài phạm vi focus → hover/con trỏ.
/// `layout` với bản đo chữ của `host`.
fn layout_pass<Msg>(
    tree: &Element<Msg>,
    theme: &Theme,
    (size, scale): (Size, f32),
    runtime: &UiRuntime,
    host: &mut dyn UiHost,
) -> Result<LayoutTree, LayoutError> {
    layout(
        tree,
        &LayoutInput::new(size, scale, theme),
        &mut HostMeasure(host),
        runtime,
    )
}

/// Những gì một lần dựng khung ([`build_frame`]) cần biết về khung trước và về lần `reconcile` của nó.
struct FrameDelta<'a> {
    /// Khung đã vẽ của các thanh tab ở lần vẽ cuối (`UiApp::frames`): `settle_tabs` và `sync_pointer` đọc nó.
    painted: &'a TabFrames,
    /// Widget bị gỡ hoặc reset ở lần dựng này (rỗng khi chỉ layout lại): `Keyboard::frame_committed`.
    gone: &'a [WidgetId],
    /// Widget mới hoặc bị reset ở lần dựng này (rỗng khi chỉ layout lại): `settle_tabs`.
    fresh: &'a [WidgetId],
}

fn build_frame<Msg: Clone>(
    tree: &Element<Msg>,
    theme: &Theme,
    size_scale: (Size, f32),
    runtime: &mut UiRuntime,
    input: &mut InputState,
    delta: FrameDelta<'_>,
    host: &mut dyn UiHost,
) -> Result<(LayoutTree, InputIndex<Msg>), LayoutError> {
    let mut tree_layout = layout_pass(tree, theme, size_scale, runtime, host)?;
    scroll::sync_offsets(runtime, &tree_layout);
    // Từ đây không còn lỗi nào: chỉ mục input, focus đang chờ và hover được chốt cùng khung.
    let mut index = InputIndex::build(tree, &tree_layout);
    // Tab chọn nằm trong dải đã vẽ (reset, chèn tab, tab chọn đổi...), trừ độ lệch người dùng đã chọn. Cuộn của
    // `ScrollView` (kể cả lần layout lại do `apply_request` dưới đây) chỉ dời thanh theo chiều dọc, không đổi hình học
    // của dải, nên một lần là đủ.
    dispatch::settle_tabs(
        delta.painted,
        &index,
        runtime,
        delta.fresh,
        theme,
        size_scale.1,
    );
    // Modal mở/đóng đổi focus (vào modal, trả về) trước khi `UiCx::focus` đang chờ và phạm vi focus được áp. Chỉ layout
    // lại (`gone` rỗng, cùng cây) thì ngăn xếp không đổi và focus không đổi.
    let modal_focus = dispatch::settle_overlays(&index, runtime, delta.gone);
    let wanted = input.keyboard.pending_focus.take();
    dispatch::settle_focus(&index.focus, runtime, wanted);
    dispatch::settle_capture(&index, runtime);
    // Widget ban đầu của modal (hay đích trả về) nằm trong `ScrollView` phải hiện ra như focus bằng phím. Báo SAU
    // `settle_focus`: `UiCx::focus` đang chờ thắng focus của modal, và khi đó yêu cầu cuộn của chính nó còn nguyên.
    if let Some(target) = modal_focus.filter(|target| runtime.focused() == Some(target)) {
        runtime.scroll_intent(ScrollIntent::ModalFocus(target));
    }
    if scroll::apply_request(runtime, &tree_layout, theme, size_scale.1) {
        // Cùng cây, viewport, theme và scale với lần layout đầu (đã thành công) nên không thể lỗi; nếu vẫn lỗi thì
        // giữ bản trước (độ lệch mới hiện ở khung sau).
        if let Ok(next) = layout_pass(tree, theme, size_scale, runtime, host) {
            tree_layout = next;
            index = InputIndex::build(tree, &tree_layout);
            dispatch::settle_focus(&index.focus, runtime, None);
            dispatch::settle_capture(&index, runtime);
        }
    }
    // Phím đang giữ mà đích bị xoá, đặt lại hoặc ra ngoài phạm vi focus mới (modal vừa mở phía trên nó) bị quên, dù
    // đích đó chuyển tiếp hay là `ScrollView` đang cuộn theo lần lặp.
    input
        .keyboard
        .frame_committed(delta.gone, |id| dispatch::key_target_in_scope(&index, id));
    dispatch::sync_pointer(&index, runtime, input, host, delta.painted, false);
    runtime.clear_relayout();
    Ok((tree_layout, index))
}

/// Experimental: Chạy một [`Ui`] trên vòng lặp của engine: cài `engine::platform::App`.
///
/// Lõi là [`UiApp::handle`], nhận `&mut dyn UiHost` nên test được bằng
/// [`FakeHost`](crate::testing::FakeHost) mà không cần cửa sổ, font hay GPU. Quy tắc:
/// - `Resized` lưu kích thước và hệ số tỉ lệ, đánh dấu dựng lại, xin **một** khung (rồi chuyển cho
///   [`Ui::on_platform_event`] để app biết thời điểm bắt đầu, ví dụ để lấy `Proxy`);
/// - thông điệp widget qua [`Ui::on_message`]: cả loạt trong một sự kiện chỉ ra **một** khung;
/// - input (con trỏ, phím, văn bản, IME) đi vào cây widget trước, theo thứ tự ở `dispatch`; thông điệp
///   widget phát ra qua `on_message`; phím tắt cấp app qua [`Ui::on_key`]; phần widget không nhận mới tới
///   `on_platform_event`. Hover, nhấn, focus đổi thì xin khung mà không dựng lại `view`, trừ phím: mọi lần
///   nhấn phím gọi `on_key` (cần `&mut self`) nên đánh dấu dựng lại, kể cả Tab chỉ đổi focus; `on_key` trả
///   [`EventFlow::Handled`] thì UI xin **một** khung (phím tắt thường đổi trạng thái), trả `Continue` thì
///   không (phím đi tiếp theo thứ tự ở `dispatch`; app tự xin khung nếu đã đổi trạng thái); ngoại lệ duy nhất: phím mà một
///   `ScrollView` dùng (mũi tên, PageUp/PageDown, Home/End) chỉ xin khung layout/paint, không dựng lại `view`, trừ khi
///   `on_key` tự đánh dấu (`UiCx::invalidate`, `request_redraw*`) hay cờ dựng lại đã có sẵn;
/// - `Woken` và `Frame` chỉ tới `on_platform_event`, KHÔNG tự xin khung; `FocusChanged` cũng tới đó, và UI
///   ghi nhớ trạng thái focus của cửa sổ (xin khung khi đổi, vì vòng focus vẽ khác), mất focus thì huỷ capture;
/// - `Timer(id)` chỉ tới app khi `id` không phải hẹn giờ nội bộ của UI;
/// - `CloseRequested` thoát trừ khi `on_platform_event` trả [`EventFlow::Handled`];
/// - mọi sự kiện đã chuyển cho app đều đánh dấu dựng lại `view` ở khung kế tiếp (app có `&mut self` nên
///   có thể đã đổi trạng thái);
/// - cuộn (`PlatformEvent::Scroll`) trên thanh tab hay `ScrollView` còn cuộn được do UI xử lý (xem `dispatch`), không tới
///   app; độ lệch cuộn đổi chỉ làm khung kế tiếp layout lại, không dựng lại `view`;
/// - `RedrawRequested` dựng lại (`view`, `reconcile`, `layout`) khi có đánh dấu, luôn `paint` và, khi
///   [`with_draw`](Self::with_draw) là `true` (mặc định), `draw` đúng một lần. Nếu dựng lỗi, khung giữ cây, layout và state runtime (kể cả capture) của khung tốt cuối (hoặc rỗng) và lỗi nằm ở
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
    index: InputIndex<A::Msg>,
    input: InputState,
    /// Khung đã vẽ của các thanh tab ở lần vẽ cuối (nguồn duy nhất cho hit-test của thanh tab, `dispatch`).
    frames: TabFrames,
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
            scroll_line: $app.theme.typography.scroll_line_height,
            frames: &$app.frames,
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
            ime_area: None,
            index: InputIndex::default(),
            input: InputState::default(),
            frames: TabFrames::default(),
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
        self.input.forget_click_chain();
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
        self.input.click_count()
    }

    /// Experimental: Widget người dùng với tới được ở khung đã dựng gần nhất: nhận click hoặc focus, không vô hiệu,
    /// vùng thấy được không rỗng (hộp giao clip giao **cửa sổ**: widget nằm hoàn toàn ngoài cửa sổ không có mặt, trong
    /// modal hay không), và nằm trong **phạm vi modal** (khi có modal: chỉ cây con của modal trên cùng; widget bên dưới
    /// modal không có mặt), theo thứ tự cây. Dùng với [`audit_targets`](crate::testing::audit_targets).
    pub fn interactive_ids(&self) -> Vec<WidgetId> {
        self.index.interactive_ids()
    }

    /// Phần nhìn thấy của widget `id` ở khung đã dựng gần nhất, đúng như hit-test thấy: `rect` giao clip của chỉ mục
    /// input (clip đó đã giao viewport, tức rect của gốc). `None` nếu `id` không có trong chỉ mục. Có thể rỗng (rộng
    /// hoặc cao 0).
    pub(crate) fn hit_region(&self, id: &WidgetId) -> Option<Rect> {
        self.index.hit_region(id)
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
        dispatch::event_started(&mut self.input, &event);
        dispatch::sync_pointer_position(&mut env!(self, host), &event);
        match &event {
            PlatformEvent::RedrawRequested => self.redraw(host),
            PlatformEvent::Resized { size, scale_factor } => {
                self.size = *size;
                self.scale = *scale_factor;
                self.dirty = true;
                host.request_redraw();
                self.forward(&event, None, host);
            }
            PlatformEvent::Timer(id) => {
                if self.ui_timers.remove(id) {
                    // Hẹn giờ nội bộ của UI (hạn nhấp đúp): không tới app.
                    self.input.click_timer_fired(*id);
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
                self.forward(&event, None, host);
            }
            PlatformEvent::PointerMoved { position } => {
                let routed = dispatch::pointer_moved(&mut env!(self, host), *position);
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
                let routed =
                    dispatch::pointer_button(&mut env!(self, host), *button, *state, *position);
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
                        let (flow, rebuild_unless_scrolled) = self.run_on_key(&press, host);
                        if flow == EventFlow::Handled {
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
                        let routed = dispatch::key_pressed(
                            &mut env!(self, host),
                            key,
                            *physical,
                            *modifiers,
                            *repeat,
                        );
                        // Phím mà `ScrollView` đã dùng chỉ đổi độ lệch cuộn (layout/paint): không dựng lại `view` trừ khi
                        // `on_key` đã đánh dấu (app đã đổi trạng thái và tự báo).
                        if std::mem::take(&mut self.input.scrolled_by_key) {
                            self.dirty = rebuild_unless_scrolled;
                        }
                        routed
                    }
                    ButtonState::Released => {
                        dispatch::key_released(&mut env!(self, host), key, *physical)
                    }
                };
                self.finish(routed, &event, host);
            }
            PlatformEvent::Scroll {
                delta, position, ..
            } => {
                let routed = dispatch::scroll(&mut env!(self, host), *delta, *position);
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
    pub fn post(&mut self, messages: impl IntoIterator<Item = A::Msg>, host: &mut dyn UiHost) {
        let mut any = false;
        {
            let mut cx = UiCx {
                host: &mut *host,
                dirty: &mut self.dirty,
                ime_area: &mut self.ime_area,
                viewport: self.size,
                scale_factor: self.scale,
                runtime: &mut self.runtime,
                focus: &self.index.focus,
                pending_focus: &mut self.input.keyboard.pending_focus,
                target: None,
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
            ime_area: &mut self.ime_area,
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
    /// `view`; xin khung khi `Handled` là việc của `handle`. Trả thêm giá trị `dirty` mà khung kế tiếp cần nếu phím
    /// cuối cùng chỉ làm một `ScrollView` cuộn: cờ có sẵn từ trước, hoặc do chính `on_key` đánh dấu (`UiCx::invalidate`,
    /// `request_redraw*`); việc đánh dấu mặc định của lời gọi này thì không tính.
    fn run_on_key(&mut self, press: &KeyPress, host: &mut dyn UiHost) -> (EventFlow, bool) {
        let before = std::mem::replace(&mut self.dirty, false);
        let mut cx = UiCx {
            host,
            dirty: &mut self.dirty,
            ime_area: &mut self.ime_area,
            viewport: self.size,
            scale_factor: self.scale,
            runtime: &mut self.runtime,
            focus: &self.index.focus,
            pending_focus: &mut self.input.keyboard.pending_focus,
            target: None,
        };
        let flow = self.app.on_key(press, &mut cx);
        let by_app = self.dirty;
        self.dirty = true;
        (flow, before || by_app)
    }

    /// Áp kết quả một bước input: thông điệp widget (một sự kiện, một khung) rồi, nếu không widget nào nhận,
    /// chuyển sự kiện gốc cho `on_platform_event`.
    fn finish(&mut self, routed: Routed<A::Msg>, event: &PlatformEvent, host: &mut dyn UiHost) {
        if !routed.messages.is_empty() {
            self.post(routed.messages, host);
        }
        if routed.forward {
            self.forward(event, routed.target.as_ref(), host);
        }
    }

    /// Một khung: dựng lại nếu có đánh dấu, không thì layout lại nếu cuộn đã đổi (U7), ghi tab hover của khung
    /// (`dispatch::commit_hover`), vẽ, rồi **chốt** khung: khung đã vẽ của các thanh tab thay khung cũ và lần nhấn đang
    /// giữ được đối chiếu với nó (`dispatch::frame_committed`; `gone` rỗng khi chỉ layout lại).
    fn redraw(&mut self, host: &mut dyn UiHost) {
        // Mỗi lần dựng khung (dựng lại hay chỉ layout lại) ghi kết quả của nó vào `last_error`: thành công thì xoá lỗi của
        // lần trước (Codex u7-r4 #4: sau một lần dựng lại lỗi, cây tốt cuối vẫn cuộn và layout lại được).
        let mut gone = Vec::new();
        if self.dirty {
            self.dirty = false;
            match self.rebuild(host) {
                Ok(g) => {
                    gone = g;
                    self.last_error = None;
                }
                Err(e) => self.last_error = Some(e),
            }
        } else if self.runtime.needs_relayout() {
            self.last_error = self.relayout(host).err();
        }
        dispatch::commit_hover(
            &self.index,
            &mut self.runtime,
            &self.input,
            &self.theme,
            self.scale,
        );
        let painted = self.paint_tree();
        let (list, frames) = self.list_or_empty(painted);
        self.frames = frames;
        dispatch::frame_committed(
            &self.index,
            &self.frames,
            &self.runtime,
            &mut self.input,
            &gone,
        );
        if self.present {
            host.draw(list);
        }
    }

    /// Khung đã vẽ của các thanh tab ở lần vẽ cuối (test trong crate).
    #[cfg(test)]
    pub(crate) fn tab_frames(&self) -> &TabFrames {
        &self.frames
    }

    /// Kết quả `paint` thành danh sách để `draw`. Lỗi `paint` ghi vào `last_error` và cho **danh sách rỗng**:
    /// không có danh sách tốt cuối để giữ, vì `rebuild` đã chốt cây và runtime mới trước khi `paint` chạy (khác
    /// lỗi ở `view`/`reconcile`/`layout`, nơi `rebuild` giữ nguyên trạng thái tốt). Hiện không chạm tới qua
    /// API công khai vì `paint` (bản giữ chỗ) luôn trả `Ok`.
    /// Không vẽ gì thì cũng không có khung thanh tab nào (không gì bấm được).
    fn list_or_empty(
        &mut self,
        painted: Result<(DisplayList, TabFrames), PaintError>,
    ) -> (DisplayList, TabFrames) {
        match painted {
            Ok(painted) => painted,
            Err(e) => {
                self.last_error = Some(e.into());
                (DisplayList::new(), TabFrames::default())
            }
        }
    }

    /// `view → reconcile → layout`. Giao dịch: lỗi giữ nguyên cây, layout, chỉ mục input, theme VÀ runtime
    /// (state widget, pointer capture, focus) của khung trước. `reconcile` chạy trên bản sao của runtime; chỉ khi layout cũng
    /// thành công bản sao mới thay bản cũ (layout có thể đọc state đã reconcile nên không thể chạy trước).
    /// Trả các widget bị gỡ hoặc reset (cho `dispatch::frame_committed`).
    fn rebuild(&mut self, host: &mut dyn UiHost) -> Result<Vec<WidgetId>, UiError> {
        let theme = self.app.theme();
        let tree = self.app.view();
        self.view_count += 1;
        let mut runtime = self.runtime.clone();
        let report = runtime.reconcile(&tree)?;
        // Thanh tab mới hay bị reset ở lần dựng này: `settle_tabs` không coi độ lệch của chúng là lựa chọn của người dùng.
        let fresh: Vec<WidgetId> = report.added.iter().chain(&report.reset).cloned().collect();
        let gone: Vec<WidgetId> = report
            .removed
            .iter()
            .chain(&report.reset)
            .cloned()
            .collect();
        let (tree_layout, index) = build_frame(
            &tree,
            &theme,
            (self.size, self.scale),
            &mut runtime,
            &mut self.input,
            FrameDelta {
                painted: &self.frames,
                gone: &gone,
                fresh: &fresh,
            },
            host,
        )?;
        self.index = index;
        self.runtime = runtime;
        self.theme = theme;
        self.layout = tree_layout;
        self.tree = Some(tree);
        Ok(gone)
    }

    /// Chỉ layout lại (không `view`, không `reconcile`) trên cây của khung đã dựng, khi chỉ có độ lệch cuộn đổi
    /// (`UiRuntime::needs_relayout`): con lăn, thanh cuộn, phím cuộn, `scroll_into_view`, cuộn dải tab. Lỗi (không thể xảy ra với
    /// cây đã dựng được, vì đầu vào layout không đổi) giữ nguyên khung trước.
    fn relayout(&mut self, host: &mut dyn UiHost) -> Result<(), UiError> {
        let Some(tree) = &self.tree else {
            self.runtime.clear_relayout();
            return Ok(());
        };
        let (tree_layout, index) = build_frame(
            tree,
            &self.theme,
            (self.size, self.scale),
            &mut self.runtime,
            &mut self.input,
            FrameDelta {
                painted: &self.frames,
                gone: &[],
                fresh: &[],
            },
            host,
        )?;
        self.index = index;
        self.layout = tree_layout;
        Ok(())
    }

    fn paint_tree(&self) -> Result<(DisplayList, TabFrames), PaintError> {
        let Some(tree) = &self.tree else {
            return Ok((DisplayList::new(), TabFrames::default()));
        };
        let input = PaintInput::new(&self.theme, self.scale)
            .with_focused(self.runtime.focused())
            .with_window_focused(self.window_focused);
        paint_frames(tree, &self.layout, &self.runtime, &input)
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
            app.list_or_empty(Ok((DisplayList::new(), TabFrames::default()))),
            (DisplayList::new(), TabFrames::default())
        );
        assert!(app.last_error().is_none());
        let (list, frames) = app.list_or_empty(Err(PaintError::Clip("hỏng".into())));
        assert_eq!(list, DisplayList::new());
        assert_eq!(
            frames,
            TabFrames::default(),
            "không vẽ gì thì không có vùng bấm"
        );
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
