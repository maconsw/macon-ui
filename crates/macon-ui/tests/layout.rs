//! Test của thuật toán layout flex một trục (U3): bảng ca có đáp số tính tay, snap pixel, bất biến trên cây
//! ngẫu nhiên xác định (xorshift tự viết, không thêm crate) và bench `#[ignore]`.
//!
//! Đo chữ bằng `FixedAdvanceMeasure::default()` (0,5 em mỗi ký tự) với theme tối: cỡ chữ `body` 14 dp nên
//! mỗi ký tự rộng 7 dp, mỗi dòng cao 17,5 dp; `spacing.md` = 12, `spacing.xs` = 4.

use std::time::Instant;

use macon_ui::components::{Element, TextRole};
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::text::TextStyle;
use macon_ui::id::WidgetId;
use macon_ui::layouts::{
    Align, FixedAdvanceMeasure, Insets, Justify, LayoutError, LayoutInput, LayoutTree, Length,
    MAX_DIMENSION, TextMeasure, layout,
};
use macon_ui::runtime::{ReconcileError, UiRuntime, resolve_ids};
use macon_ui::themes::Theme;

type El = Element<()>;

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::new(Point::new(x, y), Size::new(w, h))
}

fn try_lay(root: &El, vw: f32, vh: f32, scale: f32) -> Result<LayoutTree, LayoutError> {
    let theme = Theme::dark();
    let input = LayoutInput::new(Size::new(vw, vh), scale, &theme);
    layout(
        root,
        &input,
        &mut FixedAdvanceMeasure::default(),
        &UiRuntime::new(),
    )
}

fn lay(root: &El, vw: f32, vh: f32, scale: f32) -> LayoutTree {
    try_lay(root, vw, vh, scale).expect("layout")
}

/// Hộp cỡ cố định không con.
fn bx(w: f32, h: f32) -> El {
    El::panel(vec![])
        .width(Length::Fixed(w))
        .height(Length::Fixed(h))
}

/// Hộp cao 10, rộng `Fill(weight)`.
fn fillw(weight: f32) -> El {
    El::stack(vec![])
        .width(Length::Fill(weight))
        .height(Length::Fixed(10.0))
}

/// Hộp rộng 20, cao `Fill(weight)`.
fn fillh(weight: f32) -> El {
    El::stack(vec![])
        .width(Length::Fixed(20.0))
        .height(Length::Fill(weight))
}

fn no_max() -> f32 {
    f32::INFINITY
}

/// Mỗi ca là một test: so `rect` của các nút từ số 1 trở đi (nút 0 là gốc) theo thứ tự duyệt trước.
macro_rules! case {
    ($name:ident, $root:expr, ($vw:expr, $vh:expr), $scale:expr, [$( ($x:expr, $y:expr, $w:expr, $h:expr) ),+ $(,)?]) => {
        #[test]
        fn $name() {
            let root: El = $root;
            let tree = lay(&root, $vw, $vh, $scale);
            let want: Vec<Rect> = vec![$(rect($x, $y, $w, $h)),+];
            for (i, want) in want.iter().enumerate() {
                assert_eq!(tree.nodes()[i + 1].rect, *want, "nút số {}", i + 1);
            }
        }
    };
}

// ---------------------------------------------------------------------------------------------
// Row
// ---------------------------------------------------------------------------------------------

case!(
    row_fixed_children_run_left_to_right,
    El::row(vec![bx(20.0, 10.0), bx(30.0, 10.0), bx(40.0, 10.0)]),
    (200.0, 100.0),
    1.0,
    [
        (0.0, 0.0, 20.0, 10.0),
        (20.0, 0.0, 30.0, 10.0),
        (50.0, 0.0, 40.0, 10.0)
    ]
);

case!(
    row_gap_separates_children,
    El::row(vec![bx(20.0, 10.0), bx(30.0, 10.0), bx(40.0, 10.0)]).gap(5.0),
    (200.0, 100.0),
    1.0,
    [
        (0.0, 0.0, 20.0, 10.0),
        (25.0, 0.0, 30.0, 10.0),
        (60.0, 0.0, 40.0, 10.0)
    ]
);

case!(
    row_padding_offsets_the_content,
    El::row(vec![bx(20.0, 10.0), bx(30.0, 10.0)]).padding(Insets::all(10.0)),
    (200.0, 100.0),
    1.0,
    [(10.0, 10.0, 20.0, 10.0), (30.0, 10.0, 30.0, 10.0)]
);

case!(
    row_justify_center,
    El::row(vec![bx(20.0, 10.0), bx(30.0, 10.0), bx(40.0, 10.0)]).justify(Justify::Center),
    (200.0, 100.0),
    1.0,
    [
        (55.0, 0.0, 20.0, 10.0),
        (75.0, 0.0, 30.0, 10.0),
        (105.0, 0.0, 40.0, 10.0)
    ]
);

case!(
    row_justify_end,
    El::row(vec![bx(20.0, 10.0), bx(30.0, 10.0), bx(40.0, 10.0)]).justify(Justify::End),
    (200.0, 100.0),
    1.0,
    [
        (110.0, 0.0, 20.0, 10.0),
        (130.0, 0.0, 30.0, 10.0),
        (160.0, 0.0, 40.0, 10.0)
    ]
);

case!(
    row_justify_space_between,
    El::row(vec![bx(20.0, 10.0), bx(30.0, 10.0), bx(40.0, 10.0)]).justify(Justify::SpaceBetween),
    (200.0, 100.0),
    1.0,
    [
        (0.0, 0.0, 20.0, 10.0),
        (75.0, 0.0, 30.0, 10.0),
        (160.0, 0.0, 40.0, 10.0)
    ]
);

case!(
    row_space_between_with_one_child_stays_at_start,
    El::row(vec![bx(20.0, 10.0)]).justify(Justify::SpaceBetween),
    (200.0, 100.0),
    1.0,
    [(0.0, 0.0, 20.0, 10.0)]
);

case!(
    row_align_center_centres_on_the_cross_axis,
    El::row(vec![bx(20.0, 10.0), bx(20.0, 20.0)]).align(Align::Center),
    (200.0, 100.0),
    1.0,
    [(0.0, 45.0, 20.0, 10.0), (20.0, 40.0, 20.0, 20.0)]
);

case!(
    row_align_end_sits_on_the_bottom,
    El::row(vec![bx(20.0, 10.0), bx(20.0, 20.0)]).align(Align::End),
    (200.0, 100.0),
    1.0,
    [(0.0, 90.0, 20.0, 10.0), (20.0, 80.0, 20.0, 20.0)]
);

case!(
    row_align_stretch_grows_hug_children_but_not_fixed_ones,
    El::row(vec![
        El::stack(vec![]).width(Length::Fixed(20.0)),
        bx(20.0, 10.0)
    ])
    .align(Align::Stretch),
    (200.0, 100.0),
    1.0,
    [(0.0, 0.0, 20.0, 100.0), (20.0, 0.0, 20.0, 10.0)]
);

case!(
    row_fill_weights_split_the_free_width,
    El::row(vec![fillw(1.0), fillw(3.0)]),
    (200.0, 100.0),
    1.0,
    [(0.0, 0.0, 50.0, 10.0), (50.0, 0.0, 150.0, 10.0)]
);

case!(
    row_fill_shares_what_fixed_children_and_gaps_leave,
    El::row(vec![bx(40.0, 10.0), fillw(1.0), fillw(1.0)]).gap(10.0),
    (200.0, 100.0),
    1.0,
    [
        (0.0, 0.0, 40.0, 10.0),
        (50.0, 0.0, 70.0, 10.0),
        (130.0, 0.0, 70.0, 10.0)
    ]
);

case!(
    row_fill_respects_max_and_hands_the_rest_on,
    El::row(vec![
        fillw(1.0).max_size(Size::new(30.0, no_max())),
        fillw(1.0)
    ]),
    (200.0, 100.0),
    1.0,
    [(0.0, 0.0, 30.0, 10.0), (30.0, 0.0, 170.0, 10.0)]
);

case!(
    row_fill_respects_min_and_hands_the_rest_on,
    El::row(vec![fillw(1.0).min_size(Size::new(150.0, 0.0)), fillw(1.0)]),
    (200.0, 100.0),
    1.0,
    [(0.0, 0.0, 150.0, 10.0), (150.0, 0.0, 50.0, 10.0)]
);

case!(
    row_fill_makes_justify_irrelevant,
    El::row(vec![fillw(1.0)]).justify(Justify::End),
    (200.0, 100.0),
    1.0,
    [(0.0, 0.0, 200.0, 10.0)]
);

case!(
    row_overflow_keeps_fixed_sizes_and_does_not_shrink,
    El::row(vec![bx(150.0, 10.0), bx(150.0, 10.0)]),
    (200.0, 100.0),
    1.0,
    [(0.0, 0.0, 150.0, 10.0), (150.0, 0.0, 150.0, 10.0)]
);

case!(
    row_fill_gets_nothing_when_fixed_children_overflow,
    El::row(vec![bx(250.0, 10.0), fillw(1.0)]),
    (200.0, 100.0),
    1.0,
    [(0.0, 0.0, 250.0, 10.0), (250.0, 0.0, 0.0, 10.0)]
);

case!(
    row_fill_on_the_cross_axis_fills_the_height,
    El::row(vec![
        El::stack(vec![])
            .width(Length::Fixed(10.0))
            .height(Length::Fill(1.0))
    ]),
    (200.0, 100.0),
    1.0,
    [(0.0, 0.0, 10.0, 100.0)]
);

// ---------------------------------------------------------------------------------------------
// Column
// ---------------------------------------------------------------------------------------------

case!(
    column_stacks_top_to_bottom_with_gap,
    El::column(vec![bx(20.0, 10.0), bx(30.0, 20.0)]).gap(4.0),
    (200.0, 100.0),
    1.0,
    [(0.0, 0.0, 20.0, 10.0), (0.0, 14.0, 30.0, 20.0)]
);

case!(
    column_fill_weights_split_the_free_height,
    El::column(vec![bx(20.0, 10.0), fillh(1.0), fillh(2.0)]),
    (200.0, 100.0),
    1.0,
    [
        (0.0, 0.0, 20.0, 10.0),
        (0.0, 10.0, 20.0, 30.0),
        (0.0, 40.0, 20.0, 60.0)
    ]
);

case!(
    column_justify_space_between,
    El::column(vec![bx(20.0, 10.0), bx(20.0, 10.0), bx(20.0, 10.0)]).justify(Justify::SpaceBetween),
    (200.0, 100.0),
    1.0,
    [
        (0.0, 0.0, 20.0, 10.0),
        (0.0, 45.0, 20.0, 10.0),
        (0.0, 90.0, 20.0, 10.0)
    ]
);

case!(
    column_justify_center,
    El::column(vec![bx(20.0, 10.0)]).justify(Justify::Center),
    (200.0, 100.0),
    1.0,
    [(0.0, 45.0, 20.0, 10.0)]
);

case!(
    column_justify_end,
    El::column(vec![bx(20.0, 10.0)]).justify(Justify::End),
    (200.0, 100.0),
    1.0,
    [(0.0, 90.0, 20.0, 10.0)]
);

case!(
    column_align_center,
    El::column(vec![bx(100.0, 10.0)]).align(Align::Center),
    (200.0, 100.0),
    1.0,
    [(50.0, 0.0, 100.0, 10.0)]
);

case!(
    column_align_end,
    El::column(vec![bx(100.0, 10.0)]).align(Align::End),
    (200.0, 100.0),
    1.0,
    [(100.0, 0.0, 100.0, 10.0)]
);

case!(
    column_align_stretch_widens_hug_children,
    El::column(vec![El::stack(vec![]).height(Length::Fixed(10.0))]).align(Align::Stretch),
    (200.0, 100.0),
    1.0,
    [(0.0, 0.0, 200.0, 10.0)]
);

case!(
    fill_weight_zero_takes_only_its_min,
    El::row(vec![fillw(0.0).min_size(Size::new(7.0, 0.0)), fillw(1.0)]),
    (200.0, 100.0),
    1.0,
    [(0.0, 0.0, 7.0, 10.0), (7.0, 0.0, 193.0, 10.0)]
);

case!(
    fill_with_nan_weight_counts_as_zero,
    El::row(vec![fillw(f32::NAN), fillw(1.0)]),
    (200.0, 100.0),
    1.0,
    [(0.0, 0.0, 0.0, 10.0), (0.0, 0.0, 200.0, 10.0)]
);

// ---------------------------------------------------------------------------------------------
// Lồng nhau, Hug, min/max
// ---------------------------------------------------------------------------------------------

case!(
    row_inside_column_hugs_its_children,
    El::column(vec![
        El::row(vec![bx(20.0, 10.0), bx(30.0, 10.0)]).gap(5.0),
        bx(10.0, 10.0)
    ]),
    (200.0, 100.0),
    1.0,
    [
        (0.0, 0.0, 55.0, 10.0),
        (0.0, 0.0, 20.0, 10.0),
        (25.0, 0.0, 30.0, 10.0),
        (0.0, 10.0, 10.0, 10.0)
    ]
);

case!(
    hug_parent_keeps_the_natural_size_of_its_fill_child,
    El::column(vec![El::row(vec![
        El::label("abcd").width(Length::Fill(1.0))
    ])]),
    (200.0, 100.0),
    2.0,
    [(0.0, 0.0, 28.0, 17.5), (0.0, 0.0, 28.0, 17.5)]
);

case!(
    min_size_raises_a_hug_box,
    El::column(vec![El::stack(vec![]).min_size(Size::new(30.0, 20.0))]),
    (200.0, 100.0),
    1.0,
    [(0.0, 0.0, 30.0, 20.0)]
);

case!(
    max_size_caps_a_fixed_box,
    El::column(vec![bx(50.0, 50.0).max_size(Size::new(20.0, 20.0))]),
    (200.0, 100.0),
    1.0,
    [(0.0, 0.0, 20.0, 20.0)]
);

case!(
    min_wins_when_it_exceeds_max,
    El::column(vec![
        bx(10.0, 10.0)
            .min_size(Size::new(30.0, 30.0))
            .max_size(Size::new(5.0, 5.0))
    ]),
    (200.0, 100.0),
    1.0,
    [(0.0, 0.0, 30.0, 30.0)]
);

case!(
    zero_viewport_collapses_fill_and_empty_children,
    El::row(vec![
        El::stack(vec![]).fill(),
        El::stack(vec![]).fill(),
        El::column(vec![])
    ]),
    (0.0, 0.0),
    1.0,
    [
        (0.0, 0.0, 0.0, 0.0),
        (0.0, 0.0, 0.0, 0.0),
        (0.0, 0.0, 0.0, 0.0)
    ]
);

case!(
    zero_viewport_keeps_fixed_children_and_collapses_the_rest,
    El::row(vec![bx(20.0, 10.0), El::stack(vec![]).fill()]),
    (0.0, 0.0),
    1.0,
    [(0.0, 0.0, 20.0, 10.0), (20.0, 0.0, 0.0, 0.0)]
);

// Viewport 0 không xóa sàn chiều cao 32 dp của nút (nút tràn ra ngoài) và `min_size` vẫn thắng.
case!(
    zero_viewport_button_hug_keeps_the_height_floor,
    El::column(vec![El::button("OK", ())]),
    (0.0, 0.0),
    1.0,
    [(0.0, 0.0, 38.0, 32.0)]
);

case!(
    zero_viewport_button_fill_height_keeps_the_height_floor,
    El::column(vec![El::button("OK", ()).height(Length::Fill(1.0))]),
    (0.0, 0.0),
    1.0,
    [(0.0, 0.0, 38.0, 32.0)]
);

case!(
    zero_viewport_fill_child_still_honours_min_size,
    El::row(vec![
        El::stack(vec![]).fill().min_size(Size::new(10.0, 5.0))
    ]),
    (0.0, 0.0),
    1.0,
    [(0.0, 0.0, 10.0, 5.0)]
);

/// Bản đo ghi lại `max_width` được hỏi; khi hỏi `max_width` ≤ 0 thì trả kích thước cố định để thấy
/// chiều cao có lấy từ lần đo lại hay không.
struct WidthRecorder {
    asked: Vec<Option<f32>>,
}

impl TextMeasure for WidthRecorder {
    fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
        self.asked.push(style.max_width);
        match style.max_width {
            Some(w) if w <= 0.0 => Size::new(7.0, 70.0),
            _ => FixedAdvanceMeasure::default().measure(text, style),
        }
    }
}

// Nhãn không rỗng trong nội dung rộng 0 vẫn được đo lại với `max_width` = 0 (hợp đồng đo chữ của `layout`).
#[test]
fn label_in_zero_width_content_is_remeasured_with_zero_max_width() {
    let root = El::column(vec![El::label("aaaa bbbb").wrap(true)]);
    let theme = Theme::dark();
    let input = LayoutInput::new(Size::new(0.0, 100.0), 1.0, &theme);
    let mut measure = WidthRecorder { asked: Vec::new() };
    let tree = layout(&root, &input, &mut measure, &UiRuntime::new()).expect("layout");
    assert!(measure.asked.contains(&Some(0.0)), "{:?}", measure.asked);
    assert_eq!(tree.nodes()[1].rect, rect(0.0, 0.0, 0.0, 70.0));
}

/// Bản đo ghi lại kiểu chữ đầy đủ được hỏi.
struct StyleRecorder {
    asked: Vec<TextStyle>,
}

impl TextMeasure for StyleRecorder {
    fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
        self.asked.push(*style);
        FixedAdvanceMeasure::default().measure(text, style)
    }
}

fn styles_asked(root: &El, vw: f32) -> (Vec<TextStyle>, Theme) {
    let theme = Theme::dark();
    let input = LayoutInput::new(Size::new(vw, 400.0), 1.0, &theme);
    let mut measure = StyleRecorder { asked: Vec::new() };
    layout(root, &input, &mut measure, &UiRuntime::new()).expect("layout");
    (measure.asked, theme)
}

// Hộp đo phải khớp chữ do `paint` vẽ: đo theo `style_for(vai trò)` chứ không phải `body`.
#[test]
fn text_is_measured_with_the_style_of_its_role() {
    for role in [
        TextRole::Caption,
        TextRole::Body,
        TextRole::Title,
        TextRole::Headline,
        TextRole::Mono,
    ] {
        let root = El::column(vec![
            El::label("aaaa").text_role(role),
            El::button("bbbb", ()).text_role(role),
        ]);
        let (asked, theme) = styles_asked(&root, 300.0);
        let want = theme.typography.style_for(role);
        assert_eq!(asked.len(), 2, "{role:?}");
        assert!(asked.iter().all(|s| *s == want), "{role:?}: {asked:?}");
    }
}

// Lần đo lại xuống dòng dùng cùng kiểu chữ của vai trò, chỉ thêm `max_width`; không `wrap` thì không đo lại.
#[test]
fn wrapped_remeasure_keeps_the_role_style_and_needs_wrap() {
    let long = "aaaa bbbb cccc dddd";
    let on = El::column(vec![El::label(long).text_role(TextRole::Title).wrap(true)]);
    let (asked, theme) = styles_asked(&on, 60.0);
    let title = theme.typography.style_for(TextRole::Title);
    assert_eq!(asked.len(), 2);
    assert_eq!(asked[0], title);
    // Kiểm từng trường, không dùng lại builder của mã đang kiểm: lần đo lại chỉ thêm `max_width`.
    assert_eq!(asked[1].size, title.size);
    assert_eq!(asked[1].family, title.family);
    assert_eq!(asked[1].max_width, Some(60.0));

    let off = El::column(vec![El::label(long).text_role(TextRole::Title)]);
    let (asked, _) = styles_asked(&off, 60.0);
    assert_eq!(asked, vec![title]);
}

#[test]
fn zero_viewport_gives_the_root_a_zero_rect() {
    let root = El::row(vec![bx(20.0, 10.0)]);
    let tree = lay(&root, 0.0, 0.0, 1.0);
    assert_eq!(tree.nodes()[0].rect, rect(0.0, 0.0, 0.0, 0.0));
}

// Trọng số là hệ số, không phải chiều dài: tỉ lệ giữa các giá trị hữu hạn lớn được giữ nguyên.
case!(
    fill_weights_above_max_dimension_keep_their_ratio,
    El::row(vec![fillw(1.0e8), fillw(1.0e7)]),
    (1100.0, 100.0),
    1.0,
    [(0.0, 0.0, 1000.0, 10.0), (1000.0, 0.0, 100.0, 10.0)]
);

case!(
    fill_weights_near_f32_max_keep_their_ratio,
    El::row(vec![fillw(f32::MAX), fillw(f32::MAX / 2.0)]),
    (900.0, 100.0),
    1.0,
    [(0.0, 0.0, 600.0, 10.0), (600.0, 0.0, 300.0, 10.0)]
);

// `justify` không có tác dụng khi có con `Fill`, kể cả khi `max` chặn con đó và còn dư chỗ.
case!(
    row_fill_capped_by_max_ignores_justify_end,
    El::row(vec![fillw(1.0).max_size(Size::new(30.0, no_max()))]).justify(Justify::End),
    (200.0, 100.0),
    1.0,
    [(0.0, 0.0, 30.0, 10.0)]
);

case!(
    column_fill_capped_by_max_ignores_justify_end,
    El::column(vec![fillh(1.0).max_size(Size::new(no_max(), 30.0))]).justify(Justify::End),
    (200.0, 100.0),
    1.0,
    [(0.0, 0.0, 20.0, 30.0)]
);

// Cha `Hug` lấy cỡ tự nhiên của con đã kẹp `min`/`max`, nên cha được căn giữa theo bề rộng đã kẹp.
case!(
    hug_parent_uses_the_clamped_width_of_a_fixed_child_over_max,
    El::column(vec![El::column(vec![
        bx(50.0, 10.0).max_size(Size::new(20.0, no_max()))
    ])])
    .align(Align::Center),
    (200.0, 100.0),
    1.0,
    [(90.0, 0.0, 20.0, 10.0), (90.0, 0.0, 20.0, 10.0)]
);

case!(
    hug_parent_uses_the_clamped_width_of_a_fixed_child_under_min,
    El::column(vec![El::column(vec![
        bx(5.0, 10.0).min_size(Size::new(20.0, 0.0))
    ])])
    .align(Align::Center),
    (200.0, 100.0),
    1.0,
    [(90.0, 0.0, 20.0, 10.0), (90.0, 0.0, 20.0, 10.0)]
);

// Ba con `Fill(1)` chia 100: con A bị `max` chặn (vi phạm âm), con B bị `min` nâng (vi phạm dương). Tổng vi
// phạm âm nên chỉ A bị đóng băng (10); B và C chia lại 90 thành 45 + 45. Đóng băng cả B ở 40 sẽ cho C 50.
case!(
    row_fill_freezes_only_the_violators_matching_the_total_sign,
    El::row(vec![
        fillw(1.0).max_size(Size::new(10.0, no_max())),
        fillw(1.0).min_size(Size::new(40.0, 0.0)),
        fillw(1.0)
    ]),
    (100.0, 100.0),
    1.0,
    [
        (0.0, 0.0, 10.0, 10.0),
        (10.0, 0.0, 45.0, 10.0),
        (55.0, 0.0, 45.0, 10.0)
    ]
);

// ---------------------------------------------------------------------------------------------
// Chữ, nút, panel, stack
// ---------------------------------------------------------------------------------------------

case!(
    label_hugs_its_text,
    El::column(vec![El::label("abcd")]),
    (200.0, 100.0),
    2.0,
    [(0.0, 0.0, 28.0, 17.5)]
);

case!(
    label_with_fixed_width_wraps_inside_it,
    El::column(vec![
        El::label("aaaa bbbb cccc")
            .wrap(true)
            .width(Length::Fixed(56.0))
    ]),
    (200.0, 100.0),
    2.0,
    [(0.0, 0.0, 56.0, 52.5)]
);

case!(
    hug_label_shrinks_to_the_parent_and_wraps,
    El::column(vec![El::label("aaaa bbbb cccc").wrap(true)]),
    (56.0, 200.0),
    2.0,
    [(0.0, 0.0, 56.0, 52.5)]
);

case!(
    fill_label_in_a_row_wraps_to_the_remaining_width,
    El::row(vec![
        bx(14.0, 10.0),
        El::label("aaaa bbbb cccc")
            .wrap(true)
            .width(Length::Fill(1.0))
    ]),
    (70.0, 200.0),
    2.0,
    [(0.0, 0.0, 14.0, 10.0), (14.0, 0.0, 56.0, 52.5)]
);

case!(
    button_is_text_plus_padding_with_a_minimum_height,
    El::column(vec![El::button("OK", ())]),
    (200.0, 100.0),
    2.0,
    [(0.0, 0.0, 38.0, 32.0)]
);

case!(
    button_keeps_its_text_width_in_a_narrow_parent,
    El::column(vec![El::button("abcdefghij", ())]),
    (50.0, 100.0),
    2.0,
    [(0.0, 0.0, 94.0, 32.0)]
);

// Nút không co theo cha hẹp, kể cả khi có con: chữ nút không xuống dòng nên co sẽ làm chữ tràn khỏi nút.
case!(
    button_with_a_child_keeps_its_text_width_in_a_narrow_parent,
    El::column(vec![
        El::button("abcdefghij", ()).with_child(bx(10.0, 10.0))
    ]),
    (50.0, 100.0),
    2.0,
    [(0.0, 0.0, 94.0, 32.0), (12.0, 4.0, 10.0, 10.0)]
);

// Sàn chiều cao 32 dp của nút phải được giữ ở mọi trục, kể cả khi cha thấp hơn.
case!(
    button_fill_height_in_a_short_column_keeps_the_minimum,
    El::column(vec![El::button("OK", ()).height(Length::Fill(1.0))]),
    (200.0, 10.0),
    1.0,
    [(0.0, 0.0, 38.0, 32.0)]
);

case!(
    two_fill_height_buttons_in_a_short_column_each_keep_the_minimum,
    El::column(vec![
        El::button("OK", ()).height(Length::Fill(1.0)),
        El::button("OK", ()).height(Length::Fill(3.0))
    ]),
    (200.0, 50.0),
    1.0,
    [(0.0, 0.0, 38.0, 32.0), (0.0, 32.0, 38.0, 32.0)]
);

case!(
    button_fill_height_in_a_tall_column_still_shares_the_free_height,
    El::column(vec![El::button("OK", ()).height(Length::Fill(1.0))]),
    (200.0, 100.0),
    1.0,
    [(0.0, 0.0, 38.0, 100.0)]
);

case!(
    button_stretched_in_a_short_row_keeps_the_minimum,
    El::row(vec![El::button("OK", ())]).align(Align::Stretch),
    (200.0, 10.0),
    1.0,
    [(0.0, 0.0, 38.0, 32.0)]
);

case!(
    button_fill_height_in_a_short_row_keeps_the_minimum,
    El::row(vec![El::button("OK", ()).height(Length::Fill(1.0))]),
    (200.0, 10.0),
    1.0,
    [(0.0, 0.0, 38.0, 32.0)]
);

case!(
    button_fill_height_in_a_short_stack_keeps_the_minimum,
    El::stack(vec![El::button("OK", ()).height(Length::Fill(1.0))]),
    (200.0, 10.0),
    1.0,
    [(0.0, 0.0, 38.0, 32.0)]
);

// `max` tường minh thắng sàn mặc định (như `Hug`); `Fixed` không bị sàn đụng tới.
case!(
    button_explicit_max_beats_the_minimum_height_when_filling,
    El::column(vec![
        El::button("OK", ())
            .height(Length::Fill(1.0))
            .max_size(Size::new(no_max(), 20.0))
    ]),
    (200.0, 10.0),
    1.0,
    [(0.0, 0.0, 38.0, 20.0)]
);

case!(
    button_fixed_height_and_explicit_padding_are_respected,
    El::column(vec![
        El::button("OK", ())
            .padding(Insets::ZERO)
            .height(Length::Fixed(20.0))
    ]),
    (200.0, 100.0),
    2.0,
    [(0.0, 0.0, 14.0, 20.0)]
);

case!(
    button_without_padding_still_gets_the_minimum_height,
    El::column(vec![El::button("OK", ()).padding(Insets::ZERO)]),
    (200.0, 100.0),
    2.0,
    [(0.0, 0.0, 14.0, 32.0)]
);

case!(
    panel_has_default_padding,
    El::column(vec![El::panel(vec![bx(10.0, 10.0)])]),
    (200.0, 100.0),
    1.0,
    [(0.0, 0.0, 34.0, 34.0), (12.0, 12.0, 10.0, 10.0)]
);

case!(
    panel_explicit_zero_padding_removes_the_default,
    El::column(vec![El::panel(vec![bx(10.0, 10.0)]).padding(Insets::ZERO)]),
    (200.0, 100.0),
    1.0,
    [(0.0, 0.0, 10.0, 10.0), (0.0, 0.0, 10.0, 10.0)]
);

case!(
    stack_overlays_children_and_aligns_them,
    El::column(vec![
        El::stack(vec![bx(20.0, 10.0), bx(30.0, 30.0)])
            .align(Align::Center)
            .justify(Justify::Center)
    ]),
    (200.0, 100.0),
    1.0,
    [
        (0.0, 0.0, 30.0, 30.0),
        (5.0, 10.0, 20.0, 10.0),
        (0.0, 0.0, 30.0, 30.0)
    ]
);

case!(
    stack_fill_child_covers_the_content,
    El::column(vec![El::stack(vec![
        bx(30.0, 30.0),
        El::stack(vec![]).fill()
    ])]),
    (200.0, 100.0),
    1.0,
    [
        (0.0, 0.0, 30.0, 30.0),
        (0.0, 0.0, 30.0, 30.0),
        (0.0, 0.0, 30.0, 30.0)
    ]
);

// ---------------------------------------------------------------------------------------------
// Các trường khác của LayoutNode và lỗi
// ---------------------------------------------------------------------------------------------

#[test]
fn root_fills_the_viewport_whatever_its_own_props() {
    let root = El::row(vec![bx(5.0, 5.0)])
        .width(Length::Fixed(10.0))
        .height(Length::Hug)
        .max_size(Size::new(20.0, 20.0));
    let tree = lay(&root, 300.0, 200.0, 1.0);
    assert_eq!(tree.nodes()[0].rect, rect(0.0, 0.0, 300.0, 200.0));
}

#[test]
fn node_order_matches_resolve_ids_and_parents_are_consistent() {
    let root = El::column(vec![
        El::row(vec![El::label("a"), El::label("b").with_key("k")]),
        El::panel(vec![El::button("c", ())]),
    ]);
    let tree = lay(&root, 320.0, 200.0, 1.0);
    let ids = resolve_ids(&root).expect("ids");
    assert_eq!(tree.len(), ids.len());
    for (i, (node, id)) in tree.nodes().iter().zip(&ids).enumerate() {
        assert_eq!((&node.id, node.tag), (&id.id, id.tag));
        assert!(node.parent.is_none_or(|p| p < i));
    }
    assert_eq!(tree.nodes()[2].depth, 2);
    assert!(tree.get(&WidgetId::root().positional_child(9)).is_none());
}

#[test]
fn content_is_the_rect_minus_padding() {
    let root = El::column(vec![bx(10.0, 10.0)]).padding(Insets::new(1.0, 2.0, 3.0, 4.0));
    let tree = lay(&root, 100.0, 50.0, 1.0);
    assert_eq!(tree.nodes()[0].content, rect(4.0, 1.0, 94.0, 46.0));
}

#[test]
fn content_size_reports_overflow_from_the_content_origin() {
    let root = El::row(vec![bx(150.0, 10.0), bx(150.0, 40.0)])
        .padding(Insets::all(5.0))
        .gap(10.0);
    let tree = lay(&root, 200.0, 100.0, 1.0);
    let n = &tree.nodes()[0];
    assert_eq!(n.content, rect(5.0, 5.0, 190.0, 90.0));
    assert_eq!(n.content_size, Size::new(310.0, 40.0));
    assert!(n.content_size.width > n.content.size.width);
}

#[test]
fn measured_is_the_natural_size_with_padding_before_length_and_clamps() {
    let root = El::column(vec![
        El::column(vec![El::label("abcd")])
            .padding(Insets::all(2.0))
            .width(Length::Fixed(100.0))
            .max_size(Size::new(50.0, no_max())),
    ]);
    let tree = lay(&root, 300.0, 200.0, 2.0);
    let inner = &tree.nodes()[1];
    assert_eq!(inner.measured, Size::new(32.0, 21.5));
    assert_eq!(inner.rect.size.width, 50.0);
}

#[test]
fn scroll_view_clips_and_exposes_the_overflowing_content_size() {
    let root = El::column(vec![
        El::scroll_view(vec![bx(20.0, 100.0)]).height(Length::Fixed(50.0)),
        bx(5.0, 5.0),
    ]);
    let tree = lay(&root, 200.0, 200.0, 1.0);
    let n = tree.nodes();
    assert_eq!(n[1].rect, rect(0.0, 0.0, 20.0, 50.0));
    assert_eq!(n[1].clip, Some(n[1].rect));
    assert_eq!(n[1].content_size, Size::new(20.0, 100.0));
    assert_eq!(n[2].clip, n[1].clip, "con thừa kế clip");
    assert_eq!(n[3].clip, None);
    assert_eq!(
        n[3].rect.origin.y, 50.0,
        "anh em xếp sau rect, không sau nội dung"
    );
}

#[test]
fn scroll_view_is_a_column_inside() {
    let root = El::scroll_view(vec![bx(10.0, 10.0), bx(10.0, 10.0)]).gap(2.0);
    let tree = lay(&root, 100.0, 100.0, 1.0);
    assert_eq!(tree.nodes()[2].rect, rect(0.0, 12.0, 10.0, 10.0));
}

#[test]
fn label_children_are_stacked_inside_its_content() {
    let root = El::column(vec![
        El::label("ab")
            .with_child(bx(30.0, 30.0))
            .padding(Insets::all(1.0)),
    ]);
    let tree = lay(&root, 200.0, 100.0, 2.0);
    assert_eq!(tree.nodes()[1].rect, rect(0.0, 0.0, 32.0, 32.0));
    assert_eq!(tree.nodes()[2].rect, rect(1.0, 1.0, 30.0, 30.0));
}

#[test]
fn duplicate_keys_are_reported() {
    let root = El::column(vec![
        El::label("a").with_key("k"),
        El::label("b").with_key("k"),
    ]);
    assert!(matches!(
        try_lay(&root, 10.0, 10.0, 1.0),
        Err(LayoutError::Reconcile(ReconcileError::DuplicateKey { .. }))
    ));
}

#[test]
fn invalid_viewports_are_rejected_and_zero_is_fine() {
    let root = El::column(vec![El::label("x"), bx(10.0, 10.0)]);
    for bad in [
        (f32::NAN, 10.0),
        (10.0, f32::INFINITY),
        (-1.0, 10.0),
        (MAX_DIMENSION * 2.0, 10.0),
    ] {
        assert!(
            matches!(
                try_lay(&root, bad.0, bad.1, 1.0),
                Err(LayoutError::InvalidViewport(_))
            ),
            "{bad:?}"
        );
    }
    let zero = lay(&root, 0.0, 0.0, 1.0);
    assert_all_sane(&zero);
}

#[test]
fn deep_trees_do_not_overflow_the_stack() {
    let mut node = El::label("leaf");
    for _ in 0..800 {
        node = El::column(vec![node]);
    }
    let tree = lay(&node, 100.0, 100.0, 1.0);
    assert_eq!(tree.len(), 801);
    assert_eq!(tree.nodes()[800].depth, 800);
}

#[test]
fn hostile_props_stay_finite() {
    let root = El::column(vec![
        bx(f32::NAN, f32::INFINITY),
        El::label("x")
            .width(Length::Fill(f32::NAN))
            .min_size(Size::new(f32::NAN, -5.0)),
        bx(3.0e38, 3.0e38).min_size(Size::new(3.0e38, 3.0e38)),
        El::row(vec![fillw(f32::INFINITY), fillw(f32::MAX)]).gap(f32::MAX),
    ])
    .padding(Insets::all(f32::NAN))
    .gap(f32::NAN);
    for scale in [1.0, 1.5, f32::NAN, 0.0, f32::MAX] {
        assert_all_sane(&lay(&root, 100.0, 100.0, scale));
    }
}

#[test]
fn layout_is_deterministic() {
    let root = random_tree(&mut Rng(0x1234_5678_9abc_def1), 0);
    assert_eq!(lay(&root, 321.0, 123.0, 1.5), lay(&root, 321.0, 123.0, 1.5));
}

// ---------------------------------------------------------------------------------------------
// Snap pixel
// ---------------------------------------------------------------------------------------------

fn snapped_tree() -> El {
    El::column(vec![
        El::row(vec![
            El::label("abc def ghi").wrap(true).width(Length::Fill(1.0)),
            bx(10.3, 7.7),
            El::button("x", ()),
        ])
        .gap(3.3)
        .padding(Insets::all(2.1)),
        El::panel(vec![fillh(1.0), fillh(2.0), bx(9.9, 4.4)]).gap(1.7),
        El::scroll_view(vec![bx(33.3, 21.1)]).height(Length::Fixed(17.3)),
    ])
    .gap(0.9)
}

fn assert_on_grid(v: f32, scale: f32, what: &str) {
    let p = v * scale;
    let tol = 1e-3f32.max(p.abs() * 1e-6);
    assert!(
        (p - p.round()).abs() < tol,
        "{what}: {v} * {scale} = {p} không phải số nguyên"
    );
}

#[test]
fn layout_edges_are_pixel_snapped() {
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let tree = lay(&snapped_tree(), 211.7, 187.3, scale);
        for n in tree.nodes() {
            for (r, name) in [
                (Some(n.rect), "rect"),
                (Some(n.content), "content"),
                (n.clip, "clip"),
            ] {
                let Some(r) = r else { continue };
                assert_on_grid(r.origin.x, scale, name);
                assert_on_grid(r.origin.y, scale, name);
                assert_on_grid(r.origin.x + r.size.width, scale, name);
                assert_on_grid(r.origin.y + r.size.height, scale, name);
            }
        }
    }
}

#[test]
fn snapped_siblings_touch_without_gaps_or_overlap() {
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let root = El::row(vec![fillw(1.0), fillw(1.0), fillw(1.0)]);
        let tree = lay(&root, 100.0, 10.0, scale);
        let n = tree.nodes();
        for w in n[1..].windows(2) {
            let right = w[0].rect.origin.x + w[0].rect.size.width;
            assert!(
                (right - w[1].rect.origin.x).abs() < 1e-3,
                "scale {scale}: {right} và {}",
                w[1].rect.origin.x
            );
        }
        let last = &n[3];
        assert!((last.rect.origin.x + last.rect.size.width - 100.0).abs() < 1e-3);
    }
}

// ---------------------------------------------------------------------------------------------
// Cây ngẫu nhiên xác định
// ---------------------------------------------------------------------------------------------

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    /// Số thực trong `[0, max)` với bước 0,25.
    fn float(&mut self, max: f32) -> f32 {
        (self.below((max * 4.0) as u64 + 1) as f32) * 0.25
    }
}

fn random_length(rng: &mut Rng) -> Length {
    match rng.below(10) {
        0..=3 => Length::Hug,
        4..=6 => Length::Fixed(rng.float(120.0)),
        _ => Length::Fill(rng.float(3.0)),
    }
}

fn random_tree(rng: &mut Rng, depth: u32) -> El {
    const WORDS: [&str; 6] = ["a", "bb", "ccc", "dddd", "eeeee", "ffffffff"];
    let kind = rng.below(if depth >= 4 { 2 } else { 7 });
    let mut el = match kind {
        0 | 1 => {
            let words = rng.below(7) as usize;
            let text: Vec<&str> = (0..words).map(|_| WORDS[rng.below(6) as usize]).collect();
            let text = text.join(" ");
            if rng.below(2) == 0 {
                El::label(text).wrap(true)
            } else {
                El::button(text, ())
            }
        }
        _ => {
            let count = rng.below(5) as usize;
            let kids: Vec<El> = (0..count).map(|_| random_tree(rng, depth + 1)).collect();
            match kind {
                2 => El::row(kids),
                3 => El::column(kids),
                4 => El::stack(kids),
                5 => El::panel(kids),
                _ => El::scroll_view(kids),
            }
        }
    };
    el = el.width(random_length(rng)).height(random_length(rng));
    if rng.below(5) == 0 {
        el = el.min_size(Size::new(rng.float(50.0), rng.float(50.0)));
    }
    if rng.below(5) == 0 {
        el = el.max_size(Size::new(rng.float(200.0) + 5.0, rng.float(200.0) + 5.0));
    }
    if rng.below(3) == 0 {
        el = el.padding(Insets::new(
            rng.float(12.0),
            rng.float(12.0),
            rng.float(12.0),
            rng.float(12.0),
        ));
    }
    el = el.gap(rng.float(8.0));
    el = el.align(match rng.below(4) {
        0 => Align::Start,
        1 => Align::Center,
        2 => Align::End,
        _ => Align::Stretch,
    });
    el.justify(match rng.below(4) {
        0 => Justify::Start,
        1 => Justify::Center,
        2 => Justify::End,
        _ => Justify::SpaceBetween,
    })
}

fn assert_all_sane(tree: &LayoutTree) {
    for n in tree.nodes() {
        let mut rects = vec![n.rect, n.content];
        rects.extend(n.clip);
        for r in rects {
            for v in [r.origin.x, r.origin.y, r.size.width, r.size.height] {
                assert!(v.is_finite(), "không hữu hạn: {n:?}");
            }
            assert!(r.size.width >= 0.0 && r.size.height >= 0.0, "âm: {n:?}");
        }
        for v in [
            n.measured.width,
            n.measured.height,
            n.content_size.width,
            n.content_size.height,
        ] {
            assert!(v.is_finite() && v >= 0.0, "không hợp lệ: {n:?}");
        }
    }
}

fn right(r: &Rect) -> f32 {
    r.origin.x + r.size.width
}

fn bottom(r: &Rect) -> f32 {
    r.origin.y + r.size.height
}

fn inside(inner: &Rect, outer: &Rect, tol: f32) -> bool {
    inner.origin.x >= outer.origin.x - tol
        && inner.origin.y >= outer.origin.y - tol
        && right(inner) <= right(outer) + tol
        && bottom(inner) <= bottom(outer) + tol
}

fn check_invariants(tree: &LayoutTree, scale: f32, what: &str) {
    const TOL: f32 = 1e-3;
    assert_all_sane(tree);
    let nodes = tree.nodes();
    let mut extent = vec![(0.0f32, 0.0f32); nodes.len()];
    let mut kids: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    for (i, n) in nodes.iter().enumerate() {
        assert!(
            inside(&n.content, &n.rect, TOL),
            "{what}: content ngoài rect: {n:?}"
        );
        for r in [Some(n.rect), Some(n.content), n.clip]
            .into_iter()
            .flatten()
        {
            assert_on_grid(r.origin.x, scale, what);
            assert_on_grid(r.origin.y, scale, what);
            assert_on_grid(right(&r), scale, what);
            assert_on_grid(bottom(&r), scale, what);
        }
        if let Some(p) = n.parent {
            let parent = &nodes[p];
            kids[p].push(i);
            let o = parent.content.origin;
            extent[p].0 = extent[p].0.max(right(&n.rect) - o.x);
            extent[p].1 = extent[p].1.max(bottom(&n.rect) - o.y);
            if let Some(pc) = parent.clip {
                let c = n.clip.expect("con của vùng cắt phải có clip");
                // Giao rỗng thì không còn gì thấy được; vị trí của hình rỗng không quan trọng.
                let empty = c.size.width <= 0.0 || c.size.height <= 0.0;
                assert!(
                    empty || inside(&c, &pc, TOL),
                    "{what}: clip con ngoài clip cha"
                );
            }
            // Con nằm trong content của cha, hoặc cha báo tràn.
            let fits = inside(&n.rect, &parent.content, TOL);
            let overflow = parent.content_size.width > parent.content.size.width + TOL
                || parent.content_size.height > parent.content.size.height + TOL;
            assert!(
                fits || overflow,
                "{what}: con ngoài content mà không báo tràn"
            );
        }
    }
    for (i, n) in nodes.iter().enumerate() {
        assert!(
            (n.content_size.width - extent[i].0).abs() < TOL
                && (n.content_size.height - extent[i].1).abs() < TOL,
            "{what}: content_size sai ở {n:?}"
        );
        // Anh em kề nhau trong Row/Column/Panel/ScrollView không chồng nhau.
        let horizontal = n.tag == "row";
        let flow = horizontal || matches!(n.tag, "column" | "panel" | "scroll_view");
        if !flow {
            continue;
        }
        for pair in kids[i].windows(2) {
            let (a, b) = (&nodes[pair[0]].rect, &nodes[pair[1]].rect);
            let ok = if horizontal {
                right(a) <= b.origin.x + TOL
            } else {
                bottom(a) <= b.origin.y + TOL
            };
            assert!(ok, "{what}: anh em chồng nhau trong {}: {a:?} {b:?}", n.tag);
        }
    }
}

#[test]
fn fuzz_1000_random_trees_keep_the_invariants() {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let scales = [1.0, 1.25, 1.5, 2.0];
    for case in 0..1000 {
        let root = random_tree(&mut rng, 0);
        let (vw, vh) = (rng.float(400.0), rng.float(400.0));
        let scale = scales[rng.below(4) as usize];
        let what = format!("ca {case} viewport {vw}x{vh} scale {scale}");
        let first = lay(&root, vw, vh, scale);
        let ids = resolve_ids(&root).expect("ids");
        assert_eq!(first.len(), ids.len(), "{what}");
        check_invariants(&first, scale, &what);
        assert_eq!(first, lay(&root, vw, vh, scale), "{what}: không xác định");
    }
}

// ---------------------------------------------------------------------------------------------
// Bench
// ---------------------------------------------------------------------------------------------

#[test]
#[ignore = "bench: chạy với --release --ignored --nocapture"]
fn layout_1000_nodes() {
    // 145 hàng × 7 nút (hàng, nhãn, nút, panel, hai nhãn con, hộp) + 1 gốc = 1016 nút.
    let rows: Vec<El> = (0..145)
        .map(|r| {
            El::row(vec![
                El::label(format!("hàng số {r} với chút chữ để đo"))
                    .wrap(true)
                    .width(Length::Fill(1.0)),
                El::button("Mở", ()),
                El::panel(vec![El::label("x"), El::label("y")]).gap(4.0),
                bx(16.0, 16.0),
            ])
            .gap(8.0)
            .padding(Insets::symmetric(8.0, 4.0))
        })
        .collect();
    let root = El::scroll_view(rows).gap(2.0);
    let theme = Theme::dark();
    let input = LayoutInput::new(Size::new(800.0, 600.0), 1.0, &theme);
    let runtime = UiRuntime::new();
    let mut measure = FixedAdvanceMeasure::default();
    let nodes = layout(&root, &input, &mut measure, &runtime)
        .expect("layout")
        .len();
    let iterations = 200;
    let start = Instant::now();
    for _ in 0..iterations {
        let tree = layout(&root, &input, &mut measure, &runtime).expect("layout");
        std::hint::black_box(tree);
    }
    let per = start.elapsed() / iterations;
    println!("layout_1000_nodes: {nodes} nút, {per:?} mỗi lần layout ({iterations} lần)");
}
