//! Test của ví dụ `custom_header`: thao tác chuột trên thanh tiêu đề tự vẽ ra đúng lệnh cửa sổ. Không mở cửa sổ.

use std::time::Duration;

use macon_ui::app::{UiApp, UiHost};
use macon_ui::engine::Error;
use macon_ui::engine::display_list::{DisplayList, Primitive};
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::input::{ButtonState, CursorIcon, PointerButton};
use macon_ui::engine::platform::{PlatformEvent, RedrawMode, WindowCommand};
use macon_ui::engine::scheduler::{Proxy, TimerId};
use macon_ui::engine::text::{FontWeight, TextStyle};
use macon_ui::id::WidgetId;
use macon_ui::testing::FakeHost;

#[allow(dead_code)]
#[path = "../examples/custom_header.rs"]
mod example;

/// Tâm nút đóng (cửa sổ rộng 720 dp).
const CLOSE: (f32, f32) = (720.0 - 0.5 * 46.0, 18.0);

/// `FakeHost` ghi thêm lệnh cửa sổ.
#[derive(Default)]
struct WindowHost {
    inner: FakeHost,
    commands: Vec<WindowCommand>,
}

impl UiHost for WindowHost {
    fn measure_text(&mut self, text: &str, style: &TextStyle) -> Size {
        self.inner.measure_text(text, style)
    }
    fn request_redraw(&mut self) {
        self.inner.request_redraw();
    }
    fn request_redraw_after(&mut self, delay: Duration) -> Result<TimerId, Error> {
        self.inner.request_redraw_after(delay)
    }
    fn set_timer_after(&mut self, delay: Duration) -> Result<TimerId, Error> {
        self.inner.set_timer_after(delay)
    }
    fn cancel_timer(&mut self, id: TimerId) -> bool {
        self.inner.cancel_timer(id)
    }
    fn set_redraw_mode(&mut self, mode: RedrawMode) {
        self.inner.set_redraw_mode(mode);
    }
    fn draw(&mut self, list: DisplayList) {
        self.inner.draw(list);
    }
    fn set_cursor(&mut self, icon: CursorIcon) {
        self.inner.set_cursor(icon);
    }
    fn set_ime_cursor_area(&mut self, area: Rect) -> Result<(), Error> {
        self.inner.set_ime_cursor_area(area)
    }
    fn proxy(&self) -> Option<Proxy> {
        None
    }
    fn exit(&mut self) {
        self.inner.exit();
    }
    fn window_command(&mut self, command: WindowCommand) {
        self.commands.push(command);
    }
}

struct Window {
    app: UiApp<example::HeaderApp>,
    host: WindowHost,
}

impl Window {
    fn open() -> Self {
        let mut window = Self {
            app: UiApp::new(example::HeaderApp::default()),
            host: WindowHost::default(),
        };
        window.send(PlatformEvent::Resized {
            size: Size::new(720.0, 420.0),
            scale_factor: 1.0,
        });
        window
    }

    /// Phát sự kiện rồi vẽ một khung, như vòng lặp thật.
    fn send(&mut self, event: PlatformEvent) {
        self.app.handle(event, &mut self.host);
        self.app
            .handle(PlatformEvent::RedrawRequested, &mut self.host);
        assert!(
            self.app.last_error().is_none(),
            "{:?}",
            self.app.last_error()
        );
    }

    fn move_to(&mut self, x: f32, y: f32) {
        self.send(PlatformEvent::PointerMoved {
            position: Point::new(x, y),
        });
    }

    fn button(&mut self, button: PointerButton, state: ButtonState, x: f32, y: f32) {
        self.send(PlatformEvent::PointerButton {
            button,
            state,
            position: Point::new(x, y),
        });
    }

    fn click(&mut self, x: f32, y: f32) {
        self.move_to(x, y);
        self.button(PointerButton::Primary, ButtonState::Pressed, x, y);
        self.button(PointerButton::Primary, ButtonState::Released, x, y);
    }

    /// Bấm một chỗ làm app thoát: không vẽ khung nào sau đó, như engine (không giao gì sau `exit`).
    fn click_last(&mut self, x: f32, y: f32) {
        self.move_to(x, y);
        self.button(PointerButton::Primary, ButtonState::Pressed, x, y);
        self.app.handle(
            PlatformEvent::PointerButton {
                button: PointerButton::Primary,
                state: ButtonState::Released,
                position: Point::new(x, y),
            },
            &mut self.host,
        );
    }

    /// Vùng của widget có khóa `key` ở khung gần nhất.
    fn rect_of(&self, key: &str) -> Option<Rect> {
        let id = WidgetId::from_keys(["body", key]);
        self.app.layout().get(&id).map(|node| node.rect)
    }

    fn center_of(&self, key: &str) -> Point {
        let rect = self.rect_of(key).expect("widget trong layout");
        Point::new(
            rect.origin.x + rect.size.width / 2.0,
            rect.origin.y + rect.size.height / 2.0,
        )
    }

    fn click_key(&mut self, key: &str) {
        let at = self.center_of(key);
        self.click(at.x, at.y);
    }
}

#[test]
fn dragging_the_bar_moves_the_window_once_per_press() {
    let mut w = Window::open();
    w.move_to(200.0, 18.0);
    w.button(PointerButton::Primary, ButtonState::Pressed, 200.0, 18.0);
    w.move_to(202.0, 18.0);
    assert!(w.host.commands.is_empty(), "chưa rê đủ xa");
    w.move_to(210.0, 18.0);
    w.move_to(220.0, 18.0);
    assert_eq!(w.host.commands, [WindowCommand::Drag]);
    // Lần nhả engine phát sau khi kéo; nhấn lại ngay không thành nhấp đúp.
    w.button(PointerButton::Primary, ButtonState::Released, 220.0, 18.0);
    w.click(220.0, 18.0);
    assert_eq!(w.host.commands, [WindowCommand::Drag]);
}

#[test]
fn moving_without_a_press_or_over_the_content_does_not_drag() {
    let mut w = Window::open();
    w.move_to(100.0, 18.0);
    w.move_to(200.0, 18.0);
    w.button(PointerButton::Primary, ButtonState::Pressed, 200.0, 300.0);
    w.move_to(300.0, 300.0);
    assert!(w.host.commands.is_empty());
}

#[test]
fn double_click_toggles_maximize_and_right_click_opens_the_menu() {
    let mut w = Window::open();
    w.click(200.0, 18.0);
    w.click(200.0, 18.0);
    assert_eq!(w.host.commands, [WindowCommand::ToggleMaximize]);
    w.button(PointerButton::Secondary, ButtonState::Pressed, 150.0, 10.0);
    w.button(PointerButton::Secondary, ButtonState::Released, 150.0, 10.0);
    assert_eq!(
        w.host.commands[1..],
        [WindowCommand::show_menu(Point::new(150.0, 10.0))]
    );
}

#[test]
fn the_three_buttons_minimize_maximize_and_close() {
    let mut w = Window::open();
    w.click(720.0 - 2.5 * 46.0, 18.0);
    w.click(720.0 - 1.5 * 46.0, 18.0);
    w.send(PlatformEvent::MaximizedChanged(true));
    assert_eq!(
        w.host.commands,
        [WindowCommand::Minimize, WindowCommand::ToggleMaximize]
    );
    assert!(!w.host.inner.exited());
    w.click_last(CLOSE.0, CLOSE.1);
    assert!(w.host.inner.exited());
}

/// Nút đóng và `CloseRequested` đi cùng đường: có thay đổi chưa lưu thì cả hai đều hỏi, không thoát.
#[test]
fn the_close_button_asks_about_unsaved_changes_like_close_requested() {
    for by_button in [true, false] {
        let mut w = Window::open();
        w.click_key("count");
        if by_button {
            w.click(CLOSE.0, CLOSE.1);
        } else {
            w.send(PlatformEvent::CloseRequested);
        }
        assert!(!w.host.inner.exited(), "nút: {by_button}");
        assert!(w.rect_of("count").is_none(), "câu hỏi thay chỗ nội dung");

        w.click_key("keep-open");
        assert!(!w.host.inner.exited());
        assert!(w.rect_of("keep-open").is_none(), "câu hỏi đã đóng");

        w.send(PlatformEvent::CloseRequested);
        let at = w.center_of("discard");
        w.click_last(at.x, at.y);
        assert!(w.host.inner.exited(), "nút: {by_button}");
    }
}

/// Không có thay đổi chưa lưu thì `CloseRequested` thoát ngay, như nút đóng.
#[test]
fn close_requested_exits_when_nothing_is_unsaved() {
    let mut w = Window::open();
    w.app.handle(PlatformEvent::CloseRequested, &mut w.host);
    assert!(w.host.inner.exited());
}

/// Đang hỏi "chưa lưu" vẫn kéo được cửa sổ bằng thanh tiêu đề.
#[test]
fn the_bar_still_drags_while_the_question_is_shown() {
    let mut w = Window::open();
    w.click_key("count");
    w.send(PlatformEvent::CloseRequested);
    w.move_to(200.0, 18.0);
    w.button(PointerButton::Primary, ButtonState::Pressed, 200.0, 18.0);
    w.move_to(210.0, 18.0);
    assert_eq!(w.host.commands, [WindowCommand::Drag]);
}

/// Menu chỉ mở khi cả nhấn và nhả nút phải đều trên thanh.
#[test]
fn the_menu_needs_both_press_and_release_on_the_bar() {
    let mut w = Window::open();
    w.move_to(200.0, 300.0);
    w.button(PointerButton::Secondary, ButtonState::Pressed, 200.0, 300.0);
    w.move_to(200.0, 18.0);
    w.button(PointerButton::Secondary, ButtonState::Released, 200.0, 18.0);
    assert!(
        w.host.commands.is_empty(),
        "nhấn ở nội dung, nhả trên thanh"
    );

    w.button(PointerButton::Secondary, ButtonState::Pressed, 200.0, 18.0);
    w.move_to(200.0, 300.0);
    w.button(
        PointerButton::Secondary,
        ButtonState::Released,
        200.0,
        300.0,
    );
    w.move_to(200.0, 18.0);
    w.button(PointerButton::Secondary, ButtonState::Released, 200.0, 18.0);
    assert!(w.host.commands.is_empty(), "rời thanh giữa chừng");
}

/// Kiểu đậm của đoạn chữ `text` trong khung, kể cả khi nằm trong nhóm cắt.
fn weight_of(list: &DisplayList, text: &str) -> Option<FontWeight> {
    list.iter_flat().find_map(|p| match p {
        Primitive::Text(t) if t.text == text => Some(t.style.weight),
        Primitive::Clip(group) => weight_of(group.content(), text),
        _ => None,
    })
}

/// Chữ đậm đặt được cho chữ tự vẽ trên `Canvas`: tiêu đề của thanh.
#[test]
fn the_title_is_drawn_bold() {
    let w = Window::open();
    let frame = w.host.inner.pending_draw().expect("đã vẽ");
    let weight = weight_of(frame, "Macon: thanh tiêu đề tự vẽ");
    assert_eq!(weight, Some(FontWeight::BOLD));
}
