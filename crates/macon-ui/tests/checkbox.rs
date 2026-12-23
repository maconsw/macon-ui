//! Test của `Checkbox` (U-CHECKBOX): layout, vẽ, chuột, phím.

use std::path::PathBuf;

use macon_ui::components::{Element, ElementKind, SurfaceRole};
use macon_ui::engine::display_list::{
    DisplayList, PathPrimitive, Primitive, RectPrimitive, TextPrimitive,
};
use macon_ui::engine::geometry::{Color, Point, Rect, Size};
use macon_ui::engine::graphics::path::{LineCap, LineJoin, PathBuilder, PathStyle, StrokeStyle};
use macon_ui::id::WidgetId;
use macon_ui::layouts::{
    Align, FixedAdvanceMeasure, Insets, LayoutInput, LayoutNode, LayoutTree, layout,
};
use macon_ui::paint::{PaintInput, paint};
use macon_ui::runtime::UiRuntime;
use macon_ui::styles::{WCAG_AA_NON_TEXT, audit_text_contrast, blend_over, contrast_ratio};
use macon_ui::testing::{assert_golden, audit_text_sizes, dump_display_list};
use macon_ui::themes::{ColorRole, Theme};
use macon_ui::widgets::checkbox::{CheckState, Checkbox};

type El = Element<()>;

fn checkbox(label: &str, state: CheckState) -> El {
    El::checkbox(Checkbox::new(label, state, ()))
}

/// Node của `checkbox` trong một cột không kéo giãn con.
fn lay(checkbox: El) -> LayoutNode {
    let root = El::column(vec![checkbox]).align(Align::Start);
    let theme = Theme::light();
    let input = LayoutInput::new(Size::new(300.0, 100.0), 1.0, &theme);
    let mut runtime = UiRuntime::new();
    runtime.reconcile(&root).expect("cây hợp lệ");
    let tree = layout(&root, &input, &mut FixedAdvanceMeasure::new(0.5), &runtime);
    tree.expect("layout").nodes()[1].clone()
}

#[test]
fn check_state_from_bool() {
    assert_eq!(CheckState::from(true), CheckState::Checked);
    assert_eq!(CheckState::from(false), CheckState::Unchecked);
    assert_eq!(CheckState::default(), CheckState::Unchecked);
}

#[test]
fn the_description_reads_back() {
    let c = Checkbox::new("Tự lưu", true, ());
    assert_eq!((c.label(), c.state()), ("Tự lưu", CheckState::Checked));
    let ElementKind::Checkbox(inside) = El::checkbox(c.clone()).kind().clone() else {
        panic!("không phải checkbox");
    };
    assert_eq!(inside, c);
}

/// 10 ký tự, chữ 14, mỗi ký tự 0,5 em: 70 dp, sau chỗ của ô (16 + 8), đệm ngang `spacing.xs` (4) mỗi bên.
#[test]
fn layout_reserves_the_box_before_the_label() {
    let node = lay(checkbox("0123456789", CheckState::Unchecked));
    assert_eq!(node.rect.size, Size::new(102.0, 32.0));
}

#[test]
fn an_empty_label_is_still_32_wide() {
    let node = lay(checkbox("", CheckState::Checked));
    assert_eq!(node.rect.size, Size::new(32.0, 32.0));
}

#[test]
fn explicit_padding_keeps_the_box_slot() {
    let node = lay(checkbox("0123456789", CheckState::Mixed).padding(Insets::all(4.0)));
    assert_eq!(node.rect.size.width, 102.0);
    assert_eq!(node.content.size.width, 94.0);
}

// ---- Vẽ ----

const STATES: [CheckState; 3] = [
    CheckState::Unchecked,
    CheckState::Checked,
    CheckState::Mixed,
];

/// Cây đã layout cùng runtime của nó; `boxes` là id các checkbox theo thứ tự cây.
struct Scene {
    root: El,
    tree: LayoutTree,
    runtime: UiRuntime,
    boxes: Vec<WidgetId>,
    theme: Theme,
    scale: f32,
}

impl Scene {
    fn new(root: El, size: (f32, f32), scale: f32, theme: Theme) -> Self {
        let mut runtime = UiRuntime::new();
        runtime.reconcile(&root).expect("cây hợp lệ");
        let input = LayoutInput::new(Size::new(size.0, size.1), scale, &theme);
        let tree = layout(&root, &input, &mut FixedAdvanceMeasure::new(0.5), &runtime);
        let tree = tree.expect("layout");
        let boxes = tree.nodes().iter().filter(|n| n.tag == "checkbox");
        Self {
            boxes: boxes.map(|n| n.id.clone()).collect(),
            tree,
            root,
            runtime,
            theme,
            scale,
        }
    }

    /// Trạng thái con trỏ của checkbox thứ `i`: 0 thường, 1 hover, 2 nhấn (kèm hover), như chuột thật.
    fn pointer(&mut self, i: usize, state: usize) {
        let widget = self.runtime.state_mut(&self.boxes[i]).expect("checkbox");
        widget.hovered = state >= 1;
        widget.pressed = state == 2;
    }

    fn paint(&self, focused: Option<usize>) -> DisplayList {
        let input = PaintInput::new(&self.theme, self.scale)
            .with_focused(focused.map(|i| &self.boxes[i]))
            .with_window_focused(true);
        paint(&self.root, &self.tree, &self.runtime, &input).expect("vẽ")
    }

    /// So golden sau khi kiểm tương phản (chữ mờ của phần vô hiệu được miễn, WCAG 1.4.3) và cỡ chữ.
    fn golden(&self, name: &str, focused: Option<usize>) {
        let list = self.paint(focused);
        let mut issues = audit_text_contrast(&list, self.theme.colors.background);
        issues.retain(|issue| issue.fg.a >= 1.0);
        assert!(issues.is_empty(), "{name}: {issues:#?}");
        assert!(audit_text_sizes(&list, 12.0).is_empty(), "{name}");
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/golden/checkbox")
            .join(format!("{name}.txt"));
        assert_golden(path, &dump_display_list(&list));
    }
}

/// Ba cột trạng thái, bốn hàng: thường, hover, nhấn, vô hiệu.
fn states_scene(theme: Theme) -> Scene {
    let columns = STATES.map(|state| {
        let cell = |label| checkbox(label, state);
        El::column(vec![
            cell("Thường"),
            cell("Di chuột"),
            cell("Nhấn"),
            cell("Vô hiệu").disabled(true),
        ])
        .gap(8.0)
    });
    let root = El::row(columns.into()).gap(16.0).padding(Insets::all(8.0));
    let mut scene = Scene::new(root, (340.0, 176.0), 1.0, theme);
    for column in 0..3 {
        scene.pointer(column * 4 + 1, 1);
        scene.pointer(column * 4 + 2, 2);
    }
    scene
}

/// Ba trạng thái trên một nền; nhãn cuối rỗng.
fn on_surface(surface: SurfaceRole, scale: f32, theme: Theme) -> Scene {
    let root = El::column(vec![
        checkbox("Chưa chọn", CheckState::Unchecked),
        checkbox("Đã chọn", CheckState::Checked),
        checkbox("Một phần", CheckState::Mixed),
        checkbox("", CheckState::Checked),
    ])
    .surface(surface)
    .gap(3.0)
    .padding(Insets::all(7.0));
    Scene::new(root, (160.0, 151.0), scale, theme)
}

#[test]
fn golden_states() {
    states_scene(Theme::light()).golden("states_light", None);
    states_scene(Theme::dark()).golden("states_dark", None);
}

#[test]
fn golden_focused() {
    on_surface(SurfaceRole::Surface, 1.0, Theme::light()).golden("focused_light", Some(1));
}

#[test]
fn golden_on_strong_surfaces() {
    on_surface(SurfaceRole::Primary, 1.0, Theme::light()).golden("on_primary_light", None);
    on_surface(SurfaceRole::Selection, 1.0, Theme::dark()).golden("on_selection_dark", None);
}

#[test]
fn golden_scale_1_25() {
    on_surface(SurfaceRole::Surface, 1.25, Theme::light()).golden("scale_1_25", Some(2));
}

/// Các path vẽ ra, kể cả trong nhóm clip.
fn paths(list: &DisplayList) -> Vec<PathPrimitive> {
    let mut found = Vec::new();
    for primitive in list.iter() {
        match primitive {
            Primitive::Clip(group) => found.extend(paths(group.content())),
            Primitive::Path(p) => found.push(p.clone()),
            _ => {}
        }
    }
    found
}

/// Các rect và chữ vẽ ra, kể cả trong nhóm clip.
fn drawn(list: &DisplayList) -> (Vec<RectPrimitive>, Vec<TextPrimitive>) {
    let (mut rects, mut texts) = (Vec::new(), Vec::new());
    for primitive in list.iter() {
        match primitive {
            Primitive::Clip(group) => {
                let (r, t) = drawn(group.content());
                rects.extend(r);
                texts.extend(t);
            }
            Primitive::Rect(r) => rects.push(r.clone()),
            Primitive::Text(t) => texts.push(t.clone()),
            _ => {}
        }
    }
    (rects, texts)
}

/// Một checkbox trên nền `surface`, và chỉ các lệnh vẽ của nó (bỏ nền gốc và nền của cột).
fn alone(state: CheckState, surface: SurfaceRole, theme: Theme, pointer: usize) -> Drawn {
    let root = El::column(vec![checkbox("", state)]).surface(surface);
    let mut scene = Scene::new(root, (100.0, 40.0), 1.0, theme);
    scene.pointer(0, pointer);
    let list = scene.paint(None);
    let (mut rects, texts) = drawn(&list);
    let own = rects.split_off(if surface == SurfaceRole::None { 1 } else { 2 });
    let under = rects.last().expect("nền").fill;
    let marks = paths(&list);
    Drawn {
        under,
        own,
        texts,
        marks,
    }
}

struct Drawn {
    under: Color,
    own: Vec<RectPrimitive>,
    texts: Vec<TextPrimitive>,
    marks: Vec<PathPrimitive>,
}

/// Khác nhau về hình, không chỉ về màu (WCAG 1.4.1).
#[test]
fn checked_and_mixed_differ_without_colour() {
    let shape = |state| {
        let drawn = alone(state, SurfaceRole::Surface, Theme::light(), 0);
        let rects: Vec<_> = drawn.own.iter().map(|r| r.rect).collect();
        assert!(drawn.texts.is_empty(), "dấu không phải chữ");
        (rects, drawn.marks.len())
    };
    let square = Rect::new(Point::new(4.0, 8.0), Size::new(16.0, 16.0));
    let bar = Rect::new(Point::new(8.0, 15.0), Size::new(8.0, 2.0));
    assert_eq!(shape(CheckState::Unchecked), (vec![square], 0));
    assert_eq!(shape(CheckState::Checked), (vec![square], 1));
    assert_eq!(shape(CheckState::Mixed), (vec![square, bar], 0));
}

const SCALES: [f32; 7] = [1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 3.0];

/// Ô (rect thứ ba: sau nền gốc và nền cột) và phần còn lại của một checkbox không nhãn ở tỉ lệ `scale`.
fn at_scale(state: CheckState, scale: f32) -> (Rect, Vec<RectPrimitive>, Vec<PathPrimitive>) {
    let root = El::column(vec![checkbox("", state)])
        .surface(SurfaceRole::Surface)
        .padding(Insets::all(7.0));
    let list = Scene::new(root, (100.0, 60.0), scale, Theme::light()).paint(None);
    let (mut rects, _) = drawn(&list);
    let mut own = rects.split_off(2);
    let square = own.remove(0).rect;
    (square, own, paths(&list))
}

/// Dấu `✓` là một nét 2 dp đầu tròn: hai nhánh 45°, hộp bao `3,5..12,5 × 5..11` đối xứng quanh tâm ô 16.
#[test]
fn the_check_mark_is_a_stroke_centred_in_the_box() {
    let mut builder = PathBuilder::new();
    builder
        .move_to(Point::new(3.5, 8.0))
        .line_to(Point::new(6.5, 11.0))
        .line_to(Point::new(12.5, 5.0));
    let expected = builder.finish().expect("path");
    let mut stroke = StrokeStyle::new(2.0).expect("nét");
    stroke.join = LineJoin::Round;
    stroke.cap = LineCap::Round;
    for scale in SCALES {
        let (square, rects, marks) = at_scale(CheckState::Checked, scale);
        assert!(rects.is_empty(), "tỉ lệ {scale}");
        let [mark] = marks.as_slice() else {
            panic!("tỉ lệ {scale}: {marks:?}");
        };
        assert_eq!(mark.path, expected, "tỉ lệ {scale}");
        assert_eq!(mark.style, PathStyle::Stroke(stroke), "tỉ lệ {scale}");
        assert_eq!(mark.color, Theme::light().colors.on_primary);
        let centre = |start: f32, len: f32| start + len / 2.0;
        let dx = mark.offset.x + 8.0 - centre(square.origin.x, square.size.width);
        let dy = mark.offset.y + 8.0 - centre(square.origin.y, square.size.height);
        assert!(
            dx.abs() < 1e-4 && dy.abs() < 1e-4,
            "tỉ lệ {scale}: {dx} {dy}"
        );
    }
}

/// Mesh của engine được giữ theo số nhận dạng của `Path`: dựng path mới mỗi khung là tessellate lại mỗi khung.
#[test]
fn the_check_mark_path_is_built_once() {
    let first = at_scale(CheckState::Checked, 1.0).2.remove(0).path;
    let second = at_scale(CheckState::Checked, 2.0).2.remove(0).path;
    assert_eq!(
        format!("{first:?}"),
        format!("{second:?}"),
        "cùng số nhận dạng"
    );
}

/// Lề trái bằng lề phải và lề trên bằng lề dưới, tính theo pixel vật lý.
#[test]
fn the_mixed_bar_is_centred_on_the_pixel_grid() {
    for scale in SCALES {
        let (square, rects, marks) = at_scale(CheckState::Mixed, scale);
        assert!(marks.is_empty(), "tỉ lệ {scale}");
        let [bar] = rects.as_slice() else {
            panic!("tỉ lệ {scale}: {rects:?}");
        };
        let bar = bar.rect;
        let px = |v: f32| (v * scale).round();
        for (axis, outer, outer_len, inner, inner_len) in [
            (
                "x",
                square.origin.x,
                square.size.width,
                bar.origin.x,
                bar.size.width,
            ),
            (
                "y",
                square.origin.y,
                square.size.height,
                bar.origin.y,
                bar.size.height,
            ),
        ] {
            let before = px(inner) - px(outer);
            let after = px(outer + outer_len) - px(inner + inner_len);
            assert_eq!(
                before, after,
                "tỉ lệ {scale}, trục {axis}: {bar:?} trong {square:?}"
            );
            for edge in [inner, inner + inner_len] {
                let at = edge * scale;
                assert!((at - at.round()).abs() < 1e-3, "tỉ lệ {scale}: {bar:?}");
            }
            assert!(inner_len * scale >= 0.999, "tỉ lệ {scale}: {bar:?}");
        }
    }
}

/// Vòng focus cách ô và nhãn đúng `spacing.xs`, và nhận focus không đổi gì ngoài việc thêm vòng.
#[test]
fn the_focus_ring_keeps_clear_of_the_box_and_the_label() {
    let theme = Theme::light();
    let gap = theme.spacing.xs;
    let width = theme.controls.focus_ring_width;
    for scale in [1.0, 2.0] {
        let root = El::column(vec![checkbox("0123456789", CheckState::Checked)])
            .align(Align::Start)
            .padding(Insets::all(8.0));
        let scene = Scene::new(root, (200.0, 60.0), scale, theme);
        let idle = scene.paint(None);
        let focused = scene.paint(Some(0));
        let body: Vec<_> = focused.iter().take(idle.len()).collect();
        assert_eq!(body, idle.iter().collect::<Vec<_>>(), "không xê dịch");
        assert_eq!(focused.len(), idle.len() + 1);
        let (rects, texts) = drawn(&focused);
        let ring = rects.last().expect("vòng").rect;
        let square = rects[1].rect;
        assert_eq!(square.origin.x - (ring.origin.x + width), gap);
        // Chữ 14, mỗi ký tự 0,5 em (đúng phép đo của `Scene`).
        let label_end = texts[0].origin.x + 70.0;
        assert_eq!(ring.origin.x + ring.size.width - width - label_end, gap);
    }
}

#[test]
fn box_edges_are_on_the_pixel_grid() {
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let scene = on_surface(SurfaceRole::Surface, scale, Theme::light());
        let (rects, _) = drawn(&scene.paint(None));
        // Nền gốc, nền cột, bốn ô, một gạch.
        assert_eq!(rects.len(), 7, "tỉ lệ {scale}");
        for r in rects {
            let (at, size) = (r.rect.origin, r.rect.size);
            for edge in [at.x, at.y, at.x + size.width, at.y + size.height] {
                let px = edge * scale;
                assert!((px - px.round()).abs() < 1e-3, "tỉ lệ {scale}: {r:?}");
            }
            assert!(
                size.width > 0.0 && size.height > 0.0,
                "tỉ lệ {scale}: {r:?}"
            );
        }
    }
}

/// Ranh giới của ô với nền quanh nó, và dấu với ô, đạt 3:1 ở mọi trạng thái con trỏ; viền với phần trong ô đạt 3:1 khi thường và
/// khi hover.
#[test]
fn box_contrast_is_at_least_3_on_every_surface() {
    let surfaces = [
        SurfaceRole::Background,
        SurfaceRole::Surface,
        SurfaceRole::SurfaceVariant,
        SurfaceRole::Primary,
        SurfaceRole::Selection,
    ];
    for theme in [Theme::light(), Theme::dark()] {
        for surface in surfaces {
            for state in STATES {
                for pointer in 0..3 {
                    let what = format!("{:?} {surface:?} {state:?} {pointer}", theme.mode);
                    let Drawn {
                        under, own, marks, ..
                    } = alone(state, surface, theme, pointer);
                    let mut own = own.into_iter();
                    let square = own.next().expect("ô");
                    let layer = (pointer > 0).then(|| own.next().expect("lớp trạng thái").fill);
                    let shown = |color| layer.map_or(color, |layer| blend_over(layer, color));
                    let inside = shown(blend_over(square.fill, under));
                    let check = |a, b, part: &str| {
                        let ratio = contrast_ratio(a, b);
                        assert!(ratio >= WCAG_AA_NON_TEXT, "{what} {part}: {ratio}");
                    };
                    if state == CheckState::Unchecked {
                        let border = shown(square.border.expect("viền").color);
                        check(border, under, "viền với nền");
                        // Đang nhấn, theme tối: 2,84:1. Mép ngoài vẫn đạt nên ranh giới của ô vẫn nhận ra được.
                        if pointer < 2 {
                            check(border, inside, "viền với trong ô");
                        }
                    } else {
                        check(inside, under, "ô với nền");
                        let bar = own.next().map(|bar| bar.fill);
                        let mark = bar.or(marks.first().map(|m| m.color)).expect("dấu");
                        check(mark, inside, "dấu với ô");
                    }
                }
            }
        }
    }
}

#[test]
fn a_disabled_checkbox_has_no_state_layer() {
    for state in STATES {
        let root = El::column(vec![checkbox("x", state).disabled(true)]);
        let mut scene = Scene::new(root, (100.0, 40.0), 1.0, Theme::light());
        let idle = scene.paint(None);
        scene.pointer(0, 2);
        assert_eq!(scene.paint(None), idle, "{state:?}");
        let (rects, texts) = drawn(&idle);
        assert!(rects.len() > 1 && !texts.is_empty(), "{state:?}");
        assert!(rects[1..].iter().all(|r| r.fill.a < 1.0), "{state:?}");
        assert!(texts.iter().all(|t| t.color.a < 1.0), "{state:?}");
        assert!(paths(&idle).iter().all(|p| p.color.a < 1.0), "{state:?}");
    }
}

#[test]
fn an_empty_label_draws_no_text() {
    let drawn = alone(CheckState::Unchecked, SurfaceRole::None, Theme::light(), 0);
    assert_eq!((drawn.own.len(), drawn.texts.len()), (1, 0));
}

/// Nhãn bắt đầu sau chỗ của ô và theo `.color(..)` của app.
#[test]
fn the_label_follows_the_box_and_the_app_colour() {
    let label = checkbox("Nhãn", CheckState::Unchecked).color(ColorRole::Error);
    let root = El::column(vec![label.padding(Insets::all(4.0))]);
    let scene = Scene::new(root, (100.0, 60.0), 1.0, Theme::light());
    let (_, texts) = drawn(&scene.paint(None));
    assert_eq!(texts.len(), 1);
    assert_eq!(texts[0].origin.x, 28.0); // đệm của app (4) + chỗ của ô (24)
    assert_eq!(texts[0].color, scene.theme.colors.error);
}
