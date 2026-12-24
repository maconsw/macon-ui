# Cách kiểm bảng và dock trên cửa sổ thật (ui#96)

Mã và test tự động đã có từ PR #107: [U-SCROLL-ROW](U-SCROLL-ROW.md), [U-TABLE-WIDGET](U-TABLE-WIDGET.md), [U-DOCK](U-DOCK.md) (D2).
Người kiểm ghi máy, hệ điều hành, tỉ lệ màn hình, thiết bị trỏ và kết quả từng dòng.

| Ngày | Commit | Máy | Đạt | Chưa kiểm |
|---|---|---|---|---|
| 2026-12-24 | `8e580d9` | Windows 11, RTX 5060 | T1–T7, D1–D6, lăn ngang trên thanh tab | T8, IME trong `scroll_row` |

## Bảng: `cargo run -p macon-ui --example table`

| # | Thao tác | Đạt khi |
|---|---|---|
| T1 | Thu hẹp cửa sổ tới khi hiện thanh cuộn ngang ở đáy | Cột "Tên" (`fill`) co tới `min` 120 dp, các cột khác giữ cỡ; thanh dọc vẫn ở mép phải cửa sổ |
| T2 | Kéo thanh ngang tới hai đầu; Shift + con lăn | Tiêu đề đi cùng ô; tới mép thì dừng, không đổi thành cuộn dọc |
| T3 | Touchpad: vuốt ngang, vuốt chéo | Nội dung đi theo tay trên cả hai trục; đúng chiều cuộn của hệ điều hành |
| T4 | Đang cuộn ngang, kéo một vạch tiêu đề, kể cả ra ngoài cửa sổ rồi nhả | Ô và tiêu đề luôn thẳng nhau; cỡ giữ nguyên sau khi nhả |
| T5 | Bấm "Mở" ở một hàng, rồi bấm chỗ khác của hàng đó | "Mở" đổi dòng trạng thái; chỗ khác của hàng thì chọn hàng |
| T6 | Chọn một hàng, bấm Tab, Enter | Focus vào nút "Mở" của đúng hàng đó, không đi qua các hàng khác |
| T7 | Chọn một hàng, sắp theo "Cỡ" hai lần | Hàng đang chọn vẫn là tệp cũ; dấu chiều sắp hiện và đảo |
| T8 | Lặp T1, T2, T4 ở tỉ lệ 125 % và 150 % | Như trên; chữ và vạch không lệch |

## Dock: `cargo run -p macon-ui --example dock`

| # | Thao tác | Đạt khi |
|---|---|---|
| D1 | Kéo tab sang thanh tab của nhóm khác | Hình xem trước theo con trỏ; tab vào đúng vị trí thả |
| D2 | Thả vào vùng cách cạnh trái, phải, trên, dưới dưới 1/4 nội dung (tránh dải mép ngoài 16 dp, trên 6 dp) và vào giữa một nhóm | Bốn cạnh thì tách, giữa thì nhập nhóm; kết quả khớp hình xem trước |
| D3 | Thả ở mép ngoài của dock | Có ô mới dọc theo cả mép đó |
| D4 | Đang kéo thì bấm Esc; lặp lại với Alt+Tab | Bố cục không đổi, hình xem trước mất |
| D5 | Rê con trỏ ra ngoài cửa sổ rồi quay vào, nhả | Lần kéo không bị treo |
| D6 | Focus thanh tab, bấm Ctrl+Shift+←/→ và Alt+Shift+mũi tên | Tab dời chỗ, tách sang phía đó |

IME: hai ví dụ trên không có ô nhập. Kiểm IME bằng một `Element::text_input` đặt trong `scroll_row` đã cuộn: khung gợi ý phải đứng cạnh
con trỏ chữ và đi theo khi cuộn. Ví dụ cho việc này chưa có.

## Việc khác còn mở của ui#96

- Golden dạng chữ của bảng và của hình xem trước khi kéo đã có (mục dưới); chưa ai duyệt hình trên cửa sổ thật.
- Đo khung của dock A/B với cây `Row`/`Column`: cần máy yên; ngưỡng ở [U-DOCK](U-DOCK.md) (p50 không quá +10 %).
- **Quyết (review độc lập theo ủy quyền của chủ dự án, 2026-12-24):** đổi `TabBar::wheel` cho cùng chiều với `scroll_row`
  (đã làm, [U-TABS](U-TABS.md), Hành vi đổi); chỉ đổi dấu trục `x`, giữ `y`. T3 để xác nhận trên máy thật.

## Đối chiếu golden dạng chữ (2026-12-24)

Số trong `crates/macon-ui/tests/golden/{table,dock}/` được tính lại từ hằng số trong mã trước khi chốt. Bề rộng chữ là của bộ đo giả
(nửa cỡ chữ mỗi ký tự), không phải font thật. Màu so với `Theme::light` và `Theme::dark`.

### Bảng (`tests/table_golden.rs`; cửa sổ 400 × 140 dp, cột Tên `fill`, Cỡ 80 căn phải, Ghi chú 100)

| Mục | Tính | Trong tệp |
|---|---|---|
| Cột | Tên = 400 − 80 − 100 − 2 vạch × 8 = 204; Cỡ 212..292; Ghi chú 300..400 | clip tiêu đề đúng các khoảng này; vạch 1 dp ở x 208 và 296 |
| Hàng | tiêu đề 32; hàng 28 | hàng ở y 32, 60, 88 |
| Đệm, căn trái | 8 dp từ mép cột | tiêu đề và ô cùng bắt đầu ở 8 và 308 |
| Căn phải | mép chữ = 292 − 8 = 284 | "1200" 256 + 28, "35" 270 + 14, "7" 277 + 7, "Cỡ" 272 + 12, "Cỡ ▾" 260 + 24 |
| Đang kéo (+30 dp) | Cỡ 110 (212..322), Ghi chú 70 (330..400), mép chữ 314 | đúng; vạch đang nhấn: nền `on_surface` 12 % (`1F`), vạch 2 dp màu `primary` |
| Cuộn ngang 40 dp, cửa sổ 240 | cần 120 + 80 + 100 + 16 = 316; mọi cột lùi 40 | tiêu đề −40..80, 88..168, 176..276 (cắt ở 240); ô thẳng tiêu đề |
| Thanh cuộn ngang | dài 240 × 240 / 316 = 182; x = (240 − 182) × 40 / 76 = 31 | `rect 31.00,134.00 182.00x6.00` màu `outline` |
| Màu sáng / tối | nền `background`, tiêu đề `surface_variant`, chữ `on_surface`, vạch `outline`, hàng chọn `selection`, vạch hàng chọn `primary` | `FAFAFA`/`121212`, `F0F0F0`/`2A2A2A`, `1C1C1C`/`E8E8E8`, `767676`/`7A7A7A`, `BBD6FB`/`264F78`, `1A56DB`/`8AB4F8` |
| Thứ tự lớp | nền → tiêu đề → nền hàng chọn → vạch hàng chọn → chữ của hàng → thanh cuộn | đúng; khi cuộn, con trỏ nằm trên hàng chọn nên có thêm lớp hover 8 % (`14`) dưới chữ |
| Chữ không tràn ô | mọi đoạn chữ của ô nằm trong `clip` của cột | ghi chú dài bị cắt còn đúng số ký tự vừa ô (12, 7, 8 ký tự), không có dấu "…" |

### Hình xem trước của dock (`tests/dock_drag.rs`; cửa sổ 1008 × 608, đang giữ tab `b`)

| Ca | Tính | Trong tệp |
|---|---|---|
| Giữa nhóm `d` | phủ nội dung của `d`: x 508, y 308 + 36 = 344, 500 × 264 | `rect 508.00,344.00 500.00x264.00` |
| Cạnh phải nhóm `c` | nửa phải của cả nhóm (cả thanh tab): x 758, 250 × 300 | `rect 758.00,0.00 250.00x300.00` |
| Mép trái dock | 1/4 bề rộng dock = 252, cao 608 | `rect 0.00,0.00 252.00x608.00` |
| Màu | nền `primary` 18 % (`2E`), viền 2 dp `primary` | `fill=#1A56DB2E border=2.00/#1A56DBFF` |
| Thứ tự lớp | hình xem trước sau mọi nội dung của dock, vòng focus sau nó | đúng |

Ghi nhận, không coi là lỗi của golden:

- Hình xem trước tính theo tỉ lệ của cả vùng, chưa trừ vạch 8 dp. Ô thật sau khi thả hẹp hơn một chút: ở mép (1008 − 8) / 4 = 250
  so với 252, ở cạnh nhóm (500 − 8) / 2 = 246 so với 250 (tính theo công thức chia ô, không đo trong golden).
- Vòng focus của thanh tab đang kéo nằm ngoài thanh 2 dp, nên ở góc cửa sổ cạnh trên và trái của vòng ra ngoài cửa sổ.
- Chữ trong ô bảng bị cắt không có dấu "…".

