//! Ví dụ thanh tiêu đề tự vẽ (bản xem trước): cửa sổ không khung hệ điều hành, thanh dựng bằng `Row` và `Canvas`.
//!
//! Chạy: `cargo run -p macon-ui --example custom_header`.
//!
//! Kéo thanh để di chuyển cửa sổ, nhấp đúp để phóng to hay khôi phục, nhấp phải để mở menu hệ thống (nơi hệ điều hành
//! có); ba nút bên phải: thu nhỏ, phóng to, đóng. Kéo cạnh để đổi cỡ do engine tự lo, app không phải làm gì.
//!
//! App nhận thông điệp ở `Ui::on_message` (không phải `update`) vì cần `cx` để gọi `cx.window_command`.

use macon_ui::app::{UiCx, run};
use macon_ui::components::{Element, SurfaceRole, TextRole};
use macon_ui::engine::display_list::{DisplayList, RectPrimitive, TextPrimitive};
use macon_ui::engine::geometry::{Color, Point, Rect, Size};
use macon_ui::engine::input::{ButtonState, PointerButton};
use macon_ui::engine::platform::{PlatformEvent, WindowCommand, WindowConfig, WindowFrame};
use macon_ui::engine::text::TextStyle;
use macon_ui::layouts::{Insets, Length};
use macon_ui::runtime::{EventFlow, Ui};
use macon_ui::themes::Theme;
use macon_ui::widgets::canvas::{Canvas, CanvasEvent, CanvasPaint};

/// Chiều cao thanh (dp).
const BAR: f32 = 36.0;
/// Chiều rộng một nút cửa sổ (dp).
const BUTTON: f32 = 46.0;
/// Rê quá khoảng này (dp) mới kéo cửa sổ, để nhấp đúp không bị nuốt.
const DRAG_SLOP: f32 = 4.0;

/// Nút cửa sổ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowButton {
    /// Thu nhỏ.
    Minimize,
    /// Phóng to hoặc khôi phục.
    Maximize,
    /// Đóng.
    Close,
}

/// Thông điệp của ví dụ.
#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
    /// Sự kiện chuột trên vùng kéo của thanh.
    Bar(CanvasEvent),
    /// Một nút cửa sổ được bấm.
    Window(WindowButton),
    /// Nút trong nội dung app.
    Count,
}

/// App ví dụ.
#[derive(Debug, Default)]
pub struct HeaderApp {
    maximized: bool,
    /// Chỗ nhấn chuột trái trên thanh, chờ rê đủ xa để kéo.
    press: Option<Point>,
    /// Lần nhấn trước đã thành kéo cửa sổ: lần nhấn sau không tính là nhấp đúp.
    dragged: bool,
    count: u32,
}

impl HeaderApp {
    fn bar_event(&mut self, event: &CanvasEvent, cx: &mut UiCx<'_>) {
        match *event {
            CanvasEvent::PointerButton {
                button: PointerButton::Primary,
                state: ButtonState::Pressed,
                position,
                click_count,
                ..
            } => {
                let after_drag = std::mem::take(&mut self.dragged);
                if click_count == 2 && !after_drag {
                    self.press = None;
                    cx.window_command(WindowCommand::ToggleMaximize);
                } else {
                    self.press = Some(position);
                }
            }
            CanvasEvent::PointerMoved { position, .. } => {
                if let Some(start) = self.press
                    && ((position.x - start.x).abs() > DRAG_SLOP
                        || (position.y - start.y).abs() > DRAG_SLOP)
                {
                    self.press = None;
                    self.dragged = true;
                    cx.window_command(WindowCommand::Drag);
                }
            }
            // Vùng kéo bắt đầu ở góc trên-trái cửa sổ nên toạ độ cục bộ của nó cũng là toạ độ cửa sổ.
            CanvasEvent::PointerButton {
                button: PointerButton::Secondary,
                state: ButtonState::Released,
                position,
                ..
            } => cx.window_command(WindowCommand::show_menu(position)),
            CanvasEvent::PointerButton { .. } | CanvasEvent::CaptureLost => self.press = None,
            _ => {}
        }
    }

    fn header(&self) -> Element<Msg> {
        let pressed = self.press.is_some();
        let drag_area = Canvas::new(|p| {
            let mut list = DisplayList::new();
            list.push_rect(RectPrimitive::new(p.rect, p.theme.colors.surface_variant));
            let color = if p.window_focused {
                p.theme.colors.on_surface
            } else {
                p.theme.colors.text_secondary
            };
            list.push_text(TextPrimitive::new(
                Point::new(p.rect.origin.x + 12.0, p.rect.origin.y + 9.0),
                "Macon: thanh tiêu đề tự vẽ",
                color,
                p.theme.typography.style_for(TextRole::Body),
            ));
            list
        })
        .on_event(move |event| match event {
            // Chỉ quan tâm rê chuột khi đang nhấn: rê qua thanh không làm dựng lại giao diện.
            CanvasEvent::PointerMoved { .. } if !pressed => None,
            CanvasEvent::PointerMoved { .. }
            | CanvasEvent::PointerButton { .. }
            | CanvasEvent::CaptureLost => Some(Msg::Bar(event)),
            _ => None,
        })
        .focusable(false);
        Element::row(vec![
            Element::canvas(drag_area)
                .with_key("drag-area")
                .width(Length::Fill(1.0))
                .height(Length::Fixed(BAR)),
            window_button(WindowButton::Minimize, self.maximized),
            window_button(WindowButton::Maximize, self.maximized),
            window_button(WindowButton::Close, self.maximized),
        ])
        .width(Length::Fill(1.0))
        .height(Length::Fixed(BAR))
    }
}

/// Một nút cửa sổ: phát thông điệp khi nhả chuột trái trong nút.
fn window_button(button: WindowButton, maximized: bool) -> Element<Msg> {
    let canvas = Canvas::new(move |p| paint_button(p, button, maximized))
        .on_event(move |event| match event {
            CanvasEvent::PointerButton {
                button: PointerButton::Primary,
                state: ButtonState::Released,
                position,
                ..
            } if (0.0..BUTTON).contains(&position.x) && (0.0..BAR).contains(&position.y) => {
                Some(Msg::Window(button))
            }
            _ => None,
        })
        .focusable(false)
        .paint_key(u64::from(maximized));
    Element::canvas(canvas)
        .with_key(format!("{button:?}"))
        .width(Length::Fixed(BUTTON))
        .height(Length::Fixed(BAR))
}

/// Nền theo trạng thái rê và biểu tượng của nút, vẽ bằng hình chữ nhật (dấu đóng là chữ `×`).
fn paint_button(p: &CanvasPaint<'_>, button: WindowButton, maximized: bool) -> DisplayList {
    let colors = &p.theme.colors;
    let (background, color) = match (p.hovered, button) {
        (true, WindowButton::Close) => (colors.error, colors.on_error),
        (true, _) => (colors.surface, colors.on_surface),
        (false, _) => (colors.surface_variant, colors.on_surface),
    };
    let mut list = DisplayList::new();
    list.push_rect(RectPrimitive::new(p.rect, background));
    let x = p.rect.origin.x + (BUTTON - 10.0) / 2.0;
    let y = p.rect.origin.y + (BAR - 10.0) / 2.0;
    match button {
        WindowButton::Minimize => fill(&mut list, x, y + 5.0, 10.0, 1.0, color),
        WindowButton::Maximize if maximized => {
            outline(&mut list, x + 2.0, y, 8.0, color);
            fill(&mut list, x, y + 2.0, 8.0, 8.0, background);
            outline(&mut list, x, y + 2.0, 8.0, color);
        }
        WindowButton::Maximize => outline(&mut list, x, y, 10.0, color),
        WindowButton::Close => list.push_text(TextPrimitive::new(
            Point::new(x, y - 7.0),
            "\u{00D7}",
            color,
            TextStyle::new(18.0),
        )),
    }
    list
}

fn fill(list: &mut DisplayList, x: f32, y: f32, width: f32, height: f32, color: Color) {
    let rect = Rect::new(Point::new(x, y), Size::new(width, height));
    list.push_rect(RectPrimitive::new(rect, color));
}

/// Khung vuông nét 1 dp.
fn outline(list: &mut DisplayList, x: f32, y: f32, side: f32, color: Color) {
    fill(list, x, y, side, 1.0, color);
    fill(list, x, y + side - 1.0, side, 1.0, color);
    fill(list, x, y, 1.0, side, color);
    fill(list, x + side - 1.0, y, 1.0, side, color);
}

impl Ui for HeaderApp {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        if msg == Msg::Count {
            self.count += 1;
        }
    }

    fn on_message(&mut self, msg: Msg, cx: &mut UiCx<'_>) {
        match msg {
            Msg::Bar(event) => self.bar_event(&event, cx),
            Msg::Window(WindowButton::Minimize) => cx.window_command(WindowCommand::Minimize),
            Msg::Window(WindowButton::Maximize) => cx.window_command(WindowCommand::ToggleMaximize),
            // App cần hỏi "chưa lưu" thì hỏi ở đây và ở `PlatformEvent::CloseRequested`.
            Msg::Window(WindowButton::Close) => cx.exit(),
            other => self.update(other),
        }
    }

    fn view(&self) -> Element<Msg> {
        let body = Element::column(vec![
            Element::label("Nội dung app nằm dưới thanh tiêu đề."),
            Element::button(format!("Đã bấm {} lần", self.count), Msg::Count),
        ])
        .gap(12.0)
        .padding(Insets::all(16.0))
        .fill();
        Element::column(vec![self.header(), body])
            .surface(SurfaceRole::Background)
            .fill()
    }

    fn theme(&self) -> Theme {
        Theme::dark()
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
        if let PlatformEvent::MaximizedChanged(maximized) = event {
            self.maximized = *maximized;
            cx.request_redraw();
        }
        EventFlow::Continue
    }
}

fn main() -> Result<(), macon_ui::engine::Error> {
    run(
        WindowConfig::new("Macon UI: custom_header", Size::new(720.0, 420.0))
            .with_frame(WindowFrame::Custom),
        HeaderApp::default(),
    )
}
