//! Ví dụ cho U6: focus, focus lock và phím tắt cấp app, trên cửa sổ thật.
//!
//! Chạy: `cargo run -p macon-ui --example focus_demo`. Kết quả in ra cửa sổ dòng lệnh (khung giao diện còn
//! là bản giữ chỗ: việc vẽ widget và vòng focus thuộc U4, nên cửa sổ hiện mới chỉ có nền).
//!
//! Danh sách kiểm tay:
//! - bấm vào vùng cửa sổ chứa nút: in `thông điệp: ...`; Tab / Shift+Tab đổi focus giữa ba nút và "terminal"
//!   (hàng đầu là ba nút, vùng cố định bên dưới là "terminal");
//! - sau khi focus "terminal", Tab và Esc KHÔNG đổi focus mà tới app (in `terminal nhận phím`): widget giữ
//!   mọi phím điều hướng; `Ctrl+Shift+F6` là lối thoát (focus sang widget kế tiếp), `Ctrl+Shift+P` vẫn tới
//!   `on_key` (bảng lệnh) dù widget giữ mọi phím;
//! - nhấn giữ chuột trên một nút rồi kéo ra ngoài cửa sổ và thả: GHI LẠI engine có gửi lần nhả ở ngoài cửa
//!   sổ không (U2-result, câu 1). Không gửi thì lần nhấn kế tiếp tự huỷ capture cũ;
//! - cùng thao tác trên, nếu engine không gửi lần nhả: sau khi con trỏ rê lại vào nút, nút có thể trông như
//!   đang nhấn (`pressed`) dù không giữ chuột, cho tới lần nhấn kế tiếp hoặc khi cửa sổ mất focus. Spec chấp
//!   nhận lối thoát này; ghi lại có xảy ra không cùng câu trả lời ở trên;
//! - Tab tới một nút rồi bấm Space hoặc gõ chữ: nút kích hoạt đúng một lần (Space) và KHÔNG in `terminal
//!   nhận phím`/`terminal nhận chữ` (nút nuốt phím và chữ mà nó không xử lý); focus "terminal" rồi gõ chữ
//!   hoặc Space thì in ra, kèm đích là widget "terminal" (`UiCx::event_target`).

use macon_ui::app::{UiCx, run};
use macon_ui::components::{Element, KeyCapture};
use macon_ui::engine::geometry::Size;
use macon_ui::engine::input::Key;
use macon_ui::engine::platform::{PlatformEvent, WindowConfig};
use macon_ui::layouts::{Insets, Length};
use macon_ui::runtime::{EventFlow, KeyPress, Ui};
use macon_ui::shortcuts::KeyChord;
use macon_ui::themes::Theme;

/// Thông điệp của ví dụ.
#[derive(Debug, Clone, PartialEq)]
enum Msg {
    /// Một trong ba nút được bấm (hoặc Enter/Space khi đang focus).
    Pressed(&'static str),
}

/// Trạng thái: hợp phím của "bảng lệnh".
struct FocusDemo {
    palette: KeyChord,
}

impl Ui for FocusDemo {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        println!("thông điệp: {msg:?}");
    }

    fn view(&self) -> Element<Msg> {
        let buttons = ["Một", "Hai", "Ba"]
            .into_iter()
            .map(|name| Element::button(name, Msg::Pressed(name)).with_key(name))
            .collect();
        Element::column(vec![
            Element::row(buttons).gap(8.0),
            // Giống canvas terminal: focus được và giữ mọi phím điều hướng.
            Element::panel(vec![])
                .with_key("terminal")
                .width(Length::Fixed(300.0))
                .height(Length::Fixed(120.0))
                .focusable(true)
                .key_capture(KeyCapture::ALL),
        ])
        .padding(Insets::all(16.0))
        .gap(8.0)
    }

    fn theme(&self) -> Theme {
        Theme::dark()
    }

    fn on_key(&mut self, key: &KeyPress, _cx: &mut UiCx<'_>) -> EventFlow {
        if self.palette.matches(&key.key, key.modifiers) {
            println!("phím tắt cấp app: bảng lệnh ({})", self.palette.label());
            return EventFlow::Handled;
        }
        EventFlow::Continue
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
        match event {
            PlatformEvent::Key {
                key: Key::Named(named),
                state,
                ..
            } => println!(
                "terminal nhận phím: {named:?} ({state:?}), đích {:?}",
                cx.event_target()
            ),
            PlatformEvent::TextInput(text) => {
                println!("terminal nhận chữ: {text:?}, đích {:?}", cx.event_target());
            }
            _ => {}
        }
        EventFlow::Continue
    }
}

fn main() -> Result<(), macon_ui::engine::Error> {
    let palette = KeyChord::parse("Ctrl+Shift+P").expect("hợp phím hợp lệ");
    run(
        WindowConfig::new("Macon UI: focus_demo", Size::new(640.0, 360.0)),
        FocusDemo { palette },
    )
}
