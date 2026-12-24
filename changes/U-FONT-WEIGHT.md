# U-FONT-WEIGHT: độ đậm và kiểu nghiêng của chữ (ui#119)

## API mới, **Experimental**, chỉ cộng thêm

| Nơi | Thêm |
|---|---|
| `components::Element` | `font_weight(self, FontWeight) -> Self`, `font_style(self, FontStyle) -> Self` |
| `components::StyleProps` (`#[non_exhaustive]`) | `font_weight: Option<FontWeight>`, `font_style: Option<FontStyle>`; mặc định `None` |

`FontWeight` và `FontStyle` là kiểu của engine (`macon_ui::engine::text`).

## Quyết định

1. **Một chỗ dựng kiểu chữ:** `StyleProps::text_style` (nội bộ) lấy kiểu của vai trò chữ rồi đè độ đậm và kiểu nghiêng. `layouts`, phần
   vẽ của nhãn, nút, ô đánh dấu, ô nhập, và khung ô nhập ở `dispatch` đều gọi nó. Trước đây mỗi nơi tự gọi `style_for`.
2. **Phạm vi giống `text_role`:** nhãn, nút, nhãn của ô đánh dấu, chữ và chữ gợi ý của ô nhập một dòng và nhiều dòng. Loại khác bỏ qua;
   phần tử con không thừa hưởng.
3. `None` là theo theme; `Some(NORMAL)` là đặt tường minh. Hai giá trị vẽ như nhau với theme hiện tại.
4. Đổi một trong hai trường cho `LAYOUT | PAINT`, kể cả trên loại bỏ qua chúng (như `text`). Đổi kiểu nghiêng cũng layout lại, vì họ font có
   face nghiêng thật thì bề rộng chữ khác.

## Bộ nhớ đo chữ

Mọi bộ nhớ khoá theo chữ đã có sẵn cả `TextStyle` trong khoá (so bằng `==`, gồm `weight` và `style`), nên không phải sửa: bề rộng đoạn của ô
nhập (`SegmentWidths`), bảng vị trí con trỏ (`TextFrame`), bố cục đoạn của ô nhiều dòng (`LayoutKey`), chữ của hàng danh sách.

## Giới hạn

- Chữ của `ListView`, `VirtualList`, `TabBar`, ô chữ thường và tiêu đề cột của `Table` không đặt được độ đậm. Tiêu đề cột và tab chưa làm vì
  cần API riêng trên `TableColumn` và `Tab` (`TabStrip` tự dựng kiểu chữ của nó). Ô bảng chữ đậm: đặt nhãn bằng `TableRow::widget`.
- Họ font không có face đậm thì chữ đậm vẽ như chữ thường, không báo lỗi (quy tắc của engine).
- `testing::dump_display_list` lúc đầu không in độ đậm hay kiểu nghiêng; từ [U-GOLDEN-TABLE-DOCK](U-GOLDEN-TABLE-DOCK.md) nó in khi khác mặc định.
- Chưa xem trên cửa sổ thật hay với font thật: test dùng bản đo giả rộng theo độ đậm.

Ví dụ: dòng trạng thái của `table`. Test: `tests/font_weight.rs`, các hàng `style.font_weight` và `style.font_style` ở bảng của
`invalidation.rs`.
