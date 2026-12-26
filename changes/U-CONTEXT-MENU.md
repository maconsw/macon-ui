# U-CONTEXT-MENU: menu ngữ cảnh và chú thích trên phần tử thường (#121)

Chỉ **cộng thêm** API công khai (mọi mục `Experimental:`): `Element::on_context_menu`, `ListItem::on_context_menu`,
`TableRow::on_context_menu`, `Element::tooltip`. Phần đầu là menu ngữ cảnh, phần sau là chú thích. Hợp đồng cho app ở `///` của `Element::on_context_menu`; bảng sự kiện ở `//!` của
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
- **Canvas có bộ nhận chỉ hỏi đăng ký của chính nó** (#149). Có thì menu nhận lần nhấn, lần nhả và phím thay bộ nhận, với điểm ở
  toạ độ cửa sổ. Không có thì canvas (kể cả terminal) nhận nút phụ và phím như trước, và đăng ký của tổ tiên không được gọi. Trước
  #149, đăng ký trên canvas như vậy không bao giờ được gọi. Không thêm vị trí cửa sổ vào `CanvasEvent::PointerButton`: biến thể đó
  không `#[non_exhaustive]`, nên thêm trường làm hỏng mã đang dựng nó hay liệt kê đủ trường của nó.
- **Phím** xét sau `Ui::on_key` và hợp phím thoát focus. Không ai đăng ký thì phím đi đường cũ. Điểm là góc dưới trái phần thấy được
  của widget đang focus; danh sách thì của hàng hoạt động.
- Đổi closure không đánh dấu bit invalidation nào: chỉ dispatch đọc nó.

## Giới hạn đã biết

- Nhấp phải ngoài một menu đang mở không đóng nó và không mở menu khác.
- Canvas có bộ nhận và có đăng ký: bộ nhận không thấy cú nhấp phải, và phím báo góc dưới trái của canvas, không phải vị trí con trỏ
  nhập. Canvas chỉ đôi khi cần nút phải (terminal có chương trình đọc chuột) thì chỉ đăng ký ở những lần `view` muốn có menu.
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

# Chú thích: `Element::tooltip`

Hợp đồng cho app ở `//!` của `widgets::tooltip`; bảng pha và lý do ẩn ở `//!` của `dispatch/tooltip.rs`.

## Quyết định

- **Thuộc tính của `Element`, không phải `ElementKind`**: chú thích không có node, nên không thể trúng hit-test, nhận focus hay đổi
  layout. Đây là cách giữ lời hứa "không chặn nhấp".
- **Không phải `Popup`**: popup là tầng modal và do app mở. Chú thích chỉ dùng chung hàm đặt chỗ `popup_origin` (lật, kẹp).
- **Khoảng chờ 500 ms, hằng**: không thêm token theme khi chưa ai cần đổi. Rê trong cùng phần tử không tính lại.
- **Focus chỉ tính khi do Tab, Shift+Tab, hợp phím thoát focus.** Nhấp chuột và `UiCx::focus` không hiện chú thích; focus trả về khi
  modal đóng cũng không.
- **Esc không bị nuốt**: một lần Esc vừa ẩn chú thích vừa đóng modal. Nuốt nó thì người dùng phải bấm hai lần vì một thứ họ có thể
  không nhìn thấy.
- **Ẩn vì thao tác thì ở yên** tới khi con trỏ hay focus rời đi: không hiện lại ngay sau cú nhấp.
- Hẹn nằm ở `UiTimers` như mọi hẹn nội bộ: `Timer` của nó không tới app. Hiện, ẩn hay đổi chữ đánh dấu `PAINT` trên phần tử của nó;
  vết vẽ có thêm phần `PaintPart::Tooltip`, sau vòng focus. Cây không có chú thích nào thì không tìm gì (`InputIndex::has_tooltips`).

## Giới hạn đã biết

- Một kiểu chữ, không ảnh hay nút. Chú thích cao hơn cửa sổ bị cắt.
- Hàng của `ListView`, `VirtualList`, `Table` không có chú thích riêng; tab của `TabBar` cũng vậy.
- Mở modal bằng chuột rồi đóng bằng Esc khi con trỏ vẫn ở trên nút: chú thích hiện lại sau 500 ms.
- Chưa công bố cho trình đọc màn hình (macon-ui chưa có trợ năng). Chưa thử trên cửa sổ thật.

## Kiểm

- `tests/tooltip.rs`: khoảng chờ, không gọi `view`, chỉ một phần tử mang `PAINT`, đứng yên không vẽ và không hẹn, lồng nhau, vô hiệu,
  thanh cuộn, focus bằng phím và bằng chuột, mọi lý do ẩn, modal, đổi và bỏ chữ, nhấp xuyên qua, xuống dòng, lật, kẹp, golden
  `tests/golden/tooltip/` (sáng, tối), tương phản, cỡ chữ.
