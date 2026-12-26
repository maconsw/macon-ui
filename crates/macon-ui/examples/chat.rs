//! Ví dụ cho U-RICH-TEXT: một cuộc trò chuyện mà chữ trong câu trả lời chọn và chép được.
//!
//! Chạy: `cargo run -p macon-ui --example chat`. Kéo để chọn; nhấp đúp chọn từ, nhấp ba lần chọn đoạn; Shift+nhấp nối tới con trỏ;
//! Ctrl+A chọn hết, Ctrl+C chép. Nhấp phải mở menu. Nút "Viết tiếp" thêm chữ vào câu trả lời cuối: vùng chọn vẫn còn.

use macon_ui::app::UiCx;
use macon_ui::components::{Element, SurfaceRole};
use macon_ui::engine::geometry::{Point, Size};
use macon_ui::engine::platform::WindowConfig;
use macon_ui::id::{Key, WidgetId};
use macon_ui::layouts::{Insets, Length};
use macon_ui::runtime::Ui;
use macon_ui::widgets::menu::{Menu, MenuItem};
use macon_ui::widgets::popup::Anchor;
use macon_ui::widgets::rich_text::{RichText, TextRun};

/// Thông điệp của ví dụ.
#[derive(Debug, Clone, PartialEq)]
enum Msg {
    /// Nhấp phải trên tin thứ mấy.
    Menu(usize, Point),
    Close,
    Copy(usize),
    SelectAll(usize),
    /// Thêm một câu vào tin cuối.
    More,
}

struct Chat {
    menu: Option<(usize, Point)>,
    /// Số câu đã thêm vào tin cuối.
    more: usize,
}

/// `WidgetId` của tin thứ `at`.
fn message(at: usize) -> WidgetId {
    WidgetId::from_keys(["page", "chat"]).keyed_child(Key::new(at.to_string()))
}

impl Chat {
    fn texts(&self) -> Vec<Vec<TextRun>> {
        let mut last = vec![
            TextRun::new("Hai bước:\n1. Sửa "),
            TextRun::new("Cargo.toml").code(),
            TextRun::new(" (phần "),
            TextRun::new("[dependencies]").code(),
            TextRun::new(").\n2. Chạy "),
            TextRun::new("cargo update").code(),
            TextRun::new(". "),
            TextRun::new("Nhớ chạy lại test.").bold(),
        ];
        for _ in 0..self.more {
            last.push(TextRun::new(" Thêm một câu "));
            last.push(TextRun::new("đang được viết.").italic());
        }
        vec![
            vec![TextRun::new("Làm sao để nâng phiên bản một thư viện?")],
            last,
        ]
    }
}

impl Ui for Chat {
    type Msg = Msg;

    fn update(&mut self, _: Msg) {}

    fn on_message(&mut self, msg: Msg, cx: &mut UiCx<'_>) {
        self.menu = None;
        match msg {
            Msg::Menu(at, point) => self.menu = Some((at, point)),
            Msg::Close => {}
            Msg::Copy(at) => {
                if let Some(text) = cx.selected_text(&message(at)) {
                    // Clipboard có thể không dùng được: ví dụ không có gì để làm thêm.
                    let _ = cx.set_clipboard_text(text);
                }
            }
            Msg::SelectAll(at) => {
                cx.select_all_text(&message(at));
            }
            Msg::More => self.more += 1,
        }
    }

    fn view(&self) -> Element<Msg> {
        let messages = self.texts().into_iter().enumerate().map(|(at, runs)| {
            Element::rich_text(RichText::new(runs))
                .surface(SurfaceRole::SurfaceVariant)
                .radius(8.0)
                .padding(Insets::all(12.0))
                .on_context_menu(move |point| Msg::Menu(at, point))
                .with_key(at.to_string())
        });
        let page = Element::column(vec![
            Element::scroll_view(messages.collect())
                .gap(12.0)
                .fill()
                .with_key("chat"),
            Element::button("Viết tiếp", Msg::More).width(Length::Hug),
        ])
        .gap(12.0)
        .padding(Insets::all(16.0))
        .fill()
        .with_key("page");
        let mut layers = vec![page];
        if let Some((at, point)) = self.menu {
            let menu = Menu::new(Anchor::Point(point), Msg::Close)
                .item(MenuItem::new("copy", "Sao chép", Msg::Copy(at)))
                .item(MenuItem::new("all", "Chọn tất cả", Msg::SelectAll(at)));
            layers.push(Element::menu(menu).with_key("menu"));
        }
        Element::stack(layers)
    }
}

fn main() -> Result<(), macon_ui::engine::Error> {
    macon_ui::app::run(
        WindowConfig::new("Macon UI: chat", Size::new(480.0, 420.0)),
        Chat {
            menu: None,
            more: 0,
        },
    )
}
