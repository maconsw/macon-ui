# U-HARNESS: kịch bản input trên headless thật

Thay đổi API công khai: **chỉ cộng thêm**. Không đổi hành vi của `UiApp`, runtime, layout, vẽ hay bảng phân loại
(ADR 0017). Không thêm dependency; `Cargo.toml`, `Cargo.lock`, `deny.toml`, `rust-toolchain.toml`, `.github` giữ nguyên.

## API công khai

Module `macon_ui::testing`:

- `run_scripted(app, size, script, duration) -> Result<A, engine::Error>` (`A: Ui + 'static`, `A::Msg: Clone + 'static`):
  chạy `UiApp::new(app).with_draw(false)` trên `headless` thật của engine, `TimeMode::Virtual`, phát `script` (các cặp
  mốc, `PlatformEvent`) đúng mốc ảo, rồi trả lại `A` để kiểm trạng thái. Chữ ký đúng như đặc tả 4.16.
- `run_scripted_app(&mut UiApp<A>, size, script, duration) -> Result<ScriptedRun, engine::Error>`: thêm ngoài đặc tả.
  Mượn `UiApp` nên sau khi chạy còn đọc được `layout()`, `runtime()`, `view_count()`, `last_error()`; và để chọn
  `with_draw`. Cần cho cách làm "đo layout bằng font thật rồi mới nhấp" (bên dưới).
- `ScriptedRun { events, frames, views }` (`#[non_exhaustive]`): số sự kiện đã phát cho app, số khung
  (`RedrawRequested`) và số lần `Ui::view` trong lần chạy. Đếm xác định, dùng làm ngân sách công việc trong test.
- `click_events(at, position)`: ba sự kiện (rê tới, nhấn, nhả) cùng mốc `at`, tương đương `Harness::click_at`.
- `UiApp::into_app(self) -> A`: thêm ngoài đặc tả (1 hàm ở `app.rs`, ngoài ma trận tệp của WP), để `run_scripted` trả
  `A` theo giá trị.

## Quyết định

- **Không có shim `Scripted<A>`.** Theo quyết định PM 2026-12-13, dùng thẳng `HeadlessRunner::with_script` +
  `InputScript` của E-HEADLESS-INPUT (đã có ở rev engine đang ghim `ca8b31a`). Sự kiện do engine sở hữu
  (`RedrawRequested`, `Woken`, `Timer`, `Frame`) bị `InputScript::push` từ chối; `run_scripted` chuyển lỗi
  `Error::InvalidEvent` ra ngoài TRƯỚC khi chạy (không cần font).
- **Lấy lại trạng thái app không cần `Arc<Mutex<_>>`** (điểm chưa kiểm của kế hoạch): `HeadlessRunner::run` nhận
  `impl App` không đòi `'static`, nên bản bọc đếm số liệu chỉ *mượn* `&mut UiApp`; chạy xong app còn nguyên ở người gọi.
- **Đồng hồ ảo, không `Real`.** Mốc hết hạn tính trên đồng hồ ảo nên thời gian nạp font (từng làm test Windows CI chập
  chờn, xem `FIX-HEADLESS-FLAKE.md`) không ăn vào `duration`. Việc có mốc sau `duration` không bao giờ được phát.
- **Mốc kịch bản `0` đến trước khung đầu** (kịch bản được xếp trước yêu cầu khung do `Resized` tạo), tức chưa có
  layout để hit-test; input vào widget đặt mốc `> 0`. Ghi ở rustdoc.
- **Toạ độ nhấp lấy từ layout đo bằng font thật**: test chạy một lượt thăm dò kịch bản rỗng bằng `run_scripted_app`,
  đọc `layout().get(id).rect`, rồi nhấp vào tâm. Không cứng số vì cỡ nút phụ thuộc font máy.
- **Không có golden.** `with_draw(false)` nên không có `DisplayList` để so; WP này không thêm hàng golden nào, không
  ghi lại golden của WP khác. Nhìn bằng mắt là việc của U-VISUAL.
- **Bảng phân loại ADR 0017: không thêm hàng.** WP không thêm `ElementKind`, thuộc tính style/layout/tương tác, hay
  trường `WidgetState`/`Element` nào.

## Test (`tests/headless_scripted.rs`, 7 test + 1 bench `#[ignore]`)

- `a_scripted_click_on_the_button_counts_once_with_the_real_font`: nhấp vào Button bằng toạ độ từ layout thật, bộ đếm = 1;
  cả hai dạng (`run_scripted_app`, `run_scripted`).
- `a_click_outside_every_widget_changes_nothing`, `keyboard_activation_goes_through_the_real_loop` (Tab rồi Enter).
- `virtual_time_is_deterministic_across_runs`: hai lần chạy cùng kịch bản (nhấp, phím, hẹn giờ của app) ra cùng
  số liệu, trạng thái, nhật ký sự kiện và rect.
- `virtual_time_orders_script_events_and_app_timers_and_honours_the_duration`: một giờ ảo chạy xong (không ngủ), sự kiện
  kịch bản và hẹn giờ của app xen nhau đúng mốc, sự kiện ở 2 giờ (sau `duration`) không tới.
- `a_script_event_owned_by_the_engine_is_rejected_before_running`: không cần font.
- `work_is_bounded_by_events_and_frames`: ngân sách công việc XÁC ĐỊNH: `frames <= số sự kiện kịch bản + 1`,
  `views <= frames`, `events >= kịch bản + frames`.
- Thiếu font hệ thống: in `SKIPPED` và thoát; đặt `MACON_REQUIRE_GPU` thì là lỗi (mẫu của `app_headless.rs`).
  Test không có khẳng định nào về thời gian tường.

## Ngân sách hiệu năng (đo trên home1, `--release`)

Bench `scripted_run_cost` (`#[ignore]`, CHỈ IN): cây phẳng 1.000 nút, 10.000 `PointerMoved` quét khắp cây, ba vòng,
trừ lượt chạy không có sự kiện (nạp font + khung đầu ≈ 19 ms):

| | kết quả |
|---|---|
| sự kiện phát cho app / khung / `view` | 11.063 / 1.062 / 1 (ổn định cả ba vòng) |
| thời gian tường ròng cho 10.000 sự kiện | 471 đến 499 ms (≈ 47 đến 50 µs mỗi sự kiện kịch bản) |

Chi phí chủ yếu nằm ở `UiApp` chứ không ở harness (harness chỉ thêm hai bộ đếm và một lượt chuyển tiếp): mỗi `PointerMoved`
hit-test O(N) (đã ghi ở U6) và có 1.062 khung `paint`. Chưa tách riêng từng phần. Số in, không assert (máy dùng chung, nhiễu cao); cổng thật là
ba khẳng định đếm ở `work_is_bounded_by_events_and_frames`. Lệnh: `cargo test --release -p macon-ui --test
headless_scripted -- --ignored --nocapture`.

## Chờ chạy ban đêm (cần GPU)

- `run_scripted_app` với `UiApp` để `with_draw(true)` (vẽ thật bằng `OffscreenRenderer`) chưa được chạy: không có test GPU
  ở WP này và không chạy GPU/cửa sổ trên máy chủ dự án. Chờ làn GPU ban đêm nếu cần; hiện mọi test dùng `with_draw(false)`.

## Chưa kiểm

- Chỉ chạy trên home1 (Linux, font hệ thống có sẵn, `MACON_REQUIRE_GPU=1` xác nhận không bị `SKIPPED`). Chưa chạy trên
  Windows/macOS, nơi nạp font chậm và font khác làm đổi cỡ nút; test không cứng cỡ nút nên không dự kiến vỡ.
- `TextInput` độc lập khi không có widget focus bị UI bỏ (hợp đồng của `dispatch`, mục 4), nên kịch bản gõ chữ cần
  widget focus được nhận chữ (U8b); harness này chỉ bơm sự kiện, không đổi luật đó.
