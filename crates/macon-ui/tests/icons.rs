//! Test của bộ icon tạm (U-ICON): vẽ nằm trong `rect`, canh giữa theo số đo chữ, nhãn khác nhau, lưới pixel,
//! rect hỏng và golden. Chạy thuần CPU, không font, không GPU (đo chữ bằng `FixedAdvanceMeasure`).

use std::collections::HashSet;

use macon_ui::engine::display_list::{DisplayList, Primitive, RectPrimitive, TextPrimitive};
use macon_ui::engine::geometry::{Color, Point, Rect, Size};
use macon_ui::engine::text::TextStyle;
use macon_ui::icons::Icon;
use macon_ui::layouts::{FixedAdvanceMeasure, TextMeasure};
use macon_ui::styles::{audit_text_contrast, contrast_ratio};
use macon_ui::testing::{assert_golden, dump_display_list};
use macon_ui::themes::Theme;

const EPS: f32 = 1.0e-3;

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::new(Point::new(x, y), Size::new(w, h))
}

fn paint(icon: Icon, r: Rect, scale: f32) -> DisplayList {
    paint_with(icon, r, scale, &mut FixedAdvanceMeasure::default())
}

fn paint_with(icon: Icon, r: Rect, scale: f32, measure: &mut dyn TextMeasure) -> DisplayList {
    let theme = Theme::light();
    let mut out = DisplayList::new();
    icon.paint_scaled(r, theme.colors.on_surface, &theme, scale, measure, &mut out);
    out
}

/// Số đo cố định cho mọi chữ, bất kể cỡ chữ (để thử số đo bất thường).
struct Constant(Size);

impl TextMeasure for Constant {
    fn measure(&mut self, _text: &str, _style: &TextStyle) -> Size {
        self.0
    }
}

fn inside(outer: Rect, inner: Rect) -> bool {
    inner.origin.x >= outer.origin.x - EPS
        && inner.origin.y >= outer.origin.y - EPS
        && inner.origin.x + inner.size.width <= outer.origin.x + outer.size.width + EPS
        && inner.origin.y + inner.size.height <= outer.origin.y + outer.size.height + EPS
}

fn rects(list: &DisplayList) -> Vec<&RectPrimitive> {
    list.iter()
        .filter_map(|p| match p {
            Primitive::Rect(r) => Some(r),
            _ => None,
        })
        .collect()
}

fn texts(list: &DisplayList) -> Vec<&TextPrimitive> {
    list.iter()
        .filter_map(|p| match p {
            Primitive::Text(t) => Some(t),
            _ => None,
        })
        .collect()
}

#[test]
fn all_lists_every_icon_once() {
    // `Icon::ALL` được sinh từ cùng danh sách với `enum Icon` (macro `define_icons!`) nên không thể thiếu biến thể;
    // `glyph`/`label` là `match` đầy đủ nên biến thể mới mà thiếu chúng thì không biên dịch được. Test này giữ
    // hai điều còn lại: không trùng, và số lượng đã biết (đổi số này khi cố ý thêm/bớt icon, cùng golden).
    let set: HashSet<Icon> = Icon::ALL.into_iter().collect();
    assert_eq!(set.len(), Icon::ALL.len());
    assert_eq!(Icon::ALL.len(), 13);
}

#[test]
fn every_icon_paints_something_inside_its_rect() {
    let cells = [
        rect(0.0, 0.0, 16.0, 16.0),
        rect(10.5, 7.25, 16.0, 16.0),
        rect(3.0, 4.0, 24.0, 12.0),
        rect(3.0, 4.0, 12.0, 24.0),
        rect(0.0, 0.0, 6.0, 6.0),
        rect(0.2, 0.2, 6.0, 6.0),
    ];
    for icon in Icon::ALL {
        for cell in cells {
            for scale in [1.0, 1.25, 1.5, 2.0] {
                let list = paint(icon, cell, scale);
                assert!(!list.is_empty(), "{icon:?} {cell:?} x{scale}: không vẽ gì");
                for r in rects(&list) {
                    assert!(
                        inside(cell, r.rect),
                        "{icon:?} {cell:?} x{scale}: rect {:?} ra ngoài",
                        r.rect
                    );
                }
                for t in texts(&list) {
                    assert!(
                        cell.contains(t.origin),
                        "{icon:?} {cell:?} x{scale}: gốc chữ {:?} ra ngoài",
                        t.origin
                    );
                }
            }
        }
    }
}

#[test]
fn glyph_icons_draw_one_text_and_rect_icons_draw_only_rects() {
    let cell = rect(0.0, 0.0, 16.0, 16.0);
    let theme = Theme::light();
    for icon in Icon::ALL {
        let list = paint(icon, cell, 1.0);
        match icon.glyph() {
            Some(g) => {
                assert!(!g.is_empty(), "{icon:?}");
                let t = texts(&list);
                assert_eq!(t.len(), 1, "{icon:?}");
                assert_eq!(t[0].text, g);
                assert_eq!(t[0].color, theme.colors.on_surface);
                assert!(rects(&list).is_empty(), "{icon:?}");
                assert!(t[0].style.size > 0.0 && t[0].style.size <= 16.0);
            }
            None => {
                assert!(matches!(icon, Icon::Plus | Icon::Menu));
                assert!(texts(&list).is_empty(), "{icon:?}");
                assert!(!rects(&list).is_empty(), "{icon:?}");
            }
        }
    }
}

#[test]
fn glyphs_are_distinct() {
    let glyphs: Vec<&str> = Icon::ALL.iter().filter_map(|i| i.glyph()).collect();
    assert_eq!(glyphs.len(), 11);
    let set: HashSet<&str> = glyphs.iter().copied().collect();
    assert_eq!(set.len(), glyphs.len());
}

#[test]
fn labels_are_non_empty_and_pairwise_distinct() {
    let labels: Vec<&str> = Icon::ALL.iter().map(|i| i.label()).collect();
    assert!(labels.iter().all(|l| !l.trim().is_empty()));
    let set: HashSet<&str> = labels.iter().copied().collect();
    assert_eq!(set.len(), labels.len(), "nhãn trùng: {labels:?}");
}

#[test]
fn status_icons_differ_by_label_not_only_by_colour() {
    let status = [
        Icon::StatusWorking,
        Icon::StatusWaiting,
        Icon::StatusDone,
        Icon::StatusError,
        Icon::StatusIdle,
    ];
    let labels: HashSet<&str> = status.iter().map(|i| i.label()).collect();
    assert_eq!(labels.len(), status.len());
    let glyphs: HashSet<Option<&str>> = status.iter().map(|i| i.glyph()).collect();
    assert_eq!(glyphs.len(), status.len(), "hình dạng cũng phải khác nhau");
    assert_eq!(Icon::StatusWaiting.label(), "Đang chờ bạn");
}

#[test]
fn rect_strokes_are_pixel_snapped_and_at_least_one_pixel() {
    for icon in [Icon::Plus, Icon::Menu] {
        for scale in [1.0_f32, 1.25, 1.5, 2.0, 3.0] {
            for cell in [
                rect(0.0, 0.0, 16.0, 16.0),
                rect(5.3, 9.7, 20.0, 20.0),
                rect(0.2, 0.2, 2.0, 2.0),
                rect(0.2, 0.2, 6.0, 6.0),
                rect(3.7, 1.1, 7.0, 9.0),
            ] {
                let list = paint(icon, cell, scale);
                for r in rects(&list) {
                    assert!(
                        inside(cell, r.rect),
                        "{icon:?} {cell:?} x{scale}: {:?}",
                        r.rect
                    );
                    let Rect { origin, size } = r.rect;
                    for v in [
                        origin.x,
                        origin.y,
                        origin.x + size.width,
                        origin.y + size.height,
                    ] {
                        let px = v * scale;
                        assert!(
                            (px - px.round()).abs() < EPS,
                            "{icon:?} x{scale}: cạnh {v} không nằm trên lưới pixel"
                        );
                    }
                    let thin = size.width.min(size.height) * scale;
                    assert!(thin >= 1.0 - EPS, "{icon:?} x{scale}: nét mảnh hơn 1 px");
                }
            }
        }
    }
}

#[test]
fn stroke_is_about_one_and_a_half_dp() {
    // Ô 16 dp, scale 2: nét 1,5 dp = 3 px vật lý đúng.
    let list = paint(Icon::Menu, rect(0.0, 0.0, 16.0, 16.0), 2.0);
    let bars = rects(&list);
    assert_eq!(bars.len(), 3);
    for b in &bars {
        assert!((b.rect.size.height - 1.5).abs() < EPS, "{:?}", b.rect);
    }
}

fn overlap(a: Rect, b: Rect) -> bool {
    let w = (a.origin.x + a.size.width).min(b.origin.x + b.size.width) - a.origin.x.max(b.origin.x);
    let h =
        (a.origin.y + a.size.height).min(b.origin.y + b.size.height) - a.origin.y.max(b.origin.y);
    w > EPS && h > EPS
}

#[test]
fn rect_icon_pieces_never_overlap() {
    let cells = [
        rect(0.0, 0.0, 16.0, 16.0),
        rect(0.0, 0.0, 6.0, 6.0),
        rect(0.2, 0.2, 6.0, 6.0),
        rect(0.2, 0.2, 2.0, 2.0),
        rect(3.0, 4.0, 24.0, 12.0),
        rect(5.3, 9.7, 20.0, 20.0),
    ];
    for icon in [Icon::Plus, Icon::Menu] {
        for cell in cells {
            for scale in [1.0, 1.25, 1.5, 2.0, 3.0] {
                let bars: Vec<Rect> = rects(&paint(icon, cell, scale))
                    .iter()
                    .map(|r| r.rect)
                    .collect();
                for (i, a) in bars.iter().enumerate() {
                    for b in &bars[i + 1..] {
                        assert!(
                            !overlap(*a, *b),
                            "{icon:?} {cell:?} x{scale}: {a:?} chồng {b:?}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn menu_keeps_a_gap_of_at_least_one_pixel_between_bars() {
    // Ô 6 dp ở scale 1 (ca Codex): ba thanh 1 px và hai khe 1 px, không dồn thành một khối.
    for (cell, scale) in [
        (rect(0.0, 0.0, 6.0, 6.0), 1.0_f32),
        (rect(0.2, 0.2, 6.0, 6.0), 1.0),
        (rect(0.0, 0.0, 16.0, 16.0), 1.0),
        (rect(0.0, 0.0, 16.0, 16.0), 1.25),
        (rect(0.0, 0.0, 16.0, 16.0), 2.0),
    ] {
        let mut bars: Vec<Rect> = rects(&paint(Icon::Menu, cell, scale))
            .iter()
            .map(|r| r.rect)
            .collect();
        assert_eq!(bars.len(), 3, "{cell:?} x{scale}");
        bars.sort_by(|a, b| a.origin.y.total_cmp(&b.origin.y));
        for pair in bars.windows(2) {
            let gap = (pair[1].origin.y - (pair[0].origin.y + pair[0].size.height)) * scale;
            assert!(gap >= 1.0 - EPS, "{cell:?} x{scale}: khe {gap} px");
        }
    }
}

#[test]
fn menu_in_a_cell_shorter_than_five_pixels_draws_nothing() {
    assert!(paint(Icon::Menu, rect(0.0, 0.0, 4.0, 4.0), 1.0).is_empty());
    assert!(paint(Icon::Menu, rect(0.0, 0.0, 16.0, 4.9), 1.0).is_empty());
    assert!(!paint(Icon::Menu, rect(0.0, 0.0, 5.0, 5.0), 1.0).is_empty());
    // Ô không chứa nổi một pixel nguyên: không vẽ gì (cả Plus).
    assert!(paint(Icon::Plus, rect(0.3, 0.3, 0.5, 0.5), 1.0).is_empty());
}

#[test]
fn glyph_is_centred_on_the_measured_box() {
    let cell = rect(10.0, 20.0, 16.0, 16.0);
    for advance_em in [0.3_f32, 0.5, 0.8, 1.0] {
        let mut m = FixedAdvanceMeasure::new(advance_em);
        let list = paint_with(Icon::Close, cell, 1.0, &mut m);
        let t = texts(&list);
        assert_eq!(t.len(), 1);
        let size = t[0].style.size;
        let measured = m.measure("\u{00D7}", &t[0].style);
        assert!((measured.width - advance_em * size).abs() < EPS);
        let (cx, cy) = (18.0_f32, 28.0_f32);
        assert!(
            (t[0].origin.x - (cx - measured.width / 2.0)).abs() < EPS,
            "{:?}",
            t[0].origin
        );
        assert!(
            (t[0].origin.y - (cy - measured.height / 2.0)).abs() < EPS,
            "{:?}",
            t[0].origin
        );
    }
}

#[test]
fn glyph_position_follows_the_measure_with_no_hidden_approximation() {
    let cell = rect(0.0, 0.0, 16.0, 16.0);
    let narrow = paint_with(Icon::Search, cell, 1.0, &mut Constant(Size::new(2.0, 4.0)));
    let wide = paint_with(Icon::Search, cell, 1.0, &mut Constant(Size::new(10.0, 4.0)));
    assert_eq!(texts(&narrow)[0].origin, Point::new(7.0, 6.0));
    assert_eq!(texts(&wide)[0].origin, Point::new(3.0, 6.0));
}

#[test]
fn unusable_measures_draw_no_glyph_or_keep_the_origin_inside() {
    let cell = rect(0.0, 0.0, 16.0, 16.0);
    for bad in [
        Size::new(f32::NAN, 10.0),
        Size::new(10.0, f32::INFINITY),
        Size::new(-1.0, 10.0),
        Size::new(10.0, -1.0),
    ] {
        let list = paint_with(Icon::Close, cell, 1.0, &mut Constant(bad));
        assert!(list.is_empty(), "{bad:?}");
    }
    // Số đo khổng lồ: hộp chữ không thể nằm trong ô, gốc bị kẹp vào ô.
    let list = paint_with(
        Icon::Close,
        cell,
        1.0,
        &mut Constant(Size::new(1.0e9, 1.0e9)),
    );
    let t = texts(&list);
    assert_eq!(t.len(), 1);
    assert!(t[0].origin.x >= 0.0 && t[0].origin.x <= 16.0);
    assert!(t[0].origin.y >= 0.0 && t[0].origin.y <= 16.0);
}

#[test]
fn glyph_origin_that_overflows_before_clamping_draws_nothing() {
    // Ca Codex r4: `cx - w / 2.0` tràn thành `-inf` rồi `.max(x)` kéo về hữu hạn, che mất tràn.
    let wide = rect(-f32::MAX, 0.0, 16.0, 16.0);
    let list = paint_with(
        Icon::Close,
        wide,
        1.0,
        &mut Constant(Size::new(f32::MAX, 4.0)),
    );
    assert!(list.is_empty(), "{:?}", texts(&list));
    let tall = rect(0.0, -f32::MAX, 16.0, 16.0);
    let list = paint_with(
        Icon::Close,
        tall,
        1.0,
        &mut Constant(Size::new(4.0, f32::MAX)),
    );
    assert!(list.is_empty(), "{:?}", texts(&list));
}

#[test]
fn coordinates_that_overflow_draw_nothing() {
    // Từng trường hữu hạn nhưng `x + width` tràn thành vô cực.
    let huge = rect(f32::MAX, 0.0, f32::MAX, 16.0);
    for icon in Icon::ALL {
        assert!(paint(icon, huge, 1.0).is_empty(), "{icon:?}");
        let tall = rect(0.0, f32::MAX, 16.0, f32::MAX);
        assert!(paint(icon, tall, 1.0).is_empty(), "{icon:?}");
    }
}

#[test]
fn invalid_rects_and_scales_do_not_panic() {
    let theme = Theme::light();
    let nan = f32::NAN;
    let bad = [
        rect(0.0, 0.0, 0.0, 16.0),
        rect(0.0, 0.0, 16.0, 0.0),
        rect(0.0, 0.0, -4.0, 16.0),
        rect(nan, 0.0, 16.0, 16.0),
        rect(0.0, 0.0, f32::INFINITY, 16.0),
        rect(0.0, f32::NEG_INFINITY, 16.0, 16.0),
    ];
    for icon in Icon::ALL {
        for r in bad {
            let mut out = DisplayList::new();
            icon.paint(
                r,
                Color::BLACK,
                &theme,
                &mut FixedAdvanceMeasure::default(),
                &mut out,
            );
            assert!(out.is_empty(), "{icon:?} {r:?}");
        }
        // Hệ số không hợp lệ phải coi là đúng 1,0 (không chỉ "vẽ gì đó").
        let cell = rect(0.0, 0.0, 16.0, 16.0);
        let expected = dump_display_list(&paint(icon, cell, 1.0));
        assert!(!expected.is_empty(), "{icon:?}");
        for scale in [nan, 0.0, -2.0, f32::INFINITY] {
            let list = paint(icon, cell, scale);
            assert_eq!(dump_display_list(&list), expected, "{icon:?} scale {scale}");
        }
    }
}

#[test]
fn tiny_rects_stay_inside() {
    for icon in [Icon::Plus, Icon::Menu] {
        for side in [0.5_f32, 1.0, 2.0, 3.0] {
            let cell = rect(7.0, 7.0, side, side);
            for r in rects(&paint(icon, cell, 1.0)) {
                assert!(inside(cell, r.rect), "{icon:?} {side}: {:?}", r.rect);
            }
        }
    }
}

#[test]
fn plus_in_a_three_pixel_cell_has_four_distinct_one_pixel_arms() {
    // Ô 3×3 px (ca Codex r3): trước đây nét 2 px làm hai nhánh dọc có chiều cao 0, chỉ còn khối 2×2.
    for (cell, scale) in [
        (rect(7.0, 7.0, 3.0, 3.0), 1.0_f32),
        (rect(0.0, 0.0, 1.5, 1.5), 2.0),
    ] {
        let mut got: Vec<(f32, f32, f32, f32)> = rects(&paint(Icon::Plus, cell, scale))
            .iter()
            .map(|r| {
                let Rect { origin, size } = r.rect;
                (
                    origin.x * scale - cell.origin.x * scale,
                    origin.y * scale - cell.origin.y * scale,
                    size.width * scale,
                    size.height * scale,
                )
            })
            .collect();
        got.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.total_cmp(&b.0)));
        // Nhánh trên, thanh ngang đầy đủ, nhánh dưới (x, y, rộng, cao theo pixel, gốc ở góc ô).
        assert_eq!(
            got,
            vec![
                (1.0, 0.0, 1.0, 1.0),
                (0.0, 1.0, 3.0, 1.0),
                (1.0, 2.0, 1.0, 1.0)
            ],
            "{cell:?} x{scale}"
        );
    }
}

#[test]
fn plus_has_four_distinct_arms_in_every_cell_from_three_pixels() {
    for n in 3..=24 {
        let cell = rect(0.0, 0.0, n as f32, n as f32);
        let list = paint(Icon::Plus, cell, 1.0);
        let bars: Vec<Rect> = rects(&list).iter().map(|r| r.rect).collect();
        assert_eq!(bars.len(), 3, "{n} px");
        let (h, up, down) = {
            let mut sorted = bars.clone();
            sorted.sort_by(|a, b| a.origin.y.total_cmp(&b.origin.y));
            (sorted[1], sorted[0], sorted[2])
        };
        // Thanh ngang rộng hơn nét; hai nhánh dọc nằm hẳn trên/dưới nó và thẳng hàng nhau.
        assert!(h.size.width > h.size.height + 1.0 - EPS, "{n} px: {h:?}");
        assert!(
            up.size.height >= 1.0 - EPS && down.size.height >= 1.0 - EPS,
            "{n} px"
        );
        assert!(up.origin.y + up.size.height <= h.origin.y + EPS, "{n} px");
        assert!(down.origin.y + EPS >= h.origin.y + h.size.height, "{n} px");
        assert_eq!(up.origin.x, down.origin.x, "{n} px");
        assert_eq!(up.size.width, down.size.width, "{n} px");
    }
}

/// Hình học tương đối của các hình chữ nhật so với pixel nguyên đầu tiên của ô (góc ô làm tròn lên), tính bằng
/// pixel nguyên, đã sắp xếp.
fn relative_px(list: &DisplayList, cell: Rect, scale: f32) -> Vec<[i64; 4]> {
    let mut v: Vec<[i64; 4]> = rects(list)
        .iter()
        .map(|r| {
            let Rect { origin, size } = r.rect;
            [
                origin.x * scale - (cell.origin.x * scale).ceil(),
                origin.y * scale - (cell.origin.y * scale).ceil(),
                size.width * scale,
                size.height * scale,
            ]
            .map(|px| {
                assert!((px - px.round()).abs() < EPS, "{px} không phải số nguyên");
                px.round() as i64
            })
        })
        .collect();
    v.sort_unstable();
    v
}

#[test]
fn rect_icons_keep_their_shape_when_the_cell_moves_by_whole_pixels() {
    // Ca Codex r4: làm tròn nửa ra xa số 0 trong toạ độ toàn cục làm `Plus` đổi hình khi dịch ô qua mốc 0
    // (ô 16 dp, scale 2: nhánh dọc lệch 1 px). Dịch là bội của 4 dp nên `dp * scale` là số nguyên chính xác.
    for icon in [Icon::Plus, Icon::Menu] {
        for scale in [1.0_f32, 1.25, 1.5, 2.0, 3.0] {
            for (w, h) in [
                (16.0, 16.0),
                (12.0, 16.0),
                (20.0, 14.0),
                (7.0, 9.0),
                (24.0, 24.0),
            ] {
                for base_x in [0.0_f32, 8.0, 5.5] {
                    let base = rect(base_x, base_x, w, h);
                    let expected = relative_px(&paint(icon, base, scale), base, scale);
                    for shift in [-48.0_f32, -32.0, -16.0, -8.0, -4.0, 4.0, 8.0, 16.0] {
                        let moved = rect(base_x + shift, base_x - shift, w, h);
                        assert_eq!(
                            relative_px(&paint(icon, moved, scale), moved, scale),
                            expected,
                            "{icon:?} x{scale} {w}x{h} từ {base_x} dịch {shift}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn plus_in_a_cell_under_three_pixels_draws_nothing() {
    for side in [0.5_f32, 1.0, 2.0, 2.9] {
        assert!(
            paint(Icon::Plus, rect(7.0, 7.0, side, side), 1.0).is_empty(),
            "{side}"
        );
    }
    // Một chiều đủ dài nhưng chiều kia dưới 3 pixel.
    assert!(paint(Icon::Plus, rect(0.0, 0.0, 16.0, 2.0), 1.0).is_empty());
    assert!(paint(Icon::Plus, rect(0.0, 0.0, 2.0, 16.0), 1.0).is_empty());
}

#[test]
fn paint_matches_paint_scaled_at_scale_one() {
    let theme = Theme::dark();
    let cell = rect(2.0, 3.0, 16.0, 16.0);
    for icon in Icon::ALL {
        let (mut a, mut b) = (DisplayList::new(), DisplayList::new());
        let mut m = FixedAdvanceMeasure::default();
        icon.paint(cell, Color::WHITE, &theme, &mut m, &mut a);
        icon.paint_scaled(cell, Color::WHITE, &theme, 1.0, &mut m, &mut b);
        assert_eq!(dump_display_list(&a), dump_display_list(&b), "{icon:?}");
    }
}

/// Bảng mẫu: mỗi icon một ô 16 dp trên nền `surface`, cách nhau 8 dp, màu theo vai trò.
fn sheet(theme: &Theme) -> DisplayList {
    let c = &theme.colors;
    let mut list = DisplayList::new();
    let (cell, gap, pad) = (16.0, 8.0, 8.0);
    let width = pad * 2.0 + Icon::ALL.len() as f32 * cell + (Icon::ALL.len() as f32 - 1.0) * gap;
    list.push_rect(RectPrimitive::new(
        rect(0.0, 0.0, width, cell + pad * 2.0),
        c.surface,
    ));
    for (i, icon) in Icon::ALL.into_iter().enumerate() {
        let color = match icon {
            Icon::StatusWorking => c.primary,
            Icon::StatusWaiting => c.warning,
            Icon::StatusDone => c.success,
            Icon::StatusError => c.error,
            Icon::StatusIdle => c.text_secondary,
            _ => c.on_surface,
        };
        let x = pad + i as f32 * (cell + gap);
        let mut measure = FixedAdvanceMeasure::default();
        icon.paint_scaled(
            rect(x, pad, cell, cell),
            color,
            theme,
            2.0,
            &mut measure,
            &mut list,
        );
    }
    list
}

#[test]
fn sheet_glyph_icons_have_no_text_contrast_issues_in_both_themes() {
    // `audit_text_contrast` chỉ kiểm chữ: hai icon hình chữ nhật có test riêng bên dưới.
    for theme in [Theme::light(), Theme::dark()] {
        let list = sheet(&theme);
        let issues = audit_text_contrast(&list, theme.colors.background);
        assert!(issues.is_empty(), "{issues:?}");
    }
}

#[test]
fn sheet_rect_icons_meet_non_text_contrast_in_both_themes() {
    // WCAG 1.4.11: thành phần giao diện không phải chữ cần tương phản tối thiểu 3:1 với nền.
    for theme in [Theme::light(), Theme::dark()] {
        for icon in [Icon::Plus, Icon::Menu] {
            let mut list = DisplayList::new();
            let mut measure = FixedAdvanceMeasure::default();
            icon.paint_scaled(
                rect(0.0, 0.0, 16.0, 16.0),
                theme.colors.on_surface,
                &theme,
                2.0,
                &mut measure,
                &mut list,
            );
            let drawn = rects(&list);
            assert!(!drawn.is_empty(), "{icon:?} không phát hình chữ nhật nào");
            for r in drawn {
                let ratio = contrast_ratio(r.fill, theme.colors.surface);
                assert!(ratio >= 3.0, "{icon:?}: tương phản {ratio}");
            }
        }
    }
}

#[test]
fn all_light_matches_golden() {
    let list = sheet(&Theme::light());
    assert_golden(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/golden/icons/all_light.txt"
        ),
        &dump_display_list(&list),
    );
}

/// Mọi primitive phát ra phải hữu hạn (toạ độ, kích thước).
fn assert_all_finite(list: &DisplayList, what: &str) {
    for p in list.iter() {
        match p {
            Primitive::Rect(r) => {
                let v = [
                    r.rect.origin.x,
                    r.rect.origin.y,
                    r.rect.size.width,
                    r.rect.size.height,
                ];
                assert!(v.iter().all(|f| f.is_finite()), "{what}: {:?}", r.rect);
            }
            Primitive::Text(t) => {
                assert!(
                    t.origin.x.is_finite() && t.origin.y.is_finite(),
                    "{what}: {:?}",
                    t.origin
                );
            }
            _ => {}
        }
    }
}

#[test]
fn finite_rect_whose_pixel_extent_overflows_draws_nothing() {
    // Các mép theo dp hữu hạn nhưng `side * scale` và `hi - lo` theo pixel thành vô cực: trước đây `f32::clamp`
    // nhận cận đảo và panic.
    let m = f32::MAX;
    let r = rect(-m / 2.0, -m / 2.0, m, m);
    for icon in Icon::ALL {
        let list = paint(icon, r, 2.0);
        assert_all_finite(&list, &format!("{icon:?}"));
        if icon.glyph().is_none() {
            assert!(list.is_empty(), "{icon:?} phải không vẽ gì khi pixel tràn");
        }
    }
}

#[test]
fn pixel_extent_just_over_the_limit_draws_nothing_and_just_under_still_draws() {
    use macon_ui::layouts::MAX_DIMENSION;
    for icon in [Icon::Plus, Icon::Menu] {
        let over = rect(0.0, 0.0, MAX_DIMENSION * 2.0, MAX_DIMENSION * 2.0);
        assert!(paint(icon, over, 1.0).is_empty(), "{icon:?}");
        let under = rect(0.0, 0.0, MAX_DIMENSION, MAX_DIMENSION);
        let list = paint(icon, under, 1.0);
        assert!(!list.is_empty(), "{icon:?}");
        assert_all_finite(&list, &format!("{icon:?}"));
        for r in rects(&list) {
            assert!(inside(under, r.rect), "{icon:?}: {:?}", r.rect);
        }
    }
}

#[test]
fn pixel_width_or_height_over_the_limit_draws_nothing_even_when_the_edges_are_in_range() {
    // Mép `-M` và `M` đều trong khoảng nhưng chiều rộng/cao theo pixel là `2M`.
    use macon_ui::layouts::MAX_DIMENSION as M;
    for icon in [Icon::Plus, Icon::Menu] {
        let wide = rect(-M, 0.0, 2.0 * M, M);
        assert!(paint(icon, wide, 1.0).is_empty(), "{icon:?} rộng");
        let tall = rect(0.0, -M, M, 2.0 * M);
        assert!(paint(icon, tall, 1.0).is_empty(), "{icon:?} cao");
        // Cùng kích thước theo dp, nhưng `scale` đưa chiều rộng pixel vượt ngưỡng còn mép thì không.
        let scaled = rect(-M / 2.0, 0.0, M, 16.0);
        assert!(paint(icon, scaled, 2.0).is_empty(), "{icon:?} scale");
        // Đối chứng: mép và kích thước cùng trong ngưỡng thì vẫn vẽ.
        let ok = rect(-M / 2.0, -M / 2.0, M, M);
        let list = paint(icon, ok, 1.0);
        assert!(!list.is_empty(), "{icon:?} đối chứng");
        assert_all_finite(&list, &format!("{icon:?}"));
        for r in rects(&list) {
            assert!(inside(ok, r.rect), "{icon:?}: {:?}", r.rect);
        }
    }
}

/// PRNG xác định (xorshift64*), để fuzz không phụ thuộc thư viện ngoài và chạy lại được.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Số thực "xấu": cực lớn/cực nhỏ, NaN, vô cực, âm, số thường hoặc bit ngẫu nhiên.
    fn float(&mut self) -> f32 {
        const SPECIAL: [f32; 20] = [
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::MAX,
            f32::MIN,
            f32::MAX / 2.0,
            -f32::MAX / 2.0,
            f32::MIN_POSITIVE,
            f32::EPSILON,
            0.0,
            -0.0,
            1.0e-30,
            1.0e30,
            1.0e7,
            1.0e7 + 1.0,
            -1.0e7,
            -1.0,
            0.5,
            16.0,
            1.0,
        ];
        let r = self.next();
        match r % 4 {
            0 => SPECIAL[(r >> 8) as usize % SPECIAL.len()],
            1 => f32::from_bits((r >> 16) as u32),
            2 => ((r >> 16) % 4000) as f32 / 8.0 - 100.0,
            _ => ((r >> 16) as u32 as f32) * 1.0e3 * if (r >> 40) & 1 == 0 { 1.0 } else { -1.0 },
        }
    }
}

#[test]
fn fuzz_never_panics_and_emits_only_finite_primitives() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    for i in 0..20_000 {
        let r = rect(rng.float(), rng.float(), rng.float(), rng.float());
        let scale = rng.float();
        for icon in Icon::ALL {
            let what = format!("#{i} {icon:?} {r:?} scale {scale}");
            let list = paint(icon, r, scale);
            assert_all_finite(&list, &what);
            // Số đo cũng có thể bất thường (kể cả NaN, vô cực, cực lớn).
            let mut weird = Constant(Size::new(rng.float(), rng.float()));
            let list = paint_with(icon, r, scale, &mut weird);
            assert_all_finite(&list, &what);
        }
    }
}
