//! Test của U-LIST: `ListView` (danh sách có nhóm và mục chọn). Golden thanh bên (spec 7.2, sáng/tối), bàn phím (một
//! điểm dừng của Tab, ↑/↓/Home/End, Enter/Space, ←/→ thu/mở nhóm, lần lặp), cuộn mục hoạt động vào khung qua
//! `ScrollIntent` (300 mục, tới mục 250), chuột (nhấp chọn, nhấp đúp kích hoạt, tiêu đề nhóm), vô hiệu, modal, và kiểm
//! tương phản/vùng bấm/cỡ chữ. Thuần CPU: `FakeHost`, đo giả 0,5 em/ký tự, không GPU; riêng
//! `a_narrow_row_places_and_cuts_text_by_the_real_font` (U-LIST-MEASURE) đo bằng phông thật đi kèm repo (Be Vietnam Pro).
//!
//! Mô hình tham chiếu ngẫu nhiên nằm ở `mod model` (gần cuối tệp này), phép đo hiệu năng (`#[ignore]`) ở cuối cùng. Golden ở `tests/golden/list/`; ghi lại bằng
//! `MACON_UI_UPDATE_GOLDEN=1`.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use macon_ui::components::{Element, SurfaceRole, TextRole};
use macon_ui::engine::display_list::{ClipShape, DisplayList, Primitive, TextPrimitive};
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::input::{ButtonState, Key, Modifiers, NamedKey, PointerButton};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::engine::text::TextSystem;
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
    /// Chữ ngắn của huy hiệu (chỉ khi `decorated`).
    badge_text: Option<&'static str>,
    /// Độ rộng của danh sách (dp).
    list_width: f32,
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
            badge_text: None,
            list_width: 240.0,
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
                                let mut badge = StatusBadge::new(
                                    Icon::StatusWorking,
                                    ColorRole::Success,
                                    "đang chạy",
                                );
                                if let Some(text) = self.badge_text {
                                    badge = badge.text(text);
                                }
                                item = item.leading(badge).secondary("phụ").trailing("(0)");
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
                .width(Length::Fixed(self.list_width))
                .height(Length::Fixed(self.view_h))
                .surface(SurfaceRole::Surface)
        } else {
            list.width(Length::Fixed(self.list_width))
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

/// Mọi chữ đã vẽ cùng vùng clip có hiệu lực của nó: giao các nhóm clip bao nó (`None`: không nhóm clip nào).
fn clipped_texts(list: &DisplayList) -> Vec<(TextPrimitive, Option<Rect>)> {
    fn intersect(a: Rect, b: Rect) -> Rect {
        let left = a.origin.x.max(b.origin.x);
        let top = a.origin.y.max(b.origin.y);
        let right = (a.origin.x + a.size.width).min(b.origin.x + b.size.width);
        let bottom = (a.origin.y + a.size.height).min(b.origin.y + b.size.height);
        Rect::new(
            Point::new(left, top),
            Size::new((right - left).max(0.0), (bottom - top).max(0.0)),
        )
    }
    fn walk(list: &DisplayList, clip: Option<Rect>, out: &mut Vec<(TextPrimitive, Option<Rect>)>) {
        for p in list.iter() {
            match p {
                Primitive::Clip(group) => {
                    let ClipShape::Rect(shape) = *group.shape() else {
                        panic!("hình clip lạ");
                    };
                    let inner = clip.map_or(shape, |c| intersect(c, shape));
                    walk(group.content(), Some(inner), out);
                }
                Primitive::Text(t) => out.push((t.clone(), clip)),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(list, None, &mut out);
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

/// Hàng hẹp (140 dp) có huy hiệu chữ dài cùng chữ cuối hàng (Codex list-r2 #2): vùng chữ huy hiệu dừng trước chữ cuối hàng,
/// chữ chính bị cắt trước. Golden chỉ của lần sửa này.
#[test]
fn golden_narrow_row_with_a_long_badge_and_a_trailing_text_light() {
    let mut app = sidebar(false);
    app.badge_text = Some("đang build rất lâu");
    app.list_width = 140.0;
    let mut h = harness(app);
    golden("narrow_badge_trailing_light", &mut h);
}

/// Phông thật đi kèm repo (Be Vietnam Pro, của `examples/gallery_render`): đo tất định, không cần phông hệ thống.
const REAL_FONT: &[u8] =
    include_bytes!("../examples/gallery_render/fonts/BeVietnamPro-Regular.ttf");

fn real_font() -> TextSystem {
    TextSystem::with_font_data(REAL_FONT.to_vec()).expect("nạp được Be Vietnam Pro")
}

/// U-LIST-MEASURE: hàng hẹp (140 dp) có huy hiệu chữ dài và chữ cuối hàng, đo bằng **phông thật** qua `UiApp` (cùng đường
/// đo với ô nhập). Chữ cuối hàng nguyên vẹn, kết thúc sát mép phải theo bề rộng thật của nó (không phải 0,5 em mỗi ký tự);
/// chữ huy hiệu bị cắt ở ranh giới grapheme, vừa vùng của nó và không chạm chữ cuối hàng; chữ chính không còn chỗ thì
/// không vẽ.
#[test]
fn a_narrow_row_places_and_cuts_text_by_the_real_font() {
    let mut app = sidebar(false);
    let badge = "đang build rất lâu";
    app.badge_text = Some(badge);
    app.list_width = 140.0;
    let theme = app.theme();
    let mut h = Harness::builder(app, VIEWPORT).measure(real_font()).start();
    let list = h.render().clone();
    let caption = theme.typography.style_for(TextRole::Caption);
    let mut font = real_font();
    let trailing_width = font.measure("(0)", &caption).width;
    assert!(
        (trailing_width - 3.0 * caption.size * 0.5).abs() > 0.5,
        "phông thật phải khác số đo danh nghĩa: {trailing_width}"
    );
    let right = 140.0 - theme.spacing.sm;
    // Giữ clip của từng chữ (Codex list-measure-r1 #3): chữ huy hiệu phải vừa clip **của chính nó** (kết thúc ở
    // `mép trái chữ cuối hàng - gap`), không chỉ chưa chạm chữ cuối hàng.
    let clipped = clipped_texts(&list);
    let primitives: Vec<_> = clipped.iter().map(|(t, _)| t.clone()).collect();
    let trailing: Vec<_> = primitives.iter().filter(|t| t.text == "(0)").collect();
    assert_eq!(trailing.len(), 4, "mỗi mục một chữ cuối hàng nguyên vẹn");
    for t in &trailing {
        let end = t.origin.x + trailing_width;
        assert!(
            end <= right + 1e-3 && right - end < 1.0,
            "chữ cuối hàng kết thúc ở {end}, mép phải {right}"
        );
    }
    let cut: Vec<_> = clipped
        .iter()
        .filter(|(t, _)| {
            t.text != badge && badge.starts_with(t.text.as_str()) && !t.text.is_empty()
        })
        .collect();
    assert_eq!(
        cut.len(),
        4,
        "chữ huy hiệu bị cắt ở mỗi mục: {primitives:?}"
    );
    for (t, clip) in &cut {
        assert_eq!(
            macon_ui::engine::text_index::is_grapheme_boundary(badge, t.text.len()),
            Ok(true),
            "cắt giữa một grapheme: {:?}",
            t.text
        );
        let end = t.origin.x + font.measure(&t.text, &caption).width;
        let trailing_x = trailing
            .iter()
            .find(|r| (r.origin.y - t.origin.y).abs() < 1.0)
            .expect("cùng hàng")
            .origin
            .x;
        assert!(
            end <= trailing_x,
            "chữ huy hiệu {:?} (tới {end}) chạm chữ cuối hàng ({trailing_x})",
            t.text
        );
        // Bề rộng tiền tố đã vẽ (số đo thật của cả tiền tố) không vượt mép phải clip của chính huy hiệu: không grapheme
        // nào bị clip cắt ngang. Sai số 0,01 dp cho chênh lệch giữa số đo cả chuỗi và số đo theo đoạn của bảng.
        let clip = clip.expect("chữ huy hiệu có clip");
        let clip_right = clip.origin.x + clip.size.width;
        assert!(
            end <= clip_right + 0.01,
            "chữ huy hiệu {:?} (tới {end}) vượt clip của nó {clip:?} (mép phải {clip_right})",
            t.text
        );
        assert!(
            clip_right <= trailing_x,
            "clip huy hiệu {clip:?} chạm chữ cuối hàng ({trailing_x})"
        );
    }
    assert!(
        !primitives.iter().any(|t| t.text.starts_with("Mục")),
        "chữ chính không còn chỗ thì không vẽ"
    );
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
fn a_held_left_collapses_once_and_the_repeats_change_nothing() {
    let mut h = harness(App::new(vec![sec("g", Some("G"), &["a", "b"])]));
    focus_list(&mut h);
    h.key(NamedKey::ArrowDown);
    assert_eq!(active(&h).as_deref(), Some("a"));
    h.send(press_event(NamedKey::ArrowLeft));
    for _ in 0..3 {
        h.send(repeat_event(NamedKey::ArrowLeft));
    }
    h.send(release_event(NamedKey::ArrowLeft));
    assert_eq!(take_log(&mut h), vec![toggle("g")], "một lần thu nhóm");
    assert_eq!(
        active(&h).as_deref(),
        Some("g"),
        "mục hoạt động nhảy lên tiêu đề"
    );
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
fn a_row_scrolled_out_of_view_or_disabled_while_pressed_cancels_the_click() {
    // Cuộn khỏi khung: hàng nhấn nằm ngoài clip ở khung sau (vùng rỗng) nên mất capture; nhả đúng chỗ cũ rơi vào hàng khác.
    let mut h = harness(App::flat(300));
    let p = centre(rect(&h, "i0"));
    h.hover(p);
    h.send(button_event(p, ButtonState::Pressed));
    h.scroll_at(pt(100.0, 100.0), -20.0);
    h.render();
    assert!(offset(&h) > 0.0, "đã cuộn thật");
    h.send(button_event(p, ButtonState::Released));
    assert!(log(&h).is_empty(), "không cú nhấp nào: {:?}", log(&h));

    // Vô hiệu giữa lúc nhấn và nhả.
    let mut h = harness(App::new(vec![sec("g", None, &["a"])]));
    let a = centre(rect(&h, "a"));
    h.hover(a);
    h.send(button_event(a, ButtonState::Pressed));
    h.app_mut().disabled = true;
    h.render();
    h.send(button_event(a, ButtonState::Released));
    assert!(log(&h).is_empty(), "{:?}", log(&h));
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

// ---------------------------------------------------------------------------------------------
// Chỉ hàng giao với clip được vẽ; cửa sổ mất focus giữa nhấn và nhả
// ---------------------------------------------------------------------------------------------

#[test]
fn only_rows_intersecting_the_clip_are_painted() {
    let mut h = harness(App::flat(300));
    let list = h.render().clone();
    let rows = texts(&list)
        .into_iter()
        .filter(|t| t.starts_with("Mục "))
        .count();
    assert_eq!(rows, 10, "280 dp / 28 dp = 10 hàng thấy được trong 300");
    h.scroll_at(pt(100.0, 100.0), -3.0);
    let scrolled = h.render().clone();
    let rows = texts(&scrolled)
        .into_iter()
        .filter(|t| t.starts_with("Mục "))
        .count();
    assert!(rows == 10 || rows == 11, "{rows}");
}

#[test]
fn losing_window_focus_between_press_and_release_cancels_the_click() {
    let mut h = harness(App::new(vec![sec("g", None, &["a"])]));
    let a = centre(rect(&h, "a"));
    h.hover(a);
    h.send(button_event(a, ButtonState::Pressed));
    h.window_focus(false);
    h.window_focus(true);
    h.send(button_event(a, ButtonState::Released));
    assert!(log(&h).is_empty(), "{:?}", log(&h));
    // Lần nhấp sau đó vẫn bình thường và là nhấp đơn (chuỗi nhấp đã bị cắt).
    h.click(&row("a"));
    assert_eq!(h.click_count(), 1);
    assert_eq!(take_log(&mut h), vec![select("a")]);
}

// ---------------------------------------------------------------------------------------------
// Chuỗi nhấp: lần nhấn bị huỷ không để lại gì (Codex list-r1 #1)
// ---------------------------------------------------------------------------------------------

/// Mọi cách một lần nhấn trên hàng có thể bị huỷ giữa nhấn và nhả.
#[derive(Debug, Clone, Copy)]
enum Cancel {
    ReleaseOutsideTheList,
    ReleaseOnAnotherRow,
    LostRelease,
    ModalOpens,
    RowRemoved,
    RowScrolledAway,
    Disabled,
    WindowFocusLost,
}

const ALL_CANCELS: [Cancel; 8] = [
    Cancel::ReleaseOutsideTheList,
    Cancel::ReleaseOnAnotherRow,
    Cancel::LostRelease,
    Cancel::ModalOpens,
    Cancel::RowRemoved,
    Cancel::RowScrolledAway,
    Cancel::Disabled,
    Cancel::WindowFocusLost,
];

/// Nhấn hàng `first` (`a`), huỷ bằng `how`, rồi trong hạn 500 ms nhấp hàng `a`: là **một** cú nhấp đơn (`select`), không bao giờ
/// `activate` (lần 2 của một chuỗi chưa từng hoàn tất), và số đếm là 1.
fn press_cancel_then_click(how: Cancel) {
    let flat = matches!(how, Cancel::RowScrolledAway);
    let mut h = harness(if flat {
        App::flat(300)
    } else {
        App::new(vec![sec("g", None, &["a", "b"])])
    });
    let target = if flat { "i0" } else { "a" };
    let p = centre(rect(&h, target));
    let other = centre(rect(&h, if flat { "i1" } else { "b" }));
    let outside = pt(380.0, 380.0);
    h.hover(p);
    h.send(button_event(p, ButtonState::Pressed));
    h.advance(Duration::from_millis(50));
    match how {
        Cancel::ReleaseOutsideTheList => {
            h.hover(outside);
            h.send(button_event(outside, ButtonState::Released));
        }
        Cancel::ReleaseOnAnotherRow => {
            h.hover(other);
            h.send(button_event(other, ButtonState::Released));
        }
        Cancel::LostRelease => {
            // Lần nhả bị mất (ngoài cửa sổ): lần nhấn kế tiếp huỷ lần nhấn cũ, rồi nhả ra ngoài.
            h.send(button_event(p, ButtonState::Pressed));
            h.hover(outside);
            h.send(button_event(outside, ButtonState::Released));
        }
        Cancel::ModalOpens => {
            h.app_mut().modal = true;
            h.render();
            h.send(button_event(p, ButtonState::Released));
            h.app_mut().modal = false;
            h.render();
        }
        Cancel::RowRemoved => {
            h.app_mut().sections[0].items.retain(|k| k != "a");
            h.render();
            h.send(button_event(p, ButtonState::Released));
            h.app_mut().sections[0].items.insert(0, "a".into());
            h.render();
        }
        Cancel::RowScrolledAway => {
            h.scroll_at(pt(100.0, 100.0), -20.0);
            h.render();
            h.send(button_event(p, ButtonState::Released));
            h.scroll_at(pt(100.0, 100.0), 40.0);
            h.render();
        }
        Cancel::Disabled => {
            h.app_mut().disabled = true;
            h.render();
            h.send(button_event(p, ButtonState::Released));
            h.app_mut().disabled = false;
            h.render();
        }
        Cancel::WindowFocusLost => {
            h.window_focus(false);
            h.window_focus(true);
            h.send(button_event(p, ButtonState::Released));
        }
    }
    take_log(&mut h);
    h.advance(Duration::from_millis(100));
    h.click(&row(target));
    assert_eq!(
        take_log(&mut h),
        vec![select(target)],
        "{how:?}: nhấp trong hạn sau lần nhấn bị huỷ phải là nhấp đơn (chọn), không phải nhấp đúp"
    );
    assert_eq!(h.click_count(), 1, "{how:?}: chuỗi bắt đầu lại từ 1");
    // Cú nhấp hoàn tất ngay sau đó vẫn mở chuỗi bình thường.
    h.advance(Duration::from_millis(100));
    h.click(&row(target));
    assert_eq!(take_log(&mut h), vec![activate(target)], "{how:?}");
}

#[test]
fn a_press_cancelled_any_way_leaves_no_chain_for_the_next_click() {
    for how in ALL_CANCELS {
        press_cancel_then_click(how);
    }
}

#[test]
fn a_cancelled_press_after_a_completed_click_drops_the_chain_instead_of_resuming_it() {
    // Nhấp hoàn tất (chuỗi lần 1), rồi hai lần nhấn nhả ra ngoài: chuỗi về `Idle` ở lần huỷ đầu. (Nếu lần nhấn bị huỷ vẫn
    // tăng chuỗi thì nhấp kế tiếp là lần 4, chẵn, và kích hoạt.)
    let mut h = harness(App::new(vec![sec("g", None, &["a"])]));
    let a = centre(rect(&h, "a"));
    let outside = pt(380.0, 380.0);
    h.click(&row("a"));
    for _ in 0..2 {
        h.advance(Duration::from_millis(100));
        h.hover(a);
        h.send(button_event(a, ButtonState::Pressed));
        h.hover(outside);
        h.send(button_event(outside, ButtonState::Released));
    }
    take_log(&mut h);
    h.advance(Duration::from_millis(100));
    h.click(&row("a"));
    assert_eq!(take_log(&mut h), vec![select("a")]);
    assert_eq!(h.click_count(), 1);
}

/// Mô hình tham chiếu của chuỗi nhấp trên hàng: viết lại từ **bảng trạng thái** (`Idle` / `Pressed(hàng, n)` /
/// `Completed(hàng, n, lúc)`, giờ ảo tính bằng ms; chuỗi hết hạn khi `now >= lúc + 500`), không dùng mã của widget. PRNG
/// xorshift tự viết, hạt cố định. So sau **mỗi** thao tác: nhật ký thông điệp (lẻ chọn, chẵn kích hoạt) và số đếm dự kiến
/// của lần nhấn gần nhất.
mod click_model {
    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum State {
        Idle,
        Pressed(usize, u32),
        Completed(usize, u32, u64),
    }

    #[derive(Clone, Copy, Debug)]
    enum Target {
        Row(usize),
        Outside,
    }

    #[derive(Clone, Copy, Debug)]
    enum Op {
        Press(Target),
        Release(Target),
        Advance(u64),
        WindowFocusLost,
    }

    /// Mô hình: trạng thái chuỗi, giờ ảo, thông điệp mong đợi, số đếm dự kiến gần nhất.
    #[derive(Default)]
    pub struct Model {
        state: Option<State>,
        now: u64,
        pub expected: Vec<Msg>,
        last_count: u32,
        pub completions: usize,
        pub activations: usize,
        pub cancels_of_pressed: usize,
        pub expiries: usize,
    }

    const KEYS: [&str; 2] = ["a", "b"];

    impl Model {
        fn state(&self) -> State {
            self.state.unwrap_or(State::Idle)
        }

        /// Chuỗi đã hết hạn lúc `now` thì về `Idle` (hẹn giờ 500 ms bắn khi đến hạn, `<=`).
        fn expire(&mut self) {
            if let State::Completed(_, _, at) = self.state()
                && self.now >= at + 500
            {
                self.state = Some(State::Idle);
                self.expiries += 1;
            }
        }

        fn apply(&mut self, op: Op) {
            match op {
                Op::Advance(ms) => {
                    self.now += ms;
                    self.expire();
                }
                Op::WindowFocusLost => {
                    if matches!(self.state(), State::Pressed(..)) {
                        self.cancels_of_pressed += 1;
                    }
                    self.state = Some(State::Idle);
                }
                Op::Press(Target::Outside) => {
                    // Không có đích đếm nhấp: cắt chuỗi.
                    self.state = Some(State::Idle);
                }
                Op::Press(Target::Row(r)) => {
                    let count = match self.state() {
                        State::Completed(row, n, _) if row == r => n + 1,
                        // Nhấn khi đang `Pressed` (nhả bị mất) huỷ lần nhấn cũ; hàng khác hay `Idle` là lần 1.
                        State::Idle | State::Pressed(..) | State::Completed(..) => 1,
                    };
                    self.last_count = count;
                    self.state = Some(State::Pressed(r, count));
                }
                Op::Release(target) => {
                    let State::Pressed(row, n) = self.state() else {
                        // Không có lần nhấn đang giữ: nhả lạc, không đụng chuỗi.
                        return;
                    };
                    match target {
                        Target::Row(r) if r == row => {
                            self.completions += 1;
                            let key = KEYS[row];
                            if n.is_multiple_of(2) {
                                self.activations += 1;
                                self.expected.push(activate(key));
                            } else {
                                self.expected.push(select(key));
                            }
                            self.state = Some(State::Completed(row, n, self.now));
                        }
                        Target::Row(_) | Target::Outside => {
                            self.cancels_of_pressed += 1;
                            self.state = Some(State::Idle);
                        }
                    }
                }
            }
        }
    }

    fn pick(rng: &mut super::model::Rng) -> Op {
        let target = |rng: &mut super::model::Rng| match rng.below(5) {
            0 | 1 => Target::Row(0),
            2 | 3 => Target::Row(1),
            _ => Target::Outside,
        };
        match rng.below(10) {
            0..=3 => Op::Press(target(rng)),
            4..=7 => Op::Release(target(rng)),
            8 => Op::Advance([0, 1, 100, 300, 499, 500, 501, 700][rng.below(8)]),
            _ => {
                if rng.chance(30) {
                    Op::WindowFocusLost
                } else {
                    Op::Advance(1)
                }
            }
        }
    }

    pub fn run(seed: u64, ops: usize, totals: &mut Model) {
        let mut rng = super::model::Rng::new(seed);
        let mut h = harness(App::new(vec![sec("g", None, &KEYS)]));
        let points = [
            centre(rect(&h, "a")),
            centre(rect(&h, "b")),
            pt(380.0, 380.0),
        ];
        let at = |t: Target| match t {
            Target::Row(r) => points[r],
            Target::Outside => points[2],
        };
        let mut model = Model::default();
        for step in 0..ops {
            let op = pick(&mut rng);
            match op {
                Op::Press(t) => {
                    h.hover(at(t));
                    h.send(button_event(at(t), ButtonState::Pressed));
                }
                Op::Release(t) => {
                    h.hover(at(t));
                    h.send(button_event(at(t), ButtonState::Released));
                }
                Op::Advance(ms) => {
                    h.advance(Duration::from_millis(ms));
                }
                Op::WindowFocusLost => {
                    h.window_focus(false);
                    h.window_focus(true);
                }
            }
            model.apply(op);
            let when = format!("seed {seed}, bước {step}: {op:?}");
            assert_eq!(h.app().log, model.expected, "{when}: thông điệp");
            if matches!(op, Op::Press(Target::Row(_))) {
                assert_eq!(h.click_count(), model.last_count, "{when}: số đếm");
            }
        }
        totals.completions += model.completions;
        totals.activations += model.activations;
        totals.cancels_of_pressed += model.cancels_of_pressed;
        totals.expiries += model.expiries;
    }
}

#[test]
fn random_click_sequences_agree_with_the_chain_state_table() {
    let mut totals = click_model::Model::default();
    for seed in 1..=300u64 {
        click_model::run(seed, 50, &mut totals);
    }
    // Kịch bản thật sự chạm mọi nhánh của bảng.
    assert!(
        totals.completions > 500,
        "cú nhấp hoàn tất: {}",
        totals.completions
    );
    assert!(totals.activations > 50, "nhấp đúp: {}", totals.activations);
    assert!(
        totals.cancels_of_pressed > 500,
        "nhấn bị huỷ: {}",
        totals.cancels_of_pressed
    );
    assert!(totals.expiries > 50, "hết hạn: {}", totals.expiries);
}

// ---------------------------------------------------------------------------------------------
// Mô hình tham chiếu ngẫu nhiên
// ---------------------------------------------------------------------------------------------

/// Mô hình viết lại từ **quy tắc** (mục "Trạng thái", "Bàn phím", "Chuột" của `widgets::list`), không dùng mã của widget:
/// danh sách hàng phẳng (tiêu đề + mục), hàng hoạt động theo khoá, thông điệp mong đợi. PRNG xorshift tự viết, hạt cố định.
/// So sau **mỗi** thao tác: hàng hoạt động, nhật ký thông điệp, mục chọn, trạng thái thu/mở, hình học của hàng, vòng focus,
/// và (với thao tác bàn phím) hàng hoạt động nằm trọn trong khung cuộn.
mod model {
    use super::*;

    pub struct Rng(u64);

    impl Rng {
        pub fn new(seed: u64) -> Self {
            Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
        }

        pub fn next(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x >> 12;
            x ^= x << 25;
            x ^= x >> 27;
            self.0 = x;
            x.wrapping_mul(0x2545_F491_4F6C_DD1D)
        }

        pub fn below(&mut self, n: usize) -> usize {
            (self.next() % n.max(1) as u64) as usize
        }

        pub fn chance(&mut self, percent: u64) -> bool {
            self.next() % 100 < percent
        }
    }

    #[derive(Clone, Debug)]
    struct Entry {
        key: String,
        header: bool,
        /// Chỉ tiêu đề: đang thu / có `on_toggle`.
        collapsed: bool,
        toggles: bool,
        /// Chỉ mục: thuộc nhóm có tiêu đề.
        grouped: bool,
        selected: bool,
    }

    /// Hàng phẳng của danh sách theo dữ liệu của app (`sections`, `selected`).
    fn entries(sections: &[Sec], selected: &Option<String>) -> Vec<Entry> {
        let mut out = Vec::new();
        for s in sections {
            let grouped = s.title.is_some();
            if grouped {
                out.push(Entry {
                    key: s.key.clone(),
                    header: true,
                    collapsed: s.collapsed,
                    toggles: s.toggles,
                    grouped: false,
                    selected: false,
                });
            }
            if grouped && s.collapsed {
                continue;
            }
            for k in &s.items {
                out.push(Entry {
                    key: k.clone(),
                    header: false,
                    collapsed: false,
                    toggles: false,
                    grouped,
                    selected: selected.as_deref() == Some(k.as_str()),
                });
            }
        }
        out
    }

    pub struct Model {
        pub sections: Vec<Sec>,
        pub selected: Option<String>,
        /// Khoá hàng hoạt động đã lưu (đã qua chốt khung).
        pub stored: Option<String>,
        pub focused: bool,
        /// Điểm dừng của Tab đang focus: 0 không, 1 nút trước, 2 danh sách, 3 nút sau.
        pub stop: u8,
        /// Vòng focus hiện (khi danh sách có focus): lần đổi focus hay phím gần nhất là của bàn phím, không phải cú nhấp.
        pub ring: bool,
        pub expected: Vec<Msg>,
        next_key: usize,
        /// Số lần mỗi nhánh (phím × kết quả) của `key` đã chạy (xem `Cov`).
        pub cov: Cov,
    }

    /// Bộ đếm phủ: (tên phím, nhánh) -> số lần mô hình đi qua nhánh đó. Nhánh là kết quả quan sát được của một phím
    /// (dời, bị kẹp ở biên, bật/tắt nhóm, kích hoạt, chọn, hoặc không làm gì kèm lý do).
    pub type Cov = BTreeMap<(&'static str, &'static str), usize>;

    pub fn key_name(key: NamedKey) -> &'static str {
        match key {
            NamedKey::ArrowUp => "ArrowUp",
            NamedKey::ArrowDown => "ArrowDown",
            NamedKey::Home => "Home",
            NamedKey::End => "End",
            NamedKey::Enter => "Enter",
            NamedKey::Space => "Space",
            NamedKey::ArrowLeft => "ArrowLeft",
            NamedKey::ArrowRight => "ArrowRight",
            _ => unreachable!("phím ngoài tập thử"),
        }
    }

    /// Mọi ô (phím × nhánh) mà kịch bản ngẫu nhiên **phải** chạm tới. Danh sách rỗng (`EMPTY`) không có trong đây: kịch bản
    /// ngẫu nhiên không bao giờ để một danh sách rỗng có focus (xem `run`), nên nhánh đó do test xác định phủ.
    pub const EXPECTED: &[(&str, &str)] = &[
        ("ArrowUp", "moved"),
        ("ArrowUp", "clamped at the first row"),
        ("ArrowDown", "moved"),
        ("ArrowDown", "clamped at the last row"),
        ("Home", "moved"),
        ("Home", "already on the first row"),
        ("End", "moved"),
        ("End", "already on the last row"),
        ("Enter", "activates the item"),
        ("Enter", "toggles the group"),
        ("Enter", "header without on_toggle: nothing"),
        ("Space", "selects the item"),
        ("Space", "toggles the group"),
        ("Space", "header without on_toggle: nothing"),
        ("ArrowLeft", "collapses the header"),
        ("ArrowLeft", "item jumps to its header and collapses"),
        ("ArrowLeft", "collapsed header: nothing"),
        ("ArrowLeft", "header without on_toggle: nothing"),
        ("ArrowLeft", "item whose header has no on_toggle: nothing"),
        ("ArrowLeft", "ungrouped item: nothing"),
        ("ArrowRight", "expands the header"),
        ("ArrowRight", "collapsed header without on_toggle: nothing"),
        ("ArrowRight", "expanded header: nothing"),
        ("ArrowRight", "item: nothing"),
    ];

    /// Nhánh của một phím trên danh sách rỗng (mô hình trả `false`, không có hàng nào để dời).
    pub const EMPTY: &str = "empty list: nothing";

    impl Model {
        pub fn new(rng: &mut Rng) -> (Self, App) {
            let mut next_key = 0;
            let mut sections = Vec::new();
            for s in 0..=rng.below(3) {
                let titled = rng.chance(70);
                let items = (0..rng.below(6))
                    .map(|_| {
                        next_key += 1;
                        format!("k{next_key}")
                    })
                    .collect();
                sections.push(Sec {
                    key: format!("s{s}"),
                    title: titled.then(|| format!("Nhóm {s}")),
                    collapsed: titled && rng.chance(20),
                    toggles: rng.chance(80),
                    items,
                });
            }
            let mut app = App::new(sections.clone());
            app.buttons = true;
            app.view_h = 140.0;
            let mut model = Self::with(sections, None);
            model.next_key = next_key;
            (model, app)
        }

        /// Mô hình trên dữ liệu cho trước (không ngẫu nhiên): để test xác định dựng cùng trạng thái cho mô hình và widget.
        pub fn with(sections: Vec<Sec>, selected: Option<String>) -> Self {
            Self {
                sections,
                selected,
                stored: None,
                focused: false,
                stop: 0,
                ring: true,
                expected: Vec::new(),
                next_key: 0,
                cov: Cov::new(),
            }
        }

        fn rows(&self) -> Vec<Entry> {
            entries(&self.sections, &self.selected)
        }

        /// Hàng hoạt động theo quy tắc: khoá đã lưu nếu còn; không thì mục chọn đầu tiên; không thì hàng đầu.
        fn resolve(&self) -> Option<usize> {
            let rows = self.rows();
            self.stored
                .as_ref()
                .and_then(|k| rows.iter().position(|r| &r.key == k))
                .or_else(|| rows.iter().position(|r| r.selected))
                .or_else(|| (!rows.is_empty()).then_some(0))
        }

        /// Chốt khung: giá trị lưu thành hàng hoạt động đã giải quyết.
        pub fn settle(&mut self) {
            self.stored = self.resolve().map(|i| self.rows()[i].key.clone());
        }

        /// Điểm dừng kế tiếp (`back`: lùi) của Tab, quay vòng; danh sách rỗng không phải điểm dừng.
        pub fn tab(&self, back: bool) -> u8 {
            let stops: Vec<u8> = if self.rows().is_empty() {
                vec![1, 3]
            } else {
                vec![1, 2, 3]
            };
            let at = stops.iter().position(|s| *s == self.stop);
            let n = stops.len();
            match (at, back) {
                (Some(i), false) => stops[(i + 1) % n],
                (Some(i), true) => stops[(i + n - 1) % n],
                (None, false) => stops[0],
                (None, true) => stops[n - 1],
            }
        }

        pub fn active(&self) -> Option<String> {
            self.stored.clone()
        }

        fn apply(&mut self, msg: Msg) {
            match &msg {
                Msg::Select(k) => self.selected = Some(k.clone()),
                Msg::Toggle(k) => {
                    if let Some(s) = self.sections.iter_mut().find(|s| &s.key == k) {
                        s.collapsed = !s.collapsed;
                    }
                }
                Msg::Activate(_) | Msg::Before | Msg::After | Msg::Close => {}
            }
            self.expected.push(msg);
        }

        /// Một phím khi danh sách có focus. Trả `true` nếu phím thuộc danh sách (để kiểm cuộn). Mỗi nhánh ghi vào `cov`.
        pub fn key(&mut self, key: NamedKey) -> bool {
            let rows = self.rows();
            let Some(at) = self.resolve() else {
                *self.cov.entry((key_name(key), EMPTY)).or_default() += 1;
                return false;
            };
            let last = rows.len() - 1;
            let here = rows[at].clone();
            let mut to = at;
            let mut sent = Vec::new();
            let moved = |to: usize| if to == at { None } else { Some("moved") };
            let branch: &'static str = match key {
                NamedKey::ArrowUp => {
                    to = at.saturating_sub(1);
                    moved(to).unwrap_or("clamped at the first row")
                }
                NamedKey::ArrowDown => {
                    to = (at + 1).min(last);
                    moved(to).unwrap_or("clamped at the last row")
                }
                NamedKey::Home => {
                    to = 0;
                    moved(to).unwrap_or("already on the first row")
                }
                NamedKey::End => {
                    to = last;
                    moved(to).unwrap_or("already on the last row")
                }
                NamedKey::Enter | NamedKey::Space => {
                    if here.header {
                        if here.toggles {
                            sent.push(toggle_of(&self.sections, &here.key));
                            "toggles the group"
                        } else {
                            "header without on_toggle: nothing"
                        }
                    } else if key == NamedKey::Enter {
                        sent.push(activate(&here.key));
                        "activates the item"
                    } else {
                        sent.push(select(&here.key));
                        "selects the item"
                    }
                }
                NamedKey::ArrowLeft => {
                    if here.header {
                        if here.collapsed {
                            "collapsed header: nothing"
                        } else if here.toggles {
                            sent.push(toggle_of(&self.sections, &here.key));
                            "collapses the header"
                        } else {
                            "header without on_toggle: nothing"
                        }
                    } else if here.grouped {
                        let head = rows[..at].iter().rposition(|r| r.header).expect("tiêu đề");
                        if rows[head].toggles && !rows[head].collapsed {
                            to = head;
                            sent.push(toggle_of(&self.sections, &rows[head].key));
                            "item jumps to its header and collapses"
                        } else {
                            "item whose header has no on_toggle: nothing"
                        }
                    } else {
                        "ungrouped item: nothing"
                    }
                }
                NamedKey::ArrowRight => {
                    if !here.header {
                        "item: nothing"
                    } else if !here.collapsed {
                        "expanded header: nothing"
                    } else if here.toggles {
                        sent.push(toggle_of(&self.sections, &here.key));
                        "expands the header"
                    } else {
                        "collapsed header without on_toggle: nothing"
                    }
                }
                _ => unreachable!("phím ngoài tập thử"),
            };
            *self.cov.entry((key_name(key), branch)).or_default() += 1;
            self.ring = true;
            self.stored = Some(rows[to].key.clone());
            for msg in sent {
                self.apply(msg);
            }
            true
        }

        /// Nhấp `count` lần (1 hoặc 2) trên hàng `key`.
        pub fn click(&mut self, key: &str, count: u32) {
            let rows = self.rows();
            let Some(row) = rows.iter().find(|r| r.key == key).cloned() else {
                return;
            };
            self.focused = true;
            self.ring = false;
            self.stop = 2;
            self.stored = Some(row.key.clone());
            for n in 1..=count {
                let sent = if row.header {
                    (n % 2 == 1 && row.toggles).then(|| toggle_of(&self.sections, &row.key))
                } else if n % 2 == 1 {
                    Some(select(&row.key))
                } else {
                    Some(activate(&row.key))
                };
                if let Some(msg) = sent {
                    self.apply(msg);
                }
            }
        }

        /// Thao tác của app lên dữ liệu (không qua người dùng).
        pub fn external(&mut self, rng: &mut Rng, app: &mut App) {
            match rng.below(4) {
                0 => {
                    let i = rng.below(self.sections.len());
                    self.sections[i].collapsed = !self.sections[i].collapsed;
                }
                1 => {
                    let all: Vec<(usize, usize)> = self
                        .sections
                        .iter()
                        .enumerate()
                        .flat_map(|(s, sec)| (0..sec.items.len()).map(move |i| (s, i)))
                        .collect();
                    if !all.is_empty() {
                        let (s, i) = all[rng.below(all.len())];
                        self.sections[s].items.remove(i);
                    }
                }
                2 => {
                    self.next_key += 1;
                    let s = rng.below(self.sections.len());
                    let at = rng.below(self.sections[s].items.len() + 1);
                    self.sections[s]
                        .items
                        .insert(at, format!("k{}", self.next_key));
                }
                _ => {
                    let all: Vec<String> = self
                        .sections
                        .iter()
                        .flat_map(|s| s.items.iter().cloned())
                        .collect();
                    self.selected = if all.is_empty() || rng.chance(20) {
                        None
                    } else {
                        Some(all[rng.below(all.len())].clone())
                    };
                }
            }
            app.sections = self.sections.clone();
            app.selected = self.selected.clone();
        }
    }

    fn toggle_of(_sections: &[Sec], key: &str) -> Msg {
        toggle(key)
    }

    /// Chạy một kịch bản `ops` thao tác với hạt `seed`.
    pub fn run(seed: u64, ops: usize) -> Cov {
        let mut rng = Rng::new(seed);
        let (mut model, app) = Model::new(&mut rng);
        let mut h = harness(app);
        model.settle();
        for step in 0..ops {
            let mut keyed = false;
            let choice = rng.below(100);
            let mut when = format!("seed {seed} bước {step} (chọn {choice})");
            match choice {
                // Phím điều hướng khi danh sách có focus.
                0..=54 if model.focused => {
                    let key = [
                        NamedKey::ArrowUp,
                        NamedKey::ArrowDown,
                        NamedKey::ArrowDown,
                        NamedKey::Home,
                        NamedKey::End,
                        NamedKey::Enter,
                        NamedKey::Space,
                        NamedKey::ArrowLeft,
                        NamedKey::ArrowRight,
                    ][rng.below(9)];
                    when = format!("{when}: {key:?}");
                    keyed = model.key(key);
                    h.key(key);
                }
                // Nhấp một hàng đang thấy.
                55..=69 => {
                    let rows: Vec<WidgetId> = h
                        .interactive_ids()
                        .into_iter()
                        .filter(|id| id.depth() == 4)
                        .collect();
                    if !rows.is_empty() {
                        let id = rows[rng.below(rows.len())].clone();
                        let key = match id.path().last() {
                            Some(macon_ui::id::Segment::Keyed(k)) => k.as_str().to_owned(),
                            other => panic!("{when}: id hàng lạ {other:?}"),
                        };
                        let is_item = model.sections.iter().any(|s| s.items.contains(&key));
                        let count = if is_item && rng.chance(30) { 2 } else { 1 };
                        when = format!("{when}: nhấp {key} x{count}");
                        model.click(&key, count);
                        h.click(&id);
                        if count == 2 {
                            h.advance(Duration::from_millis(50));
                            h.click(&id);
                        }
                        h.advance(Duration::from_millis(600));
                    }
                }
                // Con lăn.
                70..=77 => {
                    let lines = (rng.below(7) as f32) - 3.0;
                    h.scroll_at(pt(100.0, 60.0), lines);
                }
                // Rời / quay lại danh sách bằng Tab.
                78..=84 => {
                    let back = rng.chance(50);
                    model.stop = model.tab(back);
                    model.focused = model.stop == 2;
                    model.ring = true;
                    h.press(if back { "Shift+Tab" } else { "Tab" });
                    when = format!("{when}: Tab (điểm dừng {})", model.stop);
                }
                // App đổi dữ liệu.
                _ => {
                    model.external(&mut rng, h.app_mut());
                    // Danh sách rỗng có vùng rỗng: mất focus (và không vào vòng Tab) tới khi có hàng.
                    if model.rows().is_empty() && model.stop == 2 {
                        model.stop = 0;
                        model.focused = false;
                    }
                    when = format!("{when}: app đổi dữ liệu");
                }
            }
            h.render();
            model.settle();
            check(&mut h, &model, keyed, &when);
        }
        model.cov
    }

    fn check(h: &mut Harness<App>, model: &Model, keyed: bool, when: &str) {
        assert_eq!(h.app().log, model.expected, "{when}: thông điệp");
        assert_eq!(h.app().selected, model.selected, "{when}: mục chọn");
        for (a, m) in h.app().sections.iter().zip(&model.sections) {
            assert_eq!(a.collapsed, m.collapsed, "{when}: nhóm {}", a.key);
        }
        assert_eq!(active(h), model.active(), "{when}: hàng hoạt động");
        // Tiêu điểm: danh sách có focus đúng như mô hình (Tab vào/ra luôn qua nút trước/sau).
        assert_eq!(
            h.focused() == Some(list_id()),
            model.focused,
            "{when}: focus của danh sách"
        );
        let rows = model.rows();
        // Hình học: hàng thứ i nằm đúng i × 28 dp dưới đỉnh danh sách, rộng 240.
        let top = h.rect_of(&list_id()).map(|r| r.origin.y);
        if let Some(top) = top {
            for (i, r) in rows.iter().enumerate() {
                let got = rect(h, &r.key);
                assert!(
                    (got.origin.y - (top + i as f32 * ROW)).abs() < 1e-3
                        && (got.size.height - ROW).abs() < 1e-3,
                    "{when}: hàng {} sai chỗ: {got:?}, đỉnh {top}",
                    r.key
                );
            }
        }
        // Hàng hoạt động còn trong cây; hàng thu không có trong cây.
        if let Some(key) = &model.stored {
            assert!(
                h.rect_of(&row(key)).is_some(),
                "{when}: hàng hoạt động {key} mất"
            );
        }
        // Bàn phím đưa hàng hoạt động trọn vào khung cuộn.
        if keyed && let Some(key) = &model.stored {
            let sv = h.rect_of(&sv_id()).expect("sv");
            let r = rect(h, key);
            assert!(
                r.origin.y >= sv.origin.y - 1e-3
                    && r.origin.y + r.size.height <= sv.origin.y + sv.size.height + 1e-3,
                "{when}: hàng hoạt động {key} ngoài khung: {r:?} / {sv:?}"
            );
        }
        // Vòng focus: đúng một, trên hàng hoạt động, khi và chỉ khi danh sách có focus từ bàn phím và có hàng thấy được.
        let theme = Theme::light();
        let list = h.render().clone();
        let rings: Vec<Rect> = flat(&list)
            .iter()
            .filter_map(|p| match p {
                Primitive::Rect(r)
                    if r.border
                        .as_ref()
                        .is_some_and(|b| b.color == theme.colors.focus_ring)
                        && (r.rect.size.width - 240.0).abs() < 1e-3 =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .collect();
        // Có focus từ bàn phím và hàng hoạt động giao clip của `ScrollView` thì **đúng một** vòng (không vẽ thì test này phải
        // đỏ); không focus hay vừa nhấp thì không vòng nào; hàng hoạt động nằm ngoài clip thì không có vòng để kiểm.
        let visible = model.stored.as_ref().is_some_and(|key| {
            let sv = h.rect_of(&sv_id()).expect("sv");
            let r = rect(h, key);
            r.origin.y < sv.origin.y + sv.size.height && r.origin.y + r.size.height > sv.origin.y
        });
        let ringed = model.focused && model.ring;
        if ringed && visible {
            assert_eq!(
                rings.len(),
                1,
                "{when}: danh sách có focus và hàng hoạt động thấy được phải có đúng một vòng: {rings:?}"
            );
        } else {
            assert!(rings.len() <= 1, "{when}: nhiều vòng focus {rings:?}");
        }
        if let (Some(ring), Some(key)) = (rings.first(), &model.stored) {
            assert_eq!(
                *ring,
                rect(h, key),
                "{when}: vòng focus lệch hàng hoạt động"
            );
            assert!(
                model.focused,
                "{when}: vòng focus khi danh sách không focus"
            );
        }
        if !ringed {
            assert!(
                rings.is_empty(),
                "{when}: vòng focus khi danh sách không focus hay vừa được nhấp"
            );
        }
    }
}

/// Số hạt và số thao tác của kịch bản ngẫu nhiên (cố định: cùng kết quả mỗi lần chạy).
const SEEDS: u64 = 120;
const OPS: usize = 40;

/// Cộng dồn bộ đếm phủ của kịch bản ngẫu nhiên thật (cùng hạt và cùng độ dài với test so sánh với widget).
fn random_coverage() -> model::Cov {
    let mut total = model::Cov::new();
    for seed in 1..=SEEDS {
        for (cell, n) in model::run(seed, OPS) {
            *total.entry(cell).or_default() += n;
        }
    }
    total
}

#[test]
fn random_reference_model_agrees_with_the_widget() {
    // `model::run` so mô hình với widget sau mỗi thao tác; ở đây còn đòi các kịch bản đó đã đi qua **mọi** ô (phím × nhánh):
    // một phím không có tác dụng (ở mô hình hay ở widget) hoặc một nhánh không bao giờ tới đều làm test này đỏ.
    let total = random_coverage();
    let missing: Vec<_> = model::EXPECTED
        .iter()
        .filter(|cell| total.get(*cell).copied().unwrap_or(0) == 0)
        .collect();
    assert!(
        missing.is_empty(),
        "kịch bản ngẫu nhiên ({SEEDS} hạt x {OPS} thao tác) không chạm các ô {missing:?}; đã chạm: {total:#?}"
    );
}

#[test]
fn the_random_scenarios_are_deterministic() {
    // Cùng hạt cho cùng kịch bản: cùng chuỗi PRNG và cùng bộ đếm phủ (kịch bản đi qua đúng các nhánh như lần trước).
    let mut a = model::Rng::new(7);
    let mut b = model::Rng::new(7);
    let xs: Vec<u64> = (0..8).map(|_| a.next()).collect();
    let ys: Vec<u64> = (0..8).map(|_| b.next()).collect();
    assert_eq!(xs, ys);
    let mut c = model::Rng::new(8);
    let zs: Vec<u64> = (0..8).map(|_| c.next()).collect();
    assert_ne!(xs, zs, "hạt khác nhau phải cho chuỗi khác nhau");
    assert_eq!(model::run(7, OPS), model::run(7, OPS));
}

/// Một ca xác định: danh sách nhỏ, hàng hoạt động lúc đầu, một phím, và kết quả dự kiến (trước -> sau).
struct KeyCase {
    name: &'static str,
    sections: Vec<Sec>,
    /// Mục chọn của app: chọn hàng hoạt động ban đầu (không có thì là hàng đầu tiên).
    selected: Option<&'static str>,
    before: &'static str,
    key: NamedKey,
    after: &'static str,
    sent: Vec<Msg>,
}

fn key_cases() -> Vec<KeyCase> {
    use NamedKey::{ArrowDown, ArrowLeft, ArrowRight, ArrowUp, End, Enter, Home, Space};
    let grouped = || vec![sec("g", Some("Nhóm"), &["a", "b"])]; // hàng: g, a, b
    let collapsed = || {
        let mut s = sec("g", Some("Nhóm"), &["a", "b"]);
        s.collapsed = true; // hàng: g
        vec![s]
    };
    let no_toggle = || {
        let mut s = sec("g", Some("Nhóm"), &["a", "b"]);
        s.toggles = false; // hàng: g, a, b
        vec![s]
    };
    let flat = || vec![sec("all", None, &["a", "b"])]; // hàng: a, b
    let case = |name, sections, selected, before, key, after, sent| KeyCase {
        name,
        sections,
        selected,
        before,
        key,
        after,
        sent,
    };
    vec![
        case(
            "up moves one row",
            grouped(),
            Some("b"),
            "b",
            ArrowUp,
            "a",
            vec![],
        ),
        case(
            "up from an item reaches the header",
            grouped(),
            Some("a"),
            "a",
            ArrowUp,
            "g",
            vec![],
        ),
        case(
            "up clamps on the first row",
            grouped(),
            None,
            "g",
            ArrowUp,
            "g",
            vec![],
        ),
        case(
            "down moves one row",
            grouped(),
            None,
            "g",
            ArrowDown,
            "a",
            vec![],
        ),
        case(
            "down clamps on the last row",
            grouped(),
            Some("b"),
            "b",
            ArrowDown,
            "b",
            vec![],
        ),
        case(
            "home jumps to the first row",
            grouped(),
            Some("b"),
            "b",
            Home,
            "g",
            vec![],
        ),
        case(
            "home on the first row stays",
            grouped(),
            None,
            "g",
            Home,
            "g",
            vec![],
        ),
        case(
            "end jumps to the last row",
            grouped(),
            None,
            "g",
            End,
            "b",
            vec![],
        ),
        case(
            "end on the last row stays",
            grouped(),
            Some("b"),
            "b",
            End,
            "b",
            vec![],
        ),
        case(
            "enter activates an item",
            grouped(),
            Some("a"),
            "a",
            Enter,
            "a",
            vec![activate("a")],
        ),
        case(
            "space selects an item",
            grouped(),
            Some("a"),
            "a",
            Space,
            "a",
            vec![select("a")],
        ),
        case(
            "enter toggles a group header",
            grouped(),
            None,
            "g",
            Enter,
            "g",
            vec![toggle("g")],
        ),
        case(
            "space toggles a group header",
            grouped(),
            None,
            "g",
            Space,
            "g",
            vec![toggle("g")],
        ),
        case(
            "left collapses an expanded header",
            grouped(),
            None,
            "g",
            ArrowLeft,
            "g",
            vec![toggle("g")],
        ),
        case(
            "left on an item collapses its group and moves to the header",
            grouped(),
            Some("a"),
            "a",
            ArrowLeft,
            "g",
            vec![toggle("g")],
        ),
        case(
            "right on an expanded header does nothing",
            grouped(),
            None,
            "g",
            ArrowRight,
            "g",
            vec![],
        ),
        case(
            "right on an item does nothing",
            grouped(),
            Some("a"),
            "a",
            ArrowRight,
            "a",
            vec![],
        ),
        case(
            "right expands a collapsed header",
            collapsed(),
            None,
            "g",
            ArrowRight,
            "g",
            vec![toggle("g")],
        ),
        case(
            "left on a collapsed header does nothing",
            collapsed(),
            None,
            "g",
            ArrowLeft,
            "g",
            vec![],
        ),
        case(
            "down on a lone collapsed header stays",
            collapsed(),
            None,
            "g",
            ArrowDown,
            "g",
            vec![],
        ),
        case(
            "enter toggles a collapsed header",
            collapsed(),
            None,
            "g",
            Enter,
            "g",
            vec![toggle("g")],
        ),
        case(
            "enter on a header without on_toggle does nothing",
            no_toggle(),
            None,
            "g",
            Enter,
            "g",
            vec![],
        ),
        case(
            "space on a header without on_toggle does nothing",
            no_toggle(),
            None,
            "g",
            Space,
            "g",
            vec![],
        ),
        case(
            "left on a header without on_toggle does nothing",
            no_toggle(),
            None,
            "g",
            ArrowLeft,
            "g",
            vec![],
        ),
        case(
            "left on an item of a group without on_toggle stays",
            no_toggle(),
            Some("a"),
            "a",
            ArrowLeft,
            "a",
            vec![],
        ),
        case(
            "left on an ungrouped item does nothing",
            flat(),
            Some("b"),
            "b",
            ArrowLeft,
            "b",
            vec![],
        ),
        case(
            "right on an ungrouped item does nothing",
            flat(),
            Some("b"),
            "b",
            ArrowRight,
            "b",
            vec![],
        ),
        case(
            "enter activates an ungrouped item",
            flat(),
            Some("b"),
            "b",
            Enter,
            "b",
            vec![activate("b")],
        ),
    ]
}

#[test]
fn every_key_has_the_expected_effect_on_small_lists_in_the_model_and_the_widget() {
    for case in key_cases() {
        let KeyCase {
            name,
            sections,
            selected,
            before,
            key,
            after,
            sent,
        } = case;
        let selected = selected.map(str::to_owned);

        // Mô hình tham chiếu.
        let mut m = model::Model::with(sections.clone(), selected.clone());
        m.settle();
        assert_eq!(
            m.active().as_deref(),
            Some(before),
            "{name}: mô hình, trước"
        );
        assert!(m.key(key), "{name}: mô hình, phím thuộc danh sách");
        assert_eq!(m.active().as_deref(), Some(after), "{name}: mô hình, sau");
        assert_eq!(m.expected, sent, "{name}: mô hình, thông điệp");

        // Widget thật, cùng dữ liệu, cùng phím.
        let mut app = App::new(sections);
        app.selected = selected;
        let mut h = harness(app);
        focus_list(&mut h);
        assert_eq!(active(&h).as_deref(), Some(before), "{name}: widget, trước");
        h.key(key);
        assert_eq!(active(&h).as_deref(), Some(after), "{name}: widget, sau");
        assert_eq!(h.app().log, sent, "{name}: widget, thông điệp");
    }
}

#[test]
fn every_key_on_an_empty_list_does_nothing_in_the_model() {
    // Danh sách rỗng không phải điểm dừng của Tab nên widget không nhận phím; mô hình báo "không thuộc danh sách".
    for key in [
        NamedKey::ArrowUp,
        NamedKey::ArrowDown,
        NamedKey::Home,
        NamedKey::End,
        NamedKey::Enter,
        NamedKey::Space,
        NamedKey::ArrowLeft,
        NamedKey::ArrowRight,
    ] {
        let mut m = model::Model::with(vec![sec("all", None, &[])], None);
        m.settle();
        assert!(!m.key(key), "{key:?}: danh sách rỗng không nhận phím");
        assert_eq!(m.active(), None, "{key:?}");
        assert!(m.expected.is_empty(), "{key:?}");
        assert_eq!(m.cov.get(&(model::key_name(key), model::EMPTY)), Some(&1));
    }
}

// ---------------------------------------------------------------------------------------------
// Đo hiệu năng (R0-BENCH)
// ---------------------------------------------------------------------------------------------

/// Percentile `q` (0..=1) của các mẫu đã sắp xếp.
fn pct(samples: &[Duration], q: f64) -> Duration {
    let last = samples.len() - 1;
    samples[((last as f64 * q).round() as usize).min(last)]
}

/// Chỉ in số, không assert thời gian (máy dùng chung). Có assert về tính đúng: sau 100 lần ↓ mục hoạt động phải đúng.
/// Chạy: `cargo test --release -p macon-ui --test list -- --ignored --nocapture bench`.
#[test]
#[ignore = "bench: chạy với --release --ignored --nocapture"]
fn bench_list_rows() {
    for n in [300usize, 10_000] {
        let t = Instant::now();
        let mut h = harness(App::flat(n));
        h.render();
        let first = t.elapsed();

        let mut forced = Vec::new();
        for _ in 0..30 {
            let t = Instant::now();
            h.render();
            forced.push(t.elapsed());
        }
        forced.sort();

        focus_list(&mut h);
        let mut keys = Vec::new();
        for _ in 0..100 {
            let t = Instant::now();
            h.key(NamedKey::ArrowDown);
            keys.push(t.elapsed());
        }
        keys.sort();
        assert_eq!(
            active(&h),
            Some("i100".to_owned()),
            "100 lần ↓ từ mục đầu (i0)"
        );
        println!(
            "list n={n:>6}: khung đầu {first:?}; khung ép vẽ, không có gì đổi, p50 {:?} p95 {:?}; \
             một lần nhấn ↓ (nhấn+nhả, dựng lại, cuộn vào khung) p50 {:?} p95 {:?} p99 {:?}",
            pct(&forced, 0.5),
            pct(&forced, 0.95),
            pct(&keys, 0.5),
            pct(&keys, 0.95),
            pct(&keys, 0.99),
        );
    }
}
