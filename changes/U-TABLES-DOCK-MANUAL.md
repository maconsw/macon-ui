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

- Golden của bảng và của hình xem trước khi kéo: cần người duyệt hình.
- Đo khung của dock A/B với cây `Row`/`Column`: cần máy yên; ngưỡng ở [U-DOCK](U-DOCK.md) (p50 không quá +10 %).
- **Quyết (review độc lập theo ủy quyền của chủ dự án, 2026-12-24):** đổi `TabBar::wheel` cho cùng chiều với `scroll_row`
  (đã làm, [U-TABS](U-TABS.md), Hành vi đổi); chỉ đổi dấu trục `x`, giữ `y`. T3 để xác nhận trên máy thật.
