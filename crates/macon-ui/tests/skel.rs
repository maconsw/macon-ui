//! Test của khung kiểu và điểm nối (U-SKEL): thuộc tính layout, `Callback`, `snap_to_pixel`, `layout`/`paint`
//! giữ chỗ, `dump_display_list`/`assert_golden` và `FakeHost`. Chạy thuần CPU, không font, không GPU.

use std::time::Duration;

use macon_ui::app::UiHost;
use macon_ui::callback::Callback;
use macon_ui::components::Element;
use macon_ui::engine::display_list::{
    ClipGroup, ClipShape, DisplayList, RectPrimitive, TextPrimitive, ViewportPrimitive,
};
use macon_ui::engine::geometry::{Color, Point, Rect, Size};
use macon_ui::engine::input::CursorIcon;
use macon_ui::engine::platform::{Context, PlatformEvent, RedrawMode};
use macon_ui::engine::text::{Span, TextStyle, TextSystem};
use macon_ui::id::WidgetId;
use macon_ui::layouts::{
    Align, FixedAdvanceMeasure, Insets, Justify, LayoutError, LayoutInput, LayoutProps, LayoutTree,
    Length, MAX_DIMENSION, TextMeasure, layout, snap_to_pixel,
};
use macon_ui::paint::{PaintInput, paint};
use macon_ui::runtime::{ReconcileError, UiRuntime, resolve_ids};
use macon_ui::testing::{FakeHost, FiredTimer, assert_golden, dump_display_list};
use macon_ui::themes::Theme;

type El = Element<()>;

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::new(Point::new(x, y), Size::new(w, h))
}

fn run_layout(root: &El, viewport: Size, scale: f32) -> Result<LayoutTree, LayoutError> {
    let theme = Theme::dark();
    let input = LayoutInput::new(viewport, scale, &theme);
    layout(
        root,
        &input,
        &mut FixedAdvanceMeasure::default(),
        &UiRuntime::new(),
    )
}

fn fixed(w: f32, h: f32) -> El {
    El::panel(vec![])
        .width(Length::Fixed(w))
        .height(Length::Fixed(h))
}

// ---------------------------------------------------------------------------------------------
// Thuộc tính layout và builder
// ---------------------------------------------------------------------------------------------

#[test]
fn layout_props_default_matches_the_table() {
    let p = LayoutProps::default();
    assert_eq!(p.width, Length::Hug);
    assert_eq!(p.height, Length::Hug);
    assert_eq!(p.min, Size::new(0.0, 0.0));
    assert_eq!(p.max, Size::new(f32::INFINITY, f32::INFINITY));
    assert_eq!(p.padding, Insets::ZERO);
    assert_eq!(p.gap, 0.0);
    assert_eq!(p.align, Align::Start);
    assert_eq!(p.justify, Justify::Start);
    assert_eq!(*El::label("x").layout_props(), p, "phần tử mới có mặc định");
}

#[test]
fn builders_write_layout_props() {
    let e = El::column(vec![])
        .width(Length::Fixed(120.0))
        .height(Length::Fill(2.0))
        .padding(Insets::symmetric(8.0, 4.0))
        .gap(6.0)
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .min_size(Size::new(10.0, 20.0))
        .max_size(Size::new(300.0, 400.0));
    let p = e.layout_props();
    assert_eq!(p.width, Length::Fixed(120.0));
    assert_eq!(p.height, Length::Fill(2.0));
    assert_eq!(p.padding, Insets::new(4.0, 8.0, 4.0, 8.0));
    assert_eq!(p.gap, 6.0);
    assert_eq!(p.align, Align::Center);
    assert_eq!(p.justify, Justify::SpaceBetween);
    assert_eq!(p.min, Size::new(10.0, 20.0));
    assert_eq!(p.max, Size::new(300.0, 400.0));
}

#[test]
fn fill_sets_both_axes_and_layout_takes_part_in_equality() {
    let filled = El::panel(vec![]).fill();
    assert_eq!(filled.layout_props().width, Length::Fill(1.0));
    assert_eq!(filled.layout_props().height, Length::Fill(1.0));
    assert_ne!(filled, El::panel(vec![]), "khác thuộc tính layout thì khác");
    assert_eq!(filled.clone(), filled);
}

#[test]
fn fill_fills_width_but_height_behaves_like_hug() {
    // Giới hạn hiện tại của layout giữ chỗ (xem `Element::fill`): `Fill` theo chiều cao như `Hug`.
    let viewport = Size::new(200.0, 100.0);
    let filled =
        run_layout(&El::column(vec![El::label("x").fill()]), viewport, 1.0).expect("layout");
    let hugged = run_layout(&El::column(vec![El::label("x")]), viewport, 1.0).expect("layout");
    let (f, h) = (&filled.nodes()[1].rect, &hugged.nodes()[1].rect);
    assert_eq!(
        f.size.width, 200.0,
        "Fill theo chiều rộng chiếm hết bề rộng"
    );
    assert_eq!(f.size.height, h.size.height, "Fill theo chiều cao như Hug");
    assert!(f.size.height < 100.0, "không chiếm hết chiều cao của cha");
}

#[test]
fn insets_constructors() {
    assert_eq!(Insets::ZERO, Insets::default());
    assert_eq!(Insets::all(3.0), Insets::new(3.0, 3.0, 3.0, 3.0));
    let s = Insets::symmetric(5.0, 2.0);
    assert_eq!((s.top, s.right, s.bottom, s.left), (2.0, 5.0, 2.0, 5.0));
}

// ---------------------------------------------------------------------------------------------
// Callback và auto-trait
// ---------------------------------------------------------------------------------------------

#[test]
fn callback_clone_equal_but_separate_closures_differ() {
    let a = Callback::new(|x: i32| x + 1);
    let b = a.clone();
    assert_eq!(a, b);
    let c = Callback::new(|x: i32| x + 1);
    assert_ne!(a, c, "hai closure tạo riêng luôn khác nhau");
    assert_eq!(format!("{a:?}"), "Callback(..)");
    assert_eq!((a.call(1), b.call(41), c.call(0)), (2, 42, 1));
}

#[test]
fn element_and_friends_are_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Element<u32>>();
    assert_send_sync::<Callback<u32, String>>();
    assert_send_sync::<LayoutTree>();
    assert_send_sync::<LayoutProps>();
}

#[test]
fn context_and_text_system_implement_the_host_traits() {
    fn assert_host<T: UiHost>() {}
    fn assert_measure<T: TextMeasure>() {}
    assert_host::<Context<'static>>();
    assert_host::<FakeHost>();
    assert_measure::<Context<'static>>();
    assert_measure::<TextSystem>();
}

// ---------------------------------------------------------------------------------------------
// snap_to_pixel
// ---------------------------------------------------------------------------------------------

#[test]
fn snap_to_pixel_cases() {
    assert_eq!(snap_to_pixel(10.4, 1.0), 10.0);
    assert_eq!(snap_to_pixel(10.5, 1.0), 11.0);
    assert_eq!(snap_to_pixel(10.3, 1.25), 10.4);
    assert!(
        (snap_to_pixel(10.3, 1.5) - 10.0).abs() < 1e-6,
        "10,3 * 1,5 = 15,45 làm tròn 15 => 10,0"
    );
    assert_eq!(snap_to_pixel(10.3, 2.0), 10.5);
    assert_eq!(snap_to_pixel(-0.2, 1.0), 0.0);
}

#[test]
fn snap_to_pixel_ignores_invalid_scale() {
    for scale in [f32::NAN, 0.0, -2.0, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(snap_to_pixel(10.3, scale), 10.3, "scale = {scale}");
    }
    assert!(snap_to_pixel(f32::NAN, 1.0).is_nan());
    assert_eq!(
        snap_to_pixel(f32::MAX, 4.0),
        f32::MAX,
        "tràn thì trả nguyên"
    );
}

// ---------------------------------------------------------------------------------------------
// layout() và paint() giữ chỗ
// ---------------------------------------------------------------------------------------------

#[test]
fn layout_root_fills_viewport_and_order_matches_resolve_ids() {
    let root = El::column(vec![
        El::row(vec![El::label("a"), El::label("b").with_key("k")]),
        El::panel(vec![El::label("c")]),
    ]);
    let tree = run_layout(&root, Size::new(320.0, 200.0), 1.0).expect("layout");
    let ids = resolve_ids(&root).expect("ids");
    assert_eq!(tree.len(), ids.len());
    for (node, id) in tree.nodes().iter().zip(&ids) {
        assert_eq!((&node.id, node.tag), (&id.id, id.tag));
        assert_eq!(tree.get(&id.id), Some(node));
    }
    let r = &tree.nodes()[0];
    assert_eq!(r.rect, rect(0.0, 0.0, 320.0, 200.0));
    assert_eq!((r.parent, r.depth), (None, 0));
    assert_eq!(tree.nodes()[1].parent, Some(0));
    assert_eq!(tree.nodes()[2].depth, 2);
    assert!(tree.get(&WidgetId::root().positional_child(9)).is_none());
}

#[test]
fn layout_stacks_children_vertically_with_padding_and_gap() {
    let root = El::column(vec![fixed(100.0, 20.0), fixed(50.0, 30.0)])
        .padding(Insets::all(10.0))
        .gap(4.0);
    let tree = run_layout(&root, Size::new(200.0, 100.0), 1.0).expect("layout");
    let n = tree.nodes();
    assert_eq!(n[0].content, rect(10.0, 10.0, 180.0, 80.0));
    assert_eq!(n[1].rect, rect(10.0, 10.0, 100.0, 20.0));
    assert_eq!(n[2].rect, rect(10.0, 34.0, 50.0, 30.0));
    assert_eq!(n[0].content_size, Size::new(100.0, 54.0));
    assert_eq!(
        n[0].measured,
        Size::new(120.0, 74.0),
        "nội dung 100x54 cộng padding 20"
    );
}

#[test]
fn layout_align_and_fill() {
    let kids = || {
        vec![
            fixed(100.0, 10.0),
            El::panel(vec![])
                .width(Length::Fill(1.0))
                .height(Length::Fixed(5.0)),
            El::panel(vec![]).height(Length::Fixed(5.0)),
        ]
    };
    let center = run_layout(
        &El::column(kids()).align(Align::Center),
        Size::new(200.0, 100.0),
        1.0,
    )
    .expect("layout");
    assert_eq!(center.nodes()[1].rect.origin.x, 50.0);
    assert_eq!(
        center.nodes()[2].rect.size.width,
        200.0,
        "Fill chiếm hết bề rộng"
    );
    let stretch = run_layout(
        &El::column(kids()).align(Align::Stretch),
        Size::new(200.0, 100.0),
        1.0,
    )
    .expect("layout");
    assert_eq!(stretch.nodes()[3].rect.size.width, 200.0, "Hug bị giãn");
    let end = run_layout(
        &El::column(kids()).align(Align::End),
        Size::new(200.0, 100.0),
        1.0,
    )
    .expect("layout");
    assert_eq!(end.nodes()[1].rect.origin.x, 100.0);
}

#[test]
fn layout_clamps_to_min_and_max() {
    let root = El::column(vec![
        fixed(500.0, 10.0).max_size(Size::new(120.0, 1e9)),
        fixed(5.0, 10.0).min_size(Size::new(30.0, 0.0)),
    ]);
    let tree = run_layout(&root, Size::new(200.0, 100.0), 1.0).expect("layout");
    assert_eq!(tree.nodes()[1].rect.size.width, 120.0);
    assert_eq!(tree.nodes()[2].rect.size.width, 30.0);
}

#[test]
fn layout_label_hugs_measured_text() {
    let theme = Theme::dark();
    let body = theme.typography.body;
    let root = El::column(vec![El::label("abcd")]);
    let tree = run_layout(&root, Size::new(400.0, 300.0), 1.0).expect("layout");
    let label = &tree.nodes()[1];
    assert_eq!(label.measured, Size::new(4.0 * 0.5 * body, 1.25 * body));
    assert_eq!(
        label.rect.size,
        Size::new(
            snap_to_pixel(label.measured.width, 1.0),
            snap_to_pixel(label.measured.height, 1.0)
        ),
        "rect là kích thước đo, đã snap vào pixel"
    );
}

#[test]
fn layout_snaps_edges_to_physical_pixels() {
    let root = El::column(vec![fixed(10.3, 10.3), fixed(10.3, 10.3)]).gap(0.1);
    let tree = run_layout(&root, Size::new(100.0, 100.0), 2.0).expect("layout");
    for node in tree.nodes() {
        for v in [
            node.rect.origin.x,
            node.rect.origin.y,
            node.rect.origin.x + node.rect.size.width,
            node.rect.origin.y + node.rect.size.height,
        ] {
            assert_eq!(v * 2.0, (v * 2.0).round(), "{v} không nằm trên lưới 0,5 dp");
        }
    }
}

#[test]
fn layout_scroll_view_clips_children_and_nested_clips_intersect() {
    let root = El::column(vec![
        El::scroll_view(vec![
            El::scroll_view(vec![fixed(10.0, 10.0)])
                .width(Length::Fill(1.0))
                .height(Length::Fixed(20.0)),
        ])
        .width(Length::Fixed(100.0))
        .height(Length::Fixed(60.0)),
        fixed(5.0, 5.0),
    ]);
    let tree = run_layout(&root, Size::new(100.0, 100.0), 1.0).expect("layout");
    let n = tree.nodes();
    assert_eq!(n[0].clip, None);
    assert_eq!(n[1].clip, Some(n[1].rect));
    assert_eq!(
        n[2].clip,
        Some(rect(0.0, 0.0, 100.0, 20.0)),
        "giao với clip cha"
    );
    assert_eq!(n[3].clip, n[2].clip, "con thừa kế clip");
    assert_eq!(n[4].clip, None, "anh em của vùng cuộn không bị cắt");
}

#[test]
fn layout_degenerate_viewports_do_not_panic() {
    let root = El::column(vec![El::label("x"), fixed(10.0, 10.0)]);
    let zero = run_layout(&root, Size::new(0.0, 0.0), 1.0).expect("viewport 0 hợp lệ");
    assert_eq!(zero.nodes()[0].rect, rect(0.0, 0.0, 0.0, 0.0));
    for bad in [
        Size::new(f32::NAN, 10.0),
        Size::new(10.0, f32::INFINITY),
        Size::new(-1.0, 10.0),
    ] {
        match run_layout(&root, bad, 1.0) {
            Err(LayoutError::InvalidViewport(s)) => {
                assert_eq!(format!("{s:?}"), format!("{bad:?}"))
            }
            other => panic!("{bad:?} phải là InvalidViewport, được {other:?}"),
        }
    }
    for scale in [f32::NAN, 0.0, -1.0] {
        run_layout(&root, Size::new(50.0, 50.0), scale).expect("scale xấu không làm hỏng layout");
    }
}

#[test]
fn layout_reports_duplicate_keys() {
    let root = El::column(vec![
        El::label("a").with_key("k"),
        El::label("b").with_key("k"),
    ]);
    match run_layout(&root, Size::new(10.0, 10.0), 1.0) {
        Err(LayoutError::Reconcile(ReconcileError::DuplicateKey { key, .. })) => {
            assert_eq!(key.as_str(), "k");
        }
        other => panic!("phải báo trùng khóa, được {other:?}"),
    }
}

#[test]
fn layout_hostile_props_stay_finite() {
    let root = El::column(vec![
        fixed(f32::NAN, f32::INFINITY),
        El::label("x")
            .width(Length::Fill(f32::NAN))
            .min_size(Size::new(f32::NAN, -5.0)),
    ])
    .padding(Insets::all(f32::NAN))
    .gap(f32::NAN);
    let tree = run_layout(&root, Size::new(100.0, 100.0), 1.0).expect("layout");
    for n in tree.nodes() {
        let r = n.rect;
        assert!(
            r.origin.x.is_finite() && r.origin.y.is_finite(),
            "origin phải hữu hạn: {n:?}"
        );
        for v in [r.size.width, r.size.height] {
            assert!(
                v.is_finite() && v >= 0.0,
                "kích thước phải hữu hạn, không âm: {n:?}"
            );
        }
    }
}

fn assert_all_finite(tree: &LayoutTree) {
    for n in tree.nodes() {
        let mut values = vec![
            n.rect.origin.x,
            n.rect.origin.y,
            n.rect.size.width,
            n.rect.size.height,
            n.content.origin.x,
            n.content.origin.y,
            n.content.size.width,
            n.content.size.height,
            n.measured.width,
            n.measured.height,
            n.content_size.width,
            n.content_size.height,
        ];
        if let Some(c) = n.clip {
            values.extend([c.origin.x, c.origin.y, c.size.width, c.size.height]);
        }
        assert!(values.iter().all(|v| v.is_finite()), "không hữu hạn: {n:?}");
    }
}

#[test]
fn layout_huge_finite_inputs_never_produce_non_finite_rects() {
    let huge = 3.0e38;
    // Hai con cao f32::MAX/vài lần liên tiếp từng làm cursor_y thành vô cực.
    let root = El::column(vec![
        fixed(10.0, huge),
        fixed(10.0, huge),
        fixed(huge, huge),
    ]);
    let tree = run_layout(&root, Size::new(100.0, 100.0), 1.0).expect("layout");
    assert_all_finite(&tree);
    let n = tree.nodes();
    assert_eq!(n[1].rect, rect(0.0, 0.0, 10.0, MAX_DIMENSION));
    assert_eq!(n[2].rect.origin.y, MAX_DIMENSION);
    assert_eq!(n[3].rect.size.width, MAX_DIMENSION);

    // Gap, padding, min/max và tỉ lệ snap cực lớn.
    for scale in [1.0, 2.0, 1.0e30, f32::MAX] {
        let root = El::column(vec![
            fixed(huge, huge).min_size(Size::new(huge, huge)),
            fixed(f32::MAX, f32::MAX),
            El::label("x").width(Length::Fill(1.0)),
        ])
        .padding(Insets::all(huge))
        .gap(f32::MAX);
        let tree = run_layout(&root, Size::new(MAX_DIMENSION, MAX_DIMENSION), scale)
            .expect("viewport đúng bằng trần là hợp lệ");
        assert_all_finite(&tree);
    }

    // Văn bản đo ra kích thước cực lớn cũng bị kẹp.
    struct Giant;
    impl TextMeasure for Giant {
        fn measure(&mut self, _text: &str, _style: &TextStyle) -> Size {
            Size::new(f32::MAX, f32::MAX)
        }
    }
    let theme = Theme::dark();
    let input = LayoutInput::new(Size::new(100.0, 100.0), 1.0, &theme);
    let tree = layout(
        &El::column(vec![El::label("a"), El::label("b")]),
        &input,
        &mut Giant,
        &UiRuntime::new(),
    )
    .expect("layout");
    assert_all_finite(&tree);
}

#[test]
fn layout_rejects_viewport_above_max_dimension() {
    let root = El::column(vec![fixed(1.0, 1.0)]);
    for bad in [
        Size::new(MAX_DIMENSION * 2.0, 10.0),
        Size::new(10.0, f32::MAX),
    ] {
        assert!(
            matches!(
                run_layout(&root, bad, 1.0),
                Err(LayoutError::InvalidViewport(_))
            ),
            "{bad:?}"
        );
    }
}

#[test]
fn layout_fractional_viewport_snaps_the_root_rect_too() {
    let root = El::column(vec![fixed(1.0, 1.0)]);
    let tree = run_layout(&root, Size::new(10.3, 7.6), 1.0).expect("layout");
    assert_eq!(tree.nodes()[0].rect, rect(0.0, 0.0, 10.0, 8.0));
    let tree = run_layout(&root, Size::new(10.3, 7.6), 2.0).expect("layout");
    assert_eq!(tree.nodes()[0].rect, rect(0.0, 0.0, 10.5, 7.5));
}

#[test]
fn layout_content_size_uses_the_real_rects_of_fill_children() {
    let root = El::panel(vec![
        El::column(vec![
            El::label("x").width(Length::Fill(1.0)),
            fixed(30.0, 5.0),
        ])
        .width(Length::Fixed(100.0))
        .gap(2.0),
    ]);
    let tree = run_layout(&root, Size::new(200.0, 200.0), 1.0).expect("layout");
    let n = tree.nodes();
    assert_eq!(
        n[2].rect.size.width, 100.0,
        "Fill choán hết bề ngang của cha"
    );
    assert_eq!(n[1].content_size.width, 100.0);
    assert_eq!(
        n[1].content_size.height,
        n[2].rect.size.height + 2.0 + 5.0,
        "cao theo rect thật của các con và gap"
    );
    assert_eq!(n[2].content_size, Size::new(0.0, 0.0), "lá không có con");
}

#[test]
fn layout_padding_larger_than_the_rect_keeps_content_on_the_rect() {
    let root = El::column(vec![fixed(1.0, 1.0)]).padding(Insets::all(150.0));
    let tree = run_layout(&root, Size::new(100.0, 100.0), 1.0).expect("layout");
    let c = tree.nodes()[0].content;
    assert_eq!(
        c,
        rect(100.0, 100.0, 0.0, 0.0),
        "dồn vào góc dưới-phải của rect"
    );
    assert_all_finite(&tree);
}

#[test]
fn paint_placeholder_draws_one_background_rect_and_survives_empty_layouts() {
    let theme = Theme::dark();
    // Từ U4, `paint` vẽ cả Label/Button/Panel: cột rỗng không có widget nào nhìn thấy nên chỉ còn nền cửa sổ.
    let root = El::column(vec![]);
    let rt = UiRuntime::new();
    let input = PaintInput::new(&theme, 1.0);
    let tree = run_layout(&root, Size::new(80.0, 40.0), 1.0).expect("layout");
    let list = paint(&root, &tree, &rt, &input).expect("paint");
    assert_eq!(list.len(), 1);
    assert_eq!(
        dump_display_list(&list),
        format!(
            "rect 0.00,0.00 80.00x40.00 fill={} r=0.00 border=none\n",
            hex(theme.colors.background)
        )
    );
    let empty = paint(&root, &LayoutTree::default(), &rt, &input).expect("paint rỗng");
    assert!(empty.is_empty());
    let zero = run_layout(&root, Size::new(0.0, 0.0), 1.0).expect("layout");
    assert!(
        paint(&root, &zero, &rt, &input)
            .expect("paint 0")
            .is_empty()
    );
    assert!(input.focused.is_none() && input.window_focused);
}

fn hex(c: Color) -> String {
    let ch = |v: f32| (v * 255.0).round() as u8;
    format!(
        "#{:02X}{:02X}{:02X}{:02X}",
        ch(c.r),
        ch(c.g),
        ch(c.b),
        ch(c.a)
    )
}

// ---------------------------------------------------------------------------------------------
// dump_display_list và assert_golden
// ---------------------------------------------------------------------------------------------

#[test]
fn dump_display_list_matches_golden() {
    let c = |r: u8, g: u8, b: u8| {
        Color::rgb(
            f32::from(r) / 255.0,
            f32::from(g) / 255.0,
            f32::from(b) / 255.0,
        )
    };
    let mut innermost = DisplayList::new();
    innermost.push_rect(RectPrimitive::new(rect(2.0, 2.0, 4.0, 4.0), c(255, 0, 0)));
    let mut inner = DisplayList::new();
    inner.push_text(
        TextPrimitive::new(
            Point::new(12.0, 9.0),
            "pwsh \"Việt\"",
            c(0xE8, 0xE8, 0xE8),
            TextStyle::new(14.0),
        )
        .with_spans(vec![
            Span::new(0..4).with_color(c(255, 0, 0)),
            Span::new(6..7).with_size(20.0),
        ])
        .expect("span hợp lệ"),
    );
    inner.push_clip(
        ClipGroup::new(ClipShape::Rect(rect(1.0, 1.0, 8.0, 8.0)), innermost).expect("clip trong"),
    );
    let mut viewport_content = DisplayList::new();
    viewport_content.push_rect(RectPrimitive::new(rect(0.0, 0.0, 10.0, 10.0), Color::WHITE));
    let mut list = DisplayList::new();
    list.push_rect(
        RectPrimitive::new(rect(0.0, 0.0, 1280.0, 36.0), c(0x1E, 0x1E, 0x1E))
            .rounded(6.0)
            .bordered(1.0, Color::new(0.0, 0.0, 1.0, 0.5)),
    );
    list.push_clip(
        ClipGroup::new(ClipShape::Rect(rect(0.0, 36.0, 1040.0, 660.0)), inner).expect("clip ngoài"),
    );
    list.push_viewport(ViewportPrimitive::new(
        rect(0.0, 700.0, 10.0, 10.0),
        Color::BLACK,
        viewport_content,
    ));
    assert_golden(
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/skel/dump.txt"),
        &dump_display_list(&list),
    );
}

#[test]
fn dump_display_list_of_empty_list_is_empty() {
    assert_eq!(dump_display_list(&DisplayList::new()), "");
}

// ---------------------------------------------------------------------------------------------
// FakeHost
// ---------------------------------------------------------------------------------------------

#[test]
fn fake_host_fires_virtual_timers_in_deadline_then_creation_order() {
    let mut host = FakeHost::new();
    let a = host.set_timer_after(Duration::from_millis(30)).expect("a");
    let b = host
        .request_redraw_after(Duration::from_millis(10))
        .expect("b");
    let c = host.set_timer_after(Duration::from_millis(10)).expect("c");
    assert_eq!(host.pending_timers(), 3);
    assert!(host.advance(Duration::from_millis(9)).is_empty());
    assert_eq!(
        host.advance(Duration::from_millis(1)),
        vec![FiredTimer::Redraw(b), FiredTimer::Notify(c)]
    );
    assert_eq!(
        host.advance(Duration::from_millis(100)),
        vec![FiredTimer::Notify(a)]
    );
    assert!(
        host.advance(Duration::from_secs(10)).is_empty(),
        "mỗi hẹn bắn một lần"
    );
    assert_eq!(host.pending_timers(), 0);
}

#[test]
fn fake_host_time_is_virtual_and_only_moves_on_advance() {
    let mut host = FakeHost::new();
    let t0 = host.now();
    assert_eq!(host.now(), t0);
    host.advance(Duration::from_secs(3));
    assert_eq!(host.now() - t0, Duration::from_secs(3));
}

#[test]
fn fake_host_cancel_and_unique_ids() {
    let mut host = FakeHost::new();
    let ids = [
        host.set_timer_after(Duration::from_millis(5)).expect("1"),
        host.request_redraw_after(Duration::from_millis(5))
            .expect("2"),
        host.set_timer_after(Duration::from_millis(5)).expect("3"),
    ];
    assert!(ids[0] != ids[1] && ids[1] != ids[2] && ids[0] != ids[2]);
    assert!(host.cancel_timer(ids[1]));
    assert!(!host.cancel_timer(ids[1]), "huỷ lần hai là false");
    assert_eq!(
        host.advance(Duration::from_millis(5)),
        vec![FiredTimer::Notify(ids[0]), FiredTimer::Notify(ids[2])]
    );
    assert!(!host.cancel_timer(ids[0]), "đã bắn thì không huỷ được");
}

#[test]
fn fake_host_records_commands_through_the_trait() {
    let mut host = FakeHost::new();
    let ui: &mut dyn UiHost = &mut host;
    assert!(ui.proxy().is_none());
    ui.request_redraw();
    ui.set_cursor(CursorIcon::Text);
    ui.set_redraw_mode(RedrawMode::Continuous);
    ui.set_ime_cursor_area(rect(1.0, 2.0, 3.0, 4.0))
        .expect("vùng hợp lệ");
    ui.draw(DisplayList::new());
    ui.exit();
    assert!(host.take_redraw_request());
    assert!(!host.take_redraw_request(), "lấy xong thì xoá cờ");
    assert_eq!(host.cursor(), CursorIcon::Text);
    assert_eq!(host.redraw_mode(), RedrawMode::Continuous);
    assert_eq!(host.ime_area(), Some(rect(1.0, 2.0, 3.0, 4.0)));
    assert!(host.pending_draw().is_some());
    assert!(host.exited());
}

#[test]
fn fake_host_draw_keeps_only_the_last_list_per_event() {
    let mut host = FakeHost::new();
    assert!(host.pending_draw().is_none() && host.take_draw().is_none());
    let mut first = DisplayList::new();
    first.push_rect(RectPrimitive::new(rect(0.0, 0.0, 1.0, 1.0), Color::WHITE));
    let mut second = DisplayList::new();
    second.push_rect(RectPrimitive::new(rect(0.0, 0.0, 2.0, 2.0), Color::BLACK));
    let ui: &mut dyn UiHost = &mut host;
    ui.draw(first.clone());
    ui.draw(second.clone());
    assert_eq!(host.pending_draw(), Some(&second), "lệnh vẽ cuối thắng");
    assert_eq!(host.take_draw(), Some(second));
    assert!(host.pending_draw().is_none(), "lấy xong thì xoá");
    assert!(host.take_draw().is_none());
}

#[test]
fn fake_host_end_event_presents_only_on_redraw_requested() {
    let mut list = DisplayList::new();
    list.push_rect(RectPrimitive::new(rect(0.0, 0.0, 1.0, 1.0), Color::WHITE));

    // Ngoài RedrawRequested: không present, danh sách bị bỏ, hẹn một redraw (như `settle()` của engine).
    let mut host = FakeHost::new();
    UiHost::draw(&mut host, list.clone());
    assert_eq!(host.end_event(&PlatformEvent::Woken), None);
    assert!(host.take_redraw_request(), "engine hẹn một RedrawRequested");
    assert!(
        host.pending_draw().is_none(),
        "danh sách bị bỏ, không để lại"
    );
    assert_eq!(host.end_event(&PlatformEvent::RedrawRequested), None);

    // Trong RedrawRequested: present lần draw cuối, không đặt thêm yêu cầu redraw.
    let mut last = DisplayList::new();
    last.push_rect(RectPrimitive::new(rect(0.0, 0.0, 2.0, 2.0), Color::BLACK));
    UiHost::draw(&mut host, list.clone());
    UiHost::draw(&mut host, last.clone());
    assert_eq!(host.end_event(&PlatformEvent::RedrawRequested), Some(last));
    assert!(!host.take_redraw_request());
    assert!(host.pending_draw().is_none());

    // Không có draw: không present, không yêu cầu redraw, kể cả ngoài RedrawRequested.
    assert_eq!(host.end_event(&PlatformEvent::Woken), None);
    assert!(!host.take_redraw_request());
}

#[test]
fn fake_host_defaults_and_ime_validation() {
    let mut host = FakeHost::default();
    assert_eq!(host.cursor(), CursorIcon::Default);
    assert_eq!(host.redraw_mode(), RedrawMode::OnDemand);
    assert!(host.ime_area().is_none() && !host.exited() && host.pending_draw().is_none());
    for bad in [
        rect(f32::NAN, 0.0, 1.0, 1.0),
        rect(0.0, 0.0, -1.0, 1.0),
        rect(0.0, f32::INFINITY, 1.0, 1.0),
    ] {
        assert!(host.set_ime_cursor_area(bad).is_err(), "{bad:?}");
    }
    assert!(host.ime_area().is_none(), "vùng sai không được áp dụng");
}

#[test]
fn fake_host_measures_with_the_injected_measure() {
    let style = TextStyle::new(10.0);
    let mut default = FakeHost::new();
    assert_eq!(default.measure_text("abcd", &style), Size::new(20.0, 12.5));
    let mut wide = FakeHost::with_measure(FixedAdvanceMeasure::new(1.0));
    assert_eq!(wide.measure_text("abcd", &style), Size::new(40.0, 12.5));
}

#[test]
fn dyn_ui_host_and_fake_host_can_drive_layout_and_trees_can_be_built_by_hand() {
    use macon_ui::layouts::{LayoutNode, LayoutTree, TextMeasure};
    use macon_ui::testing::FakeHost;

    // `FakeHost` và `&mut dyn UiHost` đều đo chữ được như một `TextMeasure`.
    fn as_measure<M: TextMeasure + ?Sized>(m: &mut M) -> f32 {
        m.measure("abcd", &TextStyle::new(14.0)).width
    }
    let mut host = FakeHost::new();
    let direct = as_measure(&mut host);
    let dynamic = as_measure(&mut host as &mut dyn UiHost);
    assert!(direct > 0.0);
    assert_eq!(direct, dynamic);

    // Dựng tay một cây layout cho test vẽ/sự kiện.
    let rect = Rect::new(Point::new(0.0, 0.0), Size::new(10.0, 5.0));
    let node = LayoutNode::new(WidgetId::root(), "Column", rect);
    let tree = LayoutTree::from_nodes(vec![node.clone()]);
    assert_eq!(tree.nodes().len(), 1);
    assert_eq!(tree.nodes()[0], node);
}
