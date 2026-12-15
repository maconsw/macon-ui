# U-ARCH-HARDEN PR 1: công cụ và các module lá (B0a, B0b, B1–B4)

Cài đặt theo `changes/U-ARCH-HARDEN-design.md` §5. Ghi chú tạm của PR 1: B12b gộp vào `changes/U-ARCH-HARDEN.md`.

## Đối chứng hiệu năng: quy tắc, đăng ký trước khi đo

Mục này được commit **trước** lượt đo đầu tiên và không đổi sau khi thấy số. Nó áp dụng thiết kế §7.3 và §9 (MỞ-5) với
vòng và cờ nhiễm của `changes/U-R2.md`, "Cách đo opt2".

- **Bản**: A = `90e386c` (`main` ngay trước PR 1); B = `7fa13aa` (commit mã cuối của PR 1; các commit sau chỉ thêm ghi
  chú). Mỗi bản là bản sao `git archive` riêng, target riêng, biên dịch cả hai trước vòng đầu.
- **Bench**: `rebuild_frame_bench`, `paint_and_state_lookup_bench` (`tests/bench_rebuild.rs`) và `bench_list_frames`.
  Trong cả hai bản sao (giống hệt nhau, không commit) `SAMPLES` của `bench_list_frames.rs` giảm từ 400 xuống 100, bằng số
  mẫu của `bench_rebuild.rs`: 400 mẫu mất hơn một phút mỗi tiến trình và tự đẩy tải 1 phút tới gần ngưỡng nhiễm.
- **Vòng** = bốn lần chạy A1 B1 B2 A2; mỗi lần chạy gồm ba bench, mỗi bench một tiến trình: `taskset -c 5 cargo test
  --release --locked -p macon-ui --test <tệp> -- --ignored --nocapture --test-threads=1 <bench>`. Trước mỗi lần chạy chờ tải
  1 phút < 0,30 (tối đa 30 phút; hết hạn thì dừng phần đo, phần đó bị loại và ghi lại); sau mỗi lần nghỉ 1,2 lần thời gian
  chạy; ghi `/proc/loadavg` trước và sau mỗi lần.
- **Giá trị của vòng**: A = trung bình p50 của A1 và A2, B = trung bình của B1 và B2; chênh = B / A − 1.
- **Nhiễm tải** (cả vòng): một mẫu tải 1 phút ≥ 1,0. **Nhiễm chế độ** (riêng từng bench): hai lần chạy **cùng bản** chênh
  > 3 % p50 ở `rebuild_same` (Flat hoặc Keyed) với `rebuild_frame_bench`; ở `paint_fn` (Flat hoặc Keyed) với
  `paint_and_state_lookup_bench`; ở `scroll` hoặc `rebuild_labels` với `bench_list_frames`. Cờ chỉ so một bản với chính nó,
  nên không che được một hồi quy. **Sạch** = không nhiễm gì.
- **Số vòng**: hai lượt, mỗi lượt ≥ 24 vòng sạch **ở từng bench**. Một lượt gồm nhiều phần liên tiếp; một phần dừng khi đủ 12
  vòng sạch ở cả ba bench, hết 20 vòng, hoặc đã chạy 95 phút (không mở vòng mới). Số vòng không phụ thuộc kết quả so A với B.
  Không vòng nào bị bỏ sau khi đo; mọi vòng có trong `changes/U-ARCH-HARDEN-pr1/runs.csv`.
- **Ngưỡng**: trung vị chênh p50 trên vòng sạch ≤ **+2 %** cho mỗi tình huống của ba bench, ở **cả hai** lượt. Không nới. Báo
  kèm cùng bảng trên số chưa lọc (chỉ bỏ vòng nhiễm tải; mọi vòng), p95, IQR, và chênh giữa hai lần chạy cùng bản.
- **Phân giải**: home1 được coi là phân giải được 2 % ở một tình huống khi khoảng ≥ 95 % của trung vị (thống kê thứ tự) ở cả
  hai lượt rộng không quá ±2 điểm quanh trung vị. Không phân giải được thì ghi đúng như vậy; đó không phải là "đạt".
- **Bằng chứng tất định** (đo cùng lúc, không thay ngưỡng): `size_of`/`align_of` của các kiểu đã chuyển và của các kiểu chứa
  chúng; số lần cấp phát và số byte mỗi khung; số lệnh máy mức người dùng của từng bench nếu home1 cho đọc bộ đếm; cỡ mã máy.
- Bộ phân tích: `changes/U-ARCH-HARDEN-pr1/parse.py` (kiểm lỗi dữ liệu, test ở `test_parse.py`).

### Bổ sung sau phần đo đầu tiên, trước khi tính chênh A so với B

Phần `l1p1` (8 vòng) đã chạy; mới xem số vòng sạch và chênh giữa hai lần chạy **cùng bản**, chưa tính B / A. Riêng bản in thô
của A1 và một phần B1 trong phần bị loại `l1p0` đã được đọc khi tìm lỗi của `parse.py`.

- Phần `l1p0` bị loại: chờ tải quá 30 phút trước B1 của vòng 0 (tải 2,39 do việc khác trên home1), chưa xong vòng nào.
- Vòng sạch ở `l1p1`: `rebuild_frame_bench` 4/8, `bench_list_frames` 4/8, `paint_and_state_lookup_bench` **1/8** (nhiễm chế độ
  7/8). Ở 5 vòng không nhiễm tải, hai lần chạy cùng bản của `paint_fn` chênh tới 4,4 % (Flat) và 5,3 % (Keyed), của
  `Keyed paint` có trung vị 4,8 %.
- **Kết thúc một lượt**: khi `rebuild_frame_bench` và `bench_list_frames` đều có ≥ 24 vòng sạch, hoặc sau 6 phần không bị loại.
  Bench nào chưa đủ 24 vòng sạch thì được ghi là **chưa đủ dữ liệu để kết luận**, không phải "đạt", kèm số đã có và bằng
  chứng tất định.
- Ngưỡng +2 %, hai cờ nhiễm, số vòng sạch yêu cầu và tiêu chí phân giải giữ nguyên.
