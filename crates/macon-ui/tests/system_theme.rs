//! Theme hệ thống đọc được qua `UiCx::system_theme` (ui#142): `FakeHost` đặt được, host không cài thì `None`, và
//! `impl UiHost for Context` chuyển giá trị của engine (chạy trên `headless` thật).

use std::time::Duration;

use macon_ui::app::{UiApp, UiCx, UiHost};
use macon_ui::components::Element;
use macon_ui::engine::Error;
use macon_ui::engine::display_list::DisplayList;
use macon_ui::engine::geometry::{Rect, Size};
use macon_ui::engine::headless::{HeadlessConfig, HeadlessRunner, InputScript, TimeMode};
use macon_ui::engine::input::CursorIcon;
use macon_ui::engine::platform::{App, Context, PlatformEvent, RedrawMode, SystemTheme};
use macon_ui::engine::scheduler::{Proxy, TimerId};
use macon_ui::engine::text::TextStyle;
use macon_ui::runtime::{EventFlow, Ui};
use macon_ui::testing::FakeHost;

const VIEWPORT: Size = Size::new(320.0, 240.0);

/// Ghi `cx.system_theme()` ở mỗi `Resized` và `SystemThemeChanged`.
#[derive(Default)]
struct Probe {
    seen: Vec<Option<SystemTheme>>,
}

impl Ui for Probe {
    type Msg = ();

    fn update(&mut self, _msg: ()) {}

    fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
        if matches!(
            event,
            PlatformEvent::Resized { .. } | PlatformEvent::SystemThemeChanged { .. }
        ) {
            self.seen.push(cx.system_theme());
        }
        EventFlow::Continue
    }

    fn view(&self) -> Element<()> {
        Element::label("theme")
    }
}

fn resized() -> PlatformEvent {
    PlatformEvent::Resized {
        size: VIEWPORT,
        scale_factor: 1.0,
    }
}

fn read_on_resize(host: &mut dyn UiHost) -> Vec<Option<SystemTheme>> {
    let mut ui = UiApp::new(Probe::default());
    ui.handle(resized(), host);
    ui.app().seen.clone()
}

#[test]
fn the_first_resize_reads_the_theme_set_on_the_fake_host() {
    let mut host = FakeHost::new();
    assert_eq!(read_on_resize(&mut host), [None]);
    for theme in [SystemTheme::Dark, SystemTheme::Light] {
        host.set_system_theme(Some(theme));
        assert_eq!(read_on_resize(&mut host), [Some(theme)]);
    }
}

#[test]
fn the_fake_host_follows_the_theme_change_event_like_the_engine() {
    let mut host = FakeHost::new();
    host.begin_event(&PlatformEvent::SystemThemeChanged {
        theme: SystemTheme::Dark,
    });
    assert_eq!(UiHost::system_theme(&host), Some(SystemTheme::Dark));
}

/// Host chỉ cài phần bắt buộc của `UiHost`.
#[derive(Default)]
struct MinimalHost(FakeHost);

impl UiHost for MinimalHost {
    fn measure_text(&mut self, text: &str, style: &TextStyle) -> Size {
        self.0.measure_text(text, style)
    }
    fn request_redraw(&mut self) {
        self.0.request_redraw();
    }
    fn request_redraw_after(&mut self, delay: Duration) -> Result<TimerId, Error> {
        self.0.request_redraw_after(delay)
    }
    fn set_timer_after(&mut self, delay: Duration) -> Result<TimerId, Error> {
        self.0.set_timer_after(delay)
    }
    fn cancel_timer(&mut self, id: TimerId) -> bool {
        self.0.cancel_timer(id)
    }
    fn set_redraw_mode(&mut self, mode: RedrawMode) {
        self.0.set_redraw_mode(mode);
    }
    fn draw(&mut self, list: DisplayList) {
        self.0.draw(list);
    }
    fn set_cursor(&mut self, icon: CursorIcon) {
        self.0.set_cursor(icon);
    }
    fn set_ime_cursor_area(&mut self, area: Rect) -> Result<(), Error> {
        self.0.set_ime_cursor_area(area)
    }
    fn proxy(&self) -> Option<Proxy> {
        None
    }
    fn exit(&mut self) {
        self.0.exit();
    }
}

#[test]
fn a_host_without_the_method_reports_no_theme() {
    assert_eq!(read_on_resize(&mut MinimalHost::default()), [None]);
}

/// Giữ `UiApp` ở ngoài vòng để xem lại sau khi `run` trả về.
struct Borrowed<'a>(&'a mut UiApp<Probe>);

impl App for Borrowed<'_> {
    fn event(&mut self, event: PlatformEvent, ctx: &mut Context<'_>) {
        self.0.handle(event, ctx);
    }
}

/// Vòng `headless` thật của engine: `cx.system_theme()` là giá trị của `Context`. Thiếu font thì đỏ, không bỏ qua.
#[test]
fn the_engine_context_passes_its_theme_through() {
    let ms = Duration::from_millis;
    let mut script = InputScript::new();
    script
        .push(
            ms(10),
            PlatformEvent::SystemThemeChanged {
                theme: SystemTheme::Dark,
            },
        )
        .expect("sự kiện kịch bản hợp lệ");
    let config = HeadlessConfig::new(VIEWPORT)
        .with_time(TimeMode::Virtual)
        .with_duration(Some(ms(50)));
    let mut ui = UiApp::new(Probe::default()).with_draw(false);
    match HeadlessRunner::new(config)
        .with_script(script)
        .run(Borrowed(&mut ui), |_| {})
    {
        Ok(()) => {}
        Err(Error::Font(reason)) => {
            panic!("the headless engine loop needs system fonts and found none: {reason}")
        }
        Err(e) => panic!("{e}"),
    }
    let seen = &ui.app().seen;
    assert_eq!(seen.first(), Some(&None), "{seen:?}");
    assert_eq!(seen.last(), Some(&Some(SystemTheme::Dark)), "{seen:?}");
}
