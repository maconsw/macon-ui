# U-IMAGE: phần tử ảnh

Issue #84. Gồm ba bước của kế hoạch: layout (1a), vẽ (1b), texture qua host và ví dụ (2). Bo góc (bước 3) chờ engine WP-CLIP c2.

## API mới (`Experimental:`)

`widgets::image`:

- `ImageSource::{new, placeholder, region, density}`
- `ImageFit::{Contain, Cover, Fill, None}` (`#[non_exhaustive]`, mặc định `Contain`)
- `Image::{new, fit, sampling, opacity}`
- `Element::image(Image)`; biến thể `ElementKind::Image(Image)`, tag `"image"`

Texture:

- `UiHost::{create_texture, update_texture, destroy_texture, max_texture_dimension}`: mặc định trả
  `Err(Error::Device(..))` hoặc `None`, nên host có sẵn vẫn biên dịch. `Context` của engine uỷ quyền cả bốn.
- `UiCx`: bốn hàm cùng tên.

`testing::dump_display_list` in thêm dòng `image <đích> src=.. sampling=.. opacity=..` (trước đây là `other`).

## Hành vi

- Cỡ tự nhiên (dp) = pixel / `density`, theo `region` nếu có (phần ngoài ảnh bị cắt bỏ); cỡ 0 hay `density` không hợp lệ cho
  `0 × 0`.
- Trục `Hug` theo tỉ lệ khi trục kia là `Fixed`, hoặc rộng là `Fill`/bị co hay kẹp. Cao `Fill` thì rộng giữ cỡ tự nhiên.
- Cha hẹp hơn (cột, lớp chồng) thì ảnh co giữ tỉ lệ. `Align::Stretch` không giãn ảnh `Hug`.
- `min`/`max` thắng tỉ lệ. Khi cả hai trục `Hug`, chiều cao bị `max` kẹp thì bề rộng co theo (không dưới `min.width`):
  ảnh 1000×2000 với `max_size(300, 300)` cho 150×300. Rộng `Fixed`/`Fill` thì giữ nguyên. `min.height` không phóng ảnh.
- Vẽ nền `surface` trước, rồi ảnh trong vùng nội dung. `disabled` nhân độ đục với `state_layers.disabled`.
- Đích và clip của ảnh phát ra hụt 0,25 pixel để engine (`ceil`) ra đúng số pixel nguyên: ảnh 1:1 không nhoè ở 125/150/175 %.
  Ảnh nằm trọn trong vùng thấy được thì dùng clip chung của nút; ảnh bị cắt có nhóm clip riêng, đúng pixel. Clip chung của
  `ScrollView` với các phần tử khác vẫn có thể dư 1 pixel (có từ trước, Q5 của kế hoạch).
- Không focus, không input. Đổi cỡ, `region` hoặc `density`: `LAYOUT | PAINT`; tay cầm, `fit`, `sampling`, `opacity`: `PAINT`.

Trạng thái tải và lỗi do app giữ: đang tải thì dùng `placeholder`; kết quả GPU tới `Ui::on_platform_event` bằng
`PlatformEvent::TextureStatus`. Texture đã huỷ hay `Failed` chỉ thấy nền, khung vẫn `Ok`. UI không tự huỷ texture, không tự xin
khung sau `update_texture`, `destroy_texture` hay `Failed`, và không tự phục hồi khi mất thiết bị GPU. Sau `destroy_texture`,
cửa sổ cần ít nhất hai khung nữa mới trả lại bộ nhớ (tài liệu engine).

## Khác kế hoạch

- `ImageSource` không `Copy` (chỉ `Clone`), để sau này nó giữ được tài nguyên.
- `ImageSource` không cho đọc lại tay cầm (kế hoạch không có hàm đó): app giữ tay cầm từ `create_texture` rồi dựng
  `ImageSource::new`, như ví dụ.
- Sau review #76, `UiCx::create_image` (texture tạo ra không huỷ được), `texture_info` (`UiCx` và `UiHost`) và `Image::label`
  (không mã nào đọc) đã bị bỏ. `label` sẽ thêm lại cùng lớp trợ năng (macon-engine#293).

## Kiểm

- CPU: `tests/image.rs`, test đơn vị của `widgets/image.rs`, `components/kinds/image.rs`, `invalidation.rs`.
- GPU phần mềm (`offscreen_*`): `tests/image_gpu.rs` và một test ở `invalidation.rs`; gồm vòng đời texture và ví dụ `image` trên
  vòng headless thật.
- Golden mới: `tests/golden/image/placeholder.txt`, `tests/golden/image/fits.txt`. Không golden cũ nào đổi.
- `TextureStatus::Failed` của ví dụ `image` (#110): `tests/image_gpu.rs` đổi `Ready` engine gửi cho texture thật thành
  `Failed` tại `PlatformHandler`, trên vòng headless thật.
- Chưa kiểm: cửa sổ thật, `Failed` do chính engine phát và mất thiết bị (không tiêm lỗi được từ ngoài engine).
