# U-MENU: `Popup`, `Menu`, `Select` (phần đã làm của #121)

Chỉ **cộng thêm** API công khai (mọi mục `Experimental:`), không đổi chữ ký có sẵn, không token theme mới. Thiết kế, bảng hành vi
và lựa chọn đã bỏ ở `changes/U-POPUP.md`; hợp đồng cho app ở `//!` của `widgets::popup`, `widgets::menu`, `widgets::select`.

## Nơi sửa

- `dispatch.rs`: `ElementKind::Popup` cho ra `Behavior::Modal`; không có nhánh hay ngăn xếp riêng. `InputIndex::rows` bỏ hàng vô hiệu
  (trừ khi cả danh sách vô hiệu), nên phím và mục hoạt động bỏ qua mục vô hiệu và đường ngăn.
- `layouts.rs`: nội dung popup xếp như `Modal`, cỡ kẹp vào vùng, rồi dời tới cạnh neo ở lượt đặt rect (`popup_origin`, hàm thuần).
  Neo đứng trước popup trong cây nên rect đã cuộn của nó có sẵn trong cùng lượt.
- `widgets/modal.rs`: `paint` nhận thêm bán kính mặc định; popup dùng cùng hàm, không scrim.
- `widgets/list.rs`: nền hàng tách thành `paint_row_surface`, dùng chung với mục của menu. Hàng danh sách vẽ y như cũ.

## Khác thiết kế

- Khoá nội bộ của menu là `macon.menu.scroll`, `macon.menu.items` và `macon.menu.separator.<n>`, như `macon.dock.*`: không trùng khoá
  mục của app, và popup neo theo khoá của app không bám nhầm vào ruột menu.
- Đường ngăn không vẽ mờ dù hàng của nó mang cờ vô hiệu: nó là trang trí.

## Gõ chữ và ↓ (bổ sung)

- Gõ một chữ khi menu mở: mục hoạt động sang mục chọn được **kế tiếp** có nhãn bắt đầu bằng chữ đó, quay vòng, không phân biệt hoa
  thường (mẫu menu của WAI-ARIA). Bỏ qua mục vô hiệu và đường ngăn như ↑/↓. Kèm Ctrl/Alt/Logo thì không phải chữ gõ. Giữ phím không
  nhảy tiếp.
- `EntryFacts` chỉ giữ **chữ đầu đã đưa về chữ thường** của mục menu, không giữ nhãn: chỉ mục input dựng lại mỗi khung. Hàng của
  `ListView`, `VirtualList` và `Table` không có chữ đầu, nên hành vi của chúng không đổi.
- ↓ trên nút của `Select` phát `on_open` như Enter. Là cờ riêng trong crate do `Select::button` đặt trên `Element`; nút thường không có.
  Lần nhấn ↓ mở danh sách không dời mục trong đó.

## Giới hạn đã biết

- Gõ liền nhiều chữ không ghép thành từ: mỗi chữ là một lần nhảy. Không bỏ dấu tiếng Việt: `d` không tới "Đóng", và nhãn hay phím ở
  dạng tổ hợp rời (NFD) chỉ so ký tự gốc.

- Rê chuột không dời mục hoạt động: hàng dưới con trỏ có lớp hover, vòng focus ở lại mục của bàn phím (như `ListView`).
- Dấu ▾ của nút `Select` là ký tự nên tuỳ phông của máy, và nằm ngay sau nhãn chứ không ở mép phải nút.
- Nhãn dài hơn cửa sổ bị cắt ở mép hàng, có thể giữa một chữ.
- Chỗ đặt nội dung phụ thuộc rect của một node ở nhánh khác: layout một phần (nếu có sau này) phải ghi phụ thuộc này
  (ghi chú ở `invalidation.rs`).
- Không có menu con, và mục không hiện phím tắt ở mép phải: ngoài phạm vi của #121, app tự ghép phím tắt vào nhãn nếu cần.
- Chưa thử trên cửa sổ thật. Chưa công bố cho trình đọc màn hình (macon-ui chưa có trợ năng).

## Kiểm

- `tests/popup.rs`: chỗ đặt, lật, kẹp, neo mất, cuộn, đổi cỡ, scale lẻ, đóng, focus, trong modal, lồng nhau, vẽ.
- `tests/menu.rs`: cỡ, phím, gõ chữ, ↓ trên nút `Select`, chuột, menu dài, `Select`, golden `tests/golden/menu/` (sáng, tối), audit tương phản, cỡ chữ, vùng bấm.
- Hàng `kind.popup.*` và `list.menu.*` trong bảng của `invalidation`.
- Ví dụ `examples/menu.rs`.

## Phần còn lại của #121

Xem mục cuối của `changes/U-POPUP.md`.
