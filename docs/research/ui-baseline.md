# Baseline hiệu năng UI trước khi tối ưu (R0-BENCH, phần 1)

Ngày đo: 2026-12-13. Nhánh `feat/r0-bench` (từ `main` có U-SKEL, U-TOKENS, U3 layout). Nguồn yêu cầu: kế hoạch
render tăng dần (`MACON-INCREMENTAL-RENDERING.md`, Phase 0, mục 6 và 9).

Mục tiêu: có con số đo được cho đường ống `view → reconcile → layout` của macon-ui TRƯỚC mọi tối ưu, để Phase 1-3
(retained tree, dirty flags, layout tăng dần) chứng minh được mình có cải thiện. Tài liệu này **không** đánh giá
bằng FPS.

## 1. Máy đo và độ tin cậy của số thời gian

| Mục | Giá trị |
|---|---|
| Máy | máy build Linux dùng chung (không phải máy dev) |
| CPU | Intel Xeon E5-2660 v4 @ 2,00 GHz, 28 luồng |
| OS / rustc | Linux 5.15.0-204-generic, rustc 1.96.0, `--release` |
| Tải máy lúc đo | load average 1 phút đọc ngay sau mỗi lần chạy: 26,7 / 27,5 / 47,6 trên 28 luồng (máy đang bận việc khác) |

**Số thời gian dao động mạnh vì máy dùng chung.** Bench được chạy ba lần liên tiếp bằng cùng một lệnh (mục 2), mỗi
lần chạy đủ cả sáu kịch bản. Chỉ số xác định (mục 4) giống hệt nhau ở cả ba lần. p50 tổng của kịch bản "không đổi gì"
(`khong_doi`), µs:

| Hình dạng | n | Lần 1 | Lần 2 | Lần 3 |
|---|---|---|---|---|
| phẳng | 100 | 133,4 | 278,4 | 150,9 |
| phẳng | 1.000 | 1.461,8 | 2.624,6 | 1.456,2 |
| phẳng | 10.000 | 17.894,0 | 29.625,4 | 16.689,0 |
| sâu | 100 | 490,0 | 496,5 | 281,3 |
| sâu | 1.000 | 5.627,3 | 5.179,6 | 3.059,3 |
| sâu | 10.000 | 59.828,0 | 34.673,5 | 34.416,3 |
| khung ứng dụng | 100 | 353,8 | 272,6 | 377,6 |
| khung ứng dụng | 1.000 | 2.991,0 | 3.862,7 | 3.976,6 |
| khung ứng dụng | 10.000 | 22.805,5 | 42.301,8 | 92.496,3 |

Giữa lần nhỏ nhất và lớn nhất trong ba lần, p50 tổng của `khong_doi` chênh 1,3x đến 4,1x (lớn nhất ở khung ứng dụng
10.000 nút); lấy cả sáu kịch bản thì 1,0x đến 4,3x. Lần 1 không phải lần nhỏ nhất cũng không phải lần lớn nhất: nó
nhỏ nhất ở 3 hàng, lớn nhất ở 2 hàng (ví dụ cây sâu 10.000 nút: 59,8 ms ở lần 1 so với 34,7 và 34,4 ms). Các bảng thời
gian ở mục 5 lấy từ **lần 1** theo quy ước cố định đó, không chọn lần đẹp nhất. Hãy đọc các số ở mục 5 như **ước chừng
thô** chịu nhiễu cỡ đó, không phải số chính xác. Trong cùng một lần chạy, p50 tổng của sáu kịch bản ở mỗi (hình dạng,
n) chênh nhau 1,0x đến 3,2x (max/min trên 9 hàng của mỗi lần chạy, ba lần chạy), tức cùng cỡ với nhiễu giữa các lần; vì
vậy chênh lệch giữa các kịch bản trong một hàng KHÔNG đủ để kết luận kịch bản nào rẻ hơn. Muốn số sạch hơn: chạy lại
trên máy không tải (máy dev có RTX 5060 theo mục 9.4 của kế hoạch). **Chỉ số xác định (mục 4) không dao động**
và là thứ nên dùng làm cổng.

## 2. Tái lập

Từ gốc worktree (đã có `crates/macon-ui/tests/bench_tree.rs`); thêm `--locked` nếu cần. Máy build dùng chung chạy cùng
lệnh này qua script nội bộ của dự án, không cần lệnh khác:

```
# bench thời gian (in ra; KHÔNG assert thời gian), ~1 đến 2 phút mỗi lần; chạy đủ cả sáu kịch bản
cargo test --release -p macon-ui --test bench_tree -- --ignored --nocapture

# cổng xác định (chạy trong cargo test --workspace thường)
cargo test -p macon-ui --test bench_tree
```

Ba lần đo ở mục 1 là ba lần chạy liên tiếp đúng lệnh này; không kịch bản nào được chạy riêng hay chọn lại.

Đầu ra có các dòng: `ENV` (máy, kích thước kiểu), `RESULT` (hình dạng, n, kịch bản, pha, p50/p95/p99 µs, số mẫu),
`METRICS` (chỉ số xác định của kịch bản).

## 3. Cái gì được đo

### Đường ống

`rebuild` trong bench lặp lại đúng thứ tự `UiApp::rebuild` (`crates/macon-ui/src/app.rs`): `Ui::view` → `UiRuntime::clone` → `reconcile` trên bản sao → `layout` → thay trạng thái cũ (giải phóng cây,
runtime, layout của khung trước). Mỗi pha bấm giờ riêng bằng `std::time::Instant`:

| Pha | Nội dung |
|---|---|
| `view` | dựng cây `Element` từ mô hình (hàm thuần, kiểu `Ui::view`) |
| `clone` | `UiRuntime::clone` (UiApp reconcile trên bản sao để giữ giao dịch khi lỗi) |
| `reconcile` | `UiRuntime::reconcile` trên bản sao |
| `layout` | `layout()` toàn cây với `FixedAdvanceMeasure` |
| `replace` | thay `State` cũ bằng mới, tức giải phóng cây + runtime + layout cũ |

Trong `UiApp` mọi sự kiện nền tảng chuyển cho app và mọi thông điệp widget đều đặt `dirty`, nên chỉ cần một con
trỏ chuột di chuyển là chạy lại cả đường ống. Vì vậy kịch bản "không đổi gì" bên dưới là có thật.

Đọc từ mã (không phải số đo): `reconcile` gọi `resolve_ids` một lần và `layout` gọi `resolve_ids` thêm một lần, nên
mỗi lần dựng lại duyệt và sao chép id của cả cây **hai lần**, cộng thêm lần layout dựng lại `LayoutTree.index` (một
bản sao id nữa cho mỗi nút).

### Hình dạng cây (đúng n widget, kiểm trong test)

| Hình dạng | Cấu trúc | Độ sâu lớn nhất |
|---|---|---|
| phẳng | một `Stack` có n - 1 con lá (nhãn/nút xen kẽ) | 1 |
| sâu | 20 `Column` lồng nhau, n - 20 lá chia đều các tầng | 20 |
| khung ứng dụng | `Column[thanh tab Row, Row[sidebar Column, Column[danh sách ScrollView gồm các Row(nhãn, nhãn, nút), vùng chính Panel gồm nhãn]]]`: 7 vùng chứa cố định, tab ≈ n/20, mục sidebar ≈ n/5, hàng danh sách ≈ 15% n, còn lại là nhãn vùng chính | 5 |

### Kịch bản thay đổi

Năm kịch bản (trừ `lan_dau`) bắt đầu từ trạng thái nền đã dựng xong (không bấm giờ), rồi dựng lại một lần (bấm giờ).
`lan_dau` bắt đầu từ trạng thái RỖNG (`state = None`, không có cây, runtime hay layout trước) chứ không từ trạng thái
nền.

Chỉ số xác định (mục 4) và thời gian (mục 5) lấy ở hai lượt chạy TÁCH BIỆT: lượt quan sát (`observe`) clone cây và
layout trước khi dựng lại để so sánh trước/sau, còn lượt đo thời gian (`time`) không clone gì thêm, nên mọi mẫu thời
gian đều được chuẩn bị giống nhau.

| Tên | Ý nghĩa |
|---|---|
| `lan_dau` | khung đầu tiên: dựng từ runtime rỗng (không có clone/thay đáng kể) |
| `khong_doi` | mô hình y nguyên, dựng lại |
| `doi_mau` | đổi "màu" của một nút trong mô hình. **`Element` chưa có thuộc tính màu** (màu nằm ở theme/style, áp lúc paint) nên cây mô tả giữ nguyên (test khẳng định `tree_equal`); chi phí đo được là chi phí dựng lại vì trạng thái app đổi |
| `doi_chu` | nhãn thứ n/4 (giữa cây) đổi thành chuỗi dài khoảng 80 ký tự (từ khoảng 8), làm đổi kích thước |
| `them_1` | thêm 1 nhãn vào cuối một vùng chứa (phẳng: gốc; sâu: tầng trong cùng; khung: vùng chính) |
| `resize` | cửa sổ 1280x800 → 1024x700, hệ số tỉ lệ 1,0, cây không đổi |

## 4. Chỉ số xác định (không phụ thuộc máy)

Các chỉ số này được kiểm bằng test thường (`bench_tree`, 5 test) nên là cổng CI. Lưu ý chúng là **kích thước** quan
sát được (cây, state của runtime, layout, báo cáo reconcile), **không phải bộ đếm công việc đã làm**: runtime không
có bộ đếm số nút đã duyệt, và PR này chỉ thêm bench + tài liệu nên không thêm bộ đếm vào `src`.

**Kích thước ở mọi kịch bản (đo được, không phải công việc):** sau mỗi lần dựng lại, số state của runtime
(`UiRuntime::len`) và số nút của layout bằng số nút cây mới; số state mới = số state cũ + `added` − `removed` (kiểm
trong test). Cụ thể (n = số nút):

| Kịch bản | Số nút cây cũ → mới | state runtime cũ → mới | Số nút layout | Widget thêm/xoá/đặt lại |
|---|---|---|---|---|
| `lan_dau` | 0 → n | 0 → n | n | n / 0 / 0 |
| `khong_doi`, `doi_mau`, `doi_chu`, `resize` | n → n | n → n | n | 0 / 0 / 0 |
| `them_1` | n → n + 1 | n → n + 1 | n + 1 | 1 / 0 / 0 |

**Công việc thật không được đếm.** Từ đọc mã (không phải số đo): `reconcile` gọi `resolve_ids` trên toàn cây mới,
quét toàn bộ `order` cũ, và `layout` đi qua toàn cây, nên mọi kịch bản kể cả "không đổi gì" có vẻ tốn công việc tỉ lệ
với toàn bộ n. Bằng chứng đo được duy nhất cho điều này là thời gian (mục 5: các kịch bản cùng bậc thời gian ở mỗi
hình dạng và n), và mục 5 cũng chỉ có một lần chạy cho phần lớn kịch bản. Khi Phase 1-3 thêm bộ đếm thật ở runtime/
layout, các số trên mới có thể được thay bằng số nút đã duyệt/đã tính lại.

**Số nút thực sự đổi kết quả** (`changed_rects`: nút của layout mới có `rect` khác layout cũ, hoặc mới xuất hiện),
là mức tối thiểu mà layout tăng dần phải tính lại về mặt kết quả. Đối chiếu với kích thước cây n (đây là mức tối thiểu về kết quả, không phải số nút mà layout hiện tính lại):

| Hình dạng | n | `khong_doi` / `doi_mau` | `doi_chu` | `them_1` | `resize` | Σ độ sâu id (`id_segments`) |
|---|---|---|---|---|---|---|
| phẳng | 100 | 0 / 0 | 1 | 1 | 1 | 99 |
| phẳng | 1.000 | 0 / 0 | 1 | 1 | 1 | 999 |
| phẳng | 10.000 | 0 / 0 | 1 | 1 | 1 | 9.999 |
| sâu | 100 | 0 / 0 | 13 | 20 | 1 | 1.030 |
| sâu | 1.000 | 0 / 0 | 11 | 20 | 1 | 10.480 |
| sâu | 10.000 | 0 / 0 | 11 | 20 | 1 | 104.980 |
| khung ứng dụng | 100 | 0 / 0 | 6 | 1 | 17 | 403 |
| khung ứng dụng | 1.000 | 0 / 0 | 7 | 1 | 109 | 4.171 |
| khung ứng dụng | 10.000 | 0 / 0 | 7 | 1 | 1.007 | 41.860 |

(Chỉ số này phụ thuộc thuật toán layout và `FixedAdvanceMeasure` nên được in, **không** assert chính xác trong
test; test chỉ khẳng định các cận: 0 cho "không đổi"/"đổi màu", từ 1 đến n cho "đổi chữ", ≥ 1 cho "thêm", và với "resize" rect của nút GỐC phải khác trước/sau — so sánh trực
tiếp rect gốc, không suy ra từ `changed_rects`, vốn đếm cả nút con.)

`Σ độ sâu id` là số đoạn `Segment` được sao chép mỗi lần clone toàn bộ id của cây: O(n · độ sâu), 105k ở cây sâu
10.000 nút so với 10k ở cây phẳng.

### Ước lượng bộ nhớ (KiB, cận dưới ước tính, không phải số đo)

Công thức nằm trong `est_*_bytes` của bench: cây = `size_of::<Element>()` mỗi nút + byte chữ; runtime = bảng băm
`states` + `Vec order`, mỗi nút giữ 2 bản `WidgetId` kèm đuôi `Segment` trên heap; layout = `Vec<LayoutNode>` + bảng
`index` (thêm 1 bản id). Kích thước kiểu trên x86_64: `Element` 160 B, `LayoutNode` 128 B, `WidgetId`/`Segment` 24 B,
`WidgetState` 8 B.

| Hình dạng | n | Cây | Runtime | Layout | Tổng |
|---|---|---|---|---|---|
| phẳng | 100 | 16,3 | 13,1 | 21,3 | 50,7 |
| phẳng | 1.000 | 164,3 | 168,3 | 237,8 | 570,4 |
| phẳng | 10.000 | 1.653,1 | 1.487,1 | 2.246,7 | 5.386,9 |
| sâu | 100 | 16,2 | 56,8 | 64,9 | 137,8 |
| sâu | 1.000 | 164,2 | 612,7 | 682,2 | 1.459,1 |
| sâu | 10.000 | 1.652,9 | 5.939,3 | 6.698,9 | 14.291,2 |
| khung ứng dụng | 100 | 16,2 | 27,4 | 35,5 | 79,1 |
| khung ứng dụng | 1.000 | 162,9 | 317,0 | 386,5 | 866,4 |
| khung ứng dụng | 10.000 | 1.638,0 | 2.980,6 | 3.740,2 | 8.358,8 |

Trong lúc `rebuild` có tới hai bản runtime cùng tồn tại (bản cũ và bản sao), cộng cây và layout cũ lẫn mới, nên
đỉnh bộ nhớ lớn hơn tổng trên khoảng gấp đôi (chưa đo). Cây sâu 10.000 nút ở mức ~14 MiB mỗi trạng thái, phần lớn là
id đường dẫn lặp lại (runtime và layout mỗi bên giữ hai bản id cho mỗi nút).

## 5. Thời gian (µs, lần 1, p50 / p95 / p99 trên các lần lặp sau khởi động)

Số lần lặp sau khởi động: n = 100: 400 (khởi động 50); n = 1.000: 150 (20); n = 10.000: 40 (5). Với 40 mẫu, p99
chính là mẫu lớn nhất. Đọc kèm mục 1 về độ dao động.

### Từng pha, kịch bản `khong_doi` (p50)

| Hình dạng | n | view | clone | reconcile | layout | replace | tổng p50 / p95 / p99 |
|---|---|---|---|---|---|---|---|
| phẳng | 100 | 14,0 | 11,2 | 31,8 | 62,9 | 11,8 | 133,4 / 164,2 / 182,0 |
| phẳng | 1.000 | 96,6 | 125,6 | 365,2 | 670,2 | 200,5 | 1.461,8 / 1.476,2 / 1.503,0 |
| phẳng | 10.000 | 1.100,2 | 1.217,3 | 5.104,9 | 7.279,4 | 2.813,2 | 17.894,0 / 29.919,0 / 32.263,5 |
| sâu | 100 | 36,4 | 33,7 | 185,6 | 187,8 | 45,2 | 490,0 / 508,5 / 516,6 |
| sâu | 1.000 | 299,3 | 524,4 | 1.969,4 | 1.969,4 | 857,8 | 5.627,3 / 5.814,2 / 5.911,1 |
| sâu | 10.000 | 3.836,3 | 5.687,9 | 22.195,1 | 20.241,1 | 8.016,4 | 59.828,0 / 63.628,4 / 64.503,9 |
| khung ứng dụng | 100 | 36,9 | 23,5 | 107,0 | 155,6 | 30,5 | 353,8 / 393,3 / 404,8 |
| khung ứng dụng | 1.000 | 228,7 | 249,7 | 881,3 | 1.461,4 | 537,8 | 2.991,0 / 4.086,7 / 4.896,2 |
| khung ứng dụng | 10.000 | 1.313,1 | 1.895,6 | 7.309,5 | 8.378,9 | 3.920,3 | 22.805,5 / 23.261,8 / 23.836,0 |

### Tổng p50 theo kịch bản

| Hình dạng | n | `lan_dau` | `khong_doi` | `doi_mau` | `doi_chu` | `them_1` | `resize` |
|---|---|---|---|---|---|---|---|
| phẳng | 100 | 119,3 | 133,4 | 129,0 | 129,7 | 131,3 | 129,1 |
| phẳng | 1.000 | 1.480,4 | 1.461,8 | 1.333,6 | 1.244,3 | 1.314,7 | 1.466,1 |
| phẳng | 10.000 | 17.207,0 | 17.894,0 | 28.990,9 | 29.375,7 | 29.324,4 | 29.362,2 |
| sâu | 100 | 474,8 | 490,0 | 505,3 | 510,6 | 509,3 | 506,2 |
| sâu | 1.000 | 4.418,2 | 5.627,3 | 5.531,5 | 5.629,8 | 5.597,3 | 5.807,7 |
| sâu | 10.000 | 53.086,3 | 59.828,0 | 37.391,9 | 36.360,2 | 62.805,0 | 69.703,9 |
| khung ứng dụng | 100 | 341,3 | 353,8 | 370,1 | 370,8 | 378,5 | 378,9 |
| khung ứng dụng | 1.000 | 2.803,8 | 2.991,0 | 3.850,9 | 3.445,2 | 3.591,5 | 2.005,4 |
| khung ứng dụng | 10.000 | 17.692,2 | 22.805,5 | 22.583,2 | 22.910,5 | 23.257,9 | 23.657,2 |

Sáu kịch bản có cùng bậc độ lớn ở mỗi (hình dạng, n) (lần 1: max/min của p50 tổng từ 1,1x đến 1,9x), và không kịch bản
nào rẻ hơn rõ rệt so với dựng lại toàn bộ. Mỗi kịch bản có đủ ba lần chạy (mục 1), nhưng nhiễu giữa các lần (1,0x đến
4,3x) cùng cỡ với chênh lệch giữa các kịch bản trong một hàng, nên chênh lệch trong một hàng **không** quy được cho kịch
bản; muốn kết luận về khác biệt giữa kịch bản cần máy không tải hoặc nhiều lần chạy hơn. Đó là con số cần kéo xuống ở
Phase 1-3.

## 6. Nhận xét từ số đo (chỉ những gì dữ liệu cho thấy)

Cách tính: mọi tỷ lệ dưới đây là tỷ số giữa **p50 của từng pha** và **p50 tổng** của kịch bản `khong_doi` trong cùng
một lần chạy. Bench chỉ in phân vị, không in tỷ trọng từng mẫu, nên đây là tỷ lệ xấp xỉ (p50 của tổng không bằng tổng
các p50; trong 27 hàng, tổng p50 của năm pha bằng 0,98 đến 1,12 lần p50 tổng). Mỗi dải bên dưới gộp 27 hàng = 3
hình dạng x 3 cỡ x 3 lần chạy.

1. **Xu hướng theo n, trong ba cỡ đã đo (100, 1.000, 10.000).** Khi n tăng 100 lần, p50 tổng của `khong_doi` tăng từ
   64x đến 245x tuỳ hình dạng và lần chạy (ví dụ lần 1: phẳng 134x, sâu 122x, khung ứng dụng 64x). Chia cho n, chi phí
   mỗi nút (lần 1) là phẳng 1,3 → 1,5 → 1,8 µs, sâu 4,9 → 5,6 → 6,0 µs, khung ứng dụng 3,5 → 3,0 → 2,3 µs; qua cả ba
   lần chạy dải là phẳng 1,3 đến 3,0, sâu 2,8 đến 6,0, khung ứng dụng 2,3 đến 9,3 µs. Chỉ có ba cỡ, một nhiễu 1,3x đến
   4,1x giữa các lần và cây không đổi cấu trúc theo n một cách thuần túy (cây sâu giữ 20 tầng nhưng số lá mỗi tầng tăng
   theo n), nên dữ liệu **không** đủ để khẳng định tuyến tính hay siêu tuyến tính: chỉ nói được rằng chi phí tăng gần
   tỉ lệ với n trong khoảng đã đo. Theo từng pha, `layout` phẳng tăng ~10,7x rồi ~10,9x qua hai bước nhân 10 của n (lần
   1), cũng chỉ là một điểm quan sát.
2. **Hình dạng cây khác nhau về chi phí mỗi nút.** Ở lần 1 và lần 3, cây phẳng có chi phí mỗi nút thấp nhất ở cả ba cỡ;
   thứ tự giữa cây sâu và cây khung ứng dụng đổi giữa các lần chạy, và lần 2 không giữ thứ tự đó ở n = 100. Số đoạn id
   mỗi nút (`id_segments` / n, đo xác định) là ~1,0 (phẳng), ~4,2 (khung ứng dụng), ~10,5 (sâu). **Giả thuyết** (chưa
   được kiểm bằng thực nghiệm cô lập): chi phí sao chép/băm `WidgetId` mang cả đường dẫn góp phần vào chênh lệch đó;
   bench không đếm cấp phát hay profile nên chưa tách được nguyên nhân khỏi các khác biệt khác của ba hình dạng (số
   loại widget, bố cục).
3. **`reconcile` + `layout` chiếm 67% đến 78% p50 tổng** (27 hàng, cách tính ở trên). Ở cây sâu 10.000 nút `reconcile`
   lớn hơn `layout` trong cả ba lần chạy (lần 1: 22,2 ms so với 20,2 ms); ở cây phẳng và khung ứng dụng 10.000 nút
   `layout` lớn hơn `reconcile` trong cả ba lần.
4. **Giao dịch (`clone` + `replace`) chiếm 15% đến 26% p50 tổng** của `khong_doi` (27 hàng): ví dụ lần 1, khung ứng
   dụng 10.000 nút, `clone` 1,9 ms + `replace` 3,9 ms trên p50 tổng 22,8 ms.
5. **Ở 10.000 widget, p50 tổng của dựng lại cả khung vượt ngân sách 16,67 ms của 60 FPS ở cả 9 tổ hợp (3 hình dạng x
   3 lần chạy)**: phẳng 17,9 / 29,6 / 16,7 ms (lần 3 chỉ vượt 0,02 ms, trong nhiễu), sâu 59,8 / 34,7 / 34,4 ms, khung
   ứng dụng 22,8 / 42,3 / 92,5 ms. Con số này CHƯA gồm đo chữ thật (shaping), `paint` và phần GPU.
6. **Phần kết quả thực sự đổi rất nhỏ** so với kích thước cây: ở 10.000 nút `doi_chu` đổi 1 đến 11 rect, `them_1`
   1 đến 20 rect, `resize` 1 đến 1.007 rect (ở cây sâu 100 nút `doi_chu` đổi tới 13 rect), trong khi cây có 10.000
   nút và (theo đọc mã, mục 4) pipeline đi qua toàn cây. Đó là dư địa của Phase 1-3.

## 7. Giới hạn đã biết

- **Chưa đo `paint`.** `paint()` (U4, PR #19) đã vào `main` nhưng bench này chưa có pha paint, nên số ở đây không
  gồm paint. Chỗ thêm pha paint: hằng `PAINT_SLOT` và comment `PAINT_SLOT` trong
  `rebuild` của `tests/bench_tree.rs` (thêm trường `paint` vào `Times`, một mục vào `PHASES`, bấm giờ
  `paint(&tree, &layout, &runtime, &PaintInput::new(&theme, scale))` sau pha `layout`). `UiApp` paint ở mọi khung kể cả khi
  không `dirty`, nên cần thêm kịch bản "chỉ paint".
- **Không đo được số lần cấp phát.** Đếm cấp phát cần bộ cấp phát toàn cục tự viết (`unsafe impl GlobalAlloc`), mà
  workspace đặt `unsafe_code = "forbid"` và WP này không được đổi cấu hình. Thay vào đó in `id_segments` (số đoạn
  id bị sao chép) và ước lượng bộ nhớ. Đề xuất: đếm cấp phát để R0-MEM (engine) hoặc một crate dev riêng được phép
  `unsafe`.
- **Đo chữ giả.** `FixedAdvanceMeasure` (mỗi ký tự rộng cố định, không font, không shaping). Chi phí đo chữ thật nằm ở
  R0-PROFILE của engine; số ở đây là cận dưới của layout.
- **Trình mô phỏng `UiApp`, không phải `UiApp` thật.** `UiApp` đã vào `main`; bench vẫn tự lặp lại các bước của
  `UiApp::rebuild`. Nên thay `rebuild` của bench bằng gọi thẳng `UiApp` qua `FakeHost` để chắc không lệch.
- **Mô hình chỉ có 7 loại widget** (nhãn, nút, panel, row, column, stack, scroll view) và không có `key`: id đều theo
  vị trí. Cây có `key` sẽ khác về chi phí băm id (chưa đo).
- **p99 trên mẫu nhỏ** (40 mẫu ở n = 10.000) bằng giá trị lớn nhất; số mẫu được in ở cột cuối của dòng `RESULT`.
- **Số thời gian một máy, ba lần chạy, máy bận** (mục 1). Không dùng để so sánh tuyệt đối giữa các máy.
- `docs/CODEMAP.md` (được nhắc trong yêu cầu) chưa tồn tại trên nhánh này nên không đọc được; bench dựa trên mã
  `runtime.rs`, `layouts.rs`, `components.rs` trực tiếp.

## 8. Thay đổi mã ngoài bench

Không có. Diff của nhánh so với `main` chỉ gồm `crates/macon-ui/tests/bench_tree.rs` và tài liệu này.
`UiRuntime` và `Entry` đã có `#[derive(Clone)]` ở `main` (commit `7d24a38`, "Reconcile on a runtime copy so a failed
rebuild keeps state and capture", cho `UiApp::rebuild`). Commit `a2e415a` trên nhánh này (nhánh tách từ `main` khi `main` chưa có
derive đó) thêm đúng thay đổi ấy; sau khi merge `main` hai bên trùng nhau nên nó không còn trong diff so với `main`.
