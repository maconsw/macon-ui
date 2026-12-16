# U-ARCH-HARDEN: kết quả ba PR

Thiết kế: `changes/U-ARCH-HARDEN-design.md`. Chi tiết, quy tắc đo và số liệu của hai PR đầu: `changes/U-ARCH-HARDEN-pr1.md`,
`changes/U-ARCH-HARDEN-pr2.md`. Lượt đo hiệu năng gộp: `changes/U-ARCH-HARDEN-measure.md`. Tệp này tóm tắt cả ba PR và ghi đủ phần của PR 3
(B10a–c, B11, B12a, B12b).

## Tóm tắt

- Đồ thị module của `crates/macon-ui/src` **không còn vòng**: 23 module, 91 cạnh, 0 thành phần liên thông mạnh, 14 tầng khớp đúng bảng
  §4.2 của thiết kế. Trước PR 1 có một vòng 11 module.
- `tools/check_boundaries.py` (đã chạy trong CI) thất bại khi có vòng, khi một cạnh không đi xuống tầng thấp hơn hẳn, hoặc khi một
  module chưa có tầng. Không có danh sách ngoại lệ. `.github` không đổi.
- API công khai giống hệt trước PR 1 ở từng commit mã.
- Cỡ kiểu, số cấp phát và danh sách vẽ không đổi. Mã máy có đổi ở PR 2 và PR 3.
- **Tốc độ: đạt ngưỡng +2 % của §7.3** ở cả 13 tình huống, theo lượt đo gộp sau PR 3 (17/12/2026). `list unchanged` chậm đi khoảng 1,9 %, sát ngưỡng
  (mục "Hiệu năng").

| Mốc | Vòng còn lại (module / cạnh / cạnh đi lên) |
|---|---|
| trước PR 1 (`90e386c`) | 11 / 47 / 14 |
| sau PR 1 (`8897e6d`) | 8 / 30 / 7 |
| sau PR 2 (`2d326ed`) | 5 / 8 / 2 |
| B10a `46b9721` | 4 / 6 / 1 |
| B10b `6513608` | 4 / 6 / 1 |
| B10c `a3242b1` và sau đó | **0 / 0 / 0** |

## PR 3: commit

| Bước | Commit | Dòng đổi không phải dòng chuyển / dòng chuyển |
|---|---|---|
| B10a | `46b9721` Move WidgetState and AreaCaret into widget_state | 42 / 202 |
| B10b | `6513608` Move scroll intents into widget_state | 20 / 229 |
| B10c | `a3242b1` Move canvas life state into widget_state | 82 / 1918 |
| B11 | `bdefc25` Fail the boundary check on module cycles and layers | (công cụ, tài liệu) |
| B12a | `7b4ad25` Drop the temporary crate-internal re-exports | 23 / 0 (chỉ `use`) |
| B12a | `b073e28` Narrow three crate-visible methods to private | 6 / 0 (chỉ `pub(crate)`) |
| B12b | commit chứa tệp này | |

`Cargo.toml`, `Cargo.lock`, `deny.toml`, `.github`, test tích hợp và ví dụ không đổi.

### Chuyển mã cơ học

Kiểm bằng `git diff --color-moved=dimmed-zebra` và bằng phép so tập dòng mã của toàn crate giữa `2d326ed` và `b073e28` (bỏ chú thích, câu `use` và
`pub(crate)`). Không thân hàm nào đổi logic. Đủ các ngoại lệ:

- Sáu đường dẫn trong `runtime.rs` (kiểu của trường `canvas` và tham số `caret`, chữ ký của `life`, `canvas_life`, `canvas_life_mut`, và `Life { .. }` trong thân
  `life`) trỏ sang `widget_state`; kiểu của trường `WidgetState::area_caret` viết ngắn lại vì `AreaCaret` nay cùng module.
- Các dòng `mod`.
- Unit test đi theo mã: 13 test của `CanvasLife` và một test của bộ phân xử cuộn chuyển nguyên văn sang `widget_state::canvas` và `widget_state::scroll`. Bảy test ở lại
  `widgets::canvas` (đổi sự kiện, vùng IME tuyệt đối, giao hình chữ nhật). Vì hai nhóm cùng dùng, ba hàm dựng test (`rect`, `id`, `life`) có ở
  cả hai module.

### B11: checker

- `main()` gọi `check_module_cycles` và `check_module_layers` trên `src/` của crate `macon-ui`. Workspace không có crate đó thì thoát 2 thay vì báo OK.
- Test viết trước, đỏ với `main()` cũ: 4 trên 4 test chạy script (vòng, cạnh đi lên không khép vòng, module chưa có tầng, thiếu crate) nhận "OK".
  Test cây thật thêm một cạnh `runtime -> widgets` vào bản sao của cây và đòi cả hai lỗi, nên không thể qua với một phép kiểm rỗng.
- Năm đột biến của `main()` (bỏ kiểm vòng, bỏ kiểm tầng, không gọi, sai tên crate, bỏ kiểm thiếu crate) đều làm test đỏ. Cây `2d326ed` bị checker
  mới từ chối: một vòng 5 module và 10 lỗi tầng.
- Tài liệu sửa theo: đầu `check_boundaries.py`, `generate_codemap.py` (và dòng "Cách đọc" của `docs/CODEMAP.md`), `rust_scan.py`, `test_use_model.py`,
  `CLAUDE.md`, `widgets/mod.rs` (chỗ đặt state của widget mới).

### B12a: re-export tạm và quyền

Chỉ còn hai re-export tạm, vì PR 2 và B10 nhập thẳng từ module mới: `layouts::intersect` (nay là `layout_types::intersect`) và
`widgets::text_input::line_height` (nay là `layouts::line_height`). Cả hai đã gỡ; `grep 'pub(crate) use'` trong `src/` không còn kết quả.

Để biết `pub(crate)` nào còn siết được, từng chỗ trong 176 dòng `pub(crate)` ở các module mà ba PR đã tạo hoặc đổi được thử bỏ, mỗi lần một chỗ, rồi `cargo check`
lib và lib test (home1, `uarch3-narrow-a`). Đúng ba chỗ biên dịch được: `PaintInput::env`, `Painter::is_opaque`, `CanvasLife::take_farewells` (chỉ có trong test).
Cả ba nay riêng tư. Ở 173 chỗ còn lại, bỏ `pub(crate)` là lỗi biên dịch.

## API công khai

| Bản | `rustdoc_surface.py` (home1) | `api_surface.py` |
|---|---|---|
| `90e386c` (trước PR 1) | 6923 dòng, `e2a627e2…` | 507 tên |
| PR 1: `2573e0a`, `ae059ed`, `ba50830`, `d131d50`, `7fa13aa` | giống hệt ở từng commit | 507 tên ở cuối PR |
| PR 2: `fd3db3e`, `edad17d`, `227184b`, `b808039`, `69cf03d`, `21d67fb`, `8cea1c4`, `2e37863`, `21b5408`, `0a74587` | giống hệt ở từng commit | 507 tên ở từng commit |
| `2d326ed` (trước PR 3) | giống hệt | 507 tên |
| PR 3: `46b9721`, `6513608`, `a3242b1`, `bdefc25`, `7b4ad25`, `b073e28` | giống hệt ở từng commit | 507 tên ở từng commit |

- SHA-256 đầy đủ ở mọi bản: `e2a627e20d16f1dec822691a69dbc6d44e0826a485eef0fc05733268ccfde085`.
- Lũy kế `90e386c` so với `b073e28`: cùng SHA-256, và `api_surface.py` giống nhau (bản của `90e386c` được sinh lại từ cây của nó, vì tệp đã commit chưa có
  khoá `crate_api`).
- Không module nào đổi tên so với §4.1 (MỞ-1).

## Hiệu năng

### Đã đo thời gian được gì

| PR | Kết quả |
|---|---|
| PR 1 | 13 / 13 tình huống "chưa đủ dữ liệu để kết luận" (một lượt dở, 4 tới 13 vòng sạch trên 24 cần có) |
| PR 2 | 0 vòng: cả hai phần hết hạn chờ tải. 13 / 13 "chưa đủ dữ liệu để kết luận" |
| PR 3 | không đo riêng, theo quyết định của PM |
| **Gộp PR 1–PR 3** | **13 / 13 tình huống đạt** (hai lượt, 80 và 49 vòng; ít nhất 27 vòng sạch mỗi bench mỗi lượt) |

Hai phép đo riêng của PR 1 và PR 2 vẫn là "chưa đủ dữ liệu để kết luận"; không PR nào có kết luận riêng.

Lượt đo gộp: A = `1124a11`, B = `043a1f1` (`main` sau PR 3), cùng engine, home1 dành riêng. Quy tắc được commit trước khi đo và không đổi. Đủ số, khoảng tin cậy và bản chưa lọc:
`changes/U-ARCH-HARDEN-measure.md`. Trung vị chênh p50 của B so với A (%), lượt 1 / lượt 2:

| Tình huống | Chênh | | Tình huống | Chênh |
|---|---:|---|---|---:|
| Flat rebuild_same | −0,16 / −0,23 | | Flat state_lookup | −13,62 / −13,74 |
| Flat rebuild_churn | −0,10 / −0,20 | | Keyed paint_fn | −1,28 / −1,35 |
| Flat paint | −1,69 / −1,31 | | Keyed state_lookup | −0,95 / −1,05 |
| Keyed rebuild_same | +0,22 / +0,08 | | **list unchanged** | **+1,87 / +1,86** |
| Keyed rebuild_churn | +0,18 / +0,05 | | list scroll | −0,10 / −0,42 |
| Keyed paint | −1,04 / −1,29 | | list rebuild_labels | +0,34 / −0,20 |
| Flat paint_fn | −2,05 / −2,11 | | | |

- `list unchanged` (vẽ lại cây có danh sách không đổi) chậm đi thật, khoảng 0,06 ms trên 3,18 ms: cả tám phần đo đều cho mức tăng. Khoảng ≥ 95 % của hai lượt nằm dưới +2 % nhưng chạm +1,99. Nguyên nhân chưa
  biết: có thể do mã máy đổi ở PR 2 và PR 3, có thể chỉ do vị trí mã.
- Các tình huống nhanh hơn không được tính là cải thiện: ở PR 1, `Flat state_lookup` cũng chênh −13,96 % khi mã máy của bench giống hệt.

### Bằng chứng tất định

PR 3 đo trên home1 (`uarch3-det-a`, `uarch3-det-b`): A = `2d326ed`, hai mốc giữa `a3242b1` (B10c) và `7b4ad25` (B12a), B = `b073e28`. Bộ đếm và các test `det_*` nằm trong bản sao, giống hệt ở
mọi bản, không commit.

| Phép đo | PR 1 | PR 2 | PR 3 |
|---|---|---|---|
| Cỡ và căn lề kiểu | giống hệt (24 kiểu) | giống hệt (45) | giống hệt (58: 38 công khai, 20 nội bộ) |
| Số cấp phát và số byte mỗi khung | giống hệt | giống hệt | giống hệt |
| Dấu vân tay của danh sách vẽ | không đo | giống hệt | giống hệt |
| Mã máy của hai bench | giống hệt | **khác**, từ B7 | **khác**, ở B10 |
| Số lệnh thực thi | không có | không có | không có (home1: `perf_event_paranoid` = 4) |

| Mã máy | `8897e6d` | `2d326ed` | B | PR 2 | PR 3 |
|---|---:|---:|---:|---:|---:|
| `bench_rebuild`, số lệnh | 290400 | 290214 | 290004 | −0,06 % | −0,07 % |
| `bench_list_frames`, số lệnh | 502722 | 502368 | 502220 | −0,07 % | −0,03 % |
| `libmacon_ui.rlib`, cột text (byte) | 342081 | 341429 | 339565 | −0,19 % | −0,55 % |

- Đây là số lệnh tĩnh trong tệp nhị phân và cỡ mã, **không** phải số lệnh thực thi hay thời gian: không đủ để kết luận về tốc độ.
- Khác biệt của PR 3 có đủ ngay ở B10c. B11 và B12a (bỏ re-export, siết quyền) cho mã máy giống hệt B10c ở cả hai bench và rlib.
- Chỗ khác chủ yếu là việc gộp hàm: `ScrollIntent::arbitrate` và `PendingScroll::take_for_frame` nay được gộp vào hàm gọi chúng trong `runtime`; `set_focus` 1657 thành 1513 byte,
  `set_hover` 1140 thành 996. `TextInput::synced` (1850 thành 1183) và `tabs::paint` (5307 thành 5188) trở lại đúng cỡ trước B9. Tăng: `text_area::frame_of` 18469 thành 18506,
  `FakeHost::draw` 91 thành 196. Không hàm nào trong số này đổi mã nguồn; giải thích hợp lý nhất là `rustc` chia mã theo module, chưa chứng minh riêng.

Cỡ / căn lề của kiểu đã chuyển ở PR 3 (byte, A = B): `WidgetState` 248/8, `AreaCaret` 64/8, `RevealKey` 40/8, `PendingScroll` 32/8, `ScrollIntent` 32/8, `CanvasLife` 256/8, `Life` 32/8, `Slot`
608/8, `CacheKey` 552/8, `Seen` 96/8, `ClickChain` 48/8, `ClickStep` 24/8, `CountOn` 1/1, `RetiredTimers` 24/8, `NoTimers` 0/1. Kiểu chứa chúng: `Node` 344/8, `UiRuntime` 904/8, `InputState` 384/8, `UiApp<Bench>` 3864/8.

## Còn nợ

### Lượt đo gộp PR 1–PR 3: đã trả

Đã đo xong, kết quả ở mục "Hiệu năng". A là `1124a11` thay cho `90e386c` nêu ban đầu, theo quyết định của PM: giữa hai bản đó `main` nâng ghim `macon-engine` từ `d27c7bf` lên `b77f1d0` (#48), nên
`90e386c` sẽ đo cả phần đổi của engine. Còn lại: chưa tìm nguyên nhân của +1,9 % ở `list unchanged`. Phép đo gộp không cho biết PR nào gây ra nó.

### Nợ biết trước về quyền

| Chỗ | Vì sao còn `pub(crate)` |
|---|---|
| Chín trường của `UiCx` (`runtime::cx`) | Phương thức ở `app` (MỞ-8). Rust chỉ cho giới hạn quyền tới module cha của nơi khai báo: `pub(super)` là lỗi E0616, `pub(in crate::app)` là E0742. Hàm truy cập không thay được mà giữ nguyên thân hàm: nhiều phương thức mượn cùng lúc vài trường (`apply_focus_visible(self.runtime, self.host, …)`), còn một `&mut self` thì mượn cả struct. |
| Bốn trường của `AreaCaret`, chín trường của `CacheKey` | `widgets::text_area` và `widgets::canvas::paint` dựng chúng bằng literal và đọc trường. Siết cần hàm dựng, tức sửa thân hàm. |
| `AreaCaret::{goal, upstream}`, `RevealKey::of`, `CanvasLife::{hit, put}` | Dữ liệu ở `widget_state`, nơi gọi ở `widgets`. |

Không chỗ nào lộ ra ngoài crate. Quy ước "chỉ `app` dựng và dùng trường của `UiCx`" ghi ở `//!` của `runtime/cx.rs`; không có công cụ nào kiểm nó.

### Phần của thiết kế chưa làm

§6.2 còn nêu hai việc không thuộc phạm vi được giao của B11: chép `check_public_api` (chặn lộ kiểu `wgpu`/`winit`) và giới hạn thời gian cho `cargo metadata`. Cả hai chưa có ở macon-ui.
Việc gỡ `CYCLE_ALLOW` ở engine (MỞ-3) là PR của repo engine; lúc viết, `main` của engine (`3ec7ca5`) vẫn còn hằng đó (rỗng) và cờ `--no-cycle-allow`.

## Phép tìm phụ thuộc ẩn (§2.5), chạy lại ở `b073e28`

Checker chỉ thấy đường dẫn, không thấy lời gọi `x.f()`. Phép tìm theo tên so mỗi lời gọi trong mã không phải test với phương thức khai báo ở module tầng cao hơn hoặc module khác cùng tầng.

- Tám phương thức mà §2.5 liệt kê (`Canvas::is_focusable`, `display_value` của hai ô nhập, `rows_for`, `layout_rows`, `retire`, `arbitrate`, `take_for_frame`) nay đều khai báo ở
  tầng **thấp hơn** hoặc cùng module với nơi gọi.
- 495 chỗ trùng tên. Trừ các tên của thư viện chuẩn (`push`, `len`, `iter`, `get`, `clone`…) và tên của trait `UiHost`/`TextMeasure`, mọi chỗ còn lại đã được đọc: không chỗ nào gọi lên. Chúng là trùng tên,
  hoặc gọi qua trait khai báo ở tầng của nơi gọi hay thấp hơn (`ClickTimers`, `RowHost`, `UiHost`).
- Các chỗ trùng tên của thư viện chuẩn **không** được đọc từng dòng. Phép tìm có thể sót lời gọi qua closure hay macro.

## Gate

Mỗi bản một lượt trên home1, tất cả `REMOTE_EXIT=0`, 1409 test qua, 0 hỏng, 21 `ignored`: `2d326ed` (mốc), `46b9721`, `6513608`, `a3242b1`, `bdefc25`,
`7b4ad25`, `b073e28` (`uarch3-g1-00` … `uarch3-g1-06`).

Chuỗi lệnh: `cargo fmt --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo doc --workspace --no-deps --locked` với `RUSTDOCFLAGS="-D warnings"`, `cargo test --workspace
--locked`, `cargo build --examples --locked`, `tools/check_boundaries.py --root .`, `tools/generate_codemap.py --check`, unittest của `tools`, `U-ARCH-HARDEN-pr1` (13) và `U-ARCH-HARDEN-pr2` (10),
`tools/rustdoc_surface.py`. Unittest của `tools`: 273 tới B10c, 279 từ B11.

Commit chứa tệp này chỉ thêm tài liệu nên không thể tự ghi SHA của nó; gate chạy lại ở nó được báo trong PR.

## Chỗ lệch so với thiết kế

- Số dòng của bảng §5 đã trôi sau PR 1–2. Vị trí thật lúc chuyển (`2d326ed`): `WidgetState` ở `runtime.rs:268–303` (bảng: 193–228), `RevealKey`/`AreaCaret` ở `widgets/text_area.rs:102–181`
  (255–327), khối canvas ở `widgets/canvas.rs:139–675` (362–899). Khối cuộn ở `widgets/scroll.rs:69–154` đúng như bảng.
- Đồ thị cuối có 91 cạnh, mô phỏng của Phụ lục B đoán 95: danh sách `EXTRA` liệt kê tay rộng hơn thực tế. Tầng của mọi module trùng.
- `widget_state` không để lại `pub(crate) use` nào ở đường cũ, nên danh sách dự kiến của B12a (§5) rút còn hai mục.
- B12a có thêm commit siết quyền.

## Chưa kiểm

- Tốc độ của từng PR riêng lẻ, và của các bench "tham khảo" ở §7.3.
- Nguyên nhân của +1,9 % ở `list unchanged`.
- Nguyên nhân khác biệt mã máy.
- Mã generic mà ứng dụng khác với hai bench tự sinh.
