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
