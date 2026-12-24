//! Test của `Element::tooltip` (ui#121): khoảng chờ, hover và focus bằng phím, lý do ẩn, chỗ đặt, không đụng input, không vẽ khi
//! đứng yên, golden. Thuần CPU, đồng hồ ảo.
//!
//! Golden ở `tests/golden/tooltip/`; ghi lại bằng `MACON_UI_UPDATE_GOLDEN=1`.

use std::path::PathBuf;
use std::time::Duration;

use macon_ui::components::Element;
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::input::{ButtonState, NamedKey, PointerButton};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::WidgetId;
use macon_ui::layouts::{Align, Insets, Length};
use macon_ui::runtime::Ui;
use macon_ui::styles::audit_text_contrast;
use macon_ui::testing::{Harness, assert_golden, audit_text_sizes, dump_display_list};
use macon_ui::themes::Theme;
use macon_ui::widgets::modal::Modal;

const VIEWPORT: Size = Size {
    width: 400.0,
    height: 300.0,
};
/// Khoảng chờ trước khi chú thích hiện.
const DELAY: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Press(&'static str),
    Modal(bool),
}

struct Demo {
    dark: bool,
    modal: bool,
    /// Chú thích của nút "save"; `None` là không có.
    save: Option<&'static str>,
    /// Mở modal khi bấm nút "save".
    opens: bool,
    /// Nút "save" bị vô hiệu.
    off: bool,
    /// Nhãn "own" không còn trong cây.
    gone: bool,
    msgs: Vec<Msg>,
}

impl Ui for Demo {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Modal(open) => self.modal = open,
            Msg::Press(_) if self.opens => self.modal = true,
            Msg::Press(_) => {}
        }
        self.msgs.push(msg);
    }

    fn view(&self) -> Element<Msg> {
        let button = |key: &'static str| Element::button(key, Msg::Press(key)).with_key(key);
        let save = button("save")
            .tooltip(self.save.unwrap_or_default())
            .disabled(self.off);
        let mut inner = vec![Element::label("trong").with_key("plain")];
        if !self.gone {
            inner.push(Element::label("riêng").with_key("own").tooltip("của nhãn"));
        }
        let rows = (0..20).map(|i| {
            Element::label(format!("dòng {i}"))
                .with_key(i.to_string())
                .tooltip(format!("chú thích dòng {i}"))
        });
        let page = Element::column(vec![
            save,
            button("below"),
            button("off").disabled(true).tooltip("đang tắt"),
            Element::panel(inner).with_key("panel").tooltip("của panel"),
            Element::scroll_view(rows.collect())
                .width(Length::Fixed(150.0))
                .height(Length::Fixed(80.0))
                .with_key("scroll"),
        ])
        .align(Align::Start)
        .gap(4.0)
        .padding(Insets::all(8.0))
        .fill()
        .with_key("page");
        let mut layers = vec![page];
        if self.modal {
            let ok = Element::button("ok", Msg::Modal(false)).with_key("ok");
            layers.push(
                Element::modal(Modal::new(ok).on_dismiss(Msg::Modal(false))).with_key("modal"),
            );
        }
        Element::stack(layers)
    }

    fn theme(&self) -> Theme {
        if self.dark {
            Theme::dark()
        } else {
            Theme::light()
        }
    }
}

fn demo() -> Demo {
    Demo {
        dark: false,
        modal: false,
        save: Some("Lưu tệp"),
        opens: false,
        off: false,
        gone: false,
        msgs: Vec::new(),
    }
}

fn start() -> Harness<Demo> {
    Harness::new(demo(), VIEWPORT)
}

fn id(key: &str) -> WidgetId {
    WidgetId::from_keys(["page", key])
}

fn rect<A: Ui>(h: &Harness<A>, id: &WidgetId) -> Rect
where
    A::Msg: Clone + 'static,
{
    h.rect_of(id)
        .unwrap_or_else(|| panic!("{id} không có trong layout"))
}

fn centre(r: Rect) -> Point {
    Point::new(
        r.origin.x + r.size.width / 2.0,
        r.origin.y + r.size.height / 2.0,
    )
}

/// Khung gần nhất **đã gửi tới host** có chữ `text` không (không vẽ thêm khung nào).
fn shows<A: Ui>(h: &Harness<A>, text: &str) -> bool
where
    A::Msg: Clone + 'static,
{
    h.presented()
        .is_some_and(|list| dump_display_list(list).contains(text))
}

fn hover(h: &mut Harness<Demo>, id: &WidgetId) {
    let at = centre(rect(h, id));
    h.hover(at);
}

/// Rê lên nút "save" và chờ chú thích hiện.
fn shown() -> Harness<Demo> {
    let mut h = start();
    hover(&mut h, &id("save"));
    h.advance(DELAY);
    assert!(shows(&h, "Lưu tệp"));
    h
}

// ---- Hiện ----

#[test]
fn a_tooltip_appears_after_the_delay_without_calling_view() {
    let mut h = start();
    hover(&mut h, &id("save"));
    h.advance(DELAY - Duration::from_millis(1));
    assert!(!shows(&h, "Lưu tệp"));
    let views = h.view_count();
    h.advance(Duration::from_millis(1));
    assert!(shows(&h, "Lưu tệp"));
    let bits = h.ui_app().frame_stats().bit_counts;
    assert_eq!((bits.paint, bits.layout), (1, 0), "chỉ phần tử của nó");
    h.hover(Point::new(399.0, 299.0));
    assert!(!shows(&h, "Lưu tệp"));
    assert_eq!(h.view_count(), views, "hiện và ẩn không gọi `view`");
}

#[test]
fn moving_inside_the_target_does_not_restart_the_delay() {
    let mut h = start();
    let at = centre(rect(&h, &id("save")));
    h.hover(at);
    h.advance(DELAY / 2);
    h.hover(Point::new(at.x + 2.0, at.y));
    h.advance(DELAY / 2);
    assert!(shows(&h, "Lưu tệp"));
}

#[test]
fn an_idle_window_draws_nothing_and_keeps_no_timer() {
    let mut h = shown();
    let draws = h.draw_count();
    h.advance(Duration::from_secs(30));
    assert_eq!(h.draw_count(), draws);
    assert_eq!(h.host().pending_timers(), 0);
    h.hover(Point::new(399.0, 299.0));
    hover(&mut h, &id("save"));
    h.hover(Point::new(399.0, 299.0));
    assert_eq!(h.host().pending_timers(), 0, "rời đi thì huỷ hẹn");
}

#[test]
fn the_innermost_tooltip_wins_and_disabled_widgets_have_one_too() {
    let mut h = start();
    for (key, text) in [
        (vec!["page", "panel", "plain"], "của panel"),
        (vec!["page", "panel", "own"], "của nhãn"),
        (vec!["page", "off"], "đang tắt"),
        (vec!["page", "scroll", "0"], "chú thích dòng 0"),
    ] {
        hover(&mut h, &WidgetId::from_keys(key));
        h.advance(DELAY);
        assert!(shows(&h, text), "{text}");
    }
    let view = rect(&h, &id("scroll"));
    let bar = Point::new(view.origin.x + view.size.width - 2.0, view.origin.y + 5.0);
    h.hover(bar);
    h.advance(DELAY);
    assert!(!shows(&h, "chú thích"), "thanh cuộn không có chú thích");
}

#[test]
fn keyboard_focus_shows_it_and_mouse_focus_does_not() {
    let mut h = start();
    h.press("Tab");
    assert_eq!(h.focused(), Some(id("save")));
    h.advance(DELAY);
    assert!(shows(&h, "Lưu tệp"));
    h.press("Tab");
    assert!(!shows(&h, "Lưu tệp"));

    let mut h = start();
    h.click(&id("save"));
    assert_eq!(h.focused(), Some(id("save")));
    h.hover(Point::new(399.0, 299.0));
    h.advance(DELAY);
    assert!(!shows(&h, "Lưu tệp"));
}

#[test]
fn the_last_input_device_decides() {
    let mut h = start();
    h.press("Tab");
    h.advance(DELAY);
    assert!(shows(&h, "Lưu tệp"));
    hover(&mut h, &id("off"));
    assert!(!shows(&h, "Lưu tệp"));
    h.advance(DELAY);
    assert!(shows(&h, "đang tắt"));
}

// ---- Ẩn ----

#[test]
fn pressing_scrolling_typing_and_losing_the_window_hide_it_until_the_target_changes() {
    let at = centre(rect(&start(), &id("save")));
    let button = move |button, state| PlatformEvent::PointerButton {
        button,
        state,
        position: at,
    };
    type Act = Box<dyn Fn(&mut Harness<Demo>)>;
    let acts: Vec<(&str, Act)> = vec![
        (
            "nhấn chính",
            Box::new(move |h| {
                h.send(button(PointerButton::Primary, ButtonState::Pressed));
                assert!(!shows(h, "Lưu tệp"), "ẩn ngay lúc nhấn");
                h.send(button(PointerButton::Primary, ButtonState::Released));
            }),
        ),
        (
            "nhấn phụ",
            Box::new(move |h| {
                h.send(button(PointerButton::Secondary, ButtonState::Pressed));
            }),
        ),
        (
            "cuộn",
            Box::new(move |h| {
                h.scroll_at(at, -1.0);
            }),
        ),
        (
            "Esc",
            Box::new(|h| {
                h.press("Escape");
            }),
        ),
        (
            "gõ",
            Box::new(|h| {
                h.press("a");
            }),
        ),
        (
            "mất cửa sổ",
            Box::new(|h| {
                h.window_focus(false);
            }),
        ),
    ];
    for (name, act) in acts {
        let mut h = shown();
        act(&mut h);
        assert!(!shows(&h, "Lưu tệp"), "{name}");
        h.hover(Point::new(at.x + 1.0, at.y));
        h.advance(DELAY * 3);
        assert!(!shows(&h, "Lưu tệp"), "{name}: vẫn ẩn trên cùng đích");
        h.hover(Point::new(399.0, 299.0));
        h.hover(at);
        h.advance(DELAY);
        assert!(shows(&h, "Lưu tệp"), "{name}: rời rồi quay lại");
    }
}

#[test]
fn an_open_modal_hides_it_and_escape_still_closes_the_modal() {
    let mut h = shown();
    h.post([Msg::Modal(true)]);
    assert!(!shows(&h, "Lưu tệp"));
    h.advance(DELAY * 2);
    assert!(!shows(&h, "Lưu tệp"), "nền dưới modal");
    h.press("Escape");
    assert!(!h.app().modal);
}

#[test]
fn a_dialog_opened_with_the_keyboard_does_not_leave_a_tooltip_behind() {
    let mut app = demo();
    app.opens = true;
    let mut h = Harness::new(app, VIEWPORT);
    h.press("Tab");
    h.key(NamedKey::Enter);
    assert!(h.app().modal);
    h.press("Escape");
    assert_eq!(h.focused(), Some(id("save")), "focus về nút");
    h.advance(DELAY * 2);
    assert!(!shows(&h, "Lưu tệp"));
}

#[test]
fn the_text_follows_the_view_and_a_removed_tooltip_disappears() {
    let mut h = shown();
    h.app_mut().save = Some("Lưu tất cả");
    h.post([Msg::Press("x")]);
    assert!(shows(&h, "Lưu tất cả") && !shows(&h, "Lưu tệp"));
    h.app_mut().save = None;
    h.post([Msg::Press("x")]);
    assert!(!shows(&h, "Lưu tất cả"));
}

#[test]
fn an_element_removed_while_its_tooltip_shows_takes_it_away() {
    let mut h = start();
    hover(&mut h, &WidgetId::from_keys(["page", "panel", "own"]));
    h.advance(DELAY);
    assert!(shows(&h, "của nhãn"));
    h.app_mut().gone = true;
    h.post([Msg::Press("x")]);
    assert!(!shows(&h, "của nhãn"));
    h.advance(DELAY * 2);
    assert!(!shows(&h, "của nhãn"));
}

#[test]
fn losing_keyboard_focus_does_not_bring_up_the_tooltip_under_a_resting_pointer() {
    let mut h = start();
    hover(&mut h, &id("off"));
    h.press("Tab");
    h.advance(DELAY);
    assert!(shows(&h, "Lưu tệp"));
    h.app_mut().off = true;
    h.post([Msg::Press("x")]);
    assert_eq!(h.focused(), None);
    h.advance(DELAY * 2);
    assert!(!shows(&h, "Lưu tệp") && !shows(&h, "đang tắt"));
}

// ---- Input ----

#[test]
fn it_neither_takes_focus_nor_blocks_the_click_below_it() {
    let mut h = shown();
    assert_eq!(h.focused(), None);
    // Chú thích nằm dưới nút "save", tức đè lên nút "below".
    h.click(&id("below"));
    assert_eq!(h.app().msgs, [Msg::Press("below")]);
}

// ---- Chỗ đặt ----

/// Một nút ở góc cho trước, chú thích dài.
struct Corner(Align, macon_ui::layouts::Justify);

impl Ui for Corner {
    type Msg = ();

    fn update(&mut self, _: ()) {}

    fn view(&self) -> Element<()> {
        let text = "một chú thích dài hơn một dòng ".repeat(4);
        let button = Element::button("nút", ()).with_key("b").tooltip(text);
        Element::column(vec![button])
            .align(self.0)
            .justify(self.1)
            .fill()
    }
}

#[test]
fn it_wraps_flips_and_stays_inside_the_window() {
    use macon_ui::layouts::Justify;
    for (align, justify, above) in [
        (Align::Start, Justify::Start, false),
        (Align::End, Justify::End, true),
    ] {
        let mut h = Harness::new(Corner(align, justify), VIEWPORT);
        let button = rect(&h, &WidgetId::from_keys(["b"]));
        h.hover(centre(button));
        h.advance(DELAY);
        let tip = tip_rect(h.presented().expect("khung"));
        assert!(tip.size.width <= 340.0 && tip.size.height > 30.0, "{tip:?}");
        assert!(tip.origin.x >= 0.0 && tip.origin.x + tip.size.width <= VIEWPORT.width);
        if above {
            assert!(tip.origin.y + tip.size.height <= button.origin.y);
        } else {
            assert!(tip.origin.y >= button.origin.y + button.size.height);
        }
    }
}

/// Khung chú thích: hình chữ nhật vẽ cuối cùng.
fn tip_rect(list: &macon_ui::engine::display_list::DisplayList) -> Rect {
    use macon_ui::engine::display_list::Primitive;
    let rects = list.iter().filter_map(|primitive| match primitive {
        Primitive::Rect(r) => Some(r.rect),
        _ => None,
    });
    rects.last().expect("có khung")
}

// ---- Vẽ ----

#[test]
fn golden_tooltip_and_audits_in_both_themes() {
    for (dark, name) in [(false, "light"), (true, "dark")] {
        let mut app = demo();
        app.dark = dark;
        let mut h = Harness::new(app, VIEWPORT);
        let background = h.app().theme().colors.background;
        hover(&mut h, &id("save"));
        h.advance(DELAY);
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/golden/tooltip")
            .join(format!("{name}.txt"));
        let list = h.presented().expect("khung").clone();
        assert_golden(path, &dump_display_list(&list));
        // Cảnh có một nút vô hiệu, chữ mờ của nó không thuộc phép kiểm này.
        let mut issues = audit_text_contrast(&list, background);
        issues.retain(|issue| issue.text == "Lưu tệp");
        assert!(issues.is_empty(), "{name}: {issues:#?}");
        assert!(audit_text_sizes(&list, 12.0).is_empty(), "{name}");
    }
}
