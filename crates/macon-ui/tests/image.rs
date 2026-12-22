//! Test CPU của phần tử ảnh (U-IMAGE 1a): layout theo tỉ lệ và chỗ giữ sẵn. Không cần GPU: `placeholder` có cỡ mà
//! không có texture.

use macon_ui::components::{Element, SurfaceRole};
use macon_ui::engine::display_list::Primitive;
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::layouts::{
    Align, FixedAdvanceMeasure, Insets, LayoutInput, LayoutTree, Length, layout,
};
use macon_ui::paint::{PaintInput, paint};
use macon_ui::runtime::UiRuntime;
use macon_ui::themes::Theme;
use macon_ui::widgets::image::{Image, ImageSource};

type El = Element<()>;

fn lay(root: &El, vw: f32, vh: f32) -> LayoutTree {
    let theme = Theme::dark();
    let input = LayoutInput::new(Size::new(vw, vh), 1.0, &theme);
    layout(
        root,
        &input,
        &mut FixedAdvanceMeasure::default(),
        &UiRuntime::new(),
    )
    .expect("layout")
}

fn source(w: u32, h: u32) -> ImageSource {
    ImageSource::placeholder(w, h)
}

fn image(w: u32, h: u32) -> El {
    El::image(Image::new(source(w, h)))
}

fn size_of(tree: &LayoutTree, index: usize) -> (f32, f32) {
    let size = tree.nodes()[index].rect.size;
    (size.width, size.height)
}

/// Cỡ của ảnh khi là con duy nhất của một cột 400×300.
fn in_column(child: El) -> (f32, f32) {
    size_of(&lay(&El::column(vec![child]), 400.0, 300.0), 1)
}

#[test]
fn a_hug_image_has_its_natural_size_divided_by_density() {
    assert_eq!(in_column(image(200, 100)), (200.0, 100.0));
    let dense = El::image(Image::new(source(200, 100).density(2.0)));
    assert_eq!(in_column(dense), (100.0, 50.0));
}

#[test]
fn the_hug_axis_follows_the_aspect_ratio_of_the_fixed_axis() {
    let wide = image(200, 100).width(Length::Fixed(50.0));
    assert_eq!(in_column(wide), (50.0, 25.0));
    let tall = image(200, 100).height(Length::Fixed(50.0));
    assert_eq!(in_column(tall), (100.0, 50.0));
    let filled = image(200, 100).width(Length::Fill(1.0));
    assert_eq!(in_column(filled), (400.0, 200.0));
}

#[test]
fn fill_height_keeps_the_natural_width() {
    let child = image(200, 100).height(Length::Fill(1.0));
    assert_eq!(in_column(child), (200.0, 300.0));
}

#[test]
fn a_narrower_parent_shrinks_the_image_and_keeps_the_ratio() {
    let column = El::column(vec![image(200, 100)]).width(Length::Fixed(80.0));
    let tree = lay(&El::column(vec![column]), 400.0, 300.0);
    assert_eq!(size_of(&tree, 1), (80.0, 40.0));
    assert_eq!(size_of(&tree, 2), (80.0, 40.0));
}

#[test]
fn stretch_does_not_enlarge_a_hug_image() {
    let column = El::column(vec![image(16, 16)]).align(Align::Stretch);
    assert_eq!(size_of(&lay(&column, 800.0, 600.0), 1), (16.0, 16.0));
    let row = El::row(vec![image(16, 16)])
        .align(Align::Stretch)
        .height(Length::Fixed(100.0));
    let tree = lay(&El::column(vec![row]), 800.0, 600.0);
    assert_eq!(size_of(&tree, 2), (16.0, 16.0));
}

#[test]
fn min_and_max_win_over_the_ratio() {
    // Rộng bị kẹp trước: cao theo bề rộng đã kẹp.
    let narrow = image(200, 100).max_size(Size::new(50.0, f32::INFINITY));
    assert_eq!(in_column(narrow), (50.0, 25.0));
    // Cao bị `max` kẹp: rộng `Hug` co theo.
    let short = image(200, 100).max_size(Size::new(f32::INFINITY, 40.0));
    assert_eq!(in_column(short), (80.0, 40.0));
    let high = image(200, 100).min_size(Size::new(0.0, 150.0));
    assert_eq!(in_column(high), (200.0, 150.0));
    // Cao cố định bị kẹp: rộng theo chiều cao đã kẹp.
    let both = image(200, 100)
        .height(Length::Fixed(80.0))
        .max_size(Size::new(f32::INFINITY, 40.0));
    assert_eq!(in_column(both), (80.0, 40.0));
}

#[test]
fn a_max_height_shrinks_the_hug_width_with_the_ratio() {
    let bounded = || image(1000, 2000).max_size(Size::new(300.0, 300.0));
    assert_eq!(in_column(bounded()), (150.0, 300.0));
    let tree = lay(&El::row(vec![bounded()]), 400.0, 600.0);
    assert_eq!(size_of(&tree, 1), (150.0, 300.0));
    // `min.width` vẫn thắng tỉ lệ.
    let floored = bounded().min_size(Size::new(200.0, 0.0));
    assert_eq!(in_column(floored), (200.0, 300.0));
    // Padding nằm ngoài tỉ lệ.
    let padded = image(200, 100)
        .padding(Insets::all(10.0))
        .max_size(Size::new(f32::INFINITY, 60.0));
    assert_eq!(in_column(padded), (100.0, 60.0));
    // Rộng đã định thì giữ nguyên, `fit` xử lý phần lệch.
    let fixed = image(200, 100)
        .width(Length::Fixed(200.0))
        .max_size(Size::new(f32::INFINITY, 40.0));
    assert_eq!(in_column(fixed), (200.0, 40.0));
}

#[test]
fn padding_is_outside_the_ratio() {
    let child = image(200, 100)
        .width(Length::Fixed(70.0))
        .padding(Insets::all(10.0));
    assert_eq!(in_column(child), (70.0, 45.0));
    let child = image(200, 100)
        .height(Length::Fixed(45.0))
        .padding(Insets::all(10.0));
    assert_eq!(in_column(child), (70.0, 45.0));
}

#[test]
fn a_hug_parent_wraps_the_derived_size() {
    let thumb = image(200, 100).height(Length::Fixed(50.0));
    let after = El::stack(vec![])
        .width(Length::Fixed(10.0))
        .height(Length::Fixed(10.0));
    let tree = lay(&El::row(vec![El::row(vec![thumb]), after]), 400.0, 300.0);
    assert_eq!(size_of(&tree, 1), (100.0, 50.0));
    assert_eq!(tree.nodes()[3].rect.origin.x, 100.0);
}

#[test]
fn an_empty_or_invalid_source_takes_no_space() {
    for bad in [
        source(0, 100),
        source(200, 0),
        source(200, 100).density(f32::NAN),
        source(200, 100).density(0.0),
    ] {
        let child = El::image(Image::new(bad.clone()));
        assert_eq!(in_column(child), (0.0, 0.0), "{bad:?}");
        let fixed = El::image(Image::new(bad.clone())).width(Length::Fixed(30.0));
        assert_eq!(in_column(fixed), (30.0, 0.0), "{bad:?}");
    }
}

#[test]
fn a_scroll_view_scrolls_the_shrunk_height() {
    let root = El::scroll_view(vec![image(200, 400)]);
    let tree = lay(&root, 100.0, 150.0);
    assert_eq!(size_of(&tree, 1), (100.0, 200.0));
    let scroll = tree.nodes()[0].scroll.expect("scroll");
    assert_eq!(scroll.max_offset, 50.0);
}

#[test]
fn a_placeholder_paints_only_its_surface() {
    let theme = Theme::dark();
    let root = El::column(vec![image(40, 20).surface(SurfaceRole::Primary)]);
    let mut runtime = UiRuntime::new();
    runtime.reconcile(&root).expect("reconcile");
    let tree = lay(&root, 400.0, 300.0);
    let input = PaintInput::new(&theme, 1.0);
    let list = paint(&root, &tree, &runtime, &input).expect("paint");
    let rects: Vec<Rect> = list
        .iter()
        .map(|p| match p {
            Primitive::Rect(r) => r.rect,
            other => panic!("chỗ giữ sẵn chỉ có nền: {other:?}"),
        })
        .collect();
    let at_origin = |w, h| Rect::new(Point::new(0.0, 0.0), Size::new(w, h));
    // `paint` luôn vẽ nền cả cửa sổ trước; sau đó chỉ có nền của ảnh.
    assert_eq!(rects, vec![at_origin(400.0, 300.0), at_origin(40.0, 20.0)]);
}
