# U-TABLE: bảng nhiều dòng, đổi cỡ cột

Kế hoạch: `plans/U-TABLE.md` (kho PM), kèm sáu điều chỉnh T1-T6 của bản duyệt API 2026-12-22. Mọi API dưới đây là **Experimental** và chỉ cộng thêm.

## Bước 1: hàng nhiều ô

- `widgets::table::{TableCell, TableRow}`: `TableRow::new(key, cells, on_select)` nhận `String`, `&str` hay `TableCell`; `selected`, `on_activate`.
- Biến thể mới `VirtualRow::Cells(TableRow)` và `ListEntry::Cells(TableRow)` (hai enum đã `#[non_exhaustive]`).
- Chọn, nhấp đúp, Space, Enter, ↑/↓ và `first_selected` như hàng mục không thuộc nhóm.
- Vẽ: mỗi ô một dòng chữ `Body`, cắt ở ranh giới grapheme trong cột của nó. **Ngoài bảng** (hiện là mọi trường hợp qua API công khai) chỉ ô đầu được vẽ, chiếm cả hàng.
- `LayoutNode` có trường nội bộ `columns` (mép các cột); layout **luôn để `None`** cho tới bước 2.
- Vẽ lại: đổi `cells` hay `selected` là `PAINT`; thông điệp không bit nào.

## Chưa làm, còn phải nghiệm thu

- Bước 2: `Table`, `TableColumn`, `Element::table`, `table_rows_id`, layout đặt `columns`, quy tắc lan truyền 3 và oracle của `invalidation_model.rs` với `columns`. Cần
  `SplitPane` (U-SPLIT).
- Bước 3-5: kéo cột, phím, golden của bảng, ví dụ, README, đo hiệu năng và mô hình.
- Bước 1 không đo hiệu năng.
