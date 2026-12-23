# U-TABLE-SORT: cột căn phải, sắp xếp theo tiêu đề (ui#87, phần gọn)

## API mới, tất cả **Experimental**, chỉ cộng thêm

| Nơi | Thêm |
|---|---|
| `widgets::table::SortOrder` | enum `Ascending`, `Descending` |
| `widgets::table::TableColumn` | `align_end(self)`, `sort(self, Option<SortOrder>)` |
| `widgets::table::Table` | `on_sort(self, impl Fn(usize) -> Msg + Send + Sync + 'static)` |

## Quyết định

1. **App sắp, bảng không sắp**: bảng chỉ phát chỉ số cột và vẽ chiều app đưa lại, cùng hợp đồng với cỡ cột. Chiều kế tiếp do app chọn.
2. `sort` ở cột (không phải "chỉ số cột đang sắp" ở bảng) nên không có trạng thái sai như chỉ số quá số cột, và cột không gọi nó thì
   không bấm được.
3. Tiêu đề sắp được là `Button` sẵn có: nhấp, Enter, Space, Tab, focus, `disabled` không cần đường input mới. Vùng bấm là chữ cộng
   24 dp đệm, không phải cả ô.
4. Căn phải là thuộc tính của cột: layout đọc `justify` của ô tiêu đề vào `ColumnSpan::end`, nên hàng vẽ lại đúng khi chỉ căn đổi. Chữ dài
   vẫn giữ phần đầu, như ô căn trái.

## Giới hạn

- Cột hẹp hơn tiêu đề thì dấu ▴/▾ bị cắt. Dấu là chữ, cần phông có U+25B4 và U+25BE (`Icon::ChevronDown` cũng dùng U+25BE).
- Mỗi cột sắp được thêm một điểm dừng của Tab. Trình đọc màn hình chưa biết chiều sắp (macon-ui chưa có trợ năng).
- Chưa thử trên cửa sổ thật; chưa có golden cho bảng.

## Phần còn lại của ui#87, đề nghị tách thành issue riêng

Chưa làm vì mỗi mục đổi một hợp đồng chung, không gọn trong nhánh này.

| Việc | Vì sao lớn | Điều kiện đạt |
|---|---|---|
| `ScrollView` cuộn ngang | `ScrollInfo`, `WidgetState::scroll_offset`, bộ phân xử, lần kéo thanh cuộn, `apply_request`/`can_reveal` và danh sách ảo đều một trục; `x` của con lăn đang chuyển cho app | độ lệch hai trục, thanh cuộn ngang kéo được, Shift+lăn và touchpad, Tab cuộn vào theo cả hai trục, mô hình tham chiếu cuộn mở rộng, ví dụ |
| Bảng cuộn ngang | cần mục trên; tiêu đề phải đi cùng thân mà không cuộn dọc | bảng hẹp hơn tổng `min` cuộn được thay vì co cột; tiêu đề và ô thẳng nhau ở mọi độ lệch, kể cả khi đang kéo vạch |
| Widget trong ô | hàng của danh sách ảo là lá, một điểm dừng Tab, không có con trong layout | ô chứa nút hay ô đánh dấu bấm được và tới được bằng bàn phím; hàng ngoài khung không dựng; End ở 100.000 hàng không chậm đi |
| Kéo thả tab của dock | cần vùng thả, hình xem trước, huỷ bằng Esc | kéo tab giữa hai nhóm và ra mép để chia, kèm đường bàn phím |
| `SplitAxis` thay `DockAxis`, ghi phụ thuộc layout của vạch | đổi API đã merge (#89) | một kiểu trục; bảng tầng và CODEMAP ghi phụ thuộc |
| Đo khung của dock, A/B với cây không dock | cần máy đo và cửa sổ yên | bảng p50/p95 hai bên |
| Thử dock và bảng trên cửa sổ thật | cần người | ghi máy, hệ điều hành, kết quả |
