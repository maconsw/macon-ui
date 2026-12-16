# U-ARCH-HARDEN PR 2: các bước B5–B9

Cài đặt theo `changes/U-ARCH-HARDEN-design.md` §5. Ghi chú tạm của PR 2: B12b gộp vào `changes/U-ARCH-HARDEN.md`.

## Đối chứng hiệu năng: quy tắc, đăng ký trước khi đo

Mục này được commit **trước** lượt đo đầu tiên và không đổi sau khi thấy số. Nó giữ nguyên từ
`changes/U-ARCH-HARDEN-pr1.md`: ngưỡng +2 %, hai cờ nhiễm, tiêu chí "sạch", vòng A1 B1 B2 A2, giá trị của vòng, số vòng sạch cần có
(≥ 24 mỗi bench ở **mỗi** lượt trong 2 lượt), tiêu chí phân giải và bộ phân tích (`U-ARCH-HARDEN-pr1/parse.py`, dùng lại nguyên
vẹn qua `U-ARCH-HARDEN-pr2/tables.py`). Đổi đúng ba điều dưới đây.

- **Bản**: A = `8897e6d` (`main` ngay trước PR 2); B = commit mã cuối của PR 2 (bước B9f; các commit sau chỉ thêm ghi chú, dữ liệu và
  công cụ phân tích). Mỗi bản một bản sao `git archive`, một target, biên dịch cả hai trước vòng đầu. Trong cả hai bản sao,
  `SAMPLES` của `bench_list_frames.rs` là 100 thay cho 400, như PR 1.
- **Đổi 1, giới hạn thời gian cứng** (quyết định của PM sau PR 1): tối đa **2 phần**, mỗi phần là một lượt. Trong một phần, không mở vòng mới
  sau 95 phút tính từ lúc bắt đầu biên dịch. Mỗi lần chờ tải 1 phút < 0,30 tối đa **15 phút**; hết hạn thì dừng phần đó. Tổng thời gian
  từ lúc bắt đầu phần 1 không quá **4 giờ**: không mở phần 2 nếu nó không thể xong trong hạn. Phần bị loại không được chạy bù.
- **Đổi 2, mỗi bench một chuỗi vòng riêng**, đo lần lượt theo thứ tự ưu tiên: `paint_and_state_lookup_bench`, rồi
  `rebuild_frame_bench`, rồi `bench_list_frames`. PR 1 gộp ba bench vào mỗi lần chạy (khoảng 31 giây, trong đó bench vẽ chỉ khoảng
  1 giây), nên 95 phút chỉ cho khoảng 10 vòng và không bench nào có thể đủ 24 vòng sạch. Một bench dừng khi đủ 24 vòng sạch, khi hết số
  vòng (200, 80, 80), hoặc khi hết giờ (30 phút cho bench đầu; hạn 95 phút của phần cho cả ba). Bench sau dùng thời gian còn lại. Các
  điều kiện dừng này không nhìn chênh B so A.
- **Đổi 3, phần bị dừng vì chờ tải**: bench đang đo dở bị loại như PR 1 (các vòng đủ của nó vẫn ghi với `bi_loai` = 1, không tính); bench
  đã đo xong trước đó vẫn được tính; bench chưa bắt đầu thì không có vòng nào.
- **Dự kiến trước khi đo**: theo tỉ lệ vòng sạch của PR 1, hai bench đầu cần khoảng 90 phút mỗi lượt, nên `bench_list_frames` nhiều khả
  năng không đủ vòng. Bench nào không đủ 24 vòng sạch ở cả hai lượt thì kết luận là **"chưa đủ dữ liệu để kết luận"**, không phải "đạt".
- Không chạy việc nào khác của PR này trên home1 trong lúc đo. Việc của phiên khác thì chỉ ghi lại qua `/proc/loadavg`.
- **Bằng chứng tất định** (đo ngoài lúc đo thời gian, không thay ngưỡng): cỡ và căn lề kiểu, số cấp phát và số byte mỗi khung, dấu vân
  tay của danh sách vẽ, mã máy và cỡ mã, so A với ba mốc của PR 2 (B7, B8, B9f) để tách phần chuyển mã cơ học khỏi B8.
- Mọi vòng đủ bốn lần chạy có trong `U-ARCH-HARDEN-pr2/runs-<bench>.csv`; không vòng nào bị bỏ sau khi đo.
