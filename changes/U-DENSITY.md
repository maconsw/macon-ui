# U-DENSITY: mật độ

Đổi giao diện sang gọn hay thoáng trước đây phải gán từng khoảng cách và chiều cao.

## API mới, **Experimental**, chỉ cộng thêm

`themes::Density { Comfortable, Standard, Compact }` (mặc định `Standard`) và `Theme::with_density(Density)`. Hàm đặt cả `spacing` và sáu chiều cao
của `controls`: `control_height`, `compact_height`, `tab_bar_height`, `status_bar_height`, `list_row_height`, `tab_close_size`.

## Đổi hành vi

Chiều cao tối thiểu của nút đọc từ `theme.controls.control_height`. Trước đây là hằng 32 dp, bằng giá trị mặc định của token: theme không gán token
này thì hình giữ nguyên; theme có gán thì nút nay theo giá trị đó.

## Quyết định

1. Mật độ là một **phép biến đổi theme**, không phải trường của `Theme`: mã vẽ và layout chỉ đọc token, không có nguồn thứ hai.
2. `Standard` bằng đúng theme có sẵn, và đổi qua lại thì về đúng giá trị đó.
3. Không chiều cao nào thấp hơn `min_target` của theme (24 dp theo WCAG 2.5.8), kể cả khi app nâng số này.
4. Cỡ chữ, bán kính, bề rộng thanh bên và thanh cuộn không đổi.

## Giới hạn

- Hàm ghi đè cả giá trị app đã gán: chọn mật độ trước, gán lẻ sau.
- Khoảng cách trong mà app viết bằng số cố định, và phần đệm cố định của vài widget, không đổi theo.
- Một mật độ cho cả ứng dụng, không theo từng nhánh cây.

Test: `tests/style_tokens.rs`.
