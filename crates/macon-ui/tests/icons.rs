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
        for scale in [nan, 0.0, -2.0, f32::INFINITY] {
            let list = paint(icon, rect(0.0, 0.0, 16.0, 16.0), scale);
            assert!(!list.is_empty(), "{icon:?} scale {scale}");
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
