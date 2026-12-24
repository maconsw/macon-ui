//! Test của `Switch` (U-FORMS): layout, vẽ, chuột, phím.

mod controls;

use controls::{
    App, El, Msg, SCALES, SURFACES, Scene, alone, area, assert_on_grid, assert_targets, at, button,
    check_contrast, drawn, focus, id, key, lay, start,
};
use macon_ui::components::{Element, ElementKind, SurfaceRole};
use macon_ui::engine::geometry::{Point, Size};
use macon_ui::engine::input::{ButtonState, CursorIcon, NamedKey};
use macon_ui::layouts::Insets;
use macon_ui::styles::blend_over;
use macon_ui::testing::Harness;
use macon_ui::themes::Theme;
use macon_ui::widgets::switch::Switch;

fn switch(label: &str, on: bool) -> El {
    El::switch(Switch::new(label, on, ()))
}

#[test]
fn the_description_reads_back() {
    let s = Switch::new("Wi-Fi", true, ());
    assert_eq!((s.label(), s.is_on()), ("Wi-Fi", true));
    let element = El::switch(s.clone());
    assert_eq!(element.tag(), "switch");
    assert!(matches!(element.kind(), ElementKind::Switch(inside) if *inside == s));
}

/// 10 ký tự 70 dp, sau rãnh (32) và khoảng cách (8), đệm ngang 4 mỗi bên.
#[test]
fn layout_reserves_the_track_before_the_label() {
    assert_eq!(
        lay(switch("0123456789", false)).rect.size,
        Size::new(118.0, 32.0)
    );
    assert_eq!(lay(switch("", true)).rect.size, Size::new(48.0, 32.0));
}

/// Hai trạng thái khác nhau ở chỗ của núm, không chỉ về màu (WCAG 1.4.1); hai lề bằng nhau trên lưới pixel.
#[test]
fn the_thumb_changes_side() {
    for scale in SCALES {
        let parts = |on| {
            let root = El::column(vec![switch("", on)]).padding(Insets::all(7.0));
            let list = Scene::new(root, (100.0, 60.0), scale, Theme::light()).paint(None);
            let (rects, _) = drawn(&list);
            assert_eq!(rects.len(), 3, "nền, rãnh, núm");
            for r in &rects {
                assert_on_grid(r.rect, scale);
            }
            (rects[1].rect, rects[2].rect)
        };
        let ((track, off), (same, on)) = (parts(false), parts(true));
        assert_eq!(track, same);
        let left = off.origin.x - track.origin.x;
        let right = track.origin.x + track.size.width - on.origin.x - on.size.width;
        let above = off.origin.y - track.origin.y;
        let below = track.origin.y + track.size.height - off.origin.y - off.size.height;
        assert!(left > 0.0, "tỉ lệ {scale}");
        for other in [right, above, below] {
            assert!((left - other).abs() < 1e-3, "tỉ lệ {scale}: {left} {other}");
        }
        assert!(on.origin.x >= off.origin.x + off.size.width, "không chồng");
    }
}

#[test]
fn contrast_is_at_least_3_on_every_surface() {
    for theme in [Theme::light(), Theme::dark()] {
        for surface in SURFACES {
            for on in [false, true] {
                for pointer in 0..3 {
                    let what = format!("{:?} {surface:?} {on} {pointer}", theme.mode);
                    let (under, own) = alone(switch("", on), "switch", surface, theme, pointer);
                    assert_eq!(own.len(), 2 + usize::from(pointer > 0), "{what}");
                    let (track, thumb) = (&own[0], own[own.len() - 1].fill);
                    let shown = |color| match pointer {
                        0 => color,
                        _ => blend_over(own[1].fill, color),
                    };
                    let inside = shown(blend_over(track.fill, under));
                    if on {
                        check_contrast(inside, under, &what);
                    } else {
                        let border = shown(track.border.expect("viền").color);
                        check_contrast(border, under, &what);
                    }
                    check_contrast(thumb, inside, &what);
                }
            }
        }
    }
}

#[test]
fn golden_states() {
    for (name, theme) in [("light", Theme::light()), ("dark", Theme::dark())] {
        let columns = [false, true].map(|on| {
            El::column(vec![
                switch("Thường", on),
                switch("Di chuột", on),
                switch("Nhấn", on),
                switch("Vô hiệu", on).disabled(true),
            ])
            .gap(8.0)
        });
        let root = El::row(columns.into()).gap(16.0).padding(Insets::all(8.0));
        let mut scene = Scene::new(root, (260.0, 176.0), 1.0, theme);
        for column in 0..2 {
            scene.pointer("switch", column * 4 + 1, 1);
            scene.pointer("switch", column * 4 + 2, 2);
        }
        scene.golden(&format!("switch/states_{name}"), None);
    }
}

fn on_surface(surface: SurfaceRole, scale: f32, theme: Theme) -> Scene {
    let root = El::column(vec![switch("Tắt", false), switch("Bật", true)])
        .surface(surface)
        .gap(3.0)
        .padding(Insets::all(7.0));
    Scene::new(root, (120.0, 81.0), scale, theme)
}

#[test]
fn golden_surfaces_focus_and_scale() {
    let scene = on_surface(SurfaceRole::Surface, 1.0, Theme::light());
    scene.golden("switch/focused_light", Some(&scene.ids("switch")[1]));
    on_surface(SurfaceRole::Primary, 1.0, Theme::light()).golden("switch/on_primary_light", None);
    on_surface(SurfaceRole::Selection, 1.0, Theme::dark()).golden("switch/on_selection_dark", None);
    on_surface(SurfaceRole::Surface, 1.25, Theme::light()).golden("switch/scale_1_25", None);
}

#[test]
fn a_disabled_switch_has_no_state_layer() {
    for on in [false, true] {
        let root = El::column(vec![switch("x", on).disabled(true)]);
        let mut scene = Scene::new(root, (100.0, 40.0), 1.0, Theme::light());
        let idle = scene.paint(None);
        scene.pointer("switch", 0, 2);
        assert_eq!(scene.paint(None), idle);
        let (rects, texts) = drawn(&idle);
        assert!(rects[1..].iter().all(|r| r.fill.a < 1.0));
        assert!(texts.iter().all(|t| t.color.a < 1.0));
    }
}

// ---- Input ----

fn app() -> Harness<App<bool, ()>> {
    start(
        false,
        |on| Element::switch(Switch::new("Wi-Fi", *on, Msg::Widget(()))),
        |on, ()| *on = !*on,
    )
}

#[test]
fn clicking_the_track_or_the_label_toggles_once() {
    let mut h = app();
    let track = at(&h, 10.0, 16.0);
    h.hover(track);
    assert_eq!(h.host().cursor(), CursorIcon::Pointer);
    h.send(button(ButtonState::Pressed, track));
    assert!(h.app().log.is_empty(), "chỉ phát lúc nhả");
    assert_eq!(h.focused(), Some(id("box")), "nhận focus lúc nhấn");
    h.send(button(ButtonState::Released, track));
    assert_eq!((h.app().log.len(), h.app().value), (1, true));
    let label = at(&h, 60.0, 16.0);
    h.click_at(label);
    assert_eq!((h.app().log.len(), h.app().value), (2, false));
}

#[test]
fn releasing_outside_does_not_toggle() {
    let mut h = app();
    let track = at(&h, 10.0, 16.0);
    h.send(button(ButtonState::Pressed, track));
    h.hover(Point::new(290.0, 290.0));
    h.send(button(ButtonState::Released, Point::new(290.0, 290.0)));
    assert!(h.app().log.is_empty());
}

#[test]
fn space_toggles_and_repeat_does_not() {
    let mut h = app();
    focus(&mut h);
    h.send(key(NamedKey::Space, false));
    assert_eq!(h.app().log.len(), 1, "phát lúc nhấn");
    h.send(key(NamedKey::Space, true));
    assert_eq!(h.app().log.len(), 1, "lần lặp bị nuốt");
    h.press("Ctrl+Space");
    assert_eq!(h.app().log.len(), 1);
}

#[test]
fn enter_and_text_do_nothing() {
    let mut h = app();
    focus(&mut h);
    h.key(NamedKey::Enter).type_text("a");
    assert_eq!((h.app().log.len(), h.app().leaked), (0, 0));
    assert_eq!(h.focused(), Some(id("box")));
}

#[test]
fn a_disabled_switch_takes_nothing() {
    let mut h = app();
    h.post([Msg::Disable]);
    let track = at(&h, 10.0, 16.0);
    h.click_at(track);
    assert_eq!((h.app().log.len(), h.focused()), (0, None));
    h.press("Tab").press("Tab");
    assert_eq!(h.focused(), Some(id("after")));
}

#[test]
fn a_switch_under_a_modal_takes_nothing() {
    let mut h = app();
    focus(&mut h);
    h.post([Msg::OpenModal]).press("Space");
    let track = at(&h, 10.0, 16.0);
    h.click_at(track);
    assert!(h.app().log.is_empty());
}

#[test]
fn audit_targets_passes() {
    let h = app();
    assert!(h.interactive_ids().contains(&id("box")));
    assert_eq!(area(&h).size.height, 32.0);
    assert_targets(&h);
}

/// Khung sau khi đổi trạng thái chỉ có bit vẽ: layout không đọc trạng thái.
#[test]
fn toggling_repaints_only_paint_bits() {
    let mut h = app();
    focus(&mut h);
    h.send(key(NamedKey::Space, false));
    assert!(h.app().value);
    let bits = h.ui_app().frame_stats().bit_counts;
    assert_eq!((bits.layout, bits.structure, bits.paint), (0, 0, 1));
}
