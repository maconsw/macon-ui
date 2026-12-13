//! Test của U-LIST: `ListView` (danh sách có nhóm và mục chọn). Golden thanh bên (spec 7.2, sáng/tối), bàn phím (một
//! điểm dừng của Tab, ↑/↓/Home/End, Enter/Space, ←/→ thu/mở nhóm, lần lặp), cuộn mục hoạt động vào khung qua
//! `ScrollIntent` (300 mục, tới mục 250), chuột (nhấp chọn, nhấp đúp kích hoạt, tiêu đề nhóm), vô hiệu, modal, và kiểm
//! tương phản/vùng bấm/cỡ chữ. Thuần CPU: `FakeHost`, đo giả 0,5 em/ký tự, không font, không GPU.
//!
//! Mô hình tham chiếu ngẫu nhiên nằm ở `tests/list_model.rs`. Golden ở `tests/golden/list/`; ghi lại bằng
//! `MACON_UI_UPDATE_GOLDEN=1`.

use std::path::PathBuf;
use std::time::Duration;

use macon_ui::components::{Element, SurfaceRole};
use macon_ui::engine::display_list::{DisplayList, Primitive};
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::input::{ButtonState, Key, Modifiers, NamedKey, PointerButton};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::icons::Icon;
use macon_ui::id::WidgetId;
use macon_ui::layouts::Length;
use macon_ui::runtime::Ui;
use macon_ui::styles::audit_text_contrast;
use macon_ui::testing::{
    Harness, assert_golden, audit_targets, audit_text_sizes, dump_display_list,
};
use macon_ui::themes::{ColorRole, Theme};
use macon_ui::widgets::list::{ListItem, ListSection, ListView};
use macon_ui::widgets::modal::Modal;
use macon_ui::widgets::tabs::StatusBadge;

const VIEWPORT: Size = Size {
    width: 400.0,
    height: 400.0,
};
/// Chiều cao một hàng của theme (`controls.list_row_height`).
const ROW: f32 = 28.0;

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Select(String),
    Activate(String),
    Toggle(String),
    Before,
    After,
    Close,
}

fn select(key: &str) -> Msg {
    Msg::Select(key.to_owned())
}

fn activate(key: &str) -> Msg {
    Msg::Activate(key.to_owned())
}

fn toggle(key: &str) -> Msg {
    Msg::Toggle(key.to_owned())
}

#[derive(Clone)]
struct Sec {
    key: String,
    title: Option<String>,
    collapsed: bool,
    toggles: bool,
    items: Vec<String>,
}

fn sec(key: &str, title: Option<&str>, items: &[&str]) -> Sec {
    Sec {
        key: key.to_owned(),
        title: title.map(str::to_owned),
        collapsed: false,
        toggles: true,
        items: items.iter().map(|s| (*s).to_owned()).collect(),
    }
}

struct App {
    sections: Vec<Sec>,
    selected: Option<String>,
    /// Mọi thông điệp `Select`/`Activate`/`Toggle`/... mà `update` đã nhận, theo thứ tự.
    log: Vec<Msg>,
    view_h: f32,
    dark: bool,
    disabled: bool,
    activates: bool,
    /// Có nút trước và sau danh sách (để thử Tab).
    buttons: bool,
    /// Mục có huy hiệu, chữ phụ và chữ cuối hàng.
    decorated: bool,
    /// Một modal mở phía trên (có một nút `ok`).
    modal: bool,
    /// Có bọc danh sách trong `ScrollView`.
    scrolled: bool,
}

impl App {
    fn new(sections: Vec<Sec>) -> Self {
        Self {
            sections,
            selected: None,
            log: Vec::new(),
            view_h: 280.0,
            dark: false,
            disabled: false,
            activates: true,
            buttons: false,
            decorated: false,
            modal: false,
            scrolled: true,
        }
    }

    fn flat(n: usize) -> Self {
        let keys: Vec<String> = (0..n).map(|i| format!("i{i}")).collect();
        let refs: Vec<&str> = keys.iter().map(String::as_str).collect();
        Self::new(vec![sec("all", None, &refs)])
    }

    fn view_list(&self) -> ListView<Msg> {
        ListView::new(
            self.sections
                .iter()
                .map(|s| {
                    let items = s
                        .items
                        .iter()
                        .map(|k| {
                            let mut item = ListItem::new(k.as_str(), format!("Mục {k}"), select(k))
                                .selected(self.selected.as_deref() == Some(k.as_str()));
                            if self.activates {
                                item = item.on_activate(activate(k));
                            }
                            if self.decorated {
                                item = item
                                    .leading(StatusBadge::new(
                                        Icon::StatusWorking,
                                        ColorRole::Success,
                                        "đang chạy",
                                    ))
                                    .secondary("phụ")
                                    .trailing("(0)");
                            }
                            item
                        })
                        .collect();
                    let mut section =
                        ListSection::new(s.key.as_str(), items).collapsed(s.collapsed);
                    if let Some(title) = &s.title {
                        section = section.title(title.as_str());
                    }
                    if s.toggles {
                        section = section.on_toggle(toggle(&s.key));
                    }
                    section
                })
                .collect(),
        )
    }
}

impl Ui for App {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match &msg {
            Msg::Select(key) => self.selected = Some(key.clone()),
            Msg::Toggle(key) => {
                if let Some(s) = self.sections.iter_mut().find(|s| &s.key == key) {
                    s.collapsed = !s.collapsed;
                }
            }
            Msg::Activate(_) | Msg::Before | Msg::After | Msg::Close => {}
        }
        self.log.push(msg);
    }

    fn theme(&self) -> Theme {
        if self.dark {
            Theme::dark()
        } else {
            Theme::light()
        }
    }

    fn view(&self) -> Element<Msg> {
        let list = Element::list(self.view_list())
            .with_key("list")
            .disabled(self.disabled);
        let body = if self.scrolled {
            Element::scroll_view(vec![list])
                .with_key("sv")
                .width(Length::Fixed(240.0))
                .height(Length::Fixed(self.view_h))
                .surface(SurfaceRole::Surface)
        } else {
            list.width(Length::Fixed(240.0))
        };
        let mut column = Vec::new();
        if self.buttons {
            column.push(Element::button("Trước", Msg::Before).with_key("before"));
        }
        column.push(body);
        if self.buttons {
            column.push(Element::button("Sau", Msg::After).with_key("after"));
        }
        let base = Element::column(column).with_key("main");
        if self.modal {
            let dialog = Modal::new(
                Element::column(vec![Element::button("Ok", Msg::Close).with_key("ok")])
                    .with_key("body"),
            )
            .on_dismiss(Msg::Close);
            Element::stack(vec![base, Element::modal(dialog).with_key("dialog")])
        } else {
            Element::stack(vec![base])
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Tiện ích
// ---------------------------------------------------------------------------------------------

fn list_id() -> WidgetId {
    WidgetId::from_keys(["main", "sv", "list"])
}

fn row(key: &str) -> WidgetId {
    WidgetId::from_keys(["main", "sv", "list", key])
}

fn sv_id() -> WidgetId {
    WidgetId::from_keys(["main", "sv"])
}

fn pt(x: f32, y: f32) -> Point {
    Point::new(x, y)
}

fn harness(app: App) -> Harness<App> {
    Harness::new(app, VIEWPORT)
}

fn active(h: &Harness<App>) -> Option<String> {
    h.ui_app()
        .runtime()
        .state(&list_id())
        .and_then(|state| state.active_item.as_ref())
        .map(|key| key.as_str().to_owned())
}

fn offset(h: &Harness<App>) -> f32 {
    h.ui_app()
        .runtime()
        .scroll_offset(&sv_id())
        .expect("sv có state")
}

fn log(h: &Harness<App>) -> Vec<Msg> {
    h.app().log.clone()
}

fn take_log(h: &mut Harness<App>) -> Vec<Msg> {
    std::mem::take(&mut h.app_mut().log)
}

fn rect(h: &Harness<App>, key: &str) -> Rect {
    h.rect_of(&row(key))
        .unwrap_or_else(|| panic!("hàng {key} không có trong layout"))
}

fn centre(r: Rect) -> Point {
    pt(
        r.origin.x + r.size.width / 2.0,
        r.origin.y + r.size.height / 2.0,
    )
}

/// Vào danh sách bằng Tab (nút đầu tiên theo thứ tự cây nếu `buttons`: nên dùng `focus_list`).
fn focus_list(h: &mut Harness<App>) {
    if h.app().buttons {
        h.press("Tab");
    }
    h.press("Tab");
    assert_eq!(h.focused(), Some(list_id()), "Tab phải vào danh sách");
}

fn press_key(h: &mut Harness<App>, key: NamedKey, times: usize) {
    for _ in 0..times {
        h.key(key);
    }
}

fn repeat_event(key: NamedKey) -> PlatformEvent {
    PlatformEvent::key(
        Key::Named(key),
        ButtonState::Pressed,
        true,
        Modifiers::default(),
    )
}

fn press_event(key: NamedKey) -> PlatformEvent {
    PlatformEvent::key(
        Key::Named(key),
        ButtonState::Pressed,
        false,
        Modifiers::default(),
    )
}

fn release_event(key: NamedKey) -> PlatformEvent {
    PlatformEvent::key(
        Key::Named(key),
        ButtonState::Released,
        false,
        Modifiers::default(),
    )
}

fn button_event(p: Point, state: ButtonState) -> PlatformEvent {
    PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state,
        position: p,
    }
}

fn sidebar(dark: bool) -> App {
    let mut work = sec(
        "here",
        Some("Máy này"),
        &["claude", "pwsh", "build", "test"],
    );
    work.collapsed = false;
    let mut server = sec("srv", Some("server-1 (gđ 2)"), &["web", "db"]);
    server.collapsed = true;
    let mut app = App::new(vec![work, server]);
    app.dark = dark;
    app.selected = Some("pwsh".to_owned());
    app.decorated = true;
    app.view_h = 168.0;
    app
}

fn texts(list: &DisplayList) -> Vec<String> {
    flat(list)
        .into_iter()
        .filter_map(|p| match p {
            Primitive::Text(t) => Some(t.text),
            _ => None,
        })
        .collect()
}

fn flat(list: &DisplayList) -> Vec<Primitive> {
    fn walk(list: &DisplayList, out: &mut Vec<Primitive>) {
        for p in list.iter() {
            match p {
                Primitive::Clip(group) => walk(group.content(), out),
                other => out.push(other.clone()),
            }
        }
    }
    let mut out = Vec::new();
    walk(list, &mut out);
    out
}

fn golden_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/list")
        .join(format!("{name}.txt"))
}

fn assert_clean(list: &DisplayList, theme: &Theme) {
    let contrast = audit_text_contrast(list, theme.colors.background);
    assert!(contrast.is_empty(), "tương phản: {contrast:?}");
    let sizes = audit_text_sizes(list, 12.0);
    assert!(sizes.is_empty(), "cỡ chữ: {sizes:?}");
}

fn golden(name: &str, h: &mut Harness<App>) {
    let theme = h.app().theme();
    let list = h.render().clone();
    assert_clean(&list, &theme);
    assert_golden(golden_path(name), &dump_display_list(&list));
}

/// Hàng tiêu đề nhóm đã vẽ chevron nào (▾ mở, ▸ thu).
fn chevrons(list: &DisplayList) -> Vec<String> {
    texts(list)
        .into_iter()
        .filter(|t| t == "\u{25BE}" || t == "\u{25B8}")
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Golden và kiểm chuẩn nhìn
// ---------------------------------------------------------------------------------------------

#[test]
fn golden_sidebar_light() {
    let mut h = harness(sidebar(false));
    golden("sidebar_light", &mut h);
}

#[test]
fn golden_sidebar_dark() {
    let mut h = harness(sidebar(true));
    golden("sidebar_dark", &mut h);
}

#[test]
fn golden_sidebar_focused_with_active_ring_light_and_dark() {
    for (dark, name) in [
        (false, "sidebar_focused_light"),
        (true, "sidebar_focused_dark"),
    ] {
        let mut h = harness(sidebar(dark));
        focus_list(&mut h);
        h.key(NamedKey::ArrowDown);
        golden(name, &mut h);
    }
}

#[test]
fn the_sidebar_shows_chevrons_status_and_text_for_every_state() {
    let mut h = harness(sidebar(false));
    let list = h.render().clone();
    let all = texts(&list);
    // Nhóm mở ▾, nhóm thu ▸ (icon trạng thái nằm trong cùng danh sách chữ).
    assert_eq!(chevrons(&list), vec!["\u{25BE}", "\u{25B8}"]);
    // Nhóm thu: các mục của nó không có trong cây.
    assert!(!all.iter().any(|t| t.contains("web")), "{all:?}");
    // Mục có chữ phụ nối ngay sau chữ chính (một đoạn chữ), cả hai nằm trong cùng primitive.
    assert!(all.iter().any(|t| t == "Mục claude  phụ"), "{all:?}");
    assert!(all.iter().any(|t| t == "(0)"));
}

#[test]
fn rows_are_list_row_height_and_selection_has_fill_and_bar() {
    let mut h = harness(sidebar(false));
    let list = h.render().clone();
    for key in ["claude", "pwsh", "build", "test"] {
        let r = rect(&h, key);
        assert!((r.size.height - ROW).abs() < 1e-3, "{key}: {r:?}");
    }
    let theme = Theme::light();
    let pwsh = rect(&h, "pwsh");
    let prims = flat(&list);
    let has_fill = prims.iter().any(
        |p| matches!(p, Primitive::Rect(r) if r.rect == pwsh && r.fill == theme.colors.selection),
    );
    assert!(has_fill, "nền `selection` của mục đang chọn");
    let bar = prims.iter().find_map(|p| match p {
        Primitive::Rect(r)
            if r.fill == theme.colors.primary
                && (r.rect.origin.x - pwsh.origin.x).abs() < 1e-3
                && (r.rect.size.width - 2.0).abs() < 1e-3 =>
        {
            Some(r.rect)
        }
        _ => None,
    });
    let bar = bar.expect("vạch trái 2 dp của mục đang chọn");
    assert!((bar.size.height - ROW).abs() < 1e-3);
    // Mục không chọn không có nền selection.
    let claude = rect(&h, "claude");
    assert!(!prims.iter().any(|p| matches!(p, Primitive::Rect(r)
        if r.rect == claude && r.fill == theme.colors.selection)));
}

#[test]
fn touch_targets_contrast_and_text_sizes_pass_in_both_themes() {
    for dark in [false, true] {
        let mut h = harness(sidebar(dark));
        let theme = h.app().theme();
        focus_list(&mut h);
        h.key(NamedKey::ArrowDown);
        let list = h.render().clone();
        assert_clean(&list, &theme);
        let issues = audit_targets(h.ui_app(), &h.interactive_ids(), theme.controls.min_target);
        assert!(issues.is_empty(), "vùng bấm: {issues:?}");
        // Mọi hàng thấy được (và tiêu đề) là widget tương tác: đủ 2 tiêu đề + 4 mục + danh sách.
        assert_eq!(h.interactive_ids().len(), 7, "{:?}", h.interactive_ids());
    }
}

#[test]
fn hover_and_pressed_layers_are_drawn_on_the_row_under_the_pointer() {
    let mut h = harness(sidebar(false));
    let theme = Theme::light();
    let build = rect(&h, "build");
    h.hover(centre(build));
    let hovered = h.render().clone();
    let layer = |list: &DisplayList, alpha: f32| {
        flat(list).iter().any(|p| {
            matches!(p, Primitive::Rect(r)
            if r.rect == build && (r.fill.a - alpha).abs() < 1e-3)
        })
    };
    assert!(layer(&hovered, theme.colors.state_layers.hover));
    h.send(button_event(centre(build), ButtonState::Pressed));
    let pressed = h.render().clone();
    assert!(layer(&pressed, theme.colors.state_layers.pressed));
    h.send(button_event(centre(build), ButtonState::Released));
    h.hover(pt(300.0, 300.0));
    let away = h.render().clone();
    assert!(!layer(&away, theme.colors.state_layers.hover));
}

// ---------------------------------------------------------------------------------------------
// Bàn phím: focus và điều hướng
// ---------------------------------------------------------------------------------------------

#[test]
fn tab_is_one_stop_for_the_whole_list() {
    let mut app = App::new(vec![sec("g", Some("G"), &["a", "b", "c"])]);
    app.buttons = true;
    let mut h = harness(app);
    h.press("Tab");
    assert_eq!(h.focused(), Some(WidgetId::from_keys(["main", "before"])));
    h.press("Tab");
    assert_eq!(h.focused(), Some(list_id()));
    h.press("Tab");
    assert_eq!(
        h.focused(),
        Some(WidgetId::from_keys(["main", "after"])),
        "một lần Tab rời khỏi danh sách"
    );
    h.press("Shift+Tab");
    assert_eq!(h.focused(), Some(list_id()));
    h.press("Shift+Tab");
    assert_eq!(h.focused(), Some(WidgetId::from_keys(["main", "before"])));
    // Hàng không bao giờ nhận focus.
    for key in ["g", "a", "b", "c"] {
        assert_ne!(h.focused(), Some(row(key)));
    }
}

#[test]
fn arrows_move_the_active_item_and_clamp_at_both_ends() {
    let mut h = harness(App::new(vec![sec("g", Some("G"), &["a", "b"])]));
    focus_list(&mut h);
    // Chưa có mục chọn: hàng đầu tiên (tiêu đề) là hoạt động.
    assert_eq!(active(&h).as_deref(), Some("g"));
    h.key(NamedKey::ArrowUp);
    assert_eq!(active(&h).as_deref(), Some("g"), "không quay vòng ở đầu");
    for expect in ["a", "b", "b"] {
        h.key(NamedKey::ArrowDown);
        assert_eq!(active(&h).as_deref(), Some(expect));
    }
    h.key(NamedKey::Home);
    assert_eq!(active(&h).as_deref(), Some("g"));
    h.key(NamedKey::End);
    assert_eq!(active(&h).as_deref(), Some("b"));
    // Chỉ dời mục hoạt động: không phát thông điệp, không đổi mục chọn.
    assert!(log(&h).is_empty(), "{:?}", log(&h));
    assert_eq!(h.app().selected, None);
}

#[test]
fn the_active_item_starts_on_the_selected_item() {
    let mut app = App::new(vec![sec("g", Some("G"), &["a", "b", "c"])]);
    app.selected = Some("b".to_owned());
    let mut h = harness(app);
    focus_list(&mut h);
    assert_eq!(active(&h).as_deref(), Some("b"));
    h.key(NamedKey::ArrowDown);
    assert_eq!(active(&h).as_deref(), Some("c"));
}

#[test]
fn enter_activates_or_falls_back_to_select_and_space_selects() {
    let mut h = harness(App::new(vec![sec("g", None, &["a", "b"])]));
    focus_list(&mut h);
    h.key(NamedKey::Enter);
    assert_eq!(take_log(&mut h), vec![activate("a")]);
    h.key(NamedKey::Space);
    assert_eq!(take_log(&mut h), vec![select("a")]);
    h.app_mut().activates = false;
    h.render();
    h.key(NamedKey::Enter);
    assert_eq!(
        take_log(&mut h),
        vec![select("a")],
        "không có on_activate thì Enter chọn"
    );
}

#[test]
fn left_right_collapse_and_expand_the_section_of_the_active_item() {
    let mut h = harness(App::new(vec![sec("g", Some("G"), &["a", "b"])]));
    focus_list(&mut h);
    press_key(&mut h, NamedKey::ArrowDown, 2);
    assert_eq!(active(&h).as_deref(), Some("b"));
    // ← trên mục: nhảy lên tiêu đề rồi thu nhóm.
    h.key(NamedKey::ArrowLeft);
    assert_eq!(take_log(&mut h), vec![toggle("g")]);
    assert_eq!(active(&h).as_deref(), Some("g"));
    assert!(h.app().sections[0].collapsed);
    let list = h.render().clone();
    assert_eq!(chevrons(&list), vec!["\u{25B8}"]);
    assert!(
        h.rect_of(&row("a")).is_none(),
        "mục của nhóm thu không có trong cây"
    );
    // ← lần nữa khi đã thu: không phát gì (phát nữa sẽ mở lại nhóm).
    h.key(NamedKey::ArrowLeft);
    assert!(take_log(&mut h).is_empty());
    // → mở lại.
    h.key(NamedKey::ArrowRight);
    assert_eq!(take_log(&mut h), vec![toggle("g")]);
    assert!(!h.app().sections[0].collapsed);
    // → khi đã mở: không phát gì.
    h.key(NamedKey::ArrowRight);
    assert!(take_log(&mut h).is_empty());
}

#[test]
fn enter_and_space_on_a_header_toggle_it() {
    let mut h = harness(App::new(vec![sec("g", Some("G"), &["a"])]));
    focus_list(&mut h);
    assert_eq!(active(&h).as_deref(), Some("g"));
    h.key(NamedKey::Enter);
    h.key(NamedKey::Space);
    assert_eq!(take_log(&mut h), vec![toggle("g"), toggle("g")]);
}

#[test]
fn a_section_without_on_toggle_cannot_be_collapsed_by_keys() {
    let mut s = sec("g", Some("G"), &["a"]);
    s.toggles = false;
    let mut h = harness(App::new(vec![s]));
    focus_list(&mut h);
    h.key(NamedKey::ArrowDown);
    h.key(NamedKey::ArrowLeft);
    h.key(NamedKey::Enter);
    h.key(NamedKey::ArrowUp);
    h.key(NamedKey::Enter);
    h.key(NamedKey::ArrowRight);
    let log = take_log(&mut h);
    assert_eq!(log, vec![activate("a")], "chỉ Enter trên mục phát");
    assert_eq!(active(&h).as_deref(), Some("g"));
}

#[test]
fn modifier_keys_and_other_keys_are_swallowed_not_forwarded() {
    let mut h = harness(App::new(vec![sec("g", None, &["a", "b"])]));
    focus_list(&mut h);
    h.press("Ctrl+Down");
    h.press("Alt+Enter");
    h.press("PgDn");
    h.type_text("x");
    assert_eq!(active(&h).as_deref(), Some("a"), "Ctrl+↓ không dời");
    assert!(log(&h).is_empty());
    h.press("Shift+Down");
    assert_eq!(
        active(&h).as_deref(),
        Some("b"),
        "Shift được phép, như ScrollView"
    );
}

// ---------------------------------------------------------------------------------------------
// Lần lặp phím
// ---------------------------------------------------------------------------------------------

#[test]
fn holding_down_arrow_keeps_moving_but_enter_space_and_left_do_not_repeat() {
    let mut h = harness(App::flat(20));
    focus_list(&mut h);
    h.send(press_event(NamedKey::ArrowDown));
    for _ in 0..4 {
        h.send(repeat_event(NamedKey::ArrowDown));
    }
    h.send(release_event(NamedKey::ArrowDown));
    assert_eq!(active(&h).as_deref(), Some("i5"), "1 lần nhấn + 4 lần lặp");

    h.send(press_event(NamedKey::Enter));
    for _ in 0..3 {
        h.send(repeat_event(NamedKey::Enter));
    }
    h.send(release_event(NamedKey::Enter));
    assert_eq!(take_log(&mut h), vec![activate("i5")], "Enter không lặp");

    h.send(press_event(NamedKey::Space));
    h.send(repeat_event(NamedKey::Space));
    h.send(release_event(NamedKey::Space));
    assert_eq!(take_log(&mut h), vec![select("i5")], "Space không lặp");
}

#[test]
fn a_repeat_of_a_key_that_was_not_pressed_on_the_list_does_nothing() {
    let mut h = harness(App::flat(20));
    focus_list(&mut h);
    h.send(repeat_event(NamedKey::ArrowDown));
    assert_eq!(
        active(&h).as_deref(),
        Some("i0"),
        "lần lặp không có lần nhấn bị nuốt"
    );
}

// ---------------------------------------------------------------------------------------------
// Cuộn mục hoạt động vào khung (ScrollIntent)
// ---------------------------------------------------------------------------------------------

#[test]
fn keyboard_scrolls_the_active_item_into_view_300_rows_to_item_250() {
    let mut h = harness(App::flat(300));
    // 10 hàng nhìn thấy (280 dp).
    focus_list(&mut h);
    assert_eq!(offset(&h), 0.0);
    press_key(&mut h, NamedKey::ArrowDown, 250);
    assert_eq!(active(&h).as_deref(), Some("i250"));
    let sv = h.rect_of(&sv_id()).expect("sv");
    let r = rect(&h, "i250");
    assert!(
        r.origin.y >= sv.origin.y - 1e-3
            && r.origin.y + r.size.height <= sv.origin.y + sv.size.height + 1e-3,
        "hàng 250 phải nằm trọn trong khung: {r:?} / {sv:?}"
    );
    // Cuộn ít nhất có thể: đáy hàng 250 trùng đáy khung.
    assert!(
        (offset(&h) - ((250.0 + 1.0) * ROW - 280.0)).abs() < 1e-3,
        "{}",
        offset(&h)
    );
    // Về đầu, về cuối.
    h.key(NamedKey::End);
    assert_eq!(active(&h).as_deref(), Some("i299"));
    assert!((offset(&h) - (300.0 * ROW - 280.0)).abs() < 1e-3);
    h.key(NamedKey::Home);
    assert_eq!(active(&h).as_deref(), Some("i0"));
    assert_eq!(offset(&h), 0.0);
}

#[test]
fn moving_up_scrolls_back_and_stops_exactly_at_the_top_edge() {
    let mut h = harness(App::flat(60));
    focus_list(&mut h);
    h.key(NamedKey::End);
    let end = offset(&h);
    assert!(end > 0.0);
    press_key(&mut h, NamedKey::ArrowUp, 30);
    assert_eq!(active(&h).as_deref(), Some("i29"));
    let sv = h.rect_of(&sv_id()).expect("sv");
    let r = rect(&h, "i29");
    assert!(r.origin.y >= sv.origin.y - 1e-3, "{r:?}");
    assert!(
        (r.origin.y - sv.origin.y).abs() < 1e-3,
        "căn mép trên: {r:?}"
    );
}

#[test]
fn clicking_a_row_does_not_scroll() {
    let mut h = harness(App::flat(100));
    // Cuộn tay tới giữa rồi nhấp một hàng nằm sát đáy khung: không cuộn lại.
    h.scroll_at(pt(100.0, 100.0), -5.0);
    let before = offset(&h);
    assert!(before > 0.0);
    let sv = h.rect_of(&sv_id()).expect("sv");
    let at = pt(100.0, sv.origin.y + sv.size.height - 4.0);
    h.click_at(at);
    assert_eq!(offset(&h), before, "nhấp chuột không cuộn");
    assert_eq!(h.focused(), Some(list_id()));
}

#[test]
fn wheel_over_rows_scrolls_the_scroll_view_and_cancels_the_pending_reveal() {
    let mut h = harness(App::flat(100));
    focus_list(&mut h);
    h.key(NamedKey::ArrowDown);
    h.scroll_at(pt(100.0, 100.0), -3.0);
    assert!(offset(&h) > 0.0, "con lăn trên hàng cuộn ScrollView");
    assert!(log(&h).is_empty(), "con lăn không chọn gì");
}

// ---------------------------------------------------------------------------------------------
// Chuột
// ---------------------------------------------------------------------------------------------

#[test]
fn a_click_selects_focuses_the_list_and_makes_the_row_active() {
    let mut h = harness(App::new(vec![sec("g", Some("G"), &["a", "b", "c"])]));
    h.click(&row("b"));
    assert_eq!(take_log(&mut h), vec![select("b")]);
    assert_eq!(
        h.focused(),
        Some(list_id()),
        "danh sách nhận focus, không phải hàng"
    );
    assert_eq!(active(&h).as_deref(), Some("b"));
    assert_eq!(h.click_count(), 1);
    // Phím tiếp theo đi từ hàng vừa nhấp.
    h.key(NamedKey::ArrowDown);
    assert_eq!(active(&h).as_deref(), Some("c"));
}

#[test]
fn a_double_click_activates_and_a_slow_second_click_selects_again() {
    let mut h = harness(App::new(vec![sec("g", None, &["a", "b"])]));
    h.click(&row("a"));
    h.advance(Duration::from_millis(100));
    h.click(&row("a"));
    assert_eq!(h.click_count(), 2);
    assert_eq!(take_log(&mut h), vec![select("a"), activate("a")]);
    // Lần thứ ba trong chuỗi: lẻ, lại chọn.
    h.advance(Duration::from_millis(100));
    h.click(&row("a"));
    assert_eq!(take_log(&mut h), vec![select("a")]);
    // Quá 500 ms: chuỗi mới, nhấp đơn.
    h.advance(Duration::from_millis(600));
    h.click(&row("a"));
    assert_eq!(h.click_count(), 1);
    assert_eq!(take_log(&mut h), vec![select("a")]);
}

#[test]
fn clicking_two_different_rows_quickly_is_not_a_double_click() {
    let mut h = harness(App::new(vec![sec("g", None, &["a", "b"])]));
    h.click(&row("a"));
    h.click(&row("b"));
    assert_eq!(h.click_count(), 1);
    assert_eq!(take_log(&mut h), vec![select("a"), select("b")]);
}

#[test]
fn a_double_click_without_on_activate_selects_twice() {
    let mut app = App::new(vec![sec("g", None, &["a"])]);
    app.activates = false;
    let mut h = harness(app);
    h.click(&row("a"));
    h.click(&row("a"));
    assert_eq!(take_log(&mut h), vec![select("a"), select("a")]);
}

#[test]
fn clicking_a_header_toggles_once_and_a_double_click_does_not_toggle_back() {
    let mut h = harness(App::new(vec![sec("g", Some("G"), &["a"])]));
    h.click(&row("g"));
    assert_eq!(take_log(&mut h), vec![toggle("g")]);
    assert_eq!(active(&h).as_deref(), Some("g"));
    // Nhóm đã thu; nhấp ngay lần nữa trên tiêu đề (nhấp đúp): không đóng/mở lại.
    h.click(&row("g"));
    assert_eq!(h.click_count(), 2);
    assert!(
        take_log(&mut h).is_empty(),
        "lần nhấp chẵn trên tiêu đề không làm gì"
    );
    h.advance(Duration::from_millis(600));
    h.click(&row("g"));
    assert_eq!(take_log(&mut h), vec![toggle("g")]);
    assert!(!h.app().sections[0].collapsed);
}

#[test]
fn press_on_one_row_and_release_on_another_is_not_a_click() {
    let mut h = harness(App::new(vec![sec("g", None, &["a", "b"])]));
    let (a, b) = (centre(rect(&h, "a")), centre(rect(&h, "b")));
    h.hover(a);
    h.send(button_event(a, ButtonState::Pressed));
    h.hover(b);
    h.send(button_event(b, ButtonState::Released));
    assert!(log(&h).is_empty(), "{:?}", log(&h));
    // Hàng đã nhấn thành mục hoạt động (như focus lúc nhấn), nhưng không chọn.
    assert_eq!(active(&h).as_deref(), Some("a"));
}

#[test]
fn a_long_press_still_counts_the_click_it_started() {
    let mut h = harness(App::new(vec![sec("g", None, &["a"])]));
    h.click(&row("a"));
    take_log(&mut h);
    h.advance(Duration::from_millis(100));
    let a = centre(rect(&h, "a"));
    h.hover(a);
    h.send(button_event(a, ButtonState::Pressed));
    // Giữ quá hạn chuỗi nhấp: số đếm đã ghi lúc nhấn (2), nên nhả vẫn là nhấp đúp.
    h.advance(Duration::from_millis(700));
    h.send(button_event(a, ButtonState::Released));
    assert_eq!(take_log(&mut h), vec![activate("a")]);
}

#[test]
fn the_pointer_is_a_pointer_cursor_over_rows() {
    let mut h = harness(App::new(vec![sec("g", None, &["a"])]));
    h.hover(centre(rect(&h, "a")));
    assert_eq!(
        h.host().cursor(),
        macon_ui::engine::input::CursorIcon::Pointer
    );
}

// ---------------------------------------------------------------------------------------------
// Trạng thái hoạt động theo thay đổi của app
// ---------------------------------------------------------------------------------------------

#[test]
fn a_removed_active_item_falls_back_to_the_selected_then_the_first_row() {
    let mut app = App::new(vec![sec("g", None, &["a", "b", "c"])]);
    app.selected = Some("c".to_owned());
    let mut h = harness(app);
    focus_list(&mut h);
    h.key(NamedKey::ArrowUp);
    assert_eq!(active(&h).as_deref(), Some("b"));
    // App xoá mục hoạt động: về mục đang chọn.
    h.app_mut().sections[0].items.retain(|k| k != "b");
    h.render();
    assert_eq!(active(&h).as_deref(), Some("c"));
    // Không còn mục chọn: hàng đầu.
    h.app_mut().selected = None;
    h.app_mut().sections[0].items.retain(|k| k != "c");
    h.render();
    assert_eq!(active(&h).as_deref(), Some("a"));
    // Danh sách rỗng: không có hàng hoạt động, phím không làm gì (và không panic).
    h.app_mut().sections[0].items.clear();
    h.render();
    assert_eq!(active(&h), None);
    h.key(NamedKey::ArrowDown);
    h.key(NamedKey::Enter);
    assert!(log(&h).is_empty());
}

#[test]
fn collapsing_the_active_items_section_from_the_app_keeps_a_valid_active_row() {
    let mut h = harness(App::new(vec![
        sec("g", Some("G"), &["a", "b"]),
        sec("h", Some("H"), &["c"]),
    ]));
    focus_list(&mut h);
    press_key(&mut h, NamedKey::ArrowDown, 2);
    assert_eq!(active(&h).as_deref(), Some("b"));
    h.app_mut().sections[0].collapsed = true;
    h.render();
    let now = active(&h).expect("luôn có hàng hoạt động");
    assert!(
        h.rect_of(&row(&now)).is_some(),
        "hàng hoạt động {now} phải còn trong cây"
    );
}

#[test]
fn the_ring_is_drawn_inside_the_active_row_only_when_the_list_has_focus() {
    let mut h = harness(App::new(vec![sec("g", None, &["a", "b"])]));
    let theme = Theme::light();
    let ring_of = |list: &DisplayList| -> Vec<Rect> {
        flat(list)
            .iter()
            .filter_map(|p| match p {
                Primitive::Rect(r)
                    if r.border
                        .as_ref()
                        .is_some_and(|b| b.color == theme.colors.focus_ring) =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .collect()
    };
    assert!(
        ring_of(&h.render().clone()).is_empty(),
        "chưa focus: không vòng"
    );
    focus_list(&mut h);
    h.key(NamedKey::ArrowDown);
    let a_ring = ring_of(&h.render().clone());
    assert_eq!(
        a_ring,
        vec![rect(&h, "b")],
        "vòng nằm đúng trên hàng hoạt động"
    );
    h.window_focus(false);
    assert!(
        ring_of(&h.render().clone()).is_empty(),
        "cửa sổ mất focus: không vòng"
    );
    h.window_focus(true);
    assert_eq!(ring_of(&h.render().clone()).len(), 1);
}

// ---------------------------------------------------------------------------------------------
// Vô hiệu, modal, ScrollView
// ---------------------------------------------------------------------------------------------

#[test]
fn a_disabled_list_has_no_focus_no_hover_no_click_and_is_drawn_faded() {
    let mut app = App::new(vec![sec("g", Some("G"), &["a"])]);
    app.disabled = true;
    app.buttons = true;
    let mut h = harness(app);
    h.press("Tab");
    h.press("Tab");
    assert_ne!(
        h.focused(),
        Some(list_id()),
        "danh sách vô hiệu không nhận focus"
    );
    h.click(&row("a"));
    h.click(&row("g"));
    assert!(log(&h).is_empty(), "{:?}", log(&h));
    assert_eq!(active(&h).as_deref(), Some("g"));
    // Mờ đi: chữ có alpha < 1.
    let list = h.render().clone();
    assert!(
        flat(&list).iter().any(
            |p| matches!(p, Primitive::Text(t) if t.text.contains("Mục a") && t.color.a < 1.0)
        )
    );
}

#[test]
fn a_modal_blocks_keys_clicks_and_focus_of_the_list_below_it() {
    let mut app = App::new(vec![sec("g", None, &["a", "b"])]);
    app.modal = true;
    let mut h = harness(app);
    // Focus vào modal, không vào danh sách.
    h.press("Tab");
    assert_eq!(
        h.focused(),
        Some(WidgetId::from_keys(["dialog", "body", "ok"]))
    );
    h.press("Tab");
    assert_ne!(h.focused(), Some(list_id()));
    h.key(NamedKey::ArrowDown);
    h.key(NamedKey::Enter);
    assert_eq!(
        active(&h).as_deref(),
        Some("a"),
        "danh sách dưới modal không nhận phím"
    );
    // Nhấp lên hàng bên dưới (scrim chặn): không chọn.
    let before = take_log(&mut h);
    assert!(before.iter().all(|m| *m == Msg::Close), "{before:?}");
    h.click(&row("a"));
    assert!(take_log(&mut h).iter().all(|m| *m == Msg::Close));
    assert_eq!(h.app().selected, None);
}

#[test]
fn a_modal_opening_during_a_press_cancels_the_row_click() {
    let mut h = harness(App::new(vec![sec("g", None, &["a"])]));
    let a = centre(rect(&h, "a"));
    h.hover(a);
    h.send(button_event(a, ButtonState::Pressed));
    h.app_mut().modal = true;
    h.render();
    h.send(button_event(a, ButtonState::Released));
    assert!(
        !take_log(&mut h).iter().any(|m| matches!(m, Msg::Select(_))),
        "modal mở giữa lúc nhấn và nhả huỷ cú nhấp"
    );
}

#[test]
fn the_list_also_works_without_a_scroll_view() {
    let mut app = App::new(vec![sec("g", Some("G"), &["a", "b"])]);
    app.scrolled = false;
    let mut h = harness(app);
    let id = WidgetId::from_keys(["main", "list"]);
    h.press("Tab");
    assert_eq!(h.focused(), Some(id.clone()));
    h.key(NamedKey::ArrowDown);
    h.key(NamedKey::Enter);
    assert_eq!(take_log(&mut h), vec![activate("a")]);
    h.click(&WidgetId::from_keys(["main", "list", "b"]));
    assert_eq!(take_log(&mut h), vec![select("b")]);
}

#[test]
fn a_row_removed_while_pressed_cancels_the_click() {
    let mut h = harness(App::new(vec![sec("g", None, &["a", "b"])]));
    let a = centre(rect(&h, "a"));
    h.hover(a);
    h.send(button_event(a, ButtonState::Pressed));
    h.app_mut().sections[0].items.retain(|k| k != "a");
    h.render();
    h.send(button_event(a, ButtonState::Released));
    let log = take_log(&mut h);
    assert!(
        !log.contains(&select("a")),
        "hàng bị xoá giữa lúc nhấn và nhả không phát: {log:?}"
    );
}

#[test]
fn keys_pressed_before_a_modal_opens_are_forgotten() {
    let mut h = harness(App::flat(10));
    focus_list(&mut h);
    h.send(press_event(NamedKey::ArrowDown));
    h.app_mut().modal = true;
    h.render();
    h.send(repeat_event(NamedKey::ArrowDown));
    h.send(release_event(NamedKey::ArrowDown));
    assert_eq!(
        active(&h).as_deref(),
        Some("i1"),
        "lần lặp sau khi modal mở không dời danh sách nền"
    );
}

#[test]
fn headers_and_items_share_one_key_namespace_a_clash_is_a_reconcile_error() {
    // Khoá trùng giữa tiêu đề và một mục là khoá trùng giữa anh em: `reconcile` từ chối, như mọi khoá trùng.
    let mut h = harness(App::new(vec![sec("g", Some("G"), &["ok"])]));
    h.app_mut().sections[0].items.push("g".to_owned());
    h.render();
    assert!(h.ui_app().last_error().is_some());
}
