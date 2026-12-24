//! Kết thúc phiên soạn của IME khi ô nhập đang soạn bị ngắt giữa chừng (đổi focus, nhấp chuột, ô bị gỡ,
//! ô chuyển sang che chữ; ui#66).
//!
//! Hệ điều hành không biết focus của UI đổi: phiên soạn của nó sống tiếp và chữ của phiên cũ đi vào ô mới. Vì vậy, sau khi
//! chữ dở đã được chốt vào ô đang soạn, [`Composition::interrupt`] tắt IME của cửa sổ ở sự kiện này và
//! [`Composition::begin_event`] bật lại ở sự kiện kế (engine gộp các lệnh của một sự kiện). Hệ điều hành có thể vẫn gửi
//! nốt phần cuối của phiên đó (preedit rỗng, chữ chốt, `ImeDisabled`): [`Composition::swallows`] bỏ phần chữ, vì nó đã
//! được chốt rồi.

use crate::engine::input::ButtonState;
use crate::engine::platform::PlatformEvent;
use crate::host::UiHost;

/// Trạng thái kết thúc phiên soạn của `UiApp`.
#[derive(Debug, Default)]
pub(super) struct Composition {
    /// IME đã bị tắt ở sự kiện trước: bật lại ở đầu sự kiện kế.
    reopen: bool,
    /// Phiên vừa bị ngắt có thể còn sự kiện muộn. Hết khi phiên kết thúc (`ImeDisabled`), phiên mới mở (`ImeEnabled`), chữ
    /// chốt muộn đã tới, hay người dùng nhấn phím.
    closing: bool,
    /// Ô che chữ đang focus: IME bị giữ tắt ([`Composition::sync_masked`]).
    masked: bool,
}

impl Composition {
    /// Đầu mỗi sự kiện, trước mọi xử lý.
    pub(super) fn begin_event(&mut self, event: &PlatformEvent, host: &mut dyn UiHost) {
        if std::mem::take(&mut self.reopen) && !self.masked {
            host.set_ime_allowed(true);
        }
        if let PlatformEvent::Key {
            state: ButtonState::Pressed,
            ..
        } = event
        {
            self.closing = false;
        }
    }

    /// Phiên đang mở bị ngắt: tắt IME để hệ điều hành bỏ nó, xin một khung để chắc chắn có sự kiện kế bật lại.
    pub(super) fn interrupt(&mut self, host: &mut dyn UiHost) {
        host.set_ime_allowed(false);
        host.request_redraw();
        self.reopen = true;
        self.closing = true;
    }

    /// IME đang bị giữ tắt vì ô che chữ có focus (theo lần [`Composition::sync_masked`] gần nhất).
    pub(super) fn is_masked(&self) -> bool {
        self.masked
    }

    /// Cuối mỗi `handle`/`post`: IME tắt khi ô đang focus che chữ (cửa sổ ứng viên hiện chữ thật), bật lại khi không còn.
    /// Chỉ gọi host khi đổi. Vừa ngắt một phiên ở sự kiện này thì không bật ngay (engine gộp lệnh, lần cuối thắng):
    /// [`Composition::begin_event`] bật ở sự kiện kế.
    pub(super) fn sync_masked(&mut self, masked: bool, host: &mut dyn UiHost) {
        if self.masked == masked {
            return;
        }
        self.masked = masked;
        if masked || !self.reopen {
            host.set_ime_allowed(!masked);
        }
    }

    /// `event` là chữ muộn của phiên đã bị ngắt, phải bỏ. `typed`: chữ này thuộc một lần nhấn phím, không phải của IME.
    pub(super) fn swallows(&mut self, event: &PlatformEvent, typed: bool) -> bool {
        if !self.closing {
            return false;
        }
        match event {
            PlatformEvent::ImePreedit { .. } => true,
            PlatformEvent::TextInput(_) if !typed => {
                self.closing = false;
                true
            }
            PlatformEvent::ImeEnabled | PlatformEvent::ImeDisabled => {
                self.closing = false;
                false
            }
            _ => false,
        }
    }
}
