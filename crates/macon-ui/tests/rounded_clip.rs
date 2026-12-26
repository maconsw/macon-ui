//! Cắt theo góc bo (`Element::clip_children`, ảnh có bán kính): nhóm clip bo góc quanh các con, phía trong viền; mặc định không
//! đổi gì; vòng focus không bị cắt; giới hạn lồng của engine. Bản vẽ thật (pixel) nằm ở `image_gpu.rs`.

use macon_ui::app::UiCx;
use macon_ui::components::{BorderRole, Element, SurfaceRole};
use macon_ui::engine::display_list::{
    ClipGroup, ClipShape, DisplayList, MAX_ROUNDED_CLIP_DEPTH, Primitive, RectPrimitive,
};
use macon_ui::engine::geometry::{Color, Point, Rect, Size};
use macon_ui::id::WidgetId;
use macon_ui::layouts::{FixedAdvanceMeasure, Insets, LayoutInput, LayoutTree, Length, layout};
use macon_ui::paint::{PaintInput, paint};
use macon_ui::runtime::{Ui, UiRuntime};
use macon_ui::testing::{Harness, dump_display_list};
use macon_ui::themes::Theme;
use macon_ui::widgets::canvas::Canvas;

type El = Element<WidgetId>;
type Shapes = Vec<(Rect, Option<f32>)>;

const VIEWPORT: Size = Size::new(400.0, 300.0);

fn draw(root: &El) -> (DisplayList, LayoutTree) {
    let theme = Theme::light();
    let mut runtime = UiRuntime::new();
    runtime.reconcile(root).expect("reconcile");
    let input = LayoutInput::new(VIEWPORT, 1.0, &theme);
    let tree = layout(root, &input, &mut FixedAdvanceMeasure::default(), &runtime).expect("layout");
    let list = paint(root, &tree, &runtime, &PaintInput::new(&theme, 1.0)).expect("vẽ");
    (list, tree)
}

/// Mọi hình chữ nhật cùng các vùng clip bao nó, từ ngoài vào (bán kính là `None` với vùng vuông).
fn rects(list: &DisplayList) -> Vec<(RectPrimitive, Shapes)> {
    fn walk(list: &DisplayList, clips: &Shapes, out: &mut Vec<(RectPrimitive, Shapes)>) {
        for primitive in list.iter() {
            match primitive {
                Primitive::Rect(r) => out.push((r.clone(), clips.clone())),
                Primitive::Clip(group) => {
                    let mut clips = clips.clone();
                    clips.push(match *group.shape() {
                        ClipShape::Rect(rect) => (rect, None),
                        ClipShape::RoundedRect { rect, radius, .. } => (rect, Some(radius)),
                        _ => panic!("clip lạ"),
                    });
                    walk(group.content(), &clips, out);
                }
                // Nội dung của canvas.
                Primitive::Segment(segment) => walk(segment.content(), clips, out),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(list, &Vec::new(), &mut out);
    out
}

/// Các vùng bo góc quanh hình có màu `fill`.
fn rounds_of(list: &DisplayList, fill: Color) -> Vec<(Rect, f32)> {
    let all = rects(list);
    let (_, clips) = all
        .iter()
        .find(|(r, _)| r.fill == fill)
        .expect("có hình màu đó");
    clips
        .iter()
        .filter_map(|&(r, radius)| Some((r, radius?)))
        .collect()
}

fn fixed(el: El, width: f32, height: f32) -> El {
    el.width(Length::Fixed(width)).height(Length::Fixed(height))
}

fn banner() -> El {
    fixed(
        Element::panel(vec![]).surface(SurfaceRole::Primary),
        100.0,
        60.0,
    )
}

fn card(child: El) -> El {
    fixed(Element::panel(vec![child]), 100.0, 60.0)
        .padding(Insets::ZERO)
        .border(BorderRole::None)
        .radius(12.0)
}

fn at(child: El) -> El {
    Element::column(vec![child]).padding(Insets::all(20.0))
}

#[test]
fn children_are_cut_at_the_rounded_corners_of_the_element() {
    let primary = Theme::light().colors.primary;
    let (list, tree) = draw(&at(card(banner()).clip_children(true)));
    let card_rect = tree.nodes()[1].rect;
    assert_eq!(rounds_of(&list, primary), [(card_rect, 12.0)]);
    // Nền của chính thẻ không bị góc bo cắt (chỉ nằm trong vùng vuông bằng khung của nó, như vùng cuộn).
    let surface = rects(&list)
        .into_iter()
        .find(|(r, _)| r.rect == card_rect && r.fill != primary)
        .unwrap();
    assert_eq!(surface.1, [(card_rect, None)]);
    let text = dump_display_list(&list);
    assert!(text.contains("r=12.00"), "{text}");
}

#[test]
fn nothing_changes_without_the_attribute() {
    let (list, tree) = draw(&at(card(banner())));
    assert!(rects(&list).iter().all(|(_, clips)| clips.is_empty()));
    let (same, _) = draw(&at(card(banner()).clip_children(false)));
    assert_eq!(list, same);
    let (_, cut) = draw(&at(card(banner()).clip_children(true)));
    let areas = |tree: &LayoutTree| tree.nodes().iter().map(|n| n.rect).collect::<Vec<_>>();
    assert_eq!(areas(&tree), areas(&cut), "không đổi kích thước");
}

#[test]
fn children_that_overflow_are_cut_for_the_pointer_too() {
    let wide = fixed(
        Element::panel(vec![]).surface(SurfaceRole::Primary),
        300.0,
        200.0,
    );
    let (_, tree) = draw(&at(card(wide).clip_children(true)));
    assert_eq!(tree.nodes()[2].clip, Some(tree.nodes()[1].rect));
}

#[test]
fn the_cut_stays_inside_the_border() {
    let primary = Theme::light().colors.primary;
    let root = at(card(banner())
        .border(BorderRole::Outline)
        .clip_children(true));
    let (list, tree) = draw(&root);
    let outer = tree.nodes()[1].rect;
    let inner = Rect::new(
        Point::new(outer.origin.x + 1.0, outer.origin.y + 1.0),
        Size::new(outer.size.width - 2.0, outer.size.height - 2.0),
    );
    assert_eq!(rounds_of(&list, primary), [(inner, 11.0)]);
}

#[test]
fn the_default_radius_of_the_kind_applies() {
    let theme = Theme::light();
    let panel = fixed(Element::panel(vec![banner()]), 100.0, 60.0)
        .border(BorderRole::None)
        .clip_children(true);
    let (list, _) = draw(&at(panel));
    let rounds = rounds_of(&list, theme.colors.primary);
    assert_eq!(rounds.len(), 1);
    assert_eq!(rounds[0].1, theme.radius.medium);
}

#[test]
fn a_square_element_needs_no_rounded_group() {
    let primary = Theme::light().colors.primary;
    let (list, tree) = draw(&at(card(banner()).radius(0.0).clip_children(true)));
    assert!(rounds_of(&list, primary).is_empty());
    assert_eq!(tree.nodes()[2].clip, Some(tree.nodes()[1].rect));
}

#[test]
fn a_scroll_area_follows_its_radius_only_when_asked() {
    let primary = Theme::light().colors.primary;
    let area = || fixed(Element::scroll_view(vec![banner()]), 100.0, 40.0).radius(10.0);
    let (list, _) = draw(&at(area()));
    assert!(rounds_of(&list, primary).is_empty());
    let (list, tree) = draw(&at(area().clip_children(true)));
    assert_eq!(rounds_of(&list, primary), [(tree.nodes()[1].rect, 10.0)]);
}

#[test]
fn siblings_after_the_card_are_not_cut() {
    let after_fill = Theme::light().colors.selection;
    let after = fixed(
        Element::panel(vec![]).surface(SurfaceRole::Selection),
        50.0,
        50.0,
    );
    let root = Element::column(vec![card(banner()).clip_children(true), after]);
    let (list, _) = draw(&root);
    assert!(rounds_of(&list, after_fill).is_empty());
}

#[test]
fn nested_cards_stop_at_the_limit_of_the_engine() {
    let primary = Theme::light().colors.primary;
    let mut root = banner();
    for _ in 0..MAX_ROUNDED_CLIP_DEPTH + 3 {
        root = card(root).clip_children(true);
    }
    let (list, _) = draw(&at(root));
    assert_eq!(rounds_of(&list, primary).len(), MAX_ROUNDED_CLIP_DEPTH);
}

#[test]
fn a_canvas_in_a_card_is_cut_and_keeps_its_own_rounded_groups() {
    let red = Color::new(1.0, 0.0, 0.0, 1.0);
    // Canvas tự dùng `own` nhóm bo góc lồng nhau.
    let canvas = move |own: usize| -> El {
        Element::canvas(Canvas::new(move |_| {
            let area = Rect::new(Point::new(0.0, 0.0), Size::new(20.0, 20.0));
            let mut list = DisplayList::new();
            list.push_rect(RectPrimitive::new(area, red));
            for _ in 0..own {
                let shape = ClipShape::rounded_rect(area, 4.0);
                let group = ClipGroup::new(shape, list).expect("clip");
                list = DisplayList::new();
                list.push_clip(group);
            }
            list
        }))
    };
    for own in 0..=MAX_ROUNDED_CLIP_DEPTH {
        let root = at(card(card(canvas(own)).clip_children(true)).clip_children(true));
        let (list, _) = draw(&root);
        let want = (own + 2).min(MAX_ROUNDED_CLIP_DEPTH);
        assert_eq!(rounds_of(&list, red).len(), want, "{own}");
    }
}

struct Screen;

impl Ui for Screen {
    type Msg = WidgetId;

    fn update(&mut self, _msg: WidgetId) {}

    fn on_message(&mut self, msg: WidgetId, cx: &mut UiCx<'_>) {
        cx.focus(&msg);
    }

    fn view(&self) -> El {
        let button = Element::button("x", WidgetId::from_keys(["b"])).with_key("b");
        at(card(button).clip_children(true))
    }
}

#[test]
fn the_focus_ring_is_not_cut_by_a_rounded_corner() {
    let mut h = Harness::new(Screen, VIEWPORT);
    h.key(macon_ui::engine::input::NamedKey::Tab);
    assert!(h.focused().is_some());
    let color = Theme::light().colors.focus_ring;
    let all = rects(h.presented().expect("đã present"));
    let ring = all
        .iter()
        .find(|(r, _)| r.border.is_some_and(|b| b.color == color))
        .expect("có vòng focus");
    assert!(ring.1.iter().all(|(_, radius)| radius.is_none()));
}
