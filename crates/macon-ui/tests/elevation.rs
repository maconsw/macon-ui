//! Bậc nổi (`Element::elevation`, `Theme::elevation`): bóng, nền và viền của bậc trên từng loại phần tử, mặc định không đổi
//! gì, vùng clip của bóng, vô hiệu, và không đổi layout.

use macon_ui::components::{BorderRole, Element, Elevation, SurfaceRole, Tone};
use macon_ui::engine::display_list::{ClipShape, DisplayList, Primitive, RectPrimitive};
use macon_ui::engine::geometry::{Color, Point, Rect, Size};
use macon_ui::engine::graphics::effect::BoxShadow;
use macon_ui::layouts::{FixedAdvanceMeasure, Insets, LayoutInput, LayoutTree, Length, layout};
use macon_ui::paint::{PaintInput, paint};
use macon_ui::runtime::UiRuntime;
use macon_ui::themes::{ElevationLevel, ElevationTokens, Theme};
use macon_ui::widgets::image::{Image, ImageSource};
use macon_ui::widgets::modal::Modal;
use macon_ui::widgets::popup::{Anchor, Popup};
use macon_ui::widgets::text_area::TextArea;
use macon_ui::widgets::text_input::TextInput;

type El = Element<()>;

const VIEWPORT: Size = Size::new(400.0, 300.0);
const STEPS: [Elevation; 3] = [Elevation::Low, Elevation::Medium, Elevation::High];

fn draw(root: &El, theme: &Theme) -> (DisplayList, LayoutTree) {
    let mut runtime = UiRuntime::new();
    runtime.reconcile(root).expect("reconcile");
    let input = LayoutInput::new(VIEWPORT, 1.0, theme);
    let tree = layout(root, &input, &mut FixedAdvanceMeasure::default(), &runtime).expect("layout");
    let list = paint(root, &tree, &runtime, &PaintInput::new(theme, 1.0)).expect("vẽ");
    (list, tree)
}

/// Mọi hình chữ nhật cùng vùng clip trong cùng của nó, theo thứ tự vẽ.
fn rects(list: &DisplayList) -> Vec<(RectPrimitive, Option<Rect>)> {
    fn walk(list: &DisplayList, clip: Option<Rect>, out: &mut Vec<(RectPrimitive, Option<Rect>)>) {
        for primitive in list.iter() {
            match primitive {
                Primitive::Rect(r) => out.push((r.clone(), clip)),
                Primitive::Clip(group) => {
                    let ClipShape::Rect(shape) = *group.shape() else {
                        panic!("clip lạ")
                    };
                    walk(group.content(), Some(shape), out);
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(list, None, &mut out);
    out
}

fn shadowed(list: &DisplayList) -> Vec<(RectPrimitive, Option<Rect>)> {
    let mut all = rects(list);
    all.retain(|(r, _)| r.shadow.is_some() || r.inner_shadow.is_some());
    all
}

/// Bậc có đủ bốn phần, khác mọi giá trị có sẵn.
fn marked() -> (Theme, ElevationLevel) {
    let level = ElevationLevel::new(
        Some(BoxShadow::css(
            3.0,
            5.0,
            0.0,
            1.0,
            Color::new(1.0, 0.0, 0.0, 0.5),
        )),
        Some(BoxShadow::css(
            0.0,
            1.0,
            2.0,
            0.0,
            Color::new(0.0, 1.0, 0.0, 0.5),
        )),
        SurfaceRole::SurfaceVariant,
        BorderRole::Decorative,
    );
    let mut theme = Theme::light();
    theme.elevation = ElevationTokens::new(level, level, level);
    (theme, level)
}

fn at(child: El) -> El {
    Element::column(vec![child]).padding(Insets::all(40.0))
}

#[test]
fn no_element_has_a_shadow_by_default() {
    let (theme, _) = marked();
    let root: El = Element::column(vec![
        Element::panel(vec![Element::label("a")]),
        Element::button("b", ()),
        Element::text_input(TextInput::new("c", |_| ())),
    ]);
    let (list, _) = draw(&root, &theme);
    assert!(shadowed(&list).is_empty());
    let (plain, _) = draw(&root, &Theme::light());
    assert_eq!(list, plain, "đổi token không đổi cây không nổi");
    let (flat, _) = draw(
        &at(Element::panel(vec![]).elevation(Elevation::None)),
        &theme,
    );
    assert_eq!(flat, draw(&at(Element::panel(vec![])), &theme).0);
}

#[test]
fn a_raised_panel_takes_the_whole_level_from_the_theme() {
    let (theme, level) = marked();
    let (list, tree) = draw(
        &at(Element::panel(vec![Element::label("a")]).elevation(Elevation::Low)),
        &theme,
    );
    let drawn = shadowed(&list);
    assert_eq!(drawn.len(), 1);
    let rect = &drawn[0].0;
    assert_eq!(rect.rect, tree.nodes()[1].rect);
    assert_eq!(rect.shadow.as_deref(), level.shadow.as_ref());
    assert_eq!(rect.inner_shadow.as_deref(), level.inner_shadow.as_ref());
    assert_eq!(rect.fill, theme.colors.surface_variant);
    assert_eq!(rect.border.unwrap().color, theme.colors.border);
    assert_eq!(rect.corner_radius, theme.radius.medium);
}

#[test]
fn an_explicit_background_or_border_wins_over_the_level() {
    let (theme, _) = marked();
    let panel = Element::panel(vec![])
        .surface(SurfaceRole::Primary)
        .border(BorderRole::Outline)
        .width(Length::Fixed(50.0))
        .elevation(Elevation::Low);
    let (list, _) = draw(&at(panel), &theme);
    let rect = &shadowed(&list)[0].0;
    assert_eq!(rect.fill, theme.colors.primary);
    assert_eq!(rect.border.unwrap().color, theme.colors.outline);
}

#[test]
fn every_documented_kind_is_raised_and_keeps_its_layout() {
    let (theme, level) = marked();
    let sized = |el: El| el.width(Length::Fixed(80.0)).height(Length::Fixed(40.0));
    let kinds: Vec<(&str, El)> = vec![
        ("row", sized(Element::row(vec![]))),
        ("column", sized(Element::column(vec![]))),
        ("stack", sized(Element::stack(vec![]))),
        ("scroll_view", sized(Element::scroll_view(vec![]))),
        ("label", Element::label("x")),
        ("button", Element::button("x", ())),
        ("ghost button", Element::button("x", ()).tone(Tone::Ghost)),
        (
            "image",
            sized(Element::image(Image::new(ImageSource::placeholder(8, 8)))),
        ),
        (
            "text_input",
            sized(Element::text_input(TextInput::new("x", |_| ()))),
        ),
        (
            "text_area",
            sized(Element::text_area(TextArea::new("x", |_| ()))),
        ),
    ];
    for (name, el) in kinds {
        let (_, flat) = draw(&at(el.clone()), &theme);
        let (list, tree) = draw(&at(el.elevation(Elevation::Medium)), &theme);
        let drawn = shadowed(&list);
        assert_eq!(drawn.len(), 1, "{name}");
        assert_eq!(drawn[0].0.rect, tree.nodes()[1].rect, "{name}");
        assert_eq!(
            drawn[0].0.shadow.as_deref(),
            level.shadow.as_ref(),
            "{name}"
        );
        assert_eq!(flat.nodes(), tree.nodes(), "{name}: bậc nổi đổi layout");
    }
}

#[test]
fn a_raised_button_keeps_the_background_of_its_tone() {
    let (theme, _) = marked();
    for (tone, fill) in [
        (Tone::Primary, theme.colors.primary),
        (Tone::Danger, theme.colors.error),
        (Tone::Secondary, theme.colors.surface_variant),
    ] {
        let button = Element::button("x", ())
            .tone(tone)
            .elevation(Elevation::Low);
        let (list, _) = draw(&at(button), &theme);
        assert_eq!(shadowed(&list)[0].0.fill, fill, "{tone:?}");
    }
}

/// Viền `Outline` mặc định (nút phụ, khung của modal và popup) nhận ra được ranh giới, nên viền nhạt của bậc không thay nó.
#[test]
fn the_border_of_a_level_does_not_replace_the_default_outline() {
    let theme = Theme::dark();
    let content = || {
        Element::label("x")
            .width(Length::Fixed(80.0))
            .height(Length::Fixed(40.0))
    };
    let modal = || -> El { Element::modal(Modal::new(content())) };
    let popup =
        || -> El { Element::popup(Popup::new(Anchor::Point(Point::new(20.0, 20.0)), content())) };
    for step in STEPS {
        assert_eq!(theme.elevation.level(step).border, BorderRole::Decorative);
        let kinds: [(&str, El); 3] = [
            ("button", at(Element::button("x", ()).elevation(step))),
            ("modal", Element::stack(vec![modal().elevation(step)])),
            ("popup", Element::stack(vec![popup().elevation(step)])),
        ];
        for (name, root) in kinds {
            let (list, _) = draw(&root, &theme);
            let border = shadowed(&list)[0].0.border.expect(name);
            assert_eq!(border.color, theme.colors.outline, "{name} {step:?}");
        }
        // Loại không có viền mặc định vẫn lấy viền của bậc.
        for tone in [Tone::Primary, Tone::Danger, Tone::Ghost] {
            let button = Element::button("x", ()).tone(tone).elevation(step);
            let (list, _) = draw(&at(button), &theme);
            let border = shadowed(&list)[0].0.border.expect("viền của bậc");
            assert_eq!(border.color, theme.colors.border, "{tone:?} {step:?}");
        }
    }
    // Viền tự đặt vẫn thắng viền mặc định.
    let own = Element::button("x", ())
        .border(BorderRole::Decorative)
        .elevation(Elevation::Low);
    let (list, _) = draw(&at(own), &theme);
    let border = shadowed(&list)[0].0.border.expect("viền tự đặt");
    assert_eq!(border.color, theme.colors.border);
}

#[test]
fn a_raised_modal_raises_the_frame_of_its_content() {
    let (theme, level) = marked();
    let content = Element::label("x")
        .width(Length::Fixed(80.0))
        .height(Length::Fixed(40.0));
    let modal: El = Element::modal(Modal::new(content)).elevation(Elevation::High);
    let (list, tree) = draw(&Element::stack(vec![modal]), &theme);
    let drawn = shadowed(&list);
    assert_eq!(drawn.len(), 1);
    assert_eq!(drawn[0].0.rect, tree.nodes()[2].rect);
    assert_eq!(drawn[0].0.shadow.as_deref(), level.shadow.as_ref());
    assert_eq!(drawn[0].0.fill, theme.colors.surface_variant);
}

#[test]
fn a_disabled_element_fades_its_shadow() {
    let (theme, level) = marked();
    let (list, _) = draw(
        &at(Element::panel(vec![Element::label("a")])
            .elevation(Elevation::Low)
            .disabled(true)),
        &theme,
    );
    let shadow = *shadowed(&list)[0].0.shadow.clone().unwrap();
    let want = level.shadow.unwrap().color.a * theme.colors.state_layers.disabled;
    assert!((shadow.color.a - want).abs() < 1e-6, "{shadow:?}");
}

#[test]
fn the_shadow_of_a_scroll_area_is_cut_by_its_ancestors_only() {
    let (theme, _) = marked();
    let inner: El = Element::scroll_view(vec![Element::label("a")])
        .width(Length::Fixed(80.0))
        .height(Length::Fixed(40.0))
        .elevation(Elevation::Low);
    let (list, _) = draw(&at(inner.clone()), &theme);
    assert_eq!(shadowed(&list)[0].1, None);

    let outer = Element::scroll_view(vec![at(inner)])
        .width(Length::Fixed(200.0))
        .height(Length::Fixed(100.0));
    let (list, tree) = draw(&Element::column(vec![outer]), &theme);
    assert_eq!(shadowed(&list)[0].1, Some(tree.nodes()[1].rect));
    // Chữ bên trong vẫn bị cắt theo chính vùng cuộn.
    assert_eq!(tree.nodes()[4].clip, Some(tree.nodes()[3].rect));
}

#[test]
fn text_on_a_raised_background_takes_its_on_color() {
    let (mut theme, _) = marked();
    theme.elevation.low.surface = SurfaceRole::Primary;
    let (list, _) = draw(
        &Element::column(vec![
            Element::panel(vec![Element::label("a")]).elevation(Elevation::Low),
        ]),
        &theme,
    );
    let color = list.iter().find_map(|p| match p {
        Primitive::Text(t) => Some(t.color),
        _ => None,
    });
    assert_eq!(color, Some(theme.colors.on_primary));
}

#[test]
fn built_in_levels_have_a_shadow_that_grows() {
    for theme in [Theme::light(), Theme::dark()] {
        let reach = STEPS.map(|step| {
            let level = theme.elevation.level(step);
            let shadow = level.shadow.expect("bậc có bóng");
            assert!(shadow.color.a > 0.0 && shadow.color.a < 1.0);
            assert_ne!(level.surface, SurfaceRole::None);
            shadow.offset.y + 3.0 * shadow.sigma
        });
        assert!(reach.windows(2).all(|w| w[0] < w[1]), "{reach:?}");
        assert_eq!(theme.elevation.level(Elevation::None), ElevationLevel::NONE);
    }
}

#[test]
fn a_sharp_shadow_is_dumped_and_copied() {
    let mut theme = Theme::light();
    let hard = BoxShadow::new(Point::new(4.0, 4.0), 0.0, Color::BLACK);
    theme.elevation.low =
        ElevationLevel::new(Some(hard), None, SurfaceRole::None, BorderRole::None);
    let copy = theme;
    let panel = Element::panel(vec![Element::label("a")]).elevation(Elevation::Low);
    let (list, _) = draw(&at(panel), &copy);
    let text = macon_ui::testing::dump_display_list(&list);
    assert!(
        text.contains("shadow=4.00,4.00/0.00/0.00/#000000FF"),
        "{text}"
    );
    assert_eq!(theme, copy);
}
