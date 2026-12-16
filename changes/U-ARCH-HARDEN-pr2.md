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

## Kết quả (2026-12-16)

**Tóm tắt.** B5–B7 và B9 là chuyển mã cơ học; B8 là thay đổi logic duy nhất. API công khai giống hệt `main`, gate xanh ở từng commit mã,
cỡ kiểu, cấp phát và danh sách vẽ giống hệt. Mã máy thì **không** giống hệt (khác PR 1). Vòng phụ thuộc còn 5 module.
Đo thời gian **không cho vòng nào**: cả 13 tình huống là "chưa đủ dữ liệu để kết luận".

### Commit

| Bước | Commit | Vòng còn lại (module / cạnh / cạnh đi lên) | Dòng đổi không phải dòng chuyển / dòng chuyển |
|---|---|---|---|
| (`main`) | `8897e6d` | 8 / 30 / 7 | |
| B5 | `fd3db3e` Move FocusIndex into keyboard | 8 / 30 / 7 | 10 / 80 |
| B6 | `edad17d` Define UiCx in runtime and keep its methods in app | 6 / 17 / 6 | 33 / 34 |
| B7 | `227184b` Move painting primitives into painter | 7 / 21 / 5 | 100 / 604 |
| B8 | `b808039` Pass a paint environment to the canvas painter | 6 / 15 / 4 | (đổi logic) |
| B9a | `69cf03d` Move modal descriptors into components | 6 / 15 / 4 | 12 / 28 |
| B9b | `21d67fb` Move text_input descriptors into components | 6 / 15 / 4 | 22 / 262 |
| B9c | `8cea1c4` Move text_area descriptors into components | 6 / 15 / 4 | 25 / 304 |
| B9d | `2e37863` Move tabs descriptors into components | 6 / 15 / 4 | 22 / 292 |
| B9e | `21b5408` Move list descriptors into components | 6 / 15 / 4 | 22 / 234 |
| B9f | `0a74587` Move canvas descriptors into components | **5 / 8 / 2** | 42 / 436 |

- Vòng tính bằng `module_edges` và `_sccs` của `tools/check_boundaries.py`. Ở B7 vòng tăng thêm một module vì `painter` mới còn nhận
  `PaintInput`; B8 gỡ đúng cạnh đó.
- Vòng còn lại: `invalidation`, `layouts`, `painter`, `runtime`, `widgets`. Hai cạnh đi lên: `invalidation -> runtime` (1 chỗ,
  `WidgetState`) và `runtime -> widgets` (8 chỗ: ý định cuộn, `AreaCaret`, trạng thái canvas). Đó là phần của B10a–c (PR 3). `main()` của
  checker vẫn chưa kiểm vòng (B11).
- `Cargo.toml`, `Cargo.lock`, `deny.toml`, `.github`, `tools`, test tích hợp và ví dụ không đổi.

### Chuyển mã cơ học

Hai phép kiểm: `git diff --color-moved=dimmed-zebra` (cột cuối của bảng trên) và so tập dòng mã của toàn crate trước và sau mỗi bước, bỏ
chú thích, dòng `use` và `pub(crate)`. Không thân hàm nào đổi logic. Đủ các ngoại lệ:

- B5–B7: `mod cx;`, `mod painter;`, và hai đường dẫn `crate::paint::…` thành `crate::painter::…`.
- B9: đường dẫn tới `LIST_TAG`, `ENTRY_TAG`, `Wrap`; trường của `PaintFn` thành `pub(crate)` và viết lại theo `rustfmt`; thêm một khối `impl<Msg>
  TabBar<Msg>` vì `close_visible` và `strip` ở lại `widgets/tabs.rs`; các dòng `mod`.
- Phần không phải dòng chuyển còn lại là `use`, tài liệu và liên kết, `pub(crate)` (gồm `FocusIndex::order`, trường của `UiCx`,
  `DEFAULT_MIN_WIDTH`, `DEFAULT_MAX_WIDTH`).

### B8: môi trường vẽ

`PaintEnv` (`pub(crate)`, ở `painter.rs`) mang năm trường: `theme`, `scale_factor`, `focused`, `window_focused`, `text_generation`. `PaintInput::env()`
dựng nó một lần trong `paint_into`; `canvas::paint` nhận `&PaintEnv` thay cho `&PaintInput`. Bề mặt công khai không đổi.

Test `paint::tests::the_paint_env_carries_the_five_input_fields` được chạy đỏ trước với bản giả, rồi với năm đột biến một trường
(`uarch2-b8mut-a`: test của lib và sáu tệp test canvas):

| Bản | Test đỏ |
|---|---:|
| `env()` giả | 8 |
| sai `theme` | 3 |
| sai `scale_factor` | 4 |
| sai `focused` | 3 |
| sai `window_focused` | 4 |
| sai `text_generation` | 4 |
| đúng | 0 (494 qua) |

Mỗi đột biến bị bắt bởi test mới **và** bởi test canvas có từ trước.

### API công khai

| So với `8897e6d` | Kết quả |
|---|---|
| `tools/api_surface.py` ở từng commit mã và ở HEAD | giống nhau, 507 dòng |
| `tools/rustdoc_surface.py` ở từng commit mã (home1) | giống hệt, 6923 dòng (6926 kể cả dòng mốc) |
| SHA-256 của bề mặt rustdoc | `e2a627e20d16f1dec822691a69dbc6d44e0826a485eef0fc05733268ccfde085` ở cả 11 bản, trùng PR 1 |

### Bằng chứng tất định

Trên home1 (`uarch2-det-a`, `uarch2-det-b`), bốn bản: A = `8897e6d`, B7 = `227184b`, B8 = `b808039`, B = `0a74587`. Bộ đếm và các test `det_*` nằm trong bản
sao, giống hệt ở bốn bản, không commit.

| Phép đo | Kết quả |
|---|---|
| Cỡ và căn lề của 38 kiểu công khai | giống hệt ở cả bốn bản |
| Cỡ và căn lề của 7 kiểu nội bộ đã chuyển | giống hệt (so ở bản có kiểu đó) |
| Số cấp phát và số byte mỗi khung | giống hệt ở cả bốn bản |
| Dấu vân tay của danh sách vẽ | giống hệt ở cả bốn bản |
| Số lệnh thực thi | không có: home1 không có `perf`, `perf_event_paranoid` = 4 |

Cỡ / căn lề (byte): `UiCx` 80/8, `PaintInput` 56/8, `Canvas<()>` 72/8, `CanvasEvent` 48/8, `CanvasPaint` 32/8, `TextInput` 88/8, `TextArea` 96/8, `TabBar` 72/8,
`Tab` 112/8, `ListItem` 160/8, `ListEntry` 168/8, `Placement` 8/4, `Element` 304/8, `ElementKind` 168/8, `WidgetState` 248/8, `UiRuntime` 904/8, `UiApp<Bench>`
3864/8. Nội bộ: `FocusIndex` 24/8, `InputIndex<()>` 168/8, `PendingFocus` 24/8, `NodeCtx` 40/8, `Painter` 96/8 (bản test), `PaintPart` 1/1, `PaintFn` 16/8.

| Khung | Số cấp phát (A = B) | Số byte (A = B) |
|---|---:|---:|
| Flat paint, paint_fn | 10041 | 7957561 |
| Flat rebuild_same | 75146 | 27095359 |
| Flat rebuild_churn (xen kẽ) | 75206 / 75169 | 33179895 / 27096351 |
| Keyed paint, paint_fn | 7540 | 7531854 |
| Keyed rebuild_same | 137709 | 26445511 |
| Keyed rebuild_churn (xen kẽ) | 137804 / 137732 | 28112596 / 26586399 |
| canvas, dùng bộ nhớ đệm | 35 | 186496 |
| canvas, vẽ lại | 233 | 658988 |
| list unchanged | 5226 | 4010560 |
| list scroll | 266286 | 48409191 … 48409212 |
| list rebuild_labels | 314985 | 57393375 |

**Mã máy khác nhau.** Điều PR 1 có (mã bench giống hệt) PR 2 không có:

| | A | B7 | B8 | B |
|---|---:|---:|---:|---:|
| `bench_rebuild`, hàm / lệnh | 2083 / 290400 | | | 2081 / 290214 |
| `bench_rebuild`, `size` cột text | 1930027 | 1929335 | 1929399 | 1929083 |
| `bench_list_frames`, hàm / lệnh | 3582 / 502722 | | | 3573 / 502368 |
| `bench_list_frames`, `size` cột text | 3300931 | 3300351 | 3300431 | 3298939 |
| `libmacon_ui.rlib`, cột text | 342081 | 341437 | 341437 | 341429 |
| Hàm `macon_ui` trong rlib, số / byte | 385 / 200837 | | | 388 / 200625 |

- Khác biệt có ngay ở B7, bước không đổi thân hàm nào: `settle_focus` 1026 thành 505 byte, `widget_hash` 562 thành 518, `Painter::finish` 1695 thành
  1689 byte. Giải thích hợp lý nhất là `rustc` chia mã theo module và quyết định gộp hàm khác đi khi hàm đổi module; tôi không chứng minh riêng điều này.
- B8 đổi ít: `paint_frames` 4132 thành 4154 byte (774 thành 773 lệnh), độ dời trường trong `canvas::paint` (vẫn 380 lệnh), vài hàm hủy và sắp
  xếp dời chỗ. Cỡ rlib ở B7 và B8 bằng nhau.
- B9 đổi thêm việc gộp hàm: `TextInput::synced` 1183 thành 1850 byte, `tabs::paint` 5188 thành 5307, `build_frame` 1715 thành 1792.
- Vì vậy bằng chứng tất định ở đây yếu hơn PR 1: nó cho thấy cùng kết quả và cùng cấp phát, **không** cho thấy cùng tốc độ.

### Đo thời gian: không có vòng nào

Cả hai phần được phép đều bị loại ở lần chờ tải đầu tiên, trước A1 của vòng 0. home1 có việc của phiên khác (`sdkp2a3-*`) trong lúc đó.

| Phần | Bắt đầu biên dịch (UTC) | Bắt đầu chờ: tải 1 / 5 / 15 phút | Hết 15 phút chờ: tải 1 / 5 / 15 phút | Vòng đủ | Trạng thái |
|---|---|---|---|---:|---|
| 1 (`uarch2-abba-l1`, lượt 1) | 08:12:24 | 7,53 / 5,79 / 8,09 | 2,77 / 3,85 / 5,59 | 0 | bị loại |
| 2 (`uarch2-abba-l2`, lượt 2) | 08:31:59 | 12,24 / 7,63 / 6,59 | 0,84 / 2,81 / 4,32 | 0 | bị loại |

Tải lúc bắt đầu chờ gồm cả phần biên dịch A và B của chính lượt đo. Quy tắc không cho chạy bù phần bị loại hay mở phần thứ ba, nên việc đo dừng ở
đây; ngưỡng tải 0,30 không được nới. Chưa lần chạy bench A/B nào được thực hiện, nên không có `runs-<bench>.csv` và `tables.md`.

| Tình huống | Vòng sạch, lượt 1 | Vòng sạch, lượt 2 | Kết luận |
|---|---:|---:|---|
| Flat paint_fn | 0 | 0 | chưa đủ dữ liệu để kết luận |
| Flat state_lookup | 0 | 0 | chưa đủ dữ liệu để kết luận |
| Keyed paint_fn | 0 | 0 | chưa đủ dữ liệu để kết luận |
| Keyed state_lookup | 0 | 0 | chưa đủ dữ liệu để kết luận |
| Flat rebuild_same | 0 | 0 | chưa đủ dữ liệu để kết luận |
| Flat rebuild_churn | 0 | 0 | chưa đủ dữ liệu để kết luận |
| Flat paint | 0 | 0 | chưa đủ dữ liệu để kết luận |
| Keyed rebuild_same | 0 | 0 | chưa đủ dữ liệu để kết luận |
| Keyed rebuild_churn | 0 | 0 | chưa đủ dữ liệu để kết luận |
| Keyed paint | 0 | 0 | chưa đủ dữ liệu để kết luận |
| list unchanged | 0 | 0 | chưa đủ dữ liệu để kết luận |
| list scroll | 0 | 0 | chưa đủ dữ liệu để kết luận |
| list rebuild_labels | 0 | 0 | chưa đủ dữ liệu để kết luận |

**Không tình huống nào được tuyên bố "đạt".** Mức ≤ +2 % của thiết kế §7.3 chưa được kiểm cho PR 2, kể cả ở các bench vẽ mà B7–B9 có thể ảnh hưởng.

### Gate

`main` và cả 10 commit mã, mỗi bản một lượt trên home1 (`uarch2-g1-00` … `uarch2-g1-10`), tất cả `REMOTE_EXIT=0`: `cargo fmt --check`, `clippy -D warnings`,
`cargo doc` với `-D warnings`, `cargo test --workspace --locked` (1408 qua tới B7, 1409 từ B8; 0 hỏng, 21 `ignored`), ví dụ, `check_boundaries.py`,
`generate_codemap.py --check`, 273 unittest của `tools`, `rustdoc_surface.py`.

Ở `319566f` (mã của B9f cộng ghi chú này; `uarch2-g2-final`), `REMOTE_EXIT=0`: cùng chuỗi lệnh (1409 qua, 0 hỏng, 21 `ignored`), thêm 13
unittest của `U-ARCH-HARDEN-pr1` và 5 của `U-ARCH-HARDEN-pr2`. Rustdoc cùng SHA-256 như trên.

### Chỗ lệch so với thiết kế

- Số dòng trong bảng §5: `UiCx` ở `app.rs:63–90` (bảng: 174–199), `visible` ở `paint.rs:428–432` (bảng: 415–418) và các hàm vẽ sau nó
  lệch theo; `Wrap` ở `invalidation.rs:576` (bảng: 572). `FocusIndex` (`dispatch.rs:519`) và `canvas::paint` (`widgets/canvas.rs:907`) đúng như
  bảng. Vị trí thật được đọc lại trước mỗi bước.
- Widget và `dispatch` nhập thẳng từ `painter`; không thêm `pub(crate) use` tạm nào ở `paint`.
- Phần tài liệu `widgets/mod.rs` về chỗ đặt kiểu mô tả được sửa ở B9f thay vì B11, vì từ B9f câu cũ đã sai. Phần `widget_state` vẫn để B11.
- Hai unit test của `FocusIndex` ở lại `dispatch.rs`, vì chúng dùng chung hàm dựng `id` của module test đó.

### Chưa kiểm

- Tốc độ, ở mọi tình huống. Vì mã máy có khác, không thể suy ra "không chậm đi" từ bằng chứng tất định.
- Nguyên nhân khác biệt mã máy ở B7 và B9 (nêu ở trên là giải thích hợp lý nhất, chưa chứng minh).
- `Keyed paint`, tình huống PR 1 để ngỏ (+3,12 % trên 9 vòng): PR 2 không thêm số nào.
- Số lệnh thực thi, và mã generic mà ứng dụng khác với hai bench tự sinh.
