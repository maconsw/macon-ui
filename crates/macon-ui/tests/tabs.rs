//! Test của thanh tab (U-TABS): golden `DisplayList`, hình học, hit-test, sự kiện thuần (chuột, bàn phím, con
//! lăn), vùng bấm, tương phản, huy hiệu trạng thái, giới hạn việc theo số tab thấy được. Chạy thuần CPU, không
//! font, không GPU.
//!
//! Golden nằm ở `tests/golden/tabs/`; ghi lại bằng `MACON_UI_UPDATE_GOLDEN=1`. Layout là `layout()` thật của U3 (đo
//! giả 0,5 em/ký tự).
//!
//! Sự kiện được thử ở hai tầng: các hàm thuần `TabBar::hit_test/click/key/wheel`, và phần ghép vào U6 qua `UiApp`
//! thật (`Harness`: hover, nhấp nút chính và nút giữa, con lăn, bàn phím, đưa tab chọn vào khung, vô hiệu).
//! `audit_targets` chỉ thấy node thanh; vùng bấm con (tab, nút đóng, nút cuộn) được kiểm ở
//! `touch_targets_are_at_least_24_dp` trên phần thật sự nhận click.

use std::path::PathBuf;
use std::time::Instant;

use macon_ui::app::{UiApp, UiCx};
use macon_ui::components::{Element, ElementKind};
use macon_ui::engine::display_list::{ClipShape, DisplayList, Primitive};
use macon_ui::engine::geometry::{Color, Point, Rect, Size};
use macon_ui::engine::input::{ButtonState, Key, Modifiers, NamedKey, PointerButton, ScrollDelta};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::icons::Icon;
use macon_ui::id::WidgetId;
use macon_ui::layouts::{
    FixedAdvanceMeasure, LayoutInput, LayoutNode, LayoutTree, Length, TextMeasure, layout,
};
use macon_ui::paint::{PaintInput, paint};
use macon_ui::runtime::{EventFlow, Ui, UiRuntime, resolve_ids};
use macon_ui::styles::audit_text_contrast;
use macon_ui::testing::{
    FakeHost, Harness, assert_golden, audit_targets, audit_text_sizes, dump_display_list,
};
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
    // Codex tabs-r3 #5: khoá đã chọn không khớp tab nào thì cũng không có khoá chọn (cùng điều kiện với chỉ số).
    assert_eq!(bar.selected_key(), None);
    assert_eq!(three_tabs().selected_index(), Some(1));
    assert_eq!(three_tabs().selected_key().map(|k| k.as_str()), Some("t2"));
    assert_eq!(many_tabs(3).selected_key(), None, "chưa chọn");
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
                Primitive::Rect(r) => Some(r.clone()),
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
    assert_eq!(bar.hit_test(&strip, target, None), Some(TabHit::Tab(2)));
    assert_eq!(
        bar.click(&strip, target, PointerButton::Primary, None),
        TabResponse::Select {
            index: 2,
            msg: select("t3")
        }
    );
    // Nhấp lại tab đang chọn vẫn phát on_select (app idempotent).
    let on_selected = Point::new(strip.tab_rect(1).origin.x + 20.0, 18.0);
    assert_eq!(
        bar.click(&strip, on_selected, PointerButton::Primary, None),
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
    // Tab 2 (t2) đang chọn: nút hiện dù không hover. Tab 3 (t3) không chọn: nút hiện khi được trỏ tới.
    for (index, key, hovered) in [(1usize, "t2", None), (1, "t2", Some(2)), (2, "t3", Some(2))] {
        let target = centre(strip.close_rect(index));
        assert!(bar.close_visible(&strip, index, hovered));
        assert_eq!(
            bar.hit_test(&strip, target, hovered),
            Some(TabHit::Close(index))
        );
        assert_eq!(
            bar.click(&strip, target, PointerButton::Primary, hovered),
            TabResponse::Close {
                index,
                msg: close(key)
            },
            "tab {index}, hover {hovered:?}"
        );
    }
}

/// Codex tabs-r1 #1: nút đóng chỉ bấm được khi đang hiện (cùng điều kiện với vẽ).
#[test]
fn a_primary_click_where_a_hidden_close_button_would_be_selects_the_tab() {
    let scene = Scene::light(three_tabs(), 600.0);
    let strip = scene.strip();
    let bar = scene.bar();
    // Tab 3 (t3) đóng được nhưng không chọn, không hover: nút đóng không vẽ, chỗ đó là thân tab.
    let spot = centre(strip.close_rect(2));
    for hovered in [None, Some(0), Some(1)] {
        assert!(!bar.close_visible(&strip, 2, hovered));
        assert_eq!(bar.hit_test(&strip, spot, hovered), Some(TabHit::Tab(2)));
        assert_eq!(
            bar.click(&strip, spot, PointerButton::Primary, hovered),
            TabResponse::Select {
                index: 2,
                msg: select("t3")
            }
        );
        // Nhấp giữa vẫn đóng (không phụ thuộc nút hiện hay không).
        assert_eq!(
            bar.click(&strip, spot, PointerButton::Middle, hovered),
            TabResponse::Close {
                index: 2,
                msg: close("t3")
            }
        );
    }
    // Vẽ dùng cùng điều kiện: không hover thì đúng một nút đóng (của tab chọn), như
    // `close_button_shows_only_on_the_selected_tab_when_nothing_is_hovered`.
    let glyph = Icon::Close.glyph().expect("× là chữ");
    assert_eq!(
        texts(&scene.paint()).iter().filter(|t| *t == glyph).count(),
        1
    );
}

/// Nút đóng lộ một phần ở mép dải tab (tab bị cuộn khuất một phần) không hiện và không bấm được.
#[test]
fn a_close_button_cut_by_the_strip_edge_is_neither_drawn_nor_clickable() {
    let mut scene = Scene::light(many_tabs(30).selected("t0"), 600.0);
    // Cuộn sao cho nút đóng của tab 0 (sát mép phải tab) vắt qua mép trái dải tab.
    let strip = scene.strip();
    let close0 = strip.close_rect(0);
    let cut = close0.origin.x + close0.size.width / 2.0 - strip.strip_rect().origin.x;
    scene.set_scroll(cut);
    let strip = scene.strip();
    let close0 = strip.close_rect(0);
    assert!(close0.origin.x < strip.strip_rect().origin.x);
    assert!(close0.origin.x + close0.size.width > strip.strip_rect().origin.x);
    assert!(!scene.bar().close_visible(&strip, 0, Some(0)));
    let visible_half = Point::new(
        strip.strip_rect().origin.x + 1.0,
        close0.origin.y + close0.size.height / 2.0,
    );
    assert_eq!(
        scene.bar().hit_test(&strip, visible_half, Some(0)),
        Some(TabHit::Tab(0))
    );
    let glyph = Icon::Close.glyph().expect("× là chữ");
    assert!(!texts(&scene.paint()).iter().any(|t| t == glyph));
}

#[test]
fn tab_that_cannot_close_has_no_close_hit_area() {
    let scene = Scene::light(three_tabs(), 600.0);
    let strip = scene.strip();
    let bar = scene.bar();
    // Tab 1 không đóng được: chỗ nút đóng của nó là thân tab.
    let at_close_spot = centre(strip.close_rect(0));
    assert_eq!(
        bar.hit_test(&strip, at_close_spot, None),
        Some(TabHit::Tab(0))
    );
    assert_eq!(
        bar.click(&strip, at_close_spot, PointerButton::Primary, None),
        TabResponse::Select {
            index: 0,
            msg: select("t1")
        }
    );
    assert_eq!(
        bar.click(&strip, at_close_spot, PointerButton::Middle, None),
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
        bar.click(&strip, body, PointerButton::Middle, None),
        TabResponse::Close {
            index: 2,
            msg: close("t3")
        }
    );
    let on_close_button = centre(strip.close_rect(1));
    assert_eq!(
        bar.click(&strip, on_close_button, PointerButton::Middle, None),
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
        assert_eq!(
            bar.click(&strip, on_tab, button, None),
            TabResponse::Ignored
        );
    }
    let wide = Scene::light(three_tabs().tab_width(96.0, 100.0), 600.0);
    let wide_strip = wide.strip();
    let blank = Point::new(450.0, 18.0); // 3 × 100 = 300: phần bên phải trống
    assert_eq!(wide.bar().hit_test(&wide_strip, blank, None), None);
    assert_eq!(
        wide.bar()
            .click(&wide_strip, blank, PointerButton::Primary, None),
        TabResponse::Ignored
    );
    assert_eq!(
        bar.hit_test(&strip, Point::new(10.0, 40.0), None),
        None,
        "dưới thanh"
    );
    assert_eq!(bar.hit_test(&strip, Point::new(f32::NAN, 5.0), None), None);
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
    for x in [25.0, -25.0] {
        assert_eq!(
            fits.bar()
                .wheel(&fits.strip(), ScrollDelta::Points { x, y: 0.0 }),
            TabResponse::Ignored
        );
    }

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
    // Trục ngang cùng chiều với `scroll_row`: x < 0 sang phải, x > 0 về đầu (ở đầu trái thì không đổi).
    assert_eq!(
        bar.wheel(&strip, ScrollDelta::Points { x: -25.0, y: 0.0 }),
        TabResponse::Scroll(25.0)
    );
    assert_eq!(
        bar.wheel(&strip, ScrollDelta::Points { x: 25.0, y: 0.0 }),
        TabResponse::Ignored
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

/// Codex tabs-r1 #6: bước cuộn cực lớn (`f32::MAX` dòng × 48 dp) không tràn thành vô cực rồi bị kẹp về 0: kẹp theo
/// hướng, từ một độ lệch khác 0.
#[test]
fn huge_wheel_steps_clamp_in_their_direction() {
    let mut scene = Scene::light(many_tabs(30), 600.0);
    scene.set_scroll(100.0);
    let strip = scene.strip();
    assert_eq!(strip.scroll(), 100.0);
    let bar = scene.bar();
    let max = strip.max_scroll();
    for (delta, want) in [
        (
            ScrollDelta::Lines {
                x: -f32::MAX,
                y: 0.0,
            },
            max,
        ),
        (
            ScrollDelta::Lines {
                x: 0.0,
                y: -f32::MAX,
            },
            max,
        ),
        (
            ScrollDelta::Points {
                x: -f32::MAX,
                y: 0.0,
            },
            max,
        ),
        (
            ScrollDelta::Lines {
                x: f32::MAX,
                y: 0.0,
            },
            0.0,
        ),
        (
            ScrollDelta::Lines {
                x: 0.0,
                y: f32::MAX,
            },
            0.0,
        ),
        (
            ScrollDelta::Points {
                x: f32::MAX,
                y: 0.0,
            },
            0.0,
        ),
    ] {
        assert_eq!(
            bar.wheel(&strip, delta),
            TabResponse::Scroll(want),
            "{delta:?}"
        );
    }
    // Độ lệch vô cực trong state cũng kẹp theo hướng (+∞ về cuối, −∞ và NaN về đầu).
    assert_eq!(strip.clamp_scroll(f32::INFINITY), max);
    assert_eq!(strip.clamp_scroll(f32::NEG_INFINITY), 0.0);
    assert_eq!(strip.clamp_scroll(f32::NAN), 0.0);
}

/// Codex tabs-r1 #5: chỉ số ngoài phạm vi (kể cả `usize::MAX`) cho hình chữ nhật rỗng, không panic khi kiểm tràn.
#[test]
fn out_of_range_tab_indices_give_empty_rects() {
    for (bar, width) in [
        (many_tabs(1), 600.0),
        (many_tabs(30), 600.0),
        (many_tabs(0), 600.0),
    ] {
        let scene = Scene::light(bar, width);
        let strip = scene.strip();
        for index in [strip.count(), strip.count() + 1, usize::MAX] {
            for r in [strip.tab_rect(index), strip.close_rect(index)] {
                assert_eq!(r.size, Size::new(0.0, 0.0), "chỉ số {index}");
                assert!(!r.contains(r.origin));
            }
            assert_eq!(strip.reveal(index), strip.scroll());
            assert!(!scene.bar().close_visible(&strip, index, Some(index)));
        }
    }
}

#[test]
fn scroll_buttons_step_one_tab_and_disappear_at_the_ends() {
    let mut scene = Scene::light(many_tabs(30), 600.0);
    let strip = scene.strip();
    let bar = scene.bar();
    let (prev, next) = (centre(strip.prev_button()), centre(strip.next_button()));
    // Ở đầu: ◂ không dùng được.
    assert_eq!(bar.hit_test(&strip, prev, None), None);
    assert_eq!(
        bar.click(&strip, prev, PointerButton::Primary, None),
        TabResponse::Ignored
    );
    assert_eq!(bar.hit_test(&strip, next, None), Some(TabHit::ScrollNext));
    assert_eq!(
        bar.click(&strip, next, PointerButton::Primary, None),
        TabResponse::Scroll(96.0)
    );
    // Nút giữa trên nút cuộn không làm gì.
    assert_eq!(
        bar.click(&strip, next, PointerButton::Middle, None),
        TabResponse::Ignored
    );

    scene.set_scroll(96.0);
    let strip = scene.strip();
    assert_eq!(
        scene
            .bar()
            .click(&strip, prev, PointerButton::Primary, None),
        TabResponse::Scroll(0.0)
    );

    scene.set_scroll(strip.max_scroll());
    let strip = scene.strip();
    assert_eq!(
        scene.bar().hit_test(&strip, next, None),
        None,
        "ở cuối: ▸ không dùng được"
    );
    assert_eq!(
        scene.bar().hit_test(&strip, prev, None),
        Some(TabHit::ScrollPrev)
    );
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

/// Codex tabs-r2 #4: ở thanh 72 dp dải tab (24 dp) hẹp hơn một tab (96 dp); trước đây `reveal(0)` từ 0 cho 72 (đẩy cả
/// vùng nhãn ra khỏi dải) rồi gọi lại cho 0. Nay `reveal` idempotent ở mọi bề rộng; dải rộng ít nhất một tab thì tab
/// thấy trọn, hẹp hơn thì mép trái tab nằm ở mép trái dải.
#[test]
fn reveal_is_idempotent_and_aligns_the_tab_start_when_the_strip_is_narrower_than_a_tab() {
    let at_72 = Scene::light(many_tabs(30), 72.0).strip();
    assert_eq!(at_72.reveal(0), 0.0);
    assert_eq!(at_72.reveal(1), 96.0);
    for width in [20.0, 71.0, 72.0, 143.0, 144.0, 600.0] {
        let mut scene = Scene::light(many_tabs(30), width);
        let max = scene.strip().max_scroll();
        for index in [0usize, 1, 15, 29] {
            for start in [0.0, 50.0, max / 2.0, max] {
                scene.set_scroll(start);
                let once = scene.strip().reveal(index);
                scene.set_scroll(once);
                let strip = scene.strip();
                let case = format!("{width} dp, tab {index}, từ {start}");
                assert_eq!(strip.reveal(index), once, "idempotent: {case}");
                let (tab, view) = (strip.tab_rect(index), strip.strip_rect());
                if strip.tab_width() <= view.size.width {
                    assert!(tab.origin.x >= view.origin.x - 1.0e-3, "{case}");
                    assert!(
                        tab.origin.x + tab.size.width <= view.origin.x + view.size.width + 1.0e-3,
                        "{case}"
                    );
                } else {
                    assert_eq!(tab.origin.x, view.origin.x, "mép trái tab: {case}");
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Vùng bấm, huy hiệu, hiệu năng
// ---------------------------------------------------------------------------------------------

/// Phần giao của hai hình chữ nhật theo chiều ngang (rộng 0 nếu không giao).
fn clip_x(a: Rect, b: Rect) -> Rect {
    let x0 = a.origin.x.max(b.origin.x);
    let x1 = (a.origin.x + a.size.width).min(b.origin.x + b.size.width);
    Rect::new(
        Point::new(x0, a.origin.y),
        Size::new((x1 - x0).max(0.0), a.size.height),
    )
}

/// Vùng bấm **thật** (Codex tabs-r1 #3): hit-test chỉ nhận click trong dải tab, nên đo `tab_rect ∩ strip_rect`, không
/// phải `tab_rect` nguyên vẹn. Chính sách (cùng `audit_targets` của U6): tab nằm trọn trong dải có vùng ≥ 24 dp; tab
/// ở mép bị cuộn khuất một phần chỉ nhận click ở phần lộ ra (vùng phụ thuộc vị trí cuộn, có thể < 24 dp), và
/// `reveal`/chọn tab đưa tab trọn vào dải; nút đóng chỉ hiện và bấm được khi nằm trọn trong phần thấy được của chính
/// tab đó (Codex tabs-r4) nên luôn ≥ 24 dp.
#[test]
fn touch_targets_are_at_least_24_dp() {
    for scale in [1.0f32, 1.25, 1.5, 2.0] {
        for bar in [three_tabs(), many_tabs(30)] {
            let mut scene = Scene::new(bar, 600.0, scale, Theme::light());
            let min = scene.theme.controls.min_target;
            assert!(min >= 24.0);
            for offset in [0.0, 80.0, 100.0, 1234.5, f32::MAX] {
                scene.set_scroll(offset);
                let strip = scene.strip();
                let view = strip.strip_rect();
                for i in strip.visible_range() {
                    let tab = strip.tab_rect(i);
                    let live = clip_x(tab, view);
                    assert!(
                        tab.size.width >= min && tab.size.height >= min,
                        "tab {i} @{scale}"
                    );
                    let whole = (live.size.width - tab.size.width).abs() < 1.0e-3;
                    if whole {
                        assert!(live.size.width >= min, "tab trọn {i} @{scale}");
                    }
                    // Vùng nhận click đúng bằng phần lộ ra: trong phần đó là tab `i`, ngoài dải thì không.
                    if live.size.width > 0.0 {
                        let inside =
                            Point::new(live.origin.x + live.size.width / 2.0, centre(tab).y);
                        assert!(matches!(
                            scene.bar().hit_test(&strip, inside, None),
                            Some(TabHit::Tab(j) | TabHit::Close(j)) if j == i
                        ));
                    }
                    if !whole {
                        let hidden = if tab.origin.x < view.origin.x {
                            Point::new(view.origin.x - 0.5, centre(tab).y)
                        } else {
                            Point::new(view.origin.x + view.size.width + 0.5, centre(tab).y)
                        };
                        assert_ne!(strip.tab_at(hidden), Some(i), "phần khuất của tab {i}");
                    }
                    if scene.bar().close_visible(&strip, i, Some(i)) {
                        let close = strip.close_rect(i);
                        let live_close = clip_x(close, view);
                        assert!(
                            live_close.size.width >= min - 1.0e-3
                                && close.size.height >= min - 1.0e-3,
                            "nút đóng {i} @{scale}: {close:?}"
                        );
                        // Nút đóng nằm trọn trong tab của nó.
                        assert!(close.origin.x >= tab.origin.x);
                        assert!(close.origin.x + close.size.width <= tab.origin.x + tab.size.width);
                    }
                }
                if strip.has_scroll_buttons() {
                    for button in [strip.prev_button(), strip.next_button()] {
                        assert!(button.size.width >= min && button.size.height >= min);
                    }
                }
            }
            // Đưa từng tab vào khung (như khi chọn): vùng bấm là cả tab.
            for i in 0..scene.bar().tabs().len() {
                let offset = scene.strip().reveal(i);
                scene.set_scroll(offset);
                let strip = scene.strip();
                let live = clip_x(strip.tab_rect(i), strip.strip_rect());
                assert!(
                    live.size.width >= min,
                    "tab {i} sau reveal @{scale}: {live:?}"
                );
            }
        }
    }
}

/// Codex tabs-r1 #2: thanh quá hẹp cho hai nút cuộn và một dải tab không có nút cuộn (hai nút không bao giờ chồng
/// nhau); tab vẫn bấm được và cuộn được bằng con lăn. Ngưỡng là `3 × min_target` (72 dp): 72 có nút, 71 và 20 không.
#[test]
fn a_bar_too_narrow_for_scroll_buttons_has_none_and_still_works() {
    let min = Theme::light().controls.min_target;
    let threshold = 3.0 * min;
    // Ngay trên ngưỡng: có nút, dải tab rộng đúng `min_target`, hai nút không chồng nhau.
    let at = Scene::light(many_tabs(30), threshold);
    let strip = at.strip();
    assert!(strip.overflow() && strip.has_scroll_buttons());
    assert_eq!(strip.strip_rect().size.width, min);
    assert!(
        strip.prev_button().origin.x + strip.prev_button().size.width
            <= strip.next_button().origin.x + 1.0e-3
    );
    assert_eq!(
        at.bar().hit_test(&strip, centre(strip.next_button()), None),
        Some(TabHit::ScrollNext)
    );
    // Ngay dưới ngưỡng và rất hẹp (20 dp): không nút, dải tab là cả thanh.
    // Bề rộng nguyên: layout snap rect của thanh vào pixel (71,5 dp ở tỉ lệ 1 thành 72, đúng ngưỡng).
    for width in [threshold - 1.0, 20.0] {
        let mut scene = Scene::light(many_tabs(30), width);
        let strip = scene.strip();
        assert!(strip.overflow(), "{width}");
        assert!(!strip.has_scroll_buttons(), "{width}");
        assert_eq!(strip.strip_rect(), strip.bar());
        assert_eq!(strip.prev_button().size, Size::new(0.0, 0.0));
        assert_eq!(strip.next_button().size, Size::new(0.0, 0.0));
        // Bên phải thanh là tab, không phải một nút vô hình.
        let right = Point::new(width - 1.0, 18.0);
        assert_eq!(
            scene.bar().hit_test(&strip, right, None),
            Some(TabHit::Tab(0))
        );
        assert_eq!(
            scene
                .bar()
                .click(&strip, right, PointerButton::Primary, None),
            TabResponse::Select {
                index: 0,
                msg: select("t0")
            }
        );
        // Không vẽ glyph nút cuộn.
        let texts = texts(&scene.paint());
        assert!(!texts.iter().any(|t| t == "\u{25C2}"));
        let next = Icon::ChevronRight.glyph().expect("▸ là chữ");
        assert!(!texts.iter().any(|t| t == next));
        // Con lăn vẫn cuộn; tới cuối thì tab cuối nằm ở mép phải.
        assert_eq!(
            scene
                .bar()
                .wheel(&strip, ScrollDelta::Points { x: 0.0, y: -10.0 }),
            TabResponse::Scroll(10.0)
        );
        scene.set_scroll(f32::MAX);
        let strip = scene.strip();
        assert_eq!(strip.max_scroll(), 30.0 * 96.0 - width);
        assert_eq!(
            scene.bar().hit_test(&strip, right, None),
            Some(TabHit::Tab(29))
        );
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

/// Giao hai hình chữ nhật (rộng hoặc cao 0 nếu không giao).
fn meet(a: Rect, b: Rect) -> Rect {
    let x0 = a.origin.x.max(b.origin.x);
    let y0 = a.origin.y.max(b.origin.y);
    let x1 = (a.origin.x + a.size.width).min(b.origin.x + b.size.width);
    let y1 = (a.origin.y + a.size.height).min(b.origin.y + b.size.height);
    rect(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
}

fn within(inner: Rect, outer: Rect) -> bool {
    const EPS: f32 = 1.0e-3;
    inner.origin.x >= outer.origin.x - EPS
        && inner.origin.y >= outer.origin.y - EPS
        && inner.origin.x + inner.size.width <= outer.origin.x + outer.size.width + EPS
        && inner.origin.y + inner.size.height <= outer.origin.y + outer.size.height + EPS
}

/// Mọi lệnh rect và chữ của `list` với phần **thấy được** của chúng (hộp lệnh ∩ mọi clip bao quanh), bỏ phần rỗng.
/// Hộp chữ đo bằng cùng số đo danh nghĩa mà `paint` dùng. Phần tử thứ ba là hộp đầy đủ (chưa cắt).
fn visible_extents(list: &DisplayList, clip: Option<Rect>, out: &mut Vec<(String, Rect, Rect)>) {
    for p in list.iter() {
        let (name, bounds) = match p {
            Primitive::Clip(group) => {
                let ClipShape::Rect(r) = *group.shape() else {
                    panic!("hình clip lạ");
                };
                let inner = clip.map_or(r, |c| meet(c, r));
                visible_extents(group.content(), Some(inner), out);
                continue;
            }
            Primitive::Rect(r) => ("rect".to_owned(), r.rect),
            Primitive::Text(t) => {
                let size = FixedAdvanceMeasure::new(0.5).measure(&t.text, &t.style);
                (t.text.clone(), Rect::new(t.origin, size))
            }
            _ => continue,
        };
        let seen = clip.map_or(bounds, |c| meet(c, bounds));
        if seen.size.width > 0.0 && seen.size.height > 0.0 {
            out.push((name, seen, bounds));
        }
    }
}

/// Codex tabs-r5 #1: huy hiệu (icon và chữ) chỉ vẽ trong vùng của **chính** tab (∩ dải tab). Chỉ tab `owner` có
/// huy hiệu dài (và nhãn), các tab khác trống, nên mọi lệnh vẽ (trừ nền thanh và nút cuộn) là của `owner`: phần thấy
/// được của chúng phải nằm trong `tab_rect(owner) ∩ strip_rect`, kể cả tab hẹp `tab_width(24, 24)` và khi cuộn.
#[test]
fn a_long_badge_in_a_narrow_tab_is_clipped_to_its_own_tab() {
    let long = "BADGE-TEXT-FAR-TOO-LONG-FOR-ANY-TAB";
    let scroll_glyphs = ["\u{25C2}", Icon::ChevronRight.glyph().unwrap_or("\u{25B8}")];
    let mut badge_drawn = 0usize;
    let mut text_cut = 0usize;
    for width in [24.0f32, 40.0, 60.0] {
        for closable in [false, true] {
            for scale in [1.0f32, 1.5] {
                for scroll in [0.0f32, 10.0, 100.0, 333.0] {
                    for owner in [0usize, 1, 2, 7, 29] {
                        for selected in [false, true] {
                            let tabs = (0..30)
                                .map(|i| {
                                    let key = format!("t{i}");
                                    let label = if i == owner { "owner" } else { "" };
                                    let mut t = Tab::new(key.as_str(), label, select(&key));
                                    if closable {
                                        t = t.closable(close(&key));
                                    }
                                    if i == owner {
                                        t = t.status(
                                            StatusBadge::new(
                                                Icon::StatusWaiting,
                                                ColorRole::Warning,
                                                "x",
                                            )
                                            .text(long),
                                        );
                                    }
                                    t
                                })
                                .collect();
                            let mut bar = TabBar::new(tabs).tab_width(width, width);
                            if selected {
                                bar = bar.selected(format!("t{owner}").as_str());
                            }
                            let mut scene = Scene::new(bar, 600.0, scale, Theme::light());
                            scene.set_scroll(scroll);
                            let strip = scene.strip();
                            let allowed = meet(strip.tab_rect(owner), strip.strip_rect());
                            let bar_rect = scene.node().rect;
                            let mut seen = Vec::new();
                            visible_extents(&scene.paint(), None, &mut seen);
                            for (name, extent, full) in seen {
                                if (name == "rect" && within(bar_rect, extent))
                                    || scroll_glyphs.contains(&name.as_str())
                                {
                                    continue;
                                }
                                assert!(
                                    within(extent, allowed),
                                    "{name:?} @{extent:?} ra ngoài tab {owner} ∩ dải {allowed:?} \
                                     (rộng {width}, đóng {closable}, scale {scale}, cuộn {scroll}, chọn {selected})"
                                );
                                if name == Icon::StatusWaiting.glyph().unwrap_or("?") {
                                    badge_drawn += 1;
                                }
                                if name == long {
                                    badge_drawn += 1;
                                    if extent.size.width < full.size.width - 1.0e-3 {
                                        text_cut += 1;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(badge_drawn > 0, "test rỗng: không huy hiệu nào được vẽ");
    assert!(text_cut > 0, "test rỗng: không chữ huy hiệu nào bị cắt");
}

#[test]
fn work_is_bounded_by_the_visible_tabs_not_by_the_tab_count() {
    // Codex tabs-r1 #4: chọn tab **cuối** (trước đây mỗi lần vẽ tìm chỉ số tab chọn bằng duyệt tuyến tính, và test chỉ
    // chọn `t0` nên không lộ) và khoá không khớp tab nào (duyệt hết danh sách nếu tìm lúc vẽ). Chỉ số được tính một
    // lần ở `TabBar::selected`; vẽ đọc O(1). Số primitive không đếm được thời gian, nên kèm bench `tab_bar_bench`.
    for pick in ["last", "missing", "first"] {
        let primitives = |n: usize| {
            let key = match pick {
                "last" => format!("t{}", n - 1),
                "missing" => "khong-co".to_owned(),
                _ => "t0".to_owned(),
            };
            let bar = many_tabs(n).selected(key.as_str());
            let expect = match pick {
                "last" => Some(n - 1),
                "missing" => None,
                _ => Some(0),
            };
            assert_eq!(bar.selected_index(), expect, "{pick}, {n}");
            let scene = Scene::light(bar, 600.0);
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
        assert_eq!(p30, p1000, "{pick}: số primitive không đổi theo số tab");
        assert_eq!(p30, p100000, "{pick}");
        assert_eq!(t30, t1000, "{pick}");
    }
    // Hit-test cũng không phụ thuộc số tab: tab cuối khi cuộn tới cuối.
    let mut scene = Scene::light(many_tabs(100_000), 600.0);
    scene.set_scroll(f32::MAX);
    let strip = scene.strip();
    let hit = scene.bar().hit_test(
        &strip,
        Point::new(strip.tab_rect(99_999).origin.x + 20.0, 18.0),
        None,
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

// ---------------------------------------------------------------------------------------------
// Ghép sự kiện vào U6: `UiApp` thật qua `Harness`
// ---------------------------------------------------------------------------------------------

/// App thử: tab `t0..`, tất cả đóng được; chọn và đóng theo thông điệp; ghi lại sự kiện tới app.
struct TabsApp {
    keys: Vec<String>,
    selected: Option<String>,
    disabled: bool,
    /// Bề rộng cố định của thanh (dp); `None` là `Fill`.
    width: Option<f32>,
    /// Gỡ thanh khỏi cây.
    hidden: bool,
    /// Bọc thanh trong tổ tiên `w` (`Row`/`Column`) và một `ScrollView` cắt theo chiều cao (Codex tabs-r3).
    wrap: Option<Wrap>,
    msgs: Vec<Msg>,
    /// Sự kiện nút chuột, cuộn và phím/chữ mà `on_platform_event` nhận (rút gọn).
    forwarded: Vec<String>,
}

impl TabsApp {
    fn new(n: usize, selected: Option<usize>) -> Self {
        Self {
            keys: (0..n).map(|i| format!("t{i}")).collect(),
            selected: selected.map(|i| format!("t{i}")),
            disabled: false,
            width: None,
            hidden: false,
            wrap: None,
            msgs: Vec::new(),
            forwarded: Vec::new(),
        }
    }

    fn bar(&self) -> TabBar<Msg> {
        let bar = TabBar::new(
            self.keys
                .iter()
                .map(|k| tab(k, &format!("Tab {k}")))
                .collect(),
        );
        match &self.selected {
            Some(key) => bar.selected(key.as_str()),
            None => bar,
        }
    }
}

impl Ui for TabsApp {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match &msg {
            Msg::Select(key) => self.selected = Some(key.clone()),
            Msg::Close(key) => {
                self.keys.retain(|k| k != key);
                if self.selected.as_ref() == Some(key) {
                    self.selected = None;
                }
            }
        }
        self.msgs.push(msg);
    }

    fn view(&self) -> El {
        if self.hidden {
            return Element::column(vec![]);
        }
        let bar = Element::tab_bar(self.bar())
            .with_key("tabs")
            .disabled(self.disabled);
        let bar = match self.width {
            Some(w) => bar.width(Length::Fixed(w)),
            None => bar,
        };
        let Some(wrap) = self.wrap else {
            return Element::column(vec![bar]);
        };
        let clip = Element::scroll_view(vec![bar])
            .with_key("sv")
            .width(Length::Fixed(UI_VIEWPORT.width))
            .height(Length::Fixed(wrap.clip_height));
        let ancestor = if wrap.row {
            Element::row(vec![clip])
        } else {
            Element::column(vec![clip])
        };
        Element::column(vec![ancestor.with_key("w")])
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, _cx: &mut UiCx<'_>) -> EventFlow {
        match event {
            PlatformEvent::PointerButton { button, state, .. } => {
                self.forwarded.push(format!("button:{button:?}:{state:?}"));
            }
            PlatformEvent::Scroll { .. } => self.forwarded.push("scroll".to_owned()),
            PlatformEvent::Key { .. } | PlatformEvent::TextInput(_) => {
                self.forwarded.push("key".to_owned());
            }
            _ => {}
        }
        EventFlow::Continue
    }
}

/// Tổ tiên của thanh trong `TabsApp::wrap`.
#[derive(Debug, Clone, Copy)]
struct Wrap {
    /// Tổ tiên `w` là `Row` (ngược lại `Column`): đổi giá trị là đổi loại tổ tiên tại cùng id (cây con bị reset).
    row: bool,
    /// Chiều cao của `ScrollView` bọc thanh (thanh cao 36 dp: nhỏ hơn thì clip cắt thanh theo chiều dọc).
    clip_height: f32,
}

const UI_VIEWPORT: Size = Size {
    width: 600.0,
    height: 200.0,
};

fn bar_id() -> WidgetId {
    WidgetId::from_keys(["tabs"])
}

/// Id của thanh trong cây của `app` (bọc hay không).
fn bar_id_of(app: &TabsApp) -> WidgetId {
    if app.wrap.is_some() {
        WidgetId::from_keys(["w", "sv", "tabs"])
    } else {
        bar_id()
    }
}

fn ui(app: TabsApp) -> Harness<TabsApp> {
    Harness::new(app, UI_VIEWPORT)
}

/// Hình học của thanh trong khung đã vẽ (cùng cách `dispatch` tính).
fn ui_strip(h: &Harness<TabsApp>) -> TabStrip {
    let rect = h
        .rect_of(&bar_id_of(h.app()))
        .expect("thanh có trong layout");
    h.app()
        .bar()
        .strip(rect, ui_scroll(h), &Theme::light(), 1.0)
}

fn ui_scroll(h: &Harness<TabsApp>) -> f32 {
    h.ui_app()
        .runtime()
        .state(&bar_id_of(h.app()))
        .map_or(0.0, |s| s.scroll_offset)
}

fn ui_hover_part(h: &Harness<TabsApp>) -> Option<usize> {
    h.ui_app()
        .runtime()
        .state(&bar_id_of(h.app()))
        .and_then(|s| s.hover_part)
}

/// Thân tab `i` (xa nút đóng).
fn body(strip: &TabStrip, i: usize) -> Point {
    Point::new(strip.tab_rect(i).origin.x + 20.0, 18.0)
}

fn close_glyphs(list: &DisplayList) -> usize {
    let glyph = Icon::Close.glyph().expect("× là chữ");
    texts(list).iter().filter(|t| *t == glyph).count()
}

fn pointer(h: &mut Harness<TabsApp>, button: PointerButton, state: ButtonState, p: Point) {
    h.send(PlatformEvent::PointerButton {
        button,
        state,
        position: p,
    });
}

#[test]
fn clicking_a_tab_in_the_ui_selects_it_focuses_the_bar_and_passes_audit_targets() {
    let mut h = ui(TabsApp::new(3, Some(0)));
    assert!(h.interactive_ids().contains(&bar_id()), "thanh focus được");
    assert_eq!(
        audit_targets(h.ui_app(), &h.interactive_ids(), 24.0),
        Vec::new()
    );
    let strip = ui_strip(&h);
    h.click_at(body(&strip, 2));
    assert_eq!(h.app().msgs, [select("t2")]);
    assert_eq!(h.app().selected.as_deref(), Some("t2"));
    assert_eq!(h.focused(), Some(bar_id()));
    assert!(h.app().forwarded.is_empty(), "nút chính không tới app");
}

#[test]
fn hovering_a_tab_shows_its_close_button_and_clicking_it_closes_the_tab() {
    let mut h = ui(TabsApp::new(3, Some(0)));
    assert_eq!(close_glyphs(h.presented().expect("khung đầu")), 1);
    let strip = ui_strip(&h);
    let spot = centre(strip.close_rect(2));
    h.hover(spot);
    assert_eq!(ui_hover_part(&h), Some(2));
    assert_eq!(close_glyphs(h.render()), 2, "tab chọn và tab dưới con trỏ");
    h.click_at(spot);
    assert_eq!(h.app().msgs, [close("t2")], "đóng, không chọn");
    // Rời thanh: không còn tab hover, chỉ còn nút đóng của tab chọn.
    h.hover(Point::new(300.0, 150.0));
    assert_eq!(ui_hover_part(&h), None);
    assert_eq!(close_glyphs(h.render()), 1);
}

#[test]
fn a_press_and_a_release_on_different_tabs_is_not_a_click() {
    let mut h = ui(TabsApp::new(3, Some(0)));
    let strip = ui_strip(&h);
    h.hover(body(&strip, 0));
    pointer(
        &mut h,
        PointerButton::Primary,
        ButtonState::Pressed,
        body(&strip, 0),
    );
    h.hover(body(&strip, 2));
    pointer(
        &mut h,
        PointerButton::Primary,
        ButtonState::Released,
        body(&strip, 2),
    );
    assert!(h.app().msgs.is_empty());
    // Không có `PointerMoved` trước lần nhấn: vẫn là một cú nhấp, theo khung đang hiển thị. Con trỏ đang ở `t2`, nên
    // nút đóng của `t1` chưa vẽ: chỗ của nó là thân tab (chọn, Codex tabs-r2 #3).
    let spot = centre(strip.close_rect(1));
    assert_eq!(close_glyphs(h.render()), 2, "tab chọn và t2 (hover)");
    pointer(&mut h, PointerButton::Primary, ButtonState::Pressed, spot);
    pointer(&mut h, PointerButton::Primary, ButtonState::Released, spot);
    assert_eq!(h.app().msgs, [select("t1")]);
    // Nay nút đóng của `t1` đã vẽ (tab chọn, và tab dưới con trỏ): nhấp đúng chỗ đó thì đóng.
    assert_eq!(close_glyphs(h.render()), 1, "t1 vừa chọn và đang hover");
    pointer(&mut h, PointerButton::Primary, ButtonState::Pressed, spot);
    pointer(&mut h, PointerButton::Primary, ButtonState::Released, spot);
    assert_eq!(h.app().msgs, [select("t1"), close("t1")]);
}

#[test]
fn a_middle_click_closes_the_tab_under_the_pointer_without_reaching_the_app() {
    let mut h = ui(TabsApp::new(3, Some(0)));
    let strip = ui_strip(&h);
    for state in [ButtonState::Pressed, ButtonState::Released] {
        pointer(&mut h, PointerButton::Middle, state, body(&strip, 2));
    }
    assert_eq!(h.app().msgs, [close("t2")]);
    assert!(h.app().forwarded.is_empty());
    // Nhấn trên một tab, nhả trên tab khác: không đóng, cả hai lần không tới app.
    let strip = ui_strip(&h);
    pointer(
        &mut h,
        PointerButton::Middle,
        ButtonState::Pressed,
        body(&strip, 0),
    );
    pointer(
        &mut h,
        PointerButton::Middle,
        ButtonState::Released,
        body(&strip, 1),
    );
    assert_eq!(h.app().msgs, [close("t2")]);
    assert!(h.app().forwarded.is_empty());
    // Ngoài thanh: như mọi nút phụ, chuyển tiếp cả hai lần.
    let below = Point::new(300.0, 150.0);
    for state in [ButtonState::Pressed, ButtonState::Released] {
        pointer(&mut h, PointerButton::Middle, state, below);
    }
    assert_eq!(
        h.app().forwarded,
        ["button:Middle:Pressed", "button:Middle:Released"]
    );
    assert_eq!(h.app().msgs, [close("t2")]);
}

#[test]
fn the_wheel_scrolls_an_overflowing_bar_and_other_scrolls_reach_the_app() {
    let mut h = ui(TabsApp::new(30, None));
    let on_bar = Point::new(300.0, 18.0);
    h.scroll_at(on_bar, -2.0);
    assert_eq!(ui_scroll(&h), 96.0, "2 dòng × 48 dp sang phải");
    h.scroll_at(on_bar, 1.0);
    assert_eq!(ui_scroll(&h), 48.0);
    assert!(h.app().forwarded.is_empty());
    // Ở đầu trái thì cuộn trái không cuộn được: đi tiếp cho app. Dưới thanh cũng vậy.
    h.scroll_at(on_bar, 5.0);
    assert_eq!(ui_scroll(&h), 0.0);
    h.scroll_at(on_bar, 5.0);
    h.scroll_at(Point::new(300.0, 150.0), -1.0);
    assert_eq!(h.app().forwarded, ["scroll", "scroll"]);
    // Thanh vừa đủ chỗ (không tràn): mọi cuộn đi tiếp.
    let mut fits = ui(TabsApp::new(3, None));
    fits.scroll_at(on_bar, -2.0);
    assert_eq!(fits.app().forwarded, ["scroll"]);
}

#[test]
fn scroll_buttons_scroll_one_tab_through_the_ui() {
    let mut h = ui(TabsApp::new(30, None));
    let next = centre(ui_strip(&h).next_button());
    h.click_at(next);
    assert_eq!(ui_scroll(&h), 96.0);
    h.click_at(centre(ui_strip(&h).prev_button()));
    assert_eq!(ui_scroll(&h), 0.0);
    assert!(h.app().msgs.is_empty(), "nút cuộn không phát thông điệp");
}

#[test]
fn the_keyboard_on_the_focused_bar_selects_closes_and_reveals_the_selected_tab() {
    let mut h = ui(TabsApp::new(30, Some(0)));
    h.key(NamedKey::Tab);
    assert_eq!(h.focused(), Some(bar_id()));
    h.key(NamedKey::End);
    assert_eq!(h.app().msgs, [select("t29")]);
    let strip = ui_strip(&h);
    assert_eq!(
        strip.scroll(),
        strip.max_scroll(),
        "tab cuối được đưa vào khung"
    );
    h.key(NamedKey::ArrowRight);
    assert_eq!(h.app().msgs.last(), Some(&select("t0")), "vòng tròn");
    assert_eq!(ui_scroll(&h), 0.0);
    h.key(NamedKey::ArrowRight);
    h.key(NamedKey::Enter);
    h.key(NamedKey::Space);
    assert_eq!(
        h.app().msgs[2..],
        [select("t1"), select("t1"), select("t1")]
    );
    // Phím chữ và chữ gõ khi thanh có focus: thanh nuốt, không tới app.
    h.press("A");
    h.type_text("a");
    assert!(h.app().forwarded.is_empty());
    h.key(NamedKey::Delete);
    assert_eq!(h.app().msgs.last(), Some(&close("t1")));
    assert!(!h.app().keys.contains(&"t1".to_owned()));
}

#[test]
fn an_app_side_selection_change_reveals_the_tab_and_leaves_user_scrolling_alone() {
    let mut h = ui(TabsApp::new(30, Some(0)));
    h.app_mut().selected = Some("t20".to_owned());
    h.render();
    let fully_in = |h: &Harness<TabsApp>, i: usize| {
        let strip = ui_strip(h);
        let (tab, view) = (strip.tab_rect(i), strip.strip_rect());
        tab.origin.x >= view.origin.x - 1.0e-3
            && tab.origin.x + tab.size.width <= view.origin.x + view.size.width + 1.0e-3
    };
    assert!(fully_in(&h, 20));
    assert!(ui_scroll(&h) > 0.0);
    // Người dùng cuộn đi; dựng lại mà tab chọn không đổi thì giữ độ lệch của người dùng.
    h.scroll_at(Point::new(300.0, 18.0), 100.0);
    assert_eq!(ui_scroll(&h), 0.0);
    h.app_mut();
    h.render();
    assert_eq!(ui_scroll(&h), 0.0);
    // Chèn tab trước tab chọn: chỉ số tab chọn dời, tab được đưa vào lại.
    h.app_mut().keys.insert(0, "moi".to_owned());
    h.render();
    assert_eq!(h.app().bar().selected_index(), Some(21));
    assert!(fully_in(&h, 21));
}

/// Codex tabs-r2 #4 qua `UiApp`: thanh 72 dp (dải 24 dp), app đổi tab chọn thì mép trái tab đó về mép trái dải, và
/// dựng lại khung không làm độ lệch dao động.
#[test]
fn a_narrow_bar_reveals_the_start_of_the_selected_tab_and_stays_put() {
    let mut app = TabsApp::new(30, Some(0));
    app.width = Some(72.0);
    let mut h = ui(app);
    assert_eq!(ui_scroll(&h), 0.0);
    for (key, offset) in [("t5", 480.0), ("t4", 384.0), ("t0", 0.0)] {
        h.app_mut().selected = Some(key.to_owned());
        h.render();
        assert_eq!(ui_scroll(&h), offset, "{key}");
        h.app_mut();
        h.render();
        assert_eq!(ui_scroll(&h), offset, "{key}: dựng lại không đổi");
    }
}

#[test]
fn a_disabled_bar_takes_no_focus_click_middle_click_or_wheel() {
    let mut app = TabsApp::new(30, Some(0));
    app.disabled = true;
    let mut h = ui(app);
    assert!(!h.interactive_ids().contains(&bar_id()));
    let strip = ui_strip(&h);
    h.click_at(body(&strip, 1));
    h.key(NamedKey::Tab);
    assert_eq!(h.focused(), None);
    for state in [ButtonState::Pressed, ButtonState::Released] {
        pointer(&mut h, PointerButton::Middle, state, body(&strip, 1));
    }
    h.scroll_at(Point::new(300.0, 18.0), -1.0);
    assert!(h.app().msgs.is_empty());
    assert_eq!(ui_scroll(&h), 0.0);
    assert_eq!(
        h.app().forwarded,
        ["button:Middle:Pressed", "button:Middle:Released", "scroll"]
    );
}

/// Đổi giữa lần nhấn và lần nhả (mỗi bước là một lần dựng khung qua `Harness::render`, trừ các bước con trỏ).
#[derive(Debug, Clone, Copy)]
enum Between {
    /// Dựng lại khung, không đổi gì.
    Nothing,
    /// Chèn tab `moi` ở đầu: mọi chỉ số dời 1.
    InsertFirst,
    /// Vô hiệu thanh (một khung), rồi bật lại (một khung nữa).
    DisableThenEnable,
    /// Gỡ thanh khỏi cây (một khung), rồi thêm lại (một khung nữa).
    RemoveThenRestore,
    /// Con trỏ rời cửa sổ (`PointerLeft`): mất hover.
    LeaveWindow,
    /// Con trỏ rời cửa sổ rồi trỏ lại đúng chỗ đã nhấn.
    Reenter,
    /// Thu hẹp thanh còn 300 dp.
    Narrow,
    /// Thanh rộng 0 (vùng rỗng, một khung), rồi rộng lại (một khung nữa).
    CollapseThenRestore,
}

/// Chỗ nhấn trên thanh của khung đang hiển thị.
#[derive(Debug, Clone, Copy)]
enum At {
    /// Thân tab `t1`.
    BodyT1,
    /// Nút đóng của `t1`; `hover` là rê tới đó trước (để nút được vẽ) hay không.
    CloseT1 { hover: bool },
}

/// Chỗ nhả.
#[derive(Debug, Clone, Copy)]
enum Release {
    /// Đúng chỗ đã nhấn.
    Same,
    /// Thân của tab `t1` ở chỗ của nó trong khung lúc nhả.
    BodyOfT1Now,
}

struct Row {
    id: &'static str,
    button: PointerButton,
    tabs: usize,
    press: At,
    between: Between,
    release: Release,
    expect: Option<Msg>,
}

fn change(h: &mut Harness<TabsApp>, between: Between, pressed_at: Point) {
    match between {
        Between::Nothing => {
            h.app_mut();
            h.render();
        }
        Between::InsertFirst => {
            h.app_mut().keys.insert(0, "moi".to_owned());
            h.render();
        }
        Between::DisableThenEnable => {
            h.app_mut().disabled = true;
            h.render();
            h.app_mut().disabled = false;
            h.render();
        }
        Between::RemoveThenRestore => {
            h.app_mut().hidden = true;
            h.render();
            h.app_mut().hidden = false;
            h.render();
        }
        Between::LeaveWindow => {
            h.send(PlatformEvent::PointerLeft);
        }
        Between::Reenter => {
            h.send(PlatformEvent::PointerLeft);
            h.hover(pressed_at);
        }
        Between::Narrow => {
            h.app_mut().width = Some(300.0);
            h.render();
        }
        Between::CollapseThenRestore => {
            h.app_mut().width = Some(0.0);
            h.render();
            h.app_mut().width = None;
            h.render();
        }
    }
}

fn run_row(row: &Row) {
    let mut h = ui(TabsApp::new(row.tabs, Some(0)));
    let strip = ui_strip(&h);
    let at = match row.press {
        At::BodyT1 => body(&strip, 1),
        At::CloseT1 { hover } => {
            let spot = centre(strip.close_rect(1));
            if hover {
                h.hover(spot);
                assert_eq!(close_glyphs(h.render()), 2, "{}: × của t1 đang vẽ", row.id);
            } else {
                assert_eq!(close_glyphs(h.render()), 1, "{}: × của t1 chưa vẽ", row.id);
            }
            spot
        }
    };
    pointer(&mut h, row.button, ButtonState::Pressed, at);
    change(&mut h, row.between, at);
    let release = match row.release {
        Release::Same => at,
        Release::BodyOfT1Now => {
            let index = h.app().keys.iter().position(|k| k == "t1").expect("t1 còn");
            body(&ui_strip(&h), index)
        }
    };
    pointer(&mut h, row.button, ButtonState::Released, release);
    assert_eq!(
        h.app().msgs,
        row.expect.iter().cloned().collect::<Vec<_>>(),
        "{}",
        row.id
    );
    assert!(
        h.app().forwarded.is_empty(),
        "{}: {:?}",
        row.id,
        h.app().forwarded
    );
}

/// ui#136: lần chạm bị huỷ (`PointerLeft` rồi nhả) trên thân tab hay trên × của tab đang chọn; chuột ra rồi trở lại thì vẫn
/// là một cú nhấp.
#[test]
fn a_cancelled_touch_neither_selects_nor_closes_a_tab() {
    for back in [false, true] {
        let strip = ui_strip(&ui(TabsApp::new(3, Some(0))));
        let spots = [
            (body(&strip, 1), select("t1")),
            (centre(strip.close_rect(0)), close("t0")),
        ];
        for (at, want) in spots {
            let mut h = ui(TabsApp::new(3, Some(0)));
            h.hover(at);
            pointer(&mut h, PointerButton::Primary, ButtonState::Pressed, at);
            h.send(PlatformEvent::PointerLeft);
            if back {
                h.hover(at);
            }
            pointer(&mut h, PointerButton::Primary, ButtonState::Released, at);
            let want = if back { vec![want] } else { vec![] };
            assert_eq!(h.app().msgs, want);
            assert!(h.app().forwarded.is_empty());
        }
    }
}

/// Codex tabs-r2: bảng "nút × thứ tự (nhấn, dựng khung, nhả) × thay đổi" ở `changes/U-TABS.md`, mỗi hàng một `Harness`.
#[test]
fn press_rebuild_release_table() {
    use Between as B;
    use PointerButton::{Middle as M, Primary as P};
    let body = At::BodyT1;
    let shown = At::CloseT1 { hover: true };
    let unshown = At::CloseT1 { hover: false };
    let row = |id, button, tabs, press, between, release, expect| Row {
        id,
        button,
        tabs,
        press,
        between,
        release,
        expect,
    };
    let (same, now) = (Release::Same, Release::BodyOfT1Now);
    let rows = [
        row("P1", P, 3, body, B::Nothing, same, Some(select("t1"))),
        row("P2", P, 3, shown, B::Nothing, same, Some(close("t1"))),
        row("P3", P, 30, body, B::InsertFirst, same, None),
        row("P4", P, 30, body, B::InsertFirst, now, Some(select("t1"))),
        row("P5", P, 30, shown, B::InsertFirst, same, None),
        row("P6", P, 3, body, B::DisableThenEnable, same, None),
        row("P7", P, 3, body, B::RemoveThenRestore, same, None),
        row("P8", P, 3, shown, B::LeaveWindow, same, None),
        // Codex tabs-r3: × của `t1` thôi được vẽ ở khung sau `PointerLeft` nên lần nhấn bị huỷ ngay khung đó; × vẽ lại
        // (con trỏ trở lại) không làm lần nhấn sống lại (trước đây: `on_close(t1)`).
        row("P9", P, 3, shown, B::Reenter, same, None),
        // ui#136: nhả khi con trỏ đang ở ngoài cửa sổ là lần chạm bị huỷ.
        row("P10", P, 3, body, B::LeaveWindow, same, None),
        row("P11", P, 3, body, B::Narrow, same, None),
        row("P12", P, 3, shown, B::Narrow, same, None),
        row("P13", P, 3, body, B::CollapseThenRestore, same, None),
        row("P14", P, 3, unshown, B::Nothing, same, Some(select("t1"))),
        row("M1", M, 3, body, B::Nothing, same, Some(close("t1"))),
        row("M2", M, 30, body, B::InsertFirst, same, None),
        row("M3", M, 30, body, B::InsertFirst, now, Some(close("t1"))),
        row("M4", M, 3, body, B::DisableThenEnable, same, None),
        row("M5", M, 3, body, B::RemoveThenRestore, same, None),
        row("M6", M, 3, body, B::LeaveWindow, same, Some(close("t1"))),
        row("M7", M, 3, body, B::Narrow, same, None),
        row("M8", M, 3, body, B::CollapseThenRestore, same, None),
    ];
    for r in &rows {
        run_row(r);
    }
}

// ---------------------------------------------------------------------------------------------
// Codex tabs-r3: khung đã vẽ là nguồn duy nhất của hit-test
// ---------------------------------------------------------------------------------------------

/// Đưa một sự kiện vào `UiApp` **không** qua `Harness` (không tự phát `RedrawRequested`): trả danh sách được present.
fn deliver(
    app: &mut UiApp<TabsApp>,
    host: &mut FakeHost,
    event: PlatformEvent,
) -> Option<DisplayList> {
    app.handle(event.clone(), host);
    let list = host.end_event(&event);
    host.take_redraw_request();
    list
}

fn primary(state: ButtonState, position: Point) -> PlatformEvent {
    PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state,
        position,
    }
}

/// Codex tabs-r3 #1: `PointerMoved` tới chỗ × của một tab chưa chọn rồi nhấn và nhả **trước** `RedrawRequested`: khung
/// đang hiển thị chưa vẽ × đó, nên là cú nhấp vào thân tab (chọn), không phải đóng. Trước đây `sync_pointer` ghi tab hover
/// ngay và lần nhấn đọc nó, nên `on_close` được phát cho một nút chưa từng hiện. Khung kế tiếp vẽ × thì nhấp mới đóng.
#[test]
fn a_close_button_not_yet_painted_takes_no_click_before_the_next_frame() {
    let mut app = UiApp::new(TabsApp::new(3, Some(0)));
    let mut host = FakeHost::new();
    deliver(
        &mut app,
        &mut host,
        PlatformEvent::Resized {
            size: UI_VIEWPORT,
            scale_factor: 1.0,
        },
    );
    let first = deliver(&mut app, &mut host, PlatformEvent::RedrawRequested).expect("khung đầu");
    assert_eq!(close_glyphs(&first), 1, "chỉ × của tab chọn");
    let rect = app.layout().get(&bar_id()).expect("thanh").rect;
    let strip = app.app().bar().strip(rect, 0.0, &Theme::light(), 1.0);
    let spot = centre(strip.close_rect(1));
    deliver(
        &mut app,
        &mut host,
        PlatformEvent::PointerMoved { position: spot },
    );
    deliver(&mut app, &mut host, primary(ButtonState::Pressed, spot));
    deliver(&mut app, &mut host, primary(ButtonState::Released, spot));
    assert_eq!(
        app.app().msgs,
        [select("t1")],
        "× chưa vẽ: chọn, không đóng"
    );
    // Khung kế tiếp vẽ × của `t1` (vừa chọn, đang hover): nhấp đúng chỗ đó thì đóng.
    let list = deliver(&mut app, &mut host, PlatformEvent::RedrawRequested).expect("khung");
    assert_eq!(close_glyphs(&list), 1);
    deliver(&mut app, &mut host, primary(ButtonState::Pressed, spot));
    deliver(&mut app, &mut host, primary(ButtonState::Released, spot));
    assert_eq!(app.app().msgs, [select("t1"), close("t1")]);
    assert!(app.app().forwarded.is_empty());
}

/// Codex tabs-r3 #2: tổ tiên (`ScrollView` cao 20 dp) cắt thanh theo chiều dọc. Nút × (y = 4..32) không nằm trọn trong
/// clip: không vẽ, không bấm được, kể cả ở điểm còn thấy được (y = 10); nhấp ở đó là chọn tab. Không bị cắt (36 dp) thì
/// vẽ và đóng. Nút cuộn bị cắt cũng vậy: không vẽ, nhấp vào chỗ của nó không cuộn.
#[test]
fn controls_cut_by_an_ancestor_clip_are_neither_drawn_nor_clickable() {
    for (clip_height, drawn) in [(20.0, false), (36.0, true)] {
        let mut app = TabsApp::new(3, Some(0));
        app.wrap = Some(Wrap {
            row: false,
            clip_height,
        });
        let mut h = ui(app);
        let spot = Point::new(centre(ui_strip(&h).close_rect(1)).x, 10.0);
        h.hover(spot);
        let glyphs = close_glyphs(h.render());
        assert_eq!(glyphs, if drawn { 2 } else { 0 }, "clip {clip_height}");
        h.click_at(spot);
        let want = if drawn { close("t1") } else { select("t1") };
        assert_eq!(h.app().msgs, [want], "clip {clip_height}");
    }
    for (clip_height, drawn) in [(20.0, false), (36.0, true)] {
        let mut app = TabsApp::new(30, None);
        app.wrap = Some(Wrap {
            row: false,
            clip_height,
        });
        let mut h = ui(app);
        let next = Point::new(centre(ui_strip(&h).next_button()).x, 10.0);
        let chevron = Icon::ChevronRight.glyph().unwrap_or("\u{25B8}");
        let shown = texts(h.render()).iter().any(|t| t == chevron);
        assert_eq!(shown, drawn, "clip {clip_height}");
        h.click_at(next);
        assert_eq!(
            ui_scroll(&h),
            if drawn { 96.0 } else { 0.0 },
            "clip {clip_height}"
        );
    }
}

/// Codex tabs-r3 #3: lần nhấn mà thanh đã nhận (nút giữa trên tab đóng được, nút chính trên tab) bị huỷ khi cửa sổ mất
/// focus; lần nhả tới sau không đóng/chọn gì và **không** tới app (app chưa từng thấy lần nhấn), kể cả khi cửa sổ đã có
/// focus lại. Trước đây lần nhấn giữa bị quên nên lần nhả bị chuyển cho app.
#[test]
fn a_press_cancelled_by_window_focus_loss_never_reaches_the_app() {
    for button in [PointerButton::Middle, PointerButton::Primary] {
        for refocus in [false, true] {
            let mut h = ui(TabsApp::new(3, Some(0)));
            let at = body(&ui_strip(&h), 1);
            pointer(&mut h, button, ButtonState::Pressed, at);
            h.window_focus(false);
            if refocus {
                h.window_focus(true);
            }
            pointer(&mut h, button, ButtonState::Released, at);
            assert!(h.app().msgs.is_empty(), "{button:?} {refocus}");
            assert!(
                h.app().forwarded.is_empty(),
                "{button:?} {refocus}: {:?}",
                h.app().forwarded
            );
            // Lần nhấn kế tiếp bình thường lại.
            for state in [ButtonState::Pressed, ButtonState::Released] {
                pointer(&mut h, button, state, at);
            }
            let want = if button == PointerButton::Middle {
                close("t1")
            } else {
                select("t1")
            };
            assert_eq!(h.app().msgs, [want], "{button:?} {refocus}");
        }
    }
}

/// Codex tabs-r3 #4: 30 tab, tab chọn `t29` đã nằm trong dải (độ lệch cuối). Tổ tiên đổi loại tại cùng id: state của
/// thanh bị reset (độ lệch 0) nhưng tab chọn không đổi; trước đây `settle_tabs` so khoá và chỉ số cũ nên bỏ qua và `t29`
/// biến khỏi dải. Nay bất biến "tab chọn nằm trong dải đã vẽ" được giữ.
#[test]
fn an_ancestor_kind_change_keeps_the_selected_tab_in_the_strip() {
    let mut app = TabsApp::new(30, Some(29));
    app.wrap = Some(Wrap {
        row: false,
        clip_height: 36.0,
    });
    let mut h = ui(app);
    let strip = ui_strip(&h);
    assert!(strip.max_scroll() > 0.0);
    assert_eq!(strip.scroll(), strip.max_scroll(), "t29 đã trong dải");
    for row in [true, false] {
        h.app_mut().wrap = Some(Wrap {
            row,
            clip_height: 36.0,
        });
        h.render();
        let strip = ui_strip(&h);
        assert_eq!(
            strip.scroll(),
            strip.max_scroll(),
            "sau reset (row = {row})"
        );
        assert_eq!(strip.reveal(29), strip.scroll(), "reveal idempotent");
    }
}

/// Đo layout + vẽ của thanh 30 và 1.000 tab (chỉ in, không assert thời gian). Chạy:
/// `cargo test --release -p macon-ui --test tabs -- --ignored --nocapture`.
#[test]
#[ignore = "bench: chạy với --release --ignored --nocapture"]
fn tab_bar_bench() {
    for n in [3usize, 30, 1_000, 100_000] {
        // Chọn tab cuối: chi phí tìm tab chọn (nếu có) lộ ra ở số tab lớn.
        let last = format!("t{}", n - 1);
        let scene = Scene::light(many_tabs(n).selected(last.as_str()), 1280.0);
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
