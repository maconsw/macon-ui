//! U-DOCK (D1): cấu trúc, layout, vẽ và input của `Element::dock`, qua API công khai.

use std::cell::RefCell;
use std::path::PathBuf;

use macon_ui::components::{Element, ElementKind, SurfaceRole};
use macon_ui::engine::display_list::DisplayList;
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::input::{ButtonState, CursorIcon, NamedKey, PointerButton};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::{Key, WidgetId};
use macon_ui::layouts::{
    FixedAdvanceMeasure, Insets, LayoutInput, LayoutNode, LayoutTree, Length, layout,
};
use macon_ui::paint::{PaintInput, paint};
use macon_ui::runtime::{Ui, UiRuntime, resolve_ids};
use macon_ui::styles::audit_text_contrast;
use macon_ui::testing::{Harness, assert_golden, audit_targets, dump_display_list};
use macon_ui::themes::Theme;
use macon_ui::widgets::dock::{
    Dock, DockAction, DockSide, DockSpec, DockTab, DockTarget, DockTree, SplitAxis, dock_panel_key,
    dock_tabs_key,
};
use macon_ui::widgets::text_input::TextInput;

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Dock(DockAction),
    Typed(String),
    Disable,
    Nothing,
}

type El = Element<Msg>;

fn tabs(panels: &[&str], active: usize) -> DockSpec {
    let panels = panels.iter().map(|&p| Key::new(p)).collect();
    DockSpec::Tabs { panels, active }
}

fn split(axis: SplitAxis, ratio: f32, first: DockSpec, second: DockSpec) -> DockSpec {
    DockSpec::Split {
        axis,
        ratio,
        first: Box::new(first),
        second: Box::new(second),
    }
}

/// `a, b` bên trái; bên phải `c` trên `d`.
fn three_groups() -> DockSpec {
    let right = split(SplitAxis::Column, 0.5, tabs(&["c"], 0), tabs(&["d"], 0));
    split(SplitAxis::Row, 0.25, tabs(&["a", "b"], 0), right)
}

fn tree(spec: DockSpec) -> DockTree {
    DockTree::from_spec(spec).expect("bố cục hợp lệ")
}

fn plain(spec: DockSpec) -> Dock<Msg> {
    let tab = |key: &Key| DockTab::new(key.as_str());
    Dock::new(&tree(spec), tab, |_| Element::stack(vec![]), Msg::Dock)
}

fn lay(root: &El, size: (f32, f32), scale: f32) -> LayoutTree {
    let theme = Theme::light();
    let input = LayoutInput::new(Size::new(size.0, size.1), scale, &theme);
    let mut runtime = UiRuntime::new();
    runtime.reconcile(root).expect("cây hợp lệ");
    layout(root, &input, &mut FixedAdvanceMeasure::new(0.5), &runtime).expect("layout")
}

fn kids(tree: &LayoutTree, parent: usize) -> Vec<&LayoutNode> {
    let is_kid = |node: &&LayoutNode| node.parent == Some(parent);
    tree.nodes().iter().filter(is_kid).collect()
}

fn rects(tree: &LayoutTree) -> Vec<Rect> {
    kids(tree, 0).iter().map(|node| node.rect).collect()
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::new(Point::new(x, y), Size::new(w, h))
}

fn tab_height() -> f32 {
    Theme::light().controls.tab_bar_height
}

#[test]
fn children_are_flat_and_follow_the_tree_order() {
    let model = tree(three_groups());
    let group = |panel: &str| dock_tabs_key(model.group_of(&Key::new(panel)).expect("nhóm"));
    let panel = |panel: &str| dock_panel_key(&Key::new(panel));
    let tab = |key: &Key| DockTab::new(key.as_str());
    let el = Element::dock(Dock::new(
        &model,
        tab,
        |_| Element::stack(vec![]),
        Msg::Dock,
    ));
    let tags: Vec<_> = el.children().iter().map(Element::tag).collect();
    assert_eq!(
        tags,
        [
            "tab_bar", "stack", "splitter", "tab_bar", "stack", "splitter", "tab_bar", "stack"
        ]
    );
    let key = |i: usize| el.children()[i].key().cloned().expect("khoá");
    assert_eq!([key(0), key(1)], [group("a"), panel("a")]);
    assert_eq!([key(3), key(4)], [group("c"), panel("c")]);
    assert_eq!([key(6), key(7)], [group("d"), panel("d")]);
}

#[test]
fn content_is_built_only_for_the_active_panel_of_each_group() {
    let (titles, contents) = (RefCell::new(Vec::new()), RefCell::new(Vec::new()));
    let note = |list: &RefCell<Vec<String>>, key: &Key| {
        list.borrow_mut().push(key.as_str().to_owned());
    };
    let spec = split(
        SplitAxis::Column,
        0.5,
        tabs(&["a", "b"], 1),
        tabs(&["c"], 0),
    );
    let _dock: Dock<Msg> = Dock::new(
        &tree(spec),
        |key| {
            note(&titles, key);
            DockTab::new("x")
        },
        |key| {
            note(&contents, key);
            Element::stack(vec![])
        },
        Msg::Dock,
    );
    assert_eq!(*titles.borrow(), ["a", "b", "c"]);
    assert_eq!(*contents.borrow(), ["b", "c"]);
}

#[test]
fn cells_follow_the_ratios() {
    let bar = tab_height();
    let el = Element::dock(plain(three_groups()));
    // Ngang: 1008 - 8 = 1000, phần tư là 250. Dọc: 608 - 8 = 600, mỗi nửa 300.
    let got = rects(&lay(&el, (1008.0, 608.0), 1.0));
    assert_eq!(
        got,
        [
            rect(0.0, 0.0, 250.0, bar),
            rect(0.0, bar, 250.0, 608.0 - bar),
            rect(250.0, 0.0, 8.0, 608.0),
            rect(258.0, 0.0, 750.0, bar),
            rect(258.0, bar, 750.0, 300.0 - bar),
            rect(258.0, 300.0, 750.0, 8.0),
            rect(258.0, 308.0, 750.0, bar),
            rect(258.0, 308.0 + bar, 750.0, 300.0 - bar),
        ]
    );
}

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

/// Cây ngẫu nhiên sâu tối đa `depth` tầng chia; `next` cấp khoá.
fn random_spec(rng: &mut Rng, depth: usize, next: &mut usize) -> DockSpec {
    if depth == 0 || rng.below(4) == 0 {
        *next += 1;
        return tabs(&[&format!("p{next}")], 0);
    }
    let axis = [SplitAxis::Row, SplitAxis::Column][rng.below(2)];
    let ratio = 0.05 + 0.9 * rng.below(1000) as f32 / 1000.0;
    let first = random_spec(rng, depth - 1, next);
    let second = random_spec(rng, depth - 1, next);
    split(axis, ratio.clamp(0.05, 0.95), first, second)
}

/// Mọi con của dock phủ kín nó, không chồng, không hở, tính bằng pixel vật lý; kể cả khi dock nhỏ hơn tổng `min` và cỡ 0.
#[test]
fn cells_tile_the_dock_at_every_scale() {
    let mut rng = Rng(0x5eed_d0c4);
    for round in 0..600 {
        let spec = random_spec(&mut rng, 4, &mut 0);
        let scale = [1.0, 1.25, 1.5][round % 3];
        let limit = [1600, 300, 12][rng.below(3)];
        let size = (rng.below(limit) as f32, rng.below(limit) as f32);
        // Lề đặt gốc của dock vào chỗ bất kỳ, kể cả nửa pixel.
        let pad = rng.below(4) as f32;
        let el = Element::column(vec![Element::dock(plain(spec))]).padding(Insets::all(pad));
        let laid = lay(&el, size, scale);
        let px = |v: f32| (v * scale).round() as i64;
        let edges = |r: Rect| {
            let (x, y) = (r.origin.x, r.origin.y);
            [px(x), px(y), px(x + r.size.width), px(y + r.size.height)]
        };
        let area = |[x1, y1, x2, y2]: [i64; 4]| (x2 - x1) * (y2 - y1);
        let whole = edges(laid.nodes()[1].rect);
        let cells: Vec<_> = kids(&laid, 1).iter().map(|n| edges(n.rect)).collect();
        assert!(!cells.is_empty(), "lượt {round}: dock không có con");
        let what = format!("lượt {round}, {size:?} × {scale}, lề {pad}");
        for (i, a) in cells.iter().enumerate() {
            assert!(a[0] <= a[2] && a[1] <= a[3], "{what}: ô {i} âm");
            assert!(
                a[0] >= whole[0] && a[1] >= whole[1] && a[2] <= whole[2] && a[3] <= whole[3],
                "{what}: ô {i} {a:?} ra ngoài {whole:?}"
            );
            for b in &cells[..i] {
                let w = a[2].min(b[2]) - a[0].max(b[0]);
                let h = a[3].min(b[3]) - a[1].max(b[1]);
                assert!(w <= 0 || h <= 0, "{what}: {a:?} chồng {b:?}");
            }
        }
        let covered: i64 = cells.iter().map(|&c| area(c)).sum();
        assert_eq!(covered, area(whole), "{what}: hở");
    }
}

#[test]
fn a_group_never_shrinks_below_its_minimum_while_there_is_room() {
    let width = |ratio: f32, window: f32| {
        let spec = split(SplitAxis::Row, ratio, tabs(&["a"], 0), tabs(&["b"], 0));
        let el = Element::dock(plain(spec).min_group(Size::new(100.0, 80.0)));
        let rects = rects(&lay(&el, (window, 300.0), 1.0));
        (rects[0].size.width, rects[3].size.width)
    };
    assert_eq!(width(0.05, 408.0), (100.0, 300.0));
    assert_eq!(width(0.95, 408.0), (300.0, 100.0));
    // Thiếu chỗ: chia theo tỉ lệ của các cỡ nhỏ nhất, liền mạch với trường hợp vừa đủ chỗ.
    assert_eq!(width(0.05, 208.0), (100.0, 100.0));
    assert_eq!(width(0.05, 108.0), (50.0, 50.0));
}

/// Cỡ nhỏ nhất của một ô chia là tổng của các nhóm bên trong nó.
#[test]
fn the_minimum_of_a_nested_split_counts_all_its_groups() {
    let left = split(SplitAxis::Row, 0.5, tabs(&["a"], 0), tabs(&["b"], 0));
    let spec = split(SplitAxis::Row, 0.05, left, tabs(&["c"], 0));
    let el = Element::dock(plain(spec));
    let got = rects(&lay(&el, (808.0, 300.0), 1.0));
    // 120 + 8 + 120, rồi vạch ngoài.
    assert_eq!(got[5].origin.x, 248.0);
}

#[test]
fn a_group_is_at_least_as_tall_as_its_tabs_and_one_target() {
    let theme = Theme::light();
    let spec = split(SplitAxis::Column, 0.05, tabs(&["a"], 0), tabs(&["b"], 0));
    let el = Element::dock(plain(spec).min_group(Size::new(0.0, 0.0)));
    let got = rects(&lay(&el, (200.0, 608.0), 1.0));
    assert_eq!(got[1].size.height, theme.controls.min_target);
}

#[test]
fn content_is_clipped_to_its_cell() {
    let big = || {
        Element::stack(vec![])
            .width(Length::Fixed(5000.0))
            .height(Length::Fixed(5000.0))
    };
    let tab = |key: &Key| DockTab::new(key.as_str());
    let el = Element::dock(Dock::new(
        &tree(three_groups()),
        tab,
        |_| Element::column(vec![big()]),
        Msg::Dock,
    ));
    let laid = lay(&el, (1008.0, 608.0), 1.0);
    let cells = kids(&laid, 0);
    for cell in [cells[1], cells[4], cells[7]] {
        assert_eq!(cell.clip, Some(cell.rect));
        let inside = laid
            .nodes()
            .iter()
            .find(|n| n.id.parent().as_ref() == Some(&cell.id));
        assert_eq!(inside.expect("nội dung").clip, Some(cell.rect));
    }
}

#[test]
fn an_empty_dock_shows_its_placeholder() {
    let dock = plain(DockSpec::Empty).empty(Element::label("Chưa mở bảng nào"));
    let el = Element::dock(dock);
    assert_eq!(el.children().len(), 1);
    assert_eq!(
        rects(&lay(&el, (300.0, 200.0), 1.0)),
        [rect(0.0, 0.0, 300.0, 200.0)]
    );
    assert!(Element::dock(plain(DockSpec::Empty)).children().is_empty());
    // Còn bảng thì không hiện.
    let dock = plain(tabs(&["a"], 0)).empty(Element::label("trống"));
    assert_eq!(Element::dock(dock).children().len(), 2);
}

#[test]
fn hand_made_trees_do_not_panic() {
    let extra = Element::dock(plain(three_groups())).with_child(Element::stack(vec![]));
    let laid = lay(&extra, (1008.0, 608.0), 1.0);
    let got = rects(&laid);
    assert_eq!(got[8].size, Size::new(0.0, 0.0), "con thừa không có chỗ");
    let missing: El = Element::new(Element::dock(plain(three_groups())).kind().clone());
    lay(&missing, (1008.0, 608.0), 1.0);
    let one = missing.with_child(Element::stack(vec![]));
    assert_eq!(
        rects(&lay(&one, (1008.0, 608.0), 1.0)),
        [rect(0.0, 0.0, 250.0, tab_height())]
    );
}

// ---- Input

struct App {
    tree: DockTree,
    text: String,
    sent: Vec<DockAction>,
    /// Không áp lệnh nào.
    ignore: bool,
    disabled: bool,
}

impl App {
    fn new(spec: DockSpec) -> Self {
        Self {
            tree: tree(spec),
            text: String::new(),
            sent: Vec::new(),
            ignore: false,
            disabled: false,
        }
    }
}

impl Ui for App {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Dock(action) => {
                self.sent.push(action.clone());
                if !self.ignore {
                    self.tree.apply(action).expect("lệnh hợp lệ");
                }
            }
            Msg::Typed(text) => self.text = text,
            Msg::Disable => self.disabled = true,
            Msg::Nothing => {}
        }
    }

    /// `a` là ô nhập, `d` là vùng cuộn, bảng khác là nút.
    fn view(&self) -> El {
        let content = |key: &Key| match key.as_str() {
            "a" => Element::column(vec![Element::text_input(TextInput::new(
                &self.text,
                Msg::Typed,
            ))]),
            "d" => Element::scroll_view(vec![Element::stack(vec![]).height(Length::Fixed(3000.0))]),
            name => Element::column(vec![Element::button(name, Msg::Nothing)]),
        };
        let tab = |key: &Key| DockTab::new(key.as_str()).closable(true);
        Element::dock(Dock::new(&self.tree, tab, content, Msg::Dock)).disabled(self.disabled)
    }
}

const WINDOW: Size = Size::new(1008.0, 608.0);

fn start(spec: DockSpec) -> Harness<App> {
    Harness::new(App::new(spec), WINDOW)
}

fn button(h: &mut Harness<App>, state: ButtonState, x: f32, y: f32) {
    h.send(PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state,
        position: Point::new(x, y),
    });
}

fn press(h: &mut Harness<App>, x: f32, y: f32) {
    button(h, ButtonState::Pressed, x, y);
}

fn release(h: &mut Harness<App>, x: f32, y: f32) {
    button(h, ButtonState::Released, x, y);
}

fn drag(h: &mut Harness<App>, x: f32, y: f32) {
    h.send(PlatformEvent::PointerMoved {
        position: Point::new(x, y),
    });
}

/// Rect và id của mọi widget loại `tag`, theo thứ tự cây.
fn all(h: &Harness<App>, tag: &str) -> Vec<(WidgetId, Rect)> {
    let nodes = h.layout().nodes().iter().filter(|n| n.tag == tag);
    nodes.map(|n| (n.id.clone(), n.rect)).collect()
}

fn child(key: Key) -> WidgetId {
    WidgetId::root().keyed_child(key)
}

fn panel(name: &str) -> WidgetId {
    child(dock_panel_key(&Key::new(name)))
}

fn bar_of(h: &Harness<App>, name: &str) -> WidgetId {
    let group = h.app().tree.group_of(&Key::new(name)).expect("nhóm");
    child(dock_tabs_key(group))
}

fn only_ratio(h: &Harness<App>) -> f32 {
    match h.app().sent.as_slice() {
        [DockAction::Resize { ratio, .. }] => *ratio,
        other => panic!("cần đúng một Resize, có {other:?}"),
    }
}

#[test]
fn clicking_a_tab_activates_it_and_its_close_button_closes_it() {
    let mut h = start(three_groups());
    let bar = h.rect_of(&bar_of(&h, "a")).expect("thanh");
    let y = bar.origin.y + bar.size.height / 2.0;
    // Hai tab chia đều thanh 250 dp: tab `b` bắt đầu ở 125.
    h.click_at(Point::new(150.0, y));
    assert_eq!(h.app().sent, [DockAction::Activate(Key::new("b"))]);
    assert!(h.rect_of(&panel("b")).is_some() && h.rect_of(&panel("a")).is_none());
    h.app_mut().sent.clear();
    h.click_at(Point::new(236.0, y));
    assert_eq!(h.app().sent, [DockAction::Close(Key::new("b"))]);
    assert!(h.rect_of(&panel("a")).is_some());
}

#[test]
fn dragging_a_splitter_sends_one_resize_on_release() {
    let mut h = start(three_groups());
    let views = h.view_count();
    press(&mut h, 254.0, 300.0);
    drag(&mut h, 304.0, 300.0);
    drag(&mut h, 354.0, 300.0);
    assert_eq!(
        all(&h, "splitter")[0].1.origin.x,
        350.0,
        "vạch theo con trỏ"
    );
    assert_eq!(h.view_count(), views, "kéo không gọi view");
    assert!(h.app().sent.is_empty());
    release(&mut h, 354.0, 300.0);
    assert!((only_ratio(&h) - 0.35).abs() < 1.0e-6);
    assert_eq!(all(&h, "splitter")[0].1.origin.x, 350.0, "nhả không nhảy");
}

#[test]
fn a_nested_splitter_moves_only_its_own_split() {
    let mut h = start(three_groups());
    let outer = all(&h, "splitter")[0].1;
    press(&mut h, 600.0, 304.0);
    release(&mut h, 600.0, 364.0);
    assert!((only_ratio(&h) - 0.6).abs() < 1.0e-6);
    let now = all(&h, "splitter");
    assert_eq!(now[0].1, outer);
    assert_eq!(now[1].1.origin.y, 360.0);
}

#[test]
fn a_click_on_a_splitter_or_a_drag_back_sends_nothing() {
    let mut h = start(three_groups());
    press(&mut h, 254.0, 300.0);
    release(&mut h, 254.0, 300.0);
    press(&mut h, 254.0, 300.0);
    drag(&mut h, 400.0, 300.0);
    assert_eq!(all(&h, "splitter")[0].1.origin.x, 396.0);
    release(&mut h, 254.0, 300.0);
    assert_eq!(all(&h, "splitter")[0].1.origin.x, 250.0);
    assert!(h.app().sent.is_empty(), "{:?}", h.app().sent);
}

#[test]
fn ignoring_a_resize_restores_the_old_ratio() {
    let mut h = start(three_groups());
    h.app_mut().ignore = true;
    press(&mut h, 254.0, 300.0);
    release(&mut h, 404.0, 300.0);
    assert_eq!(h.app().sent.len(), 1);
    assert_eq!(all(&h, "splitter")[0].1.origin.x, 250.0);
}

/// Cửa sổ nhỏ kẹp vạch lại nhưng không ghi đè tỉ lệ đã lưu.
#[test]
fn a_small_window_does_not_change_the_saved_ratio() {
    let mut h = start(three_groups());
    let resize = |h: &mut Harness<App>, width: f32| {
        h.send(PlatformEvent::Resized {
            size: Size::new(width, 608.0),
            scale_factor: 1.0,
        });
    };
    resize(&mut h, 308.0);
    assert_eq!(
        all(&h, "splitter")[0].1.origin.x,
        120.0,
        "kẹp ở cỡ nhỏ nhất"
    );
    resize(&mut h, 1008.0);
    assert_eq!(all(&h, "splitter")[0].1.origin.x, 250.0);
    assert!(h.app().sent.is_empty());
}

#[test]
fn a_drag_cut_short_restores_the_ratio() {
    let dragged = || {
        let mut h = start(three_groups());
        press(&mut h, 254.0, 300.0);
        drag(&mut h, 404.0, 300.0);
        assert_eq!(all(&h, "splitter")[0].1.origin.x, 400.0);
        h
    };
    let check = |h: &mut Harness<App>, what: &str| {
        assert_eq!(all(h, "splitter")[0].1.origin.x, 250.0, "{what}");
        drag(h, 500.0, 300.0);
        release(h, 500.0, 300.0);
        assert_eq!(
            all(h, "splitter")[0].1.origin.x,
            250.0,
            "{what}: sau khi nhả"
        );
        assert!(h.app().sent.is_empty(), "{what}");
    };
    let mut h = dragged();
    h.window_focus(false);
    check(&mut h, "mất focus cửa sổ");
    let mut h = dragged();
    h.post([Msg::Disable]);
    check(&mut h, "bị vô hiệu");
}

/// Chia đang kéo biến mất thì lần kéo dừng; nhóm khác đổi thì kéo tiếp.
#[test]
fn a_drag_survives_changes_elsewhere_and_ends_with_its_split() {
    let mut h = start(three_groups());
    press(&mut h, 254.0, 300.0);
    drag(&mut h, 404.0, 300.0);
    h.post([Msg::Dock(DockAction::Close(Key::new("d")))]);
    h.app_mut().sent.clear();
    assert_eq!(all(&h, "splitter").len(), 1);
    assert_eq!(all(&h, "splitter")[0].1.origin.x, 400.0);
    h.post([Msg::Dock(DockAction::Close(Key::new("c")))]);
    h.app_mut().sent.clear();
    assert!(all(&h, "splitter").is_empty());
    drag(&mut h, 500.0, 300.0);
    release(&mut h, 500.0, 300.0);
    assert!(h.app().sent.is_empty());
}

#[test]
fn each_dock_splitter_shows_the_resize_cursor_of_its_axis() {
    let mut h = start(three_groups());
    let splitters = all(&h, "splitter");
    let icons = [CursorIcon::ColResize, CursorIcon::RowResize];
    for ((_, bar), icon) in splitters.into_iter().zip(icons) {
        let x = bar.origin.x + bar.size.width / 2.0;
        let y = bar.origin.y + bar.size.height / 2.0;
        drag(&mut h, x, y);
        assert_eq!(h.host().cursor(), icon);
    }
}

#[test]
fn arrow_keys_resize_and_stop_at_the_minimum() {
    let mut h = start(three_groups());
    let outer = all(&h, "splitter")[0].0.clone();
    for _ in 0..12 {
        if h.focused().as_ref() == Some(&outer) {
            break;
        }
        h.key(NamedKey::Tab);
    }
    assert_eq!(h.focused(), Some(outer));
    h.key(NamedKey::ArrowRight);
    assert!((only_ratio(&h) - 0.266).abs() < 1.0e-6);
    assert_eq!(all(&h, "splitter")[0].1.origin.x, 266.0);
    h.key(NamedKey::ArrowDown);
    assert_eq!(h.app().sent.len(), 1, "phím của trục kia");
    h.key(NamedKey::Home);
    assert_eq!(h.app().sent.len(), 2);
    assert_eq!(all(&h, "splitter")[0].1.origin.x, 120.0);
    h.key(NamedKey::ArrowLeft);
    assert_eq!(h.app().sent.len(), 2, "đã ở mép");
}

/// Sau mỗi lần kéo ngẫu nhiên, khung lúc nhả bằng khung cuối khi còn kéo: tỉ lệ app giữ dựng lại đúng chỗ đang thấy.
#[test]
fn nothing_moves_when_a_drag_is_released() {
    let mut rng = Rng(77);
    let mut resized = 0;
    for round in 0..60 {
        let spec = random_spec(&mut rng, 3, &mut 0);
        let mut h = Harness::builder(App::new(spec), WINDOW)
            .scale([1.0, 1.25, 1.5][round % 3])
            .start();
        let bars = all(&h, "splitter");
        if bars.is_empty() {
            continue;
        }
        let at = bars[rng.below(bars.len())].1;
        let (x, y) = (
            at.origin.x + at.size.width / 2.0,
            at.origin.y + at.size.height / 2.0,
        );
        let to = (rng.below(1008) as f32 + 0.3, rng.below(608) as f32 + 0.7);
        press(&mut h, x, y);
        drag(&mut h, to.0, to.1);
        let shown: Vec<Rect> = rects(h.layout());
        release(&mut h, to.0, to.1);
        assert_eq!(rects(h.layout()), shown, "lượt {round}");
        assert!(h.app().sent.len() <= 1);
        resized += h.app().sent.len();
    }
    assert!(resized > 20, "chỉ {resized} lần kéo có dời vạch");
}

#[test]
fn tab_visits_tabs_then_content_then_the_splitter() {
    let mut h = start(three_groups());
    let input = all(&h, "text_input")[0].0.clone();
    let splitters = all(&h, "splitter");
    let c = all(&h, "button")[0].0.clone();
    let (a_bar, c_bar) = (bar_of(&h, "a"), bar_of(&h, "c"));
    for want in [a_bar, input, splitters[0].0.clone(), c_bar, c] {
        h.key(NamedKey::Tab);
        assert_eq!(h.focused(), Some(want));
    }
}

/// Yêu cầu chính của cây phẳng: chia hay chuyển một nhóm không đặt lại bảng nào còn hiện.
#[test]
fn splitting_and_moving_groups_keeps_the_state_of_every_visible_panel() {
    let mut h = start(three_groups());
    let input = all(&h, "text_input")[0].clone();
    let at = input.1.origin;
    h.click_at(Point::new(at.x + 20.0, at.y + 10.0));
    h.type_text("nháp");
    h.key(NamedKey::Home);
    h.scroll_at(Point::new(600.0, 500.0), -5.0);
    let offset = |h: &Harness<App>| {
        let node = h.layout().get(&panel("d")).expect("bảng d");
        node.scroll.expect("vùng cuộn").offset
    };
    let scrolled = offset(&h);
    assert!(scrolled > 0.0);
    let group =
        |h: &Harness<App>, name: &str| h.app().tree.group_of(&Key::new(name)).expect("nhóm");
    let moves = [
        // Chia nhóm của `c`, bảng `b` tách ra khỏi nhóm của `a`.
        (
            "b",
            DockTarget::Beside {
                group: group(&h, "c"),
                side: DockSide::Left,
            },
        ),
        // Chuyển chính bảng đang gõ, rồi chính bảng đã cuộn.
        ("a", DockTarget::Edge(DockSide::Bottom)),
        (
            "d",
            DockTarget::Group {
                group: group(&h, "c"),
                index: 0,
            },
        ),
    ];
    for (name, to) in moves {
        let panel = Key::new(name);
        h.post([Msg::Dock(DockAction::Move { panel, to })]);
        assert_eq!(h.focused(), Some(input.0.clone()), "chuyển {name}");
        assert_eq!(offset(&h), scrolled, "chuyển {name}");
    }
    h.type_text("!");
    assert_eq!(h.app().text, "!nháp", "con trỏ chữ còn ở đầu");
}

#[test]
fn closing_a_panel_keeps_the_focus_on_its_tabs_and_drops_it_from_its_content() {
    let mut h = start(three_groups());
    let bar = bar_of(&h, "a");
    h.key(NamedKey::Tab);
    assert_eq!(h.focused(), Some(bar.clone()));
    h.key(NamedKey::Delete);
    assert_eq!(h.app().sent, [DockAction::Close(Key::new("a"))]);
    assert_eq!(h.focused(), Some(bar));
    h.key(NamedKey::Tab);
    assert!(h.focused().expect("nút b").is_descendant_of(&panel("b")));
    h.post([Msg::Dock(DockAction::Close(Key::new("b")))]);
    assert_eq!(h.focused(), None);
}

#[test]
fn disabling_the_dock_disables_tabs_and_splitters_but_not_content() {
    let mut h = start(three_groups());
    h.post([Msg::Disable]);
    let ids = h.interactive_ids();
    let input = all(&h, "text_input")[0].0.clone();
    assert!(ids.contains(&input));
    h.click_at(Point::new(150.0, 10.0));
    press(&mut h, 254.0, 300.0);
    release(&mut h, 354.0, 300.0);
    assert!(h.app().sent.is_empty());
}

#[test]
fn every_target_is_large_enough() {
    let h = start(three_groups());
    let ids = h.interactive_ids();
    assert!(ids.len() >= 5);
    let issues = audit_targets(h.ui_app(), &ids, 24.0);
    assert!(issues.is_empty(), "{issues:#?}");
}

// ---- Vẽ

struct Scene {
    root: El,
    tree: LayoutTree,
    runtime: UiRuntime,
    theme: Theme,
    scale: f32,
}

impl Scene {
    fn new(root: El, size: (f32, f32), scale: f32, theme: Theme) -> Self {
        let mut runtime = UiRuntime::new();
        runtime.reconcile(&root).expect("cây hợp lệ");
        let input = LayoutInput::new(Size::new(size.0, size.1), scale, &theme);
        let tree = layout(&root, &input, &mut FixedAdvanceMeasure::new(0.5), &runtime);
        Self {
            tree: tree.expect("layout"),
            root,
            runtime,
            theme,
            scale,
        }
    }

    fn drag(mut self) -> Self {
        let widgets = resolve_ids(&self.root).expect("id");
        let splitter = widgets.iter().find(|w| w.tag == "splitter").expect("vạch");
        let state = self.runtime.state_mut(&splitter.id).expect("vạch");
        state.pressed = true;
        state.hovered = true;
        self
    }

    fn golden(&self, name: &str) {
        let input = PaintInput::new(&self.theme, self.scale).with_window_focused(true);
        let list: DisplayList = paint(&self.root, &self.tree, &self.runtime, &input).expect("vẽ");
        let issues = audit_text_contrast(&list, self.theme.colors.background);
        assert!(issues.is_empty(), "{name}: {issues:#?}");
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/golden/dock")
            .join(format!("{name}.txt"));
        assert_golden(path, &dump_display_list(&list));
    }
}

fn drawn(spec: DockSpec) -> El {
    let tab = |key: &Key| DockTab::new(format!("Bảng {}", key.as_str())).closable(true);
    let content = |key: &Key| {
        Element::column(vec![Element::label(format!("Nội dung {}", key.as_str()))])
            .surface(SurfaceRole::Surface)
            .padding(Insets::all(8.0))
    };
    let dock = Dock::new(&tree(spec), tab, content, Msg::Dock);
    let dock = Element::dock(dock.empty(Element::label("Chưa mở bảng nào")));
    assert!(matches!(dock.kind(), ElementKind::Dock(_)) && !dock.children().is_empty());
    dock
}

const VIEW: (f32, f32) = (560.0, 320.0);

#[test]
fn golden_three_groups_light() {
    Scene::new(drawn(three_groups()), VIEW, 1.0, Theme::light()).golden("three_groups_light");
}

#[test]
fn golden_three_groups_dark() {
    Scene::new(drawn(three_groups()), VIEW, 1.0, Theme::dark()).golden("three_groups_dark");
}

#[test]
fn golden_scale_1_25() {
    Scene::new(drawn(three_groups()), VIEW, 1.25, Theme::light()).golden("scale_1_25");
}

#[test]
fn golden_dragging() {
    let scene = Scene::new(drawn(three_groups()), VIEW, 1.0, Theme::light());
    scene.drag().golden("dragging_light");
}

#[test]
fn golden_empty() {
    Scene::new(drawn(DockSpec::Empty), VIEW, 1.0, Theme::light()).golden("empty_light");
}
