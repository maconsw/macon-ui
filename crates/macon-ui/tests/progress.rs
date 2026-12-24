//! Test của `ProgressBar` (U-FORMS): giá trị kẹp, layout, vẽ, và không nhận input.

mod controls;

use controls::{El, SCALES, SURFACES, Scene, alone, assert_on_grid, check_contrast, drawn, lay};
use controls::{Msg, area, id, start};
use macon_ui::components::{Element, ElementKind, SurfaceRole};
use macon_ui::engine::geometry::{Rect, Size};
use macon_ui::engine::input::CursorIcon;
use macon_ui::layouts::{Insets, Length};
use macon_ui::styles::blend_over;
use macon_ui::themes::Theme;
use macon_ui::widgets::progress::ProgressBar;

fn progress(value: f32) -> El {
    El::progress_bar(ProgressBar::new(value))
}

#[test]
fn the_value_is_clamped_and_nan_is_zero() {
    for (given, kept) in [
        (0.0, 0.0),
        (0.25, 0.25),
        (1.0, 1.0),
        (-0.5, 0.0),
        (1.5, 1.0),
        (f32::INFINITY, 1.0),
        (f32::NEG_INFINITY, 0.0),
        (f32::NAN, 0.0),
    ] {
        assert_eq!(ProgressBar::new(given).value(), kept, "{given}");
    }
    let element = progress(f32::NAN);
    assert_eq!(element.tag(), "progress_bar");
    let ElementKind::ProgressBar(inside) = element.kind() else {
        panic!("không phải thanh tiến độ");
    };
    assert_eq!(
        *inside,
        ProgressBar::new(0.0),
        "NaN không ở lại trong mô tả"
    );
}

#[test]
fn layout_is_160_by_8_and_follows_the_app() {
    assert_eq!(lay(progress(0.5)).rect.size, Size::new(160.0, 8.0));
    let wide = progress(0.5).width(Length::Fill(1.0));
    assert_eq!(lay(wide).rect.size, Size::new(300.0, 8.0));
    let thick = progress(0.5).height(Length::Fixed(12.0));
    assert_eq!(lay(thick).rect.size, Size::new(160.0, 12.0));
}

/// Rãnh và phần đã tô ở `value`; rộng 100, cao 8.
fn bars(value: f32, scale: f32) -> (Rect, Option<Rect>) {
    let bar = progress(value).width(Length::Fixed(100.0));
    let root = El::column(vec![bar]).padding(Insets::all(7.0));
    let list = Scene::new(root, (114.0, 22.0), scale, Theme::light()).paint(None);
    let (rects, _) = drawn(&list);
    for r in &rects {
        assert_on_grid(r.rect, scale);
    }
    (rects[1].rect, rects.get(2).map(|r| r.rect))
}

#[test]
fn the_filled_part_follows_the_value() {
    for scale in SCALES {
        let px = |v: f32| (v * scale).round();
        assert_eq!(bars(0.0, scale).1, None);
        let mut last = 0.0;
        for step in 1..=20 {
            let value = step as f32 / 20.0;
            let (track, fill) = bars(value, scale);
            let fill = fill.expect("phần đã tô");
            assert_eq!(fill.origin, track.origin);
            assert_eq!(fill.size.height, track.size.height);
            let (full, width) = (px(track.size.width), px(fill.size.width));
            if width > px(track.size.height) {
                assert!(
                    (width - full * value).abs() <= 1.0,
                    "tỉ lệ {scale}, {value}"
                );
            }
            assert!(width >= last, "tỉ lệ {scale}, {value}");
            last = width;
        }
        assert_eq!(bars(1.0, scale).1, Some(bars(1.0, scale).0));
    }
}

/// Bắt đầu rồi thì thấy được (một chấm), chưa xong thì không hiện như đã đầy.
#[test]
fn the_ends_are_reached_only_at_0_and_1() {
    for scale in SCALES {
        let (track, dot) = bars(f32::MIN_POSITIVE, scale);
        let dot = dot.expect("chấm");
        assert!((dot.size.width - track.size.height).abs() < 1e-3);
        let (track, almost) = bars(0.9999, scale);
        let gap = track.size.width - almost.expect("phần đã tô").size.width;
        assert!((gap * scale - 1.0).abs() < 1e-2, "tỉ lệ {scale}: {gap}");
    }
}

#[test]
fn contrast_is_at_least_3_on_every_surface() {
    for theme in [Theme::light(), Theme::dark()] {
        for surface in SURFACES {
            let what = format!("{:?} {surface:?}", theme.mode);
            let (under, own) = alone(progress(0.5), "progress_bar", surface, theme, 0);
            assert_eq!(own.len(), 2, "{what}");
            let (track, fill) = (&own[0], own[1].fill);
            check_contrast(track.border.expect("viền").color, under, &what);
            check_contrast(fill, blend_over(track.fill, under), &what);
            check_contrast(fill, under, &what);
        }
    }
}

fn values(surface: SurfaceRole, scale: f32, theme: Theme) -> Scene {
    let bars = [0.0, 0.01, 0.5, 1.0].map(progress);
    let mut children = Vec::from(bars);
    children.push(progress(0.5).disabled(true));
    let root = El::column(children)
        .surface(surface)
        .gap(8.0)
        .padding(Insets::all(8.0));
    Scene::new(root, (176.0, 88.0), scale, theme)
}

#[test]
fn golden_values() {
    let surface = SurfaceRole::Surface;
    values(surface, 1.0, Theme::light()).golden("progress/values_light", None);
    values(surface, 1.0, Theme::dark()).golden("progress/values_dark", None);
    values(surface, 1.25, Theme::light()).golden("progress/scale_1_25", None);
    values(SurfaceRole::Primary, 1.0, Theme::light()).golden("progress/on_primary_light", None);
    values(SurfaceRole::Selection, 1.0, Theme::dark()).golden("progress/on_selection_dark", None);
}

/// Không là điểm dừng của Tab, không là đích con trỏ, không có trong danh sách widget tương tác.
#[test]
fn it_takes_no_input() {
    let mut h = start(
        0.5,
        |value| Element::progress_bar(ProgressBar::new(*value)),
        |value: &mut f32, new: f32| *value = new,
    );
    h.press("Tab").press("Tab");
    assert_eq!(h.focused(), Some(id("after")));
    let middle = area(&h).origin;
    h.hover(middle);
    assert_eq!(h.host().cursor(), CursorIcon::Default);
    h.click_at(middle);
    assert_eq!((h.app().log.len(), h.app().leaked), (0, 0));
    assert!(!h.interactive_ids().contains(&id("box")));
}

/// Giá trị đổi thì khung kế chỉ có bit vẽ.
#[test]
fn a_new_value_repaints_only_paint_bits() {
    let mut h = start(
        0.5,
        |value| Element::progress_bar(ProgressBar::new(*value)),
        |value: &mut f32, new: f32| *value = new,
    );
    h.post([Msg::Widget(0.75)]);
    let bits = h.ui_app().frame_stats().bit_counts;
    assert_eq!((bits.layout, bits.structure, bits.paint), (0, 0, 1));
}
