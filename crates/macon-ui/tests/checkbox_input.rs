//! Test input của `Checkbox` (U-CHECKBOX) qua `Harness`: nhấp, Space, Enter, Tab, vô hiệu, modal và vùng bấm. Layout và vẽ ở
//! `tests/checkbox.rs`.

use macon_ui::app::UiCx;
use macon_ui::components::Element;
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::input::{
    ButtonState, CursorIcon, Key as InputKey, Modifiers, NamedKey, PointerButton,
};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::WidgetId;
use macon_ui::layouts::{Align, Insets, Length};
use macon_ui::runtime::{EventFlow, Ui};
use macon_ui::testing::{Harness, audit_targets};
use macon_ui::widgets::checkbox::Checkbox;
use macon_ui::widgets::modal::Modal;

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Toggle,
    Other,
    Disable,
    OpenModal,
    Stretch,
}

#[derive(Default)]
struct App {
    label: &'static str,
    checked: bool,
    disabled: bool,
    modal: bool,
    stretched: bool,
    toggles: usize,
    /// Số `TextInput` lọt tới app.
    leaked: usize,
}

impl Ui for App {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Toggle => {
                self.checked = !self.checked;
                self.toggles += 1;
            }
            Msg::Other => {}
            Msg::Disable => self.disabled = true,
            Msg::OpenModal => self.modal = true,
            Msg::Stretch => self.stretched = true,
        }
    }

    fn view(&self) -> Element<Msg> {
        let mut checkbox = Element::checkbox(Checkbox::new(self.label, self.checked, Msg::Toggle));
        let mut width = Length::Hug;
        if self.stretched {
            width = Length::Fill(1.0);
            checkbox = checkbox.width(width);
        }
        let form = Element::column(vec![
            Element::button("Trước", Msg::Other).with_key("before"),
            checkbox.with_key("box").disabled(self.disabled),
            Element::button("Sau", Msg::Other).with_key("after"),
        ])
        .align(Align::Start)
        .width(width)
        .gap(8.0)
        .padding(Insets::all(8.0))
        .with_key("form");
        let mut layers = vec![form];
        if self.modal {
            layers.push(Element::modal(Modal::new(Element::label("Hộp thoại"))));
        }
        Element::stack(layers)
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, _cx: &mut UiCx<'_>) -> EventFlow {
        self.leaked += usize::from(matches!(event, PlatformEvent::TextInput(_)));
        EventFlow::Continue
    }
}

fn start() -> Harness<App> {
    let app = App {
        label: "Tự lưu",
        ..App::default()
    };
    Harness::new(app, Size::new(200.0, 160.0))
}

fn id(key: &'static str) -> WidgetId {
    WidgetId::from_keys(["form", key])
}

fn area(h: &Harness<App>) -> Rect {
    h.rect_of(&id("box")).expect("checkbox")
}

/// Giữa ô vuông.
fn on_box(h: &Harness<App>) -> Point {
    let area = area(h);
    Point::new(area.origin.x + 8.0, area.origin.y + 16.0)
}

fn button(state: ButtonState, position: Point) -> PlatformEvent {
    PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state,
        position,
    }
}

/// Focus checkbox bằng Tab.
fn focus(h: &mut Harness<App>) {
    h.press("Tab").press("Tab");
    assert_eq!(h.focused(), Some(id("box")));
}

#[test]
fn clicking_the_box_or_the_label_toggles_once() {
    let mut h = start();
    let square = on_box(&h);
    let label = Point::new(square.x + 36.0, square.y);
    h.hover(square);
    h.send(button(ButtonState::Pressed, square));
    assert_eq!(h.app().toggles, 0, "chỉ phát lúc nhả");
    assert_eq!(h.focused(), Some(id("box")), "nhận focus lúc nhấn");
    h.send(button(ButtonState::Released, square));
    assert_eq!((h.app().toggles, h.app().checked), (1, true));
    h.click_at(label);
    assert_eq!((h.app().toggles, h.app().checked), (2, false));
}

/// Vùng bấm là cả node: ô bị kéo giãn thì phần trống bên phải nhãn cũng bật/tắt.
#[test]
fn clicking_the_blank_part_of_a_stretched_checkbox_toggles() {
    let mut h = start();
    h.post([Msg::Stretch]);
    let area = area(&h);
    assert_eq!(area.size.width, 184.0, "đầy cột");
    h.click_at(Point::new(
        area.origin.x + area.size.width - 2.0,
        area.origin.y + 16.0,
    ));
    assert_eq!((h.app().toggles, h.app().checked), (1, true));
}

#[test]
fn releasing_outside_does_not_toggle() {
    let mut h = start();
    let square = on_box(&h);
    let outside = Point::new(190.0, 150.0);
    h.hover(square);
    h.send(button(ButtonState::Pressed, square));
    h.hover(outside);
    h.send(button(ButtonState::Released, outside));
    assert_eq!(h.app().toggles, 0);
}

#[test]
fn losing_the_window_focus_cancels_the_press() {
    let mut h = start();
    let square = on_box(&h);
    h.send(button(ButtonState::Pressed, square));
    h.window_focus(false).window_focus(true);
    h.send(button(ButtonState::Released, square));
    assert_eq!(h.app().toggles, 0);
}

#[test]
fn space_toggles_and_repeat_does_not() {
    let mut h = start();
    focus(&mut h);
    let space = |repeat| {
        let key = InputKey::Named(NamedKey::Space);
        PlatformEvent::key(key, ButtonState::Pressed, repeat, Modifiers::default())
    };
    h.send(space(false));
    assert_eq!(h.app().toggles, 1, "phát lúc nhấn");
    h.send(space(true)).send(space(true));
    assert_eq!(h.app().toggles, 1, "lần lặp bị nuốt");
}

#[test]
fn space_with_a_command_modifier_does_not_toggle() {
    let mut h = start();
    focus(&mut h);
    h.press("Ctrl+Space").press("Alt+Space");
    assert_eq!(h.app().toggles, 0);
    h.press("Shift+Space");
    assert_eq!(h.app().toggles, 1);
}

#[test]
fn enter_does_not_toggle() {
    let mut h = start();
    focus(&mut h);
    h.key(NamedKey::Enter);
    assert_eq!(h.app().toggles, 0);
    assert_eq!(h.focused(), Some(id("box")));
}

#[test]
fn space_text_does_not_reach_the_app() {
    let mut h = start();
    focus(&mut h);
    h.press("Space").type_text(" ").type_text("a");
    assert_eq!((h.app().toggles, h.app().leaked), (1, 0));
}

#[test]
fn tab_order_includes_the_checkbox() {
    let mut h = start();
    for key in ["before", "box", "after"] {
        h.press("Tab");
        assert_eq!(h.focused(), Some(id(key)));
    }
    h.press("Shift+Tab");
    assert_eq!(h.focused(), Some(id("box")));
}

#[test]
fn the_pointer_is_a_hand_over_the_checkbox() {
    let mut h = start();
    h.hover(on_box(&h));
    assert_eq!(h.host().cursor(), CursorIcon::Pointer);
}

#[test]
fn a_disabled_checkbox_takes_nothing() {
    let mut h = start();
    h.post([Msg::Disable]);
    h.click_at(on_box(&h));
    assert_eq!((h.app().toggles, h.focused()), (0, None));
    h.press("Tab").press("Tab");
    assert_eq!(h.focused(), Some(id("after")), "không là điểm dừng của Tab");
}

#[test]
fn a_checkbox_under_a_modal_takes_nothing() {
    let mut h = start();
    focus(&mut h);
    h.post([Msg::OpenModal]);
    h.press("Space");
    h.click_at(on_box(&h));
    assert_eq!(h.app().toggles, 0);
}

#[test]
fn disabling_while_pressed_cancels_the_toggle() {
    let mut h = start();
    let square = on_box(&h);
    h.send(button(ButtonState::Pressed, square));
    h.post([Msg::Disable]);
    h.send(button(ButtonState::Released, square));
    assert_eq!(h.app().toggles, 0);
}

#[test]
fn audit_targets_passes_with_an_empty_label() {
    let h = Harness::new(App::default(), Size::new(200.0, 160.0));
    let ids = h.interactive_ids();
    assert!(ids.contains(&id("box")));
    assert_eq!(area(&h).size, Size::new(32.0, 32.0));
    let issues = audit_targets(h.ui_app(), &ids, 24.0);
    assert!(issues.is_empty(), "{issues:#?}");
}

/// Khung sau khi đổi trạng thái chỉ có bit vẽ: layout không đọc trạng thái.
#[test]
fn toggling_repaints_only_paint_bits() {
    let mut h = start();
    focus(&mut h);
    let key = InputKey::Named(NamedKey::Space);
    let space = PlatformEvent::key(key, ButtonState::Pressed, false, Modifiers::default());
    h.send(space);
    assert!(h.app().checked);
    let bits = h.ui_app().frame_stats().bit_counts;
    assert_eq!((bits.layout, bits.structure, bits.paint), (0, 0, 1));
}
