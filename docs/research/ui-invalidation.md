# Chi phí phân loại Invalidation (U-R2a)

Ngày đo: 2026-12-13. Nhánh `feat/u-r2a-invalidation` (từ `main` có U3, U4, U5, U-ICON, R0-BENCH). Hợp đồng: ADR 0017
QĐ-1, QĐ-2; tiêu chí chung mục 6 (iii).

Đo `classify` (so nông hai `Element`, xem `crates/macon-ui/src/invalidation.rs`) trên mọi cặp node của cây 100 / 1.000 /
10.000 widget. **Chưa** đo đường ống thật vì `UiApp` chưa gọi `classify` (U-R2).

## 1. Máy đo và độ tin cậy

| Mục | Giá trị |
|---|---|
| Máy | máy build Linux dùng chung (không phải máy dev) |
| CPU | Intel Xeon E5-2660 v4 @ 2,00 GHz, 28 luồng |
| OS / rustc | Linux, rustc 1.96.0, `--release` |
| Tải máy lúc đo | load average 1 phút đọc ngay sau mỗi lần chạy: 8,5 / 28,5 / 35,2 trên 28 luồng (máy đang bận việc khác) |

Như `ui-baseline.md`: số thời gian dao động vì máy dùng chung. Bench chạy ba lần liên tiếp bằng cùng một lệnh (mục 2).
Số dưới đây là **ước chừng thô**, không phải số chính xác; kết luận chỉ dựa vào cỡ độ lớn và xu hướng theo cỡ cây.

## 2. Tái lập

```
cargo test --release --locked -p macon-ui --lib invalidation -- --ignored --nocapture
```

Đầu ra có các dòng `ENV`, `COLUMNS`, `RESULT` (hình dạng, n, kịch bản, phép, số cặp, p50/p95/p99 ns **mỗi node**, số mẫu,
bit sinh ra). Bench là test `invalidation::tests::classify_cost_bench` (`#[ignore]`, chỉ in, không assert thời gian).
Phần xác định của bench (số node, độ sâu, số cặp, và bit của từng cặp theo kịch bản) được kiểm trong test thường
`bench_trees_have_the_requested_shape_and_scenarios_classify_as_labelled`.

## 3. Cái gì được đo

- Cây "phẳng" (`Stack` có `n - 1` lá xen kẽ nhãn và nút) và cây "hàng" (`Column` các `Row` 3 lá), cỡ ~n widget.
- Cặp node được ghép sẵn **ngoài** vòng đo; vòng đo chỉ gọi `classify` trên từng cặp (không `Vec`, không cấp phát bên
  trong `classify`). Giá trị thời gian là tổng thời gian cả vòng chia cho số cặp.
- Ba kịch bản: `khong_doi` (cây giống hệt: mọi cặp phải so hết các thuộc tính), `doi_chu` (mọi nhãn đổi chữ, bit
  `LAYOUT | PAINT`), `doi_mau` (mọi lá đổi `color`, bit `PAINT`).
- `partial_eq_ca_cay`: `==` của cả cây (`derive(PartialEq)`), chính là phương án (B) bị loại ở QĐ-2. Chỉ đo ở `khong_doi`
  vì `==` dừng ở khác biệt đầu tiên, nên ở hai kịch bản còn lại nó thoát sớm và số đo vô nghĩa.

## 4. Kết quả

p50 mỗi node, ns, ba lần chạy (lần 1 / 2 / 3), phần `classify`:

| Hình dạng | n | `khong_doi` | `doi_chu` | `doi_mau` |
|---|---|---|---|---|
| phẳng | 100 | 39,6 / 39,8 / 39,0 | 36,0 / 35,7 / 38,1 | 33,2 / 32,8 / 35,7 |
| phẳng | 1.000 | 35,9 / 39,0 / 41,0 | 30,5 / 31,4 / 38,6 | 29,3 / 29,0 / 36,3 |
| phẳng | 10.000 | 33,8 / 34,4 / 44,6 | 31,8 / 33,4 / 40,9 | 30,5 / 31,0 / 27,2 |
| hàng | 100 | 24,8 / 29,7 / 25,7 | 23,8 / 28,4 / 24,7 | 23,1 / 27,3 / 23,7 |
| hàng | 1.000 | 31,1 / 34,3 / 28,9 | 29,9 / 31,9 / 27,7 | 29,4 / 31,6 / 26,5 |
| hàng | 10.000 | 31,4 / 34,3 / 29,0 | 26,0 / 33,9 / 27,5 | 25,1 / 32,6 / 26,5 |

`==` cả cây ở `khong_doi` (p50 mỗi node, ns, lần 1 / 2 / 3): phẳng 10.000: 21,0 / 22,3 / 27,8; hàng 10.000: 18,6 / 24,0 /
19,6.

Quan sát (cùng một máy, ba lần chạy):

1. p50 mỗi node nằm trong khoảng 23 đến 45 ns ở mọi kịch bản, hình dạng và cỡ cây đã đo (100, 1.000, 10.000 node); cả
   cây 10.000 node mất khoảng 0,23 đến 0,45 ms. Xu hướng theo cỡ cây tuỳ hình dạng, và ba lần chạy trên một máy chưa đủ
   để kết luận thêm: cây phẳng không đơn điệu (`khong_doi` 39,6 / 39,8 / 39,0 ở 100 node, 35,9 / 39,0 / 41,0 ở 1.000,
   33,8 / 34,4 / 44,6 ở 10.000); cây hàng **tăng** từ 100 lên 1.000 node ở cả ba lần chạy (`khong_doi` 24,8 / 29,7 /
   25,7 lên 31,1 / 34,3 / 28,9), rồi gần như phẳng đến 10.000. Không khẳng định chi phí mỗi node không đổi theo cỡ
   cây; số đo chỉ cho thấy cùng cỡ độ lớn (hàng chục ns mỗi node) trong khoảng đã đo.
2. Ba kịch bản cho thời gian cùng cỡ: `khong_doi` hơi chậm nhất vì phải so hết mọi trường, các kịch bản có khác biệt
   không rẻ hơn đáng kể (chênh nằm trong nhiễu giữa các lần chạy).
3. `classify` chậm hơn `==` cả cây khoảng 1,4 đến 1,7 lần ở `khong_doi` (cả hai đều đi hết cây). Đổi lại nó cho biết
   **loại** thay đổi (layout hay paint hay cấu trúc) thay vì chỉ "khác": đó là lý do QĐ-2 loại phương án (B).
4. So với baseline R0 (`ui-baseline.md`, mục 1: p50 tổng đường ống `view → reconcile → layout` của cây 10.000 node ở
   `khong_doi` là 17 đến 92 ms tuỳ hình dạng và lần chạy), chi phí `classify` toàn cây 10.000 node khoảng 0,3 đến 3% của
   đường ống đó. Đây là so hai lần đo ở hai thời điểm trên cùng loại máy, chỉ để lấy cỡ độ lớn.

## 5. Không đo được

- **Số lần cấp phát**: bộ cấp phát toàn cục tự viết cần `unsafe`, mà workspace đặt `unsafe_code = "forbid"`. Việc
  `classify` không cấp phát dựa vào mã: chỉ so sánh, dùng iterator `zip`/`all`, không `Vec`, `String`, `Box`, `clone`.
  Cần đo thật thì phải thêm một cơ chế đếm cấp phát (Q7 của ADR: chưa thêm dependency).
- Chi phí trên máy dev có RTX 5060 không tải.
- Chi phí trong đường ống thật (kể cả ghép cặp node theo `WidgetId`, việc của U-R2).
