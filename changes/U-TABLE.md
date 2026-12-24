# U-TABLE: bảng nhiều dòng, đổi cỡ cột

Kế hoạch: `plans/U-TABLE.md` (kho PM), kèm sáu điều chỉnh T1-T6 của bản duyệt API 2026-12-22. Mọi API dưới đây là **Experimental** và chỉ cộng thêm.

## Bước 1: hàng nhiều ô

- `widgets::table::{TableCell, TableRow}`: `TableRow::new(key, cells, on_select)` nhận `String`, `&str` hay `TableCell`; `selected`, `on_activate`.
- Biến thể mới `VirtualRow::Cells(TableRow)` và `ListEntry::Cells(TableRow)` (hai enum đã `#[non_exhaustive]`).
- Chọn, nhấp đúp, Space, Enter, ↑/↓ và `first_selected` như hàng mục không thuộc nhóm.
- Vẽ: mỗi ô một dòng chữ `Body`, cắt ở ranh giới grapheme trong cột của nó. **Ngoài bảng** chỉ ô đầu được vẽ, chiếm cả hàng.
- `LayoutNode` có trường nội bộ `columns` (mép các cột); layout đặt nó ở bước 2.
- Vẽ lại: đổi `cells` hay `selected` là `PAINT`; thông điệp không bit nào.

## Bước 2: bảng và cột kéo được

- `widgets::table::{Table, TableColumn, table_rows_id}`, `Element::table`, `ElementKind::Table` (tag `table`). `on_resize` đứng cuối (T2).
- Cây: tiêu đề là `split_pane` (kéo, phím, `min`, cỡ tạm dùng nguyên của U-SPLIT), thân là `scroll_view` chứa `virtual_list`.
- Mép cột đi qua layout: hàng nhận `LayoutNode::columns` từ vùng nội dung của các ô tiêu đề, tính một lần mỗi danh sách. Khi kéo, hàng theo tiêu đề ở
  từng khung mà `view` không chạy. Bảng dựng tay không đúng dạng thì hàng vẽ như ngoài bảng.
- `columns` vào quy tắc lan truyền 3 và hình học của oracle (T4). Thiếu nó thì oracle báo thiếu bit khi rê vạch (đã thấy đỏ).
- `disabled(true)` trên bảng vô hiệu tiêu đề, vạch và mọi hàng; thân vẫn cuộn được.
- Ví dụ `examples/table.rs`: 10.000 hàng, ba cột, nút trả cỡ mặc định (T5).
- Test: `tests/table_columns.rs` và `invalidation_model::the_invalidation_oracle_holds_on_a_table`.

## Chưa làm, còn phải nghiệm thu

- Golden `tests/golden/table/`, `audit_targets` cho bảng, End ở 100.000 hàng. (Cảnh trong `gallery_render`: đã có `table-sorted`.)
- Bước 5: đo khung kéo (ngưỡng p95 4 ms), mô hình ngẫu nhiên của `virtual_list_model.rs` với bảng. **Chưa có số đo nào** của khung kéo.
- Chưa thử trên cửa sổ thật.
- Căn phải và sắp xếp: `changes/U-TABLE-SORT.md` (kèm phần còn lại của ui#87).
