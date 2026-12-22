//! Phần tử ảnh (U-IMAGE): kiểu mô tả ở `components/kinds/image.rs`, và phép đặt ảnh vào vùng nội dung theo lưới pixel.

pub use crate::components::kinds::image::{Image, ImageFit, ImageSource};

use crate::engine::geometry::{Point, Rect, Size};

/// Phần hụt (pixel) của cỡ phát ra. Engine lấy cỡ đích bằng `ceil(dp × scale)`, nên cỡ đúng `n / scale` có thể thành
/// `n + 1` pixel vì sai số `f32`, làm nhoè cả ảnh 1:1.
const PIXEL_SLACK: f32 = 0.25;

/// Chỗ vẽ một ảnh (dp): `dest` là cả ảnh, `clip` là vùng nội dung. Cả hai nằm trên lưới pixel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Placed {
    pub(crate) dest: Rect,
    pub(crate) clip: Rect,
}

/// Đặt ảnh cỡ tự nhiên `natural` (dp) vào `content` (dp) theo `fit`, ở tỉ lệ `scale`. Tính bằng pixel nguyên: gốc làm
/// tròn, ảnh căn giữa (`Cover`/`None` có thể lớn hơn `content`: người gọi cắt theo `clip`), mỗi cạnh ít nhất 1 pixel.
/// `None` khi không có gì để vẽ: `scale` không hợp lệ, hoặc ảnh hay vùng rỗng.
#[cfg_attr(not(test), expect(dead_code, reason = "painter của U-IMAGE 1b dùng"))]
pub(crate) fn place(content: Rect, natural: Size, fit: ImageFit, scale: f32) -> Option<Placed> {
    if !(scale.is_finite() && scale > 0.0) {
        return None;
    }
    let px = |v: f32| f64::from((v * scale).round());
    let (left, top) = (px(content.origin.x), px(content.origin.y));
    let width = px(content.origin.x + content.size.width) - left;
    let height = px(content.origin.y + content.size.height) - top;
    let nat_w = f64::from(natural.width) * f64::from(scale);
    let nat_h = f64::from(natural.height) * f64::from(scale);
    let positive = |v: f64| v.is_finite() && v > 0.0;
    if !(width >= 1.0 && height >= 1.0 && positive(nat_w) && positive(nat_h)) {
        return None;
    }
    // `true`: khớp bề rộng làm chiều cao không vượt vùng.
    let wide = width * nat_h <= height * nat_w;
    let by_width = || (width, (width * nat_h / nat_w).round());
    let by_height = || ((height * nat_w / nat_h).round(), height);
    let (w, h) = match fit {
        ImageFit::Contain if wide => by_width(),
        ImageFit::Contain => by_height(),
        ImageFit::Cover if wide => by_height(),
        ImageFit::Cover => by_width(),
        ImageFit::Fill => (width, height),
        ImageFit::None => (nat_w.round(), nat_h.round()),
    };
    let (w, h) = (w.max(1.0), h.max(1.0));
    let rect = |x: f64, y: f64, w: f64, h: f64| {
        Rect::new(
            Point::new(x as f32 / scale, y as f32 / scale),
            Size::new(
                (w as f32 - PIXEL_SLACK) / scale,
                (h as f32 - PIXEL_SLACK) / scale,
            ),
        )
    };
    let x = left + ((width - w) / 2.0).floor();
    let y = top + ((height - h) / 2.0).floor();
    Some(Placed {
        dest: rect(x, y, w, h),
        clip: rect(left, top, width, height),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCALES: [f32; 5] = [1.0, 1.25, 1.5, 1.75, 2.0];
    const FITS: [ImageFit; 4] = [
        ImageFit::Contain,
        ImageFit::Cover,
        ImageFit::Fill,
        ImageFit::None,
    ];

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::new(Point::new(x, y), Size::new(w, h))
    }

    /// Pixel đích như engine lấy: gốc làm tròn, cỡ làm tròn lên. Cỡ được tính lại từ hai cạnh (như khi giao hai vùng
    /// cắt), nên sai số `f32` của phép trừ cũng được tính đến.
    fn pixels(r: Rect, scale: f32) -> (i64, i64, i64, i64) {
        let width = (r.origin.x + r.size.width) - r.origin.x;
        let height = (r.origin.y + r.size.height) - r.origin.y;
        (
            (r.origin.x * scale).round() as i64,
            (r.origin.y * scale).round() as i64,
            (width * scale).ceil() as i64,
            (height * scale).ceil() as i64,
        )
    }

    #[test]
    fn every_fit_keeps_its_promise_for_every_shape_and_scale() {
        let content = rect(10.0, 20.0, 120.0, 80.0);
        for scale in SCALES {
            for natural in [(200.0, 100.0), (100.0, 200.0), (50.0, 50.0), (3.0, 7.0)] {
                for fit in FITS {
                    let case = format!("{fit:?} {natural:?} @{scale}");
                    let natural = Size::new(natural.0, natural.1);
                    let placed = place(content, natural, fit, scale).expect("placed");
                    let (cx, cy, cw, ch) = pixels(placed.clip, scale);
                    let s = |v: f32| (v * scale).round() as i64;
                    assert_eq!((cx, cy), (s(10.0), s(20.0)), "{case}");
                    assert_eq!((cw, ch), (s(130.0) - cx, s(100.0) - cy), "{case}");
                    let (x, y, w, h) = pixels(placed.dest, scale);
                    // Căn giữa: hai lề lệch nhau không quá 1 pixel.
                    assert!(((x - cx) - (cx + cw - x - w)).abs() <= 1, "{case}");
                    assert!(((y - cy) - (cy + ch - y - h)).abs() <= 1, "{case}");
                    let aspect = f64::from(natural.width) / f64::from(natural.height);
                    let keeps_aspect = (w as f64 - h as f64 * aspect).abs() <= aspect.max(1.0);
                    match fit {
                        ImageFit::Contain => {
                            assert!(w <= cw && h <= ch && (w == cw || h == ch), "{case}");
                            assert!(keeps_aspect, "{case}: {w}x{h}");
                        }
                        ImageFit::Cover => {
                            assert!(w >= cw && h >= ch && (w == cw || h == ch), "{case}");
                            assert!(keeps_aspect, "{case}: {w}x{h}");
                        }
                        ImageFit::Fill => assert_eq!((w, h), (cw, ch), "{case}"),
                        ImageFit::None => {
                            let want = |v: f32| (v * scale).round() as i64;
                            assert_eq!(
                                (w, h),
                                (want(natural.width), want(natural.height)),
                                "{case}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_destination_has_exactly_n_pixels_at_every_position() {
        for scale in [1.0f32, 1.15, 1.25, 1.35, 1.5, 1.75, 2.0, 2.25] {
            for n in 1..400u32 {
                // Ảnh 1:1 ở mọi vị trí lẻ: `density` = `scale`, nên cỡ tự nhiên đúng `n` pixel.
                let side = n as f32 / scale;
                let x = (n % 97) as f32 / scale;
                let content = rect(x, x, side, side);
                let natural = Size::new(side, side);
                let placed = place(content, natural, ImageFit::None, scale).expect("placed");
                let (_, _, w, h) = pixels(placed.dest, scale);
                assert_eq!((w, h), (i64::from(n), i64::from(n)), "n {n} @{scale}");
                let (_, _, w, h) = pixels(placed.clip, scale);
                assert_eq!((w, h), (i64::from(n), i64::from(n)), "clip {n} @{scale}");
            }
        }
    }

    #[test]
    fn a_very_thin_image_stays_at_least_one_pixel() {
        let content = rect(0.0, 0.0, 10.0, 10.0);
        let placed = place(content, Size::new(1000.0, 1.0), ImageFit::Contain, 1.0);
        assert_eq!(pixels(placed.expect("placed").dest, 1.0).3, 1);
    }

    #[test]
    fn nothing_to_draw_gives_none() {
        let content = rect(0.0, 0.0, 10.0, 10.0);
        let natural = Size::new(4.0, 4.0);
        for scale in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert_eq!(place(content, natural, ImageFit::Contain, scale), None);
        }
        let zero = Size::new(0.0, 0.0);
        assert_eq!(place(content, zero, ImageFit::Fill, 1.0), None);
        let empty = rect(0.0, 0.0, 0.0, 10.0);
        assert_eq!(place(empty, natural, ImageFit::None, 1.0), None);
    }
}
