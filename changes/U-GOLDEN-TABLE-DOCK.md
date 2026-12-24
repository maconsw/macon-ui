# U-GOLDEN-TABLE-DOCK: golden của bảng và của hình xem trước khi kéo tab (ui#96)

## `testing::dump_display_list` in độ đậm và kiểu nghiêng

Dòng `text` và dòng `span` thêm ở cuối ` weight=<wght>` và ` style=<Italic|Oblique>`, **chỉ khi khác mặc định**, nên golden cũ
không đổi. Dòng `text` so với `FontWeight::NORMAL`/`FontStyle::Normal`; dòng `span` in khi span tự đặt giá trị, kể cả giá trị thường
(nó đè kiểu của cả đoạn, lúc đó in ` style=Normal`). Không có API mới.
