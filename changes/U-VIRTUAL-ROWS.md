# U-VIRTUAL-ROWS: widget trong hàng ảo ở khung chỉ cuộn

Từ khi `TableRow::widget` và `VirtualRow::content` nhận phần tử tuỳ ý, hàng ảo có thể chứa ô nhập, canvas, cả danh sách khác.
`UiApp::relayout` (khung do con lăn, không gọi `view`) ra đời trước đó và còn coi hàng chỉ có chữ. Test ở `tests/virtual_rows.rs`,
mỗi mục đỏ trên mã cũ.

## 1. Ô nhập trong hàng vừa cuộn tới bị trống

State soạn thảo của ô chỉ được tạo ở `dispatch::sync_text_values`, và chỉ `rebuild` gọi nó. Hàng do `relayout` dựng có ô với
`edit = None`: vẽ như ô trống và bỏ mọi phím tới lần `view` kế tiếp.

Nay `relayout` gọi `dispatch::init_text_values` khi khung có dựng hàng. Hàm chỉ đụng tới ô chưa có state, nên chữ IME đang soạn ở hàng
khác còn nguyên. Khung cuộn không dựng hàng nào thì không tốn thêm gì.

## 2. Canvas trong hàng bị cuộn đi không được báo

`CanvasLife::retire` xếp `CaptureLost`, `PointerLeft`, `FocusLost` cho đời vừa kết thúc, và `dispatch::next_transition` tìm bộ nhận của
nó trong chỉ mục của khung trước (`UiApp::retired`). `relayout` ghi đè chỉ mục mà không giữ bản cũ, nên thông báo bị bỏ.

Nay `relayout` giữ chỉ mục cũ như `rebuild` khi khung có dựng hàng. Khung không dựng hàng thì không đời nào kết thúc, và `retired` để
nguyên.

## 3. Danh sách ảo lồng luôn trống mà không ai biết

`fill` không đi vào các hàng nó dựng, nên danh sách ảo hay bảng nằm trong hàng của danh sách ảo khác không có hàng. Đây là hành vi có chủ
ý, tài liệu bảng có ghi, còn `VirtualRow::content` lại nói nhận mọi phần tử.

- Tài liệu của `VirtualRow::content` và `widgets::virtual_list` nêu giới hạn.
- API cộng thêm: `VirtualListError::Nested { id }` (enum đã `#[non_exhaustive]`). Mọi khung có dựng hay layout lại mà cây có danh sách
  lồng **có hàng** đều ghi lỗi này vào `UiApp::last_error`; khung vẫn chốt và vẽ. Không dùng `debug_assert!`: bản debug sẽ sập ở app
  đang chạy được, và chỉ sập khi cuộn tới đúng hàng đó.

Chưa làm: cho phép lồng.
