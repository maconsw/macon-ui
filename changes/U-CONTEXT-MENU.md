# U-CONTEXT-MENU: menu ngữ cảnh trên phần tử thường (#121)

Chỉ **cộng thêm** API công khai (mọi mục `Experimental:`): `Element::on_context_menu`, `ListItem::on_context_menu`,
`TableRow::on_context_menu`. Hợp đồng cho app ở `///` của `Element::on_context_menu`; bảng sự kiện ở `//!` của
`dispatch/context_menu.rs`.

## Quyết định

- **`Fn(Point) -> Msg`, không phải một `Msg` có sẵn**: app cần điểm để đặt `Anchor::Point`, và điểm chỉ biết lúc bấm. Dùng
  `Callback` như `on_resize` của `SplitPane`.
- **Trường riêng của `Element`**, không nằm trong `InteractionProps`: kiểu đó là `Copy + Eq` và không generic theo `Msg`.
- **Hàng danh sách có hàm riêng**: app không cầm `Element` của hàng. `widgets::list::entry` chuyển closure sang phần tử của hàng, nên
  `ListView`, `VirtualList` và `Table` đi cùng một đường.
- **Lan: trong cùng có đăng ký thắng.** Phần tử vô hiệu coi như không đăng ký. Đăng ký không làm phần tử thành đích con trỏ: hover,
  hình con trỏ, đếm nhấp và `interactive_ids` không đổi.
- **Phát lúc nhấn**, lần nhả bị nuốt: app không bao giờ thấy nửa cú nhấp. Đang giữ nút chính (có pointer capture) thì không phát.
- **Canvas có bộ nhận được xét trước**, nên canvas (kể cả terminal) nhận nút phụ và phím đúng như trước.
- **Phím** xét sau `Ui::on_key` và hợp phím thoát focus. Không ai đăng ký thì phím đi đường cũ. Điểm là góc dưới trái phần thấy được
  của widget đang focus; danh sách thì của hàng hoạt động.
- Đổi closure không đánh dấu bit invalidation nào: chỉ dispatch đọc nó.

## Giới hạn đã biết

- Nhấp phải ngoài một menu đang mở không đóng nó và không mở menu khác.
- Nhấp phải không chọn hàng: app tự chọn trong `update` nếu muốn.
- Danh sách ảo mà hàng hoạt động đã cuộn khỏi khoảng dựng: phím hỏi danh sách và tổ tiên của nó, không hỏi hàng.
- Widget đang focus đã cuộn khuất: điểm là góc dưới trái của vùng cuộn, không cuộn widget về.
- Menu con và phím tắt ở mép phải mục: chưa làm (`changes/U-MENU.md`).
- Chưa thử trên cửa sổ thật.

## Kiểm

- `tests/context_menu.rs`: lan, vô hiệu, vị trí, nuốt lần nhả, focus, capture, phím, danh sách, bảng, danh sách ảo, thanh cuộn, menu
  mở tại điểm, modal chặn nền, canvas.
- Hàng `list.item.on_context_menu`, `list.cells.on_context_menu` trong bảng của `invalidation`.
- Ví dụ `examples/menu.rs`.
