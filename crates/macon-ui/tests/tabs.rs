//! Test của thanh tab (U-TABS): golden `DisplayList`, hình học, hit-test, sự kiện thuần (chuột, bàn phím, con
//! lăn), vùng bấm, tương phản, huy hiệu trạng thái, giới hạn việc theo số tab thấy được. Chạy thuần CPU, không
//! font, không GPU.
//!
//! Golden nằm ở `tests/golden/tabs/`; ghi lại bằng `MACON_UI_UPDATE_GOLDEN=1`. Layout là `layout()` thật của U3 (đo
//! giả 0,5 em/ký tự).
//!
//! `dispatch` (U6) chưa có, nên sự kiện được thử trực tiếp trên các hàm thuần `TabBar::click/key/wheel`: đó đúng là
//! giao diện mà nhánh `TabBar` của `dispatch` sẽ gọi (xem `changes/U-TABS.md`). `testing::audit_targets` là của U6
//! nên chưa dùng được: `touch_targets_are_at_least_24_dp` kiểm cùng điều kiện (mọi vùng nhận click có hộp ≥ 24×24 dp)
//! trên hình học của thanh.

use std::path::PathBuf;
use std::time::Instant;

use macon_ui::components::{Element, ElementKind};
use macon_ui::engine::display_list::{DisplayList, Primitive};
use macon_ui::engine::geometry::{Color, Point, Rect, Size};
use macon_ui::engine::input::{Key, Modifiers, NamedKey, PointerButton, ScrollDelta};
use macon_ui::icons::Icon;
use macon_ui::id::WidgetId;
use macon_ui::layouts::{FixedAdvanceMeasure, LayoutInput, LayoutNode, LayoutTree, layout};
use macon_ui::paint::{PaintInput, paint};
use macon_ui::runtime::{UiRuntime, resolve_ids};
use macon_ui::styles::audit_text_contrast;
use macon_ui::testing::{assert_golden, audit_text_sizes, dump_display_list};
use macon_ui::themes::{ColorRole, Theme};
use macon_ui::widgets::tabs::{StatusBadge, Tab, TabBar, TabHit, TabResponse, TabStrip};

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Select(String),
    Close(String),
}

type El = Element<Msg>;

fn select(key: &str) -> Msg {
    Msg::Select(key.to_owned())
}

fn close(key: &str) -> Msg {
    Msg::Close(key.to_owned())
}

/// Tab `key` nhãn `label`, đóng được.
fn tab(key: &str, label: &str) -> Tab<Msg> {
    Tab::new(key, label, select(key)).closable(close(key))
}

/// Ba tab có trạng thái: đang chạy (không đóng được), đang chờ bạn (chữ "!"), lỗi.
fn three_tabs() -> TabBar<Msg> {
    TabBar::new(vec![
        Tab::new("t1", "Terminal", select("t1")).status(StatusBadge::new(
            Icon::StatusWorking,
            ColorRole::Success,
            "Đang chạy",
        )),
        tab("t2", "Chờ nhập").status(
            StatusBadge::new(Icon::StatusWaiting, ColorRole::Warning, "Đang chờ bạn").text("!"),
        ),
        tab("t3", "deploy").status(StatusBadge::new(Icon::StatusError, ColorRole::Error, "Lỗi")),
    ])
    .selected("t2")
}

fn many_tabs(n: usize) -> TabBar<Msg> {
    TabBar::new(
        (0..n)
            .map(|i| tab(&format!("t{i}"), &format!("Phiên {i}")))
            .collect(),
    )
}

fn all_distinct<T: PartialEq>(v: &[T]) -> bool {
    v.iter().enumerate().all(|(i, a)| !v[..i].contains(a))
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::new(Point::new(x, y), Size::new(w, h))
}

fn centre(r: Rect) -> Point {
    Point::new(
        r.origin.x + r.size.width / 2.0,
        r.origin.y + r.size.height / 2.0,
    )
}

fn golden_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/tabs")
        .join(format!("{name}.txt"))
}

/// Cây `Column[TabBar]` đã reconcile và layout (`layout()` thật, đo giả 0,5 em/ký tự).
struct Scene {
    root: El,
    tree: LayoutTree,
    runtime: UiRuntime,
    ids: Vec<WidgetId>,
    theme: Theme,
    scale: f32,
}

impl Scene {
    fn new(bar: TabBar<Msg>, width: f32, scale: f32, theme: Theme) -> Self {
        Self::from_element(Element::tab_bar(bar), width, scale, theme)
    }

    fn from_element(bar: El, width: f32, scale: f32, theme: Theme) -> Self {
        let root = Element::column(vec![bar]);
        let mut runtime = UiRuntime::new();
        runtime.reconcile(&root).expect("reconcile");
        let tree = layout(
            &root,
            &LayoutInput::new(Size::new(width, 120.0), scale, &theme),
            &mut FixedAdvanceMeasure::new(0.5),
            &runtime,
        )
        .expect("layout");
        let ids = resolve_ids(&root)
            .expect("ids")
            .into_iter()
            .map(|w| w.id)
            .collect();
        Self {
            root,
            tree,
            runtime,
            ids,
            theme,
            scale,
        }
    }

    fn light(bar: TabBar<Msg>, width: f32) -> Self {
        Self::new(bar, width, 1.0, Theme::light())
    }

    fn node(&self) -> &LayoutNode {
        &self.tree.nodes()[1]
    }

    fn bar(&self) -> &TabBar<Msg> {
        match self.root.children()[0].kind() {
            ElementKind::TabBar(bar) => bar,
            other => panic!("không phải TabBar: {other:?}"),
        }
    }

    fn set_scroll(&mut self, offset: f32) {
        self.runtime
            .state_mut(&self.ids[1])
            .expect("state của thanh")
            .scroll_offset = offset;
    }

    fn scroll(&self) -> f32 {
        self.runtime
            .state(&self.ids[1])
            .map_or(0.0, |s| s.scroll_offset)
    }

    fn strip(&self) -> TabStrip {
        self.bar()
            .strip(self.node().rect, self.scroll(), &self.theme, self.scale)
    }

    fn paint(&self) -> DisplayList {
        let input = PaintInput::new(&self.theme, self.scale);
        paint(&self.root, &self.tree, &self.runtime, &input).expect("paint")
    }
}

fn flatten(list: &DisplayList, out: &mut Vec<Primitive>) {
    for p in list.iter() {
        match p {
            Primitive::Clip(group) => flatten(group.content(), out),
            other => out.push(other.clone()),
        }
    }
}

fn flat(list: &DisplayList) -> Vec<Primitive> {
    let mut out = Vec::new();
    flatten(list, &mut out);
    out
}

fn texts(list: &DisplayList) -> Vec<String> {
    flat(list)
        .into_iter()
        .filter_map(|p| match p {
            Primitive::Text(t) => Some(t.text.clone()),
            _ => None,
        })
        .collect()
}

/// 0 vấn đề tương phản chữ và cỡ chữ (phần "kiểm bằng test" của chuẩn nhìn).
fn assert_clean(list: &DisplayList, theme: &Theme) {
    let contrast = audit_text_contrast(list, theme.colors.background);
    assert!(contrast.is_empty(), "tương phản: {contrast:?}");
    let sizes = audit_text_sizes(list, 12.0);
    assert!(sizes.is_empty(), "cỡ chữ: {sizes:?}");
}

fn golden(name: &str, scene: &Scene) {
    let list = scene.paint();
    assert_clean(&list, &scene.theme);
    assert_golden(golden_path(name), &dump_display_list(&list));
}

// ---------------------------------------------------------------------------------------------
// Golden
// ---------------------------------------------------------------------------------------------

#[test]
fn golden_three_tabs_with_status_light() {
    golden("three_tabs_light", &Scene::light(three_tabs(), 600.0));
}

#[test]
fn golden_three_tabs_with_status_dark() {
    golden(
        "three_tabs_dark",
        &Scene::new(three_tabs(), 600.0, 1.0, Theme::dark()),
    );
}

#[test]
fn golden_thirty_tabs_overflow_scrolled_to_the_selected_tab() {
    let mut scene = Scene::light(many_tabs(30).selected("t12"), 800.0);
    let offset = scene.strip().reveal(12);
    scene.set_scroll(offset);
    assert!(scene.strip().overflow());
    assert!(scene.strip().can_scroll_prev() && scene.strip().can_scroll_next());
    golden("overflow_30_light", &scene);
}

// ---------------------------------------------------------------------------------------------
// Bố cục
// ---------------------------------------------------------------------------------------------

#[test]
fn bar_is_as_tall_as_the_token_and_clips_to_its_own_rect() {
    for theme in [Theme::light(), Theme::dark()] {
        let height = theme.controls.tab_bar_height;
        let scene = Scene::new(three_tabs(), 600.0, 1.0, theme);
        let node = scene.node();
        assert_eq!(node.tag, "tab_bar");
        assert_eq!(node.rect, rect(0.0, 0.0, 600.0, height));
        assert_eq!(node.clip, Some(node.rect));
    }
}

#[test]
fn tabs_grow_to_max_shrink_to_min_then_overflow() {
    let wide = Scene::light(three_tabs(), 1000.0).strip();
    assert!(!wide.overflow());
    assert_eq!(wide.tab_width(), 220.0);

    let tight = Scene::light(three_tabs(), 300.0).strip();
    assert!(!tight.overflow());
    assert_eq!(tight.tab_width(), 100.0);

    let exact = Scene::light(three_tabs(), 288.0).strip();
    assert!(!exact.overflow());
    assert_eq!(exact.tab_width(), 96.0);

    let over = Scene::light(many_tabs(4), 380.0).strip();
    assert!(over.overflow(), "4 × 96 > 380");
    assert_eq!(over.tab_width(), 96.0);
    assert_eq!(over.strip_rect().size.width, 380.0 - 2.0 * 24.0);
    assert_eq!(over.max_scroll(), 4.0 * 96.0 - (380.0 - 48.0));

    let custom = Scene::light(three_tabs().tab_width(120.0, 150.0), 1000.0).strip();
    assert_eq!(custom.tab_width(), 150.0);
}

#[test]
fn tab_edges_share_borders_and_stay_on_the_pixel_grid() {
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let mut scene = Scene::new(many_tabs(30), 777.0, scale, Theme::light());
        scene.set_scroll(123.4);
        let strip = scene.strip();
        let on_grid = |v: f32| ((v * scale).round() - v * scale).abs() < 1.0e-3;
        for i in 0..29 {
            let (a, b) = (strip.tab_rect(i), strip.tab_rect(i + 1));
            assert!(
                (a.origin.x + a.size.width - b.origin.x).abs() < 1.0e-3,
                "khe giữa {i} và {}",
                i + 1
            );
            assert!(on_grid(a.origin.x), "scale {scale}, tab {i}");
            assert!(on_grid(a.origin.x + a.size.width), "scale {scale}, tab {i}");
            let close = strip.close_rect(i);
            assert!(
                on_grid(close.origin.x) && on_grid(close.origin.y),
                "scale {scale}"
            );
        }
    }
}

#[test]
fn selected_key_that_matches_no_tab_selects_nothing() {
    let bar = three_tabs().selected("khong-co");
    assert_eq!(bar.selected_index(), None);
    assert_eq!(three_tabs().selected_index(), Some(1));
    let scene = Scene::light(bar, 600.0);
    let flat = flat(&scene.paint());
    let primary = scene.theme.colors.primary;
    assert!(
        !flat
            .iter()
            .any(|p| matches!(p, Primitive::Rect(r) if r.fill == primary)),
        "không có vạch dưới khi không tab nào được chọn"
    );
}

// ---------------------------------------------------------------------------------------------
// Vẽ
// ---------------------------------------------------------------------------------------------

#[test]
fn selected_tab_has_a_two_dp_underline_and_a_different_fill_not_just_a_colour() {
    for theme in [Theme::light(), Theme::dark()] {
        let scene = Scene::new(three_tabs(), 600.0, 1.0, theme);
        let colors = &scene.theme.colors;
        let strip = scene.strip();
        let tab = strip.tab_rect(1);
        let prims = flat(&scene.paint());
        let rects: Vec<_> = prims
            .iter()
            .filter_map(|p| match p {
                Primitive::Rect(r) => Some(*r),
                _ => None,
            })
            .collect();
        let underline: Vec<_> = rects.iter().filter(|r| r.fill == colors.primary).collect();
        assert_eq!(underline.len(), 1, "đúng một vạch dưới");
        let line = underline[0].rect;
        assert_eq!(line.size.height, 2.0);
        assert_eq!(line.size.width, tab.size.width);
        assert_eq!(
            line.origin.y + line.size.height,
            tab.origin.y + tab.size.height
        );
        assert_eq!(line.origin.x, tab.origin.x);
        // Nền tab chọn là `surface`, nền thanh là `surface_variant`: khác nhau cả khi bỏ màu primary.
        assert!(
            rects
                .iter()
                .any(|r| r.fill == colors.surface && r.rect == tab)
        );
        assert!(
            rects
                .iter()
                .any(|r| r.fill == colors.surface_variant && r.rect == scene.node().rect)
        );
    }
}

#[test]
fn close_button_shows_only_on_the_selected_tab_when_nothing_is_hovered() {
    let scene = Scene::light(three_tabs(), 600.0);
    let list = scene.paint();
    let close_glyph = Icon::Close.glyph().expect("× là chữ");
    let count = texts(&list).iter().filter(|t| *t == close_glyph).count();
    assert_eq!(
        count, 1,
        "chỉ tab chọn có nút đóng (tab 3 đóng được nhưng không chọn)"
    );
}

#[test]
fn labels_and_badges_are_drawn_for_every_visible_tab() {
    let scene = Scene::light(three_tabs(), 600.0);
    let list = scene.paint();
    let texts = texts(&list);
    for want in ["Terminal", "Chờ nhập", "deploy", "!"] {
        assert!(
            texts.iter().any(|t| t == want),
            "thiếu chữ {want:?}: {texts:?}"
        );
    }
    for icon in [Icon::StatusWorking, Icon::StatusWaiting, Icon::StatusError] {
        let glyph = icon.glyph().expect("icon trạng thái là chữ");
        assert!(texts.iter().any(|t| t == glyph), "thiếu icon {icon:?}");
    }
}

#[test]
fn disabled_bar_fades_every_colour() {
    let el = Element::tab_bar(three_tabs()).disabled(true);
    let scene = Scene::from_element(el, 600.0, 1.0, Theme::light());
    let fade = scene.theme.colors.state_layers.disabled;
    for p in flat(&scene.paint()) {
        match p {
            Primitive::Text(t) => assert!(t.color.a <= fade + 1.0e-6, "chữ {:?} không mờ", t.text),
            Primitive::Rect(r) if r.fill != scene.theme.colors.background => {
                assert!(r.fill.a <= fade + 1.0e-6, "rect {:?} không mờ", r.rect);
            }
            _ => {}
        }
    }
}

#[test]
fn scroll_offset_is_a_paint_input_of_the_node() {
    let mut scene = Scene::light(many_tabs(30), 600.0);
    let at_start = dump_display_list(&scene.paint());
    scene.set_scroll(150.0);
    let scrolled = dump_display_list(&scene.paint());
    assert_ne!(at_start, scrolled);
    // Giá trị ngoài giới hạn được kẹp: cuộn quá xa cho cùng kết quả với cuộn tới cuối.
    scene.set_scroll(1.0e9);
    let far = dump_display_list(&scene.paint());
    scene.set_scroll(scene.strip().max_scroll());
    assert_eq!(far, dump_display_list(&scene.paint()));
    scene.set_scroll(f32::NAN);
    assert_eq!(dump_display_list(&scene.paint()), at_start, "NaN coi như 0");
}

#[test]
fn paint_is_deterministic() {
    let scene = Scene::light(three_tabs(), 600.0);
    assert_eq!(
        dump_display_list(&scene.paint()),
        dump_display_list(&scene.paint())
    );
}

// ---------------------------------------------------------------------------------------------
// Chuột
// ---------------------------------------------------------------------------------------------

#[test]
fn click_on_a_tab_selects_it_and_emits_on_select() {
    let scene = Scene::light(three_tabs(), 600.0);
    let strip = scene.strip();
    let bar = scene.bar();
    // Vùng nhãn của tab 3 (xa nút đóng).
    let target = Point::new(strip.tab_rect(2).origin.x + 20.0, 18.0);
    assert_eq!(bar.hit_test(&strip, target), Some(TabHit::Tab(2)));
    assert_eq!(
        bar.click(&strip, target, PointerButton::Primary),
        TabResponse::Select {
            index: 2,
            msg: select("t3")
        }
    );
    // Nhấp lại tab đang chọn vẫn phát on_select (app idempotent).
    let on_selected = Point::new(strip.tab_rect(1).origin.x + 20.0, 18.0);
    assert_eq!(
        bar.click(&strip, on_selected, PointerButton::Primary),
        TabResponse::Select {
            index: 1,
            msg: select("t2")
        }
    );
}

#[test]
fn click_on_the_close_button_emits_on_close_and_never_on_select() {
    let scene = Scene::light(three_tabs(), 600.0);
    let strip = scene.strip();
    let bar = scene.bar();
    for (index, key) in [(1usize, "t2"), (2, "t3")] {
        let target = centre(strip.close_rect(index));
        assert_eq!(bar.hit_test(&strip, target), Some(TabHit::Close(index)));
        assert_eq!(
            bar.click(&strip, target, PointerButton::Primary),
            TabResponse::Close {
                index,
                msg: close(key)
            },
            "tab {index}"
        );
    }
}

#[test]
fn tab_that_cannot_close_has_no_close_hit_area() {
    let scene = Scene::light(three_tabs(), 600.0);
    let strip = scene.strip();
    let bar = scene.bar();
    // Tab 1 không đóng được: chỗ nút đóng của nó là thân tab.
    let at_close_spot = centre(strip.close_rect(0));
    assert_eq!(bar.hit_test(&strip, at_close_spot), Some(TabHit::Tab(0)));
    assert_eq!(
        bar.click(&strip, at_close_spot, PointerButton::Primary),
        TabResponse::Select {
            index: 0,
            msg: select("t1")
        }
    );
    assert_eq!(
        bar.click(&strip, at_close_spot, PointerButton::Middle),
        TabResponse::Ignored,
        "nhấp giữa trên tab không đóng được"
    );
}

#[test]
fn middle_click_closes_a_tab_anywhere_on_it_even_when_not_selected() {
    let scene = Scene::light(three_tabs(), 600.0);
    let strip = scene.strip();
    let bar = scene.bar();
    let body = Point::new(strip.tab_rect(2).origin.x + 20.0, 18.0);
    assert_eq!(
        bar.click(&strip, body, PointerButton::Middle),
        TabResponse::Close {
            index: 2,
            msg: close("t3")
        }
    );
    let on_close_button = centre(strip.close_rect(1));
    assert_eq!(
        bar.click(&strip, on_close_button, PointerButton::Middle),
        TabResponse::Close {
            index: 1,
            msg: close("t2")
        }
    );
}

#[test]
fn clicks_outside_tabs_and_other_buttons_are_ignored() {
    let scene = Scene::light(three_tabs(), 600.0);
    let strip = scene.strip();
    let bar = scene.bar();
    for button in [
        PointerButton::Secondary,
        PointerButton::Back,
        PointerButton::Other(7),
    ] {
        let on_tab = Point::new(strip.tab_rect(0).origin.x + 20.0, 18.0);
        assert_eq!(bar.click(&strip, on_tab, button), TabResponse::Ignored);
    }
    let wide = Scene::light(three_tabs().tab_width(96.0, 100.0), 600.0);
    let wide_strip = wide.strip();
    let blank = Point::new(450.0, 18.0); // 3 × 100 = 300: phần bên phải trống
    assert_eq!(wide.bar().hit_test(&wide_strip, blank), None);
    assert_eq!(
        wide.bar().click(&wide_strip, blank, PointerButton::Primary),
        TabResponse::Ignored
    );
    assert_eq!(
        bar.hit_test(&strip, Point::new(10.0, 40.0)),
        None,
        "dưới thanh"
    );
    assert_eq!(bar.hit_test(&strip, Point::new(f32::NAN, 5.0)), None);
}

// ---------------------------------------------------------------------------------------------
// Bàn phím
// ---------------------------------------------------------------------------------------------

fn press(bar: &TabBar<Msg>, key: Key) -> TabResponse<Msg> {
    bar.key(&key, &Modifiers::default())
}

fn named(key: NamedKey) -> Key {
    Key::Named(key)
}

fn chose(index: usize, key: &str) -> TabResponse<Msg> {
    TabResponse::Select {
        index,
        msg: select(key),
    }
}

#[test]
fn arrows_move_and_select_at_once_and_wrap_around() {
    let bar = three_tabs(); // chọn t2
    assert_eq!(press(&bar, named(NamedKey::ArrowRight)), chose(2, "t3"));
    assert_eq!(press(&bar, named(NamedKey::ArrowLeft)), chose(0, "t1"));
    let last = three_tabs().selected("t3");
    assert_eq!(press(&last, named(NamedKey::ArrowRight)), chose(0, "t1"));
    let first = three_tabs().selected("t1");
    assert_eq!(press(&first, named(NamedKey::ArrowLeft)), chose(2, "t3"));
}

#[test]
fn home_and_end_jump_to_the_ends() {
    let bar = three_tabs();
    assert_eq!(press(&bar, named(NamedKey::Home)), chose(0, "t1"));
    assert_eq!(press(&bar, named(NamedKey::End)), chose(2, "t3"));
}

#[test]
fn delete_closes_the_selected_tab_only_when_it_can_close() {
    let bar = three_tabs(); // t2 đóng được
    assert_eq!(
        press(&bar, named(NamedKey::Delete)),
        TabResponse::Close {
            index: 1,
            msg: close("t2")
        }
    );
    let fixed = three_tabs().selected("t1"); // t1 không đóng được
    assert_eq!(press(&fixed, named(NamedKey::Delete)), TabResponse::Ignored);
}

#[test]
fn enter_and_space_select_the_current_tab() {
    let bar = three_tabs();
    for key in [
        named(NamedKey::Enter),
        named(NamedKey::Space),
        Key::Character(" ".to_owned()),
    ] {
        assert_eq!(press(&bar, key), chose(1, "t2"));
    }
}

#[test]
fn keys_with_ctrl_alt_or_logo_and_unrelated_keys_are_left_to_the_app() {
    let bar = three_tabs();
    for set in [
        |m: &mut Modifiers| m.ctrl = true,
        |m: &mut Modifiers| m.alt = true,
        |m: &mut Modifiers| m.logo = true,
    ] {
        let mut modifiers = Modifiers::default();
        set(&mut modifiers);
        for key in [
            named(NamedKey::ArrowRight),
            named(NamedKey::Delete),
            named(NamedKey::Tab),
        ] {
            assert_eq!(bar.key(&key, &modifiers), TabResponse::Ignored);
        }
    }
    for key in [
        named(NamedKey::Tab),
        named(NamedKey::Escape),
        Key::Character("a".to_owned()),
        Key::Unidentified,
    ] {
        assert_eq!(press(&bar, key), TabResponse::Ignored);
    }
}

#[test]
fn keyboard_without_a_selected_tab_enters_at_the_ends() {
    let bar = three_tabs().selected("khong-co");
    assert_eq!(press(&bar, named(NamedKey::ArrowRight)), chose(0, "t1"));
    assert_eq!(press(&bar, named(NamedKey::ArrowLeft)), chose(2, "t3"));
    assert_eq!(press(&bar, named(NamedKey::Enter)), TabResponse::Ignored);
    assert_eq!(press(&bar, named(NamedKey::Delete)), TabResponse::Ignored);
    let empty: TabBar<Msg> = TabBar::new(vec![]);
    for key in [
        named(NamedKey::ArrowRight),
        named(NamedKey::Home),
        named(NamedKey::End),
    ] {
        assert_eq!(press(&empty, key), TabResponse::Ignored);
    }
}

// ---------------------------------------------------------------------------------------------
// Cuộn
// ---------------------------------------------------------------------------------------------

#[test]
fn wheel_scrolls_horizontally_clamped_and_leaves_a_fitting_bar_alone() {
    let fits = Scene::light(three_tabs(), 600.0);
    assert_eq!(
        fits.bar()
            .wheel(&fits.strip(), ScrollDelta::Lines { x: 0.0, y: -3.0 }),
        TabResponse::Ignored
    );

    let scene = Scene::light(many_tabs(30), 600.0);
    let strip = scene.strip();
    let bar = scene.bar();
    // Cuộn xuống (y < 0) đi sang phải; 48 dp mỗi dòng.
    assert_eq!(
        bar.wheel(&strip, ScrollDelta::Lines { x: 0.0, y: -2.0 }),
        TabResponse::Scroll(96.0)
    );
    assert_eq!(
        bar.wheel(&strip, ScrollDelta::Points { x: 0.0, y: -10.0 }),
        TabResponse::Scroll(10.0)
    );
    // Trục ngang cũng cuộn, x > 0 sang phải.
    assert_eq!(
        bar.wheel(&strip, ScrollDelta::Points { x: 25.0, y: 0.0 }),
        TabResponse::Scroll(25.0)
    );
    // Ở đầu trái, cuộn thêm sang trái không đổi gì.
    assert_eq!(
        bar.wheel(&strip, ScrollDelta::Lines { x: 0.0, y: 3.0 }),
        TabResponse::Ignored
    );
    // Cuộn quá xa bị kẹp ở cuối.
    assert_eq!(
        bar.wheel(&strip, ScrollDelta::Points { x: 0.0, y: -1.0e9 }),
        TabResponse::Scroll(strip.max_scroll())
    );
}

#[test]
fn scroll_buttons_step_one_tab_and_disappear_at_the_ends() {
    let mut scene = Scene::light(many_tabs(30), 600.0);
    let strip = scene.strip();
    let bar = scene.bar();
    let (prev, next) = (centre(strip.prev_button()), centre(strip.next_button()));
    // Ở đầu: ◂ không dùng được.
    assert_eq!(bar.hit_test(&strip, prev), None);
    assert_eq!(
        bar.click(&strip, prev, PointerButton::Primary),
        TabResponse::Ignored
    );
    assert_eq!(bar.hit_test(&strip, next), Some(TabHit::ScrollNext));
    assert_eq!(
        bar.click(&strip, next, PointerButton::Primary),
        TabResponse::Scroll(96.0)
    );
    // Nút giữa trên nút cuộn không làm gì.
    assert_eq!(
        bar.click(&strip, next, PointerButton::Middle),
        TabResponse::Ignored
    );

    scene.set_scroll(96.0);
    let strip = scene.strip();
    assert_eq!(
        scene.bar().click(&strip, prev, PointerButton::Primary),
        TabResponse::Scroll(0.0)
    );

    scene.set_scroll(strip.max_scroll());
    let strip = scene.strip();
    assert_eq!(
        scene.bar().hit_test(&strip, next),
        None,
        "ở cuối: ▸ không dùng được"
    );
    assert_eq!(scene.bar().hit_test(&strip, prev), Some(TabHit::ScrollPrev));
}

#[test]
fn glyphs_of_the_scroll_buttons_are_drawn_only_when_usable() {
    let mut scene = Scene::light(many_tabs(30), 600.0);
    let has = |scene: &Scene, glyph: &str| texts(&scene.paint()).iter().any(|t| t == glyph);
    let prev = "\u{25C2}";
    let next = Icon::ChevronRight.glyph().expect("▸ là chữ");
    assert!(!has(&scene, prev) && has(&scene, next));
    scene.set_scroll(100.0);
    assert!(has(&scene, prev) && has(&scene, next));
    scene.set_scroll(scene.strip().max_scroll());
    assert!(has(&scene, prev) && !has(&scene, next));
}

#[test]
fn reveal_brings_any_tab_fully_into_the_strip_with_minimal_movement() {
    let mut scene = Scene::light(many_tabs(30), 600.0);
    for index in [0usize, 5, 17, 29] {
        let offset = scene.strip().reveal(index);
        scene.set_scroll(offset);
        let strip = scene.strip();
        let (tab, view) = (strip.tab_rect(index), strip.strip_rect());
        assert!(tab.origin.x >= view.origin.x - 1.0e-3, "tab {index}");
        assert!(
            tab.origin.x + tab.size.width <= view.origin.x + view.size.width + 1.0e-3,
            "tab {index}"
        );
        assert_eq!(
            strip.reveal(index),
            strip.scroll(),
            "đã thấy thì giữ nguyên"
        );
    }
    // Tab đã thấy: không dịch. Tab ở ngay phải mép: dịch vừa đủ.
    scene.set_scroll(0.0);
    let strip = scene.strip();
    let view = strip.strip_rect().size.width;
    let first_hidden = (view / 96.0).floor() as usize; // tab đầu tiên chưa thấy trọn
    assert_eq!(strip.reveal(0), 0.0);
    assert_eq!(
        strip.reveal(first_hidden),
        (first_hidden as f32 + 1.0) * 96.0 - view
    );
}

// ---------------------------------------------------------------------------------------------
// Vùng bấm, huy hiệu, hiệu năng
// ---------------------------------------------------------------------------------------------

#[test]
fn touch_targets_are_at_least_24_dp() {
    for scale in [1.0f32, 1.25, 1.5, 2.0] {
        for bar in [three_tabs(), many_tabs(30)] {
            let mut scene = Scene::new(bar, 600.0, scale, Theme::light());
            let min = scene.theme.controls.min_target;
            assert!(min >= 24.0);
            for offset in [0.0, 100.0, f32::MAX] {
                scene.set_scroll(offset);
                let strip = scene.strip();
                for i in strip.visible_range() {
                    let tab = strip.tab_rect(i);
                    assert!(
                        tab.size.width >= min && tab.size.height >= min,
                        "tab {i} @{scale}"
                    );
                    if scene.bar().tabs()[i].on_close.is_some() {
                        let close = strip.close_rect(i);
                        assert!(
                            close.size.width >= min - 1.0e-3 && close.size.height >= min - 1.0e-3,
                            "nút đóng {i} @{scale}: {close:?}"
                        );
                        // Nút đóng nằm trọn trong tab của nó.
                        assert!(close.origin.x >= tab.origin.x);
                        assert!(close.origin.x + close.size.width <= tab.origin.x + tab.size.width);
                    }
                }
                if strip.overflow() {
                    for button in [strip.prev_button(), strip.next_button()] {
                        assert!(button.size.width >= min && button.size.height >= min);
                    }
                }
            }
        }
    }
}

#[test]
fn every_status_icon_has_its_own_glyph_and_readable_label() {
    let icons = [
        (Icon::StatusWorking, ColorRole::Success),
        (Icon::StatusWaiting, ColorRole::Warning),
        (Icon::StatusDone, ColorRole::Success),
        (Icon::StatusError, ColorRole::Error),
        (Icon::StatusIdle, ColorRole::TextSecondary),
    ];
    let mut glyphs = Vec::new();
    let mut labels = Vec::new();
    for (icon, color) in icons {
        let badge = StatusBadge::new(icon, color, icon.label());
        assert!(!badge.label.is_empty());
        glyphs.push(icon.glyph().expect("icon trạng thái là chữ"));
        labels.push(badge.label.clone());
    }
    assert!(all_distinct(&glyphs), "glyph trùng: {glyphs:?}");
    assert!(all_distinct(&labels), "nhãn trùng: {labels:?}");
    assert_eq!(
        StatusBadge::new(Icon::StatusError, ColorRole::Error, "Lỗi")
            .text("!")
            .text,
        Some("!".to_owned())
    );
}

#[test]
fn badges_keep_aa_contrast_in_both_themes_for_every_status_role() {
    let roles = [
        ColorRole::Success,
        ColorRole::Warning,
        ColorRole::Error,
        ColorRole::Primary,
    ];
    for theme in [Theme::light(), Theme::dark()] {
        for role in roles {
            let bar = TabBar::new(vec![
                tab("a", "Một").status(StatusBadge::new(Icon::StatusWorking, role, "x").text("!")),
                tab("b", "Hai").status(StatusBadge::new(Icon::StatusError, role, "y").text("!")),
            ])
            .selected("a");
            let scene = Scene::new(bar, 600.0, 1.0, theme);
            assert_clean(&scene.paint(), &scene.theme);
        }
    }
}

#[test]
fn work_is_bounded_by_the_visible_tabs_not_by_the_tab_count() {
    let primitives = |n: usize| {
        let scene = Scene::light(many_tabs(n).selected("t0"), 600.0);
        let strip = scene.strip();
        let visible = strip.visible_range().len();
        let list = scene.paint();
        (visible, flat(&list).len(), texts(&list).len())
    };
    let (v30, p30, t30) = primitives(30);
    let (v1000, p1000, t1000) = primitives(1000);
    let (v100000, p100000, _) = primitives(100_000);
    assert_eq!(v30, v1000);
    assert_eq!(v30, v100000);
    assert!(
        v30 <= 8,
        "dải 552 dp / 96 dp chứa nhiều nhất 7 tab giao: {v30}"
    );
    assert_eq!(p30, p1000, "số primitive không đổi theo số tab");
    assert_eq!(p30, p100000);
    assert_eq!(t30, t1000);
    // Hit-test cũng không phụ thuộc số tab: tab cuối khi cuộn tới cuối.
    let mut scene = Scene::light(many_tabs(100_000), 600.0);
    scene.set_scroll(f32::MAX);
    let strip = scene.strip();
    let hit = scene.bar().hit_test(
        &strip,
        Point::new(strip.tab_rect(99_999).origin.x + 20.0, 18.0),
    );
    assert_eq!(hit, Some(TabHit::Tab(99_999)));
}

#[test]
fn bar_resolves_ids_like_any_leaf_and_keeps_state_across_reconcile() {
    let mut scene = Scene::light(many_tabs(30), 600.0);
    scene.set_scroll(77.0);
    let report = scene
        .runtime
        .reconcile(&scene.root.clone())
        .expect("reconcile lại");
    assert!(report.added.is_empty() && report.removed.is_empty() && report.reset.is_empty());
    assert_eq!(scene.scroll(), 77.0, "độ lệch cuộn sống qua reconcile");
    assert_eq!(
        scene.ids.len(),
        2,
        "cột + thanh: tab không có WidgetId riêng"
    );
}

#[test]
fn colors_come_from_the_theme_roles() {
    let scene = Scene::light(three_tabs(), 600.0);
    let colors = &scene.theme.colors;
    let want = |c: Color| {
        flat(&scene.paint())
            .iter()
            .any(|p| matches!(p, Primitive::Text(t) if t.color == c))
    };
    assert!(want(colors.on_surface), "nhãn tab chọn");
    assert!(want(colors.text_secondary), "nhãn tab khác");
    assert!(want(colors.success) && want(colors.warning) && want(colors.error));
}

/// Đo layout + vẽ của thanh 30 và 1.000 tab (chỉ in, không assert thời gian). Chạy:
/// `cargo test --release -p macon-ui --test tabs -- --ignored --nocapture`.
#[test]
#[ignore = "bench: chạy với --release --ignored --nocapture"]
fn tab_bar_bench() {
    for n in [3usize, 30, 1_000, 100_000] {
        let scene = Scene::light(many_tabs(n).selected("t1"), 1280.0);
        let mut layout_ns = Vec::new();
        let mut paint_ns = Vec::new();
        for _ in 0..300 {
            let t = Instant::now();
            let tree = layout(
                &scene.root,
                &LayoutInput::new(Size::new(1280.0, 120.0), 1.0, &scene.theme),
                &mut FixedAdvanceMeasure::new(0.5),
                &scene.runtime,
            )
            .expect("layout");
            layout_ns.push(t.elapsed().as_nanos());
            let t = Instant::now();
            let list = paint(
                &scene.root,
                &tree,
                &scene.runtime,
                &PaintInput::new(&scene.theme, 1.0),
            )
            .expect("paint");
            paint_ns.push(t.elapsed().as_nanos());
            std::hint::black_box(list);
        }
        let pct = |v: &mut Vec<u128>, p: f64| {
            v.sort_unstable();
            v[((v.len() - 1) as f64 * p) as usize] as f64 / 1000.0
        };
        println!(
            "tabs={n:>6}  layout p50={:>8.2}us p95={:>8.2}us   paint p50={:>8.2}us p95={:>8.2}us",
            pct(&mut layout_ns.clone(), 0.5),
            pct(&mut layout_ns, 0.95),
            pct(&mut paint_ns.clone(), 0.5),
            pct(&mut paint_ns, 0.95),
        );
    }
}
