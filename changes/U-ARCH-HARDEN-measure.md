# U-ARCH-HARDEN: lượt đo gộp PR 1–PR 3

Một phép so A/B cho cả ba PR, theo `changes/U-ARCH-HARDEN-design.md` §7.3 (phép đo lũy kế) và §9 (MỞ-5). Không sửa mã sản phẩm.

## Quy tắc, đăng ký trước khi đo

Mục này được commit **trước** lần chạy đầu tiên và không đổi sau khi thấy số. Nếu phải bổ sung thì ghi riêng thành "Bổ sung sau phần đo đầu
tiên", như PR 1. Nó giữ nguyên quy tắc của `changes/U-ARCH-HARDEN-pr1.md`; chỗ khác có đủ ở mục "Khác với PR 1".

- **Bản**: A = `1124a11` (`main` trước PR 1), B = `043a1f1` (`main` sau PR 3). Mỗi bản một bản sao `git archive`, một target, biên dịch cả hai
  trước vòng đầu của mỗi phần.
- **Bench**: `rebuild_frame_bench`, `paint_and_state_lookup_bench` (`tests/bench_rebuild.rs`) và `bench_list_frames`; 13 tình huống. Trong cả
  hai bản sao (giống hệt nhau, không commit) `SAMPLES` của `bench_list_frames.rs` là 100 thay cho 400, như PR 1.
- **Vòng** = bốn lần chạy A1 B1 B2 A2; mỗi lần chạy gồm ba bench, mỗi bench một tiến trình: `taskset -c 5 cargo test --release --locked -p
  macon-ui --test <tệp> -- --ignored --nocapture --test-threads=1 <bench>`. Trước mỗi lần chạy chờ tải 1 phút < 0,30, tối đa 30 phút; hết hạn thì
  phần đó dừng và **bị loại**. Sau mỗi lần nghỉ 1,2 lần thời gian chạy. `/proc/loadavg` được ghi trước và sau mỗi lần.
- **Giá trị của vòng**: A = trung bình p50 của A1 và A2, B = trung bình của B1 và B2; chênh = B / A − 1.
- **Nhiễm tải** (cả vòng): một mẫu tải 1 phút ≥ 1,0. **Nhiễm chế độ** (riêng từng bench): hai lần chạy **cùng bản** chênh > 3 % p50 ở
  `rebuild_same` (Flat hoặc Keyed) với `rebuild_frame_bench`; ở `paint_fn` (Flat hoặc Keyed) với `paint_and_state_lookup_bench`; ở `scroll` hoặc
  `rebuild_labels` với `bench_list_frames`. **Sạch** = không nhiễm gì.
- **Số vòng**: hai lượt, mỗi lượt ≥ 24 vòng sạch **ở từng bench**. Một phần dừng khi đủ 12 vòng sạch ở cả ba bench, hết 20 vòng, hoặc đã chạy
  95 phút (không mở vòng mới).
- **Ngưỡng**: trung vị chênh p50 trên vòng sạch ≤ **+2 %** cho mỗi tình huống, ở **cả hai** lượt. Không nới.
- **Phân giải**: ở cả hai lượt, khoảng ≥ 95 % của trung vị (thống kê thứ tự) không rộng quá ±2 điểm quanh trung vị.
- **Kết luận** của mỗi tình huống, xét theo đúng thứ tự này (hàm `verdict` của `parse.py`):
  1. một lượt có < 24 vòng sạch: **chưa đủ dữ liệu để kết luận**;
  2. một lượt có trung vị > +2 %: **không đạt** (`parse.py` in "vượt ngưỡng");
  3. một lượt không phân giải được 2 %: **không phân giải được**. Đây không phải là "đạt";
  4. còn lại: **đạt**.
- Báo kèm: cùng bảng trên số chưa lọc (chỉ bỏ vòng nhiễm tải; mọi vòng hợp lệ), p95, IQR, và chênh giữa hai lần chạy cùng bản.
- **Dữ liệu**: mọi vòng đủ bốn lần chạy có trong `changes/U-ARCH-HARDEN-measure/runs.csv`, kể cả của phần bị loại (`bi_loai` = 1, không tính vào kết
  luận). Không vòng nào bị bỏ sau khi đo.
- **Bộ phân tích**: `changes/U-ARCH-HARDEN-pr1/parse.py`, không sửa. Chỉ sửa khi tìm thấy lỗi, bằng commit riêng và với test đỏ trước.

### Ngân sách và thứ tự phần

- Tối đa **16 giờ** đồng hồ, tính từ lúc bắt đầu phần đầu tiên. Các phần chạy nối tiếp.
- **Lượt 1** nhận phần mới cho tới khi cả ba bench có ≥ 24 vòng sạch, hoặc tới mốc **8 giờ**. Sau đó mọi phần thuộc **lượt 2**, với cùng điều kiện
  dừng và mốc 15 giờ 45 phút (15 phút cuối để vòng đang chạy được chạy nốt). Lượt 1 xong sớm thì lượt 2 nhận toàn bộ thời gian còn lại.
- Một phần mở khi chưa tới mốc mà còn dưới 95 phút thì hạn mở vòng của nó rút ngắn cho vừa mốc. Còn dưới 30 phút thì không mở phần mới cho lượt đó.
- Phần bị loại không làm dừng lượt đo: phần kế tiếp được mở nếu còn ngân sách. Phần đứt vì hạ tầng (mất kết nối, hết đĩa) cũng bị loại; log cụt thì
  `parse.py` từ chối, nên các vòng của nó không vào `runs.csv` và được ghi trong bảng các phần.
- Bench lỗi biên dịch, panic hay thiếu dòng kết quả: dừng toàn bộ, báo PM, không chạy lại.
- Hết ngân sách mà chưa đủ: "chưa đủ dữ liệu để kết luận". Không kéo dài.
- Các điều kiện dừng chỉ nhìn số vòng sạch và đồng hồ. Một script ngoài repo áp dụng chúng, không có người quyết giữa chừng. Chênh B so với A chỉ
  được tính **một lần**, sau phần cuối cùng.

### Vì sao chọn A và B này

- **A không phải `90e386c`** (bản mà `changes/U-ARCH-HARDEN.md` nêu ban đầu). Giữa nó và PR 1, `main` nâng ghim `macon-engine` từ `d27c7bf` lên
  `b77f1d0` (#48), nên phép so sẽ đo cả phần đổi của engine. `1124a11` là `main` ngay sau #48 và chưa có mã của PR 1; `Cargo.lock` của nó trùng B.
- **B là `main` sau PR 3, không phải B12a** (`b073e28`). Trong `crates/`, B chỉ khác B12a ở chú thích và unit test của `widget_state/canvas.rs` và một chú
  thích của `tests/canvas_model.rs`; mã sản phẩm như nhau, và B là bản đã thật sự vào `main`.
- Giữa A và B, hai tệp bench giống hệt. Ngoài ba PR, `main` còn nhận #50 và #51 (README, mô tả gói trong `Cargo.toml`, chú thích của ví dụ), không có mã
  của thư viện.

### Khác với PR 1

| Điều | PR 1 | Lượt này |
|---|---|---|
| A, B | `90e386c`, `7fa13aa` | `1124a11`, `043a1f1` |
| Một lượt kết thúc khi | hai bench (`rebuild`, `list`) đủ 24 vòng sạch, hoặc sau 6 phần hợp lệ | **cả ba** bench đủ 24 vòng sạch, hoặc hết phần ngân sách của lượt |
| Giới hạn chung | không có | 16 giờ |
| home1 | dùng chung | dành riêng; tải lạ vẫn được ghi, không can thiệp |

Đây là **một** phép so gồm **hai** lượt theo §7.3; câu "một lượt đo gộp" trong các ghi chú trước nói về phép so, không phải số lượt. Điều kiện loại L1–L3 và số lần
chạy lại của §7.3 được thay bằng cờ nhiễm, phần bị loại và ngân sách ở trên, như PR 1 đã làm.

### Biết trước khi đo

- Ở PR 1, `paint_and_state_lookup_bench` chỉ sạch 4 trên 23 vòng, chủ yếu vì nhiễm chế độ. Một phần cho tối đa 20 vòng, nên 16 giờ cho nhiều nhất khoảng 200
  vòng. Nếu tỉ lệ đó không tăng khi home1 được dành riêng, bench này sẽ **không** đủ 24 vòng sạch mỗi lượt.
- `Keyed paint` (+3,12 % trên 9 vòng ở PR 1) là tình huống cần xem đầu tiên.
- Phép so gộp không cho biết PR nào gây ra phần chênh.
- **Bằng chứng tất định** (cỡ kiểu, cấp phát, danh sách vẽ, mã máy) đã có ở `changes/U-ARCH-HARDEN-pr2.md` và `changes/U-ARCH-HARDEN.md`; không đo lại ở đây.
