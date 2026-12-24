//! Test giao nhau U-OVERLAY × U7: modal mở trên nền có `ScrollView` cuộn được.
//!
//! - Phím cuộn đang giữ trên `ScrollView` nền bị quên khi modal mở (cùng vị từ phạm vi với đích chuyển tiếp), kể cả sau
//!   khi modal đóng; `ScrollView` trong modal cuộn bằng phím (nhấn và giữ) và con lăn.
//! - `pointer_target` chỉ thấy phạm vi modal: con lăn trên `ScrollView` nền và nhấn/kéo thanh cuộn nền (bị scrim che)
//!   không làm nó cuộn; nhấn đó là nhấn lên scrim.
//! - Focus do modal đặt (widget ban đầu khi mở, đích trả về khi đóng) được cuộn vào tầm nhìn (`ScrollIntent::ModalFocus`);
//!   `UiCx::focus` đang chờ thắng widget ban đầu và cuộn tới chính nó; `scroll_into_view` của app trong cùng lượt giữ
//!   nguyên (quy tắc 3b ở `widgets::scroll`).
//!
//! Thuần CPU: `FakeHost`, không font, không GPU.

use macon_ui::app::UiCx;
use macon_ui::components::Element;
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::input::{ButtonState, Key, Modifiers, NamedKey, PointerButton, ScrollDelta};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::WidgetId;
use macon_ui::layouts::Length;
use macon_ui::runtime::{EventFlow, Ui};
use macon_ui::testing::Harness;
use macon_ui::themes::Theme;
use macon_ui::widgets::modal::Modal;

const VIEWPORT: Size = Size {
    width: 400.0,
    height: 300.0,
};
const ROWS: usize = 50;
const ROW_H: f32 = 40.0;
const VIEW_H: f32 = 100.0;
/// Độ dày vòng focus của theme: cuộn widget đang focus vào tầm nhìn chừa thêm chừng này (U7, Codex u7-r4 #3).
const RING: f32 = 2.0;
/// Trên `ScrollView` nền (x 0..200, y 0..100), ngoài nội dung modal (x 120..280, y 100..200): chỉ scrim ở trên.
const ON_BG: Point = Point { x: 50.0, y: 50.0 };
/// Trong `ScrollView` của modal, xa thanh cuộn.
const ON_INNER: Point = Point { x: 150.0, y: 150.0 };

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Row(usize),
    Open,
    /// Mở modal và, trong cùng thông điệp, `UiCx::focus` hàng `i` của `ScrollView` trong modal (chưa có trong cây).
    OpenFocus(usize),
    /// Mở modal và, trong cùng thông điệp, `UiCx::scroll_into_view` hàng `i` của `ScrollView` trong modal.
    OpenReveal(usize),
    Close,
    Dismiss,
}

struct App {
    open: bool,
    /// `ScrollView` nền focus được (giữ phím cuộn trên nó).
    bg_focusable: bool,
    /// Khóa `initial_focus` của modal.
    initial: Option<&'static str>,
    dismissed: usize,
    forwarded_scrolls: usize,
}

impl App {
    fn new() -> Self {
        Self {
            open: false,
            bg_focusable: true,
            initial: None,
            dismissed: 0,
            forwarded_scrolls: 0,
        }
    }
}

fn rows(prefix: usize) -> Vec<Element<Msg>> {
    (0..ROWS)
        .map(|i| {
            Element::button(format!("row {i}"), Msg::Row(prefix + i))
                .with_key(format!("r{i}"))
                .width(Length::Fixed(140.0))
                .height(Length::Fixed(ROW_H))
        })
        .collect()
}

fn bg() -> WidgetId {
    WidgetId::from_keys(["main", "bg"])
}

fn bg_row(i: usize) -> WidgetId {
    WidgetId::from_keys(["main".to_owned(), "bg".to_owned(), format!("r{i}")])
}

fn inner() -> WidgetId {
    WidgetId::from_keys(["dialog", "body", "inner"])
}

fn inner_row(i: usize) -> WidgetId {
    WidgetId::from_keys([
        "dialog".to_owned(),
        "body".to_owned(),
        "inner".to_owned(),
        format!("r{i}"),
    ])
}

impl Ui for App {
    type Msg = Msg;

    fn update(&mut self, _msg: Msg) {}

    fn view(&self) -> Element<Msg> {
        let main = Element::column(vec![
            Element::scroll_view(rows(0))
                .with_key("bg")
                .width(Length::Fixed(200.0))
                .height(Length::Fixed(VIEW_H))
                .focusable(self.bg_focusable),
            Element::button("open", Msg::Open).with_key("open"),
        ])
        .with_key("main");
        let mut layers = vec![main];
        if self.open {
            let body = Element::column(vec![
                Element::scroll_view(rows(1000))
                    .with_key("inner")
                    .width(Length::Fixed(160.0))
                    .height(Length::Fixed(VIEW_H))
                    .focusable(true),
            ])
            .with_key("body");
            let mut modal = Modal::new(body).on_dismiss(Msg::Dismiss);
            if let Some(key) = self.initial {
                modal = modal.initial_focus(key);
            }
            layers.push(Element::modal(modal).with_key("dialog"));
        }
        Element::stack(layers)
    }

    fn on_message(&mut self, msg: Msg, cx: &mut UiCx<'_>) {
        match msg {
            Msg::Open => self.open = true,
            Msg::OpenFocus(i) => {
                self.open = true;
                cx.focus(&inner_row(i));
            }
            Msg::OpenReveal(i) => {
                self.open = true;
                cx.scroll_into_view(&inner_row(i));
            }
            Msg::Close => self.open = false,
            Msg::Dismiss => self.dismissed += 1,
            Msg::Row(_) => {}
        }
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, _cx: &mut UiCx<'_>) -> EventFlow {
        if let PlatformEvent::Scroll { .. } = event {
            self.forwarded_scrolls += 1;
        }
        EventFlow::Continue
    }
}

fn harness(app: App) -> Harness<App> {
    Harness::new(app, VIEWPORT)
}

fn offset(h: &Harness<App>, id: &WidgetId) -> f32 {
    h.ui_app()
        .runtime()
        .scroll_offset(id)
        .expect("ScrollView có trong runtime")
}

fn line() -> f32 {
    Theme::light().typography.scroll_line_height
}

fn key(h: &mut Harness<App>, key: NamedKey, state: ButtonState, repeat: bool) {
    h.send(PlatformEvent::key(
        Key::Named(key),
        state,
        repeat,
        Modifiers::default(),
    ));
}

fn arrow_down(h: &mut Harness<App>, state: ButtonState, repeat: bool) {
    key(h, NamedKey::ArrowDown, state, repeat);
}

fn mouse(h: &mut Harness<App>, state: ButtonState, position: Point) {
    h.send(PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state,
        position,
    });
}

fn bg_thumb(h: &Harness<App>) -> Rect {
    h.layout()
        .get(&bg())
        .and_then(|node| node.scroll)
        .and_then(|scroll| scroll.thumb)
        .expect("ScrollView nền có con trượt")
}

fn centre(r: Rect) -> Point {
    Point::new(
        r.origin.x + r.size.width / 2.0,
        r.origin.y + r.size.height / 2.0,
    )
}

#[test]
fn the_geometry_puts_the_background_scroll_view_and_its_bar_under_the_scrim_only() {
    let mut h = harness(App::new());
    h.post([Msg::Open]);
    let content = h
        .rect_of(&WidgetId::from_keys(["dialog", "body"]))
        .expect("nội dung modal");
    let thumb = bg_thumb(&h);
    for p in [ON_BG, centre(thumb)] {
        assert!(
            !content.contains(p),
            "{p:?} nằm ngoài nội dung modal {content:?}"
        );
    }
    assert!(content.contains(ON_INNER));
}

/// Giữ ArrowDown trên `ScrollView` nền, mở modal: lần lặp không cuộn nền (và không cuộn `ScrollView` của modal, nó chưa
/// thấy lần nhấn); `ScrollView` trong modal cuộn bằng phím (nhấn và giữ) và con lăn; con lăn và thanh cuộn nền bị modal
/// che không nhận gì. Đóng modal rồi lặp tiếp lần nhấn cũ: nền vẫn không cuộn (đường phím không hồi lại).
#[test]
fn a_modal_over_a_scrollable_background_takes_keys_wheel_and_bar_away_from_it() {
    let mut h = harness(App::new());
    h.press("Tab");
    assert_eq!(h.focused(), Some(bg()));
    arrow_down(&mut h, ButtonState::Pressed, false);
    arrow_down(&mut h, ButtonState::Pressed, true);
    assert_eq!(
        offset(&h, &bg()),
        2.0 * line(),
        "đối chứng: giữ phím cuộn nền"
    );

    h.post([Msg::Open]);
    assert_eq!(h.focused(), Some(inner()), "focus vào modal");
    arrow_down(&mut h, ButtonState::Pressed, true);
    arrow_down(&mut h, ButtonState::Pressed, true);
    assert_eq!(
        offset(&h, &bg()),
        2.0 * line(),
        "lần lặp sau khi modal mở không cuộn ScrollView nền"
    );
    assert_eq!(
        offset(&h, &inner()),
        0.0,
        "lần lặp không chuyển sang ScrollView của modal"
    );

    // ScrollView trong modal: phím (nhấn rồi giữ). PageDown, để ArrowDown của lần nhấn đầu vẫn đang giữ (chưa nhả).
    let page = VIEW_H - line();
    key(&mut h, NamedKey::PageDown, ButtonState::Pressed, false);
    key(&mut h, NamedKey::PageDown, ButtonState::Pressed, true);
    key(&mut h, NamedKey::PageDown, ButtonState::Released, false);
    assert_eq!(
        offset(&h, &inner()),
        2.0 * page,
        "phím cuộn ScrollView trong modal"
    );
    // Con lăn trong modal.
    h.scroll_at(ON_INNER, -3.0);
    assert_eq!(
        offset(&h, &inner()),
        2.0 * page + 3.0 * line(),
        "con lăn cuộn ScrollView trong modal"
    );

    // Con lăn trên ScrollView nền (dưới scrim): nền không cuộn, sự kiện tới app như mọi con lăn không ai nhận.
    let forwarded = h.app().forwarded_scrolls;
    h.scroll_at(ON_BG, -3.0);
    assert_eq!(offset(&h, &bg()), 2.0 * line(), "con lăn không xuyên modal");
    assert_eq!(h.app().forwarded_scrolls, forwarded + 1);

    // Nhấn và kéo trên con trượt nền (bị scrim che): không kéo, không capture; là nhấn lên scrim (phát `on_dismiss`).
    let thumb = centre(bg_thumb(&h));
    let below = Point::new(thumb.x, thumb.y + 30.0);
    h.send(PlatformEvent::PointerMoved { position: thumb });
    assert_ne!(
        h.ui_app().runtime().hovered(),
        Some(&bg()),
        "ScrollView nền không được hover dưới modal"
    );
    mouse(&mut h, ButtonState::Pressed, thumb);
    assert!(
        !h.ui_app()
            .runtime()
            .state(&bg())
            .expect("bg trong runtime")
            .pressed,
        "thanh cuộn nền không nhận nhấn"
    );
    h.send(PlatformEvent::PointerMoved { position: below });
    mouse(&mut h, ButtonState::Released, below);
    assert_eq!(
        offset(&h, &bg()),
        2.0 * line(),
        "kéo con trượt nền không cuộn"
    );
    assert_eq!(h.focused(), Some(inner()), "focus vẫn trong modal");

    // Đóng modal giữa lúc vẫn giữ ArrowDown của lần nhấn đầu (chưa nhả): lần lặp không hồi đường phím cũ.
    h.post([Msg::Close]);
    assert_eq!(h.focused(), Some(bg()), "focus trả về ScrollView nền");
    arrow_down(&mut h, ButtonState::Pressed, true);
    assert_eq!(
        offset(&h, &bg()),
        2.0 * line(),
        "không hồi lại sau khi modal đóng"
    );
    arrow_down(&mut h, ButtonState::Released, false);

    // Đối chứng: không có modal thì đúng điểm đó trên con trượt nền kéo được.
    let thumb = centre(bg_thumb(&h));
    mouse(&mut h, ButtonState::Pressed, thumb);
    h.send(PlatformEvent::PointerMoved {
        position: Point::new(thumb.x, thumb.y + 30.0),
    });
    mouse(
        &mut h,
        ButtonState::Released,
        Point::new(thumb.x, thumb.y + 30.0),
    );
    assert!(
        offset(&h, &bg()) > 2.0 * line(),
        "đối chứng: không có modal thì kéo con trượt nền cuộn nó"
    );
}

/// Đích của `Behavior::Modal` vẫn là scrim: nhấn rồi nhả lên scrim ngay trên thanh cuộn nền phát `on_dismiss` đúng một lần.
#[test]
fn a_click_on_the_covered_background_bar_is_a_click_on_the_scrim() {
    let mut h = harness(App::new());
    h.post([Msg::Open]);
    h.click_at(centre(bg_thumb(&h)));
    assert_eq!(h.app().dismissed, 1);
    assert_eq!(offset(&h, &bg()), 0.0);
}

/// `initial_focus` trong `ScrollView` của modal, bị cắt một phần: modal mở thì widget đó được cuộn vào tầm nhìn (cả
/// vòng focus).
#[test]
fn the_initial_focus_inside_a_scroll_view_is_scrolled_into_view() {
    let mut app = App::new();
    app.initial = Some("r2");
    let mut h = harness(app);
    h.post([Msg::Open]);
    assert_eq!(h.focused(), Some(inner_row(2)));
    // Hàng 2: y 80..120 trong nội dung (vùng nhìn 100); cuộn ít nhất để vòng focus (120 + RING) chạm đáy vùng nhìn.
    assert_eq!(offset(&h, &inner()), 3.0 * ROW_H + RING - VIEW_H);
    let r = h.rect_of(&inner_row(2)).unwrap();
    let view = h.rect_of(&inner()).unwrap();
    assert!(
        r.origin.y >= view.origin.y
            && r.origin.y + r.size.height <= view.origin.y + view.size.height,
        "hàng 2 nằm trong vùng nhìn: {r:?} trong {view:?}"
    );
}

/// ui#86: `initial_focus` nằm dưới nếp gấp cũng được focus và cuộn vào.
#[test]
fn the_initial_focus_below_the_fold_is_focused_and_scrolled_into_view() {
    let mut app = App::new();
    app.initial = Some("r20");
    let mut h = harness(app);
    h.post([Msg::Open]);
    assert_eq!(h.focused(), Some(inner_row(20)));
    assert_eq!(offset(&h, &inner()), 21.0 * ROW_H + RING - VIEW_H);
}

/// Modal không chỉ định `initial_focus`: nút đang thấy được thắng nút nằm trước nó trong cây nhưng ở cuối nội dung dài.
#[test]
fn the_default_initial_focus_prefers_a_visible_widget_over_one_below_the_fold() {
    struct Terms;
    impl Ui for Terms {
        type Msg = ();
        fn update(&mut self, _msg: ()) {}
        fn view(&self) -> Element<()> {
            let text = Element::column(vec![])
                .with_key("text")
                .width(Length::Fixed(100.0))
                .height(Length::Fixed(500.0));
            let body = Element::column(vec![
                Element::scroll_view(vec![text, Element::button("more", ()).with_key("more")])
                    .with_key("terms")
                    .width(Length::Fixed(160.0))
                    .height(Length::Fixed(VIEW_H)),
                Element::button("close", ()).with_key("close"),
            ])
            .with_key("body");
            Element::stack(vec![Element::modal(Modal::new(body)).with_key("dialog")])
        }
    }
    let mut h = Harness::new(Terms, VIEWPORT);
    assert_eq!(
        h.focused(),
        Some(WidgetId::from_keys(["dialog", "body", "close"]))
    );
    h.press("Tab");
    assert_eq!(
        h.focused(),
        Some(WidgetId::from_keys(["dialog", "body", "terms", "more"])),
        "nút dưới nếp gấp vẫn tới được bằng Tab"
    );
}

/// `UiCx::focus` đang chờ thắng widget ban đầu của modal, và yêu cầu cuộn của chính nó không bị focus của modal huỷ.
#[test]
fn a_pending_focus_beats_the_initial_focus_and_keeps_its_own_scroll() {
    let mut app = App::new();
    app.initial = Some("r0");
    let mut h = harness(app);
    h.post([Msg::OpenFocus(2)]);
    assert_eq!(h.focused(), Some(inner_row(2)));
    // Nếu focus của modal (hàng 0) đè yêu cầu cuộn của `UiCx::focus`, độ lệch sẽ là 0.
    assert_eq!(offset(&h, &inner()), 3.0 * ROW_H + RING - VIEW_H);
}

/// `scroll_into_view` của app trong cùng lượt mở modal giữ nguyên (quy tắc 3b): focus vào widget ban đầu, cuộn theo app.
#[test]
fn scroll_into_view_in_the_same_update_wins_over_the_initial_focus_scroll() {
    let mut app = App::new();
    app.initial = Some("r2");
    let mut h = harness(app);
    h.post([Msg::OpenReveal(3)]);
    assert_eq!(h.focused(), Some(inner_row(2)));
    // Hàng 3 (120..160) không focus nên căn theo `rect`: 60; focus của modal (hàng 2) mà thắng thì là 22.
    assert_eq!(offset(&h, &inner()), 4.0 * ROW_H - VIEW_H);
}

/// Modal đóng trả focus về hàng nền đã bị con lăn cuộn khuất một phần: hàng đó được cuộn vào tầm nhìn lại.
#[test]
fn the_focus_restored_on_close_is_scrolled_into_view() {
    let mut app = App::new();
    app.bg_focusable = false;
    let mut h = harness(app);
    h.press("Tab");
    assert_eq!(h.focused(), Some(bg_row(0)));
    // Cuộn 20 dp: hàng 0 (0..40) còn nửa dưới trong vùng nhìn, nên vẫn giữ focus.
    h.send(PlatformEvent::Scroll {
        delta: ScrollDelta::Points { x: 0.0, y: -20.0 },
        position: ON_BG,
    });
    assert_eq!(offset(&h, &bg()), 20.0);
    assert_eq!(h.focused(), Some(bg_row(0)));
    h.post([Msg::Open]);
    assert_eq!(h.focused(), Some(inner()));
    h.post([Msg::Close]);
    assert_eq!(h.focused(), Some(bg_row(0)), "focus trả về hàng 0");
    assert_eq!(offset(&h, &bg()), 0.0, "hàng trả về được cuộn vào tầm nhìn");
}
