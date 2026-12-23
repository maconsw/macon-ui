//! Ví dụ cho U-CHECKBOX: bảng cài đặt bật/tắt, có ô "Tất cả" ba trạng thái và một mục bị vô hiệu theo mục khác.
//!
//! Chạy: `cargo run -p macon-ui --example checkbox`. Nhấp ô hoặc nhãn; Tab để chuyển mục, Space để bật/tắt.

use macon_ui::components::Element;
use macon_ui::engine::geometry::Size;
use macon_ui::engine::platform::WindowConfig;
use macon_ui::layouts::{Align, Insets};
use macon_ui::runtime::Ui;
use macon_ui::widgets::checkbox::{CheckState, Checkbox};

/// Thông điệp của ví dụ.
#[derive(Debug, Clone, PartialEq)]
enum Msg {
    /// Đảo một mục.
    Toggle(usize),
    /// Đảo ô "Tất cả".
    ToggleAll,
}

const OPTIONS: [&str; 3] = ["Tự lưu", "Kiểm tra chính tả", "Gửi báo cáo lỗi"];

/// App giữ trạng thái của từng mục.
struct Settings {
    on: [bool; OPTIONS.len()],
}

impl Settings {
    fn all(&self) -> CheckState {
        match self.on.iter().filter(|on| **on).count() {
            0 => CheckState::Unchecked,
            n if n == OPTIONS.len() => CheckState::Checked,
            _ => CheckState::Mixed,
        }
    }
}

impl Ui for Settings {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Toggle(i) => self.on[i] = !self.on[i],
            // Đang chọn một phần thì chọn hết.
            Msg::ToggleAll => self.on = [self.all() != CheckState::Checked; OPTIONS.len()],
        }
    }

    fn view(&self) -> Element<Msg> {
        let all = Checkbox::new("Tất cả", self.all(), Msg::ToggleAll);
        let options = OPTIONS.iter().zip(self.on).enumerate();
        let options = options.map(|(i, (label, on))| {
            Element::checkbox(Checkbox::new(*label, on, Msg::Toggle(i))).with_key(*label)
        });
        let summary = format!("Đang bật: {}", self.on.iter().filter(|on| **on).count());
        Element::panel(vec![
            Element::checkbox(all).with_key("all"),
            Element::column(options.collect())
                .align(Align::Start)
                .padding(Insets::new(24.0, 0.0, 0.0, 0.0)),
            Element::checkbox(Checkbox::new("Không đổi được", true, Msg::ToggleAll))
                .with_key("locked")
                .disabled(true),
            Element::label(summary),
        ])
        .align(Align::Start)
        .gap(4.0)
        .padding(Insets::all(16.0))
    }
}

fn main() -> Result<(), macon_ui::engine::Error> {
    macon_ui::app::run(
        WindowConfig::new("Macon UI: checkbox", Size::new(360.0, 280.0)),
        Settings {
            on: [true, false, true],
        },
    )
}
