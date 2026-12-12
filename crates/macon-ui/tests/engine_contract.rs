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

    let styled = plain.rounded(6.0).bordered(2.0, Color::BLACK);
    assert_eq!(styled.corner_radius, 6.0);
    let border = styled.border.expect("có viền");
    assert_eq!(border.width, 2.0);
    assert_eq!(border.color, Color::BLACK);
    // `RectPrimitive` là `Copy`: giá trị gốc không đổi.
    assert!(plain.border.is_none());
}

/// Bảo vệ: bán kính và độ dày viền hiệu dụng được kẹp vào `[0, min(w, h) / 2]` (NaN thành 0).
#[test]
fn rect_primitive_effective_values_are_clamped() {
    let base = RectPrimitive::new(rect(0.0, 0.0, 10.0, 20.0), Color::WHITE);
    assert_eq!(base.effective_corner_radius(), 0.0);
    assert_eq!(base.effective_border_width(), 0.0, "không viền thì 0");

    assert_eq!(base.rounded(3.0).effective_corner_radius(), 3.0);
    assert_eq!(base.rounded(100.0).effective_corner_radius(), 5.0);
    assert_eq!(base.rounded(-4.0).effective_corner_radius(), 0.0);
    assert_eq!(base.rounded(f32::NAN).effective_corner_radius(), 0.0);

    assert_eq!(
        base.bordered(2.0, Color::BLACK).effective_border_width(),
        2.0
    );
    assert_eq!(
        base.bordered(100.0, Color::BLACK).effective_border_width(),
        5.0
    );
    assert_eq!(
        base.bordered(-1.0, Color::BLACK).effective_border_width(),
        0.0
    );
}

/// Bảo vệ: `TextPrimitive::new` giữ nguyên nội dung (kể cả Unicode tổ hợp) và không có span.
#[test]
fn text_primitive_keeps_fields() {
    let style = TextStyle::new(16.0).wrapped(120.0);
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

/// Bảo vệ: `TextStyle` dựng bằng `new`/`wrapped` (sans-serif, không xuống dòng theo mặc định).
#[test]
fn text_style_builders() {
    let plain = TextStyle::new(14.0);
    assert_eq!(plain.size, 14.0);
    assert_eq!(plain.max_width, None);
    assert_eq!(plain.family, Default::default());
    assert_eq!(TextStyle::new(14.0).wrapped(80.0).max_width, Some(80.0));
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
/// `MACON_REQUIRE_GPU` thì thiếu font là lỗi, theo quy ước của engine (xem docs/SDK.md, mục 8).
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

    let narrow = TextStyle::new(16.0).wrapped(40.0);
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
    assert_eq!(
        layout.selection_rects(3..1).err(),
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
