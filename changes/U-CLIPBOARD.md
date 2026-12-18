# U-CLIPBOARD: chép, cắt, dán trong macon-ui (P2-b1, M1a..M1e)

Bước P2-b1 của SDK (`macon-sdk` `docs/P2-DESIGN.md`, mục 5 bảng M1a..M1e, "Rules for M1", "Why not clipboard in the
SDK", mục 7). Chủ dự án duyệt "clipboard ở UI" ngày 2026-12-17. U-ARCH-HARDEN PR 1..3 đã vào `main` (#49, #52, #53),
nên M1 không đụng mã đang chuyển. Ngoài phạm vi: M2 (`set_title`, Q8: không thêm), M3, M4, M5. Engine giữ nguyên ở
`b77f1d0`; không đổi `Cargo.toml`, `Cargo.lock`.

Mục 1..4 viết **trước** khi có mã (chữ ký trình duyệt ở PR); mục 5 trở đi ghi kết quả.

## 1. API của engine được dùng (b77f1d0)

| Engine | Nội dung |
|---|---|
| `Context::set_clipboard_text(impl Into<String>) -> Result<(), ClipboardError>` (runtime/context.rs:241) | Lệnh hoãn, áp sau `App::event`; lần gọi cuối thắng. Lỗi đồng bộ duy nhất: `TooLarge` (> 16 MiB). Cửa sổ không focus thì lệnh bị bỏ **mà vẫn `Ok`**; lỗi ghi của hệ điều hành **không được báo** |
| `Context::request_clipboard_text()` (:307) | Câu trả lời là `PlatformEvent::ClipboardText(Result<String, ClipboardError>)`, tới **ngay sau** sự kiện đã xin, trước mọi input hay hẹn giờ kế tiếp. Chỉ đọc khi yêu cầu gửi trong lúc xử lý `Key` hay `PointerButton` và cửa sổ có focus, không thì `Err(NotAllowed)`. Nhiều lần xin trong một sự kiện: một câu trả lời. Xin trong lúc xử lý `ClipboardText`: bị bỏ |
| `macon_engine::clipboard::ClipboardError` (`#[non_exhaustive]`: `Unavailable`, `NotAllowed`, `NotText`, `TooLarge { len }`, `Os(String)`) | Không biến thể nào chứa nội dung. Đã có trong API công khai của macon-ui qua `PlatformEvent::ClipboardText` |

## 2. Chữ ký công khai mới

```rust,ignore
// macon_ui::app::UiHost (host.rs). Trait không kín: cả hai có thân mặc định.
fn set_clipboard_text(&mut self, text: String) -> Result<(), ClipboardError> {
    let _ = text;
    Err(ClipboardError::Unavailable)
}
fn request_clipboard_text(&mut self) {}
// impl UiHost for Context: uỷ quyền một dòng cho hai hàm cùng tên của engine.

// macon_ui::app::UiCx (app.rs)
pub fn set_clipboard_text(&mut self, text: impl Into<String>) -> Result<(), ClipboardError>;
pub fn request_clipboard_text(&mut self);

// macon_ui::testing::FakeHost (testing/host.rs)
pub fn begin_event(&mut self, event: &PlatformEvent);          // cổng cử chỉ + focus cửa sổ, như engine
pub fn take_clipboard_answer(&mut self) -> Option<Result<String, ClipboardError>>;
pub fn clipboard(&self) -> Option<&str>;
pub fn put_clipboard(&mut self, text: impl Into<String>);      // như một chương trình khác vừa chép
pub fn set_clipboard_available(&mut self, available: bool);    // false: ghi và đọc đều `Err(Unavailable)`

// macon_ui::testing::Harness (testing/harness.rs)
pub fn put_clipboard(&mut self, text: &str) -> &mut Self;
pub fn set_clipboard_available(&mut self, available: bool) -> &mut Self;
```

Lý do của từng lựa chọn:

- **Kiểu lỗi**: dùng thẳng `ClipboardError` của engine, không ánh xạ sang kiểu riêng. Nó đã lộ qua
  `PlatformEvent::ClipboardText`, không chứa nội dung, và `#[non_exhaustive]`; kiểu thứ hai chỉ thêm một bảng ánh xạ.
- **`String`, không `impl Into<String>`, trên trait**: `UiHost` được dùng dưới dạng `dyn`, nên không có tham số generic.
  Ô nhập đã có `String` riêng của vùng chọn, `Context` nhận nó không chép thêm.
- **Mặc định `Err(Unavailable)`**: host không có clipboard thì cắt không xoá gì (luật 1). Mặc định của
  `request_clipboard_text` không làm gì: không có câu trả lời, ô không nhận gì.
- **`UiCx::set_clipboard_text` nhận `impl Into<String>`** như engine (phương thức riêng của kiểu, không cần `dyn`).
- **FakeHost**: `begin_event` công khai vì test dùng `FakeHost` trực tiếp (không qua `Harness`) cũng cần cổng cử chỉ;
  không gọi thì mọi lần đọc là `Err(NotAllowed)`, như engine ngoài cử chỉ. `Harness` gọi nó trước mỗi sự kiện và giao câu
  trả lời ngay sau sự kiện đã xin (trước khung kế), như engine.
- Không thêm `Harness::host_mut`: nó cho test đổi đồng hồ ảo ngoài `Harness`. Hai hàm hẹp ở trên là đủ.

Không có kiểu hay đường dẫn công khai mới nào khác. Phím của clipboard là `pub(crate)` (`text_edit::clipboard_key`);
`text_edit::command_for_key` (công khai) giữ nguyên hành vi: sáu hợp phím vẫn cho `None`, chỉ sửa tài liệu.

## 3. Hành vi

### Phím (M1c), trong `TextInput` và `TextArea`

| Phím | Việc |
|---|---|
| `Ctrl+C`, `Ctrl+Insert` | Chép vùng chọn |
| `Ctrl+X`, `Shift+Delete` | Cắt vùng chọn |
| `Ctrl+V`, `Shift+Insert` | Dán |

Đúng các phím bổ trợ đó: có Alt hay Logo thì không (như `command_for_key`), `Ctrl+Shift+V` không phải dán. Chữ không
phân biệt hoa thường (`Ctrl+c`, `Ctrl+C`), như `Ctrl+A`. Lần lặp phím cũng tính (giữ `Ctrl+V` dán lặp lại, như Notepad).

- Chép, cắt khi vùng chọn rỗng: không làm gì (clipboard giữ nguyên).
- Đang có preedit (IME đang soạn): cả ba phím **không làm gì**, preedit và vùng chọn giữ nguyên. Dán là chèn, mà chèn
  huỷ preedit (`EditCommand::Insert`); chép, cắt cũng bị bỏ cho một quy tắc duy nhất.
- Đường đi: phím tới ô qua đúng các bước của phím gõ (`dispatch`, cổng `UiApp::deliver_input`); `respond` của ô trả thêm
  một yêu cầu clipboard (`Copy(chuỗi)`, `Cut(chuỗi)`, `Paste`) mà `UiApp::respond_text` thực hiện trên host.
- Cắt: `UiApp` gọi `host.set_clipboard_text(vùng chọn)`; **chỉ khi `Ok`** mới đưa ô một lệnh xoá vùng chọn (lại qua
  `respond`, nên `on_change` phát như phím Delete).
- Phím mà `Ui::on_key` đã dùng (`Handled`) không tới ô, như mọi phím khác (SDK: gắn `Ctrl+C` làm phím tắt là lấy mất
  chép).

### Câu trả lời (M1d)

- Lần dán ghi **ô đã xin** (`WidgetId`) trong `UiApp`, rồi gọi `host.request_clipboard_text()`.
- `ClipboardText(Ok(chuỗi))` tới khi có ô đã xin: chuỗi được giao cho ô **như chữ đã chốt**, qua đúng cổng của văn bản
  độc lập (IME chốt chữ): `dispatch::text_input_event` với `focused_only`, rồi `TextEvent::Commit`, rồi
  `EditCommand::Insert`. Vì vậy bộ lọc một dòng hay nhiều dòng, `max_len`, `max_bytes` và `on_change` là của đường gõ, không
  có bản thứ hai.
- Cổng lúc giao: ô phải **vẫn đang focus**, không vô hiệu, có vùng, trong phạm vi modal hiện tại (theo khung đã chốt).
  Không đạt thì câu trả lời bị bỏ.
- `Err(..)` khi có ô đã xin: bỏ, ô không đổi.
- Câu trả lời tới `Ui::on_platform_event` khi không có ô nào xin (như hôm nay), hoặc khi app cũng đã xin trong lúc đó qua
  `UiCx::request_clipboard_text` (cả ô và app nhận cùng câu trả lời: engine chỉ gửi một). Có ô xin mà app không xin thì
  câu trả lời là của UI, không tới app.
- Ô đã xin và cờ "app đã xin" bị quên ở sự kiện input (phím, chữ, IME, con trỏ, focus cửa sổ) hay hẹn giờ kế tiếp: theo
  hợp đồng của engine câu trả lời luôn tới trước chúng, nên đến đó mà chưa có thì host không trả lời (mặc định của
  `UiHost`). `RedrawRequested` và các sự kiện khác không xoá, để một host trả lời muộn hơn vẫn đi qua cổng ở trên (ô bị
  vô hiệu ở khung vừa dựng thì không nhận).

### Luật M1 (mỗi luật một test và ít nhất một đột biến)

| # | Luật | Cách giữ |
|---|---|---|
| L1 | Cắt chỉ xoá vùng chọn khi việc ghi được chấp nhận | Xoá chỉ trong nhánh `Ok` của `set_clipboard_text` |
| L2 | Văn bản dán qua cùng bộ lọc và giới hạn như văn bản gõ | Dán là `TextEvent::Commit` qua `respond` của ô, không đường riêng |
| L3 | Ô mất focus hay bị vô hiệu giữa chừng không nhận gì | Cổng `text_input_event(focused_only)` lúc giao |
| L4 | Nội dung clipboard không bao giờ được log | Không có lệnh in nào; `Debug` của `FakeHost` và của yêu cầu clipboard chỉ in độ dài |

Mất mát không ngăn được: engine không báo một lần ghi bị hệ điều hành từ chối, và bỏ lệnh ghi khi cửa sổ không focus mà
vẫn trả `Ok` (runtime/context.rs:226). Cắt trong hai trường hợp đó xoá chữ khỏi ô mà clipboard không có nó. Ghi ở tài liệu
của `UiHost::set_clipboard_text` và `UiCx::set_clipboard_text`.

### FakeHost và Harness (M1e)

- Clipboard trong bộ nhớ, bắt đầu rỗng. Ghi: `Unavailable` khi tắt, `TooLarge` khi dài hơn
  `MAX_CLIPBOARD_TEXT_BYTES`; cửa sổ không focus (theo `FocusChanged` cuối mà `begin_event` thấy) thì bỏ mà vẫn `Ok`.
- Đọc: chỉ khi yêu cầu được gửi trong `Key` hay `PointerButton` mà `begin_event` báo, và cửa sổ có focus; không thì
  `NotAllowed`. Rỗng: `NotText`. Tắt: `Unavailable`. Nhiều lần xin trong một sự kiện: một câu trả lời; xin trong lúc xử lý
  `ClipboardText`: bỏ.
- `Harness` gọi `begin_event` trước mỗi sự kiện và giao câu trả lời (`take_clipboard_answer`) ngay sau sự kiện đó, trước
  `RedrawRequested` kế.

## 4. Kiểm thử và đột biến dự kiến

Test viết trước, ở commit riêng, chạy đỏ trên home1. `tests/clipboard.rs` (CPU, `Harness`/`FakeHost`), unit test của
`text_edit::clipboard_key`, và một test trên vòng `headless` thật của engine (đi qua `impl UiHost for Context`).

Danh mục: chép (hai phím), chép không có vùng chọn, cắt (hai phím), cắt bị từ chối ghi, dán (hai phím, thay vùng chọn),
dán qua bộ lọc một dòng và `max_len`, dán vào ô nhiều dòng (giữ `\n`, `max_bytes`), đọc bị từ chối (`Unavailable`,
`NotText`), mất focus giữa chừng, vô hiệu giữa chừng, IME đang soạn không bị phá, câu trả lời không tới app khi chỉ ô
xin, tới app khi app xin, `UiCx` chép từ app, host mặc định của trait, cổng cử chỉ của `FakeHost`, `Debug` không in
nội dung, engine headless.

Đột biến (kit `changes/U-CLIPBOARD/mutate.py`, mẫu của `changes/U-VIRTUAL-LIST/mutate.py`):

| # | Luật | Đột biến |
|---|---|---|
| C1 | L1 | Cắt xoá dù ghi bị từ chối |
| C2 | L2 | Dán ghi thẳng state của ô, bỏ giới hạn của ô và `on_change` |
| C3 | L3 | Bỏ điều kiện "vẫn đang focus" lúc giao |
| C4 | L3 | Bỏ cả cổng lúc giao (vô hiệu, focus) |
| C5 | L4 | `Debug` của `FakeHost` in nội dung |
| C6 | L4 | `Debug` của yêu cầu clipboard in nội dung |
| C7 | IME | Bỏ điều kiện "không có preedit" |
| C8 | | `Shift+Delete` không phải cắt |
| C9 | | Câu trả lời của ô vẫn tới app |

Ngân sách: không thêm việc ở `view`, layout, paint, rebuild. Đường không có phím clipboard thêm: một phép so phím trong
`respond` của ô (không cấp phát), một `matches!` và hai phép gán ở đầu `handle`. Repo không có công cụ đếm cấp phát
(`tools/measure*`, `allocations` chỉ có ở repo SDK), nên ngân sách được chứng minh bằng đọc mã và các test đếm có sẵn
(`invalidation_counts`, `click_timer_budget`, `bench_text_input`, `bench_text_area`) vẫn xanh.

## 5. Kết quả

### Commit

| Commit | Nội dung |
|---|---|
| `715ba46` | Thiết kế (mục 1..4), trước mã |
| `6f58396` | Khung API: hai phương thức mặc định của `UiHost`, `UiCx`, `FakeHost`, `Harness`, `ClipboardRequest`, `clipboard_key` với thân rỗng |
| `3295d40` | Test đỏ: `tests/clipboard.rs` (18), unit test `clipboard_keys_follow_the_windows_convention`, `clipboard_requests_never_print_their_text` |
| `8e0ac2a` | M1e: clipboard trong bộ nhớ và cổng cử chỉ của `FakeHost`; `Harness` giao câu trả lời |
| `c0b9976` | M1c: `clipboard_key`, yêu cầu clipboard trong `respond` của `TextInput` và `TextArea`, `TextEvent::CutAccepted` |
| `6e72da8` | M1a, M1b, M1d: `impl UiHost for Context`, `UiCx`, `UiApp` (ô đã xin, câu trả lời, cổng lúc giao); sửa tài liệu cũ về tiêu đề |
| `29d28bb` | Kit đột biến |
| `8af3898`, `474ed64` | README, `//!` của `dispatch`, CODEMAP |

Chữ ký công khai đúng như mục 2. `tools/api_surface.py` (CODEMAP của `2279cd0` với bản mới): thêm đúng 9 phương thức
(`FakeHost::{begin_event, clipboard, put_clipboard, set_clipboard_available, take_clipboard_answer}`,
`Harness::{put_clipboard, set_clipboard_available}`, `UiCx::{request_clipboard_text, set_clipboard_text}`), không mất tên
nào; hai phương thức có thân mặc định của trait `UiHost` (`set_clipboard_text`, `request_clipboard_text`) công cụ không
liệt kê. Không đổi `Cargo.toml`, `Cargo.lock`.

Tài liệu cũ về tiêu đề (đã sửa, không thêm `set_title`): `app.rs` `//!` và tài liệu của `UiApp`, `run` nói "chờ
`set_title` ở engine"; engine được ghim đã có `Context::set_title`. Nay ghi: tiêu đề là `config.title`, `UiHost`/`UiCx`
không nối `Context::set_title` (SDK P2, câu hỏi 8), app cần thì tự cài `App` của engine quanh `UiApp`.

### Đỏ trước, xanh sau

Đỏ: `uclip-red-1218` trên commit `3295d40` (`cargo test -p macon-ui --test clipboard` rồi `--lib -- clipboard`),
REMOTE_EXIT=101, 20/20 đỏ vì thiếu hành vi (khẳng định sai, không có lỗi biên dịch). Xanh: `uclip-green1-1218` trên mã của
`6e72da8` (thêm clippy `-D warnings`), REMOTE_EXIT=0, 18/18 và 2/2.

| Test | Đỏ: chỗ hỏng | Xanh |
|---|---|---|
| `ctrl_c_and_ctrl_insert_copy_the_selection_and_keep_the_text` | clipboard `None` | ok |
| `copy_and_cut_without_a_selection_leave_the_clipboard_alone` | clipboard `None` (host chưa giữ gì) | ok |
| `ctrl_x_and_shift_delete_cut_the_selection_and_send_on_change` | clipboard `None` | ok |
| `a_cut_whose_write_is_refused_deletes_nothing` (L1) | đối chứng: cắt không xoá `"abc"` | ok |
| `ctrl_v_and_shift_insert_paste_at_the_caret_and_replace_the_selection` | ô vẫn `"ab"` | ok |
| `pasted_text_goes_through_the_single_line_filter_and_max_len` (L2) | ô `""` | ok |
| `pasting_into_a_text_area_keeps_line_breaks_and_honours_max_bytes` (L2) | ô `""` | ok |
| `a_refused_read_changes_nothing_and_stays_inside_the_ui` | đối chứng: ô vẫn `"ab"` | ok |
| `a_field_that_lost_the_focus_before_the_answer_gets_nothing` (L3) | không có lần xin đọc | ok |
| `a_field_disabled_before_the_answer_gets_nothing` (L3) | không có lần xin đọc | ok |
| `an_input_event_before_the_answer_ends_the_wait_of_the_field` | không có lần xin đọc | ok |
| `ime_composition_survives_the_clipboard_keys` | clipboard `None` | ok |
| `the_answer_reaches_the_app_when_the_app_asked` | app không nhận câu trả lời | ok |
| `the_app_writes_the_clipboard_through_ui_cx` | `Err(Unavailable)` | ok |
| `a_host_without_a_clipboard_refuses_writes_and_never_answers` | đối chứng `FakeHost`: cắt không xoá | ok |
| `fake_host_follows_the_gesture_and_focus_rules_of_the_engine` | không có câu trả lời | ok |
| `debug_output_never_contains_the_clipboard_text` (L4) | clipboard `None` | ok |
| `copy_and_paste_go_through_the_real_engine_loop` (headless thật, có font: không SKIPPED) | ô `b` không nhận gì | ok |
| `text_edit::tests::clipboard_keys_follow_the_windows_convention` | `Ctrl+C` cho `None` | ok |
| `widgets::text_input::tests::clipboard_requests_never_print_their_text` (L4) | `Debug` in `Copy("mật-khẩu-123")` | ok |

Mỗi test của một luật chặn có phần đối chứng, nên không test nào xanh ngay trên khung API.

### Đột biến

`uclip-mut-1218` trên bản sao `git archive` của `29d28bb` ngoài worktree: `python3 changes/U-CLIPBOARD/test_mutate.py`
(20 test tự kiểm, OK) rồi `python3 changes/U-CLIPBOARD/mutate.py` (mỗi đột biến: `cargo test -p macon-ui --lib --test
clipboard`, biên dịch rồi chạy), REMOTE_EXIT=0. Bản gốc xanh; **12/12 bị bắt**, 0 sống, 0 không biên dịch, 0 lỗi hạ tầng.
Dòng đầy đủ: `changes/U-CLIPBOARD/mutations.txt`.

| # | Luật | Đột biến | Test đỏ (số, ví dụ) |
|---|---|---|---|
| C1 | L1 | Cắt xoá dù ghi bị từ chối | 2: `a_cut_whose_write_is_refused_deletes_nothing` |
| C2 | L2 | Dán ghi thẳng state của ô (`TextEditState::new`), bỏ `max_len` và `on_change` | 8: `pasted_text_goes_through_the_single_line_filter_and_max_len` |
| C3 | L3 | Bỏ điều kiện "vẫn đang focus" lúc giao | 1: `a_field_that_lost_the_focus_before_the_answer_gets_nothing` |
| C4 | L3 | Bỏ cả cổng lúc giao | 2: `a_field_disabled_before_the_answer_gets_nothing` |
| C5 | L4 | `Debug` của `FakeHost` in nội dung | 1: `debug_output_never_contains_the_clipboard_text` |
| C6 | L4 | `Debug` của `ClipboardRequest` in nội dung | 1: `clipboard_requests_never_print_their_text` |
| C7 | IME | Phím clipboard chạy cả khi có preedit | 1: `ime_composition_survives_the_clipboard_keys` |
| C8 | | `Shift+Delete` không phải cắt | 2: `ctrl_x_and_shift_delete_cut_the_selection_and_send_on_change` |
| C9 | | Câu trả lời của ô vẫn tới app | 3: `ctrl_v_and_shift_insert_paste_at_the_caret_and_replace_the_selection` |
| C10 | | Ô không thôi chờ khi sự kiện input tới trước câu trả lời | 1: `an_input_event_before_the_answer_ends_the_wait_of_the_field` |
| C11 | | `TextArea` bỏ qua phím clipboard | 1: `pasting_into_a_text_area_keeps_line_breaks_and_honours_max_bytes` |
| C12 | | `Context` không chuyển yêu cầu đọc cho engine | 1: `copy_and_paste_go_through_the_real_engine_loop` |

C3 chỉ một test bắt: ở luồng của engine không gì chen giữa phím và câu trả lời, nên "mất focus giữa chừng" chỉ dựng được
bằng `UiApp::post` (test dùng `UiApp` + `FakeHost` trực tiếp và giữ câu trả lời lại).

### Ngân sách

Không có phép đo: repo không có công cụ đếm cấp phát hay bộ đo nào trong `tools/` (`tools/measure*`, `allocations` không
có; `changes/*/measure*` là công cụ riêng của WP khác, đo thời gian). Chứng minh bằng đọc mã:

- `view`, reconcile, layout, paint, rebuild, `redraw`: không dòng nào đổi.
- Mỗi sự kiện: `ends_clipboard_wait` (một `matches!`) và, với sự kiện input, hai phép gán (`Option<WidgetId>` về `None`,
  `bool`); không cấp phát.
- Mỗi phím tới một ô nhập: `clipboard_key`, chỉ so phím bổ trợ, và so chữ khi có `Ctrl` mà không `Shift`; không cấp phát.
  `UiCx` thêm một con trỏ.
- Chỉ phím clipboard mới cấp phát: chép, cắt một `String` của vùng chọn (`Context` nhận nó không chép thêm); dán một bản
  chép của câu trả lời (`PlatformEvent::TextInput` dựng cho cổng) và một trong `text_event` của cổng, như văn bản độc lập.
- Các test đếm có sẵn (`invalidation_counts`, `click_timer_budget`, `bench_text_input`, `bench_text_area`, `bench_rebuild`)
  chạy trong cổng cuối.

### Cổng

`uclip-gate-1218` trên `0334e86` (một lượt, ở cuối): `cargo fmt --check && cargo clippy --workspace --all-targets --locked
-- -D warnings && cargo check --workspace --locked && cargo build --examples --locked && RUSTDOCFLAGS="-D warnings" cargo
doc --workspace --no-deps --locked && cargo test --workspace --locked -- --skip offscreen_ && python3 -m unittest discover
-s tools -p test_*.py && python3 tools/check_boundaries.py --root . && python3 tools/generate_codemap.py --check`.
REMOTE_EXIT=0: 1495 test qua, 0 đỏ, 22 `#[ignore]` (đều có từ trước; diff không thêm cái nào), 0 dòng `SKIPPED` (test
headless chạy thật), 280 test của `tools` OK, ranh giới OK, CODEMAP khớp. Commit sau đó chỉ sửa tệp này.

## 6. Chưa kiểm

| Điều | Trạng thái |
|---|---|
| Clipboard của hệ điều hành, cửa sổ thật Windows và Linux | Chưa chạy. Chỉ `FakeHost` và clipboard trong bộ nhớ của `headless` |
| Lần ghi bị hệ điều hành từ chối, ghi khi cửa sổ không focus | Engine không báo (`Ok`), cắt xoá chữ mà clipboard không có: mất mát không ngăn được, đã ghi ở tài liệu của `UiHost::set_clipboard_text`, `UiCx::set_clipboard_text`, mục "Clipboard" của `widgets::text_input` và README |
| IME thật (Telex, Unikey, IME tiếng Nhật) với `Ctrl+V` khi đang soạn | Chỉ sự kiện giả lập. Trên Windows IME thường giữ phím trong lúc soạn (`Key::Unidentified`), nên quy tắc "có preedit thì không làm gì" có thể không bao giờ chạy |
| `Ctrl+V` khi `Key::text` khác `None` trên bố cục bàn phím thật | Engine nói `Ctrl+chữ` không sinh chữ; chưa thử với bàn phím thật |
| Clipboard rất lớn (gần 16 MiB) trong ô | Không đo thời gian chèn hay vẽ; `FakeHost` chỉ kiểm giới hạn `TooLarge` |
| Host trả lời muộn hơn engine (sau `RedrawRequested`) | Thiết kế cho phép (không xoá ô đã xin ở `RedrawRequested`), test `a_field_disabled_before_the_answer_gets_nothing` dùng đường đó; chưa có host thật nào như vậy |
