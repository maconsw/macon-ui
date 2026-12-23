# U-CHECKBOX: ô đánh dấu (`Checkbox`)

Chỉ **cộng thêm** API công khai (mọi mục `Experimental:`), không đổi chữ ký có sẵn, không token theme mới. Hợp đồng cho app và
bảng màu ở `//!` của `widgets::checkbox`.

## API

| Nơi | Thêm |
|---|---|
| `widgets::checkbox` | `CheckState` (`Unchecked`, `Checked`, `Mixed`, `From<bool>`), `Checkbox` (`new`, `label`, `state`) |
| `components::Element` | `checkbox` |
| `components::ElementKind` | biến thể `Checkbox` (tag `checkbox`) |

## Quyết định

1. **App giữ trạng thái**; widget không có trường nào trong `WidgetState`. `on_toggle` là một `Msg`, nên là thông điệp "đảo": hai lần
   nhấp trước khi `view` chạy lại phát cùng một giá trị.
2. **Chỉ Space bật/tắt; Enter không làm gì** (Q-C1, mẫu checkbox WAI-ARIA). Vì vậy có `Behavior::Checkbox` riêng, không dùng lại nút.
3. **Có `Mixed` ngay từ đầu** (Q-C2): đổi `bool` thành enum sau này là phá API.
4. Chỗ của ô vuông là `KindLayout::lead`, không phải padding, vì `Element::padding` của app sẽ xoá mất padding mặc định.
5. Đổi nhãn là `LAYOUT | PAINT`, đổi trạng thái chỉ `PAINT`, đổi giá trị `on_toggle` không bit nào.

## Giới hạn đã biết

- Nhãn một dòng; bề rộng `Fixed` hẹp hơn nhãn thì nhãn tràn, như nút.
- Trên nền `Primary`, ô `Checked`/`Mixed` tô `on_primary` và lớp trạng thái cũng `on_primary`, nên hover và nhấn **không thấy được** ở đó.
- Theme tối, đang nhấn: viền của ô `Unchecked` so với phần **trong** ô chỉ 2,84:1; với nền ngoài vẫn ≥ 3:1.
- Dấu `✓` là nét path (không tuỳ phông). Engine mặc định tắt MSAA nên cạnh chéo có răng cưa; app bật
  `WindowConfig::with_msaa` thì mịn. Chưa thử trên cửa sổ thật.
- Đệm ngang mặc định `spacing.xs` nên ô thụt 4 dp so với mép node; `Element::padding` của app thay đệm này (đệm ngang 0 thì
  vòng focus lại sát ô).
- Chưa công bố cho trình đọc màn hình (macon-ui chưa có trợ năng).

## Kiểm

- `tests/checkbox.rs` (layout, vẽ, golden `tests/golden/checkbox/`), `tests/checkbox_input.rs` (chuột, phím, modal, vùng bấm), hàng
  `kind.checkbox.*` trong bảng của `invalidation`, và checkbox trong cây ngẫu nhiên của `paint/alloc_oracle.rs`.
- Ví dụ `examples/checkbox.rs`, một ô trong `examples/form.rs`, cảnh `checkbox-states` của `gallery_render`.
