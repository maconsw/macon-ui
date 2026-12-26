# U-RADIUS-FULL: bậc bo tròn hẳn

Thêm trường `RadiusTokens::full` và hằng `RadiusTokens::FULL` (9999 dp), **Experimental**, chỉ cộng thêm.

- Engine kẹp bán kính ở nửa cạnh ngắn, nên một giá trị rất lớn cho hình viên thuốc với phần tử dài và hình tròn với phần tử vuông, không cần biết
  kích thước.
- Theme có sẵn chưa dùng bậc này ở đâu: hình cũ giữ nguyên. App đặt `.radius(theme.radius.full)`, hoặc gán vào bậc khác (ví dụ `radius.small` cho
  mọi nút và ô nhập).
- `RadiusTokens::new` vẫn nhận bốn số và đặt `full` bằng `FULL`.

Giới hạn: chỉ một bán kính cho cả bốn góc.

Test: `tests/style_tokens.rs`.
