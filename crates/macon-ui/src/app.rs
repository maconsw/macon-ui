//! Cầu nối giữa lớp UI và vòng lặp của engine.
//!
//! [`UiHost`] gom mọi thứ UI cần từ môi trường chạy (đo chữ, hẹn giờ, vẽ, con trỏ, IME, clipboard). Lý do tồn tại:
//! `Context` của engine **không dựng được** từ ngoài engine, nên logic UI nhận `&mut dyn UiHost` thay vì
//! `&mut Context`. Nhờ vậy layout, vẽ, sự kiện và focus đều test được bằng CPU với
//! [`FakeHost`](crate::testing::FakeHost), không cần font hay GPU.
//!
//! [`UiApp`] cài `engine::platform::App` cho một [`Ui`] và là lõi của vòng lặp UI; [`run`] mở cửa sổ và chạy
//! nó. Mỗi khung đi qua đường ống `view → reconcile → layout → paint → draw`:
//! - `view` chỉ chạy **lười**, ở `RedrawRequested` khi có thay đổi (`dirty`), nhiều nhất một lần mỗi khung;
//! - độ lệch cuộn đổi (con lăn, thanh cuộn, phím, `UiCx::scroll_into_view`) thì khung kế tiếp chỉ **layout lại** trên
//!   cây đã dựng (`UiRuntime::needs_relayout`), không gọi `view`; hàng của danh sách ảo ([`crate::widgets::virtual_list`])
//!   mà cuộn đưa vào vùng nhìn được dựng từ closure của nó và áp vào cây đó;
//! - `RedrawRequested` gọi `draw` mỗi khung khi [`UiApp::with_draw`] là `true` (mặc định), kể cả khi danh sách
//!   vẽ không đổi so với khung trước (chủ dự án chưa cho áp dụng tối ưu bỏ qua `draw`); `with_draw(false)`
//!   bỏ lời gọi đó (view, layout và paint vẫn chạy);
//! - `Woken`, `Frame` và `Timer` của app không tự xin khung mới: app tự hẹn khung qua [`UiCx`].
//!
//! Sự kiện input (con trỏ, phím, văn bản, IME) đi vào cây widget trước (hit-test, hover, nhấp, focus, phím
//! tắt; thứ tự đầy đủ ở `dispatch`); phần widget không nhận mới chuyển tới [`Ui::on_platform_event`]. Canvas
//! nhận phần của nó qua bộ nhận riêng (`Canvas::on_event`), không qua `on_platform_event`.
//! Tiêu đề cửa sổ chỉ đặt lúc mở ([`run`]): engine có `Context::set_title` nhưng `UiHost`, `UiCx` không nối nó (xem [`run`]).

use std::fmt;
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use crate::components::Element;
use crate::components::kinds::list::LIST_TAG;
use crate::components::kinds::split::SplitAxis;
use crate::components::kinds::virtual_list::VIRTUAL_TAG;
use crate::dispatch::{
    self, CanvasInput, Env, InputIndex, InputState, PendingSizes, Routed, UiTimers,
};
use crate::engine::Error;
use crate::engine::clipboard::ClipboardError;
use crate::engine::display_list::DisplayList;
use crate::engine::geometry::{Point, Rect, Size};
use crate::engine::graphics::image::DecodedImage;
use crate::engine::graphics::texture::TextureHandle;
use crate::engine::input::ButtonState;
use crate::engine::platform::{
    self, App, Context, PlatformEvent, SystemTheme, WindowCommand, WindowConfig,
};
use crate::engine::scheduler::{Proxy, TimerId};
use crate::engine::text::TextStyle;
use crate::id::{Key as WidgetKey, WidgetId};
use crate::invalidation::{EnvChange, FRESH, Invalidation, InvalidationCounts, classify_env};
use crate::layouts::{
    CheckedLayoutInput, LayoutError, LayoutInput, LayoutTree, TextMeasure, check_layout_input,
    layout_resolved,
};
use crate::paint::{PaintError, PaintInput, paint_measured};
use crate::runtime::{
    EventFlow, KeyPress, ReconcileError, ReconcileReport, ResolvedTree, Ui, UiRuntime,
};
use crate::shortcuts::KeyChord;
use crate::themes::Theme;
use crate::widget_state::canvas::{ClickStep, Life, NoTimers};
use crate::widget_state::scroll::ScrollIntent;
use crate::widget_state::virtual_list::VirtualCalls;
use crate::widgets::list::{self, RowTexts};
use crate::widgets::scroll;
use crate::widgets::tabs::TabFrames;
use crate::widgets::text_area::{self, AreaFrame, AreaFrames};
use crate::widgets::text_input::{
    self, CachedMeasureCaret, CaretBlink, CaretMetrics, CaretStops, ClipboardRequest, FrameInput,
    SegmentWidths, TextEvent, TextFrames, single_line,
};
use crate::widgets::tooltip::TooltipFrame;
use crate::widgets::virtual_list::{self, VirtualListError, Window};

pub use crate::host::UiHost;
pub use crate::runtime::cx::UiCx;

// ---------------------------------------------------------------------------------------------
// UiCx
// ---------------------------------------------------------------------------------------------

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

    /// Experimental: Thoát vòng lặp ngay, **không** phát `PlatformEvent::CloseRequested`. Nút đóng tự vẽ của app có hỏi
    /// "chưa lưu" phải gọi cùng hàm với `CloseRequested` rồi mới gọi `exit`, nếu không câu hỏi bị bỏ qua (ví dụ:
    /// `examples/custom_header.rs`).
    pub fn exit(&mut self) {
        self.host.exit();
        *self.exited = true;
    }

    /// Experimental: Gửi một lệnh cửa sổ (kéo, thu nhỏ, phóng to, mở menu) cho app tự vẽ thanh tiêu đề
    /// (`WindowConfig::with_frame(WindowFrame::Custom)`). Áp sau sự kiện hiện tại; lần gọi cuối trong một sự kiện thắng.
    /// `Drag` chỉ có tác dụng khi nút trái đang giữ. Ví dụ đầy đủ: `examples/custom_header.rs`.
    pub fn window_command(&mut self, command: WindowCommand) {
        self.host.window_command(command);
    }

    /// Experimental: Chế độ sáng hay tối mà người dùng đặt cho hệ điều hành; `None` là hệ thống không cho biết (không
    /// phải "sáng"), khi đó app tự chọn. Trên engine thật có giá trị ngay từ sự kiện đầu tiên, nên app chạy bằng [`run`]
    /// đọc nó ở `Resized` đầu tiên trong [`Ui::on_platform_event`] để chọn `Theme` lúc mở (rồi gọi
    /// [`UiCx::request_redraw`]); đổi sau đó thì có `PlatformEvent::SystemThemeChanged`. macon-ui không tự đổi `Theme`.
    /// Linux, Android, iOS luôn là `None` (engine).
    pub fn system_theme(&self) -> Option<SystemTheme> {
        self.host.system_theme()
    }

    /// Experimental: Tạo texture từ `image`; app giữ tay cầm và tự huỷ bằng [`UiCx::destroy_texture`] (UI không bao giờ tự
    /// huỷ). Có hiệu lực ngay và vẽ được ngay; kết quả GPU (`Ready`, `Failed`) tới [`Ui::on_platform_event`] bằng
    /// `PlatformEvent::TextureStatus`. Không tự xin khung. Để hiện nó, dựng
    /// [`ImageSource::new`](crate::widgets::image::ImageSource::new) từ tay cầm và cỡ của `image`.
    ///
    /// `Failed` cũng không tự xin khung: nhận nó thì app đổi trạng thái (ví dụ về `ImageSource::placeholder` hay một
    /// thông báo lỗi) **và** gọi [`UiCx::request_redraw`].
    ///
    /// Cửa sổ mất GPU rồi có lại thì phát `PlatformEvent::GpuRestored`: mọi tay cầm tạo trước đó chết
    /// (`Error::InvalidHandle`), app tạo lại texture ngay ở đó (engine tự xin khung).
    ///
    /// Lời gọi nhân alpha trên luồng UI: hãy giải mã ở luồng nền rồi gọi [`Proxy::wake`]. Lỗi trả nguyên của host:
    /// `InvalidSize` khi cạnh vượt [`UiCx::max_texture_dimension`], `Budget` khi thiếu ngân sách, `DeviceLost` khi mất
    /// thiết bị, `NoAdapter` khi máy không có adapter (headless), `Device` khi host không có bộ vẽ.
    pub fn create_texture(&mut self, image: &DecodedImage) -> Result<TextureHandle, Error> {
        self.host.create_texture(image)
    }

    /// Experimental: Thay vùng cỡ `image` tại `origin` (pixel) của `texture`. **Không** tự xin khung: gọi
    /// [`UiCx::request_redraw`] để thấy nội dung mới; `view` không cần đổi vì tay cầm giữ nguyên.
    pub fn update_texture(
        &mut self,
        texture: TextureHandle,
        origin: (u32, u32),
        image: &DecodedImage,
    ) -> Result<(), Error> {
        self.host.update_texture(texture, origin, image)
    }

    /// Experimental: Huỷ `texture`; tay cầm chết ngay. Phần tử ảnh còn dùng nó chỉ vẽ nền `surface`, khung không lỗi.
    ///
    /// Phần tử đang hiện chỉ đổi ở khung sau, và lời gọi này **không** tự xin khung. Theo tài liệu engine, byte của
    /// texture chỉ được trả lại khi GPU xong và engine biết điều đó: ở cửa sổ cần ít nhất hai khung nữa sau lần huỷ
    /// (cửa sổ đứng yên giữ byte tới khi có thêm khung hoặc tới khi một lần tạo thiếu chỗ).
    pub fn destroy_texture(&mut self, texture: TextureHandle) -> Result<(), Error> {
        self.host.destroy_texture(texture)
    }

    /// Experimental: Cạnh lớn nhất (pixel) của một texture; `None` khi chưa có bộ vẽ.
    pub fn max_texture_dimension(&self) -> Option<u32> {
        self.host.max_texture_dimension()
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
    /// Widget đã cuộn khỏi vùng nhìn của `ScrollView` vẫn focus được và được cuộn vào tầm nhìn, kể cả khi nó đang giữ focus
    /// sẵn (`focus_next` và `focus_prev` cũng vậy).
    ///
    /// Nếu `id` **có** trong cây hiện tại nhưng không focus được (vô hiệu, `focusable(false)`, không có vùng thấy
    /// được mà cuộn cũng không hiện ra, hay nằm ngoài phạm vi focus) thì lời gọi bị **từ chối ngay**: trả `false`, focus không đổi, KHÔNG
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
            dispatch::apply_focus_visible(self.focus, self.runtime, self.host, Some(id.clone()));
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
        let runtime = &*self.runtime;
        let active = |list: &WidgetId, row: &WidgetKey| dispatch::is_active_row(runtime, list, row);
        let next = self.focus.step(runtime.focused(), backwards, active);
        let next = next.cloned();
        if next.is_some() {
            dispatch::apply_focus_visible(self.focus, self.runtime, self.host, next);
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
    /// khi vùng khác vùng **cuối cùng thực sự gửi cho host**, dù do app hay do canvas đang focus gửi (một trạng
    /// thái chung); lỗi (vùng không hữu hạn hoặc kích thước âm) không được ghi nhớ.
    pub fn set_ime_cursor_area(&mut self, area: Rect) -> Result<(), Error> {
        dispatch::report_ime_area(self.ime_area, self.host, area)
    }

    /// Experimental: Ghi `text` vào clipboard ([`UiHost::set_clipboard_text`]), ví dụ từ nút "Chép" của app. Lỗi của host
    /// trả nguyên: `TooLarge` khi dài hơn `MAX_CLIPBOARD_TEXT_BYTES` (engine), `Unavailable` khi host không có clipboard
    /// (mặc định của trait). `Ok` chỉ nghĩa là host nhận lệnh: `Context` của engine áp nó sau sự kiện, bỏ nó khi cửa sổ không
    /// focus, và không báo lỗi ghi của hệ điều hành. Không log `text`.
    pub fn set_clipboard_text(&mut self, text: impl Into<String>) -> Result<(), ClipboardError> {
        self.host.set_clipboard_text(text.into())
    }

    /// Experimental: Xin đọc clipboard ([`UiHost::request_clipboard_text`]). Câu trả lời tới [`Ui::on_platform_event`] bằng
    /// `PlatformEvent::ClipboardText` ngay sau sự kiện hiện tại; host trả lời muộn hơn (sau một sự kiện khác) thì câu trả lời
    /// bị bỏ, không tới app. Gọi trong sự kiện có `exit` thì không có câu trả lời nào tới app. Engine chỉ đọc khi yêu cầu được gửi trong lúc xử lý một
    /// phím hay nút chuột (kể cả `on_message` của một nút vừa được nhấp) và cửa sổ có focus; ngoài đó câu trả lời là
    /// `Err(NotAllowed)`. Ngoại lệ: gọi trong lúc đang xử lý chính `ClipboardText` (ví dụ ở `on_platform_event` khi nhận câu
    /// trả lời, ở `on_message` mà câu trả lời gây ra hay của callback canvas chạy đầu lượt đó, hay trong
    /// [`UiApp::post`] với scope của `handle` đó) thì yêu cầu bị bỏ, không có câu trả lời nào (engine, và
    /// [`FakeHost`](crate::testing::FakeHost) cũng vậy). Trong [`UiApp::post`] với scope cũ (không phải của lần `handle`
    /// gần nhất), yêu cầu vẫn tới host nhưng câu trả lời không tới app. Nếu trong cùng sự kiện một ô nhập cũng xin (`Ctrl+V`, hay lần đọc xác
    /// nhận của `Ctrl+X`), cả ô lẫn app nhận cùng câu trả lời (engine chỉ gửi một). Host không có clipboard (mặc định của
    /// trait) không trả lời.
    pub fn request_clipboard_text(&mut self) {
        *self.clipboard_asked = true;
        self.host.request_clipboard_text();
    }
}

// ---------------------------------------------------------------------------------------------
// UiError
// ---------------------------------------------------------------------------------------------

/// Experimental: Lỗi khi dựng một khung (xem [`UiApp::last_error`]), hoặc khi đồng bộ chuyển trạng thái canvas
/// không xong trong một sự kiện (xem [`UiApp::settle_error`]).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum UiError {
    /// Cây `view` không hợp lệ (ví dụ trùng khóa trong cùng cha).
    Reconcile(ReconcileError),
    /// Layout từ chối (ví dụ viewport không hữu hạn).
    Layout(LayoutError),
    /// Vẽ lỗi (nhóm clip không hợp lệ).
    Paint(PaintError),
    /// Chuyển trạng thái canvas do `Ui::on_message` gây ra lồng nhau quá `limit` tầng trong một sự kiện: app đổi focus
    /// mãi (ví dụ mỗi `FocusGained` lại gọi `UiCx::focus` sang canvas khác, quay vòng). UI dừng đồng bộ thay vì treo;
    /// phần chưa báo được báo ở sự kiện kế, và trong lúc đó phím, chữ, IME không tới canvas chưa nhận `FocusGained`.
    SettleLimit {
        /// Số tầng tối đa (`MAX_SETTLE_DEPTH`).
        limit: usize,
    },
    /// Danh sách ảo mô tả sai các hàng của nó (xem [`VirtualListError`]).
    VirtualList(VirtualListError),
}

impl fmt::Display for UiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Reconcile(e) => write!(f, "invalid view tree: {e}"),
            Self::Layout(e) => write!(f, "layout error: {e}"),
            Self::Paint(e) => write!(f, "paint error: {e}"),
            Self::SettleLimit { limit } => write!(
                f,
                "canvas state transitions caused by on_message nested more than {limit} levels in one event \
                 (app keeps moving focus?)"
            ),
            Self::VirtualList(e) => write!(f, "invalid virtual list: {e}"),
        }
    }
}

impl std::error::Error for UiError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Reconcile(e) => Some(e),
            Self::Layout(e) => Some(e),
            Self::Paint(e) => Some(e),
            Self::SettleLimit { .. } => None,
            Self::VirtualList(e) => Some(e),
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

impl From<VirtualListError> for UiError {
    fn from(e: VirtualListError) -> Self {
        Self::VirtualList(e)
    }
}

/// Experimental: Bộ đếm tất định của **một** khung: lần `RedrawRequested` gần nhất của [`UiApp`] (đọc qua
/// [`UiApp::frame_stats`]). Mọi trường là số đếm công việc (không phải thời gian), nên hai lần chạy cùng chuỗi sự kiện
/// cho cùng giá trị; dùng được làm cổng trong test. Trường mới có thể được thêm (`#[non_exhaustive]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct UiFrameStats {
    /// Số lần `Ui::view` chạy trong khung (0 hoặc 1).
    pub view_calls: u64,
    /// Số lần dựng lại **thành công** (`view → reconcile → layout` đã chốt) trong khung (0 hoặc 1). Dựng lỗi (trùng
    /// khoá, viewport hỏng) có `view_calls = 1` nhưng `rebuilds = 0`. Lần áp thứ hai của danh sách ảo lỗi (E3, xem
    /// [`UiApp::last_error`]) vẫn là 1: khung được chốt trên lần áp đầu.
    pub rebuilds: u64,
    /// Số widget của cây mà `reconcile` đã áp, cộng qua **mọi lần áp** của khung (`applies`): lần áp của dựng lại, và
    /// lần áp mà danh sách ảo cần để dựng hàng mới, kể cả ở khung chỉ cuộn không gọi `view` (kéo con trượt xa: `applies`
    /// 1, `view_calls` 0, trường này bằng số widget của cây đã mở rộng). 0 khi khung không áp lần nào: chỉ vẽ lại, chỉ
    /// layout lại mà hàng đang có còn phủ vùng nhìn, hay lỗi trước khi áp (E1, E2). Ba trường kế cũng đếm theo lần áp như
    /// vậy.
    pub nodes_reconciled: u64,
    /// Số nút **cấp mới** trong các lần áp của khung: mỗi widget mới xuất hiện hoặc bị đặt lại (đổi loại, hoặc tổ tiên đổi
    /// loại) là một, kể cả hàng danh sách ảo mới vào dải được dựng. Cây không đổi thì bằng 0 (runtime không bị sao chép,
    /// widget còn lại giữ nút của nó).
    pub node_allocs: u64,
    /// Số nút **giữ đời** mà các lần áp của khung đã so phần tử cũ với phần tử mới để sinh bit invalidation (ADR 0017
    /// QĐ-2). Nút mới hay bị đặt lại không được so (chúng nhận `STRUCTURE | LAYOUT | PAINT`). 0 khi khung không áp lần nào.
    pub nodes_classified: u64,
    /// Số đời nút kết thúc trong các lần áp của khung: widget bị gỡ (kể cả hàng danh sách ảo rời dải được dựng khi cuộn),
    /// cộng widget bị đặt lại (đời cũ của nó). 0 khi khung không áp lần nào.
    pub nodes_removed: u64,
    /// Số nút của cây mang từng bit invalidation trong khung (chốt ngay trước khi vẽ). Nguồn bit: lần dựng lại của khung;
    /// và, so với lần vẽ thành công gần nhất:
    /// - state của widget (`WidgetState`);
    /// - khung chữ của `TextInput` (cuộn ngang, pha nhấp nháy) và khung vùng của `TextArea` (cuộn ngang và dọc, pha nhấp
    ///   nháy), kể cả khi ô bắt đầu hay thôi có khung;
    /// - môi trường, trên mọi nút: theme, viewport, tỉ lệ, thế hệ chữ;
    /// - focus của cửa sổ, trên nút đang focus và mọi canvas.
    ///
    /// Chưa có lần vẽ nào để so (khung đầu, sau một lần vẽ lỗi hay một khung vẽ trên layout cũ vì lần dựng khung lỗi) thì
    /// mọi nút mang đủ bit. **Chưa** dùng để bỏ việc: mỗi `RedrawRequested` vẫn vẽ cả cây, và layout cả cây chạy khi dựng
    /// lại hay khi có yêu cầu layout lại (cuộn), như trước U-R2.
    pub bit_counts: InvalidationCounts,
    /// Số lượt layout cả cây trong khung: nhiều nhất 2 (lần hai khi một yêu cầu cuộn vào tầm nhìn đổi độ lệch, hay khi danh
    /// sách ảo phải dựng thêm hàng sau lượt đầu); 0 khi khung chỉ vẽ lại hoặc dựng lỗi.
    pub layout_passes: u64,
    /// Số lần áp cây vào runtime (`reconcile`) trong khung: nhiều nhất 2. Không có danh sách ảo thì là 1 khi dựng lại, 0 khi
    /// không; danh sách ảo thêm một lần khi phải dựng hàng khác (cuộn, hay vùng nhìn khác dự đoán).
    pub applies: u64,
    /// Số lời gọi closure `row` của các danh sách ảo kể từ khung trước (gồm lời gọi khi xử lý phím giữa hai khung).
    pub row_calls: u64,
    /// Số lời gọi closure `key_of` của các danh sách ảo kể từ khung trước, kể cả lúc quét.
    pub key_of_calls: u64,
    /// Số lần quét `key_of` để tìm lại mục hoạt động của một danh sách ảo kể từ khung trước.
    pub virtual_key_scans: u64,
}

/// Đầu vào môi trường của layout **đã áp** (`UiApp::layout`): viewport và tỉ lệ của đầu vào đã kiểm
/// (`CheckedLayoutInput`), thế hệ chữ của bản đo lúc đó. Chỉ ghi cùng lúc với `UiApp::layout` (dựng lại hay layout lại
/// thành công), nên đầu vào mà lần dựng vừa từ chối (viewport hỏng, `view` hỏng) không bao giờ vào đây.
#[derive(Debug, Clone, Copy)]
struct LaidOutEnv {
    viewport: Size,
    scale: f32,
    text_generation: u64,
}

impl LaidOutEnv {
    /// Môi trường của layout dựng từ `checked` với bản đo của thế hệ chữ `text_generation`.
    fn of(checked: &CheckedLayoutInput<'_>, text_generation: u64) -> Self {
        let input = checked.get();
        Self {
            viewport: input.viewport,
            scale: input.scale_factor,
            text_generation,
        }
    }

    /// Bit của layout đã áp đổi từ `self` sang `now` (số thực so theo bit, như các setter của runtime).
    fn diff(&self, now: &Self) -> Invalidation {
        let mut bits = Invalidation::NONE;
        if self.viewport.width.to_bits() != now.viewport.width.to_bits()
            || self.viewport.height.to_bits() != now.viewport.height.to_bits()
        {
            bits |= classify_env(EnvChange::Viewport);
        }
        if self.scale.to_bits() != now.scale.to_bits() {
            bits |= classify_env(EnvChange::ScaleFactor);
        }
        if self.text_generation != now.text_generation {
            bits |= classify_env(EnvChange::TextGeneration);
        }
        bits
    }
}

/// Môi trường của một lần vẽ thành công (mốc so của bit môi trường ở các khung sau, `UiApp::seal_invalidation`). Mọi
/// trường là **đúng giá trị mà lần vẽ đó đọc**, từ trạng thái đã chốt: không trường nào lấy từ đầu vào mà lần dựng khung
/// đã từ chối (`changes/U-R2.md`, bảng "Trường mốc").
#[derive(Debug, Clone, Copy)]
struct PaintedEnv {
    /// Theme của cây đã dựng (`UiApp::theme`: chỉ đổi cùng lần dựng thành công; layout và vẽ cùng đọc).
    theme: Theme,
    /// Đầu vào của layout đã áp (`UiApp::laid_out`); `None` khi chưa có layout nào được áp.
    layout: Option<LaidOutEnv>,
    /// Tỉ lệ của painter (`UiApp::scale`, đã lọc ở `Resized`): khác tỉ lệ của layout khi lần dựng từ chối viewport đi
    /// kèm tỉ lệ mới. Chỉ vẽ đọc nó trên layout cũ.
    paint_scale: f32,
    /// Thế hệ chữ của lần vẽ (khoá canvas K6, chữ do host vẽ): khác thế hệ của layout khi font đổi mà lần dựng lỗi.
    paint_text_generation: u64,
    /// Focus của cửa sổ, vẽ đọc thẳng: vòng focus của nút đang focus và painter của mọi canvas.
    window_focused: bool,
}

impl PaintedEnv {
    /// Bit môi trường (toàn cây) từ `self` (khung trước) sang `now`, và focus của cửa sổ có đổi không (cho `PAINT` trên
    /// nút đang focus và mọi canvas, `UiRuntime::seal_frame_bits`). Đầu vào của layout đã áp cho bit của
    /// `classify_env`; tỉ lệ hay thế hệ chữ chỉ painter đọc (layout giữ đầu vào cũ) cho `PAINT`.
    fn diff(&self, now: &Self) -> (Invalidation, bool) {
        let mut bits = Invalidation::NONE;
        if self.theme != now.theme {
            bits |= classify_env(EnvChange::Theme);
        }
        bits |= match (&self.layout, &now.layout) {
            (Some(before), Some(after)) => before.diff(after),
            (None, None) => Invalidation::NONE,
            _ => {
                classify_env(EnvChange::Viewport)
                    | classify_env(EnvChange::ScaleFactor)
                    | classify_env(EnvChange::TextGeneration)
            }
        };
        if self.paint_scale.to_bits() != now.paint_scale.to_bits()
            || self.paint_text_generation != now.paint_text_generation
        {
            bits |= Invalidation::PAINT;
        }
        (bits, self.window_focused != now.window_focused)
    }
}

// ---------------------------------------------------------------------------------------------
// UiApp
// ---------------------------------------------------------------------------------------------

/// Số tầng chuyển trạng thái lồng nhau tối đa trong một lần settle (chặn vòng vô hạn khi app đổi focus qua lại ở mỗi
/// `FocusGained`). Settle bắt đầu ở tầng 1; mỗi `on_message` của một chuyển trạng thái mà **đổi focus** (thứ duy nhất
/// `UiCx` đổi được và sinh ra chuyển trạng thái mới) đưa phần còn lại xuống một tầng. Một `on_message` ở tầng này mà còn
/// đổi focus thì UI dừng settle (`UiError::SettleLimit` nếu còn việc). Việc không do `on_message` sinh ra (`Resized` của
/// nhiều canvas, nhiều thông báo mất trạng thái) không tốn tầng: chúng hữu hạn.
const MAX_SETTLE_DEPTH: usize = 8;

/// Bản đo chữ bọc một `&mut dyn UiHost` (không upcast được `dyn UiHost` sang `dyn TextMeasure`).
struct HostMeasure<'a>(&'a mut dyn UiHost);

impl TextMeasure for HostMeasure<'_> {
    fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
        self.0.measure_text(text, style)
    }
}

/// Chạy `f` với `CaretMetrics` của host ([`UiHost::caret_metrics`]), không có thì với bản đo theo đoạn trên
/// `measure_text` của host, nhớ bề rộng đoạn trong `cache` (thế hệ chữ `generation`). Chỗ duy nhất chọn bản đo con trỏ;
/// chỉ việc dựng khung đã vẽ đo chữ (hit-test chuột tra bảng của khung, không đo).
fn with_caret_metrics<R>(
    host: &mut dyn UiHost,
    cache: &mut SegmentWidths,
    generation: u64,
    f: impl FnOnce(&mut dyn CaretMetrics) -> R,
) -> R {
    if let Some(metrics) = host.caret_metrics() {
        return f(metrics);
    }
    f(&mut CachedMeasureCaret {
        measure: HostMeasure(host),
        cache,
        generation,
    })
}

/// Nguồn số đo của hàng danh sách trên host ([`list::RowHost`], quy tắc duy nhất ở đó): bề rộng **liền chuỗi** từ
/// [`UiHost::measure_text`] của chính chuỗi (một dòng); bảng vị trí con trỏ, chỉ để đề xuất chỗ cắt, qua
/// [`with_caret_metrics`] (cùng bản đo và bộ nhớ đoạn với ô nhập).
struct HostRows<'a> {
    host: &'a mut dyn UiHost,
    cache: &'a mut SegmentWidths,
    generation: u64,
}

impl list::RowHost for HostRows<'_> {
    fn caret_stops(&mut self, text: &str, style: &TextStyle) -> CaretStops {
        with_caret_metrics(&mut *self.host, self.cache, self.generation, |metrics| {
            CaretStops::measure(metrics, text, style)
        })
    }

    fn text_width(&mut self, text: &str, style: &TextStyle) -> f32 {
        self.host.measure_text(text, &single_line(style)).width
    }
}

/// Layout `tree`, chốt state phụ thuộc layout và dựng chỉ mục input của **một** khung: dùng chung cho `rebuild` (cây
/// mới) và `relayout` (cùng cây, chỉ độ lệch cuộn đổi). Không có đường lỗi: nơi gọi đã kiểm cây (`ResolvedTree`, trùng
/// khoá) và đầu vào layout (`CheckedLayoutInput`, viewport) **trước** khi đổi `runtime`/`input` (kiểm trước rồi áp).
///
/// Thứ tự: layout (đọc độ lệch cuộn trong `runtime`) → ghi độ lệch đã kẹp về `runtime` → chỉ mục input → ngăn xếp
/// modal (focus vào modal vừa mở, trả về khi modal đóng: `dispatch::settle_overlays`) → focus đang chờ, capture → focus
/// do modal đặt mà còn giữ được thì xin cuộn vào tầm nhìn (`ScrollIntent::ModalFocus`) → thực hiện yêu cầu cuộn vào tầm
/// nhìn (`scroll_into_view`, focus bằng phím, focus do modal); nếu có độ lệch đổi thì layout và chỉ mục tính lại một lần
/// với độ lệch mới (rồi focus/capture chốt lại); danh sách ảo còn thiếu hàng thấy được thì hàng được dựng và cây được áp lần
/// thứ hai ngay trước lượt tính lại đó → quên phím của widget đã mất hay ra ngoài phạm vi focus → hover/con trỏ.
///
/// Riêng hàm này là lượt `layout` với bản đo chữ của `host`; các bước trên nằm ở [`build_frame`].
fn layout_pass<Msg>(
    tree: &ResolvedTree<'_, Msg>,
    input: &CheckedLayoutInput<'_>,
    runtime: &UiRuntime,
    host: &mut dyn UiHost,
) -> LayoutTree {
    layout_resolved(tree, input, &mut HostMeasure(host), runtime)
}

/// Những gì một lần dựng khung ([`build_frame`]) cần biết về khung trước và về lần `reconcile` của nó.
struct FrameDelta<'a> {
    /// Khung đã vẽ của các thanh tab ở lần vẽ cuối (`UiApp::frames`): `settle_tabs` và `sync_pointer` đọc nó.
    painted: &'a TabFrames,
    /// Widget bị gỡ hoặc reset, và widget mới hoặc bị reset, ở lần áp vừa rồi (rỗng khi chỉ layout lại).
    lives: Lives,
}

/// Các đời widget mà những lần áp của một khung kết thúc và bắt đầu.
#[derive(Debug, Default)]
struct Lives {
    /// Bị gỡ hoặc reset: `Keyboard::frame_committed`, `settle_overlays`, `dispatch::frame_committed`.
    gone: Vec<WidgetId>,
    /// Mới hoặc bị reset: `settle_tabs`.
    fresh: Vec<WidgetId>,
}

impl Lives {
    fn of(report: &ReconcileReport) -> Self {
        let added = report.added.iter().chain(&report.reset);
        let removed = report.removed.iter().chain(&report.reset);
        Self {
            gone: removed.cloned().collect(),
            fresh: added.cloned().collect(),
        }
    }
}

/// Kết quả của một lần dựng khung.
struct Built<Msg> {
    layout: LayoutTree,
    index: InputIndex<Msg>,
    /// Cây của lần áp thứ hai (danh sách ảo phải dựng thêm hàng); `None`: cây đã đưa vào là cây cuối.
    tree: Option<Element<Msg>>,
    /// Widget bị gỡ hoặc reset trong khung.
    gone: Vec<WidgetId>,
    /// Lỗi của lần áp thứ hai: khung vẫn được chốt trên lần áp đầu (hợp đồng E3).
    error: Option<UiError>,
}

/// Áp `tree` (đã kiểm) vào `runtime` với `old` là cây của lần áp trước, ghi dải hàng `windows` mà nó mang, và cộng bộ đếm.
fn apply_tree<Msg>(
    runtime: &mut UiRuntime,
    tree: &ResolvedTree<'_, Msg>,
    old: Option<&Element<Msg>>,
    windows: &[Window],
    stats: &mut UiFrameStats,
) -> Lives {
    let allocs_before = runtime.node_allocs();
    let report = runtime.apply(tree, old);
    // Widget trong ô mất cùng hàng của nó (hàng cuộn ra khỏi dải dựng, hay bị xoá): danh sách nhận focus, không để rơi mất.
    if let Some(lost) = &report.focus_cleared {
        let mut lists = tree
            .widgets()
            .iter()
            .filter(|widget| widget.tag == LIST_TAG || widget.tag == VIRTUAL_TAG);
        if let Some(list) = lists.find(|widget| lost.is_descendant_of(&widget.id)) {
            runtime.set_focus(Some(list.id.clone()));
        }
    }
    for window in windows {
        runtime.materialized(&window.id, window.rows.clone(), window.grid);
    }
    stats.applies += 1;
    stats.node_allocs += runtime.node_allocs() - allocs_before;
    stats.nodes_reconciled += tree.widgets().len() as u64;
    stats.nodes_classified += runtime.classified();
    stats.nodes_removed += (report.removed.len() + report.reset.len()) as u64;
    Lives::of(&report)
}

/// Dựng hàng của `windows` vào `tree` rồi phân giải nó; không đổi gì khác ngoài bộ đếm lời gọi closure.
fn fill_rows<'t, Msg>(
    tree: &'t mut Element<Msg>,
    windows: &[Window],
    runtime: &mut UiRuntime,
) -> Result<ResolvedTree<'t, Msg>, UiError> {
    let mut calls = VirtualCalls::default();
    let filled = virtual_list::fill(tree, windows, &mut calls);
    runtime.count_virtual_calls(calls);
    filled?;
    Ok(ResolvedTree::resolve(tree)?)
}

fn build_frame<Msg: Clone>(
    resolved: &ResolvedTree<'_, Msg>,
    checked: &CheckedLayoutInput<'_>,
    runtime: &mut UiRuntime,
    input: &mut InputState,
    delta: FrameDelta<'_>,
    stats: &mut UiFrameStats,
    host: &mut dyn UiHost,
) -> Built<Msg> {
    let tree = resolved.root();
    let theme = checked.get().theme;
    let scale = checked.get().scale_factor;
    let Lives { mut gone, fresh } = delta.lives;
    let mut tree_layout = layout_pass(resolved, checked, runtime, host);
    stats.layout_passes += 1;
    scroll::sync_offsets(runtime, &tree_layout);
    // Chỉ mục input, focus đang chờ và hover được chốt cùng khung.
    let mut index = InputIndex::build(tree, &tree_layout, runtime);
    // Hàng hoạt động của mọi danh sách trỏ vào một hàng đang có (mục bị xoá, nhóm thu...) trước khi focus, cuộn và vẽ đọc nó.
    dispatch::settle_active(&index, runtime);
    // Tab chọn nằm trong dải đã vẽ (reset, chèn tab, tab chọn đổi...), trừ độ lệch người dùng đã chọn. Cuộn của
    // `ScrollView` (kể cả lần layout lại do `apply_request` dưới đây) chỉ dời thanh theo chiều dọc, không đổi hình học
    // của dải, nên một lần là đủ.
    dispatch::settle_tabs(delta.painted, &index, runtime, &fresh, theme, scale);
    // Modal mở/đóng đổi focus (vào modal, trả về) trước khi `UiCx::focus` đang chờ và phạm vi focus được áp. Chỉ layout
    // lại (`gone` rỗng, cùng cây) thì ngăn xếp không đổi và focus không đổi.
    let modal_focus = dispatch::settle_overlays(&index, runtime, &gone);
    // Thanh tab đang focus mất cùng bảng cuối của nó: focus theo bảng, trừ khi app đã xin chỗ khác.
    let follow = dispatch::dock::follow_focus(&index, runtime, input);
    let wanted = input.keyboard.pending_focus.take().or(follow);
    dispatch::settle_focus(&index.focus, runtime, wanted);
    dispatch::settle_capture(&index, runtime);
    // Widget ban đầu của modal (hay đích trả về) nằm trong `ScrollView` phải hiện ra như focus bằng phím. Báo SAU
    // `settle_focus`: `UiCx::focus` đang chờ thắng focus của modal, và khi đó yêu cầu cuộn của chính nó còn nguyên.
    if let Some(target) = modal_focus.filter(|target| runtime.focused() == Some(target)) {
        runtime.scroll_intent(ScrollIntent::ModalFocus(target));
    }
    let moved = scroll::apply_request(runtime, &tree_layout, theme, scale);
    // Danh sách ảo: độ lệch cuộn của khung nay đã cố định, nên dải hàng thấy được tính từ layout đầu là dải của layout cuối
    // (`virtual_list::visible`). Còn thiếu hàng thì dựng trên bản sao của cây và áp lần hai; không có lần thứ ba.
    let windows = virtual_list::missing(resolved, &tree_layout, runtime, checked.get());
    let mut second = None;
    let mut error = None;
    if windows.is_empty() {
        if moved {
            // Cùng cây và cùng đầu vào đã kiểm với lần layout đầu: layout lại với độ lệch mới.
            (tree_layout, index) = layout_again(resolved, checked, runtime, stats, host);
        }
    } else {
        let mut next = tree.clone();
        match fill_rows(&mut next, &windows, runtime) {
            Ok(filled) => {
                let lives = apply_tree(runtime, &filled, Some(tree), &windows, stats);
                gone.extend(lives.gone);
                (tree_layout, index) = layout_again(&filled, checked, runtime, stats, host);
                second = Some(next);
            }
            // E3: chốt khung trên lần áp đầu. Độ lệch mà `apply_request` vừa ghi được trả về đúng độ lệch của layout đó, và
            // yêu cầu cuộn (đã lấy ra) bị bỏ.
            Err(e) => {
                scroll::restore_offsets(runtime, &tree_layout, scale);
                error = Some(e);
            }
        }
    }
    // Phím đang giữ mà đích bị xoá, đặt lại hoặc ra ngoài phạm vi focus mới (modal vừa mở phía trên nó) bị quên, dù
    // đích đó chuyển tiếp hay là `ScrollView` đang cuộn theo lần lặp.
    input
        .keyboard
        .frame_committed(&gone, |id| dispatch::key_target_in_scope(&index, id));
    dispatch::sync_pointer(&index, runtime, input, host, delta.painted, false);
    runtime.clear_relayout();
    Built {
        layout: tree_layout,
        index,
        tree: second,
        gone,
        error,
    }
}

/// Lượt layout thứ hai (và cuối) của một khung, với độ lệch cuộn và cây cuối cùng; focus và capture chốt lại trên nó.
fn layout_again<Msg: Clone>(
    resolved: &ResolvedTree<'_, Msg>,
    checked: &CheckedLayoutInput<'_>,
    runtime: &mut UiRuntime,
    stats: &mut UiFrameStats,
    host: &mut dyn UiHost,
) -> (LayoutTree, InputIndex<Msg>) {
    let tree_layout = layout_pass(resolved, checked, runtime, host);
    stats.layout_passes += 1;
    let index = InputIndex::build(resolved.root(), &tree_layout, runtime);
    dispatch::settle_focus(&index.focus, runtime, None);
    dispatch::settle_capture(&index, runtime);
    (tree_layout, index)
}

/// Một khung đã chốt (dựng lại hay layout lại).
#[derive(Debug, Default)]
struct Committed {
    /// Widget bị gỡ hoặc reset trong khung.
    gone: Vec<WidgetId>,
    /// Lỗi không huỷ khung: lần áp thứ hai bị từ chối, khung chốt trên lần áp đầu.
    error: Option<UiError>,
}

/// Experimental: Sự kiện engine mà một lời gọi [`UiApp::handle`] đã xử lý, do chính `handle` đó trả về (mỗi lần `handle`
/// một giá trị mới). [`UiApp::post`] nhận nó để biết thông điệp thuộc sự kiện nào: lần xin đọc clipboard của app trong
/// `post` chỉ được ghi nhận khi scope là của lần `handle` **gần nhất** của **chính** `UiApp` đó (xem [`UiApp::post`]):
/// scope mang định danh của `UiApp` đã trả nó, nên scope của một `UiApp` khác không bao giờ được nhận, dù cùng số sự kiện.
///
/// Không có hàm dựng công khai, nên `post` chỉ gọi được với scope mà một `handle` đã trả:
///
/// ```compile_fail,E0451
/// let _ = macon_ui::app::EventScope { instance: 0, event: 0 };
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventScope {
    /// Định danh của `UiApp` đã trả scope (`NEXT_APP`).
    instance: u64,
    /// Số của lần `handle` đã trả scope, trong `UiApp` đó.
    event: u64,
}

/// Định danh kế tiếp cho một `UiApp` mới ([`UiApp::new`]): mỗi `UiApp` một giá trị, không cấp lại (bộ đếm 64 bit chỉ quay
/// vòng sau 2^64 lần tạo). `Relaxed` đủ: chỉ cần mỗi lần lấy một giá trị khác, không cần thứ tự với bộ nhớ khác.
static NEXT_APP: AtomicU64 = AtomicU64::new(0);

/// Experimental: Chạy một [`Ui`] trên vòng lặp của engine: cài `engine::platform::App`.
///
/// Lõi là [`UiApp::handle`], nhận `&mut dyn UiHost` nên test được bằng
/// [`FakeHost`](crate::testing::FakeHost) mà không cần cửa sổ, font hay GPU. Quy tắc:
/// - `Resized` lưu kích thước và hệ số tỉ lệ (tỉ lệ không hữu hạn hoặc không dương bị bỏ, giữ tỉ lệ cũ), đánh
///   dấu dựng lại, xin **một** khung (rồi chuyển cho
///   [`Ui::on_platform_event`] để app biết thời điểm bắt đầu, ví dụ để lấy `Proxy`). Kích thước có chiều bằng 0 (cửa sổ
///   thu nhỏ) tới app nguyên vẹn, nhưng layout giữ vùng nhìn khác rỗng gần nhất: focus, chữ đang soạn, vị trí cuộn còn
///   nguyên và canvas không nhận `Resized` cỡ 0 vì việc thu nhỏ;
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
/// - canvas nhận sự kiện của nó qua `Canvas::on_event` (mục "Canvas" ở `dispatch`): thông điệp nó trả về đi qua
///   `on_message` như thông điệp widget khác. Mọi lần gọi bộ nhận của canvas đi qua **một** cổng (bảng thứ tự ở
///   `changes/U-CANVAS.md`): bộ nhận được gọi cho **một** sự kiện, rồi `on_message` của thông điệp nó trả chạy ngay,
///   trước khi bộ nhận nào được gọi lần nữa. Chuyển trạng thái của canvas (focus, hover, capture) được báo ngay trong
///   sự kiện gây ra nó, từng cái một, kể cả đổi do `on_message` (sau **mỗi** `on_message` UI đồng bộ ngay, trước thông
///   điệp kế trong lô; tối đa `MAX_SETTLE_DEPTH` tầng lồng nhau, vượt thì [`UiApp::settle_error`]); phím, chữ, IME,
///   sự kiện con trỏ và `WindowFocus` của canvas được giao **sau** khi mọi chuyển trạng thái đang chờ đã giao và
///   `on_message` của chúng đã chạy, tới đích tính lúc giao (phím, chữ, IME: theo focus; con trỏ: chủ capture, đích hover
///   hay điểm, không theo focus); `Resized` của một khung và chuyển trạng thái do chốt khung đó được báo **sau** khi khung
///   được vẽ (`paint` rồi `draw`) và trước khi `handle` trả về, tức trước khung kế;
/// - `Timer(id)` chỉ tới app khi `id` không phải hẹn giờ nội bộ của UI (hạn nhấp đúp, nhấp nháy con trỏ của ô nhập văn
///   bản, kể cả hẹn nhấp nháy đã huỷ mà host báo đã bắn: sự kiện tới muộn của nó bị bỏ);
/// - ô nhập văn bản (`TextInput`, U8b): phím, chữ, IME, nhấn và kéo chuột tới nó đi qua cùng cổng giao với canvas (không
///   tới `on_platform_event`); `on_change` chỉ phát khi chuỗi đã chốt đổi. Trước mỗi lần vẽ `UiApp` dựng khung đã vẽ của
///   các ô (một lần đo bằng `UiHost::caret_metrics`); sau khi vẽ, hộp con trỏ của ô đang focus (cắt vào vùng thấy được) được
///   báo làm vùng IME khi nó đổi. Cuối mỗi `handle`/`post`, con trỏ nhấp nháy được đồng bộ: **một** hẹn giờ nội bộ khi và
///   chỉ khi có ô đang focus và cửa sổ có focus (hẹn cũ bị huỷ trước khi hẹn mới được tạo); ô mất focus khi IME đang soạn thì chữ dở
///   được chốt vào chính nó và phiên IME bị kết thúc ([`UiHost::set_ime_allowed`]); nếu code app đã chạy sau lần `view` được
///   dựng gần nhất thì chữ được chốt sau lần dựng lại (chèn vào giá trị mới), không đè giá trị app vừa đặt;
/// - `CloseRequested` thoát trừ khi `on_platform_event` trả [`EventFlow::Handled`];
/// - mọi sự kiện đã chuyển cho app đều đánh dấu dựng lại `view` ở khung kế tiếp (app có `&mut self` nên
///   có thể đã đổi trạng thái);
/// - cuộn (`PlatformEvent::Scroll`) trên thanh tab hay `ScrollView` còn cuộn được do UI xử lý (xem `dispatch`), không tới
///   app; độ lệch cuộn đổi chỉ làm khung kế tiếp layout lại, không dựng lại `view` (danh sách ảo: hàng mới vào vùng nhìn được
///   dựng từ closure `row` của nó);
/// - `RedrawRequested` dựng lại (`view`, `reconcile`, `layout`) khi có đánh dấu, luôn `paint` và, khi
///   [`with_draw`](Self::with_draw) là `true` (mặc định), `draw` đúng một lần. Nếu dựng lỗi, khung giữ cây, layout và state runtime (kể cả capture) của khung tốt cuối (hoặc rỗng) và lỗi nằm ở
///   [`UiApp::last_error`]. Ngoại lệ duy nhất (E3): khi lần áp **thứ hai** mà danh sách ảo cần sau bước cuộn vào tầm nhìn bị
///   từ chối, khung không giữ khung tốt trước mà được **chốt** trên lần áp đầu của chính nó (xem
///   [`last_error`](Self::last_error)). Lỗi vẽ (`UiError::Paint`) chỉ sống tới khung vẽ thành công kế tiếp;
/// - đầu mỗi `handle`, `UiApp` đọc [`UiHost::text_generation`] một lần: giá trị khác lần đọc trước (font hoặc họ generic
///   của engine đã đổi) thì đánh dấu dựng lại và xin một khung, rồi đưa thế hệ chữ vào [`PaintInput::text_generation`]
///   (hàng K6 của khoá bộ nhớ đệm canvas). Chỉ đọc ở đây nên một lần đổi font được thấy **ở lần `handle` kế tiếp**
///   (bất kỳ sự kiện nào). Đường đổi font của engine (`Context::set_font_config`, `load_font`, `set_generic`) chỉ có trong
///   `App::event`, tức luôn nằm trong một sự kiện: đổi TRƯỚC khi gọi `handle` của sự kiện đó thì thấy ngay ở sự kiện đó;
///   đổi SAU `handle` thì app tự gọi `Context::request_redraw` để có khung ngay (`RedrawRequested` cũng đi qua `handle`),
///   nếu không thì thấy ở sự kiện kế bất kỳ.
///
/// - chép, cắt, dán trong ô nhập (`Ctrl+C`/`X`/`V`, `Ctrl+Insert`, `Shift+Insert`, `Shift+Delete`): `UiApp` làm việc mà ô
///   xin trên host ([`UiHost::set_clipboard_text`], [`UiHost::request_clipboard_text`]). Câu trả lời `ClipboardText` của
///   một lần xin đọc phải tới **ngay sau** sự kiện đã xin (một lời gọi `handle` cùng các [`post`](Self::post) với scope nó
///   trả là một sự kiện, như một `App::event`), trước mọi sự kiện khác, như engine; tới sau một sự kiện khác (input, hẹn giờ, đổi
///   focus, IME...) thì nó bị **bỏ**: không dán, cắt không xoá (cắt chỉ còn là chép), không tới app. `UiApp` không hỗ trợ host trả lời muộn. Đổi host
///   (chạy lại trên engine mới) và `exit` bỏ lần xin đang chờ. Dán: câu trả lời tới ô đã xin như chữ đã chốt (cùng cổng với
///   IME chốt chữ: đúng **đời** ô đã xin, ô vẫn đang focus, không vô hiệu, cửa sổ có focus). Cắt: ghi rồi xin đọc lại trong
///   cùng sự kiện; vùng chọn chỉ bị xoá khi câu trả lời là `Ok` và khớp từng byte với chuỗi đã ghi (ô vẫn qua cổng đó, vùng
///   chọn chưa đổi), không thì cắt chỉ là chép. Câu trả lời tới `on_platform_event` chỉ khi app đã xin trong sự kiện đó qua
///   [`UiCx::request_clipboard_text`]. Luật đầy đủ ở mục "Clipboard" của [`crate::widgets::text_input`].
///
/// Không đổi tiêu đề cửa sổ sau khi mở (xem [`run`]).
pub struct UiApp<A: Ui> {
    app: A,
    runtime: UiRuntime,
    layout: LayoutTree,
    tree: Option<Element<A::Msg>>,
    theme: Theme,
    size: Size,
    scale: f32,
    /// Giá trị `UiHost::text_generation` thấy ở lần đọc gần nhất (`None`: chưa đọc, hoặc engine vừa đổi ở lượt chạy lại).
    host_text_generation: Option<u64>,
    /// Thế hệ chữ của **UI**: tăng mỗi lần giá trị của host đổi (và khi chạy lại trên engine mới, nơi giá trị của hai
    /// engine không so được với nhau). Đây là giá trị đi vào `PaintInput::text_generation`; chỉ so bằng/khác.
    text_generation: u64,
    window_focused: bool,
    dirty: bool,
    /// Hẹn giờ nội bộ của UI (nhấp đúp, và hẹn nội bộ đã huỷ chưa giao): đường huỷ duy nhất `UiTimers::cancel`.
    ui_timers: UiTimers,
    index: InputIndex<A::Msg>,
    /// Chỉ mục của khung trước, giữ từ lúc chốt khung tới khi mọi thông báo mất trạng thái của các đời vừa kết thúc đã
    /// giao cho bộ nhận của chúng (ở khung trước).
    retired: Option<InputIndex<A::Msg>>,
    input: InputState,
    /// Khung đã vẽ của các thanh tab ở lần vẽ cuối (nguồn duy nhất cho hit-test của thanh tab, `dispatch`).
    frames: TabFrames,
    present: bool,
    view_count: usize,
    last_error: Option<UiError>,
    /// `UiError::SettleLimit` của lần `handle`/`post` gần nhất (xem [`UiApp::settle_error`]).
    settle_error: Option<UiError>,
    /// Khung đã vẽ của các ô nhập văn bản ở lần vẽ **thành công** cuối (rỗng sau một lần vẽ lỗi): nguồn duy nhất của
    /// hit-test và kéo chọn chuột, vị trí con trỏ, vùng chọn và vùng IME của ô.
    text_frames: TextFrames,
    /// Khung đã vẽ của các ô nhiều dòng (`TextArea`) ở lần vẽ thành công cuối (như `text_frames`).
    area_frames: AreaFrames,
    /// Chú thích trên khung vẽ thành công cuối.
    tooltip: Option<TooltipFrame>,
    /// Bề rộng đoạn chữ đã đo của bản đo con trỏ mặc định (khi host không có `UiHost::caret_metrics`).
    segment_widths: SegmentWidths,
    /// Số đo chữ thật của các hàng danh sách (`list::RowTexts`): điền ngay trước mỗi lần vẽ, chỉ đo chuỗi chưa có. Bề rộng
    /// quyết định từ `UiHost::measure_text`, bảng vị trí con trỏ chỉ đề xuất chỗ cắt (`HostRows`).
    row_texts: RowTexts,
    /// Con trỏ nhấp nháy của ô nhập đang focus (`widgets::text_input::CaretBlink`).
    blink: CaretBlink,
    /// Một ô nhập vừa đổi chuỗi, con trỏ hay preedit trong sự kiện này: nhấp nháy bắt đầu lại ở pha "hiện".
    caret_reset: bool,
    /// Phiên soạn của IME bị ngắt giữa chừng, chờ hệ điều hành kết thúc nó.
    composition: composition::Composition,
    /// Chữ dở của các phiên bị ngắt chưa chốt được (ô theo đời), theo thứ tự ([`UiApp::commit_interrupted`]).
    interrupted: Vec<(Life, String)>,
    /// Code app đã chạy (`on_message`, `on_key`, `on_platform_event`, [`UiApp::app_mut`]) sau lần `view` được dựng gần
    /// nhất: chuỗi trong state có thể cũ hơn giá trị của app.
    view_stale: bool,
    /// Lần xin đọc clipboard của sự kiện vừa xử lý, chờ câu trả lời ngay sau nó (`UiApp::clipboard_answer`).
    clipboard: ClipboardWait,
    /// Định danh của `UiApp` này (`NEXT_APP`), ghi vào mọi [`EventScope`] nó trả: scope của `UiApp` khác không trùng.
    instance: u64,
    /// Số của lần `handle` gần nhất: [`EventScope`] mà nó trả. Không đặt lại (kể cả khi đổi host), nên scope cũ không bao giờ
    /// trùng scope mới.
    scope: u64,
    /// App vừa xin đọc clipboard qua `UiCx`: gom vào `clipboard` ngay sau lời gọi app (`UiApp::note_app_clipboard`).
    app_asked_clipboard: bool,
    /// App đã thoát (`UiCx::exit`, hay `CloseRequested` không bị chặn): engine không giao sự kiện nào nữa, nên lần xin
    /// đọc clipboard không được chờ. Đặt lại khi đổi host.
    exited: bool,
    /// Bộ đếm của lần `RedrawRequested` gần nhất ([`UiApp::frame_stats`]).
    stats: UiFrameStats,
    /// Môi trường của lần vẽ **thành công** gần nhất trên layout **hiện hành** (`layout_stale` tắt): mốc so của bit môi
    /// trường. `None` trước lần vẽ đó, sau một lần vẽ lỗi, và sau một khung vẽ trên layout cũ (khung kế coi mọi nút như
    /// chưa từng vẽ).
    painted_env: Option<PaintedEnv>,
    /// Đầu vào môi trường của `layout` (layout đã áp), ghi cùng lúc với nó; `None` trước layout đầu tiên.
    laid_out: Option<LaidOutEnv>,
    /// Lần dựng khung gần nhất (`rebuild` hay `relayout`) **lỗi**: `layout` là layout cũ, không phản ánh đầu vào hiện tại
    /// (viewport, tỉ lệ, cây, độ lệch cuộn). Bật ở `redraw` khi một trong hai lỗi; chỉ tắt ở nơi ghi `laid_out` (layout áp
    /// thành công). Khung vẽ khi cờ bật **không chốt mốc nào** (`painted_env = None`, `discard_painted`), nên mọi khung sau
    /// nó mang `FRESH` tới khung đầu tiên vừa áp được layout vừa vẽ thành công (Codex u-r2-r4 #1).
    layout_stale: bool,
    /// Test: dựng lại bằng đường cũ (sao chép runtime) để làm oracle cho đường "kiểm trước rồi áp".
    #[cfg(test)]
    legacy_rebuild: bool,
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
            area_frames: &$app.area_frames,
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
            .field("settle_error", &self.settle_error)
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
            host_text_generation: None,
            text_generation: 0,
            window_focused: true,
            dirty: true,
            ui_timers: UiTimers::default(),
            index: InputIndex::default(),
            retired: None,
            input: InputState::default(),
            frames: TabFrames::default(),
            present: true,
            view_count: 0,
            last_error: None,
            settle_error: None,
            text_frames: TextFrames::default(),
            area_frames: AreaFrames::default(),
            tooltip: None,
            segment_widths: SegmentWidths::default(),
            row_texts: RowTexts::default(),
            blink: CaretBlink::default(),
            caret_reset: false,
            composition: composition::Composition::default(),
            interrupted: Vec::new(),
            view_stale: false,
            clipboard: ClipboardWait::default(),
            instance: NEXT_APP.fetch_add(1, Ordering::Relaxed),
            scope: 0,
            app_asked_clipboard: false,
            exited: false,
            stats: UiFrameStats::default(),
            painted_env: None,
            laid_out: None,
            layout_stale: false,
            #[cfg(test)]
            legacy_rebuild: false,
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
        self.view_stale = true;
        &mut self.app
    }

    /// Chuẩn bị chạy lại trên một engine mới ([`run_scripted_app`](crate::testing::run_scripted_app)): bỏ hẹn giờ
    /// nội bộ của UI (hạn nhấp đúp) và chuỗi nhấp gắn với chúng. Hẹn giờ thuộc engine của lượt trước và đã mất cùng
    /// nó, trong khi `TimerId` đếm lại từ đầu ở engine mới: giữ lại thì id cũ trùng id hẹn giờ của app và UI
    /// nuốt `Timer` của app (hoặc huỷ nhầm hẹn giờ đó khi nhấp). Layout, chỉ mục input, state widget và trạng
    /// thái app được giữ. Trạng thái "đã gửi cho host" (vùng IME, hình con trỏ) về trạng thái của host mới
    /// (`dispatch::host_replaced`). Clipboard: không chờ câu trả lời nào (câu của host cũ không bao giờ tới, câu của host
    /// mới chỉ là của lần xin mới; Codex uclip-r2), và chưa thoát.
    pub(crate) fn begin_rerun(&mut self) {
        self.ui_timers.clear();
        self.input.tooltip = dispatch::tooltip::Tooltip::default();
        // Phiên IME thuộc cửa sổ cũ; engine mới bắt đầu với IME bật.
        self.composition = composition::Composition::default();
        self.interrupted.clear();
        // Lần xin đang chờ, số câu muộn còn nợ (bảng trạng thái ở mục 8 của `changes/U-CLIPBOARD.md`).
        self.clipboard = ClipboardWait::default();
        self.app_asked_clipboard = false;
        self.exited = false;
        // Thế hệ chữ của engine mới không so được với của engine cũ (cùng giá trị chưa chắc cùng bộ font): coi là đã đổi.
        self.host_text_generation = None;
        self.text_generation = self.text_generation.saturating_add(1);
        // Hẹn giờ của chuỗi thuộc engine cũ: không huỷ ở host mới.
        let _ = self
            .runtime
            .canvas_life_mut()
            .click_step(ClickStep::Cut, &mut NoTimers);
        // Hẹn nhấp nháy cũng vậy: lần đồng bộ kế tiếp hẹn lại trên engine mới.
        self.blink.forget_timer();
        // Host mới chưa nhận vùng IME hay hình con trỏ nào (Codex u8b-r6 #3).
        dispatch::host_replaced(&mut self.runtime, &mut self.input);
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

    /// Experimental: Widget người dùng với tới được ở khung đã dựng gần nhất: nhận click hoặc focus, không vô hiệu,
    /// vùng thấy được không rỗng (hộp giao clip giao **cửa sổ**: widget nằm hoàn toàn ngoài cửa sổ không có mặt, trong
    /// modal hay không), và nằm trong **phạm vi modal** (khi có modal: chỉ cây con của modal trên cùng; widget bên dưới
    /// modal không có mặt), theo thứ tự cây. Dùng với [`audit_targets`](crate::testing::audit_targets).
    pub fn interactive_ids(&self) -> Vec<WidgetId> {
        self.index.interactive_ids()
    }

    /// Vùng hit-test của widget `id` ở khung đã dựng gần nhất: đúng hàm mà hit-test dùng
    /// (`InputIndex::effective_hit_rect`: `rect` giao clip của chỉ mục input, clip đó đã cắt theo tổ tiên, cửa sổ và
    /// modal không có vùng với tới được). `None` nếu `id` không có trong chỉ mục. Có thể rỗng (rộng hoặc cao 0).
    pub(crate) fn effective_hit_rect(&self, id: &WidgetId) -> Option<Rect> {
        self.index.effective_hit_rect(id)
    }

    /// Trục của vạch `id` của một `split_pane`; `None` với widget khác (cho `testing::audit_targets`).
    pub(crate) fn splitter_axis(&self, id: &WidgetId) -> Option<SplitAxis> {
        self.index.splitter_axis(id)
    }

    /// Experimental: Số lần `Ui::view` đã được gọi.
    pub fn view_count(&self) -> usize {
        self.view_count
    }

    /// Experimental: Bộ đếm của lần `RedrawRequested` gần nhất (mặc định toàn 0 trước khung đầu). Mỗi
    /// `RedrawRequested` đặt lại chúng trước khi dựng khung.
    pub fn frame_stats(&self) -> UiFrameStats {
        self.stats
    }

    /// Test: dựng lại bằng đường cũ (sao chép runtime), làm oracle.
    #[cfg(test)]
    pub(crate) fn with_legacy_rebuild(mut self) -> Self {
        self.legacy_rebuild = true;
        self
    }

    /// Test: scope của lần `handle` gần nhất, cho test trong crate gọi `post` như trong `App::event` của `handle` đó.
    #[cfg(test)]
    pub(crate) fn last_scope(&self) -> EventScope {
        self.current_scope()
    }

    /// Scope của lần `handle` gần nhất của `UiApp` này: định danh của nó và số sự kiện.
    fn current_scope(&self) -> EventScope {
        EventScope {
            instance: self.instance,
            event: self.scope,
        }
    }

    /// Test: cây của khung đã dựng gần nhất.
    #[cfg(test)]
    pub(crate) fn built_tree(&self) -> Option<&Element<A::Msg>> {
        self.tree.as_ref()
    }

    /// Test: vẽ lại khung hiện tại với **đúng** đầu vào của lần vẽ trong `redraw` (chung `paint_input`: cây, layout, runtime,
    /// theme, tỉ lệ, focus, focus cửa sổ, thế hệ chữ, khung đã chốt của ô nhập và ô nhiều dòng, số đo chữ của hàng danh
    /// sách), kèm chủ của từng lệnh (`paint::paint_traced`). Chỉ đúng bằng lần vẽ thật khi không có gì đổi giữa lần vẽ đó và lời gọi này (không canvas,
    /// không ô nhập): nơi gọi so danh sách trả về với danh sách đã gửi tới host.
    #[cfg(test)]
    pub(crate) fn paint_trace(
        &self,
    ) -> Result<(DisplayList, Vec<crate::painter::TracedCommand>), PaintError> {
        let Some(tree) = &self.tree else {
            return Ok((DisplayList::new(), Vec::new()));
        };
        let input = self.paint_input(&self.text_frames, &self.area_frames, self.tooltip.as_ref());
        crate::paint::paint_traced(tree, &self.layout, &self.runtime, &input)
    }

    /// Experimental: Lỗi của khung vừa vẽ (`None` nếu khung đó dựng và vẽ thành công). Lỗi dựng khung (`Reconcile`,
    /// `Layout`) giữ nguyên tới lần dựng khung thành công kế tiếp (trong lúc đó khung vẽ cây dự phòng): dựng lại `view`,
    /// hoặc chỉ layout lại cây dự phòng khi độ lệch cuộn đổi (U7); khung không dựng gì (chỉ đổi hover) không xoá nó. Lỗi
    /// vẽ (`Paint`) mất ngay khi một khung vẽ thành công, kể cả khung không dựng lại `view` (ví dụ chỉ đổi hover).
    ///
    /// Lỗi của danh sách ảo ([`crate::widgets::virtual_list`]: khoá trùng giữa các hàng vừa dựng, `UiError::Reconcile`, hay
    /// `key_of` lệch `row`, [`UiError::VirtualList`]) là lỗi dựng khung như trên, với ba trường hợp:
    /// - E1, E2: các hàng bị từ chối khi được kiểm trước lần áp đầu, ở khung dựng lại (E1) hay khung chỉ cuộn (E2): không lần
    ///   áp nào chạy, khung giữ cây, layout, chỉ mục input và runtime của khung tốt trước, như mọi lỗi dựng.
    /// - E3: lần áp đầu đã thành công, rồi sau layout và bước cuộn vào tầm nhìn (End, kéo con trượt, `scroll_into_view`) danh
    ///   sách cần dựng thêm hàng và lần áp **thứ hai** bị từ chối. Khung **được chốt** trên lần áp đầu: cây đã mở rộng của lần
    ///   đó, layout đầu và chỉ mục của nó; độ lệch cuộn mà bước cuộn vừa ghi được trả về độ lệch của layout đó, và yêu cầu cuộn
    ///   bị bỏ. Lỗi vẫn nằm ở đây dù khung đã chốt (khung dựng lại gặp E3 vẫn tính vào [`UiFrameStats::rebuilds`]), và hàng
    ///   thấy được nằm ngoài dải của lần áp đầu để trống. Khung kế tiếp chạy theo đường thường: cần lại dải có lỗi thì lỗi
    ///   E1/E2, không thì xoá lỗi.
    pub fn last_error(&self) -> Option<&UiError> {
        self.last_error.as_ref()
    }

    /// Experimental: Lỗi đồng bộ của lần [`handle`](Self::handle) hay [`post`](Self::post) gần nhất:
    /// [`UiError::SettleLimit`] nếu chuyển trạng thái canvas do `on_message` gây ra lồng quá giới hạn và còn việc chưa
    /// báo (app đổi focus mãi); `None` nếu lần đó đồng bộ xong. Khác [`last_error`](Self::last_error) (nói về khung):
    /// mỗi lần `handle`/`post` đặt lại giá trị này.
    pub fn settle_error(&self) -> Option<&UiError> {
        self.settle_error.as_ref()
    }

    /// Experimental: Xử lý một sự kiện nền tảng (quy tắc ở tài liệu của kiểu). `host` là
    /// [`Context`] của engine hoặc [`FakeHost`](crate::testing::FakeHost) trong test. Trả scope của sự kiện này, cho các
    /// [`post`](Self::post) trong cùng `App::event`.
    pub fn handle(&mut self, event: PlatformEvent, host: &mut dyn UiHost) -> EventScope {
        // Clipboard: ranh giới sự kiện, TRƯỚC mọi callback (mục 10 của `U-CLIPBOARD.md`): `ClipboardText` chốt lần xin mà
        // nó trả lời, mọi sự kiện khác làm lần xin của sự kiện trước hết hạn. Scope mới: mọi scope trước đó thành cũ.
        self.scope = self.scope.wrapping_add(1);
        self.clipboard
            .begin_event(matches!(event, PlatformEvent::ClipboardText(_)));
        self.composition.begin_event(&event, host);
        self.observe_text_generation(host);
        // Máy trạng thái thứ tự (bảng ở `changes/U-CANVAS.md`): một cổng giao duy nhất (`settle`, `deliver_input`).
        // Trạng thái đã báo của canvas khớp runtime TRƯỚC khi sự kiện được định tuyến (chỉ còn lệch nếu lần trước chạm
        // giới hạn) và SAU khi nó xử lý xong (đổi do `on_platform_event`, Tab...); trong lúc xử lý, sau mỗi `on_message`.
        self.settle_error = None;
        self.settle(host);
        dispatch::tooltip::observe(&mut self.input, &event);
        self.route(event, host);
        self.settle(host);
        self.interrupt_masked(host);
        dispatch::dock::follow(&mut env!(self, host));
        dispatch::tooltip::sync(&mut env!(self, host));
        self.sync_caret(host);
        self.clipboard.end_event(self.exited);
        self.current_scope()
    }

    /// Ô đang focus là ô che chữ (theo cây đã dựng gần nhất).
    fn focus_is_masked(&self) -> bool {
        self.runtime
            .focused()
            .and_then(|id| dispatch::text_input_of(&self.index, id))
            .is_some_and(|spec| spec.masked)
    }

    /// Ô đang focus vừa chuyển sang che (khung vừa dựng lại) mà IME đang soạn: IME sắp bị tắt (`sync_caret`), nên phiên bị
    /// ngắt như khi ô mất focus và chữ dở được chốt vào ô ([`commit_interrupted`](Self::commit_interrupted)). Không đợi
    /// engine phát `ImeDisabled`: nó chỉ huỷ preedit. Preedit tới sau khi ô đã che thì không bị ngắt.
    fn interrupt_masked(&mut self, host: &mut dyn UiHost) {
        if self.composition.is_masked() || !self.focus_is_masked() {
            return;
        }
        if let Some(id) = self.runtime.focused().cloned() {
            self.runtime.interrupt_composition(&id);
            self.settle(host);
        }
    }

    /// Cuối mỗi `handle`/`post`: đồng bộ con trỏ nhấp nháy với ô nhập đang focus và focus của cửa sổ
    /// (`CaretBlink::sync`): hẹn cũ bị huỷ ở host **trước** khi hẹn mới được tạo, nên không bao giờ có quá một hẹn nhấp
    /// nháy; chu kỳ đọc từ theme của khung đã dựng, và hẹn đang chờ theo chu kỳ khác được hẹn lại (Codex u8b-r5 #3). (Preedit của ô mất focus rời ô ngay lúc focus đổi, ở `UiRuntime::set_focus`, và được chốt ở
    /// [`commit_interrupted`](Self::commit_interrupted), không ở đây.)
    /// Pha đổi thì xin một khung.
    ///
    /// Cũng là chỗ tắt IME của cửa sổ khi ô đang focus che chữ (`Composition::sync_masked`).
    fn sync_caret(&mut self, host: &mut dyn UiHost) {
        let masked = self.focus_is_masked();
        self.composition.sync_masked(masked, host);
        if self.sync_blink(host) {
            host.request_redraw();
        }
    }

    /// Pha con trỏ của khung **đang dựng**: hàm duy nhất cho `FrameInput::caret_on` (`compute_text_frames`). Nhấp nháy
    /// thuộc chủ của nó (ô đang focus) nên được đồng bộ với chủ **hiện tại**, tức ô đang focus sau khi khung này đã dựng
    /// (modal vừa mở đặt focus vào ô của nó, `UiCx::focus` đang chờ được áp...), **trước** khi pha được đọc: ô vừa nhận
    /// focus luôn vẽ con trỏ ở khung đầu của nó, dù pha của chủ cũ đang ẩn (Codex u8b-r8 #1). Khung này vẽ đúng pha vừa
    /// đồng bộ nên không xin thêm khung.
    fn caret_phase(&mut self, host: &mut dyn UiHost) -> bool {
        let _ = self.sync_blink(host);
        self.window_focused && self.blink.visible()
    }

    /// Đồng bộ nhấp nháy với ô đang focus, focus của cửa sổ và chu kỳ của theme (`CaretBlink::sync`), huỷ và xin hẹn ở
    /// host. `true` nếu pha đổi (cần vẽ lại).
    fn sync_blink(&mut self, host: &mut dyn UiHost) -> bool {
        let focused = dispatch::blinking_text_input(&self.index, &self.runtime);
        let reset = std::mem::take(&mut self.caret_reset);
        let period = self.theme.motion.caret_blink;
        let sync = self.blink.sync(focused, self.window_focused, period, reset);
        let mut repaint = sync.repaint;
        // Đường huỷ duy nhất của hẹn nội bộ: huỷ không được xác nhận (hẹn đã bắn, sự kiện còn chờ giao trong lô của engine)
        // được ghi lại, và sự kiện muộn được tiêu thụ ở nhánh `Timer` của `route`, không tới app (Codex u8b-r8 #2, r9 #1).
        if let Some(timer) = sync.cancel {
            self.ui_timers.cancel(host, timer);
        }
        if sync.schedule {
            let timer = host.set_timer_after(period).ok();
            repaint |= self.blink.scheduled(timer);
        }
        repaint
    }

    /// Đọc thế hệ chữ của host: **chỗ duy nhất** `UiApp` đọc nó (như `scale` chỉ đổi ở `Resized`), một phép đọc `u64`, không
    /// cấp phát. Giá trị khác lần đọc trước thì font hoặc họ generic đã đổi: kết quả đo chữ (layout) và vẽ chữ có thể đã
    /// đổi, nên `view`/layout/paint chạy lại ở khung kế (`EnvChange::TextGeneration` = `LAYOUT | PAINT` toàn cây, như
    /// `ScaleFactor`) và khoá của canvas (K6) khác đi. Lần đọc đầu không phải thay đổi. Chỉ chạy khi có lời gọi `handle`:
    /// không có đường báo đổi độc lập với sự kiện (`Context` chỉ tồn tại trong `App::event`).
    fn observe_text_generation(&mut self, host: &mut dyn UiHost) {
        let now = host.text_generation();
        if let Some(before) = self.host_text_generation.replace(now)
            && before != now
        {
            self.text_generation = self.text_generation.saturating_add(1);
            self.dirty = true;
            host.request_redraw();
        }
    }

    /// Bước (a) của cổng giao: giao **từng** việc đang chờ cho canvas (`Resized` của khung vừa vẽ, mất trạng thái, đổi
    /// capture, hover, focus; mỗi lần đổi đúng một lần, `dispatch::next_transition`), và sau mỗi việc chạy **ngay**
    /// `on_message` của thông điệp bộ nhận trả về, rồi mới tính việc kế từ trạng thái lúc đó; tới khi không còn việc
    /// (hoặc chạm giới hạn tầng, `MAX_SETTLE_DEPTH`).
    ///
    /// Trước mỗi việc, chữ mà IME đang soạn dở ở ô vừa mất focus được chốt vào ô đó
    /// ([`commit_interrupted`](Self::commit_interrupted)): `on_change` của ô cũ chạy trước mọi thông báo và sự kiện của
    /// đích mới. Ngoại lệ: chữ phải đợi `view` dựng lại (xem hàm đó) thì tới sau.
    fn settle(&mut self, host: &mut dyn UiHost) {
        let mut depth = 1;
        loop {
            self.commit_interrupted(host);
            let Some(delivered) = dispatch::next_transition(
                &self.index,
                self.retired.as_ref(),
                &mut self.runtime,
                &mut self.input,
                host,
            ) else {
                break;
            };
            let Some(message) = delivered else {
                continue;
            };
            let before = self.runtime.focused().cloned();
            self.respond(message, host);
            if self.runtime.focused() != before.as_ref() {
                if depth >= MAX_SETTLE_DEPTH {
                    if dispatch::transitions_pending(&self.index, &self.runtime, &self.input) {
                        self.settle_error = Some(UiError::SettleLimit {
                            limit: MAX_SETTLE_DEPTH,
                        });
                    }
                    break;
                }
                depth += 1;
            }
        }
        // Chỉ mục của khung trước chỉ còn cần cho thông báo mất trạng thái chưa giao (của các đời vừa kết thúc).
        if !self.runtime.canvas_life().has_farewells() {
            self.retired = None;
        }
    }

    /// Cổng giao **duy nhất** của sự kiện đầu vào tới canvas (con trỏ, phím, chữ, IME, `WindowFocus`): (a) giao mọi
    /// chuyển trạng thái đang chờ, mỗi cái rồi `on_message` của nó, tới khi ổn định ([`settle`](Self::settle)); (b) tính
    /// lại đích theo trạng thái **lúc này**; (c) gọi bộ nhận một lần rồi chạy `on_message` của thông điệp nó trả (và
    /// settle sau đó). Bước định tuyến (`dispatch`) không bao giờ gọi bộ nhận; chuyển trạng thái chỉ được giao ở (a).
    fn deliver_input(&mut self, input: CanvasInput, host: &mut dyn UiHost) {
        self.settle(host);
        // Ô nhập văn bản: cùng cổng, cùng thời điểm tính đích (sau settle), cùng vị từ phạm vi với canvas.
        if let Some((id, event)) =
            dispatch::text_input_event(&self.index, &self.runtime, &self.input, &input)
        {
            self.respond_text(id, event, host);
            return;
        }
        let message = dispatch::deliver_input(&self.index, &self.runtime, &self.input, &input);
        self.run_messages(message.into_iter().collect(), host);
    }

    /// Chốt chữ dở của các phiên soạn vừa bị ngắt ([`UiRuntime::take_interrupted`]) vào đúng **đời** ô đang soạn, như
    /// IME chốt (`max_len`, `max_bytes`, `on_change`), và kết thúc phiên của hệ điều hành. Ô đã bị gỡ, đặt lại hay vô
    /// hiệu thì chữ bị bỏ (không còn chỗ nhận), phiên vẫn kết thúc.
    ///
    /// Phiên của hệ điều hành kết thúc ngay. Chữ thì chỉ được chốt khi state khớp giá trị của app: nếu code app đã chạy
    /// sau lần `view` được dựng gần nhất (`view_stale`, ví dụ `on_message` vừa đặt lại giá trị của ô rồi chuyển focus),
    /// chốt ngay sẽ phát `on_change` với chuỗi cũ và đè giá trị mới. Khi đó chữ chờ tới sau lần dựng lại, rồi chèn vào
    /// chuỗi mới.
    fn commit_interrupted(&mut self, host: &mut dyn UiHost) {
        while let Some(interrupted) = self.runtime.take_interrupted() {
            self.composition.interrupt(host);
            self.interrupted.push(interrupted);
        }
        // Xét lại mỗi vòng: `on_change` của lần chốt trước cũng là code app.
        while !self.view_stale && !self.interrupted.is_empty() {
            let (life, text) = self.interrupted.remove(0);
            let alive = self.runtime.generation(&life.id) == Some(life.generation)
                && self.index.node(&life.id).is_some_and(|n| !n.disabled);
            if alive {
                self.respond_text(life.id, TextEvent::Commit(text), host);
            }
        }
    }

    /// Bước (c) của cổng giao cho ô nhập `id`: áp sự kiện (`widgets::text_input::respond`: hit-test chuột tra khung đã
    /// chốt của ô, không đo chữ; lần sửa chuỗi được ghi vào khung đó), xin khung nếu state đổi, rồi chạy `on_message` của
    /// thông điệp ô phát (`on_change`, `on_submit`, `on_cancel`), mỗi cái rồi settle.
    ///
    /// Nhấn (hay kéo chọn) chuột trong ô đang soạn: chữ dở được chốt trước (như khi nhấp chỗ khác), rồi chuột mới đặt con
    /// trỏ.
    ///
    /// Chữ, preedit hay phím vừa đổi state của ô đang focus thì dòng con trỏ được giữ trong tầm nhìn (ui#95, ui#100;
    /// [`reveal_caret`](Self::reveal_caret)). Xin trước khi chạy thông điệp: `scroll_into_view` của app trong `on_change` tới
    /// sau nên thắng.
    fn respond_text(&mut self, owned: WidgetId, event: TextEvent, host: &mut dyn UiHost) {
        let typed = match event {
            TextEvent::Key { .. }
            | TextEvent::Commit(_)
            | TextEvent::Paste(_)
            | TextEvent::Preedit(_)
            | TextEvent::CutAccepted => true,
            TextEvent::ImeEnded | TextEvent::Press { .. } | TextEvent::Drag { .. } => false,
        };
        let id = &owned;
        let places_caret = match event {
            TextEvent::Press { .. } => true,
            TextEvent::Drag { .. } => self.input.text_drag.as_ref() == Some(id),
            _ => false,
        };
        if places_caret && let Some(text) = self.runtime.composing_text(id) {
            self.composition.interrupt(host);
            self.respond_text(id.clone(), TextEvent::Commit(text), host);
            // `on_change` có thể đã chuyển focus: chuột không còn đích.
            if self.runtime.focused() != Some(id) {
                return;
            }
        }
        let response = if let Some(spec) = dispatch::text_input_of(&self.index, id) {
            text_input::respond(
                spec,
                id,
                &mut self.runtime,
                &mut self.text_frames,
                &mut self.input.text_drag,
                event,
            )
        } else if let Some(spec) = dispatch::text_area_of(&self.index, id) {
            text_area::respond(
                spec,
                id,
                &mut self.runtime,
                &mut self.area_frames,
                &mut self.input.text_drag,
                event,
            )
        } else {
            return;
        };
        if response.repaint {
            host.request_redraw();
        }
        if response.edited {
            self.caret_reset = true;
        }
        if let Some(request) = response.clipboard {
            self.clipboard_request(id, request, host);
        }
        // Chữ chốt vào ô vừa mất focus (`commit_interrupted`) không kéo ô đó về. Yêu cầu giữ luôn id của sự kiện: sao
        // chép đường dẫn tốn một cấp phát cho mỗi khoá (ui#108).
        if response.repaint && typed && self.runtime.focused() == Some(id) {
            self.runtime.scroll_intent(ScrollIntent::Typed(owned));
        }
        self.run_messages(response.messages, host);
    }

    /// Làm việc clipboard mà phím của ô `id` xin (`text_input::clipboard_request`). Chép: lỗi của host bị bỏ qua (không
    /// có gì để hoàn tác). Cắt: xem [`cut`](Self::cut). Dán: ghi đời của ô vào lần xin của sự kiện này rồi xin đọc; câu trả
    /// lời (phải tới ngay sau sự kiện này) được xử lý ở [`clipboard_answer`](Self::clipboard_answer).
    fn clipboard_request(
        &mut self,
        id: &WidgetId,
        request: ClipboardRequest,
        host: &mut dyn UiHost,
    ) {
        match request {
            ClipboardRequest::Copy(text) => {
                let _ = host.set_clipboard_text(text);
            }
            ClipboardRequest::Cut(text) => self.cut(id, text, host),
            ClipboardRequest::Paste => {
                // Đích là **đời** của ô lúc xin: ô mới cùng id (gỡ rồi thêm lại, hay đặt lại) là ô khác.
                if let Some(life) = self.runtime.life(id) {
                    if let Some(wait) = self.clipboard.ask() {
                        wait.field = Some(FieldWait::Paste(life));
                    }
                    host.request_clipboard_text();
                }
            }
        }
    }

    /// Cắt (luật L1): ghi vùng chọn, rồi xin đọc lại **trong cùng sự kiện**. Engine áp lệnh ghi trước lệnh đọc
    /// (`Context::set_clipboard_text`), nên câu trả lời là nội dung clipboard sau lần ghi: chuỗi vừa ghi nếu hệ điều hành ghi
    /// được, nội dung cũ nếu lệnh ghi bị bỏ (khớp chỉ khi nội dung cũ đúng bằng chuỗi đó: chữ vẫn có trong clipboard). Vùng
    /// chọn chỉ bị xoá khi câu trả lời xác nhận ([`confirm_cut`](Self::confirm_cut)); host từ chối ghi (`Err`) thì không xin
    /// đọc, không xoá.
    fn cut(&mut self, id: &WidgetId, text: String, host: &mut dyn UiHost) {
        let Some(selection) = self
            .runtime
            .state(id)
            .and_then(|s| s.edit.as_ref())
            .map(|edit| edit.selection())
        else {
            return;
        };
        let Some(life) = self.runtime.life(id) else {
            return;
        };
        if host.set_clipboard_text(text.clone()).is_err() {
            return;
        }
        if let Some(wait) = self.clipboard.ask() {
            wait.field = Some(FieldWait::Cut(CutWait {
                life,
                written: text,
                selection,
            }));
        }
        host.request_clipboard_text();
    }

    /// Câu trả lời của lần đọc xác nhận một lần cắt: xoá vùng chọn (qua `respond` của ô, nên `on_change` như phím Delete)
    /// **chỉ khi** câu trả lời là `Ok` và khớp từng byte với chuỗi đã ghi, ô vẫn qua cổng lúc giao
    /// ([`answer_gate`](Self::answer_gate): cùng đời, focus, không vô hiệu, cửa sổ có focus), và vùng chọn chưa đổi (cùng
    /// khoảng, cùng chuỗi, không có preedit). Mọi trường hợp khác: không xoá, cắt chỉ còn là chép. Chuỗi đọc được chỉ dùng
    /// để so. Câu trả lời đúng hạn tới ngay sau sự kiện cắt nên ô, focus và vùng chọn không thể đổi giữa chừng: các điều kiện
    /// sau phép so là lớp thứ hai.
    fn confirm_cut(
        &mut self,
        cut: CutWait,
        answer: &Result<String, ClipboardError>,
        host: &mut dyn UiHost,
    ) {
        let CutWait {
            life,
            written,
            selection,
        } = cut;
        let confirmed = match answer {
            Ok(read) => *read == written,
            Err(_) => false,
        };
        if !confirmed || self.answer_gate(&life).is_none() {
            return;
        }
        let unchanged = self
            .runtime
            .state(&life.id)
            .and_then(|s| s.edit.as_ref())
            .is_some_and(|edit| {
                edit.preedit().is_none()
                    && edit.selection() == selection
                    && edit.selected_text() == written
            });
        if unchanged {
            self.respond_text(life.id, TextEvent::CutAccepted, host);
        }
    }

    /// Cổng lúc giao của câu trả lời clipboard cho đời ô `target` (chung cho dán và xác nhận cắt): đời đó phải **còn sống**
    /// (cùng id, cùng thế hệ: ô đã bị gỡ rồi thêm lại, hay bị đặt lại, là ô khác dù cùng id), rồi cổng của văn bản độc lập
    /// (`dispatch::text_input_event` với `focused_only`: ô phải vẫn đang focus, không vô hiệu, có vùng, trong phạm vi modal), và
    /// cửa sổ phải có focus (Codex uclip-r3). Trả ô khi qua. Câu trả lời đúng hạn
    /// tới ngay sau sự kiện đã xin, nên không điều kiện nào đổi được giữa chừng; cổng là lớp thứ hai, sau luật hết hạn của
    /// [`ClipboardWait`].
    fn answer_gate(&self, target: &Life) -> Option<WidgetId> {
        if !self.window_focused || self.runtime.generation(&target.id) != Some(target.generation) {
            return None;
        }
        let input = CanvasInput::Keyboard {
            event: PlatformEvent::TextInput(String::new()),
            target: target.id.clone(),
            focused_only: true,
        };
        dispatch::text_input_event(&self.index, &self.runtime, &self.input, &input)
            .map(|(id, _)| id)
    }

    /// `ClipboardText`: câu trả lời của lần xin của sự kiện vừa xử lý ([`ClipboardWait::answered`]); câu muộn (tới sau một
    /// sự kiện khác) hay không ai xin thì bỏ. Lần xin đó không đổi được từ đầu `handle` tới đây: lượt `ClipboardText` không
    /// ghi nhận lần xin nào, kể cả của callback canvas chạy đầu lượt ([`ClipboardWait::begin_event`]). Dán: tới ô đã xin như
    /// chữ đã chốt, qua [`answer_gate`](Self::answer_gate), rồi `respond` của ô (`TextEvent::Paste`: bộ lọc và giới hạn của
    /// đường gõ, `on_change`); câu trả lời lỗi hay ô không còn nhận: bỏ. Cắt: [`confirm_cut`](Self::confirm_cut). Tới
    /// `on_platform_event` chỉ khi app đã xin trong sự kiện đó (không tính lần xin trong chính lượt này: engine bỏ nó).
    fn clipboard_answer(
        &mut self,
        event: &PlatformEvent,
        answer: &Result<String, ClipboardError>,
        host: &mut dyn UiHost,
    ) {
        let Some(Awaiting {
            field,
            app: app_asked,
        }) = self.clipboard.answered()
        else {
            return;
        };
        match field {
            Some(FieldWait::Paste(target)) => {
                if let Ok(text) = answer {
                    self.settle(host);
                    if let Some(id) = self.answer_gate(&target) {
                        self.respond_text(id, TextEvent::Paste(text.clone()), host);
                    }
                }
            }
            Some(FieldWait::Cut(cut)) => {
                self.settle(host);
                self.confirm_cut(cut, answer, host);
            }
            None => {}
        }
        if app_asked {
            self.forward(event, None, host);
        }
    }

    /// Gom lần xin đọc của app qua `UiCx` (nếu có) vào lần xin của sự kiện này: gọi ngay sau mỗi lời gọi app có `UiCx`.
    fn note_app_clipboard(&mut self) {
        if std::mem::take(&mut self.app_asked_clipboard)
            && let Some(wait) = self.clipboard.ask()
        {
            wait.app = true;
        }
    }

    fn route(&mut self, event: PlatformEvent, host: &mut dyn UiHost) {
        dispatch::event_started(&mut self.input, &event);
        dispatch::sync_pointer_position(&mut env!(self, host), &event);
        if self
            .composition
            .swallows(&event, self.input.keyboard.has_text())
        {
            return;
        }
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
                if self.blink.owns_timer(*id) {
                    // Hẹn nhấp nháy của UI: đổi pha, vẽ lại (không dựng lại `view`); hẹn kế ở `sync_caret`.
                    self.blink.fired();
                    host.request_redraw();
                } else if self.ui_timers.take_cancelled(*id) {
                    // Hẹn nội bộ (nhấp nháy, nhấp đúp) đã huỷ nhưng đã bắn cùng lô với sự kiện huỷ nó: bỏ (không tới app,
                    // không đổi pha, hẹn hay chuỗi nhấp hiện tại).
                } else if self.ui_timers.take_click(*id) {
                    // Hẹn giờ nội bộ của UI (hạn nhấp đúp): không tới app.
                    self.runtime
                        .canvas_life_mut()
                        .click_step(ClickStep::Expire(*id), &mut NoTimers);
                } else if self.ui_timers.take_tab_scroll(*id) {
                    // Tab đang kéo ở đầu một thanh tràn: cuộn một bước; hẹn kế ở `dock::follow`.
                    dispatch::dock::scroll_tick(&mut env!(self, host));
                } else if self.ui_timers.take_tooltip(*id) {
                    // Chú thích tới lúc hiện: `tooltip::sync` ở cuối sự kiện xin khung vẽ.
                    self.input.tooltip.fired();
                } else {
                    self.forward(&event, None, host);
                }
            }
            PlatformEvent::CloseRequested => {
                if self.forward(&event, None, host) == EventFlow::Continue {
                    host.exit();
                    self.exited = true;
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
                // Cổng: `CaptureLost` (capture vừa bị huỷ) qua settle, rồi `WindowFocus` cho canvas đang focus.
                self.deliver_input(CanvasInput::WindowFocus(*focused), host);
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
            PlatformEvent::Scroll { delta, position } => {
                let routed = dispatch::scroll(&mut env!(self, host), &event, *delta, *position);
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
                        // Esc giữa lần kéo tab chỉ bỏ lần kéo: phím tắt của app không thấy nó.
                        if dispatch::dock::escape(
                            &mut env!(self, host),
                            key,
                            *physical,
                            *modifiers,
                            *repeat,
                        ) {
                            return;
                        }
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
                        // `on_key` có thể đã đổi focus (`UiCx::focus`) rồi trả `Continue`. Settle TRƯỚC khi chọn đích:
                        // canvas nhận `FocusLost`/`FocusGained` và `on_message` của chúng chạy xong (có thể đổi focus
                        // tiếp, ví dụ `FocusGained` của A chuyển sang B), rồi phím mới được định tuyến theo focus lúc
                        // đó (vòng đời L7, Codex canvas-r5).
                        // Thông điệp mà lần settle này chạy (`on_message`) là đổi trạng thái app: `view` phải dựng lại
                        // kể cả khi phím sau đó chỉ làm một `ScrollView` cuộn (U7), nên nó cộng vào cờ dựng lại.
                        let marked = std::mem::replace(&mut self.dirty, false);
                        self.settle(host);
                        let rebuild_unless_scrolled = rebuild_unless_scrolled || self.dirty;
                        self.dirty |= marked;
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
            PlatformEvent::ClipboardText(answer) => self.clipboard_answer(&event, answer, host),
            _ => {
                self.forward(&event, None, host);
            }
        }
    }

    /// Experimental: Chuyển các thông điệp widget cho [`Ui::on_message`], theo thứ tự, như thể chúng
    /// cùng đến từ **một** sự kiện: có ít nhất một thông điệp thì đánh dấu dựng lại và xin khung.
    /// U6 dùng khi phát sự kiện widget; [`Harness::post`](crate::testing::Harness::post) dùng trong test.
    ///
    /// Sau **mỗi** `on_message` (không phải sau cả lô), đổi focus, hover hay capture mà nó gây ra (ví dụ `UiCx::focus`
    /// khi nhận `FocusGained`) được báo cho canvas ngay (`FocusLost`, `FocusGained`..., từng cái rồi `on_message` của nó),
    /// **trước** thông điệp kế trong lô: hai thông điệp lần lượt chuyển focus sang A rồi B thì A nhận `FocusGained` rồi
    /// `FocusLost`. Lồng quá `MAX_SETTLE_DEPTH` tầng (app đổi focus qua lại mãi) thì dừng đồng bộ: phần còn lại được báo
    /// ở sự kiện kế, [`settle_error`](Self::settle_error) là [`UiError::SettleLimit`], và trong lúc đó phím, chữ, IME
    /// không tới canvas chưa nhận `FocusGained`.
    ///
    /// Clipboard: `scope` là [`EventScope`] mà [`handle`](Self::handle) của **chính** `App::event` này trả về (một `App` tự
    /// cài quanh `UiApp` gọi `handle` rồi `post` với scope đó). `post` không mở sự kiện mới: như engine gộp mọi lần xin của
    /// một `App::event`, lần xin đọc của app trong `post` (`UiCx::request_clipboard_text`) cộng vào lần xin của sự kiện của
    /// `scope`, và **một** câu trả lời tới ngay sau, cho cả ô đã xin ở `handle` lẫn app. Sau `handle(ClipboardText)`, lần xin
    /// trong `post` bị bỏ như lần xin trong `handle` đó (engine bỏ yêu cầu gửi trong `App::event` của câu trả lời). Lần xin
    /// chỉ được ghi nhận khi `scope` là của lần `handle` **gần nhất** của **chính** `UiApp` này: scope cũ (của một sự kiện đã
    /// qua) hay của một `UiApp` khác thì thông điệp vẫn chạy nhưng lần xin bị bỏ (app không nhận câu trả lời nào cho nó) và
    /// lần xin đang chờ không đổi. `post` không làm lần
    /// xin nào hết hạn. Không có scope thì không gọi được `post`, nên `post` trước `handle` của cùng `App::event` không viết
    /// được, trừ khi `App` giữ scope của một `App::event` trước: đó là sai hợp đồng mà `UiApp` không phát hiện được (scope
    /// đó vẫn là của lần `handle` gần nhất, nên lần xin được ghi nhận vào sự kiện trước). Không hỗ trợ việc xin đọc trong
    /// `post` ở một `App::event` không gọi `handle` (không có scope của nó). `impl App for UiApp` chỉ gọi `handle`.
    pub fn post(
        &mut self,
        scope: EventScope,
        messages: impl IntoIterator<Item = A::Msg>,
        host: &mut dyn UiHost,
    ) {
        // Clipboard: cùng sự kiện với `handle` đã trả `scope`; ghi nhận lần xin chỉ khi đó là lần `handle` gần nhất của
        // chính `UiApp` này (định danh lẫn số sự kiện).
        self.clipboard.begin_post(scope == self.current_scope());
        self.settle_error = None;
        self.run_messages(messages.into_iter().collect(), host);
        dispatch::tooltip::sync(&mut env!(self, host));
        self.sync_caret(host);
        self.clipboard.end_event(self.exited);
    }

    /// Thông điệp của một sự kiện (widget, `post`, hay thông điệp bộ nhận canvas trả ở cổng), theo thứ tự: mỗi cái qua
    /// `on_message` rồi settle ngay (bảng thứ tự ở `changes/U-CANVAS.md`), trước thông điệp kế.
    fn run_messages(&mut self, messages: Vec<A::Msg>, host: &mut dyn UiHost) {
        for message in messages {
            self.respond(message, host);
            self.settle(host);
        }
    }

    /// Một `on_message`; thông điệp nào cũng đánh dấu dựng lại `view` và xin khung.
    fn respond(&mut self, message: A::Msg, host: &mut dyn UiHost) {
        self.on_message(message, host);
        self.dirty = true;
        host.request_redraw();
    }

    /// Một `on_message`.
    fn on_message(&mut self, message: A::Msg, host: &mut dyn UiHost) {
        self.view_stale = true;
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
            clipboard_asked: &mut self.app_asked_clipboard,
            exited: &mut self.exited,
        };
        self.app.on_message(message, &mut cx);
        self.note_app_clipboard();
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
        self.view_stale = true;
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
            clipboard_asked: &mut self.app_asked_clipboard,
            exited: &mut self.exited,
        };
        let flow = self.app.on_platform_event(event, &mut cx);
        self.note_app_clipboard();
        flow
    }

    /// Bước 1.1 (và 2) của thứ tự phím: phím tắt cấp app. Như mọi chỗ app có `&mut self`, đánh dấu dựng lại
    /// `view`; xin khung khi `Handled` là việc của `handle`. Trả thêm giá trị `dirty` mà khung kế tiếp cần nếu phím
    /// cuối cùng chỉ làm một `ScrollView` cuộn: cờ có sẵn từ trước, hoặc do chính `on_key` đánh dấu (`UiCx::invalidate`,
    /// `request_redraw*`); việc đánh dấu mặc định của lời gọi này thì không tính.
    fn run_on_key(&mut self, press: &KeyPress, host: &mut dyn UiHost) -> (EventFlow, bool) {
        let before = std::mem::replace(&mut self.dirty, false);
        self.view_stale = true;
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
            clipboard_asked: &mut self.app_asked_clipboard,
            exited: &mut self.exited,
        };
        let flow = self.app.on_key(press, &mut cx);
        self.note_app_clipboard();
        let by_app = self.dirty;
        self.dirty = true;
        (flow, before || by_app)
    }

    /// Áp kết quả một bước input, theo thứ tự: chuyển trạng thái mà bước đó gây ra (settle), thông điệp widget (nút,
    /// thanh tab), sự kiện chờ giao cho canvas qua cổng [`deliver_input`](Self::deliver_input), rồi, nếu không widget
    /// nào nhận, sự kiện gốc cho `on_platform_event`. Sự kiện mà bước phím chuyển tiếp tới một canvas đi qua cổng thay vì
    /// tới app.
    ///
    /// Phím, chữ, IME được định tuyến khi trạng thái đã settle (đầu `handle`, và sau `on_key` ở lần nhấn phím), nên bước
    /// (a) của cổng không còn gì; đích độc lập vẫn được kiểm lại lúc giao. Sự kiện con trỏ: bước định tuyến chỉ ghi quy
    /// tắc chọn đích (`dispatch::PointerTo`); cổng giao xong mọi chuyển trạng thái của bước đó (mỗi cái rồi `on_message`
    /// của nó, kể cả đổi focus tiếp theo) rồi mới chọn canvas và gọi bộ nhận.
    fn finish(&mut self, mut routed: Routed<A::Msg>, event: &PlatformEvent, host: &mut dyn UiHost) {
        let canvas = dispatch::take_canvas_input(&self.index, &mut routed, event);
        self.settle(host);
        self.run_messages(std::mem::take(&mut routed.messages), host);
        if let Some(input) = canvas {
            self.deliver_input(input, host);
        }
        if routed.forward {
            self.forward(event, routed.target.as_ref(), host);
        }
    }

    /// Một khung: dựng lại nếu có đánh dấu, không thì layout lại nếu cuộn (U7) hay cỡ tạm của `split_pane` đã đổi, ghi tab hover của khung
    /// (`dispatch::commit_hover`), vẽ, rồi **chốt** khung: khung đã vẽ của các thanh tab thay khung cũ và lần nhấn đang
    /// giữ được đối chiếu với nó (`dispatch::frame_committed`; khi chỉ layout lại, `gone` chỉ có hàng của danh sách ảo). Sau khi vẽ (`paint` rồi
    /// `draw`), trước khi trả về (tức trước khung kế): `Resized` của khung vừa dựng hay vừa layout lại (kéo vạch của
    /// `split_pane` đổi cỡ canvas; cuộn thì không, và khi đó không có gì để giao) rồi chuyển trạng thái do chốt khung (kể cả hover đổi vì cuộn dời canvas dưới con
    /// trỏ), qua cổng giao (settle).
    fn redraw(&mut self, host: &mut dyn UiHost) {
        // Mỗi lần dựng khung (dựng lại hay chỉ layout lại) ghi kết quả của nó vào `last_error`: thành công thì xoá lỗi của
        // lần trước (Codex u7-r4 #4: sau một lần dựng lại lỗi, cây tốt cuối vẫn cuộn và layout lại được).
        let mut gone = Vec::new();
        let mut laid_out = false;
        self.stats = UiFrameStats::default();
        // Khung bit mới: bit của khung trước không còn (ADR 0017 QĐ-2; chốt ở `seal_invalidation` ngay trước khi vẽ).
        self.runtime.begin_frame_bits();
        // Chữ dở đang chờ cần một lần dựng lại, kể cả khi phím vừa rồi chỉ cuộn (`dirty` tắt).
        if self.dirty || !self.interrupted.is_empty() {
            self.dirty = false;
            match self.rebuild(host) {
                // `error`: lỗi của lần áp thứ hai (danh sách ảo); khung vẫn được chốt trên lần áp đầu.
                Ok(committed) => {
                    gone = committed.gone;
                    laid_out = true;
                    self.view_stale = false;
                    self.last_error = committed.error;
                }
                Err(e) => {
                    self.layout_stale = true;
                    self.last_error = Some(e);
                }
            }
        } else if self.runtime.needs_relayout() {
            match self.relayout(host) {
                Ok(committed) => {
                    gone = committed.gone;
                    laid_out = true;
                    self.last_error = committed.error;
                }
                Err(e) => {
                    self.layout_stale = true;
                    self.last_error = Some(e);
                }
            }
        }
        let revealed = self.reveal_caret(host, &mut gone, &mut laid_out);
        let calls = self.runtime.take_virtual_calls();
        self.stats.row_calls = calls.row;
        self.stats.key_of_calls = calls.key_of;
        self.stats.virtual_key_scans = calls.scans;
        dispatch::commit_hover(
            &self.index,
            &mut self.runtime,
            &self.input,
            &self.theme,
            self.scale,
        );
        // Khung đã vẽ của ô nhập được dựng cho lần vẽ này và chỉ được chốt cùng kết quả của nó: vẽ lỗi (danh sách rỗng
        // gửi xuống host) thì không còn khung nào, nên không có click hay vùng IME theo chữ vắng mặt trên màn hình.
        self.measure_list_rows(host);
        // Khung chữ đã đo ở `reveal_caret` thì chỉ vị trí của ô có thể đã đổi: không đo lại chữ nào.
        let (pending, pending_areas) = self.compute_text_frames(host, revealed.as_ref());
        let tooltip = self.place_tooltip(host);
        let env = self.seal_invalidation(&pending, &pending_areas, tooltip.as_ref());
        let painted = self.paint_tree(host, &pending, &pending_areas, tooltip.as_ref());
        let ok = painted.is_ok();
        let (text_frames, area_frames) = if ok {
            (pending, pending_areas)
        } else {
            (TextFrames::default(), AreaFrames::default())
        };
        let (list, frames) = self.list_or_empty(painted);
        self.frames = frames;
        self.tooltip = tooltip.filter(|_| ok);
        self.commit_text_frames(text_frames, area_frames);
        // Mốc "đã vẽ" của bit invalidation chỉ chốt cùng kết quả vẽ (sau khi độ lệch cuộn chữ đã vẽ vào state), và chỉ khi
        // layout hiện hành. Vẽ lỗi thì màn hình là danh sách rỗng (Codex u-r2-r1 #1); vẽ trên layout cũ thì state đã vẽ
        // (độ lệch cuộn chưa áp, ...) không khớp hình học trên màn hình (Codex u-r2-r4 #1). Cả hai: không chốt gì, bỏ mốc
        // môi trường, nên khung kế coi mọi nút như chưa từng vẽ. Không chốt mà vẫn giữ mốc cũ thì sai: thay đổi bật ở một
        // khung dự phòng rồi tắt ở khung sau (hover) sẽ bằng mốc cũ và mất `PAINT`.
        if ok && !self.layout_stale {
            self.painted_env = Some(env);
            self.runtime.commit_painted();
        } else {
            self.painted_env = None;
            self.runtime.discard_painted();
        }
        dispatch::frame_committed(
            &self.index,
            &self.frames,
            &self.runtime,
            &mut self.input,
            &gone,
        );
        // Vạch đang kéo vừa mất capture ở khung này: cỡ cũ hiện lại ở khung kế.
        if dispatch::split::abandon(&mut self.runtime, &mut self.input) {
            host.request_redraw();
        }
        // Tab đang kéo cũng vậy: thanh của nó hay chính nó vừa biến mất.
        if dispatch::dock::settle(&mut self.runtime, &mut self.input) {
            host.request_redraw();
        }
        if self.present {
            host.draw(list);
        }
        self.report_text_ime(host);
        // Chỉ từ đây (khung đã vẽ) `Resized` của khung vừa dựng mới được giao; chuyển trạng thái do chốt khung (focus đang
        // chờ được áp, đời kết thúc...) đã chờ sẵn từ `rebuild`. Thông điệp của chúng xin một khung mới.
        if laid_out {
            self.input.sizes = Some(PendingSizes::new(self.scale));
        }
        self.settle(host);
    }

    /// Chú thích của khung sắp vẽ, trên chỉ mục và layout của chính khung đó (modal vừa mở hay phần tử vừa mất thì không còn).
    fn place_tooltip(&mut self, host: &mut dyn UiHost) -> Option<TooltipFrame> {
        dispatch::tooltip::update(&mut env!(self, host));
        let tip = dispatch::tooltip::to_draw(&self.index, &mut self.input)?;
        let window = self.layout.nodes().first()?.rect;
        TooltipFrame::place(tip, window, &self.theme, self.scale, host)
    }

    /// Ngay trước khi vẽ: chốt bit invalidation của khung (`UiRuntime::seal_frame_bits`) và ghi số nút mang từng bit
    /// vào bộ đếm. Mốc so là lần vẽ **thành công** gần nhất: thay đổi môi trường (theme của cây đã dựng; viewport, tỉ
    /// lệ, thế hệ chữ của **layout đã áp**; tỉ lệ và thế hệ chữ của painter) và focus của cửa sổ so với môi trường của lần
    /// vẽ đó; chưa có mốc (khung đầu, lần vẽ trước lỗi: màn hình là danh sách rỗng, hay khung trước vẽ trên layout cũ:
    /// `layout_stale`) thì mọi nút nhận `FRESH`. Khung chữ của ô nhập (`pending`, đúng khung mà lần vẽ này dùng) khác khung
    /// đã vẽ ở đầu vào ngoài state (`TextFrame::differs_outside_state`: độ lệch cuộn ngang, pha nhấp nháy) thì ô nhận
    /// `PAINT`; ô có khung ở một bên mà không có ở bên kia cũng vậy. Ô nhiều dòng theo cùng quy tắc với khung vùng của nó
    /// (`pending_areas`, `AreaFrame::differs_outside_state`: độ lệch cuộn ngang và dọc mà khung chọn, pha nhấp nháy). Chú thích
    /// (`tooltip`) khác chú thích đã vẽ thì phần tử cũ và phần tử mới của nó nhận `PAINT`.
    ///
    /// Môi trường của khung là đúng đầu vào mà `paint_tree` đọc: lần dựng khung lỗi (viewport hay `view` hỏng) để lại
    /// layout, cây và theme đã chốt, nên kích thước vừa bị từ chối (`self.size`) không phải mốc (Codex u-r2-r2 #1).
    /// Trả môi trường đó: `redraw` chỉ lấy nó làm mốc khi vẽ thành công. Không đổi gì mà vẽ đọc.
    fn seal_invalidation(
        &mut self,
        pending: &TextFrames,
        pending_areas: &AreaFrames,
        tooltip: Option<&TooltipFrame>,
    ) -> PaintedEnv {
        let now = PaintedEnv {
            theme: self.theme,
            layout: self.laid_out,
            paint_scale: self.scale,
            paint_text_generation: self.text_generation,
            window_focused: self.window_focused,
        };
        let (env, focus_ring) = match &self.painted_env {
            Some(before) => before.diff(&now),
            None => (FRESH, true),
        };
        for (id, frame) in pending.iter() {
            let changed = self
                .text_frames
                .get(id)
                .is_none_or(|painted| frame.differs_outside_state(painted));
            if changed {
                self.runtime.mark_paint(id);
            }
        }
        for (id, _) in self.text_frames.iter() {
            if pending.get(id).is_none() {
                self.runtime.mark_paint(id);
            }
        }
        for (id, frame) in pending_areas.iter() {
            let area_changed = self
                .area_frames
                .get(id)
                .is_none_or(|painted| frame.differs_outside_state(painted));
            if area_changed {
                self.runtime.mark_paint(id);
            }
        }
        for (id, _) in self.area_frames.iter() {
            if pending_areas.get(id).is_none() {
                self.runtime.mark_paint(id);
            }
        }
        if self.tooltip.as_ref() != tooltip {
            for frame in self.tooltip.iter().chain(tooltip) {
                self.runtime.mark_paint(&frame.owner);
            }
        }
        self.stats.bit_counts = self.runtime.seal_frame_bits(env, focus_ring);
        now
    }

    /// Sau khi khung đã dựng (chữ của `view` đã vào ô, độ lệch cuộn đã áp), trước khi vẽ: ô vừa gõ mà dòng con trỏ bị cắt thì
    /// các `ScrollView` chứa nó cuộn và khung được layout lại (quy tắc 2b của `widgets::scroll`, ui#100). Trả các khung chữ
    /// đã đo cho việc đó (để lần vẽ không đo lại), `None` khi không có gì phải xét. Layout đang giữ đã cũ (dựng khung lỗi) thì
    /// yêu cầu chờ khung sau.
    fn reveal_caret(
        &mut self,
        host: &mut dyn UiHost,
        gone: &mut Vec<WidgetId>,
        laid_out: &mut bool,
    ) -> Option<(TextFrames, AreaFrames)> {
        if self.layout_stale {
            return None;
        }
        let (target, refocus) = self.runtime.take_caret_request()?;
        if !scroll::has_scroller(&self.layout, &target) {
            return None;
        }
        let frames = self.compute_text_frames(host, None);
        let caret = match frames.0.get(&target) {
            Some(frame) => frame.caret(),
            None => frames.1.get(&target).and_then(AreaFrame::caret),
        };
        let moved = scroll::reveal_caret(
            &mut self.runtime,
            &self.layout,
            (&self.theme, self.scale),
            (&target, caret),
            refocus,
        );
        if moved {
            match self.relayout(host) {
                Ok(committed) => {
                    gone.extend(committed.gone);
                    *laid_out = true;
                    if committed.error.is_some() {
                        self.last_error = committed.error;
                    }
                }
                // Hàng mới của danh sách ảo trùng khoá: chưa áp gì, nên khung giữ layout và độ lệch vừa dựng.
                Err(e) => {
                    scroll::restore_offsets(&mut self.runtime, &self.layout, self.scale);
                    self.runtime.clear_relayout();
                    self.last_error = Some(e);
                }
            }
        }
        Some(frames)
    }

    /// Ngay trước khi vẽ: khung đã vẽ (chưa chốt) của mọi ô nhập văn bản, kể cả độ lệch cuộn ngang giữ con trỏ trong
    /// vùng nhìn. Chỉ ô có chữ đã vẽ đổi mới được đo (một lời gọi `CaretMetrics::caret_positions` mỗi ô); ô khác dùng lại
    /// bảng của `measured` (khung vừa đo ở `reveal_caret`), không có thì của khung đã chốt. Không đổi runtime. Pha con trỏ lấy
    /// từ [`caret_phase`](Self::caret_phase) (nhấp nháy đồng bộ với ô đang focus của chính khung này).
    fn compute_text_frames(
        &mut self,
        host: &mut dyn UiHost,
        measured: Option<&(TextFrames, AreaFrames)>,
    ) -> (TextFrames, AreaFrames) {
        let caret_on = self.caret_phase(host);
        let input = FrameInput {
            theme: &self.theme,
            scale: self.scale,
            window: Rect::new(Point::new(0.0, 0.0), self.layout_viewport()),
            caret_on,
            generation: self.text_generation,
        };
        let (index, layout, runtime) = (&self.index, &self.layout, &self.runtime);
        let (previous, previous_areas) = match measured {
            Some((texts, areas)) => (texts, areas),
            None => (&self.text_frames, &self.area_frames),
        };
        with_caret_metrics(
            host,
            &mut self.segment_widths,
            self.text_generation,
            |metrics| {
                (
                    dispatch::text_frames(index, layout, runtime, previous, metrics, &input),
                    dispatch::area_frames(index, layout, runtime, previous_areas, metrics, &input),
                )
            },
        )
    }

    /// Ngay trước khi vẽ: hình học của mọi hàng danh sách thấy được (`list::measure_rows`), cùng scale với lần vẽ, đo mọi
    /// chuỗi nó cần bằng host ([`HostRows`]: bề rộng liền chuỗi từ `UiHost::measure_text`, bảng vị trí con trỏ từ **cùng**
    /// bản đo con trỏ với ô nhập), khoá theo thế hệ chữ và scale của UI. Chuỗi đã có không được đo lại; vẽ dùng đúng hình
    /// học này.
    pub(crate) fn measure_list_rows(&mut self, host: &mut dyn UiHost) {
        let Some(tree) = &self.tree else {
            return;
        };
        let (layout, theme, texts) = (&self.layout, &self.theme, &mut self.row_texts);
        let scale = self.scale;
        texts.begin(self.text_generation, scale);
        // Các hàng thấy được của cây được ghi khi dựng chỉ mục (`InputIndex::list_rows`, cùng layout): không duyệt cây,
        // lấy thẳng từng hàng theo đường từ gốc (Codex list-measure-r3 #3, r5 #3: lượt duyệt cả cây là 3,5–6,1 % một
        // khung vẽ lại cây 10.001 nhãn, 16–28 % khi chúng trong `ScrollView`, 27 % với cây 6.005 node có danh sách 1.000
        // hàng; số đo ở `changes/U-LIST-MEASURE.md`). Lần chuẩn bị rỗng vẫn kết thúc (Codex list-measure-r4 #3): cùng
        // scale và thế hệ chữ thì `begin` giữ số đo, nên chỉ `finish` dọn được bộ nhớ đã quá giới hạn của khung trước.
        let index = &self.index;
        if index.list_rows().is_empty() {
            texts.finish();
            return;
        }
        let mut rows = HostRows {
            host,
            cache: &mut self.segment_widths,
            generation: self.text_generation,
        };
        let rows_of_tree = list::RowIndex {
            rows: index.list_rows(),
            up: |i| index.parent_slot(i),
        };
        list::measure_rows(tree, layout, rows_of_tree, (theme, scale), texts, &mut rows);
        texts.finish();
    }

    /// Số đo chữ của các hàng danh sách (test trong crate).
    #[cfg(test)]
    pub(crate) fn row_texts(&self) -> &RowTexts {
        &self.row_texts
    }

    /// Chốt khung đã vẽ của các ô nhập và ô nhiều dòng sau một lần vẽ (rỗng nếu vẽ lỗi): độ lệch cuộn ngang của khung ô
    /// nhập, độ lệch cuộn ngang/dọc và khoá con trỏ đã đưa vào tầm nhìn của khung ô nhiều dòng vào runtime (setter
    /// `set_text_scroll_x`, `set_text_scroll_y`, `set_area_caret`: mỗi setter ghi nút đổi vào mốc "đã vẽ" chờ chốt, nên
    /// giá trị lần vẽ này đã dùng không thành thay đổi "mới" ở khung sau), rồi khung thay khung cũ (các lần sửa ghi sau
    /// khung cũ bị bỏ cùng nó).
    fn commit_text_frames(&mut self, frames: TextFrames, areas: AreaFrames) {
        for (id, frame) in frames.iter() {
            self.runtime.set_text_scroll_x(id, frame.scroll());
        }
        self.text_frames = frames;
        // Ô nhiều dòng: độ lệch cuộn dọc/ngang và khoá con trỏ đã đưa vào tầm nhìn của khung vào runtime.
        for (id, frame) in areas.iter() {
            let (x, y) = frame.scroll();
            self.runtime.set_text_scroll_x(id, x);
            self.runtime.set_text_scroll_y(id, y);
            if let (Some(key), Some(state)) = (frame.reveal(), self.runtime.state(id)) {
                let caret = state.area_caret.with_revealed(key);
                self.runtime.set_area_caret(id, caret);
            }
        }
        self.area_frames = areas;
    }

    /// Sau khi vẽ: hộp con trỏ của ô nhập đang focus ở khung vừa vẽ, cắt vào vùng thấy được của chữ (luôn hữu hạn, trong
    /// cửa sổ; `TextFrame::ime_area`), được báo làm vùng IME khi khác vùng host đang giữ (trạng thái chung với app và
    /// canvas, `dispatch::report_ime_area`).
    fn report_text_ime(&mut self, host: &mut dyn UiHost) {
        let Some(id) = dispatch::focused_text_input(&self.index, &self.runtime) else {
            return;
        };
        let area = match self.text_frames.get(&id) {
            Some(frame) => frame.ime_area(),
            None => self.area_frames.get(&id).and_then(AreaFrame::ime_area),
        };
        if let Some(area) = area {
            // Vùng luôn hữu hạn, kích thước không âm: host không có lý do từ chối; nếu vẫn từ chối thì lần vẽ sau báo lại.
            let _ = dispatch::report_ime_area(&mut self.input.ime_area, host, area);
        }
    }

    /// Khung đã vẽ của các thanh tab ở lần vẽ cuối (test trong crate).
    #[cfg(test)]
    pub(crate) fn tab_frames(&self) -> &TabFrames {
        &self.frames
    }

    /// Khung đã vẽ (đã chốt) của các ô nhập văn bản (test).
    #[cfg(test)]
    pub(crate) fn text_frames(&self) -> &TextFrames {
        &self.text_frames
    }

    /// Khung đã chốt của các ô nhiều dòng ở lần vẽ cuối (test trong crate).
    #[cfg(test)]
    pub(crate) fn area_frames(&self) -> &AreaFrames {
        &self.area_frames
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
    /// khi cây đó vẽ lỗi: nó là nguyên nhân gốc, và chỉ lần dựng khung thành công kế tiếp (dựng lại, hay layout lại do
    /// cuộn ở `redraw`, Codex u7-r4 #4) mới xoá nó.
    ///
    /// Không vẽ gì thì cũng không có khung thanh tab nào (không gì bấm được).
    fn list_or_empty(
        &mut self,
        painted: Result<(DisplayList, TabFrames), PaintError>,
    ) -> (DisplayList, TabFrames) {
        let building_failed = matches!(
            self.last_error,
            Some(UiError::Reconcile(_) | UiError::Layout(_) | UiError::VirtualList(_))
        );
        match painted {
            Ok(painted) => {
                if !building_failed {
                    self.last_error = None;
                }
                painted
            }
            Err(e) => {
                if !building_failed {
                    self.last_error = Some(e.into());
                }
                (DisplayList::new(), TabFrames::default())
            }
        }
    }

    /// Vùng nhìn của layout: `size`, trừ khi nó có chiều bằng 0 (cửa sổ thu nhỏ: winit trên Windows gửi `Resized` 0x0 và vẫn
    /// có thể giao một khung) mà đã có layout trên vùng nhìn khác rỗng: khi đó là vùng nhìn của layout ấy. Layout ở cỡ 0 làm
    /// mọi widget rỗng, nên khung đó bỏ focus và huỷ preedit, không gì trả lại khi cửa sổ mở (issue #65). Cỡ hỏng (NaN, âm,
    /// quá lớn) không được che: nó vẫn là lỗi của `check_layout_input`.
    fn layout_viewport(&self) -> Size {
        let empty = |size: Size| size.width == 0.0 || size.height == 0.0;
        match self.laid_out {
            Some(last)
                if empty(self.size)
                    && !empty(last.viewport)
                    && check_layout_input(LayoutInput::new(self.size, self.scale, &self.theme))
                        .is_ok() =>
            {
                last.viewport
            }
            _ => self.size,
        }
    }

    /// `view → reconcile → layout`. Giao dịch: lỗi giữ nguyên cây, layout, chỉ mục input, theme VÀ runtime
    /// (state widget, pointer capture, focus) của khung trước. **Kiểm trước rồi áp**, không sao chép runtime: mọi điều kiện
    /// lỗi của lần dựng được kiểm trước khi đổi bất cứ gì (trùng khoá: `ResolvedTree::resolve`; viewport hỏng:
    /// `check_layout_input`, cùng hàm mà `layout` dùng), theo đúng thứ tự lỗi của đường ống (`Reconcile` trước `Layout`);
    /// sau đó mọi bước (áp `reconcile`, layout, chỉ mục, chốt focus...) đều không có kiểu lỗi trong chữ ký, nên không thể
    /// dừng giữa chừng để lại trạng thái nửa vời. Layout vẫn chạy **sau** khi áp (nó đọc state đã reconcile).
    ///
    /// Danh sách ảo ([`crate::widgets::virtual_list`]): cây của `view` được dựng hàng (`predict`, `fill`) trước bước kiểm, nên
    /// khoá trùng trong các hàng đó cũng là lỗi trước khi áp. `build_frame` có thể áp lần thứ hai; lỗi của lần đó không huỷ
    /// khung (`Committed::error`).
    ///
    /// Trả các widget bị gỡ hoặc reset (cho `dispatch::frame_committed`). Không gọi bộ nhận canvas nào: `Resized` và
    /// chuyển trạng thái do chốt khung chờ tới khi `redraw` đã vẽ khung (chỉ mục khung trước được giữ ở `retired` cho
    /// thông báo mất trạng thái của các đời vừa kết thúc).
    fn rebuild(&mut self, host: &mut dyn UiHost) -> Result<Committed, UiError> {
        #[cfg(test)]
        if self.legacy_rebuild {
            return self.rebuild_by_clone(host);
        }
        let theme = self.app.theme();
        let mut tree = self.app.view();
        self.view_count += 1;
        self.stats.view_calls += 1;
        // Kiểm: không đổi gì (trừ bộ đếm lời gọi closure của danh sách ảo).
        let resolved = ResolvedTree::resolve(&tree)?;
        let checked =
            check_layout_input(LayoutInput::new(self.layout_viewport(), self.scale, &theme))?;
        let windows = virtual_list::predict(&resolved, &self.layout, &self.runtime, checked.get());
        let resolved = if windows.is_empty() {
            resolved
        } else {
            drop(resolved);
            fill_rows(&mut tree, &windows, &mut self.runtime)?
        };
        let laid_out = LaidOutEnv::of(&checked, self.text_generation);
        // Áp: từ đây không còn đường lỗi. Bit invalidation của mỗi nút giữ đời so với cây đã dựng (và đã vẽ) lần trước.
        let lives = apply_tree(
            &mut self.runtime,
            &resolved,
            self.tree.as_ref(),
            &windows,
            &mut self.stats,
        );
        dispatch::split::settle(&resolved, &lives.gone, &mut self.runtime, &mut self.input);
        self.input.view_applied();
        let built = build_frame(
            &resolved,
            &checked,
            &mut self.runtime,
            &mut self.input,
            FrameDelta {
                painted: &self.frames,
                lives,
            },
            &mut self.stats,
            host,
        );
        // Ô nhập văn bản: `value` của cây mới vào state soạn thảo (trùng thì không đổi gì, khác thì con trỏ được kẹp).
        dispatch::sync_text_values(&built.index, &mut self.runtime);
        self.cancel_retired_timers(host);
        // Canvas: mất trạng thái của các đời vừa kết thúc tới bộ nhận của khung trước, nên giữ chỉ mục đó tới khi chúng
        // đã giao (`settle`). Một khung mới tới khi thông báo của khung trước nữa còn chờ (chỉ khi lần settle đó chạm giới
        // hạn) thì các thông báo đó không còn bộ nhận: chúng bị bỏ (trạng thái đã xoá).
        self.retired = Some(std::mem::replace(&mut self.index, built.index));
        self.laid_out = Some(laid_out);
        self.layout_stale = false;
        self.theme = theme;
        self.layout = built.layout;
        self.tree = Some(built.tree.unwrap_or(tree));
        self.stats.rebuilds += 1;
        Ok(Committed {
            gone: built.gone,
            error: built.error,
        })
    }

    /// Đường phím của widget bị gỡ hoặc đặt lại đã bị quên trong `build_frame` (máy trạng thái bàn phím,
    /// `crate::keyboard`), và mọi trạng thái canvas của chúng đã kết thúc ở bước áp (`CanvasLife::retire`); hẹn giờ nhấp đúp
    /// của chuỗi bị huỷ ở đó được huỷ ở host ngay khi khung chốt.
    fn cancel_retired_timers(&mut self, host: &mut dyn UiHost) {
        for timer in self.runtime.canvas_life_mut().take_retired_timers() {
            self.ui_timers.cancel_click(host, timer);
        }
    }

    /// Đường dựng lại **cũ** (trước khi có "kiểm trước rồi áp"), giữ làm oracle cho test: `reconcile` trên bản sao của
    /// runtime, bản sao chỉ thay bản cũ khi mọi bước đã thành công. Kết quả ngoài phải giống hệt [`rebuild`](Self::rebuild).
    ///
    /// **Giới hạn**: oracle này chỉ khác đường mới ở **thứ tự kiểm/áp và cách giao dịch** (sao chép rồi thay, so với kiểm
    /// trước rồi áp). Nó vẫn gọi `UiRuntime::reconcile_from` hiện tại (bản dùng arena) và dùng chung `build_frame`,
    /// `layout_resolved` với đường mới, nên **không** phát hiện lỗi chung của các phần đó. Thuật toán `reconcile` được
    /// kiểm riêng với mô hình `Legacy` (bản chép thuật toán cũ, `retained_model`); bố cục được kiểm với kết quả tính tay
    /// trong `tests/rebuild_layout.rs`.
    #[cfg(test)]
    fn rebuild_by_clone(&mut self, host: &mut dyn UiHost) -> Result<Committed, UiError> {
        let theme = self.app.theme();
        let mut tree = self.app.view();
        self.view_count += 1;
        self.stats.view_calls += 1;
        // Danh sách ảo: cùng bước dự đoán và dựng hàng với đường mới (oracle này không kiểm chúng).
        let resolved = ResolvedTree::resolve(&tree)?;
        let checked =
            check_layout_input(LayoutInput::new(self.layout_viewport(), self.scale, &theme))?;
        let windows = virtual_list::predict(&resolved, &self.layout, &self.runtime, checked.get());
        if !windows.is_empty() {
            fill_rows(&mut tree, &windows, &mut self.runtime)?;
        }
        let mut runtime = self.runtime.clone();
        let allocs_before = runtime.node_allocs();
        let report = runtime.reconcile_from(&tree, self.tree.as_ref())?;
        for window in &windows {
            runtime.materialized(&window.id, window.rows.clone(), window.grid);
        }
        let laid_out = LaidOutEnv::of(&checked, self.text_generation);
        let resolved = ResolvedTree::resolve(&tree).map_err(LayoutError::from)?;
        self.stats.applies += 1;
        self.stats.node_allocs += runtime.node_allocs() - allocs_before;
        self.stats.nodes_reconciled += resolved.widgets().len() as u64;
        self.stats.nodes_classified += runtime.classified();
        self.stats.nodes_removed += (report.removed.len() + report.reset.len()) as u64;
        let lives = Lives::of(&report);
        dispatch::split::settle(&resolved, &lives.gone, &mut runtime, &mut self.input);
        self.input.view_applied();
        let built = build_frame(
            &resolved,
            &checked,
            &mut runtime,
            &mut self.input,
            FrameDelta {
                painted: &self.frames,
                lives,
            },
            &mut self.stats,
            host,
        );
        dispatch::sync_text_values(&built.index, &mut runtime);
        self.runtime = runtime;
        self.cancel_retired_timers(host);
        self.retired = Some(std::mem::replace(&mut self.index, built.index));
        self.laid_out = Some(laid_out);
        self.layout_stale = false;
        self.theme = theme;
        self.layout = built.layout;
        self.tree = Some(built.tree.unwrap_or(tree));
        self.stats.rebuilds += 1;
        Ok(Committed {
            gone: built.gone,
            error: built.error,
        })
    }

    /// Chỉ layout lại (không `view`, không `reconcile`) trên cây của khung đã dựng, khi chỉ có độ lệch cuộn hay cỡ tạm của `split_pane` đổi
    /// (`UiRuntime::needs_relayout`): con lăn, thanh cuộn, phím cuộn, `scroll_into_view`, cuộn dải tab. Từ U-VIRTUAL-LIST:
    /// khi độ lệch đưa hàng chưa vật chất hoá của một danh sách ảo vào vùng nhìn thì cây được sao chép, thay hàng và
    /// `apply` lại (vẫn không `view`).
    ///
    /// Đầu vào là viewport, tỉ lệ và bản đo **hiện tại**, không phải của layout đang giữ: sau một lần dựng bị từ chối
    /// (`Resized` hỏng, hay `view` hỏng sau một `Resized` hoặc đổi font) chúng có thể chưa từng được áp. Viewport hay tỉ lệ
    /// không hợp lệ thì trả `UiError::Layout`, giữ nguyên khung trước và yêu cầu layout lại; hợp lệ thì áp đầu vào mới trên
    /// cây đã dựng. Cây không đổi thì không trùng khoá: nó đã qua kiểm khi dựng. Từ U-VIRTUAL-LIST: hàng vừa vật chất hoá
    /// thì có thể trùng khoá, và lỗi đó giữ nguyên khung trước như lỗi viewport.
    fn relayout(&mut self, host: &mut dyn UiHost) -> Result<Committed, UiError> {
        let Some(tree) = &self.tree else {
            self.runtime.clear_relayout();
            return Ok(Committed::default());
        };
        // Kiểm trước (cùng thứ tự lỗi với `layout`: viewport rồi trùng khoá), rồi áp.
        let checked = check_layout_input(LayoutInput::new(
            self.layout_viewport(),
            self.scale,
            &self.theme,
        ))?;
        let laid_out = LaidOutEnv::of(&checked, self.text_generation);
        let resolved = ResolvedTree::resolve(tree).map_err(LayoutError::from)?;
        let windows = virtual_list::missing(&resolved, &self.layout, &self.runtime, checked.get());
        let mut scrolled = None;
        let (resolved, lives) = if windows.is_empty() {
            (resolved, Lives::default())
        } else {
            let next = scrolled.insert(tree.clone());
            let filled = fill_rows(next, &windows, &mut self.runtime)?;
            let lives = apply_tree(
                &mut self.runtime,
                &filled,
                Some(tree),
                &windows,
                &mut self.stats,
            );
            (filled, lives)
        };
        let built = build_frame(
            &resolved,
            &checked,
            &mut self.runtime,
            &mut self.input,
            FrameDelta {
                painted: &self.frames,
                lives,
            },
            &mut self.stats,
            host,
        );
        // Chỉ hàng của danh sách ảo có thể vừa hết đời (không canvas nào), nên chỉ mục khung trước không cần giữ cho thông
        // báo mất trạng thái như ở `rebuild`; chuỗi nhấp của một hàng thì có thể có hẹn giờ phải huỷ.
        self.cancel_retired_timers(host);
        self.index = built.index;
        // Layout lại áp đầu vào **hiện tại** (viewport, tỉ lệ, bản đo) trên cây đã dựng: có thể khác layout trước nếu lần
        // dựng lại trước đó bị từ chối (`view` hỏng) sau một `Resized` hay đổi font.
        self.laid_out = Some(laid_out);
        self.layout_stale = false;
        self.layout = built.layout;
        if let Some(tree) = built.tree.or(scrolled) {
            self.tree = Some(tree);
        }
        Ok(Committed {
            gone: built.gone,
            error: built.error,
        })
    }

    /// Vẽ khung hiện tại; `host` chỉ để painter của canvas đo chữ (`CanvasPaint::text_size`).
    fn paint_tree(
        &self,
        host: &mut dyn UiHost,
        text_frames: &TextFrames,
        area_frames: &AreaFrames,
        tooltip: Option<&TooltipFrame>,
    ) -> Result<(DisplayList, TabFrames), PaintError> {
        let Some(tree) = &self.tree else {
            return Ok((DisplayList::new(), TabFrames::default()));
        };
        let input = self.paint_input(text_frames, area_frames, tooltip);
        paint_measured(
            tree,
            &self.layout,
            &self.runtime,
            &input,
            &mut HostMeasure(host),
        )
    }

    /// Đầu vào vẽ của khung hiện tại: **chỗ duy nhất** dựng `PaintInput` của `UiApp`, cho lần vẽ thật (`paint_tree`, với
    /// khung chờ chốt của ô nhập và ô nhiều dòng) lẫn vết vẽ của oracle (`paint_trace`, với khung đã chốt). Nguồn vẽ mới
    /// thêm ở đây tới cả hai.
    fn paint_input<'a>(
        &'a self,
        text_frames: &'a TextFrames,
        area_frames: &'a AreaFrames,
        tooltip: Option<&'a TooltipFrame>,
    ) -> PaintInput<'a> {
        PaintInput::new(&self.theme, self.scale)
            .with_focused(self.runtime.focused())
            .with_window_focused(self.window_focused)
            .with_text_generation(self.text_generation)
            .with_text_frames(text_frames)
            .with_row_texts(&self.row_texts)
            .with_area_frames(area_frames)
            .with_tooltip(tooltip)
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

/// Lần xin đọc clipboard chờ câu trả lời của `UiApp` (bảng trạng thái ở mục 8 và 10 của `changes/U-CLIPBOARD.md`). Hợp
/// đồng (`UiHost::request_clipboard_text`, như engine): câu trả lời của một sự kiện có xin tới **ngay sau** sự kiện đó, trước
/// mọi sự kiện khác; câu tới sau một sự kiện khác là **muộn** và bị bỏ (không tới ô, không tới app). Một sự kiện là một lời
/// gọi `UiApp::handle` cùng các `UiApp::post` với scope nó trả (một `App::event`): chỉ `handle` đặt ranh giới
/// ([`begin_event`]); `post` với scope cũ không ghi nhận lần xin ([`begin_post`]).
/// Câu trả lời không mang mã yêu cầu, nên `UiApp` chỉ dựa vào vị trí của nó: lần xin của sự kiện vừa xử lý (`awaiting`)
/// hết hạn ở đầu sự kiện kế tiếp, và host trả lời đúng thứ tự nên câu của lần xin đã hết hạn (`late`) tới trước mọi câu
/// sau. Không có `Debug`: lần cắt giữ chuỗi đã ghi.
///
/// [`begin_event`]: ClipboardWait::begin_event
/// [`begin_post`]: ClipboardWait::begin_post
#[derive(Default)]
struct ClipboardWait {
    /// Lần xin của sự kiện vừa xử lý: đặt trong sự kiện đó, chốt bởi `ClipboardText` ngay sau nó.
    awaiting: Option<Awaiting>,
    /// Số lần xin đã hết hạn mà câu trả lời chưa tới: `late` câu kế tiếp là của chúng, muộn. Với host đúng hợp đồng luôn 0.
    late: usize,
    /// Sự kiện đang chạy (lần `handle` gần nhất) là `ClipboardText`: lần xin trong đó bị engine bỏ.
    answering: bool,
    /// Lời gọi đang chạy (`handle`, hay `post`) ghi nhận lần xin: không trong sự kiện `ClipboardText`, và với `post` thì
    /// scope là của lần `handle` gần nhất.
    recording: bool,
}

/// Các lần xin đọc của một sự kiện (engine trả **một** câu cho cả sự kiện, dù xin nhiều lần).
#[derive(Default)]
struct Awaiting {
    /// Việc của ô nhập (dán, hay xác nhận một lần cắt).
    field: Option<FieldWait>,
    /// App cũng đã xin qua `UiCx`: câu trả lời tới cả `on_platform_event`.
    app: bool,
}

/// Việc của ô nhập đang chờ câu trả lời clipboard. Đích là **đời** ô (id và thế hệ) lúc xin, không chỉ id.
enum FieldWait {
    /// `Ctrl+V`: dán câu trả lời vào đời ô này.
    Paste(Life),
    /// `Ctrl+X`: câu trả lời là lần đọc xác nhận của lần cắt này.
    Cut(CutWait),
}

/// Lần cắt chờ xác nhận (`UiApp::confirm_cut`): đời ô, chuỗi đã ghi, vùng chọn lúc cắt.
struct CutWait {
    life: Life,
    written: String,
    selection: Range<usize>,
}

impl ClipboardWait {
    /// Đầu mỗi `UiApp::handle`, **trước** mọi callback (`settle`, định tuyến). `ClipboardText` (`answering`): lượt này không
    /// ghi nhận lần xin nào (engine bỏ chúng), nên lần xin do callback của chính lượt này (kể cả callback canvas còn chờ từ
    /// lần `settle` chạm giới hạn, Codex uclip-r4) không thể nhận câu trả lời ([`answered`](Self::answered), ở
    /// `UiApp::clipboard_answer`). Sự kiện khác: lần xin của sự kiện trước hết hạn.
    fn begin_event(&mut self, answering: bool) {
        self.answering = answering;
        self.recording = !answering;
        if !answering {
            self.expire();
        }
    }

    /// Lần xin của sự kiện trước, nếu chưa có câu trả lời, hết hạn; câu của nó, nếu tới, là muộn.
    fn expire(&mut self) {
        if self.awaiting.take().is_some() {
            self.late = self.late.saturating_add(1);
        }
    }

    /// Đầu mỗi `UiApp::post`. `current`: scope của `post` là của lần `handle` gần nhất của chính `UiApp` đó. Lần xin trong
    /// `post` được ghi nhận khi và chỉ khi `current` và sự kiện của lần `handle` đó không phải `ClipboardText`.
    fn begin_post(&mut self, current: bool) {
        self.recording = current && !self.answering;
    }

    /// Lần xin của sự kiện đang xử lý (tạo nếu chưa có): việc của ô sau thay việc trước, cờ app cộng dồn. `None` khi lời gọi
    /// đang chạy không ghi nhận lần xin (`recording`): lần xin đó không được chờ.
    fn ask(&mut self) -> Option<&mut Awaiting> {
        if !self.recording {
            return None;
        }
        Some(self.awaiting.get_or_insert_with(Awaiting::default))
    }

    /// Một câu trả lời vừa tới: lần xin của nó nếu nó đúng hạn; `None` nếu nó muộn hay không ai xin.
    fn answered(&mut self) -> Option<Awaiting> {
        if self.late == 0 {
            return self.awaiting.take();
        }
        self.late -= 1;
        // Câu muộn này tới ngay sau sự kiện vừa xử lý: câu của lần xin trong sự kiện đó không còn tới ngay sau nó.
        self.expire();
        None
    }

    /// Cuối mỗi `UiApp::handle` và `UiApp::post`: sau `exit` engine không giao gì nữa, quên hết.
    fn end_event(&mut self, exited: bool) {
        if exited {
            *self = Self::default();
        }
    }
}

/// Experimental: Mở cửa sổ và chạy `app` tới khi thoát. Tương đương `platform::run(config, UiApp::new(app))`.
///
/// Tiêu đề cửa sổ là `config.title`, không đổi được qua [`UiCx`] sau khi mở: engine có `Context::set_title`, nhưng
/// `UiHost` và `UiCx` không nối nó (SDK P2, câu hỏi 8: không thêm). App cần đổi tiêu đề thì tự cài `App` của engine quanh
/// [`UiApp`] và gọi `Context::set_title` trong `App::event`.
pub fn run<A: Ui + 'static>(config: WindowConfig, app: A) -> Result<(), Error>
where
    A::Msg: Clone + 'static,
{
    platform::run(config, UiApp::new(app))
}

mod composition;

#[cfg(test)]
mod clipboard_model;

#[cfg(test)]
mod timer_model;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::input::CursorIcon;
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

    /// Codex canvas-r3: lần vẽ thành công xoá lỗi vẽ cũ; lỗi dựng khung giữ nguyên dù cây dự phòng vẽ được hay vẽ lỗi.
    #[test]
    fn a_good_paint_clears_an_old_paint_error_but_never_a_build_error() {
        let mut app = UiApp::new(Silent { seen: Vec::new() });
        app.list_or_empty(Err(PaintError::Clip("hỏng".into())));
        app.list_or_empty(Ok((DisplayList::new(), TabFrames::default())));
        assert!(app.last_error().is_none(), "lỗi vẽ cũ bị xoá");

        // Viewport âm (không dùng NaN: NaN khác chính nó nên `assert_eq!` luôn trượt).
        let layout_error: UiError = LayoutError::InvalidViewport(Size::new(-1.0, 0.0)).into();
        app.last_error = Some(layout_error.clone());
        app.list_or_empty(Ok((DisplayList::new(), TabFrames::default())));
        assert_eq!(
            app.last_error(),
            Some(&layout_error),
            "cây dự phòng vẽ được"
        );
        app.list_or_empty(Err(PaintError::Clip("hỏng".into())));
        assert_eq!(app.last_error(), Some(&layout_error), "cây dự phòng vẽ lỗi");
    }

    /// Một ô nhập có khoá.
    struct OneField;

    impl Ui for OneField {
        type Msg = ();
        fn update(&mut self, _: ()) {}
        fn view(&self) -> Element<()> {
            let input = crate::widgets::text_input::TextInput::new(String::new(), |_| ());
            Element::column(vec![Element::text_input(input).with_key("name")])
        }
    }

    fn one_field() -> (UiApp<OneField>, FakeHost) {
        let mut app = UiApp::new(OneField);
        let mut host = FakeHost::new();
        let size = Size::new(200.0, 100.0);
        app.handle(
            PlatformEvent::Resized {
                size,
                scale_factor: 1.0,
            },
            &mut host,
        );
        app.handle(PlatformEvent::RedrawRequested, &mut host);
        (app, host)
    }

    /// ui#108: không widget nào khuất thì chỉ mục focus không cấp phát gì cho việc đánh dấu khuất.
    #[test]
    fn a_frame_without_hidden_widgets_allocates_no_hidden_marks() {
        let (app, _) = one_field();
        assert_eq!(app.index.focus.order().len(), 1);
        assert_eq!(app.index.focus.hidden_capacity(), 0);
    }

    /// ui#108: yêu cầu giữ con trỏ sau khi gõ dùng chính id của sự kiện, không sao chép đường dẫn.
    #[test]
    fn typing_moves_the_id_into_the_caret_request() {
        let (mut app, mut host) = one_field();
        let id = WidgetId::from_keys(["name"]);
        assert!(app.index.focus.contains(&id));
        dispatch::apply_focus(&mut app.runtime, &mut host, Some(id.clone()));
        app.handle(PlatformEvent::RedrawRequested, &mut host);

        let path = id.path().as_ptr();
        app.respond_text(id, TextEvent::Commit("a".into()), &mut host);
        let (target, _) = app
            .runtime
            .take_caret_request()
            .expect("gõ xin giữ con trỏ");
        assert_eq!(target.path().as_ptr(), path);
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
        assert_eq!(app.ui_timers.click_len(), 1, "hẹn giờ nhấp đúp đang treo");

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
        assert_eq!(
            app.ui_timers.click_len(),
            1,
            "lỗi khởi tạo không được bỏ hẹn giờ"
        );

        // Chuỗi nhấp cũng còn: nhấp lần hai (cùng chỗ, chưa hết 500 ms) là lần nhấp thứ hai.
        click_inc(&mut app, &mut host);
        assert_eq!(app.click_count(), 2, "chuỗi nhấp không bị quên");
    }

    /// Ô nhập hay canvas (có vùng IME cục bộ) khoá `owner`, focus được bằng Tab.
    struct ImeOwner {
        canvas: bool,
    }

    impl Ui for ImeOwner {
        type Msg = ();
        fn update(&mut self, _: ()) {}
        fn view(&self) -> Element<()> {
            let owner = if self.canvas {
                Element::canvas(
                    crate::widgets::canvas::Canvas::new(|_| DisplayList::new())
                        .on_event(|_| None)
                        .ime_cursor_area(Rect::new(Point::new(3.0, 4.0), Size::new(1.0, 10.0))),
                )
                .width(crate::layouts::Length::Fixed(120.0))
                .height(crate::layouts::Length::Fixed(40.0))
            } else {
                Element::text_input(crate::widgets::text_input::TextInput::new("abc", |_| ()))
            };
            Element::column(vec![owner.with_key("owner")])
        }
    }

    /// Một sự kiện rồi một khung.
    fn framed<A: Ui<Msg = ()>>(app: &mut UiApp<A>, host: &mut FakeHost, event: PlatformEvent) {
        app.handle(event, host);
        app.handle(PlatformEvent::RedrawRequested, host);
    }

    /// Codex u8b-r6 #3: chạy lại trên engine mới với cùng ô (hay canvas) đang focus, cùng toạ độ: host mới nhận vùng IME
    /// của lượt mình dù hình chữ nhật trùng vùng host cũ đã nhận; hình con trỏ (cùng loại trạng thái "đã gửi cho host")
    /// cũng vậy.
    #[test]
    fn a_rerun_reports_the_same_ime_area_and_cursor_to_the_new_host() {
        use crate::engine::input::{Key, Modifiers, NamedKey};
        for canvas in [false, true] {
            let mut app = UiApp::new(ImeOwner { canvas }).with_draw(false);
            let mut old = FakeHost::new();
            let resized = || PlatformEvent::Resized {
                size: Size::new(200.0, 100.0),
                scale_factor: 1.0,
            };
            framed(&mut app, &mut old, resized());
            for state in [ButtonState::Pressed, ButtonState::Released] {
                let tab = PlatformEvent::key(
                    Key::Named(NamedKey::Tab),
                    state,
                    false,
                    Modifiers::default(),
                );
                framed(&mut app, &mut old, tab);
            }
            let owner = crate::id::WidgetId::from_keys(["owner"]);
            assert_eq!(app.runtime().focused(), Some(&owner), "canvas {canvas}");
            let rect = app.layout().get(&owner).expect("có trong layout").rect;
            let inside = Point::new(rect.origin.x + 5.0, rect.origin.y + 5.0);
            framed(
                &mut app,
                &mut old,
                PlatformEvent::PointerMoved { position: inside },
            );
            let area = old.ime_area().expect("host cũ nhận vùng IME");
            let cursor = old.cursor();
            assert_eq!(
                cursor,
                if canvas {
                    CursorIcon::Default
                } else {
                    CursorIcon::Text
                }
            );

            app.begin_rerun();
            let mut new = FakeHost::new();
            framed(&mut app, &mut new, resized());
            framed(
                &mut app,
                &mut new,
                PlatformEvent::PointerMoved { position: inside },
            );
            assert_eq!(
                new.ime_area(),
                Some(area),
                "canvas {canvas}: host mới nhận vùng IME"
            );
            assert_eq!(
                new.cursor(),
                cursor,
                "canvas {canvas}: host mới nhận hình con trỏ"
            );
        }
    }

    #[test]
    fn ui_error_display_and_source_are_set() {
        let err: UiError = LayoutError::InvalidViewport(Size::new(f32::NAN, 0.0)).into();
        assert!(err.to_string().contains("layout"));
        assert!(std::error::Error::source(&err).is_some());
    }
}
