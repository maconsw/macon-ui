# U-IMAGE: phần tử ảnh

## Lát 1a: layout và chỗ giữ sẵn (chưa vẽ ảnh)

Lát này không merge riêng: chờ 1b (vẽ) để không công khai một widget chưa vẽ được. Chữ ký dưới đây chờ duyệt.

API mới (`Experimental:`), ở `widgets::image`:

- `ImageSource::{new, placeholder, density}`
- `ImageFit::{Contain, Cover, Fill, None}` (`#[non_exhaustive]`, mặc định `Contain`)
- `Image::{new, fit, opacity, label}`
- `Element::image(Image)`; biến thể `ElementKind::Image(Image)`, tag `"image"`

Hành vi:

- Cỡ tự nhiên (dp) = pixel / `density`; cỡ 0 hay `density` không hợp lệ cho `0 × 0`.
- Trục `Hug` theo tỉ lệ khi trục kia là `Fixed`, hoặc rộng là `Fill`/bị co hay kẹp. Cao `Fill` thì rộng giữ cỡ tự nhiên.
- Cha hẹp hơn (cột, lớp chồng) thì ảnh co giữ tỉ lệ. `Align::Stretch` không giãn ảnh `Hug`.
- `min`/`max` thắng tỉ lệ. Khi cả hai trục `Hug`, chiều cao bị `max` kẹp thì bề rộng co theo (không dưới `min.width`):
  ảnh 1000×2000 với `max_size(300, 300)` cho 150×300. Rộng `Fixed`/`Fill` thì giữ nguyên. `min.height` không phóng ảnh.
- Không focus, không input. Đổi cỡ hoặc `density`: `LAYOUT | PAINT`; tay cầm, `fit`, `opacity`: `PAINT`; `label`: không bit.
- `paint` chỉ vẽ nền `surface` của phần tử.

Hàm `widgets::image::place` (nội bộ) tính chỗ vẽ theo pixel nguyên, sẵn cho 1b.

## Còn lại (1b, sau engine WP-IMG i2 và nâng rev)

- `ImageSource::region(PixelRegion)` và `Image::sampling(ImageSampling)`: hai kiểu engine chưa công khai ở rev đang ghim.
- Vẽ ảnh, `opacity`/`disabled`, dòng `image` trong `dump_display_list`, golden, test pixel.
- Test đổi tay cầm cho `PAINT` (cần GPU).
