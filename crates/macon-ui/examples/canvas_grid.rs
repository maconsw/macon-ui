//! Ví dụ `Canvas`: lưới chữ đơn cách 80×24 giả (chỗ cắm của `term_view`), con trỏ nhấp nháy, phím in ra log.
//!
//! Chạy: `cargo run -p macon-ui --example canvas_grid`.
//!
//! Minh hoạ hợp đồng của painter (ADR 0017 QĐ-6.1): painter không chạy mỗi khung mà chỉ khi một đầu vào của nó đổi
//! (`paint_key`, hình học, `scale_factor`, theme, thế hệ chữ, focus/hover/nhấn của canvas, focus cửa sổ; bảng ở
//! `widgets::canvas`). Trạng thái của app chỉ tới painter qua `paint_key` (cách duy nhất app ép painter chạy lại), nên
//! nhấp nháy đi qua `paint_key = hash(generation, cursor_on)`, không qua đồng hồ trong painter. Hẹn giờ nhấp nháy là
//! `cx.set_timer_after`; ở `Timer` ví dụ lật `cursor_on` rồi `request_redraw`.
//!
//! Gõ phím: nhấp vào lưới (hoặc Tab) để canvas nhận focus; canvas giữ mọi phím điều hướng như terminal
//! (`KeyCapture::ALL`, thoát focus bằng `Ctrl+Shift+F6`). Ví dụ in **tên** mỗi `CanvasEvent` ra `stderr` (phím, chữ,
//! con trỏ, focus, `Resized`...), không in nội dung (chữ gõ, dán hay đang soạn bằng IME là dữ liệu của người dùng);
//! `CanvasEvent::Text` còn ghi ký tự vào lưới, vùng IME theo ô con trỏ.

use std::sync::Arc;
use std::time::Duration;

use macon_ui::app::{UiCx, run};
use macon_ui::components::{Element, KeyCapture, TextRole};
use macon_ui::engine::display_list::{DisplayList, RectPrimitive, TextPrimitive};
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::input::CursorIcon;
use macon_ui::engine::platform::{PlatformEvent, WindowConfig};
use macon_ui::layouts::{Insets, Length};
use macon_ui::runtime::{EventFlow, Ui};
use macon_ui::themes::Theme;
use macon_ui::widgets::canvas::{Canvas, CanvasEvent};

const COLS: usize = 80;
const ROWS: usize = 24;
const CELL_W: f32 = 8.0;
const CELL_H: f32 = 16.0;
const BLINK: Duration = Duration::from_millis(530);

/// Thông điệp: sự kiện canvas đã nhận.
#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Canvas(CanvasEvent),
}

struct GridApp {
    rows: Vec<String>,
    cursor: (usize, usize),
    /// Tăng mỗi khi nội dung lưới đổi.
    generation: u64,
    cursor_on: bool,
    armed: bool,
}

impl GridApp {
    fn new() -> Self {
        let mut rows = vec![String::new(); ROWS];
        rows[0] = "macon-ui canvas_grid: lưới 80x24, gõ để ghi vào lưới".to_owned();
        rows[1] = "0123456789".repeat(COLS / 10);
        Self {
            rows,
            cursor: (0, 3),
            generation: 0,
            cursor_on: true,
            armed: false,
        }
    }

    fn put(&mut self, text: &str) {
        for ch in text.chars().filter(|c| !c.is_control()) {
            let (col, row) = self.cursor;
            let line = &mut self.rows[row];
            let mut chars: Vec<char> = line.chars().collect();
            chars.resize(chars.len().max(col + 1), ' ');
            chars[col] = ch;
            *line = chars.into_iter().collect();
            self.cursor = if col + 1 >= COLS {
                (0, (row + 1).min(ROWS - 1))
            } else {
                (col + 1, row)
            };
            self.generation += 1;
        }
    }
}

/// Tên sự kiện để ghi log. Không dùng `{:?}`: `Text` và `ImePreedit` mang chữ người dùng gõ, dán hay đang soạn.
fn event_name(event: &CanvasEvent) -> &'static str {
    match event {
        CanvasEvent::PointerMoved { .. } => "PointerMoved",
        CanvasEvent::PointerButton { .. } => "PointerButton",
        CanvasEvent::PointerLeft => "PointerLeft",
        CanvasEvent::CaptureLost => "CaptureLost",
        CanvasEvent::Scroll { .. } => "Scroll",
        CanvasEvent::Key { .. } => "Key",
        CanvasEvent::Text(_) => "Text",
        CanvasEvent::ImePreedit { .. } => "ImePreedit",
        CanvasEvent::ImeEnabled => "ImeEnabled",
        CanvasEvent::ImeDisabled => "ImeDisabled",
        CanvasEvent::FocusGained => "FocusGained",
        CanvasEvent::FocusLost => "FocusLost",
        CanvasEvent::WindowFocus(_) => "WindowFocus",
        CanvasEvent::Resized { .. } => "Resized",
        _ => "CanvasEvent",
    }
}

impl Ui for GridApp {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        let Msg::Canvas(event) = msg;
        // Mọi sự kiện in tên ra log (không in nội dung); chỉ `Text` đổi lưới.
        eprintln!("{}", event_name(&event));
        if let CanvasEvent::Text(text) = event {
            self.put(&text);
        }
    }

    fn view(&self) -> Element<Msg> {
        // Painter là hàm thuần: chỉ đọc bản sao đã bắt ở đây.
        let rows = Arc::new(self.rows.clone());
        let (cursor, cursor_on) = (self.cursor, self.cursor_on);
        let canvas = Canvas::new(move |p| {
            let mut list = DisplayList::new();
            let style = p.theme.typography.style_for(TextRole::Mono);
            list.push_rect(RectPrimitive::new(p.rect, p.theme.colors.surface));
            for (i, line) in rows.iter().enumerate() {
                if line.is_empty() {
                    continue;
                }
                let origin = Point::new(p.rect.origin.x, p.rect.origin.y + i as f32 * CELL_H);
                list.push_text(TextPrimitive::new(
                    origin,
                    line.as_str(),
                    p.theme.colors.on_surface,
                    style,
                ));
            }
            if cursor_on {
                list.push_rect(RectPrimitive::new(
                    Rect::new(
                        Point::new(
                            p.rect.origin.x + cursor.0 as f32 * CELL_W,
                            p.rect.origin.y + cursor.1 as f32 * CELL_H,
                        ),
                        Size::new(CELL_W, CELL_H),
                    ),
                    p.theme.colors.focus_ring,
                ));
            }
            list
        })
        .on_event(|event| Some(Msg::Canvas(event)))
        .key_capture(KeyCapture::ALL)
        .cursor(CursorIcon::Text)
        .ime_cursor_area(Rect::new(
            Point::new(self.cursor.0 as f32 * CELL_W, self.cursor.1 as f32 * CELL_H),
            Size::new(CELL_W, CELL_H),
        ))
        .paint_key(self.generation * 2 + u64::from(self.cursor_on));
        Element::panel(vec![
            Element::canvas(canvas)
                .width(Length::Fixed(COLS as f32 * CELL_W))
                .height(Length::Fixed(ROWS as f32 * CELL_H)),
        ])
        .padding(Insets::all(8.0))
    }

    fn theme(&self) -> Theme {
        Theme::dark()
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
        match event {
            PlatformEvent::Resized { .. } if !self.armed => {
                self.armed = true;
                let _ = cx.set_timer_after(BLINK);
            }
            PlatformEvent::Timer(_) => {
                self.cursor_on = !self.cursor_on;
                cx.request_redraw();
                let _ = cx.set_timer_after(BLINK);
            }
            _ => {}
        }
        EventFlow::Continue
    }
}

fn main() -> Result<(), macon_ui::engine::Error> {
    run(
        WindowConfig::new("Macon UI: canvas_grid", Size::new(680.0, 420.0)),
        GridApp::new(),
    )
}
