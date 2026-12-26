//! Token kiểu giao diện của theme (`RadiusTokens::full`): tác dụng
//! lên layout và bản vẽ, và mặc định giữ hình cũ.

use macon_ui::components::Element;
use macon_ui::engine::display_list::{DisplayList, Primitive};
use macon_ui::engine::geometry::Size;
use macon_ui::layouts::{FixedAdvanceMeasure, LayoutInput, LayoutTree, layout};
use macon_ui::paint::{PaintInput, paint};
use macon_ui::runtime::UiRuntime;
use macon_ui::themes::{RadiusTokens, Theme};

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
