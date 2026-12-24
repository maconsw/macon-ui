# U-GOLDEN-TABLE-DOCK: golden của bảng và của hình xem trước khi kéo tab (ui#96)

## `testing::dump_display_list` in độ đậm và kiểu nghiêng

Dòng `text` và dòng `span` thêm ở cuối ` weight=<wght>` và ` style=<Italic|Oblique>`, **chỉ khi khác mặc định**, nên golden cũ
của repo này không đổi (golden của ứng dụng có chữ đậm hay nghiêng thì đổi). Dòng `text` so với `FontWeight::NORMAL`/`FontStyle::Normal`; dòng `span` in khi span tự đặt giá trị, kể cả giá trị thường
(nó đè kiểu của cả đoạn, lúc đó in ` style=Normal`). Không có API mới.

## Golden

`tests/golden/table/` (sáng, tối, đang kéo vạch cột, cột đang sắp căn phải, bảng rộng đã cuộn ngang; `tests/table_golden.rs`) và
`tests/golden/dock/preview_{middle,side,edge}_light.txt` (`tests/dock_drag.rs`). Golden cũ không đổi. Bảng đối chiếu số liệu:
[U-TABLES-DOCK-MANUAL](U-TABLES-DOCK-MANUAL.md). Không đổi mã sản phẩm của bảng hay dock.
