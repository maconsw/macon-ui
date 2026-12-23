//! Cổng ra môi trường chạy: [`UiHost`] (đo chữ, hẹn giờ, vẽ, con trỏ, IME, clipboard) cùng hai trait đo chữ nó cần
//! ([`TextMeasure`], [`CaretMetrics`]), và cài đặt cho `Context`, `TextSystem` của engine. Module lá: chỉ phụ thuộc engine.
//!
//! Đường dẫn công khai giữ ở nơi re-export: `macon_ui::app::UiHost`, `macon_ui::layouts::TextMeasure`,
//! `macon_ui::widgets::text_input::CaretMetrics`.

use std::time::Duration;

use crate::engine::Error;
use crate::engine::clipboard::ClipboardError;
use crate::engine::display_list::DisplayList;
use crate::engine::geometry::{Rect, Size};
use crate::engine::graphics::image::DecodedImage;
use crate::engine::graphics::texture::{TextureHandle, TextureInfo};
use crate::engine::input::CursorIcon;
use crate::engine::platform::{Context, RedrawMode, WindowCommand};
use crate::engine::scheduler::{Proxy, TimerId};
use crate::engine::text::{TextStyle, TextSystem};

/// Experimental: Đo kích thước (dp) của chữ. Layout chỉ phụ thuộc trait này để test được không cần
/// font: bản thật bọc `TextSystem::measure`/`Context::measure_text` của engine, bản test dùng
/// [`FixedAdvanceMeasure`](crate::layouts::FixedAdvanceMeasure).
pub trait TextMeasure {
    /// Kích thước của `text` khi dàn theo `style` (theo `style.max_width` nếu có).
    fn measure(&mut self, text: &str, style: &TextStyle) -> Size;
}

/// Experimental: Hình học của con trỏ trên một dòng chữ, toạ độ **cục bộ** (gốc ở đầu dòng, `x` tăng sang phải).
///
/// Một phương thức: hoành độ tại **mọi** ranh giới grapheme của một chuỗi, tính một lần cho cả chuỗi (cài đặt nên dựng
/// **một** bố cục chữ rồi đọc vị trí con trỏ từ đó). `UiApp` gọi nó khi chữ đã vẽ của một ô đổi (không gọi mỗi khung,
/// không gọi khi hit-test) và giữ kết quả thành bảng; hit-test chuột, vị trí con trỏ, vùng chọn và gạch chân preedit đều
/// tra bảng đó.
pub trait CaretMetrics {
    /// Experimental: Hoành độ của con trỏ đứng trước từng byte của `stops`, cùng thứ tự. `stops` là **mọi** ranh giới
    /// grapheme của `text`, tăng dần, gồm 0 và `text.len()` (nơi gọi dựng). Kết quả nên không giảm (chữ trái sang phải;
    /// chữ hai chiều chưa hỗ trợ); nơi gọi làm sạch nó: thiếu phần tử thì lấy giá trị cuối, giá trị không hữu hạn thì lấy
    /// giá trị trước (0 ở đầu), giá trị nhỏ hơn giá trị trước (kể cả âm ở đầu) được nâng lên bằng nó. Cài đặt nên không
    /// panic khi `stops` sai (gọi trực tiếp); [`MeasureCaret`](crate::widgets::text_input::MeasureCaret) khi đó trả `Vec` rỗng.
    fn caret_positions(&mut self, text: &str, style: &TextStyle, stops: &[usize]) -> Vec<f32>;
}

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
    ///
    /// Hợp đồng mà `UiApp` dựa vào (như `Context` của engine được ghim): `TimerId` không tái dùng trong một host, và với
    /// hẹn **báo** do chính host này cấp, chưa từng huỷ, `false` nghĩa là hẹn đã bắn và `PlatformEvent::Timer(id)` của nó
    /// **sẽ** được giao đúng một lần (trừ khi vòng lặp kết thúc trước). Engine lấy cả lô hẹn đến hạn khỏi hàng đợi rồi mới
    /// giao từng `Timer`, nên huỷ một hẹn cùng lô trong lúc xử lý sự kiện trước nó trả `false`. `UiApp` nhớ hẹn nội bộ đã
    /// huỷ mà không được xác nhận tới khi sự kiện đó tới, để tiêu thụ nó (không tới app).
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
    /// Thế hệ chữ của host (`Context::text_generation` của engine): giá trị **không trong suốt**, chỉ để so bằng/khác
    /// với lần đọc trước của cùng một host; đổi nghĩa là font hoặc họ generic đã đổi. `UiApp` đọc nó một lần mỗi sự
    /// kiện ([`UiApp::handle`](crate::app::UiApp::handle)) và đưa vào khoá của canvas (K6, [`PaintInput::text_generation`](crate::paint::PaintInput::text_generation)). Mặc định 0 (host
    /// không đổi được font). Host mà kết quả đo chữ hay đo con trỏ ([`UiHost::measure_text`], [`UiHost::caret_metrics`])
    /// có thể đổi cho cùng chuỗi và kiểu chữ **phải** đổi giá trị này khi đó: `UiApp` chỉ đo lại theo nó (bảng vị trí con
    /// trỏ của ô nhập được dùng lại khi chữ, kiểu chữ và thế hệ chữ không đổi). `FakeHost` tăng nó mỗi lần đổi bản đo.
    fn text_generation(&self) -> u64 {
        0
    }
    /// Đo vị trí con trỏ của ô nhập văn bản ([`TextInput`](crate::widgets::text_input::TextInput)) bằng bố cục chữ riêng
    /// của host (một bố cục mỗi chuỗi, đọc vị trí con trỏ tại mọi ranh giới grapheme). Mặc định `None`: `UiApp` đo theo
    /// đoạn như [`MeasureCaret`](crate::widgets::text_input::MeasureCaret) trên [`UiHost::measure_text`], có nhớ bề rộng
    /// đoạn đã đo. `Context` của engine được ghim dùng mặc định (`Context` chưa có API bố cục chữ). Kết quả được dùng lại
    /// giữa các khung khi chữ, kiểu chữ và [`UiHost::text_generation`] không đổi: đổi bản đo thì đổi cả thế hệ chữ.
    fn caret_metrics(&mut self) -> Option<&mut dyn CaretMetrics> {
        None
    }
    /// Ghi `text` vào clipboard (`Context::set_clipboard_text` của engine). Mặc định `Err(ClipboardError::Unavailable)`:
    /// host không có clipboard, nên `Ctrl+X` của ô nhập không xoá gì.
    ///
    /// `Ok` chỉ nghĩa là host **nhận** lệnh. `Context` của engine được ghim áp lệnh sau sự kiện, bỏ nó mà vẫn trả `Ok` khi
    /// cửa sổ không focus, và không báo lỗi ghi của hệ điều hành. Vì vậy `Ctrl+X` không xoá vùng chọn khi nhận `Ok`: `UiApp`
    /// xin đọc lại ([`UiHost::request_clipboard_text`]) **trong cùng sự kiện** và chỉ xoá khi câu trả lời khớp từng byte với
    /// chuỗi đã ghi. Host tự cài phải cài **cả hai** phương thức như `Context`: lệnh ghi được áp trước lệnh đọc của cùng sự
    /// kiện. Đọc lại xác nhận nội dung clipboard **tại lúc đọc**, không xác nhận chính lần ghi: khớp nghĩa là clipboard đang
    /// chứa đúng chuỗi đã ghi (do lần ghi này, hay vì nó vốn đã chứa chuỗi đó khi lần ghi bị bỏ), nên xoá không mất chữ. Host
    /// ghi được mà không bao giờ trả lời lần đọc thì cắt không bao giờ xoá (chỉ là chép). Lỗi đồng bộ duy nhất của `Context`: `TooLarge` (quá `MAX_CLIPBOARD_TEXT_BYTES`). Cài đặt
    /// không được log `text`.
    fn set_clipboard_text(&mut self, text: String) -> Result<(), ClipboardError> {
        let _ = text;
        Err(ClipboardError::Unavailable)
    }
    /// Xin đọc clipboard (`Context::request_clipboard_text` của engine): câu trả lời tới bằng
    /// `PlatformEvent::ClipboardText` ngay sau sự kiện hiện tại. Mặc định không làm gì (không có câu trả lời): ô nhập không
    /// dán được, và cắt không bao giờ xoá.
    ///
    /// Hợp đồng mà `UiApp` dựa vào (câu trả lời không mang mã yêu cầu), như `Context`: mỗi sự kiện có xin nhận **đúng một**
    /// câu trả lời dù xin nhiều lần, và câu đó tới **ngay sau** sự kiện đã xin, trước mọi sự kiện đầu vào, hẹn giờ, đổi focus
    /// hay IME kế tiếp; xin trong lúc xử lý `ClipboardText` thì bị bỏ, không trả lời. Một sự kiện là một lời gọi
    /// `UiApp::handle` cùng các `UiApp::post` với `EventScope` mà `handle` đó trả: với `Context` là một `App::event` (`App`
    /// tự cài quanh `UiApp` gọi `handle` rồi `post` trong cùng `App::event`; engine gộp các lần xin của nó). Lần xin trong
    /// `post` với scope cũ vẫn tới host nhưng `UiApp` không chờ câu trả lời của nó. Câu trả lời được tính
    /// sau mọi lệnh của sự kiện (lệnh ghi của `handle` và của `post` áp trước lệnh đọc). Câu trả lời tới **sau** một sự kiện
    /// khác là muộn: `UiApp` bỏ nó (không dán, cắt không xoá, không tới app); `UiApp` không hỗ trợ host trả lời muộn.
    /// `UiApp` coi các câu muộn còn nợ (của lần xin đã hết hạn mà chưa có câu) là tới trước, theo thứ tự xin; host **bỏ qua**
    /// một lần xin (không bao giờ trả lời nó) mà vẫn trả lời các lần sau thì mọi câu sau bị coi là muộn và bị bỏ, tới khi
    /// đổi host (an toàn: không mất chữ).
    fn request_clipboard_text(&mut self) {}
    /// Bật hay tắt IME cho cửa sổ (`Context::set_ime_allowed` của engine). `UiApp` tắt nó khi một phiên soạn của ô nhập bị
    /// ngắt (đổi focus, nhấp chuột, ô bị gỡ) để hệ điều hành bỏ phiên đó, rồi bật lại ở sự kiện **kế tiếp**: engine gộp
    /// các lệnh của một sự kiện (lần gọi cuối thắng), nên tắt rồi bật trong cùng sự kiện không có tác dụng. Mặc định không
    /// làm gì: phiên soạn của hệ điều hành có thể sống tiếp ở ô mới.
    fn set_ime_allowed(&mut self, allowed: bool) {
        let _ = allowed;
    }
    /// Experimental: Gửi một lệnh cửa sổ (kéo, thu nhỏ, phóng to, mở menu) như `Context::window_command` của engine: áp
    /// sau sự kiện hiện tại, lần gọi cuối trong một sự kiện thắng. Mặc định không làm gì (host không có cửa sổ).
    fn window_command(&mut self, command: WindowCommand) {
        let _ = command;
    }
    /// Experimental: Tạo texture từ `image` như `Context::create_texture` của engine: có hiệu lực ngay, kết quả GPU tới sau
    /// bằng `PlatformEvent::TextureStatus`. Mặc định `Err(Error::Device(..))`: host không có bộ vẽ.
    fn create_texture(&mut self, image: &DecodedImage) -> Result<TextureHandle, Error> {
        let _ = image;
        Err(no_textures())
    }
    /// Experimental: Thay vùng cỡ `image` tại `origin` (pixel) của `texture` (`Context::update_texture` của engine). Mặc định
    /// `Err(Error::Device(..))`.
    fn update_texture(
        &mut self,
        texture: TextureHandle,
        origin: (u32, u32),
        image: &DecodedImage,
    ) -> Result<(), Error> {
        let _ = (texture, origin, image);
        Err(no_textures())
    }
    /// Experimental: Huỷ `texture` (`Context::destroy_texture` của engine). Mặc định `Err(Error::Device(..))`.
    fn destroy_texture(&mut self, texture: TextureHandle) -> Result<(), Error> {
        let _ = texture;
        Err(no_textures())
    }
    /// Experimental: Cỡ, byte và trạng thái của `texture` (`Context::texture_info` của engine). Mặc định
    /// `Err(Error::Device(..))`.
    fn texture_info(&self, texture: TextureHandle) -> Result<TextureInfo, Error> {
        let _ = texture;
        Err(no_textures())
    }
    /// Experimental: Cạnh lớn nhất (pixel) của một texture; `None` khi chưa có bộ vẽ (mặc định).
    fn max_texture_dimension(&self) -> Option<u32> {
        None
    }
}

/// Lỗi của các hàm texture mặc định của [`UiHost`].
fn no_textures() -> Error {
    Error::Device("this UI host has no GPU renderer".into())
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
    fn text_generation(&self) -> u64 {
        Context::text_generation(self)
    }
    fn set_clipboard_text(&mut self, text: String) -> Result<(), ClipboardError> {
        Context::set_clipboard_text(self, text)
    }
    fn request_clipboard_text(&mut self) {
        Context::request_clipboard_text(self);
    }
    fn set_ime_allowed(&mut self, allowed: bool) {
        Context::set_ime_allowed(self, allowed);
    }
    fn window_command(&mut self, command: WindowCommand) {
        Context::window_command(self, command);
    }
    fn create_texture(&mut self, image: &DecodedImage) -> Result<TextureHandle, Error> {
        Context::create_texture(self, image)
    }
    fn update_texture(
        &mut self,
        texture: TextureHandle,
        origin: (u32, u32),
        image: &DecodedImage,
    ) -> Result<(), Error> {
        Context::update_texture(self, texture, origin, image)
    }
    fn destroy_texture(&mut self, texture: TextureHandle) -> Result<(), Error> {
        Context::destroy_texture(self, texture)
    }
    fn texture_info(&self, texture: TextureHandle) -> Result<TextureInfo, Error> {
        Context::texture_info(self, texture)
    }
    fn max_texture_dimension(&self) -> Option<u32> {
        Context::max_texture_dimension(self)
    }
}

impl TextMeasure for Context<'_> {
    fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
        self.measure_text(text, style)
    }
}

/// Cho phép truyền `&mut dyn UiHost` thẳng vào [`layout`](crate::layouts::layout), không cần biết host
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
