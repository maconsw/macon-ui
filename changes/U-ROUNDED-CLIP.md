# U-ROUNDED-CLIP: cắt theo góc bo

Thẻ có góc bo mà ảnh hay phần đầu có nền sát mép thì góc vuông của con lộ ra ngoài góc bo. Engine đã có `ClipShape::rounded_rect`; mục này đưa
nó vào cây phần tử.

## API mới, **Experimental**

| Nơi | Thêm |
|---|---|
| `components` | `Element::clip_children(bool)` |
| `layouts` | `LayoutProps::clip_children` (mặc định `false`) |
| `testing::dump_display_list` | dòng `clip … r=<bán kính>` cho vùng cắt bo góc; vùng vuông in như trước |

## Đổi hành vi

`Element::image(..).radius(r)` với `r > 0` nay cắt cả ảnh theo góc bo, phía trong viền. Trước đây bán kính chỉ tác dụng lên nền và viền.

## Quyết định

1. **`clip_children` phải bật riêng.** Engine cắt bằng scissor cộng một mặt nạ tính trong shader, không có lượt ghép riêng, nhưng chỉ nhận 4
   vùng lồng nhau, và mép khử răng cưa có thể lộ đường mảnh màu nền của thẻ (xem "Giới hạn"). Áp cho mọi panel có bán kính thì tốn chỗ lồng và
   đổi bản vẽ của app đang có.
2. Ảnh thì tự cắt khi có bán kính: không ai muốn ảnh vuông trên nền tròn.
3. Vùng cắt nằm **trong viền**: bán kính trừ bề dày viền, để viền không bị con đè lên.
4. Bản vẽ vẫn không lồng nhóm thừa: phần tử vuông không viền chỉ dùng vùng clip chữ nhật sẵn có.
5. Vượt giới hạn lồng của engine thì các vùng **ngoài cùng** chỉ còn cắt chữ nhật. Nhóm bo góc bên trong một canvas cũng được tính; không có lỗi vẽ.
   Độ sâu của canvas được tính trước khi bọc, nên nội dung được chuyển vào nhóm chứ không chép.
6. Vòng focus và chú thích không bị góc bo cắt.

## Giới hạn

- Con trỏ tính góc là vuông: bấm vào phần góc bị cắt vẫn trúng phần tử.
- Nhiều nhất 4 vùng bo góc lồng nhau.
- Có thể thấy đường mảnh (tới 1 pixel) màu nền của thẻ dọc cung bo khi con phủ kín mép.
- `VirtualList`, bảng và ô nhập không có thuộc tính riêng: đặt chúng trong một thẻ `clip_children`.

Test: `tests/rounded_clip.rs`, `tests/image_gpu.rs` (pixel thật, bộ vẽ phần mềm), và dòng `layout.clip_children` trong `src/invalidation.rs`.
