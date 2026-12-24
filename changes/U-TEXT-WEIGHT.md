# U-TEXT-WEIGHT: chữ đậm và nghiêng từ phía ứng dụng

Engine đang ghim (`0513b0e`) có `TextStyle::with_weight` và `with_style` (experimental, ADR 0016 của engine).

## Người dùng macon-ui đặt được ở đâu

| Nơi | Đặt được | Ghi chú |
|---|---|---|
| Chữ tự vẽ trên `Canvas` | có | tiêu đề của ví dụ `custom_header` in đậm |
| `Element::label`, `Element::button` | không | kiểu chữ chỉ đến từ `Typography::style_for(TextRole)`; `StyleProps`, `Typography` và `Theme` không có độ đậm, kiểu nghiêng |
| Ô bảng dạng chữ, tiêu đề cột | không | cùng lý do. `TableRow::widget` chứa được một `Canvas` tự vẽ chữ đậm, nhưng ứng dụng phải tự đo và cắt chữ |

Chưa xem trên cửa sổ thật. Họ font không có mặt chữ đậm thì engine vẽ chữ thường.

## Đề xuất API tối thiểu (chưa làm)

- `Element::font_weight(FontWeight)` và `Element::font_style(FontStyle)`, ghi vào hai trường `Option` mới của `StyleProps`
  (kiểu đã `#[non_exhaustive]`, nên chỉ cộng thêm).
- Áp cho `label` và `button`. Ô bảng dùng luôn qua `TableRow::widget(cột, Element::label(..).font_weight(..))`, không cần API riêng
  cho bảng.
- Đo (`layouts`) và vẽ (`paint`) phải dựng `TextStyle` từ cùng một chỗ; đổi độ đậm làm đổi bề rộng nên phải layout lại.
- Ngoài phạm vi: tiêu đề cột, chữ của hàng danh sách, tab, ô nhập, độ đậm theo token của theme.
