# U-VIRTUAL-LIST V1: danh sách ảo, hàng cao bằng nhau

Cài đặt V1 (`RowHeight::Fixed`) của `changes/U-VIRTUAL-LIST-design.md`. V2 (chiều cao hàng khác nhau) không làm: chờ chủ dự án.

## Phép đo: quy tắc, đăng ký trước khi đo

Mục này được commit **trước** lần chạy đầu tiên và không đổi sau khi thấy số. Cách đo theo `changes/U-ARCH-HARDEN-measure.md`, rút gọn cho vừa ba giờ.

- **Công cụ**: `changes/U-VIRTUAL-LIST/measure.sh` (chạy) và `measure.py` (tính). **Bản**: A = `c5fa91e` (`main` trước WP), B = nhánh ở commit của lần đo. Mỗi bản một
  bản sao `git archive`, một target, biên dịch trước vòng đầu. Mỗi bench một tiến trình: `taskset -c 5 cargo test --release --locked -p macon-ui --test <tệp>
  -- --ignored --nocapture --test-threads=1 <bench>`.
- **Tải**: trước mỗi lần chạy chờ tải 1 phút < 0,30, tối đa 30 phút, hết hạn thì dừng. Sau mỗi lần nghỉ 1,2 lần thời gian chạy. Tải được ghi trước và sau mỗi lần.
- **Vòng sạch**: không mẫu tải nào ≥ 1,0, và hai lần chạy **cùng bản** chênh p50 ≤ 3 % ở các tình huống canh (phần 1: ↓ ở 10.000 hàng, vùng nhìn 280 dp; phần 2:
  `rebuild_same` Flat và Keyed, `list scroll`, `list rebuild_labels`). Giá trị của vòng là trung bình hai lần chạy cùng bản.
- **Phần 1, ngân sách** (`bench_virtual_list`; vòng = B1 B2; 10 vòng hay 40 phút): một lần nhấn ↓ (nhấn + nhả, một mẫu là tổng của một cặp) ở 10.000 hàng ≤ **4 ms**, khung
  đầu ở 10.000 hàng ≤ **5 ms**, ở vùng nhìn 280 và 800 dp. **Đạt** khi có ≥ 8 vòng sạch và p50 của **mọi** vòng sạch ≤ ngưỡng. **Không đạt** khi trung vị > ngưỡng. Còn lại: **chưa
  đủ dữ liệu**.
- **Phần 2, `ListView` và khung không có danh sách ảo** (`rebuild_frame_bench`, `bench_list_frames` với 100 mẫu; vòng = A1 B1 B2 A2; 14 vòng hay 80 phút), một lượt: **đạt** khi có
  ≥ 12 vòng sạch, trung vị chênh p50 (B so A) ≤ **+2 %** và khoảng ≥ 95 % của trung vị nằm trong ±2 điểm. Thiếu vòng hay không phân giải được: **chưa đủ dữ liệu**.
- Mọi vòng đủ lần chạy có trong log kèm theo. Không vòng nào bị bỏ sau khi đo, ngưỡng không nới, không chạy lại để lấy số đẹp hơn.

**Bổ sung sau lần chạy đầu** (quy tắc và ngưỡng không đổi): lần chạy đầu dừng ở lần đặt lại đầu tiên của "con lăn, 300 hàng", trước mọi số đo 10.000 hàng, vì bench đặt lại trạng thái
sai (nhả Home còn để lại một lần dựng `view` cho khung đo kế). Bench được sửa, test thường nay đi qua nhánh đó, và cả hai phần chạy lại từ đầu ở commit mới. Hai phần
được chạy bằng hai lệnh riêng (`measure.sh 1`, `measure.sh 2`) vì một lệnh nền có giới hạn hai giờ.
