# U-WEIGHT-TOKENS: độ đậm theo vai trò chữ

Thêm vào `Typography` năm trường `FontWeight`, **Experimental**, chỉ cộng thêm: `caption_weight`, `body_weight`, `title_weight`,
`headline_weight`, `mono_weight`.

- Mặc định đều là `NORMAL`: hình cũ giữ nguyên. Tiêu đề đậm thì gán một lần ở theme thay vì gọi `font_weight` ở từng nhãn.
- `Element::font_weight` thắng token, kể cả khi đặt lại `NORMAL`.
- Bốn hàm `*_style()` và `mono_style()` trả kiểu chữ đã có độ đậm, nên đo và vẽ dùng cùng một kiểu, và widget lấy chữ thân từ theme (danh sách, thanh
  tab, bảng, ô nhập) theo `body_weight`.

Giới hạn: họ phông không có mặt chữ của độ đậm đó thì vẽ bằng mặt gần nhất, không báo lỗi. Chưa có token cho giãn chữ hay chiều cao dòng.

Test: `tests/style_tokens.rs`.
