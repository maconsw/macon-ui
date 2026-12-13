# U-TEXTGEN: thế hệ chữ vào khoá cache của canvas (K6)

Nâng rev engine lên `d27c7bf` (có `PlatformEvent::Key::text` của E-TEXTSRC và `Context::text_generation` của
E-TEXTGEN), rồi làm K6 mà U-CANVAS đã hoãn (`changes/U-CANVAS.md`, lệch 2; ADR 0017 QĐ-3.4 và bảng K6). API công khai chỉ
được **cộng thêm** (mọi mục mới là `Experimental:`). **`deny.toml` đổi đúng hai ngoại lệ giấy phép theo tên crate (mục "`cargo
deny` và BSL-1.0"); `rust-toolchain.toml`, `.github` không đổi; `Cargo.toml` và `Cargo.lock` đổi đúng theo kế hoạch đã duyệt**
(mục "Nâng rev engine"). Golden không đổi.

## Nâng rev engine

- `Cargo.toml`: `macon-engine` rev `ca8b31a` → `d27c7bfa2613d3a317bdcfd8873ef65eb692d1e6` (40 ký tự, lấy từ
  `git rev-parse d27c7bf` ở bản sao engine). Lý do: `Context::text_generation()` (E-TEXTGEN) là thứ K6 cần; cùng lần nâng
  có E-TEXTSRC (`PlatformEvent::Key` thêm `text`, `InputScript::with_ime_commit`), cho U8b (`TextInput`) sau này.
- `Cargo.lock`: dòng nguồn `macon-engine` đổi rev, cộng **hệ quả bắt buộc** của việc engine thêm `arboard` (clipboard văn bản,
  ADR 0016 QĐ-9): các gói mới `arboard 3.7.0`, `clipboard-win 5.5.0`, `error-code 3.4.0`, `objc2-app-kit 0.3.2`, và hai
  tham chiếu `objc2-app-kit` cũ được ghi rõ phiên bản (`0.2.2`) vì giờ có hai bản. Cách làm: sửa tay hai dòng rev rồi cho
  `cargo metadata` (không `--locked`) thêm đúng phần thiếu trên home1; **không** `cargo update`, nên không phụ thuộc nào
  khác được nâng (`git diff --numstat Cargo.lock`: 49 dòng thêm, 3 dòng xoá, 0 gói cũ đổi phiên bản).
- Không chỗ nào không biên dịch vì API đổi: `PlatformEvent::Key` đã `#[non_exhaustive]` và mọi pattern của macon-ui đã có
  `..`; `Harness` dựng phím bằng `PlatformEvent::key(..)`, không bằng literal. Không có chỗ nào để sửa.

### `cargo deny` và BSL-1.0 (trạng thái cuối: `deny.toml` ĐÃ đổi, CI xanh)

Lần nâng rev kéo hai gói mới `clipboard-win` và `error-code` (qua `arboard`, trên Windows) có giấy phép **BSL-1.0**, chưa nằm
trong `allow` của `deny.toml`. Lúc đầu WP này không sửa `deny.toml` và `cargo deny check licenses` đỏ (đo ở home1 bằng
`cargo-deny` cài tạm: `bans ok, licenses FAILED, sources ok, advisories ok`). PM sau đó áp dụng đúng ngoại lệ **theo tên crate**
mà chủ dự án đã duyệt cho engine (2026-12-13, ADR 0016 QĐ-9; cùng quyết định với `deny.toml` của macon-engine), ở commit
`23d2fef`:

```toml
exceptions = [
    { name = "clipboard-win", allow = ["BSL-1.0"] },
    { name = "error-code", allow = ["BSL-1.0"] },
]
```

Không thêm BSL-1.0 vào `allow` chung: bản sau của hai crate đổi giấy phép thì `cargo deny` vẫn báo. Kết quả: job CI
"boundaries and licenses" (`cargo-deny-action`) **xanh** ở `23d2fef`. `deny.toml` không đổi thêm ở WP này.

## Thêm mới

- `paint::PaintInput::text_generation: u64` (trường công khai; `PaintInput` đã `#[non_exhaustive]`) và
  `PaintInput::with_text_generation(u64)`. Mặc định 0. Giá trị **không trong suốt**, chỉ để so bằng/khác.
- `app::UiHost::text_generation(&self) -> u64` với cài đặt **mặc định 0** (trait không kín, nên thêm method phải có mặc định;
  `FakeHost` và mọi host của test dùng mặc định). `impl UiHost for Context` uỷ quyền một dòng cho
  `Context::text_generation`.
- Nội bộ: `CacheKey::text_generation` (`widgets/canvas.rs`), `UiApp::{host_text_generation, text_generation}`,
  `UiApp::observe_text_generation`.

## Hành vi

**Một nơi đọc duy nhất.** `UiApp::handle` gọi `observe_text_generation` ở **đầu** mỗi sự kiện (mọi nhánh của `route`, kể cả
`RedrawRequested`, đi qua `handle`), đúng một phép đọc `u64`. Giá trị đi tiếp theo một đường: `UiApp.text_generation` →
`PaintInput::text_generation` (`paint_tree`) → `CacheKey` của canvas. Không chỗ nào khác đọc `Context::text_generation`.

**Bộ đếm của UI, không phải giá trị thô của engine.** `UiApp` giữ giá trị host thấy lần trước (`host_text_generation`) và một
bộ đếm riêng `text_generation` tăng mỗi khi giá trị host **khác** lần trước; bộ đếm này mới vào `PaintInput` và khoá. Lý do:
giá trị của engine chỉ so được trong cùng một lần chạy và có thể > 0 lúc đầu (E-TEXTGEN mục 1); `run_scripted_app` chạy lại
trên cùng `UiApp` với engine mới, nơi hai giá trị cùng số chưa chắc cùng bộ font. `begin_rerun` nên đặt
`host_text_generation = None` và tăng bộ đếm một lần (coi engine mới là "đã đổi"): canvas vẽ lại ở lượt sau thay vì dùng
hình của bộ font cũ. Lần đọc đầu (`None`) không phải thay đổi.

**Đổi thế hệ chữ ⇒ toàn cây, như `scale_factor`.** ADR 0017 QĐ-3.4 xếp "thế hệ chữ, theme, scale" vào nhóm toàn cây
(`EnvChange::TextGeneration` = `LAYOUT | PAINT`, đã có ở `invalidation.rs` từ U-R2a kèm test `every_global_change_has_a_row_and_classifies_as_expected`, nên **không thêm
hàng `classify` nào**). Mã hiện chỉ có một cơ chế toàn cây thật là `UiApp.dirty` (cách `Resized` làm với `scale`); làm giống:
giá trị host đổi ⇒ `dirty = true` và `host.request_redraw()`, nên khung kế dựng lại `view`, layout (đo chữ mới) và paint. Hệ
quả, **với điều kiện** có một lần `handle` sau lần đổi font: thế hệ chỉ được đọc ở đầu `handle`, không có điểm đọc thứ hai
(đầu khung/paint) và không có đường báo đổi độc lập với sự kiện. Điều kiện này luôn thoả theo mã: `Context` (nơi duy nhất gọi
được `set_font_config`, `load_font`, `set_generic`) chỉ tồn tại trong `App::event`, tức mọi lần đổi font nằm trong một sự
kiện của engine. Đổi font TRƯỚC khi gọi `UiApp::handle` của sự kiện đó (như `tests/canvas_textgen.rs`) thì thấy ngay ở sự
kiện đó. Đổi SAU `handle` của sự kiện đó thì `UiApp` chưa biết: app tự gọi `Context::request_redraw` để có khung (đi qua
`handle` là `RedrawRequested`), nếu không thì thấy ở sự kiện kế bất kỳ (kể cả khung do `RedrawMode::Continuous`). Không
thêm điểm đọc thứ hai vì không có đường đổi font nào nằm ngoài sự kiện. `EnvChange` vẫn `dead_code` (U-R3 mới sinh bit từ nó).

**K6 trong canvas.** `CacheKey` có thêm `text_generation`; so bằng/khác như mọi trường khác (nhỏ hơn cũng là "khác"; quay lại
giá trị cũ sau khi khoá mới đã thay nó cũng chạy lại, vì cache chỉ giữ lần chạy gần nhất). Painter **không** nhận thế hệ chữ
(không thêm trường vào `CanvasPaint`): nó chỉ làm khoá khác đi để painter chạy lại; painter đo chữ lại qua đường của nó.

## Bảng K6 và phát hiện → bất biến → test

| Mục | Bất biến | Test |
|---|---|---|
| K6 (khoá) | Chỉ riêng thế hệ chữ khác ⇒ trượt cache; bằng ⇒ trúng | `widgets::canvas::tests::cache_hit_needs_the_same_text_generation` |
| K6 (T-C4, cùng khuôn K1–K7) | Đổi thế hệ ⇒ painter chạy **đúng một lần** nữa; không đổi ⇒ không; giá trị nhỏ hơn hoặc đã thấy cũng là "khác" | `tests/canvas.rs`: `k6_a_different_text_generation_runs_the_painter_again`, `an_unchanged_text_generation_never_runs_the_painter` |
| K2–K6 cùng nhau | Painter chạy **khi và chỉ khi** bộ `(paint_key, rect, scale, theme, thế hệ chữ)` khác bộ của lần chạy gần nhất | `tests/canvas.rs`: `random_input_changes_call_the_painter_exactly_when_the_input_tuple_changes` (mô hình tham chiếu ngẫu nhiên: 8 hạt × 300 bước, mỗi bước đổi 0–2 đầu vào trong 5, thế hệ lấy từ `{0, 1, 2, 7, u64::MAX}`; đòi có > 100 lần đổi thế hệ để mô hình không rỗng). Không có mô hình cache ngẫu nhiên nào có sẵn để mở rộng (`canvas_model.rs` là mô hình sự kiện), nên đây là mô hình mới, nhỏ |
| Đường thật | Font đổi bằng `Context::set_font_config` **thật** (engine headless, đồng hồ ảo, không GPU) ⇒ thế hệ của engine tăng, `UiApp` thấy, painter chạy lại đúng một lần ở khung của lần đổi; các `Resized` cùng cỡ ở giữa không chạy painter | `tests/canvas_textgen.rs`: `k6_a_real_font_change_runs_the_painter_once_and_idle_resizes_do_not`, `k6_without_a_font_change_the_painter_runs_once` |
| `UiApp` tự xin khung, dựng lại và chạy lại painter khi thế hệ đổi (tách khỏi `Resized`) | Thế hệ host đổi rồi tới một sự kiện KHÔNG tự xin khung hay đặt cờ dựng lại (`PointerMoved` ra ngoài mọi widget): (a) `host.request_redraw()` được phát, (b) khung kế dựng lại `view` và layout (đo chữ lại), (c) painter chạy lại đúng một lần; thế hệ đứng yên thì cả ba không xảy ra | `tests/text_generation_observe.rs`: `a_changed_generation_asks_for_a_frame`, `a_changed_generation_rebuilds_view_and_layout`, `a_changed_generation_runs_the_painter_again`, đối chứng `an_unchanged_generation_with_a_quiet_event_does_nothing` |

Test đường thật cần font hệ thống như `tests/headless_scripted.rs` (thiếu font: in `SKIPPED`, trừ khi đặt `MACON_REQUIRE_GPU` thì
là lỗi). Chạy ở home1 (có font): thật sự chạy, không `SKIPPED`. Thế hệ engine ở đó đi `0 → 1 → 2` qua hai lần
`set_font_config`; trên Windows giá trị đầu có thể > 0 (E-TEXTGEN): test chỉ so bằng/lớn hơn, không dựa mốc.

### Đột biến (đã chạy ở home1, hoàn lại sau khi chạy)

1. Ở `widgets/canvas.rs::paint` thay `text_generation: input.text_generation` bằng `text_generation: 0` (bỏ thế hệ khỏi
   khoá): `k6_a_different_text_generation_runs_the_painter_again` **đỏ** (`left: 1, right: 2` ở lần đổi đầu),
   `random_input_changes_...` **đỏ** (`hạt 1 bước 3: đầu vào (1, 10, 1, false, 0) -> (1, 10, 1, false, 2)`),
   `k6_a_real_font_change_...` **đỏ** (`calls_before` là `[0, 1, 1, 1, 1, 1]` thay vì `[0, 1, 1, 2, 2, 3]`);
   `an_unchanged_...` và `k6_without_...` vẫn xanh đúng như mong đợi (chúng không đổi thế hệ).
2. Ở `app.rs::paint_tree` bỏ `.with_text_generation(self.text_generation)` (khoá đúng nhưng `UiApp` không nối dây):
   `k6_a_real_font_change_...` **đỏ** với cùng số liệu như trên (test ở mức khoá không thấy lỗi này, test đường thật thấy).
3. Ở `app.rs::observe_text_generation` (test mới `tests/text_generation_observe.rs`, `FakeHost` có thế hệ chỉnh được, sự kiện
   kế là `PointerMoved` ra ngoài mọi widget; không dùng `FocusChanged`, `Timer`, phím vì chúng qua `UiApp::forward` vốn luôn
   đặt cờ dựng lại). Ba đột biến riêng, mỗi cái chỉ làm đỏ đúng một test (đã chạy ở home1, hoàn lại sau mỗi lần):
   bỏ `self.dirty = true` ⇒ `a_changed_generation_rebuilds_view_and_layout` **đỏ**, ba test còn lại xanh; bỏ
   `host.request_redraw()` ⇒ `a_changed_generation_asks_for_a_frame` **đỏ**, ba còn lại xanh; bỏ bộ đếm
   `self.text_generation += 1` ⇒ `a_changed_generation_runs_the_painter_again` **đỏ**, ba còn lại xanh. Lý do cần test này:
   `tests/canvas_textgen.rs` đổi font ngay trước một `Resized`, nhánh `Resized` tự đánh dấu dựng lại và xin khung, nên hai
   đột biến đầu không làm nó đỏ.

## Ngân sách

- **Đọc `text_generation` O(1)**: một phép đọc trường `u64` qua `&self` ở engine, không khoá, không vòng lặp. `UiApp` đọc **một lần mỗi sự
  kiện** (không mỗi canvas, không mỗi node), so với một `Option<u64>` rồi, khi khác, tăng một bộ đếm.
- **Không cấp phát thêm mỗi khung**: `CacheKey` thêm 8 byte, phép so `PartialEq` thêm một so sánh `u64`; không `Vec`, `String`,
  `Box` hay `clone` mới ở đường đọc hay đường so. Đường "thế hệ đổi" chỉ đặt cờ và xin khung (`request_redraw`), không cấp phát.
- **Cách đo nếu cần bằng chứng** (chưa đo; không có test tự động đếm cấp phát: repo cấm `unsafe`, mà `GlobalAlloc` cần `unsafe`):
  (a) cấp phát: crate tạm NGOÀI workspace với `#[global_allocator]` đếm `alloc`, chạy `UiApp::handle` với `RedrawRequested` lặp
  trên canvas đã có cache, so bộ đếm trước/sau khi thêm dòng đọc (kỳ vọng hiệu 0); (b) thời gian: bench sẵn có
  `cargo test -p macon-ui --release --test canvas -- --ignored --nocapture canvas_12k_primitives` (khung dùng lại cache: lệnh
  trên đường trúng cache) và `tests/bench_tree.rs` (R0-BENCH, `view → reconcile → layout`, không qua `UiApp::handle` nên không
  chứa dòng đọc mới). Chưa chạy các bench này ở WP này.

## Phần 3: tài liệu `max_events` (nit của Codex E-TEXTSRC r4)

`testing::run_scripted_app` ghi ở mục `# Errors` rằng `Error::InvalidEvent`/`Error::Budget` xảy ra "khi kịch bản không hợp lệ hoặc
vượt `max_events`", gợi ý rằng người gọi đặt được hoặc `max_events` là điều kiện duy nhất. Mã: hàm dựng
`HeadlessConfig::new(size)` rồi chỉ đặt `time` và `duration`, nên `max_events` luôn là `DEFAULT_MAX_EVENTS` (1 000 000) và
**không đặt được** qua hàm này; `Error::Budget` còn đến từ kịch bản quá `MAX_SCRIPT_EVENTS` (`InputScript::push`) và mốc tràn
`Instant`; `InvalidEvent` không chỉ do sự kiện của engine. Danh sách `ScriptedRun::events` thiếu `ClipboardText` (engine tính
nó vào `max_events`, `Counting` cũng đếm nó). Đã sửa ba đoạn rustdoc trong `testing/scripted.rs` cho khớp mã
(`build_script`, `ScriptedRun::events`, `# Errors`). Tìm bằng `grep -rn max_events crates changes docs tools`: chỉ có
`scripted.rs` (và `tests/engine_contract.rs`, nơi nó là mã, không phải tài liệu). Không tìm thấy chỗ nào khác về `max_events`
trong `docs/` của macon-ui (không có `docs/SDK.md` ở repo này). Chỗ tôi **không** chắc: không có nội dung chữ của nit gốc, nên
đây là chỗ duy nhất tôi thấy lệch giữa tài liệu và mã quanh `max_events`.

## Việc không làm

- `TextInput` (U8b): không làm ở WP này.
- Không đổi thêm `deny.toml` (hai ngoại lệ BSL-1.0 đã có ở `23d2fef`, xem trên), `rust-toolchain.toml`, `.github`; golden không đổi.
- Không thêm hàng `classify` mới (đã có `EnvChange::TextGeneration`); `EnvChange` vẫn chờ U-R3.
- Layout/measure của macon-ui không có cache riêng cần khoá theo thế hệ chữ (đo chữ qua host mỗi lần dựng); việc làm layout
  lại khi thế hệ đổi do cờ `dirty` ở trên.

## Chưa kiểm

- Ngân sách cấp phát và bench chưa chạy (cách đo ở trên).
- Windows: giá trị đầu của thế hệ có thể > 0; test không phụ thuộc mốc nhưng chưa chạy ở Windows.
