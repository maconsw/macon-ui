# U-ICON: bộ icon tạm

Thay đổi API công khai: **chỉ cộng thêm** (module `macon_ui::icons`, đã khai báo sẵn trong `lib.rs`).

- `Icon` (`#[non_exhaustive]`, `Hash`): `Close`, `Plus`, `Menu`, `ChevronRight`, `ChevronDown`, `Search`, `Command`, `StatusWorking`, `StatusWaiting`, `StatusDone`, `StatusError`, `StatusIdle`, `ArrowDown`.
- `Icon::ALL` (mảng 13 phần tử, thêm ngoài kế hoạch để duyệt trong test và bảng mẫu; sinh bằng macro từ cùng danh sách với `enum Icon` nên không thể thiếu biến thể), `Icon::glyph`, `Icon::label`, `Icon::paint(rect, color, theme, measure, out)`.
- `Icon::paint_scaled(rect, color, theme, scale_factor, measure, out)`: thêm ngoài kế hoạch, vì chữ ký `paint` của kế hoạch không có hệ số tỉ lệ mà nét 1,5 dp phải nằm trên lưới pixel vật lý. `paint` bằng `paint_scaled` với hệ số 1 (nét 1,5 dp thành 2 px).
- `measure: &mut dyn TextMeasure` (trait của `layouts`, cùng loại `Harness::with_measure` và layout dùng) là tham số **bắt buộc**: chữ của icon được canh giữa `rect` theo hộp chữ đo được, không còn xấp xỉ 0,6 / 1,2 lần cỡ chữ. Đây là thay đổi chữ ký so với bản đầu của nhánh (chưa phát hành).

Quyết định:

- `glyph()` trả `None` cho `Plus` và `Menu` (vẽ bằng hình chữ nhật), đúng ghi chú của kế hoạch "None nếu vẽ bằng rect"; 11 icon còn lại là chữ Unicode.
- Rect hỏng (không hữu hạn, rộng/cao không dương) thì không vẽ gì, không panic.
- Cỡ chữ = 0,75 cạnh ngắn của `rect`; gốc chữ = tâm `rect` trừ nửa hộp chữ đo được, kẹp vào `rect` nếu số đo lớn hơn `rect`. Số đo không hữu hạn hoặc âm: không vẽ chữ. Toạ độ tính ra tràn (ví dụ `x + width` thành vô cực, hoặc gốc chữ thô `tâm - nửa hộp chữ` thành vô cực dù kẹp vào `rect` sẽ đưa nó về hữu hạn): không vẽ gì; gốc chữ thô được kiểm TRƯỚC khi kẹp.
- Icon hình chữ nhật (`Plus`, `Menu`) tính hoàn toàn trên pixel nguyên bên trong `rect`: không bao giờ chồng nhau hoặc ra ngoài; `Menu` giữ khe ≥ 1 pixel giữa các thanh (nét co lại khi ô thấp) và không vẽ gì nếu `rect` cao dưới 5 pixel vật lý; `Plus` luôn có bốn nhánh phân biệt (nét co lại khi ô nhỏ) và không vẽ gì nếu một chiều dưới 3 pixel vật lý; kích thước theo pixel (rộng, cao) vượt `MAX_DIMENSION` cũng không vẽ; ô không chứa nổi một pixel nguyên thì không vẽ gì. Căn giữa trên lưới pixel làm tròn trong toạ độ cục bộ của ô nên hình dạng không đổi khi dịch ô đi một số nguyên pixel (kể cả qua mốc 0).
- `paint`/`paint_scaled` chỉ phát primitive cho hình icon, không vẽ `label()`: người gọi tự ghép icon với nhãn chữ hoặc tên truy cập, và không dùng icon làm tín hiệu trạng thái duy nhất (WCAG 1.4.1).

Chưa kiểm: độ phủ glyph tuỳ font máy (`⌕`, `⌘`, `◐`, `▸`, `▾`, `✓`, `✕` có thể thiếu). Cách kiểm đúng: `TextSystem::validate` với cấu hình font rồi đọc `GlyphReport::missing`; `Diagnostics::glyphs_unsupported` của engine đếm glyph màu mà bộ raster chưa hỗ trợ nên không báo glyph thiếu. Căn giữa bằng mắt trên cửa sổ thật chờ U-VISUAL.

Golden `tests/golden/icons/all_light.txt` đổi một lần (xem commit): toạ độ chữ nay theo số đo `FixedAdvanceMeasure` (0,5 em × 1 ký tự, cao 1,25 em) thay cho xấp xỉ cũ (0,6 em × 1,2 em), và các thanh `Plus`/`Menu` nay tính trên pixel nguyên.
