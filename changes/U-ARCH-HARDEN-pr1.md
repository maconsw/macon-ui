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
  `paint_and_state_lookup_bench`; ở `scroll` hoặc `rebuild_labels` với `bench_list_frames`. Cờ chỉ so một bản với chính nó:
  bộ lọc giữ được mức tăng đồng đều giữa hai lần chạy, nhưng có thể loại một vòng mà mức tăng chỉ xuất hiện ở một lần chạy (A1/A2 =
  100/100, B1/B2 = 100/108: chênh +4 %, vòng bị loại vì B1 và B2 chênh 8 %). Số chưa lọc có để đối chiếu. **Sạch** = không nhiễm gì.
  (Câu này được chỉnh lời sau review, sau khi đã có số; quy tắc và ngưỡng không đổi.)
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

## Kết quả (2026-12-16)

**Tóm tắt.** PR 1 là chuyển mã cơ học: kiểu và hàm sang module lá, đường dẫn công khai giữ nguyên. Bằng chứng chính là phần
tất định (mã máy của hai bench giống hệt, cấp phát và cỡ kiểu giống hệt), API không đổi và gate. Phần đo thời gian **không kết
luận được**: cả 13 tình huống là "chưa đủ dữ liệu để kết luận". Không tình huống nào được tuyên bố "đạt".

### Phần đo thời gian: dừng sớm, chưa đủ dữ liệu

PM dừng phần đo lúc 12:55 (giờ máy dev) sau khoảng 10 giờ đo, vì home1 liên tục có việc khác. Lúc đó lượt 1 mới có 3 phần hợp
lệ, nên chưa tới điều kiện kết thúc một lượt đã đăng ký (24 vòng sạch hoặc 6 phần hợp lệ), và lượt 2 chưa bắt đầu. Quyết định
dừng không dựa vào số B / A: theo nhật ký của lượt làm việc trước, tới lúc đó chưa ai tính chúng. Không đo thêm, không nới ngưỡng, không đổi quy tắc.

| Phần | Bắt đầu đo (UTC) | Vòng đủ | `phan` trong `runs.csv` | Trạng thái |
|---|---|---:|---|---|
| `l1p0` | 15/12 19:58 | 0 | (không có) | bị loại: chờ tải quá 30 phút (tải 2,39), dở vòng 0 sau A1 |
| `l1p1` | 15/12 21:04 | 8 | 0 | hợp lệ |
| `l1p2` | 15/12 22:19 | 10 | 1 | hợp lệ |
| `l1p3` | 15/12 23:56 | 7 | 2, `bi_loai` = 1 | bị loại: chờ tải quá 30 phút (tải 1,48), dở vòng 7 sau A1 B1 B2 |
| `l1p4` | 16/12 01:47 | 5 | 3 | hợp lệ |
| `l1p5` | 16/12 03:23 | 4 | 4, `bi_loai` = 1 | bị loại: chờ tải quá 30 phút (tải 1,86), dở vòng 4 sau A1 |
| `l1p6` | (chưa đo) | 0 | (không có) | bị loại: chờ tải quá 30 phút trước vòng 0 (tải 6,34) |
| `l1p7` | (chưa đo) | 0 | (không có) | PM dừng khi đang chờ tải trước vòng 0 |

Không log nào mất. Mọi vòng đủ bốn lần chạy (34) có trong `runs.csv`; năm lần chạy của ba vòng dở không tạo được giá trị B / A.

Trước khi tính B / A lần đầu, `parse.py` được sửa cho đúng quy tắc (`52650e4`): bản cũ in "đạt" chỉ theo trung vị, không xét số
vòng sạch và phân giải, và không đọc được phần bị loại.

Sau review, `parse.py` so ngưỡng và làm tròn trên số hữu tỉ của đúng chuỗi thập phân trong CSV, và từ chối tải hay thời lượng không
hợp lệ. Dựng lại từ cùng `runs.csv`: số vòng sạch, cờ nhiễm, mọi hiệu phần trăm và cả 13 kết luận **không đổi**. 20 dòng của
`tables.md` đổi 0,001 ms ở cột A / B p50, chỗ giá trị nằm đúng giữa hai số làm tròn; hai dòng ở bảng dưới (`Flat rebuild_same`,
`Keyed state_lookup`) theo đó.

| Lượt 1, phần hợp lệ | Vòng | Nhiễm tải | Nhiễm chế độ | Sạch | Cần |
|---|---:|---:|---:|---:|---:|
| `rebuild_frame_bench` | 23 | 7 | 13 | 9 | 24 |
| `paint_and_state_lookup_bench` | 23 | 7 | 19 | 4 | 24 |
| `bench_list_frames` | 23 | 7 | 10 | 13 | 24 |

Lượt 2: 0 vòng. Số mô tả của lượt 1 (B so A, %; đủ bảng ở `U-ARCH-HARDEN-pr1/tables.md`):

| Tình huống | Sạch | A / B p50 (ms) | p50 | khoảng ≥ 95 % | IQR | p95 | cùng bản: trung vị / lớn nhất | p50, chỉ bỏ nhiễm tải | p50, mọi vòng hợp lệ | p50, thêm phần bị loại |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Flat rebuild_same | 9 | 16,448 / 16,544 | +0,45 | +0,23 … +0,79 | 0,45 | +0,31 | 0,26 / 2,21 | +0,32 | +0,38 | +0,49 |
| Flat rebuild_churn | 9 | 17,114 / 17,139 | +0,15 | −1,51 … +1,41 | 2,30 | +0,74 | 0,76 / 3,60 | +0,10 | +0,21 | +0,26 |
| Flat paint | 9 | 3,368 / 3,395 | +0,62 | −1,16 … +2,82 | 3,65 | +0,93 | 3,30 / 5,30 | +0,59 | +0,47 | +0,63 |
| Keyed rebuild_same | 9 | 23,648 / 23,648 | −0,06 | −0,25 … +0,10 | 0,31 | −2,26 | 0,23 / 0,51 | −0,10 | −0,05 | −0,06 |
| Keyed rebuild_churn | 9 | 23,794 / 23,770 | −0,09 | −0,25 … +0,11 | 0,32 | +1,32 | 0,19 / 0,90 | −0,03 | −0,07 | −0,09 |
| Keyed paint | 9 | 2,450 / 2,492 | +3,12 | +1,16 … +4,00 | 2,60 | +12,57 | 4,77 / 5,74 | +1,51 | +1,51 | +1,33 |
| Flat paint_fn | 4 | 3,148 / 3,184 | +1,16 | (quá ít vòng) | 0,44 | +2,97 | 0,08 / 0,25 | +0,85 | +0,81 | +0,50 |
| Flat state_lookup | 4 | 0,716 / 0,616 | −13,96 | (quá ít vòng) | 0,33 | −13,20 | 0,37 / 1,26 | −13,85 | −13,96 | −13,85 |
| Keyed paint_fn | 4 | 2,129 / 2,159 | +1,31 | (quá ít vòng) | 0,28 | +3,66 | 0,16 / 0,80 | +1,29 | +1,24 | +1,16 |
| Keyed state_lookup | 4 | 0,950 / 0,924 | −2,71 | (quá ít vòng) | 0,40 | +0,00 | 0,21 / 0,53 | −2,71 | −2,74 | −2,79 |
| list unchanged | 13 | 3,100 / 3,101 | +0,18 | −0,16 … +0,40 | 0,52 | +0,56 | 0,25 / 6,85 | +0,20 | +0,05 | +0,05 |
| list scroll | 13 | 67,842 / 67,831 | +0,23 | −0,56 … +0,63 | 1,06 | +0,18 | 0,59 / 1,82 | +0,24 | +0,22 | −0,32 |
| list rebuild_labels | 13 | 80,344 / 80,758 | +0,49 | −0,52 … +0,92 | 1,28 | +0,05 | 0,55 / 1,50 | +0,81 | +0,49 | +0,03 |

- **Kết luận cho cả 13 tình huống: chưa đủ dữ liệu để kết luận.** Phân giải 2 % theo định nghĩa đã đăng ký (cả hai lượt): không,
  vì không có lượt 2. Trong riêng lượt 1, `Flat paint` và bốn tình huống của `paint_and_state_lookup_bench` cũng không đạt; tám
  tình huống còn lại có khoảng nằm trong ±2 điểm quanh trung vị.
- **`Keyed paint` đáng chú ý**: trung vị +3,12 % nằm trên ngưỡng +2 %, khoảng +1,16 … +4,00 chứa ngưỡng, p95 +12,57 %. Đây chưa
  phải "vượt ngưỡng" theo quy tắc (9 / 24 vòng, một lượt), và cũng không được coi là ổn. Nhiễu cùng bản ở đây là 4,77 %.
- `Flat state_lookup` chênh −13,96 % ổn định trong khi mã máy của bench giống hệt. Vậy hai binary có thể chênh nhau nhiều mà
  không do lệnh máy khác. Địa chỉ thì khác: 1412 trên 1566 hàm của `bench_rebuild` dời −16 byte, không phải bội của 64. Đặt mã và
  dữ liệu khác chỗ là giải thích có thể có cho cả hai tình huống này; **chưa kiểm**.

### Bằng chứng tất định

Một lượt tuần tự trên home1 (`uarch1b-det-a`), A = `90e386c`, B = `987ff87`; `crates/`, `Cargo.toml`, `Cargo.lock` của B trùng
`7fa13aa`. Bộ đếm cấp phát và test `det_*` được nối vào bản sao của hai bench, giống hệt ở A và B, không commit.

| Phép đo | A | B | Kết quả |
|---|---|---|---|
| `size_of` / `align_of` của 24 kiểu | bảng dưới | bảng dưới | giống hệt |
| Cấp phát mỗi khung, 9 tình huống, 4 khung mỗi tình huống | bảng dưới | bảng dưới | giống hệt |
| Mã máy `bench_rebuild` (che địa chỉ, đổi tên module đã chuyển) | 2045 hàm, 286833 lệnh | 2045 hàm, 286833 lệnh | khác 0 hàm |
| Mã máy `bench_list_frames` | 3547 hàm, 499291 lệnh | 3547 hàm, 499291 lệnh | chỉ khác tên của `TextSystem::measure` (11 lệnh ở cả hai) |
| `.text` của `bench_rebuild` / `bench_list_frames` | 1155064 / 2006200 byte | 1155064 / 2006200 byte | giống hệt |
| `size`, cột text, của hai bench | 1905631 / 3276899 | 1905619 / 3276887 | B ít hơn 12 byte, ở `.rodata` và `.eh_frame` |
| `libmacon_ui.rlib` phát hành, cột text | 339242 | 339267 | B nhiều hơn 25 byte |
| Cỡ hàm `macon_ui` trong rlib | 385 hàm, 199910 byte | 385 hàm, 199943 byte | khác ở `styles::audit_walk` (+33 byte) và tên hai hàm `measure` |
| Số lệnh máy mức người dùng khi chạy | không có | không có | home1 không có `perf`; `perf_event_paranoid` = 4, `perf_event_open` bị từ chối |

`audit_walk` (bộ kiểm tương phản, không có trong hai bench) không đổi mã nguồn. Hai bản khác cách cấp phát thanh ghi (`r12`, `r13`,
`rbp`) và một lệnh: 2076 so với 2077 lệnh khi không tính lệnh đệm. Vì vậy "mã máy giống hệt" chỉ đúng cho hai bench, không đúng
cho cả thư viện.

Cỡ / căn lề (byte, A = B): `Length` 8/4, `Option<Length>` 8/4, `Insets` 16/4, `Align` 1/1, `Justify` 1/1, `LayoutProps` 56/4,
`TextRole` 1/1, `Element<()>` 304/8, `El` 304/8, `ElementKind<()>` 168/8, `StyleProps` 16/4, `InteractionProps` 8/1,
`LayoutNode` 176/8, `LayoutTree` 72/8, `UiRuntime` 904/8, `UiApp<Bench>` 3864/8, `UiCx` 80/8, `FakeHost` 232/8, `Theme` 512/8,
`TextInput<()>` 88/8, `FixedAdvanceMeasure` 4/4, `&mut dyn UiHost` 16/8, `&mut dyn TextMeasure` 16/8, `&mut dyn CaretMetrics` 16/8.

| Khung | Số cấp phát (A = B) | Số byte (A = B) |
|---|---:|---:|
| Flat paint | 10041 | 7957561 |
| Flat rebuild_same | 75146 | 27095359 |
| Flat rebuild_churn (xen kẽ) | 75206 / 75169 | 33179895 / 27096351 |
| Keyed paint | 7540 | 7531854 |
| Keyed rebuild_same | 137709 | 26445511 |
| Keyed rebuild_churn (xen kẽ) | 137804 / 137732 | 28112596 / 26586399 |
| list unchanged | 5226 | 4010048 |
| list scroll (khung 12 … 15) | 266286 | 48408647, 48408657, 48408666, 48408668 |
| list rebuild_labels | 314985 | 57393359 |

### API công khai, cấu trúc

- Rustdoc trên home1 (`uarch1b-api-a`; `cargo doc --no-deps --locked -p macon-ui` ở từng bản, rồi `tools/rustdoc_surface.py` của
  B): 6923 dòng mỗi bản (6926 kể cả ba dòng mốc), cùng `API-SURFACE-SHA256=e2a627e20d16f1dec822691a69dbc6d44e0826a485eef0fc05733268ccfde085`, `diff` rỗng.
  Sau review, công cụ đòi mỗi mục của trang có đúng một chữ ký đọc được; chạy lại (`uarch1fix1-api-a`) ở A, B = `37fe8b9`, HEAD
  `4f5570f` và `main` `1124a11`: cả bốn vẫn 6923 dòng và cùng SHA-256 trên, `diff` rỗng.
- `tools/api_surface.py` giữa A và B: giống nhau, **507 dòng** mỗi bản (cùng lượt; A với HEAD và `main` với HEAD cũng vậy). Bản
  trước review cho 512 dòng: nay thêm 17 mục gốc crate (16 `pub mod`, `pub use macon_engine as engine`) và bỏ 22 phương thức của
  kiểu nội bộ (`InputIndex`, `Keyboard`, `FocusIndex`, `PendingFocus`, `InputState`). `CODEMAP.json` đã commit ở A chưa có khoá
  `crate_api`, nên bản của A được sinh lại từ cây của A bằng `tools/generate_codemap.py` hiện tại.
- `git diff 90e386c HEAD -- crates`: 300 dòng chuyển nguyên văn. Phần lệch còn lại là `use`/`mod`/re-export, tài liệu `//!` và
  liên kết `///`, `pub(crate)` cho `horizontal`, `vertical`, `sane`, và một nhánh `match` gọi `line_height` viết lại một dòng.
- Đồ thị module (`module_edges`, `_sccs` của `tools/check_boundaries.py`): vòng từ 11 module, 47 cạnh, 14 cạnh đi lên còn **8 module,
  30 cạnh, 7 cạnh đi lên**. Bảy cạnh mất đúng là cạnh 9, 12, 19, 22, 28, 39, 40 của thiết kế §2.3. `host` và `layout_types` chỉ phụ
  thuộc `engine`; `themes::roles` không phụ thuộc gì.
- Vòng còn lại là phần của PR 2 và PR 3; `main()` của checker chưa kiểm vòng (nối ở B11). Không có `CYCLE_ALLOW` nào trong mã hay
  công cụ của repo.

### Gate

Trên home1 ở `4f955ac` (`uarch1b-gate-a`), `REMOTE_EXIT=0`: `cargo fmt --check`, `cargo clippy --workspace --all-targets --locked --
-D warnings`, `cargo doc --workspace --no-deps --locked` với `RUSTDOCFLAGS="-D warnings"`, `cargo test --workspace --locked` (1408
qua, 0 hỏng, 21 `ignored`), `cargo build --examples --locked`, `tools/check_boundaries.py --root .`, `tools/generate_codemap.py
--check`, unittest của `tools` (266) và của `parse.py` (10), `tools/rustdoc_surface.py` (cùng SHA-256 như trên).

Sau review, cùng chuỗi lệnh ở `7dc4246` (`uarch1fix1-gate-a`), `REMOTE_EXIT=0`: `cargo test` 1408 qua, 0 hỏng, 21 `ignored`;
unittest của `tools` 273 và của `parse.py` 13; `tools/rustdoc_surface.py` cùng SHA-256 như trên. Mã Rust không đổi từ `4f5570f`.

### Không kết luận được

- PR 1 có giữ mức ≤ +2 % ở bất kỳ tình huống nào hay không, kể cả `Keyed paint`.
- Vì sao `Keyed paint` và `state_lookup` chênh giữa hai binary có cùng mã máy.
- Số lệnh thực thi: chỉ biết mã máy của bench giống nhau, không đếm được lúc chạy.
- Hiệu năng của `audit_walk`, và của mã generic mà ứng dụng khác với hai bench tự sinh: không đo.
