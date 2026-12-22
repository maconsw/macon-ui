//! Kiểm tra hợp đồng với `macon-engine` đã ghim: nếu engine đổi API công khai mà lớp UI dựa vào,
//! test này vỡ trước. Chỉ dùng API công khai qua `macon_ui::engine`; không cần GPU, trừ các test
//! ở mục "Offscreen" (tự bỏ qua khi máy không có adapter).

use macon_ui::engine::geometry::{Color, Point, Rect, Size};

// ---------------------------------------------------------------------------------------------
// Hình học và màu
// ---------------------------------------------------------------------------------------------

#[test]
fn engine_geometry_contract() {
    let r = Rect::new(Point::new(0.0, 0.0), Size::new(10.0, 10.0));
    assert!(r.contains(Point::new(5.0, 5.0)));
    assert!(!r.contains(Point::new(15.0, 5.0)));
}

#[test]
fn engine_color_contract() {
    assert_eq!(Color::rgb(1.0, 1.0, 1.0), Color::WHITE);
    assert_eq!(Color::new(0.0, 0.0, 0.0, 1.0), Color::BLACK);
}

/// Bảo vệ: `Rect::contains` tính cạnh trên/trái, không tính cạnh dưới/phải (hit test của widget
/// dựa vào đây để hai hình kề nhau không cùng bắt một điểm).
#[test]
fn rect_contains_is_half_open() {
    let r = Rect::new(Point::new(10.0, 20.0), Size::new(30.0, 40.0));
    assert!(
        r.contains(Point::new(10.0, 20.0)),
        "góc trên-trái thuộc rect"
    );
    assert!(r.contains(Point::new(39.9, 59.9)));
    assert!(!r.contains(Point::new(40.0, 30.0)), "cạnh phải không thuộc");
    assert!(!r.contains(Point::new(20.0, 60.0)), "cạnh dưới không thuộc");
    assert!(!r.contains(Point::new(9.9, 30.0)));
    assert!(!r.contains(Point::new(20.0, 19.9)));
}

/// Bảo vệ: rect rỗng không chứa điểm nào, kể cả điểm trùng gốc.
#[test]
fn empty_rect_contains_nothing() {
    let r = Rect::new(Point::new(5.0, 5.0), Size::new(0.0, 0.0));
    assert!(!r.contains(Point::new(5.0, 5.0)));
}

/// Bảo vệ: trường công khai và `Default` (gốc toạ độ, kích thước 0) mà lớp UI dùng để dựng giá
/// trị khởi tạo.
#[test]
fn geometry_public_fields_and_defaults() {
    let p = Point::new(1.5, -2.0);
    assert_eq!((p.x, p.y), (1.5, -2.0));
    let s = Size::new(3.0, 4.0);
    assert_eq!((s.width, s.height), (3.0, 4.0));
    let r = Rect::new(p, s);
    assert_eq!(r.origin, p);
    assert_eq!(r.size, s);

    assert_eq!(Point::default(), Point::new(0.0, 0.0));
    assert_eq!(Size::default(), Size::new(0.0, 0.0));
    assert_eq!(
        Rect::default(),
        Rect::new(Point::new(0.0, 0.0), Size::new(0.0, 0.0))
    );
}

/// Bảo vệ: kiểu hình học là `Copy` (UI truyền theo giá trị, không clone).
#[test]
fn geometry_and_color_are_copy() {
    fn assert_copy<T: Copy>() {}
    assert_copy::<Point>();
    assert_copy::<Size>();
    assert_copy::<Rect>();
    assert_copy::<Color>();
}

/// Bảo vệ: `Color::rgb` luôn đục, `Color::new` giữ nguyên alpha, các kênh là trường công khai.
#[test]
fn color_channels_and_alpha() {
    let c = Color::rgb(0.1, 0.2, 0.3);
    assert_eq!((c.r, c.g, c.b, c.a), (0.1, 0.2, 0.3, 1.0));
    let t = Color::new(0.4, 0.5, 0.6, 0.25);
    assert_eq!((t.r, t.g, t.b, t.a), (0.4, 0.5, 0.6, 0.25));
    assert_eq!(Color::BLACK.a, 1.0);
    assert_eq!(Color::WHITE.a, 1.0);
    assert_ne!(Color::BLACK, Color::WHITE);
}

// ---------------------------------------------------------------------------------------------
// DisplayList (dữ liệu thuần, không cần GPU)
// ---------------------------------------------------------------------------------------------

use macon_ui::engine::Error;
use macon_ui::engine::display_list::{
    ClipGroup, ClipShape, DisplayList, MAX_CLIP_DEPTH, Primitive, RectPrimitive, TextPrimitive,
    ViewportPrimitive,
};
use macon_ui::engine::text::{Span, TextLayoutError, TextStyle};

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::new(Point::new(x, y), Size::new(w, h))
}

/// Tên biến thể của một lệnh vẽ; `_` bắt buộc vì `Primitive` là `#[non_exhaustive]`.
fn kind(p: &Primitive) -> &'static str {
    match p {
        Primitive::Rect(_) => "rect",
        Primitive::Text(_) => "text",
        Primitive::Viewport(_) => "viewport",
        Primitive::Clip(_) => "clip",
        _ => "other",
    }
}

/// Bảo vệ: danh sách rỗng ban đầu, `push_*` thêm lên trên cùng, `iter` trả đúng thứ tự vẽ,
/// `len`/`is_empty`/`clear` nhất quán.
#[test]
fn display_list_keeps_draw_order() {
    let mut list = DisplayList::new();
    assert!(list.is_empty());
    assert_eq!(list.len(), 0);

    list.push_rect(RectPrimitive::new(rect(0.0, 0.0, 10.0, 10.0), Color::WHITE));
    list.push_text(TextPrimitive::new(
        Point::new(1.0, 1.0),
        "xin chào",
        Color::BLACK,
        TextStyle::new(14.0),
    ));
    list.push_viewport(ViewportPrimitive::new(
        rect(0.0, 0.0, 20.0, 20.0),
        Color::BLACK,
        DisplayList::new(),
    ));
    let clip = ClipGroup::new(
        ClipShape::Rect(rect(0.0, 0.0, 5.0, 5.0)),
        DisplayList::new(),
    )
    .expect("clip hợp lệ");
    list.push_clip(clip);
    list.push(Primitive::Rect(RectPrimitive::new(
        rect(2.0, 2.0, 3.0, 3.0),
        Color::BLACK,
    )));

    assert!(!list.is_empty());
    assert_eq!(list.len(), 5);
    let kinds: Vec<_> = list.iter().map(kind).collect();
    assert_eq!(kinds, ["rect", "text", "viewport", "clip", "rect"]);

    list.clear();
    assert!(list.is_empty());
    assert_eq!(list.iter().count(), 0);
}

/// Bảo vệ: `DisplayList` là `Default + Clone + PartialEq` (UI so sánh danh sách để bỏ qua khung
/// không đổi và giữ bản sao của khung trước).
#[test]
fn display_list_default_clone_eq() {
    assert_eq!(DisplayList::default(), DisplayList::new());
    let mut a = DisplayList::new();
    a.push_rect(RectPrimitive::new(rect(0.0, 0.0, 4.0, 4.0), Color::WHITE));
    let b = a.clone();
    assert_eq!(a, b);
    a.push_rect(RectPrimitive::new(rect(0.0, 0.0, 4.0, 4.0), Color::BLACK));
    assert_ne!(a, b);
}

/// Bảo vệ: hàm dựng `RectPrimitive` (`new`, `rounded`, `bordered`) và các trường đọc được; struct
/// là `#[non_exhaustive]` nên không dựng bằng literal.
#[test]
fn rect_primitive_builders() {
    let plain = RectPrimitive::new(rect(1.0, 2.0, 30.0, 40.0), Color::WHITE);
    assert_eq!(plain.rect, rect(1.0, 2.0, 30.0, 40.0));
    assert_eq!(plain.fill, Color::WHITE);
    assert_eq!(plain.corner_radius, 0.0);
    assert!(plain.border.is_none());
    // Gradient và bóng (WP-GRAD, WP-SHADOW) chỉ có khi gọi `with_*`: `new` để trống. macon-ui không gọi các
    // `with_*` đó, và `testing::dump_display_list` không in các trường này.
    assert!(plain.paint.is_none());
    assert!(plain.shadow.is_none());
    assert!(plain.inner_shadow.is_none());

    let styled = plain.clone().rounded(6.0).bordered(2.0, Color::BLACK);
    assert_eq!(styled.corner_radius, 6.0);
    let border = styled.border.expect("có viền");
    assert_eq!(border.width, 2.0);
    assert_eq!(border.color, Color::BLACK);
    assert!(styled.paint.is_none() && styled.shadow.is_none() && styled.inner_shadow.is_none());
    // `RectPrimitive` là `Clone` (không còn `Copy` từ WP-GRAD): hàm dựng nhận giá trị, bản gốc đã clone
    // không đổi.
    assert!(plain.border.is_none());
}

/// Bảo vệ: bán kính và độ dày viền hiệu dụng được kẹp vào `[0, min(w, h) / 2]` (NaN thành 0).
#[test]
fn rect_primitive_effective_values_are_clamped() {
    let base = RectPrimitive::new(rect(0.0, 0.0, 10.0, 20.0), Color::WHITE);
    assert_eq!(base.effective_corner_radius(), 0.0);
    assert_eq!(base.effective_border_width(), 0.0, "không viền thì 0");

    assert_eq!(base.clone().rounded(3.0).effective_corner_radius(), 3.0);
    assert_eq!(base.clone().rounded(100.0).effective_corner_radius(), 5.0);
    assert_eq!(base.clone().rounded(-4.0).effective_corner_radius(), 0.0);
    assert_eq!(
        base.clone().rounded(f32::NAN).effective_corner_radius(),
        0.0
    );

    assert_eq!(
        base.clone()
            .bordered(2.0, Color::BLACK)
            .effective_border_width(),
        2.0
    );
    assert_eq!(
        base.clone()
            .bordered(100.0, Color::BLACK)
            .effective_border_width(),
        5.0
    );
    assert_eq!(
        base.clone()
            .bordered(-1.0, Color::BLACK)
            .effective_border_width(),
        0.0
    );
}

/// Bảo vệ: `TextPrimitive::new` giữ nguyên nội dung (kể cả Unicode tổ hợp) và không có span.
#[test]
fn text_primitive_keeps_fields() {
    let style = TextStyle::new(16.0).with_max_width(120.0);
    let t = TextPrimitive::new(Point::new(3.0, 4.0), "Việt Nam", Color::BLACK, style);
    assert_eq!(t.origin, Point::new(3.0, 4.0));
    assert_eq!(t.text, "Việt Nam");
    assert_eq!(t.color, Color::BLACK);
    assert_eq!(t.style, style);
    assert!(t.spans.is_empty());
}

/// Bảo vệ: `TextPrimitive::with_spans` kiểm span ngay khi đặt (`Result<_, TextLayoutError>`); span
/// sai bị từ chối thay vì bị bỏ âm thầm lúc vẽ.
#[test]
fn text_primitive_with_spans_validates() {
    let make = || {
        TextPrimitive::new(
            Point::default(),
            "héllo",
            Color::BLACK,
            TextStyle::new(12.0),
        )
    };

    let ok = make()
        .with_spans(vec![
            Span::new(0..1).with_color(Color::WHITE),
            Span::new(3..5).with_size(20.0),
        ])
        .expect("span hợp lệ");
    assert_eq!(ok.spans.len(), 2);
    assert_eq!(ok.spans[0].color, Some(Color::WHITE));
    assert_eq!(ok.spans[1].size, Some(20.0));

    let err = |spans: Vec<Span>| make().with_spans(spans).expect_err("span sai");
    assert_eq!(err(vec![Span::new(0..99)]), TextLayoutError::SpanOutOfRange);
    assert_eq!(err(vec![Span::new(2..2)]), TextLayoutError::SpanEmpty);
    // "é" chiếm byte 1..3, nên 2 không phải ranh giới ký tự.
    assert_eq!(
        err(vec![Span::new(0..2)]),
        TextLayoutError::SpanNotOnCharBoundary
    );
    assert_eq!(
        err(vec![Span::new(0..4), Span::new(3..5)]),
        TextLayoutError::SpanOverlap
    );
    assert_eq!(
        err(vec![Span::new(0..1).with_size(-1.0)]),
        TextLayoutError::InvalidSize
    );
}

/// Bảo vệ: `TextStyle` dựng bằng `new`/`with_max_width` (sans-serif, không xuống dòng theo mặc định).
#[test]
fn text_style_builders() {
    let plain = TextStyle::new(14.0);
    assert_eq!(plain.size, 14.0);
    assert_eq!(plain.max_width, None);
    assert_eq!(plain.family, Default::default());
    assert_eq!(
        TextStyle::new(14.0).with_max_width(80.0).max_width,
        Some(80.0)
    );
}

/// Bảo vệ: viewport giữ nguyên nội dung cục bộ và nền.
#[test]
fn viewport_primitive_keeps_content() {
    let mut inner = DisplayList::new();
    inner.push_rect(RectPrimitive::new(rect(0.0, 0.0, 2.0, 2.0), Color::WHITE));
    let v = ViewportPrimitive::new(rect(5.0, 5.0, 50.0, 40.0), Color::BLACK, inner.clone());
    assert_eq!(v.rect, rect(5.0, 5.0, 50.0, 40.0));
    assert_eq!(v.background, Color::BLACK);
    assert_eq!(*v.content, inner);
}

/// Bảo vệ: `ClipGroup::new` từ chối hình không hợp lệ bằng `Error::InvalidClip` (không panic), và
/// nhóm hợp lệ trả lại đúng hình/nội dung qua `shape()`/`content()`.
#[test]
fn clip_group_validates_shape() {
    let mut inner = DisplayList::new();
    inner.push_rect(RectPrimitive::new(rect(0.0, 0.0, 2.0, 2.0), Color::WHITE));
    let r = rect(1.0, 1.0, 8.0, 8.0);
    let group = ClipGroup::new(ClipShape::Rect(r), inner.clone()).expect("clip hợp lệ");
    assert!(matches!(group.shape(), ClipShape::Rect(got) if *got == r));
    assert_eq!(group.content(), &inner);

    for bad in [
        rect(0.0, 0.0, 0.0, 5.0),
        rect(0.0, 0.0, 5.0, 0.0),
        rect(0.0, 0.0, -1.0, 5.0),
        rect(f32::NAN, 0.0, 5.0, 5.0),
        rect(0.0, 0.0, f32::INFINITY, 5.0),
    ] {
        assert!(
            matches!(
                ClipGroup::new(ClipShape::Rect(bad), DisplayList::new()),
                Err(Error::InvalidClip(_))
            ),
            "{bad:?}"
        );
    }
}

/// Bảo vệ: clip lồng tới `MAX_CLIP_DEPTH` còn được, sâu hơn một bậc là `Error::InvalidClip`.
#[test]
fn clip_depth_limit() {
    assert_eq!(MAX_CLIP_DEPTH, 16, "đổi giới hạn là đổi hợp đồng");
    let r = rect(0.0, 0.0, 10.0, 10.0);
    let mut content = DisplayList::new();
    for depth in 1..=MAX_CLIP_DEPTH {
        let group = ClipGroup::new(ClipShape::Rect(r), content)
            .unwrap_or_else(|e| panic!("độ sâu {depth} phải hợp lệ: {e}"));
        content = DisplayList::new();
        content.push_clip(group);
    }
    assert!(matches!(
        ClipGroup::new(ClipShape::Rect(r), content),
        Err(Error::InvalidClip(_))
    ));
}

// ---------------------------------------------------------------------------------------------
// Văn bản
// ---------------------------------------------------------------------------------------------

use macon_ui::engine::text::{Affinity, TextSystem};
use macon_ui::engine::text_index::{self, Direction, TextIndexError};

/// Hệ thống chữ của máy, hoặc `None` (test tự bỏ qua) nếu máy không có font hệ thống. Đặt
/// `MACON_REQUIRE_GPU` thì thiếu font là lỗi, theo quy ước `MACON_REQUIRE_GPU` của engine (docs/SDK.md của engine từ main sau #77, không có ở rev ghim dd2c26a).
fn system_text_or_skip() -> Option<TextSystem> {
    match TextSystem::new() {
        Ok(text) => Some(text),
        Err(Error::Font(reason)) => {
            assert!(
                std::env::var_os("MACON_REQUIRE_GPU").is_none(),
                "MACON_REQUIRE_GPU đã đặt nhưng máy không có font hệ thống: {reason}"
            );
            eprintln!("SKIPPED: máy không có font hệ thống ({reason})");
            None
        }
        Err(other) => panic!("TextSystem::new chỉ được trả Error::Font, nhận: {other}"),
    }
}

/// Bảo vệ: `TextSystem::deterministic()` không đọc font hệ thống và không có font nào, nên
/// `layout_text` trả `Err(TextLayoutError::NoFonts)` (không panic) và `measure` trả kích thước 0.
#[test]
fn deterministic_text_system_without_fonts() {
    let mut text = TextSystem::deterministic();
    let style = TextStyle::new(14.0);
    assert!(matches!(
        text.layout_text("abc", &style, &[]),
        Err(TextLayoutError::NoFonts)
    ));
    assert_eq!(text.measure("abc", &style), Size::new(0.0, 0.0));
}

/// Bảo vệ: `layout_text` có kênh lỗi là `TextLayoutError` (kiểu lỗi chuẩn, có `Display`), và span
/// sai không bao giờ cho `Ok`.
#[test]
fn layout_text_rejects_bad_spans_with_typed_error() {
    fn assert_error<E: std::error::Error>(_: &E) {}
    let mut text = TextSystem::deterministic();
    let style = TextStyle::new(14.0);
    let err = text
        .layout_text("héllo", &style, &[Span::new(0..99)])
        .err()
        .expect("span vượt chuỗi phải bị từ chối");
    assert_error(&err);
    assert!(!err.to_string().is_empty());
    assert!(
        text.layout_text("héllo", &style, &[Span::new(0..2)])
            .is_err(),
        "span cắt giữa ký tự"
    );
}

/// Bảo vệ: nạp dữ liệu font rác bị từ chối bằng `Error::Font`, không panic, không đổi hệ thống
/// (vẫn không có font).
#[test]
fn with_font_data_rejects_garbage() {
    assert!(matches!(
        TextSystem::with_font_data(vec![0; 64]),
        Err(Error::Font(_))
    ));
    assert!(matches!(
        TextSystem::with_font_data(Vec::new()),
        Err(Error::Font(_))
    ));
    let mut text = TextSystem::deterministic();
    assert!(matches!(text.load_font(vec![1, 2, 3]), Err(Error::Font(_))));
    assert!(matches!(
        text.layout_text("a", &TextStyle::new(12.0), &[]),
        Err(TextLayoutError::NoFonts)
    ));
}

/// Bảo vệ: với font hệ thống, `layout_text` cho kích thước hữu hạn, dương và khớp `measure`;
/// chữ dài hơn thì rộng hơn; hộp `wrapped` hẹp thì xuống nhiều dòng.
#[test]
fn system_text_layout_and_measure_agree() {
    let Some(mut text) = system_text_or_skip() else {
        return;
    };
    let style = TextStyle::new(16.0);
    let layout = text
        .layout_text("Việt Nam", &style, &[])
        .expect("có font hệ thống thì dàn được chữ");
    let size = layout.size();
    assert!(size.width.is_finite() && size.width > 0.0, "{size:?}");
    assert!(size.height.is_finite() && size.height > 0.0, "{size:?}");
    assert_eq!(layout.line_count(), 1);
    assert_eq!(text.measure("Việt Nam", &style), size);

    let short = text.measure("i", &style);
    let long = text.measure("iiiiiiii", &style);
    assert!(long.width > short.width, "{short:?} vs {long:?}");
    assert!(
        text.measure("", &style).height > 0.0,
        "chữ rỗng cao một dòng"
    );

    let narrow = TextStyle::new(16.0).with_max_width(40.0);
    let wrapped = text
        .layout_text("một hai ba bốn năm sáu bảy tám", &narrow, &[])
        .expect("dàn được");
    assert!(wrapped.line_count() > 1, "{}", wrapped.line_count());
}

/// Bảo vệ: cỡ chữ không hợp lệ làm `layout_text` trả `Err(InvalidSize)` (không panic).
#[test]
fn system_text_invalid_size_is_an_error() {
    let Some(mut text) = system_text_or_skip() else {
        return;
    };
    for size in [0.0, -3.0, f32::NAN, f32::INFINITY] {
        assert!(
            matches!(
                text.layout_text("abc", &TextStyle::new(size), &[]),
                Err(TextLayoutError::InvalidSize)
            ),
            "cỡ {size}"
        );
    }
}

/// Bảo vệ: caret, hit test và vùng chọn của `TextLayout` (nền tảng của ô nhập liệu): caret đầu ở
/// x = 0, caret cuối ở mép phải hộp, hit test ngoài hộp snap về đầu/cuối, chỉ số giữa grapheme là
/// lỗi `TextIndexError`.
#[test]
fn system_text_caret_hit_test_and_selection() {
    let Some(mut text) = system_text_or_skip() else {
        return;
    };
    let content = "Hello";
    let layout = text
        .layout_text(content, &TextStyle::new(16.0), &[])
        .expect("dàn được");
    let size = layout.size();

    let start = layout
        .caret_rect(0, Affinity::Downstream)
        .expect("caret đầu");
    assert_eq!(start.origin.x, 0.0);
    assert!(start.size.height > 0.0);
    assert_eq!(start.size.width, 0.0, "caret rộng 0, UI tự vẽ bề dày");
    let end = layout
        .caret_rect(content.len(), Affinity::Downstream)
        .expect("caret cuối");
    assert!(
        (end.origin.x - size.width).abs() < 1.0,
        "{end:?} vs {size:?}"
    );

    assert_eq!(
        layout
            .hit_test(Point::new(-100.0, 0.0))
            .expect("hữu hạn")
            .index,
        0
    );
    assert_eq!(
        layout
            .hit_test(Point::new(size.width + 100.0, 0.0))
            .expect("hữu hạn")
            .index,
        content.len()
    );
    assert_eq!(
        layout.hit_test(Point::new(f32::NAN, 0.0)).err(),
        Some(TextIndexError::NonFinitePoint)
    );

    assert!(layout.selection_rects(2..2).expect("rỗng").is_empty());
    let rects = layout.selection_rects(0..content.len()).expect("chọn hết");
    assert!(!rects.is_empty());
    let (start, end) = (3, 1); // đầu > cuối, cố ý
    assert_eq!(
        layout.selection_rects(start..end).err(),
        Some(TextIndexError::OutOfRange)
    );
    assert_eq!(
        layout.selection_rects(0..99).err(),
        Some(TextIndexError::OutOfRange)
    );

    // "e" + dấu sắc tổ hợp: byte 1 nằm giữa một grapheme.
    let combined = text
        .layout_text("e\u{301}x", &TextStyle::new(16.0), &[])
        .expect("dàn được");
    assert_eq!(
        combined.caret_rect(1, Affinity::Downstream).err(),
        Some(TextIndexError::NotGraphemeBoundary)
    );
}

/// Bảo vệ: `text_index` đổi qua lại byte/char/UTF-16 và báo lỗi (không kẹp âm thầm, không panic)
/// với chỉ số giữa ký tự hoặc ngoài chuỗi.
#[test]
fn text_index_conversions() {
    // "Việt": V(1) i(1) ệ(3) t(1) = 6 byte, 4 char.
    let s = "Việt";
    assert_eq!(s.len(), 6);
    assert_eq!(text_index::byte_to_char(s, 2), Ok(2));
    assert_eq!(text_index::byte_to_char(s, 5), Ok(3));
    assert_eq!(
        text_index::byte_to_char(s, 3),
        Err(TextIndexError::NotCharBoundary)
    );
    assert_eq!(
        text_index::byte_to_char(s, 99),
        Err(TextIndexError::OutOfRange)
    );
    assert_eq!(text_index::char_to_byte(s, 3), Ok(5));
    assert_eq!(text_index::char_to_byte(s, 4), Ok(6), "cuối chuỗi hợp lệ");
    assert_eq!(
        text_index::char_to_byte(s, 5),
        Err(TextIndexError::OutOfRange)
    );
    assert_eq!(
        text_index::check_char_boundary(s, 4),
        Err(TextIndexError::NotCharBoundary)
    );

    // "a😀b": emoji 4 byte, 2 đơn vị UTF-16.
    let e = "a😀b";
    assert_eq!(text_index::byte_to_utf16(e, 1), Ok(1));
    assert_eq!(text_index::byte_to_utf16(e, 5), Ok(3));
    assert_eq!(text_index::utf16_to_byte(e, 3), Ok(5));
    assert_eq!(
        text_index::utf16_to_byte(e, 2),
        Err(TextIndexError::NotCharBoundary),
        "giữa cặp surrogate"
    );
    assert_eq!(
        text_index::utf16_to_byte(e, 99),
        Err(TextIndexError::OutOfRange)
    );
}

/// Bảo vệ: `text_index` theo grapheme và từ (UAX #29), dùng cho di chuyển con trỏ, xoá lùi và chọn
/// từ: dấu tổ hợp thuộc cùng grapheme với chữ gốc.
#[test]
fn text_index_graphemes_and_words() {
    // "e" + U+0301 (2 byte) là một grapheme; tổng 4 byte với "x".
    let s = "e\u{301}x";
    assert_eq!(s.len(), 4);
    assert_eq!(text_index::grapheme_count(s), 2);
    assert_eq!(text_index::next_grapheme(s, 0), Ok(Some(3)));
    assert_eq!(text_index::next_grapheme(s, 3), Ok(Some(4)));
    assert_eq!(text_index::next_grapheme(s, 4), Ok(None));
    assert_eq!(text_index::prev_grapheme(s, 3), Ok(Some(0)));
    assert_eq!(text_index::prev_grapheme(s, 0), Ok(None));
    assert_eq!(
        text_index::next_grapheme(s, 1),
        Err(TextIndexError::NotGraphemeBoundary)
    );
    assert_eq!(text_index::byte_to_grapheme(s, 3), Ok(1));
    assert_eq!(text_index::grapheme_to_byte(s, 2), Ok(4));
    assert_eq!(
        text_index::grapheme_to_byte(s, 3),
        Err(TextIndexError::OutOfRange)
    );

    let words = "hello world";
    assert_eq!(
        text_index::word_boundary(words, 0, Direction::Forward),
        Ok(5)
    );
    assert_eq!(
        text_index::word_boundary(words, 11, Direction::Backward),
        Ok(6)
    );
    assert_eq!(
        text_index::word_boundary("", 0, Direction::Forward),
        Ok(0),
        "chuỗi rỗng trả chính index"
    );
}

// ---------------------------------------------------------------------------------------------
// App, sự kiện, hẹn giờ (chạy bằng `headless::run`; app không vẽ nên KHÔNG cần GPU)
// ---------------------------------------------------------------------------------------------

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use macon_ui::engine::headless::{self, DEFAULT_MAX_EVENTS, HeadlessConfig, TimeMode};
use macon_ui::engine::input::{
    ButtonState, CursorIcon, Key, Modifiers, NamedKey, PhysicalKey, PointerButton, ScrollDelta,
};
use macon_ui::engine::platform::{App, Context, PlatformEvent, RedrawMode, WindowConfig};
use macon_ui::engine::scheduler::{MAX_TIMERS, Proxy, Scheduler, TimerId};
use macon_ui::engine::time::{Clock, ManualClock};
use macon_ui::engine::{FrameOutcome, ResourceBudget, ResourceStats, RetryReason};

type Log = Rc<RefCell<Vec<PlatformEvent>>>;

/// `App` kiểu "kịch bản": ghi lại mọi sự kiện rồi gọi `script` để test điều khiển `Context`.
struct Script<F: FnMut(&PlatformEvent, &mut Context)> {
    log: Log,
    script: F,
}

impl<F: FnMut(&PlatformEvent, &mut Context)> App for Script<F> {
    fn event(&mut self, event: PlatformEvent, ctx: &mut Context) {
        (self.script)(&event, ctx);
        self.log.borrow_mut().push(event);
    }
}

fn script_app<F: FnMut(&PlatformEvent, &mut Context)>(script: F) -> (Script<F>, Log) {
    let log = Log::default();
    (
        Script {
            log: Rc::clone(&log),
            script,
        },
        log,
    )
}

/// Cấu hình headless xác định: đồng hồ ảo, chạy tối đa `duration`.
fn virtual_config(duration: Duration) -> HeadlessConfig {
    HeadlessConfig::new(Size::new(96.0, 48.0))
        .with_time(TimeMode::Virtual)
        .with_duration(Some(duration))
}

/// Chạy `app` bằng `headless::run`; app của các test này KHÔNG vẽ nên không bao giờ tạo
/// `OffscreenRenderer` (không cần adapter GPU). Trả `None` (bỏ qua) nếu máy không có font hệ thống,
/// vì `headless::run` luôn tạo `TextSystem::new()?` ở lúc khởi tạo và trả `Error::Font`. Đặt
/// `MACON_REQUIRE_GPU` thì thiếu font là lỗi, theo quy ước của engine.
fn run_or_skip(config: HeadlessConfig, app: impl App) -> Option<Result<(), Error>> {
    match headless::run(config, app, |_| panic!("app của test này không được vẽ")) {
        Err(Error::Font(reason)) => {
            assert!(
                std::env::var_os("MACON_REQUIRE_GPU").is_none(),
                "MACON_REQUIRE_GPU đã đặt nhưng máy không có font hệ thống: {reason}"
            );
            eprintln!("SKIPPED: máy không có font hệ thống ({reason})");
            None
        }
        other => Some(other),
    }
}

fn count(log: &Log, matches: impl Fn(&PlatformEvent) -> bool) -> usize {
    log.borrow().iter().filter(|e| matches(e)).count()
}

/// Bảo vệ: `HeadlessConfig::new` có các mặc định mà lớp UI/test dựa vào, và các trường công khai.
#[test]
fn headless_config_defaults() {
    let config = HeadlessConfig::new(Size::new(10.0, 20.0));
    assert_eq!(config.size, Size::new(10.0, 20.0));
    assert_eq!(config.scale_factor, 1.0);
    assert_eq!(config.time, TimeMode::Real);
    assert_eq!(TimeMode::default(), TimeMode::Real);
    assert_eq!(config.duration, None);
    assert!(!config.prefer_software);
    assert_eq!(config.max_events, DEFAULT_MAX_EVENTS);
}

/// Bảo vệ: `WindowConfig` dựng bằng `WindowConfig::new` (title + size) như ví dụ của SDK, và `RedrawMode`
/// mặc định là `OnDemand`.
#[test]
fn window_config_and_redraw_mode_defaults() {
    let config = WindowConfig::new("Macon", Size::new(640.0, 360.0));
    assert_eq!(config.clone(), config);
    assert_eq!(RedrawMode::default(), RedrawMode::OnDemand);
    assert_ne!(RedrawMode::OnDemand, RedrawMode::Continuous);
}

/// Bảo vệ: một struct `impl App` biên dịch được và nhận `Resized` đầu tiên với đúng kích thước và
/// hệ số tỉ lệ của cấu hình; `ctx.exit()` kết thúc vòng lặp ngay (`Ok`).
#[test]
fn app_receives_resized_first_and_can_exit() {
    let config = HeadlessConfig::new(Size::new(123.0, 45.0)).with_scale_factor(2.0);
    let (app, log) = script_app(|_, ctx| ctx.exit());
    let Some(result) = run_or_skip(config, app) else {
        return;
    };
    result.expect("app thoát bình thường");
    assert_eq!(
        *log.borrow(),
        [PlatformEvent::Resized {
            size: Size::new(123.0, 45.0),
            scale_factor: 2.0,
        }]
    );
}

/// Bảo vệ: mô hình event-driven: app không xin khung thì không có `RedrawRequested` nào, dù chạy
/// 100 ms thời gian ảo.
#[test]
fn idle_app_gets_no_redraw() {
    let (app, log) = script_app(|_, _| {});
    let Some(result) = run_or_skip(virtual_config(Duration::from_millis(100)), app) else {
        return;
    };
    result.expect("chạy hết duration");
    assert_eq!(log.borrow().len(), 1, "chỉ có Resized: {:?}", log.borrow());
    assert!(matches!(log.borrow()[0], PlatformEvent::Resized { .. }));
}

/// Bảo vệ: `ctx.request_redraw()` (chế độ `OnDemand`) cho đúng một `RedrawRequested`; app không
/// gọi `draw`/`clear` nên không present và không cần GPU.
#[test]
fn request_redraw_gives_exactly_one_redraw_event() {
    let (app, log) = script_app(|event, ctx| {
        if matches!(event, PlatformEvent::Resized { .. }) {
            ctx.request_redraw();
        }
    });
    let Some(result) = run_or_skip(virtual_config(Duration::from_millis(100)), app) else {
        return;
    };
    result.expect("chạy hết duration");
    let events = log.borrow();
    assert_eq!(events.len(), 2, "{events:?}");
    assert_eq!(events[1], PlatformEvent::RedrawRequested);
}

/// Bảo vệ: `RedrawMode::Continuous` tự xin khung kế tiếp sau mỗi khung (nhịp danh nghĩa 60 Hz),
/// nên trong 500 ms thời gian ảo nhận nhiều `RedrawRequested`; trở lại `OnDemand` thì dừng.
#[test]
fn continuous_mode_keeps_requesting_frames_until_switched_off() {
    let frames = Rc::new(Cell::new(0_u32));
    let seen = Rc::clone(&frames);
    let (app, _log) = script_app(move |event, ctx| match event {
        PlatformEvent::Resized { .. } => ctx.set_redraw_mode(RedrawMode::Continuous),
        PlatformEvent::RedrawRequested => {
            seen.set(seen.get() + 1);
            if seen.get() == 5 {
                ctx.set_redraw_mode(RedrawMode::OnDemand);
            }
        }
        _ => {}
    });
    let Some(result) = run_or_skip(virtual_config(Duration::from_millis(500)), app) else {
        return;
    };
    result.expect("chạy hết duration");
    assert_eq!(frames.get(), 5, "dừng đúng khi app chuyển về OnDemand");
}

/// Bảo vệ: hẹn giờ `set_timer_after` phát đúng một `Timer(id)` với chính `TimerId` được trả về,
/// không gây khung; hẹn bị huỷ thì không phát và `cancel_timer` trả `false` lần thứ hai.
#[test]
fn timers_fire_once_with_their_id_and_can_be_cancelled() {
    let ids: Rc<RefCell<Vec<TimerId>>> = Rc::default();
    let cancelled = Rc::new(Cell::new((false, false)));
    let (kept, flags) = (Rc::clone(&ids), Rc::clone(&cancelled));
    let (app, log) = script_app(move |event, ctx| {
        if matches!(event, PlatformEvent::Resized { .. }) {
            let keep = ctx.set_timer_after(Duration::from_millis(30)).expect("hẹn");
            let gone = ctx.set_timer_after(Duration::from_millis(10)).expect("hẹn");
            let first = ctx.cancel_timer(gone);
            let second = ctx.cancel_timer(gone);
            flags.set((first, second));
            kept.borrow_mut().push(keep);
        }
    });
    let Some(result) = run_or_skip(virtual_config(Duration::from_secs(1)), app) else {
        return;
    };
    result.expect("chạy hết duration");
    assert_eq!(cancelled.get(), (true, false));
    let keep = ids.borrow()[0];
    let timers: Vec<_> = log
        .borrow()
        .iter()
        .filter_map(|e| match e {
            PlatformEvent::Timer(id) => Some(*id),
            _ => None,
        })
        .collect();
    assert_eq!(timers, [keep], "đúng một Timer, của hẹn không bị huỷ");
    assert_eq!(count(&log, |e| *e == PlatformEvent::RedrawRequested), 0);
}

/// Bảo vệ: hẹn giờ tràn (`Duration::MAX`) trả `Err(Error::Budget)` cho app, không panic.
#[test]
fn timer_overflow_is_a_budget_error() {
    let outcome = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&outcome);
    let (app, _log) = script_app(move |event, ctx| {
        if matches!(event, PlatformEvent::Resized { .. }) {
            sink.borrow_mut()
                .push(ctx.set_timer_after(Duration::MAX).err());
            sink.borrow_mut()
                .push(ctx.request_redraw_after(Duration::MAX).err());
        }
    });
    let Some(result) = run_or_skip(virtual_config(Duration::from_millis(10)), app) else {
        return;
    };
    result.expect("chạy hết duration");
    let outcome = outcome.borrow();
    assert!(matches!(outcome[0], Some(Error::Budget(_))), "{outcome:?}");
    assert!(matches!(outcome[1], Some(Error::Budget(_))), "{outcome:?}");
}

/// Bảo vệ: `Proxy` (luồng nền gọi `wake`) làm app nhận `PlatformEvent::Woken`; sau khi vòng lặp
/// đóng thì `wake()` trả lỗi (không panic) để luồng nền biết dừng.
#[test]
fn proxy_wake_delivers_woken_then_errors_after_loop_closes() {
    let proxy: Rc<RefCell<Option<Proxy>>> = Rc::default();
    let slot = Rc::clone(&proxy);
    let (app, log) = script_app(move |event, ctx| match event {
        PlatformEvent::Resized { .. } => {
            let p = ctx.proxy();
            p.wake().expect("vòng lặp còn mở");
            *slot.borrow_mut() = Some(p);
        }
        PlatformEvent::Woken => ctx.exit(),
        _ => {}
    });
    let Some(result) = run_or_skip(virtual_config(Duration::from_secs(1)), app) else {
        return;
    };
    result.expect("thoát bình thường");
    let events = log.borrow();
    assert_eq!(events.len(), 2, "{events:?}");
    assert_eq!(events[1], PlatformEvent::Woken);
    let proxy = proxy.borrow().clone().expect("đã giữ proxy");
    assert!(
        matches!(proxy.wake(), Err(Error::EventLoop(_))),
        "vòng lặp đã đóng"
    );
    assert!(matches!(proxy.request_redraw(), Err(Error::EventLoop(_))));
}

/// Bảo vệ: `Proxy` là `Clone + Send + Sync` (giao cho luồng nền); `TimerId` là `Copy + Eq + Hash`.
#[test]
fn proxy_and_timer_id_trait_contract() {
    fn assert_send_sync_clone<T: Send + Sync + Clone>() {}
    fn assert_id<T: Copy + Eq + std::hash::Hash + Ord + std::fmt::Debug>() {}
    assert_send_sync_clone::<Proxy>();
    assert_id::<TimerId>();
}

/// Bảo vệ: app tự hẹn giờ 0 ms mãi mãi bị chặn bằng `Error::Budget` khi vượt `max_events`, thay
/// vì chạy vô hạn (đồng hồ ảo không tiến nên `duration` không bao giờ tới).
#[test]
fn runaway_app_hits_the_event_budget() {
    let config = virtual_config(Duration::from_secs(3600)).with_max_events(50);
    let (app, log) = script_app(|event, ctx| {
        if matches!(
            event,
            PlatformEvent::Resized { .. } | PlatformEvent::Timer(_)
        ) {
            let _ = ctx.set_timer_after(Duration::ZERO);
        }
    });
    let Some(result) = run_or_skip(config, app) else {
        return;
    };
    assert!(matches!(result, Err(Error::Budget(_))), "{result:?}");
    assert!(log.borrow().len() <= 50, "{}", log.borrow().len());
}

/// Bảo vệ: `Context` cho app đo chữ và đọc thống kê tài nguyên; chưa vẽ khung nào thì thống kê
/// bằng mặc định. Các lệnh `set_budget`/`set_cursor` chấp nhận giá trị hợp lệ, và
/// `set_ime_cursor_area` trả `Err(Error::InvalidSize)` với vùng không hữu hạn hoặc âm.
#[test]
fn context_measure_stats_and_commands() {
    let measured = Rc::new(Cell::new(None));
    let stats = Rc::new(Cell::new(None));
    let ime = Rc::new(RefCell::new(Vec::new()));
    let (m, s, i) = (Rc::clone(&measured), Rc::clone(&stats), Rc::clone(&ime));
    let (app, _log) = script_app(move |event, ctx| {
        if matches!(event, PlatformEvent::Resized { .. }) {
            m.set(Some(ctx.measure_text("Việt Nam", &TextStyle::new(14.0))));
            s.set(Some(ctx.resource_stats()));
            ctx.set_budget(ResourceBudget::new(64 << 20, 64 << 20));
            ctx.set_cursor(CursorIcon::Pointer);
            let ok = rect(1.0, 2.0, 0.0, 16.0);
            i.borrow_mut().push(ctx.set_ime_cursor_area(ok));
            for bad in [
                rect(f32::NAN, 0.0, 1.0, 1.0),
                rect(0.0, 0.0, -1.0, 1.0),
                rect(0.0, f32::INFINITY, 1.0, 1.0),
            ] {
                i.borrow_mut().push(ctx.set_ime_cursor_area(bad));
            }
        }
    });
    let Some(result) = run_or_skip(virtual_config(Duration::from_millis(10)), app) else {
        return;
    };
    result.expect("chạy hết duration");

    let size = measured.get().expect("đã đo");
    assert!(size.width > 0.0 && size.width.is_finite(), "{size:?}");
    assert!(size.height > 0.0 && size.height.is_finite(), "{size:?}");
    assert_eq!(stats.get(), Some(ResourceStats::default()));
    let ime = ime.borrow();
    assert_eq!(ime[0], Ok(()));
    for bad in &ime[1..] {
        assert!(matches!(bad, Err(Error::InvalidSize(_))), "{bad:?}");
    }
}

/// Bảo vệ: `PlatformEvent` dựng được mọi nhóm sự kiện input mà UI xử lý, là `Clone + PartialEq +
/// Debug`, và `match` bên ngoài crate bắt buộc có nhánh `_` (`#[non_exhaustive]`).
#[test]
fn platform_event_variants_clone_and_compare() {
    let at = Point::new(3.0, 4.0);
    let events = [
        PlatformEvent::CloseRequested,
        PlatformEvent::Resized {
            size: Size::new(10.0, 10.0),
            scale_factor: 1.5,
        },
        PlatformEvent::RedrawRequested,
        PlatformEvent::PointerMoved { position: at },
        PlatformEvent::PointerLeft,
        PlatformEvent::PointerButton {
            button: PointerButton::Primary,
            state: ButtonState::Pressed,
            position: at,
        },
        PlatformEvent::Scroll {
            delta: ScrollDelta::Lines { x: 0.0, y: -1.0 },
            position: at,
        },
        PlatformEvent::key(
            Key::Named(NamedKey::Enter),
            ButtonState::Released,
            false,
            Modifiers::default(),
        ),
        PlatformEvent::key_with_physical(
            Key::Character("a".into()),
            PhysicalKey::KeyA,
            ButtonState::Pressed,
            true,
            Modifiers {
                ctrl: true,
                ..Modifiers::default()
            },
        ),
        PlatformEvent::TextInput("ữ".into()),
        PlatformEvent::ImeEnabled,
        PlatformEvent::ImeDisabled,
        PlatformEvent::ImePreedit {
            text: "ấ".into(),
            cursor: Some((0, 3)),
        },
        PlatformEvent::ModifiersChanged(Modifiers::default()),
        PlatformEvent::FocusChanged(true),
        PlatformEvent::MaximizedChanged(true),
        PlatformEvent::Woken,
        PlatformEvent::Frame(FrameOutcome::Success { presented: true }),
    ];
    for event in &events {
        assert_eq!(&event.clone(), event);
        assert!(!format!("{event:?}").is_empty());
    }
    assert_ne!(events[0], events[2]);

    let label = |e: &PlatformEvent| match e {
        PlatformEvent::CloseRequested => "close",
        PlatformEvent::Woken => "woken",
        _ => "other",
    };
    assert_eq!(label(&events[0]), "close");
    assert_eq!(label(&events[1]), "other");
}

/// Bảo vệ: lớp UI ghép lần nhấn với lần nhả bằng `PlatformEvent::Key::physical` (`crate::keyboard`). Cần:
/// `PhysicalKey` là `Copy + Eq`; `key_with_physical` giữ đúng phím vật lý; `key` đoán theo bố cục US nên
/// `"!"` (Shift+1) và `"1"` cùng `Digit1`; phím logic không nhận diện được ra `Unidentified(0)` (mã "không phân
/// biệt", lớp UI so thêm phím logic); mã quét khác nhau là phím khác nhau.
#[test]
fn physical_keys_pair_presses_and_releases() {
    fn physical(event: &PlatformEvent) -> PhysicalKey {
        match event {
            PlatformEvent::Key { physical, .. } => *physical,
            other => panic!("không phải sự kiện phím: {other:?}"),
        }
    }
    let none = Modifiers::default();
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    let bang = PlatformEvent::key(
        Key::Character("!".into()),
        ButtonState::Pressed,
        false,
        shift,
    );
    let one = PlatformEvent::key(
        Key::Character("1".into()),
        ButtonState::Released,
        false,
        none,
    );
    assert_eq!(physical(&bang), PhysicalKey::Digit1);
    assert_eq!(physical(&bang), physical(&one));
    let unknown = PlatformEvent::key(Key::Unidentified, ButtonState::Pressed, false, none);
    assert_eq!(physical(&unknown), PhysicalKey::Unidentified(0));
    let explicit = PlatformEvent::key_with_physical(
        Key::Unidentified,
        PhysicalKey::Unidentified(57),
        ButtonState::Pressed,
        false,
        none,
    );
    assert_eq!(physical(&explicit), PhysicalKey::Unidentified(57));
    assert_ne!(PhysicalKey::Unidentified(57), PhysicalKey::Unidentified(58));
    let copied: PhysicalKey = physical(&explicit);
    assert_eq!(copied, physical(&explicit));
}

/// Bảo vệ: `FrameOutcome`/`RetryReason` dựng và so sánh được; `match` cần nhánh `_`.
#[test]
fn frame_outcome_contract() {
    let outcomes = [
        FrameOutcome::Success { presented: false },
        FrameOutcome::NeedsRetry(RetryReason::AtlasReset),
        FrameOutcome::NeedsRetry(RetryReason::SurfaceReconfigured),
        FrameOutcome::NeedsRetry(RetryReason::SurfaceTimeout),
        FrameOutcome::ResourceExhausted,
        FrameOutcome::GpuError(Error::Device("mất thiết bị".into())),
    ];
    for outcome in &outcomes {
        assert_eq!(&outcome.clone(), outcome);
        let label = match outcome {
            FrameOutcome::Success { .. } => "ok",
            FrameOutcome::NeedsRetry(_) => "retry",
            FrameOutcome::ResourceExhausted => "exhausted",
            FrameOutcome::GpuError(_) => "gpu",
            _ => "other",
        };
        assert_ne!(
            label, "other",
            "biến thể đã biết phải được ánh xạ: {outcome:?}"
        );
    }
    assert_ne!(outcomes[0], FrameOutcome::Success { presented: true });
}

/// Bảo vệ: `Scheduler` (hẹn giờ một lần theo deadline) trên đồng hồ ảo: lấy hẹn theo thứ tự
/// deadline rồi thứ tự tạo, không bao giờ sớm, huỷ hai lần trả `false`, tràn trả `Error::Budget`.
#[test]
fn scheduler_orders_cancels_and_reports_overflow() {
    assert_eq!(MAX_TIMERS, 65_536, "đổi giới hạn là đổi hợp đồng");
    let clock = ManualClock::new();
    let mut scheduler = Scheduler::new();
    assert!(scheduler.is_empty());
    assert_eq!(scheduler.next_deadline(), None);

    let t50 = scheduler
        .after(clock.now(), Duration::from_millis(50))
        .unwrap();
    let t10 = scheduler
        .after(clock.now(), Duration::from_millis(10))
        .unwrap();
    let t10b = scheduler
        .after(clock.now(), Duration::from_millis(10))
        .unwrap();
    let t20 = scheduler
        .after(clock.now(), Duration::from_millis(20))
        .unwrap();
    assert_eq!(scheduler.len(), 4);
    assert_eq!(
        scheduler.next_deadline(),
        Some(clock.now() + Duration::from_millis(10))
    );

    assert!(scheduler.cancel(t20));
    assert!(!scheduler.cancel(t20), "đã huỷ");
    assert_eq!(scheduler.len(), 3);

    clock.advance(Duration::from_millis(9));
    assert!(
        scheduler.take_due(clock.now()).is_empty(),
        "không bao giờ sớm"
    );
    clock.advance(Duration::from_millis(1));
    assert_eq!(scheduler.take_due(clock.now()), [t10, t10b]);
    assert!(!scheduler.cancel(t10), "đã bắn");

    clock.advance(Duration::from_secs(1));
    assert_eq!(scheduler.take_due(clock.now()), [t50]);
    assert!(scheduler.is_empty());

    // Deadline đã qua vẫn hợp lệ: đến hạn ở lần lấy kế tiếp.
    let past: Instant = clock.now();
    clock.advance(Duration::from_millis(1));
    let late = scheduler.at(past).unwrap();
    assert_eq!(scheduler.take_due(clock.now()), [late]);

    assert!(matches!(
        scheduler.after(clock.now(), Duration::MAX),
        Err(Error::Budget(_))
    ));
}

/// Bảo vệ: `ManualClock` chỉ tiến khi được `advance` và không bao giờ lùi.
#[test]
fn manual_clock_only_moves_when_advanced() {
    let clock = ManualClock::new();
    let start = clock.now();
    assert_eq!(clock.now(), start);
    clock.advance(Duration::from_millis(5));
    assert_eq!(clock.now(), start + Duration::from_millis(5));
    clock.advance(Duration::ZERO);
    assert_eq!(clock.now(), start + Duration::from_millis(5));
}

// ---------------------------------------------------------------------------------------------
// Offscreen: `Image` (thuần CPU) và `OffscreenRenderer` (cần adapter GPU; tự bỏ qua nếu không có)
// ---------------------------------------------------------------------------------------------

use macon_ui::engine::Diagnostics;
use macon_ui::engine::offscreen::{Image, OffscreenConfig, OffscreenRenderer};

/// Bộ vẽ phần mềm, hoặc `None` (test tự bỏ qua) nếu máy không có adapter/thiết bị GPU phù hợp.
/// Đặt `MACON_REQUIRE_GPU` thì thiếu adapter là lỗi, theo quy ước `MACON_REQUIRE_GPU` của engine (docs/SDK.md của engine từ main sau #77, không có ở rev ghim dd2c26a).
/// Chỉ `NoAdapter` được coi là "không có GPU"; `Device` (tạo device/validation hỏng) và lỗi khác là lỗi thật, panic.
fn renderer_or_skip() -> Option<OffscreenRenderer> {
    match OffscreenRenderer::new(OffscreenConfig::new().with_prefer_software(true)) {
        Ok(renderer) => {
            // Ghi tên adapter thật vào log để CI đối chiếu (job lavapipe yêu cầu có `llvmpipe`).
            eprintln!(
                "adapter (prefer_software=true): {}",
                renderer.adapter_name()
            );
            Some(renderer)
        }
        Err(Error::NoAdapter(reason)) => {
            assert!(
                std::env::var_os("MACON_REQUIRE_GPU").is_none(),
                "MACON_REQUIRE_GPU đã đặt nhưng không có adapter GPU: {reason}"
            );
            eprintln!("SKIPPED: không có adapter GPU ({reason})");
            None
        }
        Err(other) => panic!("OffscreenRenderer::new trả lỗi không mong đợi: {other}"),
    }
}

/// So sánh pixel với dung sai 1/255 mỗi kênh (làm tròn chuyển đổi sRGB giữa các adapter).
fn assert_pixel(image: &Image, x: u32, y: u32, want: [u8; 4]) {
    let got = image.pixel(x, y);
    assert!(
        got.iter().zip(want).all(|(g, w)| g.abs_diff(w) <= 1),
        "pixel ({x}, {y}): có {got:?}, cần {want:?}"
    );
}

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const WHITE_PIXEL: [u8; 4] = [255, 255, 255, 255];

/// Bảo vệ (CPU): `Image` có trường công khai, `pixel` đọc RGBA theo hàng từ góc trên-trái, và
/// `max_channel_diff` trả `None` khi khác kích thước.
#[test]
fn image_pixel_and_diff() {
    let a = Image {
        width: 2,
        height: 1,
        rgba: vec![1, 2, 3, 4, 10, 20, 30, 40],
    };
    assert_eq!(a.pixel(0, 0), [1, 2, 3, 4]);
    assert_eq!(a.pixel(1, 0), [10, 20, 30, 40]);
    assert_eq!(a.max_channel_diff(&a.clone()), Some(0));
    let b = Image {
        rgba: vec![1, 2, 3, 4, 10, 20, 30, 45],
        ..a.clone()
    };
    assert_eq!(a.max_channel_diff(&b), Some(5));
    let other_size = Image {
        width: 1,
        height: 2,
        rgba: vec![0; 8],
    };
    assert_eq!(a.max_channel_diff(&other_size), None);
}

/// Bảo vệ (CPU): `Image::pixel` ngoài ảnh là panic có chủ ý (đã ghi trong tài liệu), không đọc
/// lệch sang hàng khác.
#[test]
#[should_panic]
fn image_pixel_outside_panics() {
    let image = Image {
        width: 2,
        height: 2,
        rgba: vec![0; 16],
    };
    let _ = image.pixel(2, 0);
}

/// Bảo vệ (CPU): `Image::write_png` ghi được tệp PNG, và đường không ghi được trả
/// `Error::Image` (không panic).
#[test]
fn image_write_png_reports_io_errors() {
    let image = Image {
        width: 1,
        height: 1,
        rgba: vec![255, 0, 0, 255],
    };
    let dir = std::env::temp_dir().join(format!("macon-ui-contract-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("tạo thư mục tạm");
    let file = dir.join("pixel.png");
    image.write_png(&file).expect("ghi được PNG");
    let bytes = std::fs::read(&file).expect("đọc lại");
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "chữ ký PNG");
    std::fs::remove_dir_all(&dir).expect("dọn thư mục tạm");

    assert!(matches!(
        image.write_png(dir.join("khong-ton-tai").join("pixel.png")),
        Err(Error::Image(_))
    ));
}

/// Bảo vệ (GPU): kích thước ảnh là `ceil(size * scale_factor)` pixel, RGBA 8 bit liên tục, và danh
/// sách rỗng cho ra toàn màu `clear`.
#[test]
fn offscreen_image_size_is_ceil_of_scaled_size() {
    let Some(mut renderer) = renderer_or_skip() else {
        return;
    };
    assert!(!renderer.adapter_name().is_empty());
    let image = renderer
        .render(
            &DisplayList::new(),
            Size::new(5.5, 2.2),
            2.0,
            Color::rgb(0.0, 0.0, 1.0),
            None,
        )
        .expect("vẽ được danh sách rỗng, không cần TextSystem");
    assert_eq!((image.width, image.height), (11, 5));
    assert_eq!(image.rgba.len(), 11 * 5 * 4);
    for (x, y) in [(0, 0), (10, 4), (5, 2)] {
        assert_pixel(&image, x, y, BLUE);
    }
}

/// Bảo vệ (GPU): thứ tự vẽ từ dưới lên trên, clip chỉ cắt nội dung bên trong nhóm, gốc toạ độ ở
/// góc trên-trái, và cảnh đơn giản không làm `Diagnostics` đếm gì bị bỏ.
#[test]
fn offscreen_draw_order_and_clip() {
    let Some(mut renderer) = renderer_or_skip() else {
        return;
    };
    let mut list = DisplayList::new();
    list.push_rect(RectPrimitive::new(
        rect(0.0, 0.0, 8.0, 8.0),
        Color::rgb(1.0, 0.0, 0.0),
    ));
    list.push_rect(RectPrimitive::new(
        rect(4.0, 4.0, 8.0, 8.0),
        Color::rgb(0.0, 1.0, 0.0),
    ));
    let mut inside = DisplayList::new();
    inside.push_rect(RectPrimitive::new(rect(0.0, 0.0, 16.0, 16.0), Color::WHITE));
    list.push_clip(
        ClipGroup::new(ClipShape::Rect(rect(8.0, 0.0, 8.0, 8.0)), inside).expect("clip hợp lệ"),
    );

    let image = renderer
        .render(
            &list,
            Size::new(16.0, 16.0),
            1.0,
            Color::rgb(0.0, 0.0, 1.0),
            None,
        )
        .expect("vẽ được");
    assert_eq!((image.width, image.height), (16, 16));
    assert_pixel(&image, 2, 2, RED);
    assert_pixel(&image, 6, 6, GREEN); // rect xanh lá đè lên rect đỏ
    assert_pixel(&image, 10, 10, GREEN);
    assert_pixel(&image, 10, 6, WHITE_PIXEL); // trong clip
    assert_pixel(&image, 6, 2, RED); // ngoài clip: hộp trắng không lan sang
    assert_pixel(&image, 14, 14, BLUE);
    assert_pixel(&image, 2, 10, BLUE);
    assert_eq!(
        renderer.resource_stats().diagnostics,
        Diagnostics::default()
    );
}

/// Bảo vệ (GPU): chữ vẽ được khi truyền `TextSystem`; ảnh có pixel khác màu nền.
#[test]
fn offscreen_renders_text_with_a_text_system() {
    let Some(mut text) = system_text_or_skip() else {
        return;
    };
    let Some(mut renderer) = renderer_or_skip() else {
        return;
    };
    let mut list = DisplayList::new();
    list.push_text(TextPrimitive::new(
        Point::new(2.0, 2.0),
        "Hi",
        Color::WHITE,
        TextStyle::new(20.0),
    ));
    let image = renderer
        .render(
            &list,
            Size::new(64.0, 32.0),
            1.0,
            Color::BLACK,
            Some(&mut text),
        )
        .expect("vẽ được chữ");
    let lit = image
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[..3] != [0, 0, 0])
        .count();
    assert!(lit > 0, "chữ trắng phải làm sáng ít nhất một pixel");
}

/// Bảo vệ (GPU, font thật): nhãn `wrap` rộng vừa chữ (`Hug`) vẽ ra đúng ảnh của nhãn không xuống dòng ở scale
/// lẻ. `max_width` lúc này bằng đúng số `measure` trả về, nên engine không được làm rớt từ cuối (engine#234,
/// macon-ui#68).
#[test]
fn offscreen_wrap_label_that_hugs_its_text_stays_on_one_line() {
    use macon_ui::components::Element;
    use macon_ui::layouts::{LayoutInput, layout};
    use macon_ui::paint::{PaintInput, paint};
    use macon_ui::runtime::UiRuntime;
    use macon_ui::themes::Theme;

    let Some(mut text) = system_text_or_skip() else {
        return;
    };
    let Some(mut renderer) = renderer_or_skip() else {
        return;
    };
    let viewport = Size::new(640.0, 80.0);
    let mut wrapped_lines = Vec::new();
    for words in [
        "Lưu thay đổi",
        "Save changes",
        "Huỷ bỏ",
        "Mở tệp gần đây",
        "Cài đặt nâng cao",
        "Open recent file",
        "Đăng nhập bằng tài khoản khác",
        "The quick brown fox jumps over the lazy dog",
    ] {
        // Cỡ lẻ: font 2048 đơn vị/em ở cỡ nguyên cộng dồn gần như không sai số `f32`, không lộ lỗi.
        for size in [11.3, 12.0, 12.7, 13.3, 14.0, 14.9, 16.1, 18.7] {
            let mut theme = Theme::light();
            theme.typography.body = size;
            for scale in [1.25, 1.5, 1.75] {
                let mut image_of = |wrap: bool| {
                    let root: Element<()> = Element::column(vec![Element::label(words).wrap(wrap)]);
                    let mut runtime = UiRuntime::new();
                    runtime.reconcile(&root).expect("reconcile");
                    let tree = layout(
                        &root,
                        &LayoutInput::new(viewport, scale, &theme),
                        &mut text,
                        &runtime,
                    )
                    .expect("layout");
                    let list = paint(&root, &tree, &runtime, &PaintInput::new(&theme, scale))
                        .expect("paint");
                    renderer
                        .render(&list, viewport, scale, Color::WHITE, Some(&mut text))
                        .expect("vẽ được chữ")
                };
                let single = image_of(false);
                // Ảnh trắng trơn thì phép so bên dưới không nói gì.
                assert!(single.rgba.iter().any(|&c| c != 255), "không vẽ được chữ");
                if image_of(true) != single {
                    wrapped_lines.push((words, size, scale));
                }
            }
        }
    }
    assert!(
        wrapped_lines.is_empty(),
        "{} ca: {wrapped_lines:?}",
        wrapped_lines.len()
    );
}

/// Bảo vệ (GPU): các đường lỗi của `render` là `Error` có kiểu, không panic: có chữ mà không có
/// `TextSystem` (`Font`), kích thước 0/NaN/quá lớn (`InvalidSize`), vượt ngân sách (`Budget`); sau
/// khi đặt lại ngân sách thì vẽ lại được.
#[test]
fn offscreen_error_contract() {
    let Some(mut renderer) = renderer_or_skip() else {
        return;
    };
    let mut with_text = DisplayList::new();
    with_text.push_text(TextPrimitive::new(
        Point::default(),
        "x",
        Color::WHITE,
        TextStyle::new(12.0),
    ));
    assert!(matches!(
        renderer.render(&with_text, Size::new(8.0, 8.0), 1.0, Color::BLACK, None),
        Err(Error::Font(_))
    ));

    let empty = DisplayList::new();
    for (size, scale) in [
        (Size::new(0.0, 8.0), 1.0),
        (Size::new(8.0, 0.0), 1.0),
        (Size::new(f32::NAN, 8.0), 1.0),
        (Size::new(8.0, 8.0), 0.0),
        (Size::new(8.0, 8.0), f32::NAN),
        (Size::new(1.0e9, 8.0), 1.0),
    ] {
        assert!(
            matches!(
                renderer.render(&empty, size, scale, Color::BLACK, None),
                Err(Error::InvalidSize(_))
            ),
            "{size:?} x{scale}"
        );
    }

    renderer.set_budget(ResourceBudget::new(1, 1));
    assert!(matches!(
        renderer.render(&empty, Size::new(8.0, 8.0), 1.0, Color::BLACK, None),
        Err(Error::Budget(_))
    ));
    renderer.set_budget(ResourceBudget::default());
    assert!(
        renderer
            .render(&empty, Size::new(8.0, 8.0), 1.0, Color::BLACK, None)
            .is_ok()
    );
}
