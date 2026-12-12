//! Cầu nối giữa lớp UI và vòng lặp của engine.
//!
//! [`UiHost`] gom mọi thứ UI cần từ môi trường chạy (đo chữ, hẹn giờ, vẽ, con trỏ, IME). Lý do tồn tại:
//! `Context` của engine **không dựng được** từ ngoài engine, nên logic UI nhận `&mut dyn UiHost` thay vì
//! `&mut Context`. Nhờ vậy layout, vẽ, sự kiện và focus đều test được bằng CPU với
//! [`FakeHost`](crate::testing::FakeHost), không cần font hay GPU.
//!
//! `UiApp` (cài `engine::platform::App`) do U5 thêm vào module này.

use std::time::Duration;

use crate::engine::Error;
use crate::engine::display_list::DisplayList;
use crate::engine::geometry::{Rect, Size};
use crate::engine::input::CursorIcon;
use crate::engine::platform::{Context, RedrawMode};
use crate::engine::scheduler::{Proxy, TimerId};
use crate::engine::text::{TextStyle, TextSystem};
use crate::layouts::TextMeasure;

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
