//! Test của `SplitPane` (U-SPLIT): cây, layout, vẽ, kéo chuột, phím và mẫu bảng tự dựng. Hình học thuần được kiểm ở
//! `src/layouts/split.rs`.

use std::path::PathBuf;

use macon_ui::components::{Element, ElementKind, SurfaceRole};
use macon_ui::engine::display_list::{DisplayList, Primitive, RectPrimitive};
use macon_ui::engine::geometry::{Color, Point, Rect, Size};
use macon_ui::id::WidgetId;
use macon_ui::layouts::{
    FixedAdvanceMeasure, Insets, LayoutInput, LayoutNode, LayoutTree, Length, layout,
};
use macon_ui::paint::{PaintInput, paint};
use macon_ui::runtime::{UiRuntime, resolve_ids};
use macon_ui::styles::{WCAG_AA_NON_TEXT, audit_text_contrast, blend_over, contrast_ratio};
use macon_ui::testing::{assert_golden, dump_display_list};
use macon_ui::themes::Theme;
use macon_ui::widgets::split::{Pane, SplitAxis, SplitPane, splitter_key};

type El = Element<Vec<f32>>;

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::new(Point::new(x, y), Size::new(w, h))
}

/// Hộp không nội dung.
fn blank() -> El {
    Element::stack(vec![])
}

fn row(panes: Vec<Pane<Vec<f32>>>) -> El {
    Element::split_pane(SplitPane::row(panes, |sizes| sizes))
}

fn column(panes: Vec<Pane<Vec<f32>>>) -> El {
    Element::split_pane(SplitPane::column(panes, |sizes| sizes))
}

/// Ba ô 220 dp, phần còn lại, 280 dp.
fn three() -> Vec<Pane<Vec<f32>>> {
    vec![
        Pane::fixed(blank(), 220.0),
        Pane::fill(blank(), 1.0),
        Pane::fixed(blank(), 280.0),
    ]
}

fn lay(root: &El, size: (f32, f32), scale: f32) -> LayoutTree {
    let theme = Theme::light();
    let input = LayoutInput::new(Size::new(size.0, size.1), scale, &theme);
    let mut runtime = UiRuntime::new();
    runtime.reconcile(root).expect("cây hợp lệ");
    layout(root, &input, &mut FixedAdvanceMeasure::new(0.5), &runtime).expect("layout")
}

/// Rect của các con trực tiếp của nút `parent`.
fn kids(tree: &LayoutTree, parent: usize) -> Vec<Rect> {
    let is_kid = |node: &&LayoutNode| node.parent == Some(parent);
    tree.nodes().iter().filter(is_kid).map(|n| n.rect).collect()
}

#[test]
fn panes_and_splitters_alternate_and_only_splitters_take_focus() {
    let el = row(three());
    let tags: Vec<_> = el.children().iter().map(Element::tag).collect();
    assert_eq!(tags, ["stack", "splitter", "stack", "splitter", "stack"]);
    assert_eq!(el.tag(), "split_pane");
    assert_eq!(el.children()[3].key(), Some(&splitter_key(1)));
    assert_eq!(splitter_key(1).as_str(), "macon.splitter.1");
    assert!(row(vec![]).children().is_empty());
    assert_eq!(row(vec![Pane::fill(blank(), 1.0)]).children().len(), 1);
    // Vô hiệu lan xuống các vạch, không xuống nội dung ô.
    let off = el.disabled(true);
    let disabled: Vec<_> = off
        .children()
        .iter()
        .map(|c| c.style_props().disabled)
        .collect();
    assert_eq!(disabled, [false, true, false, true, false]);
}

#[test]
fn three_columns_share_the_width_left_by_two_splitters() {
    let tree = lay(&row(three()), (800.0, 100.0), 1.0);
    assert_eq!(
        kids(&tree, 0),
        [
            rect(0.0, 0.0, 220.0, 100.0),
            rect(220.0, 0.0, 8.0, 100.0),
            rect(228.0, 0.0, 284.0, 100.0),
            rect(512.0, 0.0, 8.0, 100.0),
            rect(520.0, 0.0, 280.0, 100.0),
        ]
    );
}

#[test]
fn three_rows_share_the_height_left_by_two_splitters() {
    let tree = lay(&column(three()), (100.0, 800.0), 1.0);
    assert_eq!(
        kids(&tree, 0),
        [
            rect(0.0, 0.0, 100.0, 220.0),
            rect(0.0, 220.0, 100.0, 8.0),
            rect(0.0, 228.0, 100.0, 284.0),
            rect(0.0, 512.0, 100.0, 8.0),
            rect(0.0, 520.0, 100.0, 280.0),
        ]
    );
}

#[test]
fn fractional_scales_leave_no_gap_between_children() {
    for scale in [1.25, 1.5, 1.75] {
        let thirds = (0..3).map(|_| Pane::fill(blank(), 1.0)).collect();
        let tree = lay(&row(thirds), (701.0, 50.0), scale);
        let kids = kids(&tree, 0);
        assert_eq!(kids.len(), 5);
        for pair in kids.windows(2) {
            let end = pair[0].origin.x + pair[0].size.width;
            assert!((end - pair[1].origin.x).abs() < 1e-3, "{scale}: {pair:?}");
        }
    }
}

#[test]
fn a_nested_split_fills_its_pane_and_padding_is_left_out() {
    let inner = column(vec![Pane::fixed(blank(), 50.0), Pane::fill(blank(), 1.0)]);
    let root =
        row(vec![Pane::fixed(blank(), 100.0), Pane::fill(inner, 1.0)]).padding(Insets::all(10.0));
    let tree = lay(&root, (320.0, 220.0), 1.0);
    assert_eq!(
        kids(&tree, 0),
        [
            rect(10.0, 10.0, 100.0, 200.0),
            rect(110.0, 10.0, 8.0, 200.0),
            rect(118.0, 10.0, 192.0, 200.0),
        ]
    );
    assert_eq!(
        kids(&tree, 3),
        [
            rect(118.0, 10.0, 192.0, 50.0),
            rect(118.0, 60.0, 192.0, 8.0),
            rect(118.0, 68.0, 192.0, 142.0),
        ]
    );
}

#[test]
fn the_natural_size_counts_declared_sizes_and_splitters() {
    let tall = || Element::stack(vec![]).height(Length::Fixed(30.0));
    let panes = || {
        vec![
            Pane::fixed(tall(), 220.0),
            Pane::fill(tall(), 1.0).min(60.0),
            Pane::fixed(tall(), 10.0),
        ]
    };
    // 220 + 60 + max(10, 48) + hai vạch 8 dp; trục kia là ô cao nhất.
    let hug = |el: El| Element::row(vec![el.width(Length::Hug).height(Length::Hug)]);
    let tree = lay(&hug(row(panes())), (900.0, 900.0), 1.0);
    assert_eq!(tree.nodes()[1].rect, rect(0.0, 0.0, 344.0, 30.0));
    let tree = lay(&hug(column(panes())), (900.0, 900.0), 1.0);
    assert_eq!(tree.nodes()[1].rect.size.height, 344.0);
    // Trong `ScrollView` (chiều cao tự nhiên): các hàng giữ cỡ khai và cuộn được.
    let list = Element::scroll_view(vec![column(panes()).height(Length::Hug)]);
    let tree = lay(&list, (100.0, 200.0), 1.0);
    assert_eq!(tree.nodes()[0].content_size.height, 344.0);
}

#[test]
fn overflowing_content_is_clipped_to_its_pane() {
    let wide = Element::row(vec![blank().width(Length::Fixed(500.0))]);
    let root = row(vec![Pane::fixed(wide, 100.0), Pane::fill(blank(), 1.0)]);
    let tree = lay(&root, (300.0, 50.0), 1.0);
    let pane = rect(0.0, 0.0, 100.0, 50.0);
    assert_eq!(tree.nodes()[1].clip, Some(pane), "ô");
    assert_eq!(tree.nodes()[2].clip, Some(pane), "nội dung 500 dp");
    assert_eq!(tree.nodes()[2].rect.size.width, 500.0);
}

#[test]
fn degenerate_viewports_and_hand_made_trees_do_not_panic() {
    for size in [(0.0, 0.0), (5.0, 5.0), (16.0, 0.0)] {
        for el in [row(three()), column(three()), row(vec![]), column(vec![])] {
            let tree = lay(&el, size, 1.25);
            for node in tree.nodes() {
                assert!(node.rect.size.width >= 0.0 && node.rect.size.height >= 0.0);
                assert!(node.rect.origin.x + node.rect.size.width <= size.0 + 1.0);
            }
        }
    }
    // Con thừa có cỡ 0 và không đẩy ai; ô thiếu bỏ qua.
    let extra = row(three()).with_child(blank()).with_child(blank());
    let tree = lay(&extra, (800.0, 100.0), 1.0);
    let sizes: Vec<_> = kids(&tree, 0).iter().map(|r| r.size.width).collect();
    assert_eq!(sizes, [220.0, 8.0, 284.0, 8.0, 280.0, 0.0, 0.0]);
    let missing: El = Element::new(row(three()).kind().clone()).with_child(blank());
    let tree = lay(&missing, (800.0, 100.0), 1.0);
    assert_eq!(kids(&tree, 0), [rect(0.0, 0.0, 220.0, 100.0)]);
    let orphan: El = Element::new(ElementKind::Splitter(SplitAxis::Row));
    lay(&Element::column(vec![orphan]), (100.0, 100.0), 1.0);
}

// ---------------------------------------------------------------------------------------------
// Vẽ
// ---------------------------------------------------------------------------------------------

/// Cây đã layout cùng runtime của nó, để đặt trạng thái hover, nhấn và focus trước khi vẽ.
struct Scene {
    root: El,
    tree: LayoutTree,
    runtime: UiRuntime,
    splitters: Vec<WidgetId>,
    theme: Theme,
    scale: f32,
}

impl Scene {
    fn new(root: El, size: (f32, f32), scale: f32, theme: Theme) -> Self {
        let mut runtime = UiRuntime::new();
        runtime.reconcile(&root).expect("cây hợp lệ");
        let input = LayoutInput::new(Size::new(size.0, size.1), scale, &theme);
        let tree = layout(&root, &input, &mut FixedAdvanceMeasure::new(0.5), &runtime);
        let widgets = resolve_ids(&root).expect("id");
        let splitters = widgets.iter().filter(|w| w.tag == "splitter");
        Self {
            tree: tree.expect("layout"),
            splitters: splitters.map(|w| w.id.clone()).collect(),
            root,
            runtime,
            theme,
            scale,
        }
    }

    fn hover(mut self, splitter: usize) -> Self {
        let state = self.runtime.state_mut(&self.splitters[splitter]);
        state.expect("vạch").hovered = true;
        self
    }

    /// Đang kéo: chuột vừa ở trên vạch vừa giữ nó.
    fn drag(mut self, splitter: usize) -> Self {
        let state = self.runtime.state_mut(&self.splitters[splitter]);
        state.expect("vạch").pressed = true;
        self.hover(splitter)
    }

    fn paint(&self, focused: Option<&WidgetId>) -> DisplayList {
        let input = PaintInput::new(&self.theme, self.scale)
            .with_focused(focused)
            .with_window_focused(true);
        paint(&self.root, &self.tree, &self.runtime, &input).expect("vẽ")
    }

    fn golden(&self, name: &str, focused: Option<&WidgetId>) {
        let list = self.paint(focused);
        let issues = audit_text_contrast(&list, self.theme.colors.background);
        assert!(issues.is_empty(), "{name}: {issues:#?}");
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/golden/split")
            .join(format!("{name}.txt"));
        assert_golden(path, &dump_display_list(&list));
    }
}

/// Ô có nền, đệm 8 dp, một nhãn và một nút.
fn pane(title: &str, surface: SurfaceRole) -> El {
    let button = Element::button("Mở", Vec::new());
    Element::column(vec![Element::label(title), button])
        .surface(surface)
        .padding(Insets::all(8.0))
        .width(Length::Fill(1.0))
        .height(Length::Fill(1.0))
}

/// Ba cột 160 dp, phần còn lại, 140 dp.
fn columns() -> El {
    row(vec![
        Pane::fixed(pane("Thư mục", SurfaceRole::SurfaceVariant), 160.0),
        Pane::fill(pane("Tệp", SurfaceRole::Surface), 1.0),
        Pane::fixed(pane("Chi tiết", SurfaceRole::SurfaceVariant), 140.0),
    ])
}

const WINDOW: (f32, f32) = (560.0, 160.0);

#[test]
fn golden_three_columns() {
    Scene::new(columns(), WINDOW, 1.0, Theme::light()).golden("three_columns_light", None);
    Scene::new(columns(), WINDOW, 1.0, Theme::dark()).golden("three_columns_dark", None);
}

#[test]
fn golden_column() {
    let root = column(vec![
        Pane::fill(pane("Danh sách", SurfaceRole::Surface), 1.0),
        Pane::fixed(pane("Nhật ký", SurfaceRole::SurfaceVariant), 80.0),
    ]);
    Scene::new(root, (240.0, 220.0), 1.0, Theme::light()).golden("column_light", None);
}

#[test]
fn golden_hover_and_drag() {
    let light = Scene::new(columns(), WINDOW, 1.0, Theme::light());
    light.hover(0).golden("hover_light", None);
    let dark = Scene::new(columns(), WINDOW, 1.0, Theme::dark());
    dark.drag(1).golden("dragging_dark", None);
}

#[test]
fn golden_focus() {
    let scene = Scene::new(columns(), WINDOW, 1.0, Theme::light());
    scene.golden("focused_light", Some(&scene.splitters[0]));
}

#[test]
fn golden_disabled() {
    let scene = Scene::new(columns().disabled(true), WINDOW, 1.0, Theme::light());
    scene.hover(0).golden("disabled_light", None);
}

#[test]
fn golden_nested() {
    let right = column(vec![
        Pane::fill(pane("Tệp", SurfaceRole::Surface), 1.0),
        Pane::fixed(pane("Nhật ký", SurfaceRole::SurfaceVariant), 80.0),
    ]);
    let left = pane("Thư mục", SurfaceRole::SurfaceVariant);
    let root = row(vec![Pane::fixed(left, 160.0), Pane::fill(right, 1.0)]);
    Scene::new(root, (420.0, 220.0), 1.0, Theme::light()).golden("nested_light", None);
}

#[test]
fn golden_scale_1_25() {
    let scene = Scene::new(columns(), (561.0, 160.0), 1.25, Theme::light());
    scene.hover(1).golden("scale_1_25", None);
}

/// Các rect vẽ ra, kể cả trong nhóm clip.
fn rects(list: &DisplayList) -> Vec<RectPrimitive> {
    let mut out = Vec::new();
    for primitive in list.iter() {
        match primitive {
            Primitive::Clip(group) => out.extend(rects(group.content())),
            Primitive::Rect(rect) => out.push(rect.clone()),
            _ => {}
        }
    }
    out
}

/// Vòng focus của widget trong một ô có đệm nằm trọn trong ô: clip của ô không cắt nó (S9).
#[test]
fn the_focus_ring_of_a_padded_pane_child_is_not_cut() {
    let scene = Scene::new(columns(), WINDOW, 1.0, Theme::light());
    let button = scene.tree.nodes().iter().find(|n| n.tag == "button");
    let button = button.expect("nút").clone();
    let clip = button.clip.expect("ô cắt nội dung");
    let list = scene.paint(Some(&button.id));
    let ring = rects(&list).pop().expect("vòng focus vẽ sau cùng").rect;
    assert!(ring.origin.x < button.rect.origin.x, "{ring:?}");
    assert!(ring.origin.x >= clip.origin.x && ring.origin.y >= clip.origin.y);
    assert!(ring.origin.x + ring.size.width <= clip.origin.x + clip.size.width);
    assert!(ring.origin.y + ring.size.height <= clip.origin.y + clip.size.height);
}

/// Đường giữa của vạch đạt 3:1 trên mọi nền của vùng chứa, ở cả ba trạng thái và hai theme.
#[test]
fn splitter_contrast_is_at_least_3_on_every_surface() {
    let surfaces = [
        SurfaceRole::None,
        SurfaceRole::Background,
        SurfaceRole::Surface,
        SurfaceRole::SurfaceVariant,
        SurfaceRole::Primary,
        SurfaceRole::Selection,
    ];
    for theme in [Theme::light(), Theme::dark()] {
        for surface in surfaces {
            for state in 0..3 {
                let panes = vec![Pane::fill(blank(), 1.0), Pane::fill(blank(), 1.0)];
                let root = row(panes).surface(surface);
                let mut scene = Scene::new(root, (200.0, 50.0), 1.0, theme);
                if state == 1 {
                    scene = scene.hover(0);
                } else if state == 2 {
                    scene = scene.drag(0);
                }
                let mut drawn = rects(&scene.paint(None));
                let line = drawn.pop().expect("đường giữa");
                let width = if state == 0 { 1.0 } else { 2.0 };
                assert_eq!(line.rect.size, Size::new(width, 50.0), "{surface:?}");
                let under = drawn.iter().fold(Color::rgb(1.0, 1.0, 1.0), |under, rect| {
                    blend_over(rect.fill, under)
                });
                let ratio = contrast_ratio(line.fill, under);
                assert!(
                    ratio >= WCAG_AA_NON_TEXT,
                    "{:?} {surface:?} trạng thái {state}: {ratio}",
                    theme.mode
                );
            }
        }
    }
}
