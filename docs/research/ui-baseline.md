# Baseline hiệu năng UI trước khi tối ưu (R0-BENCH, phần 1)

Ngày đo: 2026-12-13. Nhánh `feat/r0-bench` (từ `main` có U-SKEL, U-TOKENS, U3 layout). Nguồn yêu cầu: kế hoạch
render tăng dần (`MACON-INCREMENTAL-RENDERING.md`, Phase 0, mục 6 và 9).

Mục tiêu: có con số đo được cho đường ống `view → reconcile → layout` của macon-ui TRƯỚC mọi tối ưu, để Phase 1-3
(retained tree, dirty flags, layout tăng dần) chứng minh được mình có cải thiện. Tài liệu này **không** đánh giá
bằng FPS.

## 1. Máy đo và độ tin cậy của số thời gian

| Mục | Giá trị |
|---|---|
| Máy | `home1` (máy build dùng chung, qua `remote-check.sh`) |
| CPU | Intel Xeon E5-2660 v4 @ 2,00 GHz, 28 luồng |
| OS / rustc | Linux 5.15.0-204-generic, rustc 1.96.0, `--release` |
| Tải máy lúc đo | load average 10 đến 26 trên 28 luồng (máy đang bận việc khác) |

**Số thời gian dao động mạnh vì máy dùng chung.** Ba lần chạy liên tiếp (cùng mã, cùng lệnh), p50 tổng của kịch
bản "không đổi gì" (µs):

| Hình dạng | n | Lần 1 | Lần 2 | Lần 3 |
|---|---|---|---|---|
| phẳng | 100 | 151,5 | 152,0 | 280,0 |
| phẳng | 1.000 | 1.314,5 | 1.455,2 | 2.673,1 |
| phẳng | 10.000 | 12.201,9 | 16.098,8 | 61.125,6 |
| sâu | 100 | 272,3 | 240,4 | 516,5 |
| sâu | 1.000 | 3.039,6 | 3.148,1 | 5.906,4 |
| sâu | 10.000 | 36.342,5 | 44.972,4 | 69.909,1 |
| khung ứng dụng | 100 | 205,0 | 372,6 | 377,5 |
| khung ứng dụng | 1.000 | 2.061,7 | 3.802,6 | 4.037,9 |
| khung ứng dụng | 10.000 | 21.026,0 | 40.341,7 | 41.110,3 |

Các bảng thời gian ở mục 5 lấy từ **lần 1** (lần có số nhỏ nhất, gần nhất với máy rảnh). Hãy đọc chúng như
**cận dưới ước chừng, sai lệch cỡ 1,1x đến 5x** tuỳ độ bận của máy, không phải số chính xác. Muốn số sạch hơn: chạy
lại trên máy không tải (máy dev có RTX 5060 theo mục 9.4 của kế hoạch). **Chỉ số xác định (mục 4) không dao động**
và là thứ nên dùng làm cổng.

## 2. Tái lập

Từ gốc worktree (đã có `crates/macon-ui/tests/bench_tree.rs`):

```
# bench thời gian (in ra; KHÔNG assert thời gian), ~1 đến 2 phút
cargo test --release -p macon-ui --test bench_tree -- --ignored --nocapture

# cổng xác định (chạy trong cargo test --workspace thường)
cargo test -p macon-ui --test bench_tree
```

Trên máy `home1` qua script chung (một dòng, lệnh không chứa dấu nháy đơn):

```
bash /d/maconsw/pm/tools/remote-check.sh /d/maconsw/wt/ui-r0-bench r0bench "cargo test --release --locked -p macon-ui --test bench_tree -- --ignored --nocapture"
```

Đầu ra có các dòng: `ENV` (máy, kích thước kiểu), `RESULT` (hình dạng, n, kịch bản, pha, p50/p95/p99 µs, số mẫu),
`METRICS` (chỉ số xác định của kịch bản).

## 3. Cái gì được đo

### Đường ống

`rebuild` trong bench lặp lại đúng thứ tự `UiApp::rebuild` ở nhánh `feat/u5-uiapp` (commit `4266b63`, chưa vào
`main`): `Ui::view` → `UiRuntime::clone` → `reconcile` trên bản sao → `layout` → thay trạng thái cũ (giải phóng cây,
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

Mọi kịch bản bắt đầu từ trạng thái nền đã dựng xong (không bấm giờ), rồi dựng lại một lần (bấm giờ).

| Tên | Ý nghĩa |
|---|---|
| `lan_dau` | khung đầu tiên: dựng từ runtime rỗng (không có clone/thay đáng kể) |
| `khong_doi` | mô hình y nguyên, dựng lại |
| `doi_mau` | đổi "màu" của một nút trong mô hình. **`Element` chưa có thuộc tính màu** (màu nằm ở theme/style, áp lúc paint) nên cây mô tả giữ nguyên (test khẳng định `tree_equal`); chi phí đo được là chi phí dựng lại vì trạng thái app đổi |
| `doi_chu` | nhãn thứ n/4 (giữa cây) đổi thành chuỗi dài khoảng 80 ký tự (từ khoảng 8), làm đổi kích thước |
| `them_1` | thêm 1 nhãn vào cuối một vùng chứa (phẳng: gốc; sâu: tầng trong cùng; khung: vùng chính) |
| `resize` | cửa sổ 1280x800 → 1024x700, hệ số tỉ lệ 1,0, cây không đổi |

## 4. Chỉ số xác định (không phụ thuộc máy)

Các chỉ số này được kiểm bằng test thường (`bench_tree`, 5 test) nên đã là cổng CI.

**Hằng số ở mọi kịch bản:** số nút `reconcile` duyệt = số nút cây mới (`reconcile_visited`); số mục `order` cũ nó
quét = số nút cây cũ; số nút `layout` tính = số nút cây mới. Nghĩa là **mọi kịch bản, kể cả "không đổi gì", tốn
công việc tỉ lệ với TOÀN BỘ n**, đây là baseline cho các WP tăng dần. Cụ thể (n = số nút):

| Kịch bản | Số nút reconcile duyệt | Số nút layout | Widget thêm/xoá/đặt lại |
|---|---|---|---|
| `lan_dau` | n | n | n / 0 / 0 |
| `khong_doi`, `doi_mau`, `doi_chu`, `resize` | n | n | 0 / 0 / 0 |
| `them_1` | n + 1 | n + 1 | 1 / 0 / 0 |

**Số nút thực sự đổi kết quả** (`changed_rects`: nút của layout mới có `rect` khác layout cũ, hoặc mới xuất hiện),
là mức tối thiểu mà layout tăng dần phải tính lại về mặt kết quả. Đối chiếu với công việc hiện tại là n:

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
test; test chỉ khẳng định các cận: 0 cho "không đổi"/"đổi màu", từ 1 đến n cho "đổi chữ", ≥ 1 cho "thêm" và "resize".)

`Σ độ sâu id` là số đoạn `Segment` được sao chép mỗi lần clone toàn bộ id của cây: O(n · độ sâu), 105k ở cây sâu
10.000 nút so với 10k ở cây phẳng.

### Ước lượng bộ nhớ (KiB, cận dưới ước tính, không phải số đo)

Công thức nằm trong `est_*_bytes` của bench: cây = `size_of::<Element>()` mỗi nút + byte chữ; runtime = bảng băm
`states` + `Vec order`, mỗi nút giữ 2 bản `WidgetId` kèm đuôi `Segment` trên heap; layout = `Vec<LayoutNode>` + bảng
`index` (thêm 1 bản id). Kích thước kiểu trên x86_64: `Element` 144 B, `LayoutNode` 128 B, `WidgetId`/`Segment` 24 B,
`WidgetState` 8 B.

| Hình dạng | n | Cây | Runtime | Layout | Tổng |
|---|---|---|---|---|---|
| phẳng | 100 | 14,8 | 13,1 | 21,3 | 49,1 |
| phẳng | 1.000 | 148,7 | 168,3 | 237,8 | 554,8 |
| phẳng | 10.000 | 1.496,8 | 1.487,1 | 2.246,7 | 5.230,6 |
| sâu | 100 | 14,6 | 56,8 | 64,9 | 136,3 |
| sâu | 1.000 | 148,5 | 612,7 | 682,2 | 1.443,5 |
| sâu | 10.000 | 1.496,7 | 5.939,3 | 6.698,9 | 14.134,9 |
| khung ứng dụng | 100 | 14,6 | 27,4 | 35,5 | 77,5 |
| khung ứng dụng | 1.000 | 147,3 | 317,0 | 386,5 | 850,8 |
| khung ứng dụng | 10.000 | 1.481,8 | 2.980,6 | 3.740,2 | 8.202,5 |

Trong lúc `rebuild` có tới hai bản runtime cùng tồn tại (bản cũ và bản sao), cộng cây và layout cũ lẫn mới, nên
đỉnh bộ nhớ lớn hơn tổng trên khoảng gấp đôi (chưa đo). Cây sâu 10.000 nút ở mức ~14 MiB mỗi trạng thái, phần lớn là
id đường dẫn lặp lại (runtime và layout mỗi bên giữ hai bản id cho mỗi nút).

## 5. Thời gian (µs, lần 1, p50 / p95 / p99 trên các lần lặp sau khởi động)

Số lần lặp sau khởi động: n = 100: 400 (khởi động 50); n = 1.000: 150 (20); n = 10.000: 40 (5). Với 40 mẫu, p99
chính là mẫu lớn nhất. Đọc kèm mục 1 về độ dao động.

### Từng pha, kịch bản `khong_doi` (p50)

| Hình dạng | n | view | clone | reconcile | layout | replace | tổng p50 / p95 / p99 |
|---|---|---|---|---|---|---|---|
| phẳng | 100 | 18,5 | 13,1 | 36,2 | 70,5 | 13,3 | 151,5 / 266,5 / 282,4 |
| phẳng | 1.000 | 97,9 | 104,8 | 311,1 | 584,8 | 172,4 | 1.314,5 / 1.537,8 / 2.281,9 |
| phẳng | 10.000 | 843,1 | 932,6 | 3.380,1 | 5.431,1 | 1.628,1 | 12.201,9 / 14.853,9 / 15.215,9 |
| sâu | 100 | 19,3 | 20,0 | 104,5 | 100,4 | 27,1 | 272,3 / 307,3 / 315,0 |
| sâu | 1.000 | 180,2 | 306,7 | 1.113,7 | 1.096,5 | 343,8 | 3.039,6 / 3.110,1 / 3.154,6 |
| sâu | 10.000 | 2.500,8 | 3.726,8 | 13.312,3 | 11.568,6 | 5.174,6 | 36.342,5 / 40.358,4 / 47.171,3 |
| khung ứng dụng | 100 | 22,4 | 14,1 | 62,4 | 88,4 | 17,7 | 205,0 / 385,0 / 390,2 |
| khung ứng dụng | 1.000 | 149,3 | 170,0 | 607,6 | 817,0 | 311,3 | 2.061,7 / 2.156,6 / 2.454,5 |
| khung ứng dụng | 10.000 | 1.156,6 | 1.487,2 | 7.060,0 | 8.130,5 | 3.260,2 | 21.026,0 / 21.907,4 / 23.993,5 |

### Tổng p50 theo kịch bản

| Hình dạng | n | `lan_dau` | `khong_doi` | `doi_mau` | `doi_chu` | `them_1` | `resize` |
|---|---|---|---|---|---|---|---|
| phẳng | 100 | 139,6 | 151,5 | 150,2 | 151,9 | 151,5 | 158,4 |
| phẳng | 1.000 | 1.468,7 | 1.314,5 | 1.282,0 | 1.187,0 | 1.395,1 | 1.101,5 |
| phẳng | 10.000 | 12.529,4 | 12.201,9 | 12.152,2 | 12.427,6 | 12.957,5 | 14.283,8 |
| sâu | 100 | 272,9 | 272,3 | 263,2 | 257,1 | 289,5 | 284,4 |
| sâu | 1.000 | 2.560,4 | 3.039,6 | 3.055,8 | 3.045,4 | 3.043,7 | 3.077,4 |
| sâu | 10.000 | 30.254,1 | 36.342,5 | 39.362,9 | 36.587,9 | 36.352,3 | 36.446,0 |
| khung ứng dụng | 100 | 200,3 | 205,0 | 205,2 | 205,8 | 207,8 | 204,7 |
| khung ứng dụng | 1.000 | 1.777,5 | 2.061,7 | 2.054,8 | 2.038,5 | 2.062,6 | 2.039,1 |
| khung ứng dụng | 10.000 | 17.900,0 | 21.026,0 | 17.736,1 | 19.807,0 | 17.154,6 | 20.268,0 |

Tất cả 5 kịch bản (và dựng lần đầu) có cùng bậc thời gian ở mỗi (hình dạng, n): đúng như dự kiến, hiện không kịch
bản nào rẻ hơn dựng lại toàn bộ. Chênh lệch trong một hàng chủ yếu là nhiễu của máy (mục 1), không phải khác biệt của
kịch bản. Đó là con số cần kéo xuống ở Phase 1-3.

## 6. Nhận xét từ số đo (chỉ những gì dữ liệu cho thấy)

1. **Chi phí tuyến tính theo n với hệ số phụ thuộc độ sâu.** Cây phẳng ~1,2 µs mỗi nút; cây khung ứng dụng ~2,1 µs;
   cây sâu (độ sâu 20) ~3,6 µs mỗi nút (lần 1, máy bận). Chênh lệch đến từ `reconcile` (và `clone`, `replace`) vì mỗi
   `WidgetId` mang cả đường dẫn: số đoạn id gấp ~10 lần ở cây sâu.
2. **`reconcile` + `layout` chiếm 68 đến 75% tổng.** Ở cây sâu 10.000 nút riêng `reconcile` (13,3 ms) lớn hơn
   `layout` (11,6 ms).
3. **Giao dịch (clone + thay trạng thái) chiếm 17 đến 25% tổng ở trạng thái ổn định** (`khong_doi`): ví dụ khung
   ứng dụng 10.000 nút, `clone` 1,5 ms + `replace` 3,3 ms trên tổng 21,0 ms.
4. **Ở 10.000 widget, dựng lại cả khung vượt ngân sách 16,67 ms của 60 FPS** ở cây sâu (36 ms) và khung ứng dụng
   (21 ms) ngay ở lần 1; cây phẳng 12,2 ms ở lần 1, 16,1 ms ở lần 2 (sát ngưỡng) và 61 ms ở lần 3 (máy bận hơn).
   Con số này CHƯA gồm đo chữ thật (shaping), `paint` và phần GPU.
5. **Phần "việc thật sự cần làm" rất nhỏ** so với việc đang làm: `doi_chu` đổi 1 đến 13 rect, `them_1` 1 đến 20 rect,
   `resize` 1 đến 1.007 rect trên 10.000 nút, trong khi pipeline luôn duyệt 10.000 nút. Đó là dư địa của Phase 1-3.

## 7. Giới hạn đã biết

- **Chưa đo `paint`.** `paint()` hiện chỉ là bản giữ chỗ (vẽ một hình chữ nhật nền); U4 (PR #19) chưa vào `main`.
  Đo hàm giữ chỗ là vô nghĩa nên bỏ qua. Chỗ thêm khi U4 merge: hằng `PAINT_SLOT` và comment `PAINT_SLOT` trong
  `rebuild` của `tests/bench_tree.rs` (thêm trường `paint` vào `Times`, một mục vào `PHASES`, bấm giờ
  `paint(&tree, &layout, &runtime, &PaintInput::new(&theme, scale))` sau pha `layout`). `UiApp` paint ở mọi khung kể cả khi
  không `dirty`, nên cần thêm kịch bản "chỉ paint".
- **Không đo được số lần cấp phát.** Đếm cấp phát cần bộ cấp phát toàn cục tự viết (`unsafe impl GlobalAlloc`), mà
  workspace đặt `unsafe_code = "forbid"` và WP này không được đổi cấu hình. Thay vào đó in `id_segments` (số đoạn
  id bị sao chép) và ước lượng bộ nhớ. Đề xuất: đếm cấp phát để R0-MEM (engine) hoặc một crate dev riêng được phép
  `unsafe`.
- **Đo chữ giả.** `FixedAdvanceMeasure` (mỗi ký tự rộng cố định, không font, không shaping). Chi phí đo chữ thật nằm ở
  R0-PROFILE của engine; số ở đây là cận dưới của layout.
- **Trình mô phỏng `UiApp`, không phải `UiApp` thật.** `UiApp` còn ở nhánh `feat/u5-uiapp`. Khi nó vào `main` nên
  thay `rebuild` của bench bằng gọi thẳng `UiApp` qua `FakeHost` để chắc không lệch.
- **Mô hình chỉ có 7 loại widget** (nhãn, nút, panel, row, column, stack, scroll view) và không có `key`: id đều theo
  vị trí. Cây có `key` sẽ khác về chi phí băm id (chưa đo).
- **p99 trên mẫu nhỏ** (40 mẫu ở n = 10.000) bằng giá trị lớn nhất; số mẫu được in ở cột cuối của dòng `RESULT`.
- **Số thời gian một máy, ba lần chạy, máy bận** (mục 1). Không dùng để so sánh tuyệt đối giữa các máy.
- `docs/CODEMAP.md` (được nhắc trong yêu cầu) chưa tồn tại trên nhánh này nên không đọc được; bench dựa trên mã
  `runtime.rs`, `layouts.rs`, `components.rs` trực tiếp.

## 8. Thay đổi mã ngoài bench

`UiRuntime` (và `Entry` nội bộ) được thêm `#[derive(Clone)]`, giống hệt thay đổi của `UiApp` ở nhánh
`feat/u5-uiapp` (cần để `UiApp::rebuild` reconcile trên bản sao). Thêm thuần cộng, không đổi hành vi; hai nhánh cùng
sửa cùng dòng nên merge không xung đột.
