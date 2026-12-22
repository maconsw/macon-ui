//! Test của phần vẽ Panel/Label/Button (U4): golden `DisplayList`, audit tương phản và cỡ chữ, độ sâu clip,
//! vòng focus, trạng thái, fuzz xác định. Chạy thuần CPU, không font, không GPU.
//!
//! Golden nằm ở `tests/golden/paint/`; ghi lại bằng `MACON_UI_UPDATE_GOLDEN=1`. Layout trong test là `layout()` thật của U3
//! (đo giả 0,5 em/ký tự), nên hình học golden theo đúng U3 và đo chữ theo vai trò.

use std::path::PathBuf;

use macon_ui::components::{
    BorderRole, Element, ElementKind, StyleProps, SurfaceRole, TextRole, Tone,
};
use macon_ui::engine::display_list::{
    ClipGroup, ClipShape, DisplayList, Primitive, RectPrimitive, TextPrimitive,
};
use macon_ui::engine::geometry::{Color, Point, Rect, Size};
use macon_ui::engine::text::{FontFamily, Span, TextStyle};
use macon_ui::id::{Key, WidgetId};
use macon_ui::layouts::{
    FixedAdvanceMeasure, Insets, LayoutInput, LayoutTree, Length, TextMeasure, layout,
};
use macon_ui::paint::{PaintInput, paint};
use macon_ui::runtime::{UiRuntime, resolve_ids};
use macon_ui::styles::audit_text_contrast;
use macon_ui::testing::{assert_golden, audit_text_sizes, dump_display_list};
use macon_ui::themes::{ColorRole, Theme};
use macon_ui::widgets::list::ListHeader;
use macon_ui::widgets::virtual_list::{RowHeight, VirtualList, VirtualRow};

type El = Element<()>;

// ---------------------------------------------------------------------------------------------
// Hạ tầng test
// ---------------------------------------------------------------------------------------------

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::new(Point::new(x, y), Size::new(w, h))
}

fn golden_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/paint")
        .join(format!("{name}.txt"))
}

/// Một cảnh: cây, layout (`layout()` thật, đo giả 0,5 em/ký tự), runtime và id theo thứ tự duyệt trước.
struct Scene {
    root: El,
    tree: LayoutTree,
    runtime: UiRuntime,
    ids: Vec<WidgetId>,
    theme: Theme,
    scale: f32,
}

impl Scene {
    fn new(root: El, viewport: (f32, f32), scale: f32, theme: Theme) -> Self {
        let mut runtime = UiRuntime::new();
        runtime.reconcile(&root).expect("reconcile");
        let tree = layout(
            &root,
            &LayoutInput::new(Size::new(viewport.0, viewport.1), scale, &theme),
            &mut FixedAdvanceMeasure::new(0.5),
            &runtime,
        )
        .expect("layout");
        let ids = resolve_ids(&root)
            .expect("ids")
            .into_iter()
            .map(|w| w.id)
            .collect();
        Self {
            root,
            tree,
            runtime,
            ids,
            theme,
            scale,
        }
    }

    fn light(root: El, viewport: (f32, f32)) -> Self {
        Self::new(root, viewport, 1.0, Theme::light())
    }

    fn hover(&mut self, index: usize) {
        self.runtime.state_mut(&self.ids[index]).unwrap().hovered = true;
    }

    fn press(&mut self, index: usize) {
        self.runtime.state_mut(&self.ids[index]).unwrap().pressed = true;
    }

    fn paint_with(&self, focused: Option<usize>, window_focused: bool) -> DisplayList {
        let input = PaintInput::new(&self.theme, self.scale)
            .with_focused(focused.map(|i| &self.ids[i]))
            .with_window_focused(window_focused);
        paint(&self.root, &self.tree, &self.runtime, &input).expect("paint")
    }

    fn paint(&self) -> DisplayList {
        self.paint_with(None, true)
    }
}

fn clip_depth(list: &DisplayList) -> usize {
    list.iter()
        .map(|p| match p {
            Primitive::Clip(group) => 1 + clip_depth(group.content()),
            _ => 0,
        })
        .max()
        .unwrap_or(0)
}

fn flatten(list: &DisplayList, out: &mut Vec<Primitive>) {
    for p in list.iter() {
        match p {
            Primitive::Clip(group) => flatten(group.content(), out),
            other => out.push(other.clone()),
        }
    }
}

fn flat(list: &DisplayList) -> Vec<Primitive> {
    let mut out = Vec::new();
    flatten(list, &mut out);
    out
}

fn rects(list: &DisplayList) -> Vec<RectPrimitive> {
    flat(list)
        .into_iter()
        .filter_map(|p| match p {
            Primitive::Rect(r) => Some(r),
            _ => None,
        })
        .collect()
}

fn texts(list: &DisplayList) -> Vec<TextPrimitive> {
    flat(list)
        .into_iter()
        .filter_map(|p| match p {
            Primitive::Text(t) => Some(t),
            _ => None,
        })
        .collect()
}

/// Tên loại của các primitive cấp trên cùng.
fn top_kinds(list: &DisplayList) -> Vec<&'static str> {
    list.iter()
        .map(|p| match p {
            Primitive::Rect(_) => "rect",
            Primitive::Text(_) => "text",
            Primitive::Clip(_) => "clip",
            _ => "other",
        })
        .collect()
}

/// Tương phản chữ và cỡ chữ đạt chuẩn (0 lỗi).
fn assert_clean(list: &DisplayList, theme: &Theme, what: &str) {
    let issues = audit_text_contrast(list, theme.colors.background);
    assert!(
        issues.is_empty(),
        "{what}: {} lỗi tương phản: {issues:#?}",
        issues.len()
    );
    let small = audit_text_sizes(list, 12.0);
    assert!(small.is_empty(), "{what}: chữ nhỏ hơn 12 dp: {small:#?}");
}

/// Mọi số của lệnh vẽ đều hữu hạn và màu nằm trong [0, 1].
fn assert_finite(list: &DisplayList) {
    let ok_color = |c: Color| [c.r, c.g, c.b, c.a].iter().all(|v| (0.0..=1.0).contains(v));
    let ok_rect = |r: Rect| {
        [r.origin.x, r.origin.y, r.size.width, r.size.height]
            .iter()
            .all(|v| v.is_finite())
    };
    for p in flat(list) {
        match p {
            Primitive::Rect(r) => {
                assert!(ok_rect(r.rect) && ok_color(r.fill), "{r:?}");
                assert!(
                    r.corner_radius.is_finite() && r.corner_radius >= 0.0,
                    "{r:?}"
                );
            }
            Primitive::Text(t) => {
                assert!(
                    t.origin.x.is_finite() && t.origin.y.is_finite() && ok_color(t.color),
                    "{t:?}"
                );
            }
            _ => {}
        }
    }
}

fn button(label: &str, tone: Tone) -> El {
    El::button(label, ())
        .tone(tone)
        .padding(Insets::symmetric(12.0, 6.0))
        .height(Length::Fixed(32.0))
}

const TONES: [Tone; 4] = [Tone::Secondary, Tone::Primary, Tone::Danger, Tone::Ghost];

// ---------------------------------------------------------------------------------------------
// Golden
// ---------------------------------------------------------------------------------------------

fn panel_label_tree() -> El {
    El::column(vec![
        El::label("Bảng điều khiển")
            .text_role(TextRole::Title)
            .height(Length::Fixed(28.0)),
        El::panel(vec![
            El::label("Nội dung chính của panel"),
            El::label("Chú thích phụ")
                .text_role(TextRole::Caption)
                .color(ColorRole::TextSecondary),
            El::panel(vec![El::label("Nhãn trên nền primary")])
                .surface(SurfaceRole::Primary)
                .border(BorderRole::Outline)
                .padding(Insets::all(8.0)),
            El::label("Vùng chọn")
                .surface(SurfaceRole::Selection)
                .padding(Insets::symmetric(4.0, 2.0)),
            El::label("mono 0123").text_role(TextRole::Mono),
        ])
        .padding(Insets::all(12.0))
        .gap(8.0)
        .border(BorderRole::Decorative)
        .width(Length::Fill(1.0)),
        El::label("Chữ trên nền cửa sổ"),
    ])
    .padding(Insets::all(16.0))
    .gap(8.0)
}

#[test]
fn golden_panel_label_light() {
    let scene = Scene::light(panel_label_tree(), (360.0, 300.0));
    let list = scene.paint();
    assert_clean(&list, &scene.theme, "panel_label_light");
    assert_golden(golden_path("panel_label_light"), &dump_display_list(&list));
}

#[test]
fn golden_panel_label_dark() {
    let scene = Scene::new(panel_label_tree(), (360.0, 300.0), 1.0, Theme::dark());
    let list = scene.paint();
    assert_clean(&list, &scene.theme, "panel_label_dark");
    assert_golden(golden_path("panel_label_dark"), &dump_display_list(&list));
}

/// Mỗi sắc thái một khung: thường, hover, nhấn, focus.
fn button_states_dump(theme_of: fn() -> Theme, what: &str) -> String {
    let mut dump = String::new();
    for tone in TONES {
        let root = El::column(vec![
            button("Bình thường", tone),
            button("Di chuột", tone),
            button("Đang nhấn", tone),
            button("Có focus", tone),
        ])
        .padding(Insets::all(8.0))
        .gap(8.0);
        let mut scene = Scene::new(root, (200.0, 200.0), 1.0, theme_of());
        // Chỉ số duyệt trước: 0 là cột, 1..=4 là bốn nút.
        scene.hover(2);
        scene.press(3);
        let list = scene.paint_with(Some(4), true);
        assert_clean(&list, &scene.theme, &format!("{what} {tone:?}"));
        dump.push_str(&format!("# tone={tone:?}\n{}", dump_display_list(&list)));
    }
    dump
}

#[test]
fn golden_button_states_light() {
    let dump = button_states_dump(Theme::light, "button_states_light");
    assert_golden(golden_path("button_states_light"), &dump);
}

#[test]
fn golden_button_states_dark() {
    let dump = button_states_dump(Theme::dark, "button_states_dark");
    assert_golden(golden_path("button_states_dark"), &dump);
}

/// Nút vô hiệu mờ đi (α 0,38) nên không đạt 4,5:1 theo thiết kế (WCAG 1.4.3 miễn điều khiển vô hiệu): golden
/// riêng, và chỉ chữ của chính các nút vô hiệu được phép bị audit báo.
fn button_disabled_dump(theme_of: fn() -> Theme, what: &str) -> String {
    let mut dump = String::new();
    for tone in TONES {
        let root = El::column(vec![
            button("Vô hiệu", tone).disabled(true),
            button("Vô hiệu hover", tone).disabled(true),
        ])
        .padding(Insets::all(8.0))
        .gap(8.0);
        let mut scene = Scene::new(root, (200.0, 120.0), 1.0, theme_of());
        scene.hover(2);
        let list = scene.paint();
        let issues = audit_text_contrast(&list, scene.theme.colors.background);
        assert!(
            issues.iter().all(|i| i.text.starts_with("Vô hiệu")),
            "{what} {tone:?}: lỗi ngoài nút vô hiệu: {issues:#?}"
        );
        assert!(audit_text_sizes(&list, 12.0).is_empty());
        dump.push_str(&format!("# tone={tone:?}\n{}", dump_display_list(&list)));
    }
    dump
}

#[test]
fn golden_button_disabled_light() {
    let dump = button_disabled_dump(Theme::light, "button_disabled_light");
    assert_golden(golden_path("button_disabled_light"), &dump);
}

#[test]
fn golden_button_disabled_dark() {
    let dump = button_disabled_dump(Theme::dark, "button_disabled_dark");
    assert_golden(golden_path("button_disabled_dark"), &dump);
}

#[test]
fn golden_wrap_label() {
    let sentence = "Một đoạn văn bản khá dài cần được xuống dòng theo bề rộng của nhãn";
    let root = El::column(vec![
        El::panel(vec![
            El::label(sentence)
                .wrap(true)
                .width(Length::Fixed(160.0))
                .height(Length::Fixed(60.0)),
            El::label(sentence).width(Length::Fixed(160.0)),
        ])
        .padding(Insets::all(8.0))
        .gap(8.0),
    ])
    .padding(Insets::all(8.0));
    let scene = Scene::light(root, (260.0, 200.0));
    let list = scene.paint();
    assert_clean(&list, &scene.theme, "wrap_label");
    let t = texts(&list);
    assert_eq!(t[0].style.max_width, Some(160.0));
    assert_eq!(t[1].style.max_width, None);
    assert_golden(golden_path("wrap_label"), &dump_display_list(&list));
}

/// macon-ui#68: số dòng mà `max_width` của chữ đã vẽ tạo ra phải đúng bằng số dòng layout đã chừa chỗ, dù
/// cạnh vùng nội dung bị snap vào pixel làm bề rộng hẹp đi hay rộng ra.
#[test]
fn wrap_label_paints_the_lines_layout_reserved_after_pixel_snap() {
    let measure = |text: &str, style: &TextStyle| {
        TextMeasure::measure(&mut FixedAdvanceMeasure::new(0.5), text, style)
    };
    let text = "aaaa bbbb";
    let style = Theme::light().typography.style_for(TextRole::default());
    let natural = measure(text, &style).width;
    let mut narrowed = 0;
    let mut widened = 0;
    // Vừa khít (một dòng) và hẹp hơn một chút (hai dòng), ở nhiều scale và vị trí lẻ.
    for width in [natural, natural - 0.2] {
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
            for step in 0..40 {
                let left = step as f32 * 0.1;
                let root = El::column(vec![El::label(text).wrap(true).width(Length::Fixed(width))])
                    .padding(Insets::symmetric(left, 0.0));
                let scene = Scene::new(root, (200.0, 200.0), scale, Theme::light());
                let content = scene.tree.nodes()[1].content;
                narrowed += usize::from(content.size.width < width - 1.0e-3);
                widened += usize::from(content.size.width > width + 1.0e-3);
                let painted = texts(&scene.paint());
                let lines = measure(text, &painted[0].style).height;
                let max_width = if width < natural { Some(width) } else { None };
                let mut reserved = style;
                reserved.max_width = max_width;
                assert_eq!(
                    lines,
                    measure(text, &reserved).height,
                    "width {width}, scale {scale}, left {left}: max_width {:?}, content {}",
                    painted[0].style.max_width,
                    content.size.width
                );
            }
        }
    }
    assert!(narrowed > 0 && widened > 0, "{narrowed} {widened}");
}

/// Rect của hàng danh sách ảo là cả bề rộng danh sách, không theo bề rộng lượt 2 của con. Nhãn `wrap` làm hàng
/// (dựng tay rồi gọi `layout`) phải dàn chữ theo bề rộng hàng: hẹp hơn thì chữ RTL mất căn phải (engine neo theo
/// mép phải của `max_width`), còn `padding`/`width` của hàng làm chữ ngắt thêm dòng trong hàng cao cố định.
#[test]
fn wrap_label_row_of_a_virtual_list_wraps_at_the_row_width() {
    let rows = [
        El::label("aaaa bbbb"),
        El::label("שלום עולם"),
        El::label("aaaa bbbb").padding(Insets::symmetric(70.0, 0.0)),
        El::label("aaaa bbbb").width(Length::Fixed(30.0)),
        El::label("aaaa bbbb").max_size(Size::new(30.0, 100.0)),
    ];
    let count = rows.len();
    let list = VirtualList::new(
        count,
        RowHeight::Fixed(28.0),
        |i| Key::new(format!("{i}")),
        |i| VirtualRow::Header(ListHeader::new(format!("{i}"), "x")),
    );
    let list = rows.into_iter().fold(El::virtual_list(list), |list, row| {
        list.with_child(row.wrap(true))
    });
    let root = El::column(vec![list]).padding(Insets::symmetric(8.0, 0.0));
    let scene = Scene::light(root, (200.0, 300.0));
    let painted = texts(&scene.paint());
    assert_eq!(painted.len(), count);
    let list_width = scene.tree.nodes()[1].content.size.width;
    for (i, text) in painted.iter().enumerate() {
        assert_eq!(text.style.max_width, Some(list_width), "row {i}");
    }
}

fn nested_scroll_tree() -> El {
    let inner = El::scroll_view(
        (1..=6)
            .map(|i| El::label(format!("B{i}")))
            .collect::<Vec<_>>(),
    )
    .surface(SurfaceRole::SurfaceVariant)
    .width(Length::Fixed(160.0))
    .height(Length::Fixed(40.0));
    El::column(vec![
        El::label("Trước"),
        El::scroll_view(vec![
            El::label("A1"),
            El::label("A2"),
            inner,
            El::label("A3"),
            El::label("A4"),
        ])
        .surface(SurfaceRole::Surface)
        .width(Length::Fixed(200.0))
        .height(Length::Fixed(70.0)),
        El::label("Sau"),
    ])
    .padding(Insets::all(8.0))
}

#[test]
fn golden_clip_flat_nested_scroll() {
    let scene = Scene::light(nested_scroll_tree(), (300.0, 200.0));
    let list = scene.paint();
    assert_clean(&list, &scene.theme, "clip_flat_nested_scroll");
    assert_eq!(clip_depth(&list), 1, "clip phẳng: không lồng");
    assert_golden(
        golden_path("clip_flat_nested_scroll"),
        &dump_display_list(&list),
    );
}

#[test]
fn golden_scale_1_25() {
    let root = El::column(vec![
        El::label("Tỉ lệ 1,25").text_role(TextRole::Title),
        El::panel(vec![
            button("Lưu", Tone::Primary).width(Length::Fixed(90.0)),
            button("Huỷ", Tone::Secondary).width(Length::Fixed(90.0)),
            El::label("Chú thích").text_role(TextRole::Caption),
        ])
        .padding(Insets::all(10.0))
        .gap(6.0)
        .border(BorderRole::Outline),
    ])
    .padding(Insets::all(10.0))
    .gap(6.0);
    let scene = Scene::new(root, (240.0, 220.0), 1.25, Theme::light());
    let list = scene.paint_with(Some(3), true);
    assert_clean(&list, &scene.theme, "scale_1_25");
    // Mọi cạnh rect và gốc chữ nằm trên lưới pixel vật lý.
    let on_grid = |v: f32| ((v * 1.25).round() - v * 1.25).abs() < 1e-3;
    for r in rects(&list) {
        let (x2, y2) = (
            r.rect.origin.x + r.rect.size.width,
            r.rect.origin.y + r.rect.size.height,
        );
        assert!(
            [r.rect.origin.x, r.rect.origin.y, x2, y2]
                .iter()
                .all(|&v| on_grid(v)),
            "rect lệch lưới: {r:?}"
        );
    }
    for t in texts(&list) {
        assert!(
            on_grid(t.origin.x) && on_grid(t.origin.y),
            "chữ lệch lưới: {t:?}"
        );
    }
    assert_golden(golden_path("scale_1_25"), &dump_display_list(&list));
}

// ---------------------------------------------------------------------------------------------
// Hình học và thứ tự
// ---------------------------------------------------------------------------------------------

#[test]
fn background_rect_comes_first_and_covers_the_viewport() {
    let scene = Scene::light(El::column(vec![El::label("x")]), (320.0, 240.0));
    let list = scene.paint();
    match list.iter().next() {
        Some(Primitive::Rect(r)) => {
            assert_eq!(r.rect, rect(0.0, 0.0, 320.0, 240.0));
            assert_eq!(r.fill, scene.theme.colors.background);
        }
        other => panic!("primitive đầu không phải rect nền: {other:?}"),
    }
}

#[test]
fn empty_layout_gives_empty_list() {
    let root: El = El::label("x");
    let runtime = UiRuntime::new();
    let theme = Theme::light();
    let list = paint(
        &root,
        &LayoutTree::default(),
        &runtime,
        &PaintInput::new(&theme, 1.0),
    )
    .unwrap();
    assert!(list.is_empty());
}

#[test]
fn widgets_with_empty_rect_emit_nothing() {
    let root = El::column(vec![
        El::label("không thấy").width(Length::Fixed(0.0)),
        button("không thấy", Tone::Primary).height(Length::Fixed(0.0)),
        El::panel(vec![])
            .width(Length::Fixed(0.0))
            .height(Length::Fixed(0.0)),
    ]);
    let scene = Scene::light(root, (200.0, 100.0));
    let list = scene.paint_with(Some(2), true);
    // Chỉ còn rect nền cửa sổ; vòng focus của nút rỗng cũng không vẽ.
    assert_eq!(list.len(), 1, "{}", dump_display_list(&list));
}

#[test]
fn panel_defaults_and_overrides() {
    let theme = Theme::light();
    let scene = Scene::light(
        El::column(vec![
            El::panel(vec![])
                .width(Length::Fixed(50.0))
                .height(Length::Fixed(20.0)),
            El::panel(vec![])
                .width(Length::Fixed(50.0))
                .height(Length::Fixed(20.0))
                .border(BorderRole::Outline)
                .radius(3.0),
            El::new(ElementKind::Panel)
                .width(Length::Fixed(50.0))
                .height(Length::Fixed(20.0)),
        ]),
        (100.0, 100.0),
    );
    let r = rects(&scene.paint());
    // Nền cửa sổ, panel mặc định, panel có viền; panel dựng bằng `Element::new` trong suốt (không rect).
    assert_eq!(r.len(), 3);
    assert_eq!(r[1].fill, theme.colors.surface);
    assert_eq!(r[1].corner_radius, theme.radius.medium);
    assert_eq!(r[1].border, None);
    let border = r[2].border.expect("có viền");
    assert_eq!(border.width, theme.controls.outline_width);
    assert_eq!(border.color, theme.colors.outline);
    assert_eq!(r[2].corner_radius, 3.0);
}

#[test]
fn decorative_border_uses_the_border_token() {
    let theme = Theme::dark();
    let scene = Scene::new(
        El::column(vec![
            El::panel(vec![])
                .border(BorderRole::Decorative)
                .width(Length::Fixed(40.0))
                .height(Length::Fixed(20.0)),
        ]),
        (100.0, 100.0),
        1.0,
        Theme::dark(),
    );
    let r = rects(&scene.paint());
    assert_eq!(r[1].border.unwrap().color, theme.colors.border);
}

#[test]
fn button_text_is_centred_in_the_content_box() {
    let root = El::column(vec![
        El::button("OK", ())
            .padding(Insets::symmetric(12.0, 6.0))
            .width(Length::Fixed(100.0))
            .height(Length::Fixed(32.0)),
    ])
    .padding(Insets::all(16.0));
    let scene = Scene::light(root, (200.0, 100.0));
    let t = texts(&scene.paint());
    assert_eq!(t.len(), 1);
    // Nút ở (16,16) 100x32; vùng nội dung (28,22) 76x20; hộp chữ 14x17,5 (7 dp/ký tự).
    // dx = (76 - 14) / 2 = 31, dy = (20 - 17,5) / 2 = 1,25 → (59; 23,25) làm tròn pixel.
    assert_eq!(t[0].origin, Point::new(59.0, 23.0));
    assert_eq!(t[0].text, "OK");
}

/// Hộp chữ "OK" của kiểu chữ `Body` với đo giả 0,5 em/ký tự: 14 x 17,5 dp.
const OK_BOX: (f32, f32) = (14.0, 17.5);

/// Chữ của nút duy nhất trong cột phải nằm giữa rect nút (sai số một pixel vật lý do làm tròn), tính theo
/// hộp chữ độc lập với layout; và hộp chữ + padding hiệu lực khớp `measured`.
fn assert_button_text_centred(button: El, scale: f32, what: &str) {
    let scene = Scene::new(
        El::column(vec![button]).padding(Insets::all(16.0)),
        (300.0, 100.0),
        scale,
        Theme::light(),
    );
    let node = &scene.tree.nodes()[1];
    let t = texts(&scene.paint());
    assert_eq!(t.len(), 1, "{what}");
    let tol = 1.0 / scale + 1e-3;
    let want_x = node.rect.origin.x + (node.rect.size.width - OK_BOX.0) / 2.0;
    let want_y = node.rect.origin.y + (node.rect.size.height - OK_BOX.1) / 2.0;
    assert!(
        (t[0].origin.x - want_x).abs() <= tol,
        "{what}: x {} lệch {want_x}",
        t[0].origin.x
    );
    assert!(
        (t[0].origin.y - want_y).abs() <= tol,
        "{what}: y {} lệch {want_y}",
        t[0].origin.y
    );
}

#[test]
fn button_text_is_centred_with_default_and_explicit_padding_at_both_scales() {
    for scale in [1.0, 1.25] {
        let what = |s: &str| format!("{s}, scale {scale}");
        // Không gọi `.padding()`: layout dùng padding mặc định của nút.
        assert_button_text_centred(El::button("OK", ()), scale, &what("mặc định, Hug"));
        assert_button_text_centred(
            El::button("OK", ()).width(Length::Fixed(120.0)),
            scale,
            &what("mặc định, rộng cố định"),
        );
        assert_button_text_centred(
            El::button("OK", ())
                .width(Length::Fixed(120.0))
                .height(Length::Fixed(48.0)),
            scale,
            &what("mặc định, cao cố định"),
        );
        // Có `.padding()` tường minh (khác mặc định).
        assert_button_text_centred(
            El::button("OK", ()).padding(Insets::symmetric(20.0, 10.0)),
            scale,
            &what("tường minh, Hug"),
        );
        assert_button_text_centred(
            El::button("OK", ())
                .padding(Insets::symmetric(20.0, 10.0))
                .width(Length::Fixed(120.0))
                .height(Length::Fixed(48.0)),
            scale,
            &what("tường minh, cố định"),
        );
    }
}

#[test]
fn default_button_padding_is_the_one_layout_measured_with() {
    let scene = Scene::light(El::column(vec![El::button("OK", ())]), (300.0, 100.0));
    let node = &scene.tree.nodes()[1];
    let spacing = scene.theme.spacing;
    // `measured` = hộp chữ + padding mặc định; hộp chữ suy ra từ nó phải đúng bằng hộp chữ đo được.
    assert_eq!(node.measured.width, OK_BOX.0 + 2.0 * spacing.md);
    assert_eq!(node.measured.height, OK_BOX.1 + 2.0 * spacing.xs);
    assert_eq!(node.content.size.width, OK_BOX.0);
}

#[test]
fn button_text_wider_than_content_starts_at_the_left_edge() {
    let root = El::column(vec![
        El::button("Một nhãn rất dài", ())
            .width(Length::Fixed(40.0))
            .height(Length::Fixed(32.0)),
    ]);
    let scene = Scene::light(root, (200.0, 100.0));
    let t = texts(&scene.paint());
    // Vùng nội dung bắt đầu sau padding mặc định của nút (`spacing.md`, U3); chữ rộng hơn thì không bị đẩy sang trái.
    assert_eq!(t[0].origin.x, scene.theme.spacing.md);
}

// ---------------------------------------------------------------------------------------------
// Trạng thái
// ---------------------------------------------------------------------------------------------

fn lone_button(tone: Tone) -> El {
    El::column(vec![button("Nút", tone).width(Length::Fixed(100.0))]).padding(Insets::all(16.0))
}

#[test]
fn hover_and_pressed_layers_use_theme_alphas() {
    let theme = Theme::light();
    let layers = theme.colors.state_layers;

    let plain = Scene::light(lone_button(Tone::Secondary), (200.0, 100.0));
    assert_eq!(rects(&plain.paint()).len(), 2, "nền + nút, không lớp");

    let mut hovered = Scene::light(lone_button(Tone::Secondary), (200.0, 100.0));
    hovered.hover(1);
    let r = rects(&hovered.paint());
    assert_eq!(r.len(), 3);
    assert_eq!(r[2].fill.a, layers.hover);
    assert_eq!(
        (r[2].fill.r, r[2].fill.g, r[2].fill.b),
        (
            theme.colors.on_surface.r,
            theme.colors.on_surface.g,
            theme.colors.on_surface.b
        )
    );
    assert_eq!(r[2].rect, r[1].rect, "lớp phủ đúng rect của nút");
    assert_eq!(r[2].corner_radius, r[1].corner_radius);

    // Nhấn thắng hover khi cả hai cùng bật.
    hovered.press(1);
    let r = rects(&hovered.paint());
    assert_eq!(r.len(), 3);
    assert_eq!(r[2].fill.a, layers.pressed);
    assert_ne!(layers.pressed, layers.hover);
}

#[test]
fn layer_colour_follows_the_tone() {
    let theme = Theme::light();
    // Nút có nền dùng `on_surface` (đối nghịch với chữ ở cả hai theme); Ghost dùng màu chữ của nó.
    for (tone, expect) in [
        (Tone::Secondary, theme.colors.on_surface),
        (Tone::Primary, theme.colors.on_surface),
        (Tone::Danger, theme.colors.on_surface),
        (Tone::Ghost, theme.colors.primary),
    ] {
        let mut scene = Scene::light(lone_button(tone), (200.0, 100.0));
        scene.hover(1);
        let r = rects(&scene.paint());
        let layer = r.last().unwrap();
        assert_eq!(
            (layer.fill.r, layer.fill.g, layer.fill.b),
            (expect.r, expect.g, expect.b),
            "{tone:?}"
        );
    }
}

#[test]
fn tone_picks_fill_and_text_colours() {
    let theme = Theme::light();
    let c = &theme.colors;
    for (tone, fill, fg) in [
        (Tone::Secondary, Some(c.surface_variant), c.on_surface),
        (Tone::Primary, Some(c.primary), c.on_primary),
        (Tone::Danger, Some(c.error), c.on_error),
        (Tone::Ghost, None, c.primary),
    ] {
        let scene = Scene::light(lone_button(tone), (200.0, 100.0));
        let list = scene.paint();
        let r = rects(&list);
        match fill {
            Some(f) => assert_eq!(r[1].fill, f, "{tone:?}"),
            None => assert_eq!(r.len(), 1, "ghost không nền, không viền: {tone:?}"),
        }
        assert_eq!(texts(&list)[0].color, fg, "{tone:?}");
    }
}

#[test]
fn secondary_button_has_an_outline_border_by_default_and_ghost_none() {
    let theme = Theme::light();
    let s = Scene::light(lone_button(Tone::Secondary), (200.0, 100.0));
    let b = rects(&s.paint())[1].border.expect("viền");
    assert_eq!(b.color, theme.colors.outline);
    // Ghost không viền, không nền → không rect nào ngoài nền cửa sổ; Primary/Danger có nền nhưng không viền.
    let g = Scene::light(El::column(vec![button("x", Tone::Ghost)]), (200.0, 100.0));
    assert_eq!(rects(&g.paint()).len(), 1);
    for tone in [Tone::Primary, Tone::Danger] {
        let s = Scene::light(El::column(vec![button("x", tone)]), (200.0, 100.0));
        assert_eq!(rects(&s.paint())[1].border, None, "{tone:?}");
    }
    // Viền tường minh được tôn trọng ở mọi sắc thái.
    let g = Scene::light(
        El::column(vec![
            button("x", Tone::Ghost).border(BorderRole::Decorative),
        ]),
        (200.0, 100.0),
    );
    assert_eq!(
        rects(&g.paint())[1].border.unwrap().color,
        theme.colors.border
    );
}

#[test]
fn disabled_button_fades_and_ignores_hover() {
    let theme = Theme::light();
    let alpha = theme.colors.state_layers.disabled;
    let mut scene = Scene::light(
        El::column(vec![button("Nút", Tone::Secondary).disabled(true)]),
        (200.0, 100.0),
    );
    scene.hover(1);
    scene.press(1);
    let list = scene.paint_with(Some(1), true);
    let r = rects(&list);
    // Nền cửa sổ + nút: không lớp trạng thái, không vòng focus.
    assert_eq!(r.len(), 2, "{}", dump_display_list(&list));
    assert_eq!(r[1].fill.a, alpha);
    assert_eq!(r[1].border.unwrap().color.a, alpha);
    assert_eq!(texts(&list)[0].color.a, alpha);
}

#[test]
fn disabled_label_fades_its_text() {
    let theme = Theme::light();
    let scene = Scene::light(
        El::column(vec![El::label("mờ").disabled(true)]),
        (100.0, 50.0),
    );
    let t = texts(&scene.paint());
    assert_eq!(t[0].color.a, theme.colors.state_layers.disabled);
}

// ---------------------------------------------------------------------------------------------
// Vòng focus
// ---------------------------------------------------------------------------------------------

#[test]
fn focus_ring_geometry_and_colour() {
    let theme = Theme::light();
    let scene = Scene::light(lone_button(Tone::Secondary), (200.0, 100.0));
    let list = scene.paint_with(Some(1), true);
    let ring = rects(&list).pop().unwrap();
    // Nút ở (16,16) 100x32 → vòng nới 2 dp, bo góc 4 + 2.
    assert_eq!(ring.rect, rect(14.0, 14.0, 104.0, 36.0));
    assert_eq!(ring.corner_radius, theme.radius.small + 2.0);
    assert_eq!(ring.fill.a, 0.0);
    let border = ring.border.unwrap();
    assert_eq!(border.width, 2.0);
    assert_eq!(border.color, theme.colors.focus_ring);
}

#[test]
fn focus_ring_is_painted_after_everything_else() {
    let root = El::column(vec![
        button("Một", Tone::Primary),
        button("Hai", Tone::Primary),
    ])
    .gap(1.0);
    let scene = Scene::light(root, (200.0, 100.0));
    // Focus nút đầu: các nút sau (cách 1 dp) vẫn không đè lên vòng.
    let list = scene.paint_with(Some(1), true);
    let flat_list = flat(&list);
    match flat_list.last() {
        Some(Primitive::Rect(r)) => {
            assert_eq!(r.border.unwrap().color, scene.theme.colors.focus_ring)
        }
        other => panic!("phần tử cuối không phải vòng focus: {other:?}"),
    }
}

#[test]
fn focus_ring_is_hidden_when_window_unfocused_or_widget_disabled_or_unfocused() {
    let scene = Scene::light(lone_button(Tone::Secondary), (200.0, 100.0));
    let with_ring = rects(&scene.paint_with(Some(1), true)).len();
    assert_eq!(
        rects(&scene.paint_with(Some(1), false)).len(),
        with_ring - 1
    );
    assert_eq!(rects(&scene.paint_with(None, true)).len(), with_ring - 1);
    // Id không có trong cây: không vòng, không lỗi.
    let other = WidgetId::root().positional_child(99);
    let input = PaintInput::new(&scene.theme, 1.0).with_focused(Some(&other));
    let list = paint(&scene.root, &scene.tree, &scene.runtime, &input).unwrap();
    assert_eq!(rects(&list).len(), with_ring - 1);
}

#[test]
fn focus_ring_of_a_scroll_view_is_not_clipped_by_its_own_clip() {
    let root = El::column(vec![
        El::scroll_view(vec![El::label("x")])
            .width(Length::Fixed(80.0))
            .height(Length::Fixed(40.0)),
    ])
    .padding(Insets::all(10.0));
    let scene = Scene::light(root, (200.0, 100.0));
    let list = scene.paint_with(Some(1), true);
    // Vòng ở cấp trên cùng (cha không có clip), không nằm trong nhóm clip của chính ScrollView.
    let top = top_kinds(&list);
    assert_eq!(top.last(), Some(&"rect"), "{top:?}");
}

// ---------------------------------------------------------------------------------------------
// Màu chữ, vai trò chữ
// ---------------------------------------------------------------------------------------------

#[test]
fn label_colour_follows_the_nearest_painted_backdrop() {
    let theme = Theme::light();
    let c = &theme.colors;
    let root = El::column(vec![
        El::label("trên cửa sổ"),
        El::panel(vec![El::label("trên surface")]),
        El::panel(vec![
            El::column(vec![El::label("trên primary, qua cột trong suốt")]),
            button("g", Tone::Ghost),
        ])
        .surface(SurfaceRole::Primary),
    ]);
    let scene = Scene::light(root, (300.0, 200.0));
    let t = texts(&scene.paint());
    assert_eq!(t[0].color, c.on_background);
    assert_eq!(t[1].color, c.on_surface);
    assert_eq!(t[2].color, c.on_primary);
    assert_eq!(
        t[3].color, c.on_primary,
        "nút Ghost trên nền primary dùng on_primary"
    );
}

#[test]
fn label_with_its_own_surface_takes_text_colour_from_it() {
    for theme_of in [Theme::light, Theme::dark] {
        let theme = theme_of();
        let c = &theme.colors;
        let cases = [
            (SurfaceRole::Primary, c.on_primary),
            (SurfaceRole::Surface, c.on_surface),
            (SurfaceRole::SurfaceVariant, c.on_surface),
            (SurfaceRole::Selection, c.on_surface),
        ];
        for (role, want) in cases {
            // Nhãn có nền riêng ngay trên nền cửa sổ (tổ tiên không vẽ nền nào).
            let scene = Scene::new(
                El::column(vec![El::label("nhãn có nền").surface(role)]),
                (200.0, 60.0),
                1.0,
                theme_of(),
            );
            let list = scene.paint();
            assert_eq!(texts(&list)[0].color, want, "{role:?}");
            assert_clean(&list, &scene.theme, &format!("nhãn nền {role:?}"));
        }
    }
}

#[test]
fn label_with_transparent_surface_keeps_the_ancestor_backdrop() {
    let theme = Theme::light();
    let scene = Scene::light(
        El::panel(vec![El::label("trên primary").surface(SurfaceRole::None)])
            .surface(SurfaceRole::Primary),
        (200.0, 80.0),
    );
    assert_eq!(texts(&scene.paint())[0].color, theme.colors.on_primary);
}

#[test]
fn disabled_surfaces_and_borders_fade_like_text() {
    let theme = Theme::light();
    let alpha = theme.colors.state_layers.disabled;
    let scene = Scene::light(
        El::column(vec![
            El::panel(vec![])
                .border(BorderRole::Outline)
                .width(Length::Fixed(40.0))
                .height(Length::Fixed(20.0))
                .disabled(true),
            El::label("mờ")
                .surface(SurfaceRole::Primary)
                .border(BorderRole::Decorative)
                .disabled(true),
        ]),
        (200.0, 100.0),
    );
    let r = rects(&scene.paint());
    // [0] nền cửa sổ; [1] panel; [2] nhãn.
    assert_eq!(r.len(), 3);
    assert_eq!(r[1].fill.a, alpha);
    assert_eq!(r[1].fill.r, theme.colors.surface.r);
    assert_eq!(r[1].border.unwrap().color.a, alpha);
    assert_eq!(r[2].fill.a, alpha);
    assert_eq!(r[2].fill.g, theme.colors.primary.g);
    assert_eq!(r[2].border.unwrap().color.a, alpha);
    // Panel/nhãn không vô hiệu vẫn đặc.
    let enabled = Scene::light(
        El::column(vec![
            El::panel(vec![])
                .border(BorderRole::Outline)
                .width(Length::Fixed(40.0))
                .height(Length::Fixed(20.0)),
        ]),
        (200.0, 100.0),
    );
    let r = rects(&enabled.paint());
    assert_eq!(r[1].fill, theme.colors.surface);
    assert_eq!(r[1].border.unwrap().color, theme.colors.outline);
}

#[test]
fn explicit_colour_overrides_the_backdrop() {
    let theme = Theme::light();
    let scene = Scene::light(
        El::column(vec![El::label("lỗi").color(ColorRole::Error)]),
        (100.0, 50.0),
    );
    assert_eq!(texts(&scene.paint())[0].color, theme.colors.error);
}

#[test]
fn text_role_selects_the_typography_style() {
    let theme = Theme::light();
    let roles = [
        (TextRole::Caption, 12.0),
        (TextRole::Body, 14.0),
        (TextRole::Title, 18.0),
        (TextRole::Headline, 24.0),
        (TextRole::Mono, 14.0),
    ];
    for (role, size) in roles {
        let scene = Scene::light(
            El::column(vec![El::label("chữ").text_role(role)]),
            (200.0, 100.0),
        );
        let t = texts(&scene.paint());
        assert_eq!(t[0].style, theme.typography.style_for(role), "{role:?}");
        assert_eq!(t[0].style.size, size, "{role:?}");
    }
    assert_eq!(
        theme.typography.style_for(TextRole::Mono).family,
        FontFamily::Monospace
    );
    assert_eq!(
        theme.typography.style_for(TextRole::Body),
        theme.typography.body_style()
    );
}

#[test]
fn wrap_sets_max_width_to_the_content_width_only_when_enabled() {
    let scene = Scene::light(
        El::column(vec![
            El::label("a b c d e f")
                .wrap(true)
                .width(Length::Fixed(90.0)),
            El::label("a b c d e f").width(Length::Fixed(90.0)),
            El::label("a b c d e f")
                .wrap(true)
                .width(Length::Fixed(90.0))
                .padding(Insets::all(10.0)),
        ]),
        (200.0, 200.0),
    );
    let t = texts(&scene.paint());
    assert_eq!(t[0].style.max_width, Some(90.0));
    assert_eq!(t[1].style.max_width, None);
    assert_eq!(t[2].style.max_width, Some(70.0), "trừ padding");
}

#[test]
fn empty_text_emits_no_primitive() {
    let scene = Scene::light(
        El::column(vec![El::label(""), button("", Tone::Primary)]),
        (100.0, 100.0),
    );
    assert!(texts(&scene.paint()).is_empty());
}

// ---------------------------------------------------------------------------------------------
// Clip phẳng
// ---------------------------------------------------------------------------------------------

#[test]
fn children_outside_the_clip_are_culled() {
    let root = El::column(vec![
        El::scroll_view(vec![
            El::label("A"),
            El::label("B"),
            El::label("C"),
            El::label("D"),
            El::label("E"),
        ])
        .width(Length::Fixed(60.0))
        .height(Length::Fixed(30.0)),
    ]);
    let scene = Scene::light(root, (100.0, 100.0));
    let names: Vec<String> = texts(&scene.paint()).into_iter().map(|t| t.text).collect();
    assert_eq!(names, ["A", "B"]);
}

#[test]
fn alternating_clips_keep_paint_order_in_flat_groups() {
    let scroll = |text: &str| {
        El::scroll_view(vec![El::label(text.to_owned())])
            .width(Length::Fixed(50.0))
            .height(Length::Fixed(20.0))
    };
    let root = El::column(vec![
        El::label("1"),
        scroll("2"),
        El::label("3"),
        scroll("4"),
        El::label("5"),
    ]);
    let scene = Scene::light(root, (100.0, 200.0));
    let list = scene.paint();
    assert_eq!(
        top_kinds(&list),
        ["rect", "text", "clip", "text", "clip", "text"]
    );
    assert_eq!(clip_depth(&list), 1);
    let order: Vec<String> = texts(&list).into_iter().map(|t| t.text).collect();
    assert_eq!(order, ["1", "2", "3", "4", "5"]);
}

#[test]
fn clip_group_rect_comes_from_the_layout_clip() {
    let scene = Scene::light(nested_scroll_tree(), (300.0, 200.0));
    let list = scene.paint();
    for p in list.iter() {
        if let Primitive::Clip(group) = p {
            let ClipShape::Rect(shape) = *group.shape() else {
                panic!("hình clip lạ");
            };
            assert!(
                scene.tree.nodes().iter().any(|n| n.clip == Some(shape)),
                "clip {shape:?} không phải của nút layout nào"
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Độ bền
// ---------------------------------------------------------------------------------------------

#[test]
fn layout_of_another_tree_is_skipped_without_panic() {
    let theme = Theme::light();
    let small: El = El::column(vec![El::label("a")]);
    let big: El = El::column(vec![
        button("b", Tone::Primary),
        El::panel(vec![El::label("c"), El::label("d")]),
        El::scroll_view(vec![El::label("e")]),
    ]);
    let runtime = UiRuntime::new();
    let tree = layout(
        &small,
        &LayoutInput::new(Size::new(100.0, 100.0), 1.0, &theme),
        &mut FixedAdvanceMeasure::default(),
        &runtime,
    )
    .unwrap();
    let list = paint(&big, &tree, &runtime, &PaintInput::new(&theme, 1.0)).unwrap();
    assert_finite(&list);
    // Phần tử không khớp loại (nút tại chỗ của nhãn) bị bỏ qua: không có nút nào được vẽ.
    assert!(texts(&list).is_empty());
}

#[test]
fn paint_is_deterministic() {
    let mut scene = Scene::light(panel_label_tree(), (360.0, 300.0));
    scene.hover(2);
    assert_eq!(
        scene.paint_with(Some(3), true),
        scene.paint_with(Some(3), true)
    );
}

// ---------------------------------------------------------------------------------------------
// Fuzz xác định
// ---------------------------------------------------------------------------------------------

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
}

const WORDS: [&str; 6] = [
    "",
    "a",
    "Xin chào",
    "Tiếng Việt có dấu",
    "mono 0123",
    "một hai ba bốn năm sáu",
];

fn random_length(rng: &mut Rng) -> Length {
    match rng.below(4) {
        0 => Length::Hug,
        1 => Length::Fixed(rng.below(160) as f32),
        2 => Length::Fill(1.0),
        _ => Length::Fixed(0.0),
    }
}

fn random_tree(rng: &mut Rng, depth: usize) -> El {
    let kind = if depth >= 4 {
        rng.below(2)
    } else {
        rng.below(7)
    };
    let children = |rng: &mut Rng| -> Vec<El> {
        (0..rng.below(4))
            .map(|_| random_tree(rng, depth + 1))
            .collect()
    };
    let mut el = match kind {
        0 => El::label(WORDS[rng.below(WORDS.len())]),
        1 => El::button(WORDS[rng.below(WORDS.len())], ()),
        2 => El::panel(children(rng)),
        3 => El::row(children(rng)),
        4 => El::column(children(rng)),
        5 => El::stack(children(rng)),
        _ => El::scroll_view(children(rng)),
    };
    el = el.width(random_length(rng)).height(random_length(rng));
    if rng.chance(40) {
        el = el.padding(Insets::all(rng.below(12) as f32));
    }
    if rng.chance(40) {
        el = el.text_role(
            [
                TextRole::Caption,
                TextRole::Body,
                TextRole::Title,
                TextRole::Headline,
                TextRole::Mono,
            ][rng.below(5)],
        );
    }
    if rng.chance(30) {
        el = el.surface(
            [
                SurfaceRole::None,
                SurfaceRole::Background,
                SurfaceRole::Surface,
                SurfaceRole::SurfaceVariant,
                SurfaceRole::Primary,
                SurfaceRole::Selection,
            ][rng.below(6)],
        );
    }
    if rng.chance(30) {
        el = el.border(
            [
                BorderRole::None,
                BorderRole::Decorative,
                BorderRole::Outline,
            ][rng.below(3)],
        );
    }
    if rng.chance(25) {
        el = el.tone(TONES[rng.below(4)]);
    }
    if rng.chance(25) {
        el = el.wrap(true);
    }
    if rng.chance(15) {
        el = el.disabled(true);
    }
    if rng.chance(15) {
        el = el.radius(rng.below(10) as f32);
    }
    el
}

#[test]
fn fuzz_clip_depth_at_most_one_over_200_trees() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let scales = [1.0, 1.25, 1.5, 2.0];
    let mut with_clip = 0usize;
    let mut total_prims = 0usize;
    for case in 0..200 {
        let root = random_tree(&mut rng, 0);
        let theme = if case % 2 == 0 {
            Theme::light()
        } else {
            Theme::dark()
        };
        let scale = scales[case % scales.len()];
        let viewport = (rng.below(400) as f32 + 1.0, rng.below(300) as f32 + 1.0);
        let mut scene = Scene::new(root, viewport, scale, theme);
        let count = scene.ids.len();
        scene.hover(rng.below(count));
        scene.press(rng.below(count));
        let focus = rng.chance(70).then(|| rng.below(count));
        let window_focused = rng.chance(80);
        let list = scene.paint_with(focus, window_focused);
        assert!(
            clip_depth(&list) <= 1,
            "caso {case}: clip sâu {}",
            clip_depth(&list)
        );
        assert_finite(&list);
        assert_eq!(list, scene.paint_with(focus, window_focused), "caso {case}");
        with_clip += usize::from(clip_depth(&list) > 0);
        total_prims += list.len();
    }
    assert!(total_prims > 0);
    assert!(with_clip > 0, "fuzz phải có ít nhất một cây có clip");
}

// ---------------------------------------------------------------------------------------------
// audit_text_sizes
// ---------------------------------------------------------------------------------------------

fn text_at(size: f32, text: &str) -> TextPrimitive {
    TextPrimitive::new(
        Point::new(1.0, 2.0),
        text,
        Color::BLACK,
        TextStyle::new(size),
    )
}

#[test]
fn audit_text_sizes_flags_small_text_and_recurses_into_clips() {
    let mut inner = DisplayList::new();
    inner.push_text(text_at(10.0, "nhỏ trong clip"));
    let mut list = DisplayList::new();
    list.push_text(text_at(12.0, "vừa đủ"));
    list.push_text(text_at(11.99, "nhỏ"));
    list.push_clip(ClipGroup::new(ClipShape::Rect(rect(0.0, 0.0, 50.0, 50.0)), inner).unwrap());
    let issues = audit_text_sizes(&list, 12.0);
    let names: Vec<_> = issues.iter().map(|i| i.text.as_str()).collect();
    assert_eq!(names, ["nhỏ", "nhỏ trong clip"]);
    assert_eq!(issues[1].size, 10.0);
    assert_eq!(issues[1].min, 12.0);
}

#[test]
fn audit_text_sizes_checks_span_sizes_and_invalid_sizes() {
    let mut list = DisplayList::new();
    let spanned = text_at(14.0, "abcdef")
        .with_spans(vec![
            Span::new(0..2).with_size(8.0),
            Span::new(2..4).with_size(9.0),
        ])
        .unwrap();
    list.push_text(spanned);
    list.push_text(text_at(f32::NAN, "nan"));
    list.push_text(text_at(0.0, "không"));
    let issues = audit_text_sizes(&list, 12.0);
    assert_eq!(issues.len(), 3);
    assert_eq!(issues[0].size, 8.0, "báo cỡ nhỏ nhất của đoạn");
}

#[test]
fn audit_text_sizes_ignores_viewport_content() {
    use macon_ui::engine::display_list::ViewportPrimitive;
    let mut content = DisplayList::new();
    content.push_text(text_at(8.0, "canvas"));
    let mut list = DisplayList::new();
    list.push_viewport(ViewportPrimitive::new(
        rect(0.0, 0.0, 50.0, 50.0),
        Color::BLACK,
        content,
    ));
    assert!(audit_text_sizes(&list, 12.0).is_empty());
}

// ---------------------------------------------------------------------------------------------
// Builder và kiểu dáng
// ---------------------------------------------------------------------------------------------

#[test]
fn style_builders_set_props_and_defaults_are_per_kind() {
    let default = StyleProps::default();
    assert_eq!(*El::label("a").style_props(), default);
    assert_eq!(*El::row(vec![]).style_props(), default);
    assert_eq!(
        El::panel(vec![]).style_props().surface,
        SurfaceRole::Surface
    );
    assert_eq!(El::button("a", ()).style_props().border, BorderRole::None);
    assert_eq!(El::button("a", ()).style_props().tone, Tone::Secondary);

    let el = El::label("a")
        .text_role(TextRole::Title)
        .color(ColorRole::Success)
        .surface(SurfaceRole::Selection)
        .border(BorderRole::Decorative)
        .radius(5.0)
        .tone(Tone::Danger)
        .wrap(true)
        .disabled(true);
    let s = el.style_props();
    assert_eq!(s.text, TextRole::Title);
    assert_eq!(s.color, Some(ColorRole::Success));
    assert_eq!(s.surface, SurfaceRole::Selection);
    assert_eq!(s.border, BorderRole::Decorative);
    assert_eq!(s.radius, Some(5.0));
    assert_eq!(s.tone, Tone::Danger);
    assert!(s.wrap && s.disabled);
}

#[test]
fn style_takes_part_in_element_equality_and_clone() {
    let a = El::button("x", ());
    assert_eq!(a, a.clone());
    assert_ne!(a, El::button("x", ()).tone(Tone::Danger));
    assert_ne!(El::label("x"), El::label("x").disabled(true));
}

#[test]
fn style_for_covers_every_role_with_the_theme_scale() {
    for theme in [Theme::light(), Theme::dark()] {
        let t = &theme.typography;
        assert_eq!(t.style_for(TextRole::Caption).size, t.caption);
        assert_eq!(t.style_for(TextRole::Body).size, t.body);
        assert_eq!(t.style_for(TextRole::Title).size, t.title);
        assert_eq!(t.style_for(TextRole::Headline).size, t.headline);
        assert_eq!(t.style_for(TextRole::Mono).size, t.mono_size);
        assert_eq!(t.style_for(TextRole::Title).family, t.family);
        assert_eq!(t.style_for(TextRole::Mono).family, t.mono);
        assert!(t.caption >= 12.0, "chữ nhỏ nhất không dưới 12 dp");
    }
}
