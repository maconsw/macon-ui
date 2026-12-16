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

## Kết quả (2026-12-17)

**Tóm tắt.** Theo quy tắc đã đăng ký, **cả 13 tình huống đạt**: đủ vòng sạch, trung vị chênh p50 ≤ +2 % và phân giải được 2 % ở cả hai lượt. Quy tắc và ngưỡng không
đổi từ lúc đăng ký. Điều cần biết kèm theo: **`list unchanged` chậm đi thật khoảng 1,9 %**, dưới ngưỡng nhưng sát nó. Chín tình huống có trung vị B nhanh hơn A ở
cả hai lượt, ba tình huống còn lại chênh không quá 0,4 %.

### Các phần đã chạy

Tám phần, 12 giờ 49 phút (16/12 11:02 tới 23:51 UTC) trên ngân sách 16 giờ. 129 vòng, 516 lần chạy. Không phần nào bị loại, không vòng nào bị bỏ, không bench nào lỗi; mọi phần
`REMOTE_EXIT=0`.

| Phần | Lượt | Mở lúc (UTC) | Tải 1 phút lúc mở | Vòng | Sạch: `rebuild` / `paint_state` / `list` | Dừng vì |
|---|---:|---|---:|---:|---|---|
| 1 | 1 | 11:02 | 0,00 | 17 | 12 / 2 / 15 | 95 phút |
| 2 | 1 | 12:42 | 0,35 | 14 | 13 / 12 / 13 | đủ 12 vòng sạch |
| 3 | 1 | 14:04 | 0,35 | 16 | 15 / 7 / 15 | 95 phút |
| 4 | 1 | 15:41 | 0,29 | 16 | 14 / 2 / 8 | 95 phút |
| 5 | 1 | 17:17 | 0,27 | 17 | 11 / 4 / 17 | 95 phút |
| 6 | 2 | 18:57 | 0,39 | 17 | 15 / 12 / 14 | đủ 12 vòng sạch |
| 7 | 2 | 20:38 | 0,30 | 16 | 13 / 6 / 11 | 95 phút |
| 8 | 2 | 22:13 | 0,31 | 16 | 16 / 15 / 10 | 95 phút |

| | Vòng | Nhiễm tải | Nhiễm chế độ: `rebuild` / `paint_state` / `list` | Sạch: `rebuild` / `paint_state` / `list` | Cần |
|---|---:|---:|---|---|---:|
| Lượt 1 | 80 | 0 | 15 / 53 / 12 | 65 / 27 / 68 | 24 |
| Lượt 2 | 49 | 0 | 5 / 16 / 14 | 44 / 33 / 35 | 24 |

- **Tải**: cao nhất 0,98 trong mọi mẫu, dưới cờ 1,0. Trước mỗi phần, danh sách tiến trình chỉ có dịch vụ nền của máy; không thấy việc lạ. Tải 0,27–0,39 lúc mở phần 2–8 nhiều khả năng
  còn lại từ phần ngay trước, vì các phần chạy nối tiếp.
- **Nhiễm chế độ vẫn nhiều dù máy rảnh**: `paint_state` mất 69 trên 129 vòng, và tỉ lệ đổi mạnh giữa các phần (2 trên 17 ở phần 1, 15 trên 16 ở phần 8). Tải máy không giải thích được; nguyên nhân chưa
  tìm. Vì cờ này loại nhiều vòng, bảng chưa lọc ở dưới là phép đối chiếu cần đọc cùng.

### Kết luận của 13 tình huống

Vòng sạch; chênh B so A theo %, trung vị [khoảng ≥ 95 %]. "Cùng bản" là trung vị chênh giữa hai lần chạy cùng bản. Mỗi ô có hai số là lượt 1 / lượt 2.

| Tình huống | Sạch | Lượt 1, p50 | Lượt 2, p50 | IQR | p95 | Cùng bản | Kết luận |
|---|---:|---:|---:|---:|---:|---:|---|
| Flat rebuild_same | 65 / 44 | −0,16 [−0,23 … −0,13] | −0,23 [−0,32 … −0,17] | 0,27 / 0,36 | −0,81 / +0,00 | 0,16 / 0,21 | đạt |
| Flat rebuild_churn | 65 / 44 | −0,10 [−0,52 … +0,14] | −0,20 [−0,71 … +0,29] | 1,21 / 1,65 | +0,56 / +0,47 | 0,69 / 0,69 | đạt |
| Flat paint | 65 / 44 | −1,69 [−1,87 … −1,21] | −1,31 [−1,62 … −1,06] | 1,89 / 1,22 | −2,86 / −1,11 | 0,86 / 0,49 | đạt |
| Keyed rebuild_same | 65 / 44 | +0,22 [+0,13 … +0,31] | +0,08 [+0,05 … +0,19] | 0,32 / 0,30 | −0,16 / +0,53 | 0,23 / 0,24 | đạt |
| Keyed rebuild_churn | 65 / 44 | +0,18 [+0,07 … +0,26] | +0,05 [−0,05 … +0,15] | 0,49 / 0,46 | −0,10 / +0,36 | 0,29 / 0,28 | đạt |
| Keyed paint | 65 / 44 | −1,04 [−1,47 … −0,62] | −1,29 [−2,99 … −0,65] | 4,22 / 5,83 | +0,25 / −1,57 | 2,04 / 0,58 | đạt |
| Flat paint_fn | 27 / 33 | −2,05 [−2,34 … −1,94] | −2,11 [−2,24 … −2,03] | 0,46 / 0,45 | −2,06 / −2,67 | 0,20 / 0,16 | đạt |
| Flat state_lookup | 27 / 33 | −13,62 [−13,82 … −13,34] | −13,74 [−13,81 … −13,55] | 0,58 / 0,50 | −10,32 / −13,94 | 0,32 / 0,32 | đạt |
| Keyed paint_fn | 27 / 33 | −1,28 [−1,44 … −1,19] | −1,35 [−1,42 … −1,26] | 0,32 / 0,33 | −1,81 / −3,17 | 0,18 / 0,14 | đạt |
| Keyed state_lookup | 27 / 33 | −0,95 [−1,21 … −0,95] | −1,05 [−1,11 … −0,95] | 0,31 / 0,32 | −2,60 / −3,29 | 0,32 / 0,21 | đạt |
| **list unchanged** | 68 / 35 | **+1,87** [+1,77 … +1,94] | **+1,86** [+1,66 … +1,99] | 0,34 / 0,44 | +2,05 / +1,40 | 0,21 / 0,23 | đạt, sát ngưỡng |
| list scroll | 68 / 35 | −0,10 [−0,37 … +0,22] | −0,42 [−1,16 … −0,05] | 1,07 / 1,62 | −0,84 / −0,45 | 0,56 / 0,55 | đạt |
| list rebuild_labels | 68 / 35 | +0,34 [+0,20 … +0,57] | −0,20 [−0,57 … +0,42] | 1,09 / 1,68 | +0,12 / +0,79 | 0,62 / 0,66 | đạt |

Bản chưa lọc: trung vị chênh p50 (%) trên **mọi** vòng hợp lệ (80 / 49). Không vòng nào nhiễm tải, nên bảng "chỉ bỏ vòng nhiễm tải" trùng hệt bảng này.

| Tình huống | Lượt 1 | Lượt 2 | | Tình huống | Lượt 1 | Lượt 2 |
|---|---:|---:|---|---|---:|---:|
| Flat rebuild_same | −0,16 | −0,20 | | Flat state_lookup | −13,26 | −13,60 |
| Flat rebuild_churn | −0,12 | −0,19 | | Keyed paint_fn | −1,35 | −1,37 |
| Flat paint | −1,36 | −1,30 | | Keyed state_lookup | −1,16 | −1,11 |
| Keyed rebuild_same | +0,20 | +0,07 | | list unchanged | +1,88 | +1,88 |
| Keyed rebuild_churn | +0,17 | +0,08 | | list scroll | −0,10 | −0,42 |
| Keyed paint | −1,02 | −1,23 | | list rebuild_labels | +0,34 | −0,20 |
| Flat paint_fn | −1,95 | −2,08 | | | | |

Bộ lọc không đổi kết luận nào: trên số chưa lọc, mọi trung vị vẫn ≤ +2 %, lệch số đã lọc nhiều nhất 0,36 điểm.

### Đọc các số này thế nào

- **`list unchanged` là mức chậm đi thật, không phải nhiễu.** Khung vẽ lại cây có danh sách không đổi mất 3,234 ms thay cho 3,175 ms, khoảng +0,06 ms. Trung vị của từng phần đều dương, từ +1,61 % tới
  +1,97 %; nhiễu cùng bản chỉ 0,2 %. Khoảng ≥ 95 % ở cả hai lượt nằm trọn dưới +2 %, nhưng cận trên là +1,94 và +1,99, và p95 của lượt 1 là +2,05 % (ngưỡng chỉ áp cho p50). Biên còn lại khoảng 0,1 điểm:
  một thay đổi sau này chỉ cần thêm chừng đó là vượt, nếu so với cùng A.
- **`Keyed paint`**, tình huống PR 1 để ngỏ (+3,12 % trên 9 vòng), nay là −1,04 % và −1,29 %. Đây vẫn là tình huống phân tán nhất: IQR 4–6 điểm, trung vị của từng phần từ −2,99 tới +1,49 %. Khoảng của trung vị vẫn
  trong ±2 điểm (xa nhất 1,70).
- **Không coi phần nhanh hơn là cải thiện của ba PR.** Ở PR 1, `Flat state_lookup` chênh −13,96 % trong khi mã máy của bench giống hệt. Hai binary có thể chênh nhau vì cách đặt mã và dữ liệu, không vì lệnh máy khác.
- Điều đó cũng áp dụng cho `list unchanged`: +1,9 % có thể do vị trí mã hoặc do mã máy đã đổi ở PR 2 và PR 3. Phép đo này không tách được hai khả năng. PR 1 đo +0,18 % ở tình huống này (13 vòng, A khác), nên nếu
  mức tăng là của mã thì nhiều khả năng nó đến sau PR 1; đây là suy đoán, chưa kiểm.
- **Tám phần dùng cùng một cặp mã nguồn và cùng cách biên dịch.** Khoảng ≥ 95 % chỉ đo nhiễu thời gian giữa các vòng, không đo dao động do biên dịch ra cách đặt mã khác.

### Cách làm, dữ liệu

- Quy tắc commit ở `71b6dbf`, 17:59 giờ máy dev; phần đầu mở 18:02. Không có "Bổ sung sau phần đo đầu tiên". Trong lúc đo chỉ xem số vòng sạch, tải và lỗi. Chênh B so A tính một lần, sau phần 8.
- `parse.py` không sửa; 13 test của nó chạy trên home1 trước khi đo (12 qua, 1 bị bỏ qua) và trên máy dev (13 qua). Số vòng sạch và trung vị của cả 13 tình huống được tính lại bằng một script độc lập từ `runs.csv`: trùng.
- `tables.md` là đầu ra của `parse.py tables`, trừ dòng tiêu đề và tên tệp quy tắc ở dòng 3, được thay bằng `sed` vì `parse.py` ghi cứng tên PR 1.
- Log thô và script điều phối ở ngoài repo: `pm/macon-engine/results/uarch-final-1.log` … `-8.log`, `pm/tmp/uarch-final/`, `pm/tmp/uarch-final-driver/`.

### Chưa kiểm

- Nguyên nhân của +1,9 % ở `list unchanged`, và PR nào gây ra nó.
- Nguyên nhân của nhiễm chế độ ở `paint_and_state_lookup_bench` khi máy rảnh.
- Máy khác home1, hệ điều hành khác Linux, và cửa sổ thật: `bench_rebuild` chạy trên `FakeHost`, `bench_list_frames` trên `Harness`.
- Các bench "tham khảo" của §7.3 (ô nhập, vùng văn bản, canvas, modal…) và mã generic của ứng dụng khác.
