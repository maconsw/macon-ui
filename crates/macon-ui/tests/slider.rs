//! Test của `Slider` (U-FORMS): khoảng và bước, layout, vẽ, kéo có capture, và phím theo mẫu slider của WAI-ARIA.

mod controls;

use controls::{
    App, El, Msg, SCALES, SURFACES, Scene, alone, area, assert_on_grid, assert_targets, at, button,
    check_contrast, drawn, focus, id, key, lay, start,
};
use macon_ui::components::{Element, ElementKind, SurfaceRole};
use macon_ui::engine::geometry::{Point, Size};
use macon_ui::engine::input::{ButtonState, CursorIcon, NamedKey, ScrollDelta};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::WidgetId;
use macon_ui::layouts::{Insets, Length};
use macon_ui::styles::blend_over;
use macon_ui::testing::Harness;
use macon_ui::themes::Theme;
use macon_ui::widgets::slider::Slider;

fn slider(value: f64) -> El {
    El::slider(Slider::new(value, |_| ()))
}

#[test]
fn the_description_is_sane_for_any_input() {
    let new = |value| Slider::new(value, |_| ());
    let s = new(0.25);
    assert_eq!((s.value(), s.min(), s.max()), (0.25, 0.0, 1.0));
    assert_eq!(new(f64::NAN).value(), 0.0, "NaN là min");
    assert_eq!(new(f64::NAN).range(5.0, 9.0).value(), 5.0);
    assert_eq!(new(f64::INFINITY).value(), 1.0);
    assert_eq!(new(-3.0).value(), 0.0);
    // Khoảng đặt sau giá trị vẫn kẹp đúng.
    assert_eq!(new(50.0).range(0.0, 100.0).value(), 50.0);
    let swapped = new(3.0).range(10.0, 2.0);
    assert_eq!((swapped.min(), swapped.max()), (2.0, 10.0), "đổi chỗ");
    for (min, max) in [
        (f64::NAN, 1.0),
        (0.0, f64::INFINITY),
        (f64::MIN, f64::MAX), // độ dài tràn
    ] {
        let kept = new(3.0).range(0.0, 10.0).range(min, max);
        assert_eq!((kept.min(), kept.max()), (0.0, 10.0), "{min} {max}");
    }
    let element = slider(f64::NAN);
    assert_eq!(element.tag(), "slider");
    assert!(matches!(element.kind(), ElementKind::Slider(_)));
}

#[test]
fn layout_is_one_control_high() {
    assert_eq!(lay(slider(0.5)).rect.size, Size::new(168.0, 32.0));
    let wide = slider(0.5).width(Length::Fill(1.0));
    assert_eq!(lay(wide).rect.size, Size::new(300.0, 32.0));
}

/// Núm ở hai đầu nằm sát mép vùng nội dung, ở giữa thì đúng giữa; mọi cạnh trên lưới pixel.
#[test]
fn the_thumb_follows_the_value() {
    for scale in SCALES {
        let parts = |value| {
            let root = El::column(vec![slider(value).width(Length::Fixed(108.0))])
                .padding(Insets::all(8.0));
            let scene = Scene::new(root, (124.0, 48.0), scale, Theme::light());
            let (rects, _) = drawn(&scene.paint(None));
            assert_eq!(rects.len(), 4, "nền, rãnh, phần đã tô, núm");
            for r in &rects {
                assert_on_grid(r.rect, scale);
            }
            [rects[1].rect, rects[2].rect, rects[3].rect]
        };
        let px = 1.0 / scale + 1e-3;
        for (value, centre) in [(0.0, 8.0), (0.5, 50.0), (1.0, 92.0)] {
            let [track, fill, thumb] = parts(value);
            let middle = thumb.origin.x + thumb.size.width / 2.0;
            let want = track.origin.x + centre;
            assert!((middle - want).abs() <= px, "tỉ lệ {scale}, {value}");
            let end = fill.origin.x + fill.size.width;
            assert!((end - middle).abs() <= px, "tỉ lệ {scale}, {value}");
            assert_eq!(fill.origin, track.origin);
            let across = track.origin.y + track.size.height / 2.0;
            let own = thumb.origin.y + thumb.size.height / 2.0;
            assert!((across - own).abs() < 1e-3, "tỉ lệ {scale}: {across} {own}");
        }
    }
}

#[test]
fn contrast_is_at_least_3_on_every_surface() {
    for theme in [Theme::light(), Theme::dark()] {
        for surface in SURFACES {
            for pointer in 0..3 {
                let what = format!("{:?} {surface:?} {pointer}", theme.mode);
                let (under, own) = alone(slider(0.5), "slider", surface, theme, pointer);
                assert_eq!(own.len(), 3 + usize::from(pointer > 0), "{what}");
                check_contrast(own[0].fill, under, &what);
                check_contrast(own[1].fill, under, &what);
                let thumb = own[2].fill;
                let shown = own
                    .get(3)
                    .map_or(thumb, |layer| blend_over(layer.fill, thumb));
                check_contrast(shown, under, &what);
            }
        }
    }
}

fn states(surface: SurfaceRole, scale: f32, theme: Theme) -> Scene {
    let root = El::column(vec![
        slider(0.0),
        slider(0.3),
        slider(0.6),
        slider(1.0),
        slider(0.5).disabled(true),
    ])
    .surface(surface)
    .padding(Insets::all(8.0));
    let mut scene = Scene::new(root, (184.0, 176.0), scale, theme);
    scene.pointer("slider", 1, 1);
    scene.pointer("slider", 2, 2);
    scene
}

#[test]
fn golden_states() {
    let surface = SurfaceRole::Surface;
    let light = states(surface, 1.0, Theme::light());
    light.golden("slider/states_light", Some(&light.ids("slider")[3]));
    states(surface, 1.0, Theme::dark()).golden("slider/states_dark", None);
    states(surface, 1.25, Theme::light()).golden("slider/scale_1_25", None);
    states(SurfaceRole::Primary, 1.0, Theme::light()).golden("slider/on_primary_light", None);
    states(SurfaceRole::Selection, 1.0, Theme::dark()).golden("slider/on_selection_dark", None);
}

#[test]
fn a_disabled_slider_has_no_state_layer() {
    let root = El::column(vec![slider(0.5).disabled(true)]);
    let mut scene = Scene::new(root, (200.0, 40.0), 1.0, Theme::light());
    let idle = scene.paint(None);
    scene.pointer("slider", 0, 2);
    assert_eq!(scene.paint(None), idle);
    let (rects, _) = drawn(&idle);
    assert!(rects.len() == 4 && rects[1..].iter().all(|r| r.fill.a < 1.0));
}

// ---- Input ----

type Volume = Harness<App<f64, f64>>;

/// Khoảng 0..=100, bước 10. App nhận mọi giá trị.
fn app(value: f64) -> Volume {
    start(
        value,
        |v| Element::slider(Slider::new(*v, Msg::Widget).range(0.0, 100.0).step(10.0)),
        |v, new| *v = new,
    )
}

fn log(h: &Volume) -> &[f64] {
    &h.app().log
}

/// Điểm trên rãnh ứng với phần `fraction` của khoảng: đệm 4, bán kính núm 8, quãng của tâm núm 144.
fn spot(h: &Volume, fraction: f32) -> Point {
    at(h, 12.0 + 144.0 * fraction, 16.0)
}

fn press_at(h: &mut Volume, p: Point) {
    h.hover(p);
    h.send(button(ButtonState::Pressed, p));
}

fn release_at(h: &mut Volume, p: Point) {
    h.send(button(ButtonState::Released, p));
}

#[test]
fn pressing_the_track_jumps_there_at_once() {
    let mut h = app(0.0);
    let p = spot(&h, 0.62);
    press_at(&mut h, p);
    assert_eq!(h.host().cursor(), CursorIcon::Pointer);
    assert_eq!(log(&h), [60.0], "phát ngay lúc nhấn, đúng bước");
    assert_eq!(h.focused(), Some(id("box")));
    release_at(&mut h, p);
    assert_eq!(log(&h), [60.0], "nhả không phát lại");
}

/// Nhấn vào núm, kể cả lệch tâm, không đổi giá trị; kéo giữ nguyên độ lệch đó.
#[test]
fn grabbing_the_thumb_off_centre_does_not_move_it() {
    let mut h = app(50.0);
    let grab = spot(&h, 0.5);
    let grab = Point::new(grab.x + 7.0, grab.y);
    press_at(&mut h, grab);
    assert!(log(&h).is_empty());
    h.hover(Point::new(grab.x + 14.4, grab.y));
    assert_eq!(log(&h), [60.0], "đúng một bước");
    h.hover(grab);
    assert_eq!(log(&h), [60.0, 50.0], "về chỗ cũ thì về giá trị cũ");
    release_at(&mut h, grab);
    assert_eq!(log(&h).len(), 2);
}

/// Giá trị lệch bước của app không bị "sửa" chỉ vì người dùng chạm vào núm.
#[test]
fn touching_the_thumb_keeps_an_off_step_value() {
    let mut h = app(53.0);
    let p = spot(&h, 0.53);
    press_at(&mut h, p);
    release_at(&mut h, p);
    assert!(log(&h).is_empty());
}

/// Phát trong lúc kéo, mỗi giá trị một lần; con trỏ ra ngoài widget vẫn kéo (capture).
#[test]
fn dragging_sends_each_new_value_once() {
    let mut h = app(0.0);
    let p = spot(&h, 0.0);
    press_at(&mut h, p);
    for fraction in [0.08, 0.1, 0.12, 0.2, 0.21] {
        let p = spot(&h, fraction);
        h.hover(p);
    }
    assert_eq!(log(&h), [10.0, 20.0]);
    h.hover(Point::new(290.0, 290.0));
    assert_eq!(log(&h), [10.0, 20.0, 100.0], "kẹp ở cuối, dù ngoài widget");
    h.hover(Point::new(0.0, 0.0));
    release_at(&mut h, Point::new(0.0, 0.0));
    assert_eq!(log(&h), [10.0, 20.0, 100.0, 0.0]);
    let p = spot(&h, 0.5);
    h.hover(p);
    assert_eq!(log(&h).len(), 4, "nhả rồi thì rê không đổi gì");
}

/// Vị trí nhả cũng là một lần rê.
#[test]
fn the_release_position_counts() {
    let mut h = app(0.0);
    let p = spot(&h, 0.0);
    press_at(&mut h, p);
    let p = spot(&h, 0.4);
    release_at(&mut h, p);
    assert_eq!(log(&h), [40.0]);
}

#[test]
fn the_thumb_stays_pressed_while_the_pointer_is_outside() {
    let mut h = app(0.0);
    let p = spot(&h, 0.0);
    press_at(&mut h, p);
    let layers = |h: &mut Volume| drawn(h.render()).0.len();
    let held = layers(&mut h);
    h.hover(Point::new(290.0, 290.0));
    assert_eq!(layers(&mut h), held, "còn lớp trạng thái nhấn");
}

#[test]
fn losing_the_window_focus_ends_the_drag() {
    let mut h = app(0.0);
    let p = spot(&h, 0.3);
    press_at(&mut h, p);
    h.window_focus(false).window_focus(true);
    let p = spot(&h, 0.8);
    h.hover(p);
    release_at(&mut h, p);
    assert_eq!(log(&h), [30.0], "giữ giá trị đã phát, không phát thêm");
}

#[test]
fn disabling_or_covering_the_slider_ends_the_drag() {
    for message in [Msg::Disable, Msg::OpenModal] {
        let mut h = app(0.0);
        let p = spot(&h, 0.3);
        press_at(&mut h, p);
        h.post([message]);
        let p = spot(&h, 0.8);
        h.hover(p);
        release_at(&mut h, p);
        assert_eq!(log(&h), [30.0]);
    }
}

/// App từ chối giá trị: núm ở lại, và cùng một giá trị không bị phát lại ở mỗi lần rê.
#[test]
fn a_rejected_value_is_not_sent_again() {
    let mut h: Volume = start(
        0.0,
        |v| Element::slider(Slider::new(*v, Msg::Widget).range(0.0, 100.0).step(10.0)),
        |_, _| {},
    );
    let before = h.render().clone();
    let p = spot(&h, 0.5);
    press_at(&mut h, p);
    h.hover(Point::new(p.x + 1.0, p.y));
    release_at(&mut h, p);
    assert_eq!(log(&h), [50.0]);
    h.hover(Point::new(290.0, 290.0)).press("Tab");
    let thumb = |list| {
        drawn(list)
            .0
            .into_iter()
            .map(|r| r.rect)
            .filter(|r| r.size == Size::new(16.0, 16.0))
            .collect::<Vec<_>>()
    };
    assert_eq!(thumb(h.render()), thumb(&before));
}

#[test]
fn arrows_move_one_step() {
    let mut h = app(50.0);
    focus(&mut h);
    h.press("Right").press("Up").press("Left").press("Down");
    assert_eq!(log(&h), [60.0, 70.0, 60.0, 50.0]);
}

#[test]
fn page_keys_move_a_tenth_and_home_end_reach_the_ends() {
    let mut h: Volume = start(
        50.0,
        |v| Element::slider(Slider::new(*v, Msg::Widget).range(0.0, 100.0).step(1.0)),
        |v, new| *v = new,
    );
    focus(&mut h);
    h.key(NamedKey::PageUp).key(NamedKey::PageDown);
    h.key(NamedKey::End).key(NamedKey::Home);
    assert_eq!(log(&h), [60.0, 50.0, 100.0, 0.0]);
    // Bước lớn hơn một phần mười khoảng: PageUp vẫn đi ít nhất một bước.
    let mut h: Volume = start(
        0.0,
        |v| Element::slider(Slider::new(*v, Msg::Widget).range(0.0, 100.0).step(25.0)),
        |v, new| *v = new,
    );
    focus(&mut h);
    h.key(NamedKey::PageUp);
    assert_eq!(log(&h), [25.0]);
}

#[test]
fn keys_at_an_end_send_nothing() {
    let mut h = app(0.0);
    focus(&mut h);
    h.press("Left").key(NamedKey::PageDown).key(NamedKey::Home);
    assert!(log(&h).is_empty());
    let mut h = app(100.0);
    focus(&mut h);
    h.press("Right").key(NamedKey::PageUp).key(NamedKey::End);
    assert!(log(&h).is_empty());
}

/// Khoảng không chia hết cho bước: `max` vẫn tới được, và từ `max` lùi về nấc kề nó.
#[test]
fn the_maximum_is_reachable_off_the_grid() {
    let mut h: Volume = start(
        5.0,
        |v| Element::slider(Slider::new(*v, Msg::Widget).range(0.0, 9.0).step(4.0)),
        |v, new| *v = new,
    );
    focus(&mut h);
    h.press("Right").press("Right").press("Right");
    assert_eq!(log(&h), [8.0, 9.0], "từ giá trị lệch bước tới nấc kế");
    h.press("Left").press("Left").press("Left").press("Left");
    assert_eq!(log(&h), [8.0, 9.0, 8.0, 4.0, 0.0]);
    let p = spot(&h, 1.0);
    press_at(&mut h, p);
    assert_eq!(log(&h).last(), Some(&9.0), "kéo cũng tới được");
}

/// Mười bước 0,1 tới đúng 1,0, không dừng ở 0,999….
#[test]
fn decimal_steps_reach_the_end_exactly() {
    let mut h: Volume = start(
        0.0,
        |v| Element::slider(Slider::new(*v, Msg::Widget).step(0.1)),
        |v, new| *v = new,
    );
    focus(&mut h);
    for _ in 0..12 {
        h.press("Right");
    }
    assert_eq!(log(&h).len(), 10);
    assert_eq!(h.app().value, 1.0);
    for _ in 0..12 {
        h.press("Left");
    }
    assert_eq!(log(&h).len(), 20);
    assert_eq!(h.app().value, 0.0);
}

/// Bước vô nghĩa là không có bước: kéo liên tục, mũi tên đi 1 % khoảng.
#[test]
fn without_a_step_the_value_is_continuous() {
    let mut h: Volume = start(
        0.5,
        |v| Element::slider(Slider::new(*v, Msg::Widget).step(f64::NAN)),
        |v, new| *v = new,
    );
    focus(&mut h);
    h.press("Right");
    assert!((h.app().value - 0.51).abs() < 1e-9);
    let p = spot(&h, 0.123);
    press_at(&mut h, p);
    assert!((h.app().value - 0.123).abs() < 1e-4);
}

#[test]
fn an_empty_range_never_moves() {
    let mut h: Volume = start(
        7.0,
        |v| Element::slider(Slider::new(*v, Msg::Widget).range(7.0, 7.0).step(1.0)),
        |v, new| *v = new,
    );
    let p = spot(&h, 0.9);
    press_at(&mut h, p);
    release_at(&mut h, p);
    h.press("Right").key(NamedKey::PageUp).key(NamedKey::End);
    assert!(log(&h).is_empty());
}

#[test]
fn holding_a_key_keeps_moving() {
    let mut h = app(0.0);
    focus(&mut h);
    h.send(key(NamedKey::ArrowRight, false));
    h.send(key(NamedKey::ArrowRight, true));
    h.send(key(NamedKey::ArrowRight, true));
    assert_eq!(log(&h), [10.0, 20.0, 30.0]);
}

#[test]
fn other_keys_and_keys_during_a_drag_do_nothing() {
    let mut h = app(50.0);
    focus(&mut h);
    h.press("Ctrl+Right").press("Alt+Up").press("Space");
    h.key(NamedKey::Enter).type_text("a");
    assert_eq!((log(&h).len(), h.app().leaked), (0, 0));
    let p = spot(&h, 0.5);
    press_at(&mut h, p);
    h.press("Right");
    assert!(log(&h).is_empty(), "đang kéo thì chuột quyết");
    release_at(&mut h, p);
    h.press("Right");
    assert_eq!(log(&h), [60.0]);
}

#[test]
fn a_disabled_slider_takes_nothing() {
    let mut h = app(0.0);
    h.post([Msg::Disable]);
    let p = spot(&h, 0.5);
    h.click_at(p);
    assert_eq!((log(&h).len(), h.focused()), (0, None));
    h.press("Tab").press("Tab");
    assert_eq!(h.focused(), Some(id("after")));
}

#[test]
fn audit_targets_passes() {
    let h = app(0.0);
    assert!(h.interactive_ids().contains(&id("box")));
    assert_eq!(area(&h).size, Size::new(168.0, 32.0));
    assert_targets(&h);
}

/// Khung sau khi đổi giá trị chỉ có bit vẽ.
#[test]
fn moving_repaints_only_paint_bits() {
    let mut h = app(0.0);
    focus(&mut h);
    h.send(key(NamedKey::ArrowRight, false));
    let bits = h.ui_app().frame_stats().bit_counts;
    assert_eq!((bits.layout, bits.structure, bits.paint), (0, 0, 1));
}

// ---- Nhiều thao tác trước lần `view` kế ----

/// Phím tới trước khung kế: tính từ giá trị vừa phát, nên quay về giá trị cũ không bị mất và các bước cộng dồn.
#[test]
fn keys_before_the_next_view_start_from_the_sent_value() {
    let mut h = app(0.0);
    focus(&mut h);
    h.send_before_redraw(key(NamedKey::End, false));
    h.send_before_redraw(key(NamedKey::Home, false));
    assert_eq!(log(&h), [100.0, 0.0]);
    h.send_before_redraw(key(NamedKey::ArrowRight, false));
    h.send_before_redraw(key(NamedKey::ArrowRight, true));
    h.send_before_redraw(key(NamedKey::Home, false));
    h.send_before_redraw(key(NamedKey::Home, false));
    assert_eq!(log(&h), [100.0, 0.0, 10.0, 20.0, 0.0]);
    h.render();
    h.press("Right");
    assert_eq!(h.app().value, 10.0);
}

/// Như trên với chuột, và phím ngay sau chuột.
#[test]
fn presses_before_the_next_view_start_from_the_sent_value() {
    let mut h = app(0.0);
    for fraction in [0.6, 0.0, 0.3] {
        let p = spot(&h, fraction);
        h.send_before_redraw(button(ButtonState::Pressed, p));
        h.send_before_redraw(button(ButtonState::Released, p));
    }
    assert_eq!(log(&h), [60.0, 0.0, 30.0]);
    h.send_before_redraw(key(NamedKey::ArrowRight, false));
    assert_eq!(log(&h), [60.0, 0.0, 30.0, 40.0]);
}

/// App từ chối: lần `view` kế trả giá trị cũ, và từ đó mọi thao tác lại tính từ giá trị của app.
#[test]
fn a_rejected_value_is_forgotten_at_the_next_view() {
    let mut h: Volume = start(
        0.0,
        |v| Element::slider(Slider::new(*v, Msg::Widget).range(0.0, 100.0).step(10.0)),
        |_, _| {},
    );
    focus(&mut h);
    h.send(key(NamedKey::ArrowRight, false));
    h.send(key(NamedKey::ArrowRight, true));
    assert_eq!(log(&h), [10.0, 10.0]);
    let p = spot(&h, 0.1);
    press_at(&mut h, p);
    release_at(&mut h, p);
    assert_eq!(log(&h), [10.0, 10.0, 10.0]);
}

// ---- Độ chính xác của bước ----

/// `min` rất lớn so với bước: mỗi giá trị lệch nấc của nó cỡ 1e-4 bước vì làm tròn, mà phím vẫn đi từng nấc.
#[test]
fn keys_do_not_stick_when_the_minimum_dwarfs_the_step() {
    const MIN: f64 = 1.7e9;
    let mut h: Volume = start(
        MIN,
        |v| {
            Element::slider(
                Slider::new(*v, Msg::Widget)
                    .range(MIN, MIN + 1.0)
                    .step(0.001),
            )
        },
        |v, new| *v = new,
    );
    focus(&mut h);
    for n in 1..=20 {
        h.press("Right");
        assert_eq!(h.app().value, MIN + f64::from(n) * 0.001, "nấc {n}");
    }
    for n in (0..20).rev() {
        h.press("Left");
        assert_eq!(h.app().value, MIN + f64::from(n) * 0.001, "nấc {n}");
    }
}

/// Bước nhỏ tới mức `f64` không đếm được nấc trong khoảng là không có bước: mũi tên đi 1 % khoảng.
#[test]
fn a_step_too_fine_to_count_is_no_step() {
    let mut h: Volume = start(
        0.5,
        |v| Element::slider(Slider::new(*v, Msg::Widget).step(5e-324)),
        |v, new| *v = new,
    );
    focus(&mut h);
    h.press("Left");
    assert!((h.app().value - 0.49).abs() < 1e-9, "{}", h.app().value);
    let p = spot(&h, 0.25);
    press_at(&mut h, p);
    assert!((h.app().value - 0.25).abs() < 1e-4, "{}", h.app().value);
    // Dưới độ phân giải của `f64` ở 1.7e9 (2.4e-7): từng nấc thì phím không đi được.
    let mut h: Volume = start(
        1.7e9,
        |v| {
            Element::slider(
                Slider::new(*v, Msg::Widget)
                    .range(1.7e9, 1.7e9 + 1.0)
                    .step(1e-9),
            )
        },
        |v, new| *v = new,
    );
    focus(&mut h);
    h.press("Right");
    assert!((h.app().value - 1.7e9 - 0.01).abs() < 1e-6);
}

// ---- Trong vùng cuộn ----

/// Thanh trượt (khoá `s`) sau một khoảng trống `before`, trong vùng cuộn dọc cao 64 còn chỗ cuộn.
fn in_scroll_view(before: f32, value: f64) -> Element<Msg<f64>> {
    let gap = |height| Element::column(vec![]).height(Length::Fixed(height));
    let slider = Slider::new(value, Msg::Widget).range(0.0, 100.0).step(10.0);
    Element::scroll_view(vec![
        gap(before),
        Element::slider(slider).with_key("s"),
        gap(300.0),
    ])
    .width(Length::Fixed(200.0))
    .height(Length::Fixed(64.0))
}

/// Như [`spot`], cho thanh trượt `s` trong vùng cuộn.
fn inner_spot(h: &Volume, fraction: f32) -> Point {
    let slider = WidgetId::from_keys(["form", "box", "s"]);
    let origin = h.rect_of(&slider).expect("slider").origin;
    Point::new(origin.x + 12.0 + 144.0 * fraction, origin.y + 16.0)
}

/// Con lăn trên thanh trượt không đổi giá trị: nó cuộn vùng cha.
#[test]
fn the_wheel_over_a_slider_scrolls_the_parent() {
    let mut h: Volume = start(0.0, |v| in_scroll_view(0.0, *v), |v, new| *v = new);
    let p = inner_spot(&h, 0.5);
    h.hover(p).scroll_at(p, -0.5);
    assert!(inner_spot(&h, 0.5).y < p.y, "vùng cha đã cuộn");
    assert!(log(&h).is_empty());
}

#[test]
fn dragging_works_inside_a_scrolled_view() {
    let mut h: Volume = start(0.0, |v| in_scroll_view(100.0, *v), |v, new| *v = new);
    let view = at(&h, 10.0, 10.0);
    let before = inner_spot(&h, 0.0);
    while inner_spot(&h, 0.0).y > area(&h).origin.y + 40.0 {
        let y = inner_spot(&h, 0.0).y;
        h.scroll_at(view, -1.0);
        assert!(inner_spot(&h, 0.0).y < y, "còn cuộn được");
    }
    assert_ne!(inner_spot(&h, 0.0), before);
    let p = inner_spot(&h, 0.5);
    press_at(&mut h, p);
    let p = inner_spot(&h, 0.8);
    h.hover(p);
    release_at(&mut h, p);
    assert_eq!(log(&h), [50.0, 80.0]);
}

/// Cuộn ngang dời chính trục kéo: giá trị tính từ chỗ thanh trượt đang hiện, không từ chỗ nó khi chưa cuộn.
#[test]
fn dragging_works_inside_a_row_scrolled_sideways() {
    let mut h: Volume = start(
        0.0,
        |v| {
            let slider = Slider::new(*v, Msg::Widget).range(0.0, 100.0).step(10.0);
            Element::scroll_row(vec![
                Element::column(vec![]).width(Length::Fixed(100.0)),
                Element::slider(slider).with_key("s"),
            ])
            .width(Length::Fixed(160.0))
            .height(Length::Fixed(64.0))
        },
        |v, new| *v = new,
    );
    let before = inner_spot(&h, 0.5);
    h.send(PlatformEvent::Scroll {
        delta: ScrollDelta::Points { x: -1000.0, y: 0.0 },
        position: at(&h, 10.0, 10.0),
    });
    let p = inner_spot(&h, 0.5);
    assert!(p.x < before.x - 50.0, "đã cuộn: {before:?} {p:?}");
    press_at(&mut h, p);
    let p = inner_spot(&h, 0.8);
    h.hover(p);
    release_at(&mut h, p);
    assert_eq!(log(&h), [50.0, 80.0]);
}

/// Cuộn khuất hẳn thanh trượt đang kéo thì nó mất capture, cuộn về trước khi nhả cũng không kéo tiếp; khuất một phần thì vẫn kéo.
#[test]
fn scrolling_the_slider_out_of_sight_ends_the_drag() {
    for (lines, then) in [(-0.5, &[30.0, 80.0][..]), (-100.0, &[30.0])] {
        let mut h: Volume = start(0.0, |v| in_scroll_view(0.0, *v), |v, new| *v = new);
        let p = inner_spot(&h, 0.3);
        press_at(&mut h, p);
        h.scroll_at(p, lines);
        assert!(inner_spot(&h, 0.3).y < p.y);
        h.scroll_at(p, 100.0);
        assert_eq!(inner_spot(&h, 0.3), p, "đã cuộn về");
        let p = inner_spot(&h, 0.8);
        h.hover(p);
        release_at(&mut h, p);
        assert_eq!(log(&h), then, "cuộn {lines} dòng");
    }
}

/// Lần kéo mất capture không giữ phím lại: phím dùng được ngay, trước khi nút chuột được nhả.
#[test]
fn keys_work_again_as_soon_as_the_drag_has_lost_the_capture() {
    let mut h: Volume = start(0.0, |v| in_scroll_view(0.0, *v), |v, new| *v = new);
    let p = inner_spot(&h, 0.3);
    press_at(&mut h, p);
    h.press("Right");
    assert_eq!(log(&h), [30.0], "đang kéo thì phím bị nuốt");
    h.scroll_at(p, -100.0);
    h.scroll_at(p, 100.0);
    h.press("Right");
    assert_eq!(log(&h), [30.0, 40.0]);
}
