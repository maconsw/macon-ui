//! Token kiểu giao diện của theme (`RadiusTokens::full`, `Theme::with_density`, độ đậm theo vai trò của `Typography`): tác dụng
//! lên layout và bản vẽ, và mặc định giữ hình cũ.

use macon_ui::components::{Element, TextRole};
use macon_ui::engine::display_list::{DisplayList, Primitive};
use macon_ui::engine::geometry::Size;
use macon_ui::engine::text::FontWeight;
use macon_ui::layouts::{FixedAdvanceMeasure, LayoutInput, LayoutTree, layout};
use macon_ui::paint::{PaintInput, paint};
use macon_ui::runtime::UiRuntime;
use macon_ui::themes::{Density, RadiusTokens, Theme};

type El = Element<()>;

fn draw(root: &El, theme: &Theme) -> (DisplayList, LayoutTree) {
    let mut runtime = UiRuntime::new();
    runtime.reconcile(root).expect("reconcile");
    let input = LayoutInput::new(Size::new(400.0, 300.0), 1.0, theme);
    let tree = layout(root, &input, &mut FixedAdvanceMeasure::default(), &runtime).expect("layout");
    let list = paint(root, &tree, &runtime, &PaintInput::new(theme, 1.0)).expect("vẽ");
    (list, tree)
}

#[test]
fn the_full_radius_makes_a_pill_of_any_control() {
    for theme in [Theme::light(), Theme::dark()] {
        assert_eq!(theme.radius.full, RadiusTokens::FULL);
        let root = Element::column(vec![Element::button("Save", ()).radius(theme.radius.full)]);
        let (list, tree) = draw(&root, &theme);
        let rect = list
            .iter()
            .find_map(|p| match p {
                Primitive::Rect(r) if r.rect == tree.nodes()[1].rect => Some(r.clone()),
                _ => None,
            })
            .expect("nền nút");
        // Engine kẹp bán kính ở nửa cạnh ngắn.
        assert!(rect.corner_radius >= rect.rect.size.height / 2.0);
    }
    assert_eq!(
        RadiusTokens::new(0.0, 1.0, 2.0, 3.0).full,
        RadiusTokens::FULL
    );
}

const DENSITIES: [Density; 3] = [Density::Compact, Density::Standard, Density::Comfortable];

#[test]
fn the_standard_density_is_the_built_in_theme() {
    for theme in [Theme::light(), Theme::dark()] {
        assert_eq!(theme.with_density(Density::default()), theme);
        for density in DENSITIES {
            let back = theme.with_density(density).with_density(Density::Standard);
            assert_eq!(back, theme, "{density:?}");
        }
    }
}

#[test]
fn a_denser_theme_makes_buttons_and_gaps_smaller() {
    let sizes = DENSITIES.map(|density| {
        let theme = Theme::light().with_density(density);
        let root = Element::column(vec![Element::button("Save", ())]);
        let height = draw(&root, &theme).1.nodes()[1].rect.size.height;
        assert_eq!(height, theme.controls.control_height, "{density:?}");
        (height, theme.spacing.md, theme.controls.list_row_height)
    });
    assert!(
        sizes
            .windows(2)
            .all(|w| w[0].0 < w[1].0 && w[0].1 < w[1].1 && w[0].2 < w[1].2)
    );
}

#[test]
fn no_density_goes_below_the_minimum_target() {
    let mut theme = Theme::light();
    for floor in [theme.controls.min_target, 44.0] {
        theme.controls.min_target = floor;
        for density in DENSITIES {
            let c = theme.with_density(density).controls;
            let heights = [
                c.control_height,
                c.compact_height,
                c.tab_bar_height,
                c.status_bar_height,
                c.list_row_height,
                c.tab_close_size,
            ];
            assert!(
                heights.iter().all(|&h| h >= floor),
                "{density:?} {heights:?}"
            );
        }
    }
}

/// Độ đậm của mọi đoạn chữ, theo thứ tự vẽ.
fn weights(list: &DisplayList) -> Vec<FontWeight> {
    list.iter()
        .filter_map(|p| match p {
            Primitive::Text(t) => Some(t.style.weight),
            _ => None,
        })
        .collect()
}

#[test]
fn each_text_role_takes_its_weight_from_the_theme() {
    let mut theme = Theme::light();
    theme.typography.caption_weight = FontWeight::LIGHT;
    theme.typography.body_weight = FontWeight::MEDIUM;
    theme.typography.title_weight = FontWeight::SEMIBOLD;
    theme.typography.headline_weight = FontWeight::BLACK;
    let root = || -> El {
        Element::column(vec![
            Element::label("a").text_role(TextRole::Caption),
            Element::label("b"),
            Element::label("c").text_role(TextRole::Title),
            Element::label("d").text_role(TextRole::Headline),
            Element::button("e", ()),
            Element::label("f")
                .text_role(TextRole::Title)
                .font_weight(FontWeight::NORMAL),
        ])
    };
    assert_eq!(
        weights(&draw(&root(), &theme).0),
        [
            FontWeight::LIGHT,
            FontWeight::MEDIUM,
            FontWeight::SEMIBOLD,
            FontWeight::BLACK,
            FontWeight::MEDIUM,
            FontWeight::NORMAL,
        ]
    );
    let plain = weights(&draw(&root(), &Theme::light()).0);
    assert_eq!(plain, [FontWeight::NORMAL; 6]);
}

#[test]
fn monospace_text_has_its_own_weight() {
    let mut theme = Theme::light();
    theme.typography.body_weight = FontWeight::BOLD;
    assert_eq!(theme.typography.mono_style().weight, FontWeight::NORMAL);
    theme.typography.mono_weight = FontWeight::MEDIUM;
    assert_eq!(theme.typography.mono_style().weight, FontWeight::MEDIUM);
}
