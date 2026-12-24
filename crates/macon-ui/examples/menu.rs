//! Ví dụ cho U-POPUP: menu lệnh mở từ một nút hay bằng chuột phải, và một ô chọn màu.
//!
//! Chạy: `cargo run -p macon-ui --example menu`. Nhấp nút để mở; ↑/↓, Home/End để dời, Enter hay Space để chọn, Esc hay nhấp
//! ngoài để đóng. Nhấp phải vào chỗ bất kỳ (hoặc phím ContextMenu, Shift+F10 khi một nút đang focus) mở cùng menu tại chỗ đó. Dừng con trỏ trên nút "Sửa" để thấy chú thích. Thu nhỏ cửa sổ rồi mở lại để thấy menu lật, kẹp ở mép và cuộn.

use macon_ui::components::Element;
use macon_ui::engine::geometry::{Point, Size};
use macon_ui::engine::platform::WindowConfig;
use macon_ui::id::Key;
use macon_ui::layouts::{Align, Insets, Length};
use macon_ui::runtime::Ui;
use macon_ui::widgets::menu::{Menu, MenuItem};
use macon_ui::widgets::popup::Anchor;
use macon_ui::widgets::select::Select;

/// Thông điệp của ví dụ.
#[derive(Debug, Clone, PartialEq)]
enum Msg {
    /// Mở một lớp phủ.
    Open(Overlay),
    /// Đóng lớp phủ đang mở mà không chọn.
    Close,
    /// Chạy một lệnh của menu.
    Run(&'static str),
    /// Chọn màu.
    Pick(usize),
}

/// Lớp phủ đang mở.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Overlay {
    /// Menu "Sửa", cạnh nút của nó.
    Edit,
    /// Cùng menu, tại điểm nhấp phải.
    Context(Point),
    Colour,
}

const COLOURS: [&str; 5] = ["Đỏ", "Cam", "Vàng", "Xanh lá", "Xanh dương"];

/// App giữ lớp phủ đang mở và giá trị đã chọn.
struct Demo {
    open: Option<Overlay>,
    colour: Option<usize>,
    last: &'static str,
}

impl Demo {
    fn colours(&self) -> Select<Msg> {
        let select =
            Select::new("colour", Msg::Open(Overlay::Colour), Msg::Close).placeholder("Chọn màu");
        COLOURS.iter().enumerate().fold(select, |select, (i, c)| {
            select.option(MenuItem::new(*c, *c, Msg::Pick(i)).selected(self.colour == Some(i)))
        })
    }
}

fn edit_menu(anchor: Anchor) -> Menu<Msg> {
    let command = |label: &'static str| MenuItem::new(label, label, Msg::Run(label));
    Menu::new(anchor, Msg::Close)
        .item(command("Hoàn tác"))
        .item(command("Làm lại").enabled(false))
        .separator()
        .item(command("Cắt"))
        .item(command("Sao chép"))
        .item(command("Dán"))
        .separator()
        .item(command("Chọn tất cả"))
}

impl Ui for Demo {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        // Mọi thông điệp khác `Open` đều đóng lớp phủ.
        self.open = None;
        match msg {
            Msg::Open(overlay) => self.open = Some(overlay),
            Msg::Close => {}
            Msg::Run(command) => self.last = command,
            Msg::Pick(i) => self.colour = Some(i),
        }
    }

    fn view(&self) -> Element<Msg> {
        let colours = self.colours();
        let page = Element::column(vec![
            Element::button("Sửa", Msg::Open(Overlay::Edit))
                .with_key("edit")
                .tooltip("Các lệnh sửa; nhấp phải ở đâu cũng mở menu này"),
            colours.button().width(Length::Fixed(180.0)),
            Element::label(format!("Lệnh vừa chạy: {}", self.last)),
        ])
        .align(Align::Start)
        .gap(12.0)
        .padding(Insets::all(16.0))
        .fill()
        .on_context_menu(|at| Msg::Open(Overlay::Context(at)))
        .with_key("page");
        let mut layers = vec![page];
        // Lớp phủ là con cuối của `Stack` gốc.
        let edit = |anchor| Element::menu(edit_menu(anchor)).with_key("edit-menu");
        match self.open {
            Some(Overlay::Edit) => layers.push(edit(Anchor::Widget(Key::new("edit")))),
            Some(Overlay::Context(at)) => layers.push(edit(Anchor::Point(at))),
            Some(Overlay::Colour) => layers.push(colours.menu().with_key("colour-menu")),
            None => {}
        }
        Element::stack(layers)
    }
}

fn main() -> Result<(), macon_ui::engine::Error> {
    macon_ui::app::run(
        WindowConfig::new("Macon UI: menu", Size::new(420.0, 320.0)),
        Demo {
            open: None,
            colour: None,
            last: "chưa có",
        },
    )
}
