# U-ELEVATION: bậc nổi

Engine vẽ được bóng ngoài và bóng trong, nhưng cây phần tử không có cách dùng: muốn một thẻ có bóng thì app phải tự vẽ bằng `Canvas`.

## API mới, **Experimental**

| Nơi | Thêm |
|---|---|
| `components` | `Elevation { None, Low, Medium, High }`, `Element::elevation(Elevation)`, `StyleProps::elevation` |
| `themes` | `ElevationLevel { shadow, inner_shadow, surface, border }`, `ElevationTokens { low, medium, high }`, trường `Theme::elevation` |
| `testing::dump_display_list` | hậu tố ` shadow=` và ` inner_shadow=` ở hình chữ nhật có bóng; hình không bóng in như trước |

`SurfaceRole` và `BorderRole` chuyển sang module `themes::roles` để theme dùng được; đường dẫn công khai `components::{SurfaceRole, BorderRole}` giữ
nguyên.

## Quyết định

1. **Phần tử chọn bậc, theme quyết định hình.** Một bậc gồm bóng ngoài, bóng trong, nền và viền, nên một theme có thể thể hiện độ nổi bằng bóng mềm,
   bóng cứng lệch, viền, đổi nền, hoặc kết hợp, mà app không sửa `view`.
2. **Mặc định là `None`**: không phần tử nào tự có bóng, bản vẽ cũ giữ nguyên.
3. Nền và viền mà phần tử tự đặt thắng bậc, trừ `Surface`: nền của bậc thay nó. Nút giữ nền của `Tone`. Viền
   `Outline` mặc định của nút `Secondary`, modal và popup cũng thắng viền của bậc: viền `Decorative` của theme tối chỉ đạt 1,92:1 trên nền, dưới mức 3:1
   của WCAG 1.4.11.
4. Theme tối có sẵn thêm viền `Decorative`, hai bậc trên dùng `surface_variant`, vì bóng đen khó thấy trên nền tối.
5. Bóng của vùng cuộn được vẽ theo clip của **tổ tiên**, không theo clip của chính nó.
6. Đổi bậc chỉ vẽ lại, không tính lại layout. Phần tử `disabled` làm mờ cả bóng.

## Giới hạn

- Mỗi bậc có nhiều nhất một bóng ngoài và một bóng trong (giới hạn của engine).
- Vùng cuộn, khung của `split_pane` và `dock` cắt bóng của phần tử bên trong. Cần chừa khoảng trống (`padding`) quanh thẻ nằm sát mép.
- Phần tử nằm ngoài hẳn vùng nhìn thì không vẽ, kể cả phần bóng lẽ ra còn lọt vào.
- `testing::audit_text_contrast` không tính bóng, gồm bóng trong nằm dưới chữ.
- Chưa có chuyển động khi đổi bậc. Chưa xem trên cửa sổ thật.

Test: `tests/elevation.rs`, và dòng `style.elevation` trong bảng của `src/invalidation.rs`.
