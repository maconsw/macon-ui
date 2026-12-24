//! Test của `RadioGroup` (U-FORMS): layout, vẽ, chuột, và phím theo mẫu radio group của WAI-ARIA.

mod controls;

use controls::{
    App, El, Msg, SCALES, SURFACES, Scene, alone, area, assert_on_grid, assert_targets, at, button,
    check_contrast, drawn, focus, id, key, lay, start,
};
use macon_ui::components::{Element, ElementKind, SurfaceRole};
use macon_ui::engine::geometry::{Point, Size};
use macon_ui::engine::input::{ButtonState, CursorIcon, NamedKey};
use macon_ui::id::WidgetId;
use macon_ui::layouts::{Insets, Length};
use macon_ui::styles::blend_over;
use macon_ui::testing::Harness;
use macon_ui::themes::Theme;
use macon_ui::widgets::radio::{Radio as RadioOption, RadioGroup, RadioSpec};

fn group(labels: &[&str], selected: Option<usize>) -> El {
    El::radio_group(RadioGroup::new(labels.iter().copied(), selected, |_| ()))
}

#[test]
fn the_description_reads_back() {
    let g = RadioGroup::new(["A", "B"], Some(1), |_| ());
    assert_eq!(
        (g.options(), g.selected()),
        (&["A", "B"].map(String::from)[..], Some(1))
    );
    let out_of_range = RadioGroup::new(["A", "B"], Some(2), |_| ());
    assert_eq!(
        out_of_range.selected(),
        None,
        "chỉ số ngoài dãy là chưa chọn"
    );
    let element = El::radio_group(g);
    assert_eq!(element.tag(), "radio_group");
    assert!(matches!(element.kind(), ElementKind::RadioGroup(_)));
    let tags: Vec<_> = element.children().iter().map(|c| c.tag()).collect();
    assert_eq!(tags, ["radio", "radio"]);
}

/// Kiểu trong `ElementKind` công khai gọi tên được từ `widgets::radio`.
#[test]
fn the_kind_data_can_be_named() {
    fn spec(element: &El) -> Option<&RadioSpec<()>> {
        match element.kind() {
            ElementKind::RadioGroup(spec) => Some(spec),
            _ => None,
        }
    }
    fn option(element: &El) -> Option<&RadioOption> {
        match element.kind() {
            ElementKind::Radio(option) => Some(option),
            _ => None,
        }
    }
    let element = group(&["A", "B"], Some(1));
    assert!(spec(&element).is_some());
    let [a, b] = [0, 1].map(|i| option(&element.children()[i]).expect("mục"));
    assert_ne!(a, b);
}

/// Rộng bằng mục dài nhất: 70 dp chữ, ô 16, khoảng cách 8, đệm 4 mỗi bên; mỗi mục cao 32.
#[test]
fn layout_stacks_the_options() {
    let node = lay(group(&["a", "0123456789", ""], None));
    assert_eq!(node.rect.size, Size::new(102.0, 96.0));
    assert_eq!(lay(group(&[], None)).rect.size, Size::new(0.0, 0.0));
}

/// Mục đã chọn có thêm một chấm ở giữa (khác về hình, WCAG 1.4.1), lề bằng nhau trên lưới pixel.
#[test]
fn the_selected_option_has_a_centred_dot() {
    for scale in SCALES {
        let root = El::column(vec![group(&["", ""], Some(1))]).padding(Insets::all(7.0));
        let list = Scene::new(root, (100.0, 90.0), scale, Theme::light()).paint(None);
        let (rects, _) = drawn(&list);
        assert_eq!(rects.len(), 4, "nền, hai ô, một chấm");
        for r in &rects {
            assert_on_grid(r.rect, scale);
        }
        let (ring, dot) = (rects[2].rect, rects[3].rect);
        let round = |i: usize| rects[i].corner_radius - rects[i].rect.size.height / 2.0;
        assert!(round(1).abs() < 1e-3 && round(2).abs() < 1e-3, "ô tròn");
        let left = dot.origin.x - ring.origin.x;
        let right = ring.size.width - dot.size.width - left;
        let above = dot.origin.y - ring.origin.y;
        let below = ring.size.height - dot.size.height - above;
        assert!(left > 0.0, "tỉ lệ {scale}");
        assert!((left - right).abs() < 1e-3, "tỉ lệ {scale}: {left} {right}");
        assert!(
            (above - below).abs() < 1e-3,
            "tỉ lệ {scale}: {above} {below}"
        );
    }
}

#[test]
fn contrast_is_at_least_3_on_every_surface() {
    for theme in [Theme::light(), Theme::dark()] {
        for surface in SURFACES {
            for selected in [None, Some(0)] {
                for pointer in 0..3 {
                    let what = format!("{:?} {surface:?} {selected:?} {pointer}", theme.mode);
                    let (under, own) =
                        alone(group(&[""], selected), "radio", surface, theme, pointer);
                    let shown = |color| match pointer {
                        0 => color,
                        _ => blend_over(own[1].fill, color),
                    };
                    if selected.is_some() {
                        let inside = shown(own[0].fill);
                        check_contrast(inside, under, &what);
                        check_contrast(own[own.len() - 1].fill, inside, &what);
                    } else {
                        check_contrast(shown(own[0].border.expect("viền").color), under, &what);
                    }
                }
            }
        }
    }
}

fn states(surface: SurfaceRole, scale: f32, theme: Theme) -> Scene {
    let labels = ["Thường", "Di chuột", "Nhấn"];
    let columns = [None, Some(1)].map(|selected| {
        El::column(vec![
            group(&labels, selected),
            group(&["Vô hiệu", "Đã chọn"], Some(1)).disabled(true),
        ])
        .gap(8.0)
    });
    let root = El::row(columns.into())
        .surface(surface)
        .gap(16.0)
        .padding(Insets::all(8.0));
    let mut scene = Scene::new(root, (260.0, 184.0), scale, theme);
    for column in 0..2 {
        scene.pointer("radio", column * 5 + 1, 1);
        scene.pointer("radio", column * 5 + 2, 2);
    }
    scene
}

/// Vòng focus quanh mục đã chọn; chưa chọn gì thì quanh mục đầu.
#[test]
fn golden_states() {
    let surface = SurfaceRole::Surface;
    let light = states(surface, 1.0, Theme::light());
    let groups = light.ids("radio_group");
    light.golden("radio/states_light", Some(&groups[2]));
    light.golden("radio/focused_unselected_light", Some(&groups[0]));
    states(surface, 1.0, Theme::dark()).golden("radio/states_dark", None);
    states(surface, 1.25, Theme::light()).golden("radio/scale_1_25", None);
    states(SurfaceRole::Primary, 1.0, Theme::light()).golden("radio/on_primary_light", None);
    states(SurfaceRole::Selection, 1.0, Theme::dark()).golden("radio/on_selection_dark", None);
}

#[test]
fn disabling_the_group_disables_every_option() {
    let root = El::column(vec![group(&["x", "y"], Some(0)).disabled(true)]);
    let mut scene = Scene::new(root, (100.0, 80.0), 1.0, Theme::light());
    let idle = scene.paint(None);
    scene.pointer("radio", 1, 2);
    assert_eq!(scene.paint(None), idle, "không có lớp trạng thái");
    let (rects, texts) = drawn(&idle);
    assert!(rects[1..].iter().all(|r| r.fill.a < 1.0));
    assert!(texts.iter().all(|t| t.color.a < 1.0));
}

// ---- Input ----

type Radio = Harness<App<Option<usize>, usize>>;

/// Ba mục, cao 32 mỗi mục.
fn app(selected: Option<usize>) -> Radio {
    start(
        selected,
        |selected| {
            Element::radio_group(RadioGroup::new(
                ["Nhỏ", "Vừa", "Lớn"],
                *selected,
                Msg::Widget,
            ))
        },
        |selected, i| *selected = Some(i),
    )
}

fn log(h: &Radio) -> &[usize] {
    &h.app().log
}

/// Giữa mục `i`.
fn option(h: &Radio, i: usize) -> Point {
    at(h, 12.0, 32.0 * i as f32 + 16.0)
}

#[test]
fn clicking_an_option_selects_it_once() {
    let mut h = app(None);
    let second = option(&h, 1);
    h.hover(second);
    assert_eq!(h.host().cursor(), CursorIcon::Pointer);
    h.send(button(ButtonState::Pressed, second));
    assert!(log(&h).is_empty(), "chỉ phát lúc nhả");
    assert_eq!(
        h.focused(),
        Some(id("box")),
        "nhóm nhận focus, không phải mục"
    );
    h.send(button(ButtonState::Released, second));
    assert_eq!((log(&h), h.app().value), (&[1][..], Some(1)));
    h.click_at(second);
    assert_eq!(log(&h), [1], "nhấp mục đã chọn không phát gì");
    let third = option(&h, 2);
    h.click_at(third);
    assert_eq!(log(&h), [1, 2]);
}

/// Nhấn mục này rồi nhả trên mục khác không chọn mục nào.
#[test]
fn releasing_on_another_option_selects_nothing() {
    let mut h = app(None);
    let (first, second) = (option(&h, 0), option(&h, 1));
    h.send(button(ButtonState::Pressed, first)).hover(second);
    h.send(button(ButtonState::Released, second));
    assert!(log(&h).is_empty());
}

/// Cả nhóm là **một** điểm dừng của Tab.
#[test]
fn the_group_is_one_tab_stop() {
    let mut h = app(Some(1));
    for key in ["before", "box", "after"] {
        h.press("Tab");
        assert_eq!(h.focused(), Some(id(key)));
    }
    h.press("Shift+Tab");
    assert_eq!(h.focused(), Some(id("box")));
    assert!(log(&h).is_empty(), "Tab không đổi lựa chọn");
}

#[test]
fn arrows_move_and_select_and_wrap() {
    let mut h = app(Some(0));
    focus(&mut h);
    h.press("Down").press("Right");
    assert_eq!(log(&h), [1, 2]);
    h.press("Down");
    assert_eq!(log(&h), [1, 2, 0], "quay vòng về đầu");
    h.press("Up").press("Left");
    assert_eq!(log(&h), [1, 2, 0, 2, 1], "quay vòng về cuối");
    assert_eq!(h.focused(), Some(id("box")));
}

/// Chưa chọn gì: focus ở mục đầu, nên mũi tên đi từ đó, và Space chọn chính nó.
#[test]
fn without_a_selection_the_first_option_is_current() {
    let mut h = app(None);
    focus(&mut h);
    h.press("Space");
    assert_eq!(log(&h), [0]);
    h.press("Space");
    assert_eq!(log(&h), [0], "đã chọn rồi thì thôi");
    let mut h = app(None);
    focus(&mut h);
    h.press("Down");
    assert_eq!(log(&h), [1]);
    let mut h = app(None);
    focus(&mut h);
    h.press("Up");
    assert_eq!(log(&h), [2]);
}

#[test]
fn holding_an_arrow_keeps_moving_and_holding_space_does_not() {
    let mut h = app(Some(0));
    focus(&mut h);
    h.send(key(NamedKey::ArrowDown, false));
    h.send(key(NamedKey::ArrowDown, true));
    h.send(key(NamedKey::ArrowDown, true));
    assert_eq!(log(&h), [1, 2, 0]);
    let mut h = app(None);
    focus(&mut h);
    h.send(key(NamedKey::Space, false));
    h.send(key(NamedKey::Space, true));
    assert_eq!(log(&h), [0]);
}

#[test]
fn other_keys_do_nothing() {
    let mut h = app(Some(0));
    focus(&mut h);
    h.press("Ctrl+Down").press("Alt+Right").press("Ctrl+Space");
    h.key(NamedKey::Enter)
        .key(NamedKey::Home)
        .key(NamedKey::End);
    h.type_text("a");
    assert_eq!((log(&h).len(), h.app().leaked), (0, 0));
    assert_eq!(h.focused(), Some(id("box")));
}

#[test]
fn a_single_selected_option_never_repeats_itself() {
    let mut h: Radio = start(
        Some(0),
        |selected| Element::radio_group(RadioGroup::new(["Một"], *selected, Msg::Widget)),
        |selected, i| *selected = Some(i),
    );
    focus(&mut h);
    h.press("Down").press("Up").press("Space");
    assert!(log(&h).is_empty());
}

#[test]
fn an_empty_group_is_not_a_tab_stop() {
    let mut h: Radio = start(
        None,
        |selected| Element::radio_group(RadioGroup::new([""; 0], *selected, Msg::Widget)),
        |selected, i| *selected = Some(i),
    );
    h.press("Tab").press("Tab");
    assert_eq!(h.focused(), Some(id("after")));
}

#[test]
fn a_disabled_group_takes_nothing() {
    let mut h = app(None);
    h.post([Msg::Disable]);
    let second = option(&h, 1);
    h.click_at(second);
    assert_eq!((log(&h).len(), h.focused()), (0, None));
    h.press("Tab").press("Tab");
    assert_eq!(h.focused(), Some(id("after")));
}

#[test]
fn a_group_under_a_modal_takes_nothing() {
    let mut h = app(None);
    focus(&mut h);
    h.post([Msg::OpenModal]).press("Down").press("Space");
    let second = option(&h, 1);
    h.click_at(second);
    assert!(log(&h).is_empty());
}

#[test]
fn audit_targets_passes_for_every_option() {
    let h = app(None);
    assert_eq!(area(&h).size.height, 96.0);
    let ids = h.interactive_ids();
    assert_eq!(ids.len(), 2 + 1 + 3, "hai nút, nhóm, ba mục");
    assert_targets(&h);
}

/// Đổi lựa chọn: ba node vẽ lại (nhóm vì vòng focus, mục cũ, mục mới), không layout.
#[test]
fn selecting_repaints_only_paint_bits() {
    let mut h = app(Some(0));
    focus(&mut h);
    h.send(key(NamedKey::ArrowDown, false));
    let bits = h.ui_app().frame_stats().bit_counts;
    assert_eq!((bits.layout, bits.structure, bits.paint), (0, 0, 3));
}

/// Trong vùng cuộn, mũi tên đưa mục vừa chọn vào vùng nhìn.
#[test]
fn arrows_scroll_the_new_option_into_view() {
    let mut h: Radio = start(
        Some(0),
        |selected| {
            let labels = (0..10).map(|i| format!("Mục {i}"));
            let group = Element::radio_group(RadioGroup::new(labels, *selected, Msg::Widget));
            Element::scroll_view(vec![group.with_key("group")])
                .width(Length::Fixed(120.0))
                .height(Length::Fixed(100.0))
        },
        |selected, i| *selected = Some(i),
    );
    h.press("Tab").press("Tab");
    assert_eq!(
        h.focused(),
        Some(WidgetId::from_keys(["form", "box", "group"]))
    );
    for expected in [1, 2, 3, 4, 5, 4, 3, 2, 1, 0, 9] {
        let down = expected > h.app().value.expect("đã chọn") && expected != 9;
        h.press(if down { "Down" } else { "Up" });
        assert_eq!(h.app().value, Some(expected));
        let view = area(&h);
        let nodes = h.layout().nodes().iter().filter(|n| n.tag == "radio");
        let rect = nodes.map(|n| n.rect).nth(expected).expect("mục");
        assert!(rect.origin.y >= view.origin.y, "{expected}: {rect:?}");
        let bottom = rect.origin.y + rect.size.height;
        assert!(
            bottom <= view.origin.y + view.size.height,
            "{expected}: {rect:?}"
        );
    }
}

fn click_before_redraw(h: &mut Radio, p: Point) {
    h.send_before_redraw(button(ButtonState::Pressed, p));
    h.send_before_redraw(button(ButtonState::Released, p));
}

/// Hai cú nhấp trước khung kế: quay về mục cũ không bị mất, nhấp lại mục vừa chọn không phát lại.
#[test]
fn clicks_before_the_next_view_start_from_the_sent_option() {
    let mut h = app(Some(0));
    let (first, second) = (option(&h, 0), option(&h, 1));
    click_before_redraw(&mut h, second);
    click_before_redraw(&mut h, second);
    assert_eq!(log(&h), [1]);
    click_before_redraw(&mut h, first);
    assert_eq!(log(&h), [1, 0]);
    h.render();
    assert_eq!(h.app().value, Some(0));
}

/// Mũi tên trước khung kế cộng dồn, kể cả lần lặp và khi đổi chiều.
#[test]
fn arrows_before_the_next_view_add_up() {
    let mut h = app(Some(0));
    focus(&mut h);
    h.send_before_redraw(key(NamedKey::ArrowDown, false));
    h.send_before_redraw(key(NamedKey::ArrowDown, true));
    assert_eq!(log(&h), [1, 2]);
    h.send_before_redraw(key(NamedKey::ArrowUp, false));
    h.send_before_redraw(key(NamedKey::ArrowUp, true));
    assert_eq!(log(&h), [1, 2, 1, 0]);
}

/// App từ chối: lần `view` kế trả mục cũ, và từ đó mọi thao tác lại tính từ mục của app.
#[test]
fn a_rejected_option_is_forgotten_at_the_next_view() {
    let mut h: Radio = start(
        Some(0),
        |selected| Element::radio_group(RadioGroup::new(["A", "B", "C"], *selected, Msg::Widget)),
        |_, _| {},
    );
    let (first, second) = (option(&h, 0), option(&h, 1));
    h.click_at(second);
    h.click_at(second);
    assert_eq!(log(&h), [1, 1]);
    h.click_at(first);
    assert_eq!(log(&h), [1, 1], "mục của app");
    h.press("Down");
    assert_eq!(log(&h), [1, 1, 1]);
}
