# U-FORMS: các widget biểu mẫu (`Switch`)

Issue #122. Chỉ **cộng thêm** API công khai (mọi mục `Experimental:`), không đổi chữ ký có sẵn, không token theme mới. Mọi widget
theo mẫu `Checkbox` (`U-CHECKBOX.md`): app giữ giá trị, widget không có trường nào trong `WidgetState`. Hợp đồng cho app và bảng
màu ở `//!` của từng module trong `widgets`.

## API

| Nơi | Thêm |
|---|---|
| `widgets::switch` | `Switch` (`new`, `label`, `is_on`) |
| `components::Element` | `switch` |
| `components::ElementKind` | biến thể `Switch` (tag `switch`) |

`ElementKind` không `#[non_exhaustive]`, nên app nào `match` đủ nhánh trên nó phải thêm nhánh, như mọi widget trước.

## Quyết định

### `Switch`

1. **Space đảo, Enter không làm gì**, cùng hành vi với `Checkbox`, nên dùng chung `Behavior::Checkbox` thay vì thêm một biến thể
   giống hệt.
2. Màu của rãnh, lớp trạng thái và cách vẽ nhãn dùng chung hàm với `widgets::checkbox` (golden của `Checkbox` không đổi).
3. Núm khi tắt là `text_secondary`, không phải `outline` như viền: test tương phản cho 2,82:1 ở theme tối khi hover với `outline`.
4. Không hoạt hình: núm nhảy ngay sang bên kia.

## Giới hạn đã biết

- Nhãn một dòng; bề rộng `Fixed` hẹp hơn nhãn thì nhãn tràn.
- Trên nền `Primary`, lớp trạng thái cùng màu với rãnh đang bật nên hover và nhấn không thấy được ở đó, như `Checkbox`.
- Chưa công bố cho trình đọc màn hình (macon-ui chưa có trợ năng).
- Chưa thử trên cửa sổ thật.

## Kiểm

- `tests/switch.rs` (phần dùng chung ở `tests/controls/mod.rs`), golden `tests/golden/switch/`, hàng `kind.switch.*` trong bảng của
  `invalidation`, và công tắc trong cây ngẫu nhiên của `paint/alloc_oracle.rs`.
- Mỗi widget: test chạy trước trên một khung rỗng (đúng API, chưa có layout, vẽ, input) để thấy đỏ vì thiếu hành vi, rồi mới viết
  phần thật.
- Ví dụ `examples/form.rs`, cảnh `switch-states` của `gallery_render`.
