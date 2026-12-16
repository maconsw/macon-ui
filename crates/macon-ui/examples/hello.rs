//! Ví dụ tối thiểu cho vòng đời của U5: `view` → layout → present, hẹn giờ và `Harness`, trên cửa sổ thật.
//!
//! Chạy: `cargo run -p macon-ui --example hello`.
//!
//! `view()` dưới đây dựng một panel có hai nhãn và một nút; [`paint`](macon_ui::paint::paint) vẽ cả ba theo
//! theme. Bấm nút (chuột, hoặc Enter/Space khi nút có focus) tăng số lần bấm hiện ở nhãn thứ hai. Ví dụ này còn
//! kiểm vòng lặp: đổi cỡ cửa sổ không giật, đứng yên không tốn CPU.

use macon_ui::app::run;
use macon_ui::components::Element;
use macon_ui::engine::geometry::Size;
use macon_ui::engine::platform::WindowConfig;
use macon_ui::layouts::Insets;
use macon_ui::runtime::Ui;
use macon_ui::themes::Theme;

/// Thông điệp của ví dụ.
#[derive(Debug, Clone, PartialEq)]
enum Msg {
    /// Nút được bấm.
    Pressed,
}

/// Trạng thái: số lần nút được bấm.
struct Hello {
    presses: u32,
}

impl Ui for Hello {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Pressed => self.presses += 1,
        }
    }

    fn view(&self) -> Element<Msg> {
        Element::panel(vec![
            Element::label("Xin chào Macon UI"),
            Element::label(format!("Số lần bấm: {}", self.presses)),
            Element::button("Bấm", Msg::Pressed).with_key("press"),
        ])
        .padding(Insets::all(16.0))
        .gap(8.0)
    }

    fn theme(&self) -> Theme {
        Theme::dark()
    }
}

fn main() -> Result<(), macon_ui::engine::Error> {
    run(
        WindowConfig::new("Macon UI: hello", Size::new(640.0, 360.0)),
        Hello { presses: 0 },
    )
}
