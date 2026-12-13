# U-HARNESS: kịch bản input trên headless thật

Thay đổi API công khai: **chỉ cộng thêm**. Không đổi hành vi của `UiApp`, runtime, layout, vẽ hay bảng phân loại
(ADR 0017). Không thêm dependency; `Cargo.toml`, `Cargo.lock`, `deny.toml`, `rust-toolchain.toml`, `.github` giữ nguyên.

## API công khai

Module `macon_ui::testing`:

- `run_scripted(app, size, script, duration) -> Result<A, engine::Error>` (`A: Ui + 'static`, `A::Msg: Clone + 'static`):
  chạy `UiApp::new(app).with_draw(false)` trên `headless` thật của engine, `TimeMode::Virtual`, phát `script` (các cặp
  mốc, `PlatformEvent`) đúng mốc ảo, rồi trả lại `A` để kiểm trạng thái. Chữ ký đúng như đặc tả 4.16. Nếu lần dựng khung gần nhất lỗi
  (`UiApp::last_error`, vd. `view` trùng khóa) thì trả `Err(Error::EventLoop)` mang chữ của `UiError` thay vì `Ok`
  (vì `into_app` bỏ `last_error`). `engine::Error` không có biến thể cho lỗi UI và chữ ký giữ theo đặc tả, nên biến
  thể này là chỗ mượn tạm; cần kiểu lỗi chính xác thì dùng `run_scripted_app` rồi đọc `last_error()`.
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
- **Mốc kịch bản `0` đến trước khung đầu** (kịch bản được xếp trước yêu cầu khung do `Resized` tạo): hit-test trên
  layout và chỉ mục input CÓ SẴN. `UiApp` mới thì chưa có gì nên input vào widget đặt mốc `> 0`. Chạy lại cùng
  `UiApp` thì `Resized` KHÔNG xoá layout/chỉ mục của khung trước (chỉ đánh dấu dựng lại và xin khung), nên input mốc `0`
  trúng layout CŨ, kể cả khi `size` đổi. Chọn ghi hợp đồng này (không xoá chỉ mục ở `Resized`, vì đó sẽ đổi hành vi
  `UiApp` và đường cửa sổ thật). Ghi ở rustdoc; test `input_at_time_zero_hits_the_previous_layout_only_when_rerunning`.
- **Hợp đồng chạy lại: hẹn giờ nội bộ bị bỏ.** Mỗi lượt có engine mới nên `TimerId` đếm lại từ 0. Hẹn giờ nhấp đúp
  của UI còn treo ở cuối lượt trước (`ui_timers`) sẽ trùng id hẹn giờ đầu tiên của app ở lượt sau và UI nuốt `Timer`
  đó (nhấp cũng huỷ nhầm nó). `run_scripted_app` gọi `UiApp::begin_rerun` ngay trước sự kiện đầu tiên engine giao (lỗi khởi tạo trước đó không đổi `UiApp`): bỏ `ui_timers` và chuỗi nhấp
  (`click_count` của lần nhấp kế bắt đầu lại từ 1); layout, chỉ mục, state widget, trạng thái app vẫn giữ. Test
  `a_rerun_does_not_swallow_an_app_timer_with_a_stale_ui_timer_id`, `a_rerun_starts_a_fresh_click_chain_and_keeps_app_timers`,
  `a_rerun_click_at_time_zero_lands_on_the_old_layout_button_not_the_new_one` (hai nút đổi chỗ giữa hai lượt).
- **Toạ độ nhấp lấy từ layout đo bằng font thật**: test chạy một lượt thăm dò kịch bản rỗng bằng `run_scripted_app`,
  đọc `layout().get(id).rect`, rồi nhấp vào tâm. Không cứng số vì cỡ nút phụ thuộc font máy.
- **Không có golden.** `with_draw(false)` chỉ bỏ bước gửi `DisplayList` tới `host.draw`: `view`, `layout`, `paint`
  vẫn chạy và danh sách vẫn được dựng (`redraw` gọi `paint_tree()`/`list_or_empty()` trước `if self.present`), rồi bị
  bỏ; harness không có đường lấy danh sách ra để so. WP này không thêm hàng golden nào, không ghi lại golden của WP khác. Nhìn bằng mắt là việc của U-VISUAL.
- **Bảng phân loại ADR 0017: không thêm hàng.** WP không thêm `ElementKind`, thuộc tính style/layout/tương tác, hay
  trường `WidgetState`/`Element` nào.

## Test (`tests/headless_scripted.rs`, 12 test + 1 bench `#[ignore]`)

- `a_scripted_click_on_the_button_counts_once_with_the_real_font`: nhấp vào Button bằng toạ độ từ layout thật, bộ đếm = 1;
  cả hai dạng (`run_scripted_app`, `run_scripted`); đúng 2 lần `view` với nhãn đọc `n = 0` rồi `n = 1` (nhật ký của `Counter`).
- `a_frame_build_error_reaches_the_caller_of_run_scripted`: `view` trùng khóa: `run_scripted_app` để lỗi ở `last_error`,
  `run_scripted` trả `Err`.
- `input_at_time_zero_hits_the_previous_layout_only_when_rerunning`: hợp đồng chạy lại (UiApp mới trượt, UiApp đã chạy trúng).
- `a_click_outside_every_widget_changes_nothing`, `keyboard_activation_goes_through_the_real_loop` (Tab rồi Enter).
- `virtual_time_is_deterministic_across_runs`: hai lần chạy cùng kịch bản (nhấp, phím, hẹn giờ của app) ra cùng
  số liệu, trạng thái, nhật ký sự kiện và rect.
- `virtual_time_orders_script_events_and_app_timers_and_honours_the_duration`: một giờ ảo chạy xong (không ngủ), sự kiện
  kịch bản và hẹn giờ của app xen nhau đúng mốc, sự kiện ở 2 giờ (sau `duration`) không tới.
- `a_script_event_owned_by_the_engine_is_rejected_before_running`: không cần font; cả bốn loại (`Woken`,
  `RedrawRequested`, `Timer`, `Frame`); app không nhận gì (nhật ký sự kiện và nhật ký `view` rỗng).
- `work_is_bounded_by_events_and_frames`: ngân sách công việc XÁC ĐỊNH: 300 lần rê trong nút cho đúng 1 lần `view`;
  rê rồi 20 lần nhấp cho đúng 21 lần `view` (nhãn `n = 0..=20`), cộng `frames <= số sự kiện kịch bản + 1`,
  `views <= frames`, `events >= kịch bản + frames`.
- Thiếu font hệ thống: in `SKIPPED` và thoát; đặt `MACON_REQUIRE_GPU` thì là lỗi (mẫu của `app_headless.rs`).
  Test không có khẳng định nào về thời gian tường.

### CI cần `MACON_REQUIRE_GPU` (không sửa workflow ở WP này)

Các ca chạy vòng lặp thật (các ca trong tệp này) chỉ kiểm hành vi khi máy có font hệ thống; không có font thì chúng
in `SKIPPED` và trả về, runner vẫn báo pass. Hạ tầng đã có sẵn: job `gpu-linux` của `.github/workflows/ci.yml` đặt
`MACON_REQUIRE_GPU: "1"` (thiếu font thì test FAIL), cài `fonts-dejavu-core`/`fonts-noto-core` và có bước "Không được
xanh giả" đếm dòng `SKIPPED` trong log rồi fail nếu khác 0; `cargo test --workspace` ở đó chạy cả tệp này. Hệ quả:
- Bảo đảm các ca này đã chạy THẬT chỉ có ở `gpu-linux`. Job `check` (ubuntu, windows) không đặt biến nên ở đó thiếu
  font vẫn xanh kèm `SKIPPED` (runner GitHub thường có font, nhưng không có gì ép buộc).
- Nếu job `gpu-linux` bị bỏ hay đặt lại không có biến này, tệp này có thể xanh mà chưa kiểm gì. Giữ biến và bước đếm
  `SKIPPED` khi đổi workflow.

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
