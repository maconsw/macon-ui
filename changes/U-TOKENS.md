# U-TOKENS: chuẩn nhìn

Thay đổi API công khai: **chỉ cộng thêm**. `ColorTokens::text_pairs()` và `all()` giữ nguyên chữ ký và nội dung.

`themes`:
- `ColorTokens` có thêm 6 trường: `surface_variant`, `success`, `warning`, `outline`, `selection`, `scrim` (`scrim` là token duy nhất có alpha).
- `ColorTokens::named()` (mọi token, danh sách mở rộng được), `role(ColorRole)`, `contrast_checks()`.
- `ColorRole` (`#[non_exhaustive]`), `ContrastCheck` (`#[non_exhaustive]`, có `new`, `ratio`, `passes`).
- `ControlTokens` (`#[non_exhaustive]`, có `new`, `target_sizes`) và trường `Theme.controls`.
- `Typography.mono: FontFamily` (mặc định `Monospace`), `Typography.mono_size` (14) và `Typography::mono_style()`.
- `border` đổi nghĩa: chỉ trang trí (dưới 3:1). Giá trị màu không đổi; viền có nghĩa dùng `outline`.

`styles`:
- `WCAG_AA_NON_TEXT` (3,0).
- `audit_text_contrast(&DisplayList, clear) -> Vec<ContrastIssue>` và `ContrastIssue` (`#[non_exhaustive]`, có `new`).

Lưu ý khi nâng cấp: struct literal của `ColorTokens`/`Theme`/`Typography` ngoài crate không dựng được (đã `#[non_exhaustive]`), nên không có gì vỡ.

Chỉnh so với bảng màu của kế hoạch: `success` sáng `#2E7D32` → `#2C7A30` (bản gốc chỉ 4,499:1 trên `surface_variant`). `tab_close_size` chọn 28 (khuyến nghị) thay vì 24.

Hợp alpha: `styles::blend_over` (và `contrast_ratio` cho màu có alpha) hợp trong không gian tuyến tính rồi đổi lại sRGB, khớp engine (engine đổi sRGB sang tuyến tính trước khi trộn alpha). Hệ quả: đen α 0,5 trên trắng ra sRGB 0,735 (không phải 0,5). Theme tối: `state_layers.hover`/`pressed` giảm từ 0,08/0,12 xuống 0,03/0,04, vì với phép hợp đúng thì lớp 0,08/0,12 làm `text_secondary` chỉ còn 3,49:1 / 2,8:1 trên `surface`.

`audit_text_contrast` kiểm từng màu hiệu lực của đoạn chữ (cả `Span::color`), không chỉ `TextPrimitive::color`; mỗi màu vi phạm cho một `ContrastIssue` có `text` là phần chữ mang màu đó.

`audit_text_contrast` tính nền theo từng điểm thăm dò qua các lớp (viewport trong suốt ghép lên nền bên dưới tại đúng điểm đó) và bỏ qua viewport lồng trong viewport hoặc rỗng, như engine.

`audit_text_contrast` vẫn kiểm chữ bị clip một phần (điểm thăm dò dời vào phần giao với clip) thay vì bỏ cả đoạn.

`ColorRole::OnBackground` (cộng thêm): `on_background` và `on_surface` là hai trường độc lập nên cần hai vai trò; doc không còn nói chúng "luôn bằng nhau" (chỉ theme dựng sẵn đặt bằng nhau).
