# U-ALIGN-AUDIT: audit tương phản và bản dump biết canh lề (#145)

Từ [U-ENGBUMP-fe7ee82](U-ENGBUMP-fe7ee82.md) chữ canh lề được bằng `TextStyle::with_align`, nhưng `testing::audit_text_contrast`
vẫn thăm dò từ gốc chữ và `testing::dump_display_list` không in `align`. API công khai không đổi.

- `dump_display_list`: dòng `text` thêm ở cuối ` align=<Left|Center|Right|End>`, chỉ khi khác `Start`. Golden cũ không đổi.
- `audit_text_contrast`, chữ có `max_width`: điểm thăm dò, hộp dùng để xét clip và hộp dời khỏi góc bo đều đặt ở chỗ canh lề
  đặt dòng (`shifted_in_frame`). `Start`/`End` theo hướng dòng, nên chữ phải sang trái với `Start` mặc định cũng được thăm dò ở mép
  phải. Dòng rộng hơn khung không dời, như engine. Test đối chiếu với `TextSystem::layout_text` của engine và phông kèm repo.
- Chữ không có `max_width`: engine canh theo dòng dài nhất, audit không đo được. Khi có dòng có thể bị dời, các điểm ở hàng đầu trải theo
  cận dưới của dòng dài nhất thay vì dòng đầu.
- Rustdoc của audit bỏ câu "no misses" và ghi các giới hạn dưới đây.

## Giới hạn còn lại

- Không có `max_width` và nhiều dòng: có thể báo thừa (điểm nằm cạnh dòng đầu) hoặc sót (dòng đầu dời quá cận dưới) khi nền đổi dưới chữ.
- Hướng dòng ước lượng theo khối Unicode của chữ cái đầu tiên; bỏ qua ký tự cách ly hướng. Engine không lộ hướng dòng.
- Khoảng trắng ở đầu canh của dòng thuộc về dòng, nên điểm thăm dò có thể rơi vào đó.
- Như trước: chỉ thăm dò dòng đầu.
