//! Test của `Menu` và `Select` (U-POPUP): cỡ, phím (bỏ qua mục vô hiệu và đường ngăn), chuột, cuộn khi dài hơn cửa sổ, ô chọn,
//! golden và audit. Thuần CPU: `FakeHost`, `FixedAdvanceMeasure`.
//!
//! Golden ở `tests/golden/menu/`; ghi lại bằng `MACON_UI_UPDATE_GOLDEN=1`.

use std::path::PathBuf;

use macon_ui::components::Element;
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::input::NamedKey;
use macon_ui::id::{Key, WidgetId};
use macon_ui::layouts::{Insets, Length};
use macon_ui::runtime::Ui;
use macon_ui::styles::audit_text_contrast;
use macon_ui::testing::{
    Harness, assert_golden, audit_targets, audit_text_sizes, dump_display_list,
};
use macon_ui::themes::Theme;
use macon_ui::widgets::menu::{Menu, MenuItem};
use macon_ui::widgets::popup::Anchor;
use macon_ui::widgets::select::Select;

const VIEWPORT: Size = Size {
    width: 400.0,
    height: 300.0,
};

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Open,
    Close,
    Pick(usize),
}

/// Một dòng của menu mẫu.
#[derive(Clone, Copy, PartialEq)]
enum Line {
    On(&'static str),
    Off(&'static str),
    Current(&'static str),
    Rule,
}

use Line::{Current, Off, On, Rule};

/// Nút "file" và menu của nó. Menu không tự đóng khi chọn, để test bấm nhiều phím liền.
struct Demo {
    lines: Vec<Line>,
    open: bool,
    dark: bool,
    msgs: Vec<Msg>,
}

impl Demo {
    fn new(lines: &[Line]) -> Self {
        Self {
            lines: lines.to_vec(),
            open: true,
            dark: false,
            msgs: Vec::new(),
        }
    }
}

impl Ui for Demo {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Open => self.open = true,
            Msg::Close => self.open = false,
            Msg::Pick(_) => {}
        }
        self.msgs.push(msg);
    }

    fn view(&self) -> Element<Msg> {
        let file = Element::button("File", Msg::Open).with_key("file");
        let mut layers = vec![
            Element::row(vec![file])
                .padding(Insets::all(8.0))
                .with_key("bar"),
        ];
        if self.open {
            let menu = Menu::new(Anchor::Widget(Key::new("file")), Msg::Close);
            let menu = self.lines.iter().enumerate().fold(menu, |menu, (i, line)| {
                let item = |label: &str| MenuItem::new(i.to_string(), label, Msg::Pick(i));
                match line {
                    On(label) => menu.item(item(label)),
                    Off(label) => menu.item(item(label).enabled(false)),
                    Current(label) => menu.item(item(label).selected(true)),
                    Rule => menu.separator(),
                }
            });
            layers.push(Element::menu(menu).with_key("menu"));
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

fn start(lines: &[Line]) -> Harness<Demo> {
    Harness::new(Demo::new(lines), VIEWPORT)
}

fn row(key: &str) -> WidgetId {
    WidgetId::from_keys(["menu", "macon.menu.scroll", "macon.menu.items", key])
}

fn scroll() -> WidgetId {
    WidgetId::from_keys(["menu", "macon.menu.scroll"])
}

fn rect_of<A: Ui>(h: &Harness<A>, id: &WidgetId) -> Rect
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

/// Nhấn từng phím, rồi các mục đã chọn.
fn picks(h: &mut Harness<Demo>, keys: &[NamedKey]) -> Vec<Msg> {
    h.app_mut().msgs.clear();
    for key in keys {
        h.key(*key);
    }
    h.app().msgs.clone()
}

const MIXED: [Line; 7] = [
    Off("Hoàn tác"),
    On("Cắt"),
    Rule,
    Off("Dán"),
    On("Chọn hết"),
    Rule,
    Off("Xoá"),
];

/// `n` mục, mục `current` là giá trị hiện tại.
fn long(n: usize, current: Option<usize>) -> Vec<Line> {
    (0..n)
        .map(|i| {
            if current == Some(i) {
                Current("Mục")
            } else {
                On("Mục")
            }
        })
        .collect()
}

// ---- Cỡ ----

#[test]
fn the_menu_is_as_wide_as_its_longest_label_and_as_tall_as_its_rows() {
    let theme = Theme::light();
    let short = rect_of(&start(&[On("Mở")]), &scroll());
    let h = start(&[On("Mở"), Rule, On("Lưu thành tệp khác")]);
    let menu = rect_of(&h, &scroll());
    assert!(menu.size.width > short.size.width);
    assert!(menu.size.width < VIEWPORT.width);
    let rows: Vec<Rect> = ["0", "macon.menu.separator.0", "2"]
        .iter()
        .map(|k| rect_of(&h, &row(k)))
        .collect();
    assert_eq!(rows[0].size.height, theme.controls.list_row_height);
    assert!(rows[1].size.height < rows[0].size.height);
    assert!(rows.iter().all(|r| r.size.width == rows[0].size.width));
    let bottom = rows[2].origin.y + rows[2].size.height;
    assert_eq!(menu.origin.y + menu.size.height, bottom + 4.0);
}

// ---- Bàn phím ----

#[test]
fn arrows_skip_disabled_items_and_separators_and_stop_at_the_ends() {
    use NamedKey::{ArrowDown, ArrowUp, Enter};
    let mut h = start(&MIXED);
    assert_eq!(picks(&mut h, &[Enter]), [Msg::Pick(1)], "mục đầu chọn được");
    assert_eq!(picks(&mut h, &[ArrowDown, Enter]), [Msg::Pick(4)]);
    assert_eq!(picks(&mut h, &[ArrowDown, Enter]), [Msg::Pick(4)]);
    assert_eq!(picks(&mut h, &[ArrowUp, Enter]), [Msg::Pick(1)]);
    assert_eq!(picks(&mut h, &[ArrowUp, Enter]), [Msg::Pick(1)]);
}

#[test]
fn home_and_end_go_to_the_first_and_last_enabled_item_and_space_picks() {
    let mut h = start(&MIXED);
    let end = picks(&mut h, &[NamedKey::End]);
    assert!(end.is_empty(), "chỉ dời, không chọn");
    h.press("Space");
    assert_eq!(h.app().msgs, [Msg::Pick(4)]);
    assert_eq!(
        picks(&mut h, &[NamedKey::Home, NamedKey::Enter]),
        [Msg::Pick(1)]
    );
}

#[test]
fn escape_dismisses_and_focus_returns_to_the_opener() {
    let mut demo = Demo::new(&MIXED);
    demo.open = false;
    let mut h = Harness::new(demo, VIEWPORT);
    let file = WidgetId::from_keys(["bar", "file"]);
    h.click(&file);
    let items = WidgetId::from_keys(["menu", "macon.menu.scroll", "macon.menu.items"]);
    assert_eq!(h.focused(), Some(items.clone()));
    h.press("Tab");
    assert_eq!(h.focused(), Some(items), "menu là một điểm dừng");
    h.press("Escape");
    assert_eq!(h.focused(), Some(file));
    assert_eq!(h.app().msgs, [Msg::Open, Msg::Close]);
}

#[test]
fn enter_on_the_opener_opens_without_picking() {
    let mut demo = Demo::new(&MIXED);
    demo.open = false;
    let mut h = Harness::new(demo, VIEWPORT);
    h.press("Tab");
    h.key(NamedKey::Enter);
    assert_eq!(h.app().msgs, [Msg::Open]);
}

#[test]
fn a_menu_without_enabled_items_ignores_keys_but_still_closes() {
    let mut h = start(&[Off("Một"), Rule, Off("Hai")]);
    let keys = [NamedKey::ArrowDown, NamedKey::End, NamedKey::Enter];
    assert!(picks(&mut h, &keys).is_empty());
    h.render();
    h.press("Escape");
    assert_eq!(h.app().msgs, [Msg::Close]);
}

#[test]
fn an_empty_menu_does_not_panic() {
    let mut h = start(&[]);
    h.render();
    h.press("Escape");
    assert_eq!(h.app().msgs, [Msg::Close]);
}

/// Gõ từng chữ rồi Enter; các mục đã chọn.
fn typed(h: &mut Harness<Demo>, keys: &[&str]) -> Vec<Msg> {
    h.app_mut().msgs.clear();
    for key in keys {
        h.press(key);
    }
    h.key(NamedKey::Enter);
    h.app().msgs.clone()
}

#[test]
fn typing_a_letter_goes_to_the_next_enabled_item_that_starts_with_it() {
    let lines = [
        On("Cắt"),
        On("Dán"),
        Off("Lùi"),
        Rule,
        On("Lưu"),
        On("lưu thành"),
        On("Đóng"),
    ];
    let mut h = start(&lines);
    assert_eq!(typed(&mut h, &["l"]), [Msg::Pick(4)], "bỏ qua mục vô hiệu");
    assert_eq!(
        typed(&mut h, &["l"]),
        [Msg::Pick(5)],
        "không phân biệt hoa thường"
    );
    assert_eq!(typed(&mut h, &["l"]), [Msg::Pick(4)], "quay vòng");
    assert_eq!(typed(&mut h, &["Shift+L"]), [Msg::Pick(5)]);
    assert_eq!(typed(&mut h, &["d"]), [Msg::Pick(1)], "Đ không phải D");
    assert_eq!(typed(&mut h, &["d"]), [Msg::Pick(1)], "chỉ một mục khớp");
    assert_eq!(typed(&mut h, &["x"]), [Msg::Pick(1)], "không mục nào khớp");
    assert_eq!(
        typed(&mut h, &["Ctrl+C"]),
        [Msg::Pick(1)],
        "phím tắt không phải chữ"
    );
}

#[test]
fn typing_scrolls_a_long_menu_to_the_match() {
    let mut lines = long(40, None);
    lines[35] = On("Xoá");
    let mut h = start(&lines);
    assert_eq!(typed(&mut h, &["x"]), [Msg::Pick(35)]);
    let r = rect_of(&h, &row("35"));
    assert!(r.origin.y >= 0.0 && r.origin.y + r.size.height <= VIEWPORT.height);
}

// ---- Chuột ----

#[test]
fn a_click_picks_an_enabled_item_and_does_nothing_elsewhere_in_the_menu() {
    let mut h = start(&MIXED);
    h.click(&row("4"));
    assert_eq!(h.app().msgs, [Msg::Pick(4)]);
    for key in ["3", "macon.menu.separator.0"] {
        h.app_mut().msgs.clear();
        let at = centre(rect_of(&h, &row(key)));
        h.click_at(at);
        assert!(h.app().msgs.is_empty(), "{key}");
    }
    h.click_at(Point::new(390.0, 290.0));
    assert_eq!(h.app().msgs, [Msg::Close]);
}

// ---- Dài hơn cửa sổ ----

#[test]
fn a_menu_taller_than_the_window_scrolls_to_the_active_item() {
    let mut h = start(&long(40, None));
    let menu = rect_of(&h, &scroll());
    assert_eq!((menu.origin.y, menu.size.height), (0.0, VIEWPORT.height));
    let shown = |h: &Harness<Demo>, key: &str| {
        let r = rect_of(h, &row(key));
        r.origin.y >= 0.0 && r.origin.y + r.size.height <= VIEWPORT.height
    };
    assert!(shown(&h, "0") && !shown(&h, "39"));
    assert_eq!(
        picks(&mut h, &[NamedKey::End, NamedKey::Enter]),
        [Msg::Pick(39)]
    );
    assert!(shown(&h, "39"), "{:?}", rect_of(&h, &row("39")));
    h.scroll_at(centre(menu), 100.0);
    assert!(shown(&h, "0"), "con lăn cuộn menu");
}

#[test]
fn the_current_item_is_active_and_visible_when_the_menu_opens() {
    let mut h = start(&long(40, Some(30)));
    let r = rect_of(&h, &row("30"));
    assert!(
        r.origin.y >= 0.0 && r.origin.y + r.size.height <= VIEWPORT.height,
        "{r:?}"
    );
    assert_eq!(picks(&mut h, &[NamedKey::Enter]), [Msg::Pick(30)]);
}

// ---- Select ----

const COLOURS: [&str; 3] = ["Đỏ", "Xanh lá cây", "Vàng"];

struct Picker {
    value: Option<usize>,
    open: bool,
    disabled: bool,
}

impl Picker {
    fn select(&self) -> Select<Msg> {
        let select = Select::new("colour", Msg::Open, Msg::Close)
            .placeholder("Chọn màu")
            .disabled(self.disabled);
        COLOURS.iter().enumerate().fold(select, |select, (i, c)| {
            select.option(MenuItem::new(*c, *c, Msg::Pick(i)).selected(self.value == Some(i)))
        })
    }
}

impl Ui for Picker {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        self.open = msg == Msg::Open;
        if let Msg::Pick(i) = msg {
            self.value = Some(i);
        }
    }

    fn view(&self) -> Element<Msg> {
        let select = self.select();
        let button = select.button().width(Length::Fixed(200.0));
        let mut layers = vec![Element::row(vec![button]).padding(Insets::all(8.0))];
        if self.open {
            layers.push(select.menu().with_key("menu"));
        }
        Element::stack(layers)
    }

    fn theme(&self) -> Theme {
        Theme::light()
    }
}

fn picker(value: Option<usize>, disabled: bool) -> Harness<Picker> {
    let app = Picker {
        value,
        open: false,
        disabled,
    };
    Harness::new(app, VIEWPORT)
}

fn button() -> WidgetId {
    WidgetId::root()
        .positional_child(0)
        .keyed_child(Key::new("colour"))
}

fn shows(h: &mut Harness<Picker>, text: &str) -> bool {
    dump_display_list(h.render()).contains(text)
}

#[test]
fn the_select_button_shows_the_current_option_or_the_placeholder() {
    assert!(shows(&mut picker(None, false), "Chọn màu  ▾"));
    assert!(shows(&mut picker(Some(2), false), "Vàng  ▾"));
}

#[test]
fn choosing_an_option_with_the_mouse_changes_the_value_and_returns_focus() {
    let mut h = picker(None, false);
    h.click(&button());
    let (field, menu) = (rect_of(&h, &button()), rect_of(&h, &scroll()));
    assert_eq!(menu.origin.x, field.origin.x);
    assert_eq!(menu.size.width, field.size.width, "rộng bằng nút");
    h.click(&row("Xanh lá cây"));
    assert_eq!((h.app().value, h.app().open), (Some(1), false));
    assert_eq!(h.focused(), Some(button()));
    assert!(shows(&mut h, "Xanh lá cây  ▾"));
}

#[test]
fn choosing_an_option_with_the_keyboard_starts_at_the_current_one() {
    let mut h = picker(Some(1), false);
    h.press("Tab");
    h.key(NamedKey::Enter);
    assert!(h.app().open);
    h.key(NamedKey::ArrowDown);
    h.key(NamedKey::Enter);
    assert_eq!((h.app().value, h.app().open), (Some(2), false));
    h.key(NamedKey::Enter);
    h.press("Escape");
    assert_eq!((h.app().value, h.app().open), (Some(2), false));
}

#[test]
fn the_down_arrow_after_opening_with_the_mouse_starts_at_what_is_visible() {
    // Chưa có giá trị: tới lựa chọn đầu. Có giá trị (nền chọn đã thấy): tới lựa chọn kế tiếp.
    for (value, expected) in [(None, 0), (Some(0), 1), (Some(1), 2)] {
        let mut h = picker(value, false);
        h.click(&button());
        h.key(NamedKey::ArrowDown);
        h.key(NamedKey::Enter);
        assert_eq!(h.app().value, Some(expected), "{value:?}");
    }
}

#[test]
fn the_down_arrow_opens_the_select_and_does_not_move_in_the_list() {
    let mut h = picker(Some(1), false);
    h.press("Tab");
    h.press("Ctrl+ArrowDown");
    assert!(!h.app().open);
    h.key(NamedKey::ArrowDown);
    assert!(h.app().open);
    h.key(NamedKey::Enter);
    assert_eq!(h.app().value, Some(1), "vẫn ở giá trị hiện tại");
}

#[test]
fn the_down_arrow_does_not_press_an_ordinary_button() {
    let mut demo = Demo::new(&MIXED);
    demo.open = false;
    let mut h = Harness::new(demo, VIEWPORT);
    h.press("Tab");
    h.key(NamedKey::ArrowDown);
    assert!(h.app().msgs.is_empty());
}

#[test]
fn a_disabled_select_does_not_open() {
    let mut h = picker(Some(0), true);
    let at = centre(rect_of(&h, &button()));
    h.click_at(at);
    h.press("Tab");
    h.key(NamedKey::Enter);
    h.key(NamedKey::ArrowDown);
    assert!(!h.app().open);
}

// ---- Vẽ ----

#[test]
fn golden_menu_and_audits_in_both_themes() {
    for (dark, name) in [(false, "light"), (true, "dark")] {
        let mut demo = Demo::new(&[On("Mở"), Current("Lưới"), Rule, Off("Dán")]);
        demo.dark = dark;
        let mut h = Harness::new(demo, VIEWPORT);
        let hovered = centre(rect_of(&h, &row("0")));
        h.hover(hovered);
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/golden/menu")
            .join(format!("{name}.txt"));
        assert_golden(path, &dump_display_list(h.render()));

        let mut demo = Demo::new(&[On("Mở"), Current("Lưới"), Rule, On("Dán")]);
        demo.dark = dark;
        let mut h = Harness::new(demo, VIEWPORT);
        let background = h.app().theme().colors.background;
        let issues = audit_text_contrast(h.render(), background);
        assert!(issues.is_empty(), "{name}: {issues:#?}");
        assert!(audit_text_sizes(h.render(), 12.0).is_empty(), "{name}");
        let small = audit_targets(h.ui_app(), &h.interactive_ids(), 24.0);
        assert!(small.is_empty(), "{name}: {small:#?}");
    }
}

/// App đặt khoá trùng với tên mà ruột menu có thể dùng.
struct PlainKeys;

impl Ui for PlainKeys {
    type Msg = Msg;

    fn update(&mut self, _msg: Msg) {}

    fn view(&self) -> Element<Msg> {
        let anchor = || Anchor::Widget(Key::new("items"));
        let menu = ["separator-0", "scroll", "items"]
            .iter()
            .fold(Menu::new(anchor(), Msg::Close).separator(), |menu, key| {
                menu.item(MenuItem::new(*key, *key, Msg::Open))
            });
        Element::stack(vec![
            Element::row(vec![Element::button("File", Msg::Open).with_key("items")]),
            Element::menu(menu).with_key("menu"),
        ])
    }
}

#[test]
fn application_keys_do_not_clash_with_the_keys_inside_the_menu() {
    let h = Harness::new(PlainKeys, VIEWPORT);
    assert!(h.ui_app().last_error().is_none());
    for key in ["separator-0", "scroll", "items", "macon.menu.separator.0"] {
        assert!(h.rect_of(&row(key)).is_some(), "{key}");
    }
}
