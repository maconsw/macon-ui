# U-ICON: bộ icon tạm

Thay đổi API công khai: **chỉ cộng thêm** (module `macon_ui::icons`, đã khai báo sẵn trong `lib.rs`).

- `Icon` (`#[non_exhaustive]`, `Hash`): `Close`, `Plus`, `Menu`, `ChevronRight`, `ChevronDown`, `Search`, `Command`, `StatusWorking`, `StatusWaiting`, `StatusDone`, `StatusError`, `StatusIdle`, `ArrowDown`.
- `Icon::ALL` (mảng 13 phần tử, thêm ngoài kế hoạch để duyệt trong test và bảng mẫu), `Icon::glyph`, `Icon::label`, `Icon::paint`.
- `Icon::paint_scaled(rect, color, theme, scale_factor, out)`: thêm ngoài kế hoạch, vì chữ ký `paint` của kế hoạch không có hệ số tỉ lệ mà nét 1,5 dp phải snap vào pixel vật lý. `paint` bằng `paint_scaled` với hệ số 1 (nét 1,5 dp thành 2 px).

Quyết định:

- `glyph()` trả `None` cho `Plus` và `Menu` (vẽ bằng hình chữ nhật), đúng ghi chú của kế hoạch "None nếu vẽ bằng rect"; 11 icon còn lại là chữ Unicode.
- Rect hỏng (không hữu hạn, rộng/cao không dương) thì không vẽ gì, không panic.
- Vị trí chữ chỉ xấp xỉ (chưa có số đo chữ, E-TXT1): bề rộng ký tự ≈ 0,6 và chiều cao dòng ≈ 1,2 lần cỡ chữ; cỡ chữ = 0,75 cạnh ngắn của `rect`.

Chưa kiểm: độ phủ glyph tuỳ font máy (`⌕`, `⌘`, `◐`, `▸`, `▾`, `✓`, `✕` có thể thiếu); U-VISUAL đọc `Diagnostics::glyphs_unsupported` để báo. Căn giữa bằng mắt cũng chờ U-VISUAL.
