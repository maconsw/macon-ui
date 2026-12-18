# U-CLIPBOARD: chép, cắt, dán trong macon-ui (P2-b1, M1a..M1e)

Bước P2-b1 của SDK (`macon-sdk` `docs/P2-DESIGN.md`, mục 5 bảng M1a..M1e, "Rules for M1", "Why not clipboard in the
SDK", mục 7). Chủ dự án duyệt "clipboard ở UI" ngày 2026-12-17. U-ARCH-HARDEN PR 1..3 đã vào `main` (#49, #52, #53),
nên M1 không đụng mã đang chuyển. Ngoài phạm vi: M2 (`set_title`, Q8: không thêm), M3, M4, M5. Engine giữ nguyên ở
`b77f1d0`; không đổi `Cargo.toml`, `Cargo.lock`.

Mục 1..4 viết **trước** khi có mã (chữ ký trình duyệt ở PR); mục 5 trở đi ghi kết quả. Vòng sửa sau Codex uclip-r1
(mục 7) đổi luật cắt và thêm hàng chờ: các đoạn của mục 3 đã sửa theo đó, ghi "(uclip-fix1)".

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
- Cắt (uclip-fix1): `UiApp` gọi `host.set_clipboard_text(vùng chọn)`; `Err` thì dừng (không đọc, không xoá). `Ok` thì xin
  đọc lại **ngay trong cùng sự kiện** và xếp `(ô, chuỗi đã ghi, vùng chọn)` vào hàng chờ. Engine áp lệnh ghi trước lệnh
  đọc (`Context::set_clipboard_text`, runtime/context.rs:232), nên lần đọc lại xác nhận nội dung clipboard tại lúc đọc:
  lệnh ghi bị bỏ khi clipboard vốn chứa đúng chuỗi đó thì đọc lại vẫn khớp và cắt vẫn xoá, chữ vẫn có trong clipboard
  (uclip-fix4, Codex uclip-r5; test `a_dropped_cut_write_over_the_same_text_still_deletes_and_keeps_it_in_the_clipboard`).
  Khi câu trả lời tới: chỉ khi nó là `Ok(t)` với `t` **khớp từng byte** chuỗi đã ghi, ô vẫn qua cổng lúc giao (dưới đây),
  và vùng chọn chưa đổi (cùng khoảng, cùng chuỗi, không preedit) thì mới đưa ô lệnh xoá vùng chọn (`TextEvent::CutAccepted`,
  qua `respond`, nên `on_change` phát như phím Delete). Mọi trường hợp khác (`Err`, chuỗi khác, ô mất focus hay vô hiệu,
  vùng chọn đã đổi) không xoá: cắt thành chép. Chuỗi đọc lại chỉ dùng để so, không giữ, không đưa vào ô, không log.
  Giới hạn: hệ điều hành chuẩn hoá xuống dòng (`\n` thành `\r\n`) thì đọc lại khác, cắt chuỗi có xuống dòng chỉ là chép.
  Host không trả lời lần đọc (mặc định của `UiHost`) thì cắt không bao giờ xoá.
- Phím mà `Ui::on_key` đã dùng (`Handled`) không tới ô, như mọi phím khác (SDK: gắn `Ctrl+C` làm phím tắt là lấy mất
  chép).

### Câu trả lời (M1d)

- Hợp đồng (uclip-redesign, mục 8 và 9; thay hàng chờ của uclip-fix1 và uclip-fix2): câu trả lời của một lần xin đọc
  phải tới **ngay sau** sự kiện đã xin (từ uclip-fix3, mục 10: một lời gọi `UiApp::handle` cùng các `UiApp::post` sau nó
  là một sự kiện, như một `App::event`; từ uclip-fix4, mục 11: `post` nhận `EventScope` mà `handle` đó trả), trước mọi sự kiện đầu vào, hẹn giờ, đổi focus hay IME kế tiếp, như engine. Câu tới sau một sự kiện khác là **muộn**: bị bỏ, không tới ô
  nào, không tới app (dán không xảy ra, cắt không xoá, nên cắt chỉ là chép). `UiApp` không hỗ trợ host trả lời muộn. Các
  lần xin cùng sự kiện gộp làm một (engine trả một câu): việc của ô sau thay việc trước, cờ "app đã xin" cộng dồn. Trong
  lúc xử lý `ClipboardText` không chờ gì (engine bỏ lần xin đó). Đổi host và `exit` bỏ lần xin đang chờ. Câu trả lời mà
  không ai trong UI xin thì bị bỏ.
- Lần dán nhớ **đời** ô đã xin (`WidgetId`, `generation`) cho sự kiện này, rồi gọi `host.request_clipboard_text()`.
- `ClipboardText(Ok(chuỗi))` tới khi có ô đã xin: chuỗi được giao cho ô **như chữ đã chốt**, qua đúng cổng của văn bản
  độc lập (IME chốt chữ): `dispatch::text_input_event` với `focused_only`, rồi `TextEvent::Commit`, rồi
  `EditCommand::Insert`. Vì vậy bộ lọc một dòng hay nhiều dòng, `max_len`, `max_bytes` và `on_change` là của đường gõ, không
  có bản thứ hai.
- Cổng lúc giao: đời ô còn sống, ô phải **vẫn đang focus**, không vô hiệu, có vùng, trong phạm vi modal hiện tại (theo
  khung đã chốt), và cửa sổ có focus (uclip-redesign). Không đạt thì câu trả lời bị bỏ. Với câu đúng hạn không có sự kiện
  nào giữa lần xin và câu trả lời, nên cổng là lớp thứ hai.
- `Err(..)` khi có ô đã xin: bỏ, ô không đổi.
- Câu trả lời đúng hạn tới `Ui::on_platform_event` khi app đã xin trong sự kiện đó qua `UiCx::request_clipboard_text`
  (cả ô và app nhận cùng câu trả lời: engine chỉ gửi một). Có ô xin mà app không xin thì câu trả lời là của UI, không tới
  app.
- (Lịch sử.) Bản đầu nhớ một `Option<WidgetId>` và quên nó ở sự kiện kế; uclip-fix1 thay bằng hàng chờ 8 mục để hỗ trợ
  host trả lời muộn, uclip-fix2 thêm đời ô, đổi host, ranh giới `post`. Codex chặn ba vòng liền vì cùng một quyết định
  (hỗ trợ câu trả lời muộn); uclip-redesign bỏ cam kết đó (mục 8, 9).

### Luật M1 (mỗi luật một test và ít nhất một đột biến)

| # | Luật | Cách giữ |
|---|---|---|
| L1 | Cắt chỉ xoá vùng chọn khi đọc lại clipboard thấy đúng từng byte chuỗi đã ghi (uclip-fix1) | Ghi rồi xin đọc trong cùng sự kiện; xoá chỉ ở `UiApp::confirm_cut` khi `Ok` khớp, ô qua cổng, vùng chọn chưa đổi |
| L2 | Văn bản dán qua cùng bộ lọc và giới hạn như văn bản gõ | Dán là `TextEvent::Commit` qua `respond` của ô, không đường riêng |
| L3 | Ô mất focus hay bị vô hiệu giữa chừng không nhận gì | Mọi sự kiện giữa chừng làm câu trả lời muộn (bỏ); cổng `answer_gate` (đời, `text_input_event(focused_only)`, focus cửa sổ) lúc giao là lớp thứ hai |
| L4 | Nội dung clipboard không bao giờ được log | Không có lệnh in nào; `Debug` của `FakeHost` và của yêu cầu clipboard chỉ in độ dài; `ClipboardWait` không có `Debug` |
| L5 | Câu trả lời chỉ được dùng khi tới ngay sau sự kiện đã xin; câu muộn bị bỏ (uclip-redesign) | `ClipboardWait { awaiting, late }`: lần xin hết hạn ở đầu sự kiện kế; câu muộn còn nợ (`late`) bị bỏ khi tới |

(Thay ở uclip-fix1.) Bản đầu ghi "mất mát không ngăn được": engine không báo một lần ghi bị hệ điều hành từ chối, và bỏ
lệnh ghi khi cửa sổ không focus mà vẫn trả `Ok` (runtime/context.rs:226), nên cắt xoá chữ mà clipboard không có. Codex
uclip-r1 chặn điều đó; quyết định PM: dùng chính lần đọc lại trong cùng sự kiện làm xác nhận (L1 ở trên), không chờ engine
đổi. Cửa sổ không focus: lệnh ghi bị bỏ và lần đọc cùng sự kiện là `Err(NotAllowed)` (cùng cổng focus), nên không xoá.

### FakeHost và Harness (M1e)

- Clipboard trong bộ nhớ, bắt đầu rỗng. Ghi: `Unavailable` khi tắt, `TooLarge` khi dài hơn
  `MAX_CLIPBOARD_TEXT_BYTES`; cửa sổ không focus (theo `FocusChanged` cuối mà `begin_event` thấy) thì bỏ mà vẫn `Ok`.
- Đọc: chỉ khi yêu cầu được gửi trong `Key` hay `PointerButton` mà `begin_event` báo, và cửa sổ có focus; không thì
  `NotAllowed`. Rỗng: `NotText`. Tắt: `Unavailable`. Thứ tự ưu tiên (uclip-fix5, Codex uclip-r6): `NotAllowed` (xét lúc
  xin) trước `Unavailable`, `TooLarge`, `NotText` (xét lúc lấy câu trả lời), nên đọc ngoài cử chỉ khi clipboard tắt vẫn là
  `NotAllowed`. Nhiều lần xin trong một sự kiện: một câu trả lời; xin trong lúc xử lý `ClipboardText`: bỏ.
- `Harness` gọi `begin_event` trước mỗi sự kiện và giao câu trả lời (`take_clipboard_answer`) ngay sau sự kiện đó, trước
  `RedrawRequested` kế; từ uclip-fix1 cũng ngay sau `Harness::post` (lần xin từ `on_message` của `post`).
- (uclip-fix1) `FakeHost::set_clipboard_write(FakeClipboardWrite)` (và `Harness::set_clipboard_write`): `Store` (mặc định,
  đúng từng byte), `Ignore` (hệ điều hành bỏ lệnh ghi mà không báo: vẫn `Ok`, đọc lại thấy nội dung cũ), `CrLf` (mỗi `\n`
  lưu thành `\r\n`). Không đổi lỗi đồng bộ hay luật focus.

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

(Kết quả của lượt đầu, giữ làm lịch sử; hợp đồng câu trả lời đổi ở uclip-fix1, uclip-fix2 và uclip-redesign, mục 7 đến 9.)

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

Ghi chú (nhỏ của Codex uclip-r4): việc sửa tài liệu tiêu đề cửa sổ là việc **riêng**, ngoài phạm vi clipboard (§1 ghi M2
`set_title` ngoài phạm vi; việc này không thêm API nào). Nó đi cùng commit `6e72da8` (`app.rs` `//!` dòng 22, tài liệu của
`UiApp` và `run`) thay vì một commit riêng. Lịch sử đã push nên không tách lại.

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
| Lần ghi bị hệ điều hành từ chối, ghi khi cửa sổ không focus | (uclip-fix1) Cắt chỉ xoá khi đọc lại khớp. Đã kiểm bằng `FakeHost` (`Ignore`, `CrLf`, focus) và vòng headless thật (ghi rồi đọc lại cùng sự kiện, khớp, xoá). Chưa kiểm với clipboard thật: hệ điều hành ghi được mà trả lại chuỗi đã đổi (chuẩn hoá xuống dòng, mã hoá) thì cắt chỉ chép; chưa biết hệ nào làm vậy |
| Hệ điều hành ghi "thành công" một phần, hay một chương trình khác ghi đè clipboard giữa lệnh ghi và lệnh đọc của cùng sự kiện | Engine áp ghi rồi đọc liền nhau trên cùng luồng; khoảng giữa rất ngắn nhưng không bằng 0. Chương trình khác ghi đúng chuỗi đó thì cắt vẫn xoá (clipboard có chuỗi, không mất chữ); ghi chuỗi khác thì không xoá |
| IME thật (Telex, Unikey, IME tiếng Nhật) với `Ctrl+V` khi đang soạn | Chỉ sự kiện giả lập. Trên Windows IME thường giữ phím trong lúc soạn (`Key::Unidentified`), nên quy tắc "có preedit thì không làm gì" có thể không bao giờ chạy |
| `Ctrl+V` khi `Key::text` khác `None` trên bố cục bàn phím thật | Engine nói `Ctrl+chữ` không sinh chữ; chưa thử với bàn phím thật |
| Clipboard rất lớn (gần 16 MiB) trong ô | Không đo thời gian chèn hay vẽ; `FakeHost` chỉ kiểm giới hạn `TooLarge` |
| Host trả lời muộn hơn engine | (uclip-redesign) Không hỗ trợ: câu muộn bị bỏ (không dán, cắt không xoá, không tới app). Test dùng `UiApp` + `FakeHost` trực tiếp, giữ câu trả lời lại rồi giao sau các sự kiện khác; mô hình ngẫu nhiên giao đúng hạn hay muộn. Host bỏ qua một lần xin mà trả lời các lần sau: mọi câu sau bị coi là muộn tới khi đổi host (an toàn, chưa có host thật nào như vậy) |
| `App` tự cài quanh `UiApp` gọi cả `handle` và `post` trong một `App::event` | (uclip-redesign) `post` là một sự kiện: lần xin của `handle` hết hạn, câu trả lời duy nhất của engine bị bỏ; nếu cả hai cùng xin thì engine trả một câu cho hai lần xin, như host bỏ qua một lần xin: mọi câu sau bị coi là muộn (bỏ) tới khi đổi host. An toàn, đã ghi ở `UiApp::post`; `impl App for UiApp` không gặp. Chưa test với `App` tự cài |

## 7. Vòng sửa uclip-fix1 (Codex uclip-r1)

Bản review: `pm/macon-engine/results/codex-review-uclip-r1.md` (CHẶN, ba "nên sửa", một nhỏ). Đã kiểm từng mục trên mã
trước khi sửa; cả năm đúng.

| Mục | Kiểm trên mã | Sửa |
|---|---|---|
| CHẶN: cắt có thể mất chữ | `app.rs:1257` (cũ) xoá ngay khi `set_clipboard_text` trả `Ok`; `Context` trả `Ok` cả khi bỏ lệnh (không focus) và không báo lỗi ghi | L1 mới (mục 3): ghi rồi đọc lại cùng sự kiện, chỉ xoá khi khớp từng byte |
| Nên sửa: `paste_target` một `WidgetId` | `handle` xoá đích ở sự kiện input, lần xin mới ghi đè; câu trả lời muộn của A dán vào B | L5: hàng chờ `ClipboardWaits` (mục 3), bỏ `ends_clipboard_wait` |
| Nên sửa: test headless in `SKIPPED` rồi xanh | `tests/clipboard.rs:759` (cũ) `return` khi thiếu font | Engine ghim (`b77f1d0`) không có cách đưa font nhúng cho `HeadlessRunner` (`drive` luôn dùng `TextSystem::new`, font hệ thống), nên thiếu font nay là **đỏ**; test in một dòng `VERIFIED` khi chạy hết, cổng chạy `--nocapture` |
| Nên sửa: `mutate.py` tính `BỊ BẮT` trước khi đếm tổng kết | `judge_tests` trả `CAUGHT` ngay khi có test đỏ có tên | Đếm tổng kết hợp lệ (đúng `TARGETS`, mỗi cái `ok`/`FAILED`) trước mọi kết luận; thiếu hay thừa thì `LỖI HẠ TẦNG`; `BỊ BẮT` cần thêm mã thoát khác 0 và một tổng kết `FAILED` |
| Nhỏ: tài liệu `UiCx::request_clipboard_text` | Không nói lần xin trong lúc xử lý `ClipboardText` bị bỏ | Đã ghi ngoại lệ |

### Commit

| Commit | Nội dung |
|---|---|
| `5c3e9f2` | `FakeHost::set_clipboard_write(FakeClipboardWrite::{Store, Ignore, CrLf})`, `Harness::set_clipboard_write`; `Harness::post` giao câu trả lời |
| `971fa99` | Test đỏ (10 test của `tests/clipboard.rs`) và ba fixture đỏ của `test_mutate.py` |
| `60afa57` | Test canh `a_request_made_while_handling_an_answer_is_not_waited_for` (xanh cả trên mã cũ: mã cũ quên cờ ở phím kế; canh hàng chờ mới, bắt C20) |
| `345ec14` | `UiApp`: hàng chờ `ClipboardWaits`, `cut`, `confirm_cut`, `answer_gate`; tài liệu `UiHost`, `UiCx`, `text_input`; test headless đỏ khi thiếu font |
| `b2613d2` | Sửa một liên kết tài liệu của `clipboard_answer` |
| `4fb0065` | `mutate.py`: đếm tổng kết trước khi kết luận |
| `3c191a1` | Kit đột biến nhắm luật mới (20 đột biến) |
| `a623323`, `58ab146` | README, CODEMAP |

Chữ ký công khai: `tools/api_surface.py` (CODEMAP của `fa02d48` với bản mới) chỉ thêm 3 tên: `testing::FakeClipboardWrite`,
`FakeHost::set_clipboard_write`, `Harness::set_clipboard_write`; không mất tên nào. Chữ ký hai phương thức của `UiHost`
không đổi, chỉ hợp đồng trong tài liệu (cài cả hai, trả lời đúng thứ tự). Hành vi đổi: `Ctrl+X` không còn xoá với host
nhận ghi mà không trả lời đọc (`a_host_without_a_clipboard_refuses_writes_and_never_answers` đổi đối chứng theo đó), và câu
trả lời muộn sau một sự kiện input vẫn là của ô đã xin (test `an_input_event_before_the_answer_ends_the_wait_of_the_field`
thay bằng `a_late_answer_after_other_input_still_belongs_to_the_field`).

### Đỏ trước, xanh sau

Đỏ: `uclipfix1-red-1218` trên `971fa99` (`cargo test --locked -p macon-ui --test clipboard --no-fail-fast`), REMOTE_EXIT=101,
10/27 đỏ vì thiếu hành vi (khẳng định sai hay `expect` "lần cắt xin đọc lại để xác nhận"; không lỗi biên dịch).
`test_mutate.py` chạy cục bộ (Python, không cargo): 3/23 đỏ trước `4fb0065`, 23/23 sau. Xanh: `uclipfix1-green-1218` trên
`345ec14` (`cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --locked -p macon-ui --lib --test
clipboard --no-fail-fast -- --nocapture`), REMOTE_EXIT=0: lib 436 qua, `clipboard` 28 qua, dòng
`VERIFIED: copy_and_paste_go_through_the_real_engine_loop ran 21 engine events`.

| Test | Đỏ: chỗ hỏng | Xanh |
|---|---|---|
| `a_cut_whose_write_is_silently_dropped_keeps_the_selection` | cắt xoá `"abc"` dù clipboard rỗng | ok |
| `a_cut_read_back_with_other_line_breaks_only_copies` | cắt xoá dù clipboard là `ab\r\ncd` | ok |
| `a_cut_confirmed_after_the_field_lost_the_focus_keeps_the_text` | không có lần đọc xác nhận | ok |
| `a_cut_confirmed_after_the_selection_changed_keeps_the_text` | không có lần đọc xác nhận | ok |
| `two_late_cut_answers_each_confirm_only_their_own_cut` | không có lần đọc xác nhận | ok |
| `late_answers_never_paste_into_another_field` | câu của `a` dán vào `b` | ok |
| `late_answers_reach_the_field_that_asked_first` | `a` không nhận câu của nó | ok |
| `the_wait_queue_keeps_the_newest_eight_requests_in_order` | chỉ câu đầu tới ô | ok |
| `a_late_answer_after_other_input_still_belongs_to_the_field` | câu muộn tới app thay vì ô | ok |
| `a_host_without_a_clipboard_refuses_writes_and_never_answers` | host không trả lời đọc mà cắt vẫn xoá | ok |
| `two_cuts_in_a_row_each_delete_their_selection` | (xanh cả trước: hồi quy) | ok |
| `a_request_made_while_handling_an_answer_is_not_waited_for` | (xanh cả trước: canh hàng chờ) | ok |

### Đột biến

`uclipfix1-mut-1218` trên bản sao `git archive` của `3c191a1` ở `pm/tmp/uclipfix1-mut` (ngoài worktree):
`python3 changes/U-CLIPBOARD/test_mutate.py && python3 changes/U-CLIPBOARD/mutate.py`, REMOTE_EXIT=0. Tự kiểm 23/23 OK; bản
gốc xanh; **20/20 bị bắt**, 0 sống, 0 không biên dịch, 0 lỗi hạ tầng (phân loại mới: mỗi lượt đủ hai tổng kết hợp lệ).
Dòng đầy đủ: `changes/U-CLIPBOARD/mutations.txt` (thay bản 12 đột biến của `29d28bb`).

| # | Luật | Đột biến | Test đỏ (số, ví dụ) |
|---|---|---|---|
| C1 | L1 | Cắt xoá ngay khi gửi lệnh ghi, kể cả khi bị từ chối | 7: `a_cut_whose_write_is_refused_deletes_nothing` |
| C2 | L2 | Dán ghi thẳng state của ô | 13: `pasted_text_goes_through_the_single_line_filter_and_max_len` |
| C3 | L3 | Bỏ điều kiện "vẫn đang focus" lúc giao | 4: `late_answers_never_paste_into_another_field` |
| C4 | L3 | Bỏ cả cổng lúc giao | 5: `a_field_disabled_before_the_answer_gets_nothing` |
| C5 | L4 | `Debug` của `FakeHost` in nội dung | 1: `debug_output_never_contains_the_clipboard_text` |
| C6 | L4 | `Debug` của `ClipboardRequest` in nội dung | 1: `clipboard_requests_never_print_their_text` |
| C7 | IME | Phím clipboard chạy cả khi có preedit | 1: `ime_composition_survives_the_clipboard_keys` |
| C8 | | `Shift+Delete` không phải cắt | 2: `ctrl_x_and_shift_delete_cut_the_selection_and_send_on_change` |
| C9 | | Câu trả lời của ô vẫn tới app | 8: `ctrl_v_and_shift_insert_paste_at_the_caret_and_replace_the_selection` |
| C10 | L5 | Hàng chờ chỉ giữ một mục | 2: `late_answers_reach_the_field_that_asked_first` |
| C11 | | `TextArea` bỏ qua phím clipboard | 2: `pasting_into_a_text_area_keeps_line_breaks_and_honours_max_bytes` |
| C12 | | `Context` không chuyển yêu cầu đọc | 1: `copy_and_paste_go_through_the_real_engine_loop` (headless, có font) |
| C13 | L1 | Xoá ngay khi ghi `Ok`, không đợi xác nhận | 6: `a_cut_whose_write_is_silently_dropped_keeps_the_selection` |
| C14 | L1 | Bỏ so khớp chuỗi đọc lại | 2: `a_cut_read_back_with_other_line_breaks_only_copies` |
| C15 | L1 | Xoá khi lần đọc xác nhận lỗi | 1: `a_cut_whose_write_is_silently_dropped_keeps_the_selection` |
| C16 | L1, L3 | Bỏ cổng ô lúc xác nhận cắt | 1: `a_cut_confirmed_after_the_field_lost_the_focus_keeps_the_text` |
| C17 | L1 | Bỏ điều kiện vùng chọn chưa đổi | 2: `a_cut_confirmed_after_the_selection_changed_keeps_the_text` |
| C18 | L5 | Hàng đầy: bỏ mục mà không bỏ câu trả lời của nó | 1: `the_wait_queue_keeps_the_newest_eight_requests_in_order` |
| C19 | L5 | Không gộp các lần xin của một sự kiện | 1: `the_answer_reaches_the_app_when_the_app_asked` |
| C20 | L5 | Chờ cả lần xin trong lúc xử lý `ClipboardText` | 1: `a_request_made_while_handling_an_answer_is_not_waited_for` |

C12 vẫn chỉ một test bắt, và đó là test headless: nay nó đỏ khi thiếu font nên không còn xanh giả.

### Ngân sách (uclip-fix1)

Mỗi `handle`: một phép cộng và một `matches!` (`ClipboardWaits::begin_event`) thay cho `ends_clipboard_wait`; mỗi lời gọi app
có `UiCx`: một phép đọc cờ. Hàng chờ chỉ cấp phát khi có lần xin đọc (`VecDeque` lớn tới tối đa 8 mục). Cắt cấp phát thêm một
bản chép của vùng chọn (một cho host, một để so) và giữ nó tới khi câu trả lời tới.

### Cổng (uclip-fix1)

`uclipfix1-gate-1218` trên `3ad1cf2` (một lượt, ở cuối): `cargo fmt --check && cargo clippy --workspace --all-targets --locked
-- -D warnings && cargo check --workspace --locked && cargo build --examples --locked && RUSTDOCFLAGS="-D warnings" cargo
doc --workspace --no-deps --locked && cargo test --workspace --locked -- --skip offscreen_ --nocapture && python3 -m
unittest discover -s tools -p test_*.py && python3 changes/U-CLIPBOARD/test_mutate.py && python3 tools/check_boundaries.py
--root . && python3 tools/generate_codemap.py --check`. REMOTE_EXIT=0: 50 target, 1504 test qua, 0 đỏ, 22 `#[ignore]` (đều
có từ trước; diff từ `fa02d48` không thêm cái nào), 0 dòng `SKIPPED`, 0 `Traceback`; 9 dòng `panicked` đều của test kiểm
panic và báo `ok`. 280 test của `tools` OK, 23 test của `test_mutate.py` OK, ranh giới OK, CODEMAP khớp. Đầu ra của test
headless (nhờ `--nocapture`):

```text
VERIFIED: copy_and_paste_go_through_the_real_engine_loop ran 21 engine events
```

Commit sau đó chỉ sửa tệp này.


## 8. Vòng sửa uclip-fix2 (Codex uclip-r2): một mô hình trạng thái cho đích của câu trả lời

Bản review: `pm/macon-engine/results/codex-review-uclip-r2.md` (CHẶN, ba "nên sửa", hai nhỏ). Đây là vòng thứ hai cùng
**loại** lỗi (câu trả lời clipboard tới sai đích: vòng 1 `paste_target` một ô; vòng 2 ô mới cùng `WidgetId`, đổi host, ranh
giới sự kiện của `post`). Không vá từng điểm: phần này chốt **một** mô hình trạng thái đầy đủ (bảng dưới), viết **trước**
mã; mã và mô hình tham chiếu ngẫu nhiên (`src/app/clipboard_model.rs`) cùng theo bảng này.

### Kiểm từng mục trên mã (42ae699)

| Mục | Kiểm | Kết luận |
|---|---|---|
| CHẶN: câu trả lời muộn sửa ô mới cùng `WidgetId` | `FieldWait::Paste(WidgetId)`, `CutWait { id, .. }` (`app.rs:2263`, `:2271`); `answer_gate` tra `id` trong cây hiện tại. `UiRuntime::reconcile` cấp đời mới (`generation`, `runtime.rs:709`) khi widget xuất hiện lại hay bị đặt lại (đổi loại), nhưng hàng chờ không lưu đời. Cắt: ô mới cùng chuỗi, chọn hết, cùng khoảng thì `confirm_cut` xoá chữ của ô mới | Đúng |
| Nên sửa: hàng chờ sống qua đổi host | `begin_rerun` (`app.rs:968`) không đụng `clipboard`; câu trả lời đầu của host mới lấy mục cũ, hay bị nuốt ở nhánh `Answered::Dropped` | Đúng |
| Nên sửa: `post` dùng số sự kiện và cờ `answering` của `handle` trước | `post` (`app.rs:1546`) không gọi `begin_event`; `current()` so `wait.event != self.event` nên lần xin của app trong `post` gộp vào mục còn chờ của `handle` trước | Đúng |
| Nên sửa: test headless không chứng minh "ghi trước, đọc sau" | Script chép `a`, dán vào `b`, rồi cắt `b`: clipboard đã chứa đúng chuỗi trước lần cắt, nên bỏ lần ghi của cắt vẫn xanh | Đúng. Ghi chú: engine và `FakeHost` đều áp ghi trước đọc bất kể thứ tự gọi trong một sự kiện (lệnh hoãn; `FakeHost` tính câu trả lời lúc lấy), nên đảo hai lời gọi trong `UiApp::cut` là đột biến tương đương. Đột biến "đọc trước khi ghi" có nghĩa là: xin đọc ở sự kiện phím, **ghi khi câu trả lời tới** (C21) |
| Nhỏ: tài liệu `dispatch` và `Ui::on_platform_event` | `dispatch.rs:257` nói xoá "trong cùng sự kiện"; `runtime.rs:364` chỉ nêu ô xin dán | Đúng |
| Nhỏ: `mutate.py` trả tệp bằng `read_text`/`write_text(newline="\n")` | CRLF thành LF sau khi phục hồi | Đúng |

### Định danh đích và ranh giới sự kiện

- **Đích = đời widget** `Life { id, generation }` (`widget_state::canvas::Life`, `UiRuntime::life`), chụp lúc xin. Hai đời
  cùng id là hai widget khác nhau (đã là luật của canvas, `changes/U-CANVAS.md`). Câu trả lời chỉ vào ô khi
  `runtime.generation(id) == Some(generation)` **và** qua cổng lúc giao (focus, không vô hiệu, có vùng, phạm vi modal). Kiểm
  đời nằm ở **một** chỗ, `UiApp::answer_gate`, chung cho dán và xác nhận cắt.
- **Ranh giới sự kiện = mỗi lời gọi `handle` hoặc `post`** (một bộ đếm chung, `ClipboardWaits::begin_event(answering)`):
  `handle` mở sự kiện với `answering = (sự kiện là ClipboardText)`, `post` mở sự kiện với `answering = false`.
  Lý do chọn phương án này thay vì "thu hẹp hợp đồng của `post`": `post` cần `&mut UiApp` nên **không bao giờ** chạy bên
  trong `handle`; `UiApp` chỉ thấy hai lối vào này, nên "mỗi lối vào là một sự kiện" là luật duy nhất nó tự kiểm được, và
  trùng với tài liệu sẵn có của `post` ("như thể chúng cùng đến từ **một** sự kiện") và với `Harness::post` (giao câu trả
  lời ngay sau `post`). Phương án kia ("`post` thuộc `handle` trước") vẫn sai khi `post` đứng **trước** `handle` trong cùng
  sự kiện engine, và sai với host trả lời muộn (lỗi của Codex), nên không đơn giản hơn.
  Giới hạn còn lại, ghi ở tài liệu của `post` và `UiHost::request_clipboard_text`: engine trả **một** câu mỗi `App::event`;
  `App` tự cài quanh `UiApp` mà gọi cả `handle` và `post` trong một `App::event`, và **cả hai** có xin đọc, hay xin đọc
  trong `post` của `App::event` đang là `ClipboardText`, thì vi phạm hợp đồng (một câu cho hai mục, hay một mục không có
  câu): câu trả lời sau đó lệch mục. `impl App for UiApp` chỉ gọi `handle`, nên không gặp.
- **Thay ở uclip-fix3 (mục 10):** chỉ `handle` đặt ranh giới; `post` thuộc sự kiện của `handle` trước nó (một `App::event`),
  và lần xin trong `post` sau `handle(ClipboardText)` bị bỏ như engine. Giới hạn "`post` đứng trước `handle`" nêu trên vẫn
  còn (mục 10, "Chưa kiểm").

### Bảng trạng thái (thay ở uclip-redesign, mục 9)

Bảng của uclip-fix2 (hàng chờ 8 mục, số câu phải bỏ, cờ `answering`, hỗ trợ host trả lời muộn) nằm ở `c943d39`; Codex
uclip-r3 chặn nó lần thứ ba vì cùng một quyết định: **hứa hỗ trợ câu trả lời muộn**. Hợp đồng mới: câu trả lời của một lần
xin đọc phải tới **ngay sau** sự kiện đã xin (như engine, `Context::request_clipboard_text`); tới sau một sự kiện khác thì
**bị bỏ**, không tới ô nào, không tới app.

Trạng thái (`ClipboardWait` của `UiApp`): `W` = lần xin của sự kiện vừa xử lý, `None` hay `{ ô: Không | Dán(đời L) |
XácNhậnCắt(đời L, chuỗi đã ghi w, vùng chọn s), app: bool }`; `M` = số lần xin đã hết hạn mà câu trả lời chưa tới (câu
của chúng, nếu tới, là muộn); `X` = app đã thoát; `R` = lời gọi đang chạy ghi nhận lần xin (uclip-fix4, mục 11). Đời
`L = (WidgetId, generation)` như `runtime.rs`.

| Biến cố | Hành động |
|---|---|
| Mỗi `handle` (uclip-fix4) | trả một `EventScope` mới; mọi scope trước đó thành cũ |
| Đầu `handle(e)` với `e` không phải `ClipboardText` (không ở `post`: uclip-fix3, mục 10) | `W` có thì `M += 1`; `W := None` (hết hạn); `R := true` |
| Đầu `post(scope)` | `R := scope là của lần handle gần nhất và sự kiện đó không phải ClipboardText` (uclip-fix4); không gì khác: `post` không làm lần xin nào hết hạn (uclip-fix3) |
| Ô xin dán (`Ctrl+V`) | `R`: `W.ô := Dán(L)`. Xin đọc |
| Ô cắt (`Ctrl+X`): ghi `Err` | không gì (không xin đọc, không xoá) |
| Ô cắt: ghi `Ok` | `R`: `W.ô := XácNhậnCắt(L, w, s)`. Xin đọc lại trong cùng sự kiện |
| App xin (`UiCx::request_clipboard_text`) | `R`: `W.app := true`. Xin đọc (cả khi `R` tắt: lần xin tới host, không ai chờ câu của nó) |
| Đầu `handle(ClipboardText)`, trước mọi callback (`settle`, định tuyến) | `R := false`: không callback nào của lượt này (kể cả callback canvas đầu lượt) đổi được `W` hay `M`, nên các dòng dưới (chạy khi định tuyến tới câu trả lời) thấy đúng `W`, `M` của lúc câu tới. uclip-fix4: thay việc chốt `A` ở đầu `handle` của uclip-fix3 |
| `ClipboardText`, `M > 0` | `M -= 1`; `W` có thì `M += 1`, `W := None`. Bỏ câu trả lời (câu muộn của lần xin đã hết hạn) |
| `ClipboardText`, `M = 0`, `W = None` | bỏ (không ai xin) |
| `ClipboardText`, `M = 0`, `W` có | lấy `W` (`W := None`). Dán: `Ok(t)`, `L` còn sống, cổng `answer_gate` (ô focus, không vô hiệu, có vùng, phạm vi modal, cửa sổ có focus) thì `Commit(t)` qua `respond` của ô. Cắt: thêm `Ok(r)` với `r = w` từng byte, vùng chọn `= s`, chữ chọn `= w`, không preedit thì `CutAccepted`; không thì không xoá. Rồi tới app nếu `W.app` |
| Lần xin trong sự kiện `ClipboardText` (của `handle`, kể cả callback canvas đầu lượt, và của `post` với scope của nó) | không ghi (`R` tắt): engine bỏ nó, không có câu. uclip-fix4: thay `W := None` ở cuối `handle(ClipboardText)` và cuối mỗi `post` sau nó |
| Thoát (`UiCx::exit`, `CloseRequested`) | `X := true`; cuối sự kiện `W := None`, `M := 0` (engine không giao gì sau `exit`) |
| Đổi host (`begin_rerun`) | `W := None`, `M := 0`, `X := false` |

`M` không có trong quyết định PM (chỉ `W`): thiếu nó thì "A xin dán, sự kiện khác, B xin dán, câu **muộn** của A tới" dán
nội dung của A vào B (đúng lỗi r1, test `late_answers_never_paste_into_another_field`), vì câu của A tới ngay sau sự kiện
của B. Với host đúng hợp đồng, `M` luôn là 0. Giới hạn: host **bỏ** câu trả lời của một lần xin (không trả lời) thì
`M` không về 0 và mọi câu sau bị coi là muộn (dán không xảy ra, cắt chỉ chép) tới khi đổi host; an toàn, không mất chữ.

Hệ quả: giữa lần xin và câu trả lời đúng hạn không có sự kiện nào, nên ô không thể bị gỡ, đổi focus, vô hiệu, đổi vùng chọn
hay mất focus cửa sổ giữa chừng. Cổng lúc giao (`answer_gate`, so vùng chọn của cắt) là lớp thứ hai: được test bằng test
trong crate đặt lại `W` sau khi trạng thái đổi.

### Mô hình tham chiếu ngẫu nhiên (thay ở uclip-redesign)

`src/app/clipboard_model.rs`: hai ô (`a` có thể bị gỡ rồi thêm lại, hay đổi loại: đời mới), `UiApp` thật với `FakeHost`.
Sau mỗi sự kiện có xin, rig quyết định giao câu trả lời **ngay** (đúng hạn) hay giữ lại trong hàng FIFO để giao muộn. Thao
tác xen kẽ: Ctrl+V, Ctrl+A rồi Ctrl+X, giao câu cũ nhất, Tab, `post` focus/blur/xin đọc/chép từ app, gỡ/thêm và đổi loại
`a`, vô hiệu ô, IME preedit, cửa sổ mất/nhận focus (cả khi host không biết), đổi clipboard, host bỏ lệnh ghi, app xin ở
`on_key` hay khi nhận câu trả lời, app đổi chữ, đổi host. Mô hình tham chiếu: mỗi câu giữ lại mang số của sự kiện đã xin;
câu **đúng hạn** khi và chỉ khi sự kiện cuối `UiApp` xử lý là sự kiện đó. Khẳng định sau mỗi thao tác: dán chỉ vào ô đúng đời,
còn focus, không vô hiệu, cửa sổ có focus, và chỉ khi đúng hạn; cắt chỉ xoá khi cùng điều kiện và đọc lại khớp; câu muộn
không đổi chữ và không tới app; chữ không đổi ở thao tác khác; đổi host không để lại gì của host cũ.

### Kết quả (uclip-fix2)

| Commit | Nội dung |
|---|---|
| `c943d39` | Thiết kế: phần trên của mục này (bảng trạng thái, mô hình), trước mã |
| `611c29a` | Test đỏ: 4 test của `tests/clipboard.rs`, `src/app/clipboard_model.rs` (mô hình + 2 test đổi host), test headless mạnh hơn, 2 test `WithMutant` của `test_mutate.py` |
| `ae2847d` | `UiApp`: đích `Life` cho dán và cắt (kiểm ở `answer_gate`), `ClipboardWaits::begin_event(answering)` ở `handle` và `post`, `ClipboardWaits::reset` ở `begin_rerun` |
| `a4ddbfe` | Tài liệu: `dispatch` (ghi và xin đọc ở sự kiện phím, xoá khi câu trả lời tới), `Ui::on_platform_event` (quy tắc chuyển tiếp cho dán và xác nhận cắt), `UiHost::request_clipboard_text`, `text_input`, README |
| `0ac4829` | `mutate.py`: `with_mutant` lưu bằng `read_bytes`, trả bằng `write_bytes` |
| `dc0e9ff` | Kit đột biến: C4, C16 theo mã mới; thêm C21..C29 |
| `aacc35a` | CODEMAP |

Thay đổi API: không. `tools/api_surface.py` (CODEMAP của `58ab146` với bản mới): "giống nhau, 536 dòng". Chữ ký của `UiHost`,
`UiApp::post` không đổi; hợp đồng trong tài liệu đổi: mỗi lời gọi `post` là một sự kiện của hàng chờ (trước: thuộc sự kiện
engine đang chạy). Hành vi đổi: câu trả lời muộn không còn tới ô mới cùng id; đổi host bỏ các mục chờ.

#### Đỏ trước, xanh sau

Đỏ: `uclipfix2-red3-1218` trên `611c29a` (`cargo test --locked -p macon-ui --no-fail-fast --lib --test clipboard -- --nocapture
--test-threads 4`), REMOTE_EXIT=101: lib 3 đỏ, `clipboard` 3 đỏ, đều vì hành vi (không lỗi biên dịch). Hai lượt trước đó
(`red`, `red2`) không biên dịch vì lỗi của chính test (biến `field` che hàm `field`), và `red3` cho thấy mô hình lệch ở ID ô
(cây không bọc `stack` như `Form`); đã sửa trong commit đỏ (amend, chưa push), lượt `red4` (chỉ `clipboard_model`) đỏ đúng
lý do: hàng của UI `(0, 0)` khác mô hình `(1, 0)` ở bước `post xin` ngay sau một lần giao (cờ `answering` cũ). Xanh:
`uclipfix2-green-1218` trên mã của `ae2847d` + `a4ddbfe` (`cargo clippy --workspace --all-targets --locked -- -D warnings &&
cargo test --locked -p macon-ui --no-fail-fast --lib --test clipboard -- --nocapture`), REMOTE_EXIT=0: lib 439 qua,
`clipboard` 32 qua, `VERIFIED: copy_and_paste_go_through_the_real_engine_loop ran 27 engine events`.

| Test | Đỏ: chỗ hỏng | Xanh |
|---|---|---|
| `a_late_paste_answer_never_reaches_a_new_field_with_the_same_id` | ô mới cùng id nhận `"abXY"` | ok |
| `a_late_cut_answer_never_deletes_in_a_new_field_with_the_same_id` | ô mới cùng id bị xoá thành `""` | ok |
| `an_app_request_in_a_later_post_waits_for_its_own_answer` | câu trả lời của ô tới app: `[Ok("XY")]` | ok |
| `app::clipboard_model::a_host_change_forgets_a_wait_of_the_old_host` | còn mục của host cũ | ok |
| `app::clipboard_model::a_host_change_forgets_the_dropped_answers_of_the_old_host` | còn 1 câu phải bỏ của host cũ | ok |
| `app::clipboard_model::clipboard_answers_follow_the_target_model` | `seed 0x3c6f5260bfaff82c (chuỗi 2) bước 26 [post xin]` | ok |
| `a_cut_over_other_clipboard_text_writes_before_it_reads_back` | (xanh cả trước: canh C21, C22) | ok |
| `copy_and_paste_go_through_the_real_engine_loop` (sửa: gõ `!` để vùng chọn khác clipboard, rồi dán lại sau khi cắt) | (xanh cả trước: canh C21, C22) | ok |
| `test_mutate.py` `WithMutant` (2) | `AttributeError: with_mutant` (chạy cục bộ, Python) | ok |

#### Mô hình ngẫu nhiên

`clipboard_answers_follow_the_target_model`: 2.000 chuỗi x 40 bước (cộng phần giao hết ở cuối), seed gốc `0x5EED_C11B_0002`,
trọng số "giao" 2, 5, 10 xoay vòng theo chuỗi; khoảng 8 giây cùng các test lib khác trên home1. Không lỗi. Độ phủ (in bởi test):

```text
Coverage { stale_life_focused: 104, dropped_answers: 5264, host_change_waiting: 766, host_change_dropped: 185,
           post_while_waiting: 4361, pastes: 3334, cuts_confirmed: 230, cuts_refused: 623 }
```

Mô hình là một trong các test đỏ của 21/29 đột biến (lượt dưới đây): C1..C4, C9..C11, C13, C14, C16..C20, C23..C29. Không bắt
C5..C8, C12, C15, C21, C22 (in `Debug`, IME, phím, `Context`, đọc lỗi, thứ tự ghi/đọc: ngoài phạm vi đích, có test riêng).

#### Đột biến

`uclipfix2-mut-1218` trên bản sao `git archive` của `dc0e9ff` ở `pm/tmp/uclipfix2-mut` (ngoài worktree):
`python3 changes/U-CLIPBOARD/test_mutate.py && python3 changes/U-CLIPBOARD/mutate.py`, REMOTE_EXIT=0. Tự kiểm 25/25 OK; bản gốc
xanh; **29/29 bị bắt** (C1..C20 cũ, C21..C29 mới), 0 sống, 0 không biên dịch, 0 lỗi hạ tầng. Dòng đầy đủ:
`changes/U-CLIPBOARD/mutations.txt`.

| # | Đột biến mới | Test đỏ (số, ví dụ) |
|---|---|---|
| C21 | Đọc trước khi ghi: cắt xin đọc ở sự kiện phím, ghi khi câu trả lời tới | 13: `copy_and_paste_go_through_the_real_engine_loop`, `a_cut_over_other_clipboard_text_writes_before_it_reads_back` |
| C22 | Bỏ riêng lần ghi của cắt (vẫn xin đọc lại) | 13: như C21 |
| C23 | Đích dán không kiểm đời ô | 2: `a_late_paste_answer_never_reaches_a_new_field_with_the_same_id`, mô hình |
| C24 | Xác nhận cắt không kiểm đời ô | 2: `a_late_cut_answer_never_deletes_in_a_new_field_with_the_same_id`, mô hình |
| C25 | `answer_gate` bỏ kiểm đời (cả hai) | 3 |
| C26 | Đổi host giữ các mục chờ | 3: `a_host_change_forgets_a_wait_of_the_old_host`, mô hình |
| C27 | Đổi host giữ số câu phải bỏ | 2: `a_host_change_forgets_the_dropped_answers_of_the_old_host`, mô hình |
| C28 | `post` thuộc sự kiện của `handle` trước | 2: `an_app_request_in_a_later_post_waits_for_its_own_answer`, mô hình |
| C29 | `post` thừa hưởng cờ `answering` của `handle` trước | 2: như C28 |

Các đột biến cũ vẫn bị bắt, nay thường bởi nhiều test hơn (C1: 9, C2: 19, C9: 13). Đột biến tương đương, không đưa vào kit:
đảo thứ tự hai lời gọi ghi/xin đọc trong `UiApp::cut` (engine và `FakeHost` áp ghi trước đọc bất kể thứ tự gọi); bỏ
`answering = false` hay `app_asked_clipboard = false` ở đổi host (lời gọi kế luôn đặt lại).

#### Chưa kiểm (uclip-fix2)

| Điều | Trạng thái |
|---|---|
| `App` tự cài quanh `UiApp` gọi cả `handle` và `post` trong một `App::event`, cả hai xin đọc; hay xin đọc trong `post` của `App::event` đang là `ClipboardText` | Vi phạm hợp đồng đã ghi (`UiApp::post`, `UiHost::request_clipboard_text`): engine trả một câu (hay không câu nào) cho hai mục (hay một mục), các câu sau lệch mục. Không phát hiện được từ `UiApp` (không thấy ranh giới `App::event`). `impl App for UiApp` không gặp. Chưa test |
| Mô hình ngẫu nhiên không có: cửa sổ mất focus, modal, IME preedit, host tắt clipboard, `CrLf`, nhiều hơn hai ô, `max_len` | Các luật đó có test ví dụ riêng (mục 5, 7); mô hình chỉ phủ đích của câu trả lời |
| Host trả lời một phần hay sai thứ tự | Ngoài hợp đồng; mô hình chỉ có host đúng thứ tự (trễ ngẫu nhiên) |
| Clipboard hệ điều hành, cửa sổ thật | Như mục 6 |

#### Cổng (uclip-fix2)

`uclipfix2-gate-1218` trên `a672dea` (một lượt, ở cuối): `cargo fmt --check && cargo clippy --workspace --all-targets --locked
-- -D warnings && cargo check --workspace --locked && cargo build --examples --locked && RUSTDOCFLAGS="-D warnings" cargo
doc --workspace --no-deps --locked && cargo test --workspace --locked -- --skip offscreen_ --nocapture && python3 -m
unittest discover -s tools -p test_*.py && python3 changes/U-CLIPBOARD/test_mutate.py && python3 tools/check_boundaries.py
--root . && python3 tools/generate_codemap.py --check`. REMOTE_EXIT=0: 52 target, 1512 test qua, 0 đỏ, 22 `#[ignore]` (đều
có từ trước; diff từ `42ae699` không thêm cái nào), 0 dòng `SKIPPED`, 0 `Traceback`; 9 dòng `panicked` đều của test kiểm
panic và báo `ok`; một dòng `error[E0639]` là của doctest `compile_fail` (`themes::SpacingTokens::new`, báo `ok`). 280 test
của `tools` OK, 25 test của `test_mutate.py` OK, ranh giới OK, CODEMAP khớp. Đầu ra (nhờ `--nocapture`):

```text
clipboard_answers_follow_the_target_model: 2000 chuỗi x 40 bước, seed 0x5eedc11b0002: Coverage { stale_life_focused: 104, ... }
VERIFIED: copy_and_paste_go_through_the_real_engine_loop ran 27 engine events
```

Commit sau đó chỉ sửa tệp này.

## 9. Vòng thiết kế lại uclip-redesign (Codex uclip-r3): câu trả lời phải tới ngay

Codex uclip-r3 chặn lần thứ ba, lần nào cũng vì một câu trả lời muộn. Quyết định PM: bỏ hỗ trợ host trả lời muộn. Câu trả lời
phải tới ngay sau sự kiện đã xin; tới muộn thì bị bỏ. Bảng trạng thái mới ở mục 8, phần "Bảng trạng thái".

### Kiểm từng mục trên mã (add106b)

| Mục r3 | Kết luận | Cách sửa |
|---|---|---|
| Chặn: câu xác nhận cắt tới muộn vẫn xoá dù clipboard đã bị ghi đè (`app.rs:1322`, `:1338`) | Đúng. Host đọc `Ok("abc")` lúc xin, nên so từng byte vẫn khớp khi câu tới | Câu muộn bị bỏ: cắt chỉ chép, không xoá. Test `a_cut_answer_held_past_another_copy_never_deletes` |
| Nên sửa: `Ctrl+V → ImePreedit → ClipboardText` vẫn dán và huỷ preedit | Đúng. `answer_gate` không xét preedit lúc giao | `ImePreedit` là sự kiện, nên lần xin hết hạn. Test `a_paste_answer_after_an_ime_preedit_is_dropped` |
| Nên sửa: cổng lúc giao không xét focus cửa sổ | Đúng. `window_focus_lost` giữ focus của widget | `FocusChanged(false)` làm lần xin hết hạn, và `answer_gate` kiểm thêm `window_focused` (lớp thứ hai). Test `answers_after_the_window_lost_the_focus_are_dropped`, `a_paste_while_the_window_is_unfocused_gets_nothing` |
| Nhỏ: `README.md:23` nói test cần font sẽ in `SKIPPED` | Đúng. Test headless của clipboard `panic!` khi không có font, bất kể `MACON_REQUIRE_GPU` | README nêu ngoại lệ này |

### Commit

| Commit | Nội dung |
|---|---|
| `6854701` | Thiết kế: bảng trạng thái và mô hình ở mục 8, viết trước mã |
| `b6dac73` | Test đỏ: 13 test mới hoặc viết lại trong `tests/clipboard.rs`; mô hình mới `src/app/clipboard_model.rs` |
| `467cbd8` | `UiApp`: thay `ClipboardWaits` (hàng chờ 8 mục, số câu phải bỏ, `answering`) bằng `ClipboardWait { awaiting, late }`. Thêm cờ `exited`. `answer_gate` kiểm thêm focus cửa sổ |
| `b8f759a` | Tài liệu hợp đồng: `UiHost`, `UiApp`/`post`, `UiCx`, `Ui::on_platform_event`, `dispatch`, `text_input`, README |
| `f2b66d8` | README: test headless của clipboard cần font hệ thống |
| `93be9db` | Kit đột biến: bỏ C10, C18, C29; sửa C19, C20, C25..C28; thêm C30..C36 |
| `a852237`, `374fbce` | CODEMAP |
| `cc82d9f` | Tài liệu `post`: hai lần xin trong một `App::event` làm mọi câu sau thành muộn |
| `1a7c89b` | Mục 3, 5, 6 của tệp này |

Thay đổi API: chỉ đổi hợp đồng, không đổi chữ ký. So CODEMAP của `add106b` với bản mới bằng `tools/api_surface.py` cho kết
quả "giống nhau, 536 dòng". Hành vi đổi:
- câu trả lời muộn bị bỏ, kể cả với ô hay app đã xin;
- câu trả lời không ai xin không còn tới app;
- sau `exit`, không còn lần xin nào đang chờ.

Số dòng (`git diff --numstat add106b`):
- `app.rs`: +107/−132. Khối `ClipboardWaits` khoảng 118 dòng được thay bằng khối `ClipboardWait` khoảng 67 dòng.
- `clipboard_model.rs`: +421/−328. Tệp không ngắn đi (755 → 848 dòng), nhưng luật tham chiếu chỉ còn khoảng 55 dòng; phần còn lại là thao tác và rig.
- `tests/clipboard.rs`: +234/−80.
- Cả crate: +791/−561.

### Lệch so với quyết định PM

- **Thêm `M` (số câu muộn còn nợ).** PM chỉ nêu `W`. Thiếu `M` thì lỗi r1 quay lại (lý do ở mục 8). Với host đúng hợp đồng, `M` luôn bằng 0.
- **Câu muộn không tới app, kể cả khi app đã xin.** Chuyển nó cho app sẽ mở lại r2 #3: app nhận câu trả lời của ô.
- **Câu trả lời không ai xin (`W = None`) bị bỏ.** Trước đây nó được chuyển cho app.

### Đỏ trước, xanh sau

Lượt đỏ chạy trên `b6dac73`:
- `uclipre-red1-1218` (lib, lọc `clipboard`): REMOTE_EXIT=101. Mô hình đỏ ở seed `0x5eedc11b0003` (chuỗi 0, đúng hạn 30%), bước 9 [giao]: app nhận 3 câu, mô hình chỉ cho 2 (một câu muộn tới app). Ba test khác của mô hình (đổi host, cổng) xanh cả trước, vì chúng canh lớp thứ hai.
- `uclipre-red2-1218` (`--test clipboard`): REMOTE_EXIT=101, 26 qua, 13 đỏ. Cả 13 đỏ vì hành vi, không có lỗi biên dịch.

Lượt xanh `uclipre-green1-1218` (`cargo clippy ... -D warnings && cargo test --locked -p macon-ui --lib --test clipboard --
--nocapture`) cho REMOTE_EXIT=0: lib 440 qua (6 `ignore` có từ trước), `clipboard` 39 qua.

| Test | Đỏ: chỗ hỏng | Xanh |
|---|---|---|
| `a_cut_answer_held_past_another_copy_never_deletes` (r3 #1) | xoá thành `""` | ok |
| `a_paste_answer_after_an_ime_preedit_is_dropped` (r3 #2) | preedit `None`, cần `"ng"` | ok |
| `answers_after_the_window_lost_the_focus_are_dropped` (r3 #3) | `"abcXY"` | ok |
| `a_paste_while_the_window_is_unfocused_gets_nothing` | `"abXY"` | ok |
| `a_paste_answer_after_other_input_is_dropped` | `"abzXY"` | ok |
| `a_post_between_the_request_and_the_answer_makes_it_late` | `"abXY"` | ok |
| `late_answers_never_paste_into_another_field` (r1) | b nhận `"ZW"` | ok |
| `late_answers_reach_no_field_even_the_one_that_asked` | `"abXY"` | ok |
| `held_answers_of_many_presses_are_all_dropped` | `"12345678"` | ok |
| `an_app_request_in_a_later_post_never_takes_the_field_answer` (r2) | `"abXY"` | ok |
| `two_late_cut_answers_delete_nothing` | `"abc"`, cần `"abcdef"` | ok |
| `nothing_waits_for_an_answer_after_exit` | `"abXY"` | ok |
| `an_answer_nobody_asked_for_reaches_nobody` | app nhận câu | ok |
| `app::clipboard_model::clipboard_answers_follow_the_immediate_answer_model` | như trên (`red1`) | ok |

Test của r1 và r2 vẫn giữ: ô mới cùng id không nhận gì, đổi host xoá trạng thái chờ, `post` là một sự kiện.

### Mô hình ngẫu nhiên

`clipboard_answers_follow_the_immediate_answer_model` chạy 2.000 chuỗi × 40 bước, seed `0x5EED_C11B_0003`. Mỗi chuỗi giao
đúng hạn với tỉ lệ 30, 60 hay 90%, xoay vòng. Có 22 loại thao tác (mục 8). Ngoài so chữ và câu app nhận với mô hình, test
kiểm bất biến `late + awaiting.is_some() == số câu đang giữ`. Không lỗi. Độ phủ:

```text
Coverage { pastes: 1162, cuts_confirmed: 443, cuts_refused: 547, late: 6597, late_target_ready: 1730,
           late_over_newer_request: 2188, window_refused: 616, host_change_held: 318 }
```

`late_target_ready` đếm câu muộn tới khi ô đã xin vẫn sẵn sàng nhận: nếu cổng là lớp duy nhất, ô đó sẽ nhận câu. Có ba test
trắng hộp:
- `a_host_change_forgets_the_wait_of_the_old_host`
- `a_host_change_forgets_the_late_answers_of_the_old_host`
- `the_answer_gate_refuses_a_changed_target`: đặt lại `awaiting` sau khi trạng thái đổi, để thử cổng lúc giao, vì cổng không bao giờ được chạm khi host đúng hợp đồng.

### Đột biến

`uclipre-mut-1218` chạy trên bản sao `git archive` của `93be9db` ở `pm/tmp/uclipre-mut`, ngoài worktree. Lệnh:
`python3 changes/U-CLIPBOARD/test_mutate.py && python3 changes/U-CLIPBOARD/mutate.py`, REMOTE_EXIT=0. Kết quả:
- tự kiểm 25/25 OK;
- bản gốc xanh;
- **33/33 bị bắt**: 0 sống, 0 lỗi hạ tầng.

Dòng đầy đủ ở `changes/U-CLIPBOARD/mutations.txt`.

| # | Đột biến (bốn đột biến PM yêu cầu in đậm) | Test đỏ |
|---|---|---|
| C30 | **Không xoá `awaiting` ở sự kiện kế (`handle`)** | 5: `a_paste_answer_after_an_ime_preedit_is_dropped`, `a_paste_answer_after_other_input_is_dropped`, mô hình, … |
| C28 | **Như trên, ở `post`** | 3: `a_post_between_the_request_and_the_answer_makes_it_late`, `a_cut_answer_held_past_another_copy_never_deletes`, … |
| C25 | **Bỏ kiểm đời ô ở cổng** | 1: `the_answer_gate_refuses_a_changed_target` |
| C23, C24 | **Bỏ kiểm đời** riêng cho dán, riêng cho cắt | 1: như C25 |
| C31 | **Giao câu muộn** (`late == 0` → `true`) | 4: `an_app_request_in_a_later_post_never_takes_the_field_answer`, mô hình, … |
| C26 | **Đổi host giữ `awaiting`** | 1: `a_host_change_forgets_the_wait_of_the_old_host` |
| C27 | **Đổi host giữ `late`** | 2: `a_host_change_forgets_the_late_answers_of_the_old_host`, mô hình |
| C19 | Lần xin sau trong cùng sự kiện thay lần trước (app mất câu khi ô cũng xin) | 2 |
| C20 | Chờ cả lần xin trong lúc xử lý `ClipboardText` | 2 |
| C32 | Câu muộn không làm `awaiting` hết hạn | 1: mô hình |
| C33 | Cổng bỏ kiểm focus cửa sổ | 3: `a_paste_while_the_window_is_unfocused_gets_nothing`, mô hình, cổng |
| C34, C35 | `UiCx::exit` hay `CloseRequested` không bỏ lần xin | 1: `nothing_waits_for_an_answer_after_exit` |
| C36 | Câu không ai xin vẫn tới app | 2: `an_answer_nobody_asked_for_reaches_nobody`, … |

Ba đột biến cũ bị bỏ vì mã chúng nhắm đã bị xoá: C10 (hàng chờ một mục), C18 (giới hạn 8 mục) và C29 (`answering` của `post`).
Có sáu đột biến chỉ test cổng bắt: C3, C4, C17, C23, C24, C25. Điều này đúng thiết kế: khi host đúng hợp đồng, cổng chỉ là
lớp thứ hai.

### Cổng (uclip-redesign)

`uclipre-gate-1218` chạy một lượt trên `1a7c89b`, cùng lệnh với cổng của uclip-fix2 ở mục 8. Kết quả REMOTE_EXIT=0:
- 51 dòng `test result`: 1520 qua, 0 đỏ;
- 22 `ignored`, đều có từ trước: diff từ `add106b` không thêm `#[ignore]` nào;
- 0 dòng `SKIPPED`, 0 `FAILED`, 0 `Traceback`;
- 9 dòng `panicked`, đều của test kiểm panic và đều báo `ok`;
- một dòng `error[E0639]`, của doctest `compile_fail` `themes::SpacingTokens::new`, báo `ok`;
- `tools`: 280 test OK; `test_mutate.py`: 25 OK;
- ranh giới OK, CODEMAP khớp.

Đầu ra:

```text
clipboard_answers_follow_the_immediate_answer_model: 2000 chuỗi x 40 bước, seed 0x5eedc11b0003: Coverage { pastes: 1162, ... }
VERIFIED: copy_and_paste_go_through_the_real_engine_loop ran 27 engine events
```

### Chưa kiểm (uclip-redesign)

| Điều | Trạng thái |
|---|---|
| Clipboard hệ điều hành, cửa sổ thật | Như mục 6. Chỉ có `FakeHost` và vòng headless của engine |
| `App` tự cài gọi cả `handle` và `post` trong một `App::event`, cả hai có xin | Đã ghi trong tài liệu: mọi câu sau bị coi là muộn tới khi đổi host. Mất dán, không mất chữ. Chưa test |
| Host bỏ một câu trả lời (không trả lời) | Như dòng trên. Mô hình có câu bị giữ lâu: mọi câu sau là muộn tới khi giao hết hay đổi host (`host_change_held`). Chưa thử với host thật |
| Cổng focus cửa sổ trên host thật | Chỉ chạm tới khi host trả lời trong lúc cửa sổ không có focus. Đã test bằng `FakeHost` |

## 10. Vòng sửa uclip-fix3 (Codex uclip-r4): ranh giới sự kiện chốt trước callback, `post` không đặt ranh giới

Chủ dự án chọn sửa tiếp đường "ứng dụng tự xin đọc" (giữ đủ M1b). Bảng trạng thái ở mục 8 đã sửa theo mục này.

### Kiểm từng mục trên mã (3921c90)

| Mục r4 | Kết luận | Cách sửa |
|---|---|---|
| Chặn: trong lượt `ClipboardText`, `handle` gọi `settle` trước khi lấy `Awaiting`; callback canvas còn chờ (lần `settle` trước chạm giới hạn) gọi `request_clipboard_text`, `note_app_clipboard` đặt `app = true`, nên câu trả lời tới app dù app chưa xin ở sự kiện trước (`app.rs:1100–1112`, `:1402–1412`, `:1647–1655`) | Đúng. Test `a_request_from_a_pending_canvas_callback_never_takes_the_answer` tái hiện: app nhận `Ok("XY")` không xin | `ClipboardWait::begin_event` ở **đầu** `handle`, trước `settle` và định tuyến: `ClipboardText` chốt lần xin mà nó trả lời vào `answer`; `clipboard_answer` lấy `answer`. Lần xin trong lượt `ClipboardText` (kể cả callback đầu lượt) không được ghi nhận: bị xoá ở `end_event`, như engine bỏ nó |
| Nên sửa: `post` gọi `expire()` trong khi engine gộp các lần xin theo một `App::event`; `handle` xin rồi `post` thì câu trả lời bị bỏ; cả hai xin thì còn `late > 0` và mọi lần đọc sau bị bỏ (`app.rs:1579–1594`, `host.rs:107–120`). `Rig::post` mở một sự kiện host riêng | Đúng. Test headless qua `App` tự cài (`handle_then_post_in_one_engine_event_share_one_answer`) đỏ: ca (a) mất lần dán thứ hai | Chỉ `handle` đặt ranh giới; `post` không gọi `expire`, lần xin của nó cộng vào lần xin của sự kiện đang chạy (sự kiện của `handle` trước nó). Cờ `answering` giữ tới `handle` kế: lần xin trong `post` sau `handle(ClipboardText)` bị bỏ như engine. Mô hình: `Rig::handle_post` gọi `handle` rồi `post` trong **một** sự kiện host |
| Nên sửa: `judge_tests` đếm `test result:` trên cả log; hai tổng kết của cùng một target cộng target kia chết vẫn thành `BỊ BẮT` (`mutate.py:261–276`) | Đúng. Fixture mới đỏ trên mã cũ (`BỊ BẮT` thay vì `LỖI HẠ TẦNG`) | Mỗi target một lệnh `cargo test` riêng (`TARGETS = {lib, clipboard}`); `judge_target` đòi đúng một tổng kết khớp mã thoát của chính target đó |
| Nhỏ: `FakeClipboardWrite::Ignore` khi clipboard vốn chứa đúng vùng chọn: cắt vẫn xoá vì đọc lại khớp (`host.rs:95–100`, `testing/host.rs:412–428`, `README.md:147`) | Đúng, và an toàn: chữ vẫn có trong clipboard. Tài liệu nói sai ("đọc thấy chuỗi vừa ghi chỉ khi ghi thành công") | Tài liệu (`UiHost::set_clipboard_text`, `UiApp::cut`, `FakeClipboardWrite::Ignore`, `text_input`, README) nói: đọc lại xác nhận nội dung clipboard tại lúc đọc. Test `a_dropped_cut_write_over_the_same_text_still_deletes_and_keeps_it_in_the_clipboard` chốt hành vi (xanh cả trên mã cũ: không phải test đỏ) |
| Nhỏ: commit `6e72da8` gộp định tuyến clipboard với việc sửa tài liệu tiêu đề cửa sổ | Đúng | Không tách lịch sử (đã push); ghi rõ ở mục 5 rằng việc sửa tài liệu tiêu đề là việc riêng, ngoài phạm vi clipboard |

### Ranh giới sự kiện (thay phần "Ranh giới sự kiện" của mục 8)

- Một sự kiện = một lời gọi `UiApp::handle` cùng các `UiApp::post` sau nó, tới `handle` kế tiếp; với `Context` là một
  `App::event` của `App` tự cài gọi `handle` rồi `post`. `impl App for UiApp` chỉ gọi `handle`.
- Đầu `handle`, trước mọi callback: `begin_event(answering)`. `answering`: `answer := answered()` (lần xin của sự kiện
  trước, hay `None` nếu muộn hay không ai xin). Không: `expire()`.
- Cuối `handle` và cuối mỗi `post`: `end_event` xoá lần xin ghi trong sự kiện `ClipboardText` (engine bỏ nó), quên hết sau `exit`.
- Mục 8 đã bác phương án "`post` thuộc `handle` trước" vì nó sai khi `post` đứng **trước** `handle` trong cùng `App::event`.
  Hướng PM của vòng này: ranh giới chỉ do `handle` đặt ra. Giới hạn "`post` trước `handle`" được xử lý bằng API ở
  uclip-fix4 (mục 11): `post` nhận `EventScope` mà `handle` trả.

### Commit

| Commit | Nội dung |
|---|---|
| `863cab2` | Test đỏ: `a_request_from_a_pending_canvas_callback_never_takes_the_answer`, `handle_then_post_in_one_event_share_one_answer` (FakeHost), `handle_then_post_in_one_engine_event_share_one_answer` (headless, `App` tự cài); viết lại `a_post_between_the_request_and_the_answer_makes_it_late` thành `a_post_after_the_request_in_the_same_event_keeps_the_answer`; `post_ask` và `a_cut_answer_held_past_another_copy_never_deletes` dùng `post` ở một sự kiện sau; mô hình: `Rig::handle_post`, `post` trong cùng sự kiện ở `chord` và ở câu trả lời |
| `d29ac80` | Fixture đỏ của `test_mutate.py` (hai tổng kết cùng target, target kia chết) |
| `fa59804` | `UiApp`: `ClipboardWait::{begin_event, answering, answer}`; `post` bỏ `expire`. Tài liệu: `UiHost::request_clipboard_text`, `UiApp::post`, `UiCx::request_clipboard_text`, `text_input`, `Harness::post`, README |
| `320a71c` | `mutate.py`: mỗi target một lệnh, `judge_target`; `test_mutate.py` theo dạng mới (28 test) |
| `e43c53c` | Kit đột biến: bỏ C28 (mã của nó đã bị xoá); sửa C20, C30; thêm C37, C38, C39 |
| `c058b6d` | Mục 4: test `Ignore` trên cùng chuỗi, tài liệu đọc lại |
| `259d5cc` | CODEMAP |
| `6ba9beb` | Mô hình: `post` ngẫu nhiên ở `chord` chỉ trong chuỗi ngẫu nhiên (lượt đột biến đầu: C17 sống vì `post` ngẫu nhiên đổi focus trong `the_answer_gate_refuses_a_changed_target`) |
| `e243f98` | C30: giữ dấu `}` (lượt đột biến đầu: C30 không biên dịch) |

Thay đổi API: không đổi chữ ký. `tools/api_surface.py` (CODEMAP của `3921c90` với bản mới): "giống nhau, 536 dòng"; diff
từ `3921c90` không đổi dòng `pub` nào. Hành vi đổi: `post` sau `handle` thuộc cùng sự kiện (câu trả lời của sự kiện gộp
đúng hạn, tới cả ô lẫn app đã xin); lần xin trong `post` sau `handle(ClipboardText)` bị bỏ; lần xin do callback đầu lượt
`ClipboardText` không nhận câu đang xử lý.

Số dòng (`git diff --numstat 3921c90`): `app.rs` +62/−41, `clipboard_model.rs` +76/−37, `tests/clipboard.rs` +354/−26,
`mutate.py` +78/−43, `test_mutate.py` +54/−31; cả `crates` +511/−117.

### Đỏ trước, xanh sau

Lượt đỏ `uclip-fix3-red1` trên `863cab2` (`cargo test --locked -p macon-ui --no-fail-fast --lib --test clipboard`):
REMOTE_EXIT=101; lib 439 qua, 1 đỏ; `clipboard` 38 qua, 4 đỏ. Cả 5 đỏ vì hành vi, không lỗi biên dịch.

| Test | Đỏ: chỗ hỏng | Xanh |
|---|---|---|
| `a_request_from_a_pending_canvas_callback_never_takes_the_answer` (r4 chặn) | `asked_before false`: app nhận `[Ok("XY")]`, cần `[]` | ok |
| `a_post_after_the_request_in_the_same_event_keeps_the_answer` | `"ab"`, cần `"abXY"` | ok |
| `handle_then_post_in_one_event_share_one_answer` | (a) `"ab"`, cần `"abXY"` | ok |
| `handle_then_post_in_one_engine_event_share_one_answer` (headless) | (a) `[A("abab")]`, cần `[A("abab"), A("ababab")]` | ok |
| `app::clipboard_model::clipboard_answers_follow_the_immediate_answer_model` | seed `0x5eedc11b0003` chuỗi 0 bước 11 [giao] sau `+post focus`: UI chờ 1, host giữ 0 | ok |

`test_mutate.py` trên `d29ac80`: 26 test, 1 đỏ (`test_two_summaries_of_one_target_with_the_other_target_dead_is_not_caught`:
`BỊ BẮT` thay vì `LỖI HẠ TẦNG`).

Lượt xanh `uclip-fix3-green1` trên cây của `fa59804` (`... --lib --test clipboard -- --nocapture`): REMOTE_EXIT=0; lib 440
qua (6 `ignore` có từ trước), `clipboard` 42 qua.

### Mô hình ngẫu nhiên

2.000 chuỗi × 40 bước, seed `0x5EED_C11B_0003`. Mới: mỗi sự kiện là một `App::event` (`handle`, rồi có khi `post`); Ctrl+V,
Ctrl+A, Ctrl+X, Tab có 25% kèm `post` (xin đọc, đổi focus hay chép) trong cùng sự kiện; câu trả lời có khi kèm `post` xin
đọc (`ask_in_answer_post`). Bất biến `late + awaiting.is_some() == số câu host giữ` kiểm sau mỗi thao tác. Không lỗi:

```text
Coverage { pastes: 1059, cuts_confirmed: 601, cuts_refused: 633, late: 7694, late_target_ready: 1539,
           late_over_newer_request: 2833, window_refused: 414, host_change_held: 507, merged_timely: 660, answer_posts: 983 }
```

`merged_timely`: câu đúng hạn của sự kiện mà ô xin ở `handle` và app `post` trong cùng sự kiện. `answer_posts`: `App::event`
của câu trả lời có `post` xin đọc.

### Đột biến

Lượt đầu `uclip-fix3-mut1` trên bản sao `git archive` của `c058b6d` ở `pm/tmp/uclip-fix3-mut`: REMOTE_EXIT=1, 33/35 bị
bắt; C17 **sống** (mô hình mới chèn `post` ngẫu nhiên vào `chord` của cả test tất định `the_answer_gate_refuses_a_changed_target`,
`post` đổi focus nên cổng chặn vì lý do khác), C30 **không biên dịch** (chỗ thay xoá mất `}`). Sửa ở `6ba9beb`, `e243f98`;
`uclip-fix3-mut2` (chỉ C17, C30) trên bản sao của `e243f98`: cả hai bị bắt.

Lượt đầy đủ `uclip-fix3-mut3` trên bản sao `git archive` của `e243f98` ở `pm/tmp/uclip-fix3-mut2`, ngoài worktree. Lệnh:
`python3 changes/U-CLIPBOARD/test_mutate.py && python3 changes/U-CLIPBOARD/mutate.py`, REMOTE_EXIT=0:
- tự kiểm 28/28 OK;
- bản gốc xanh (mỗi target một lệnh, mỗi target đúng một tổng kết);
- **35/35 bị bắt**: 0 sống, 0 không biên dịch, 0 lỗi hạ tầng.

Dòng đầy đủ ở `changes/U-CLIPBOARD/mutations.txt`. Đột biến mới hay đổi:

| # | Đột biến | Test đỏ |
|---|---|---|
| C37 | **Lấy lần xin của câu trả lời sau `settle` đầu lượt `ClipboardText`** (bỏ `answer := answered()` ở `begin_event`, `clipboard_answer` gọi `answered()`) | 1: `a_request_from_a_pending_canvas_callback_never_takes_the_answer` |
| C38 | **`post` làm lần xin của sự kiện đang chạy hết hạn** (`expire()` ở đầu `post`) | 4: `a_post_after_the_request_in_the_same_event_keeps_the_answer`, `handle_then_post_in_one_event_share_one_answer`, `handle_then_post_in_one_engine_event_share_one_answer`, mô hình |
| C39 | Chờ lần xin trong `post` sau `handle(ClipboardText)` (`post` không gọi `end_event`) | 3: hai test `handle_then_post_*` (ca d), mô hình |
| C30 | Không làm lần xin hết hạn ở `handle` kế (sửa chỗ thay theo `begin_event`) | 8 |
| C20 | Chờ cả lần xin trong lúc xử lý `ClipboardText` (sửa chỗ thay theo `self.answering`) | 4 |

C28 cũ ("`post` không làm lần xin của sự kiện trước hết hạn") bị bỏ: hành vi đó nay là mã đúng; C38 là đột biến ngược của nó.

### Cổng (uclip-fix3)

`uclip-fix3-gate` chạy một lượt trên cây của `e243f98` (mã cuối; chỉ tệp này và `mutations.txt` đổi sau đó): `cargo fmt
--all --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo check --workspace --locked && cargo
build --workspace --examples --locked && RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked && cargo test
--workspace --locked -- --skip offscreen_ --nocapture && python3 -m unittest discover -s tools -p "test_*.py" && python3
changes/U-CLIPBOARD/test_mutate.py && python3 tools/check_boundaries.py --root . && python3 tools/generate_codemap.py
--check`. Kết quả REMOTE_EXIT=0:
- 52 dòng `test result`: 1524 qua, 0 đỏ;
- 22 `ignored`, đều có từ trước: diff từ `3921c90` không thêm `#[ignore]` nào;
- 0 dòng `SKIPPED`, 0 `FAILED`, 0 `Traceback`;
- 9 dòng `panicked`, đều của test kiểm panic và đều báo `ok`;
- một dòng `error[E0639]`, của doctest `compile_fail` `themes::SpacingTokens::new`, báo `ok`;
- `tools`: 280 test OK; `test_mutate.py`: 28 OK;
- "Ranh giới kiến trúc: OK", CODEMAP khớp.

```text
clipboard_answers_follow_the_immediate_answer_model: 2000 chuỗi x 40 bước, seed 0x5eedc11b0003: Coverage { pastes: 1059, ... }
VERIFIED: copy_and_paste_go_through_the_real_engine_loop ran 27 engine events
VERIFIED: handle_then_post_in_one_engine_event_share_one_answer ran 4 headless engine loops
```

### Chưa kiểm (uclip-fix3)

| Điều | Trạng thái |
|---|---|
| Clipboard hệ điều hành, cửa sổ thật | Như mục 6. Chỉ có `FakeHost` và vòng headless của engine |
| `App` tự cài gọi `post` **trước** `handle` trong cùng `App::event`; `post` ở một `App::event` không có `handle` | Thay bằng API ở uclip-fix4 (mục 11): `post(scope, ..)` nhận `EventScope` mà `handle` của chính `App::event` đó trả, nên không gọi được `post` trước `handle` mà không giữ scope của một `App::event` trước; `post` với scope không phải của lần `handle` gần nhất không ghi nhận lần xin; xin đọc trong `post` ở `App::event` không có `handle` không được hỗ trợ (tài liệu của `UiApp::post`) |
| Host bỏ một câu trả lời (không trả lời) | Như uclip-redesign: mọi câu sau là muộn tới khi đổi host. Chưa thử với host thật |
| Callback canvas còn chờ ở đầu sự kiện **khác** `ClipboardText` | Không đổi ở vòng này: lần xin của chúng thuộc sự kiện đó (đúng với engine, vì engine gộp theo `App::event`) |

## 11. Vòng sửa uclip-fix4 (Codex uclip-r5): `post` nhận scope của `handle`

Chủ dự án duyệt đổi API công khai ngày 2026-12-18, đúng ba chữ ký dưới đây, không thêm gì khác:

```rust,ignore
// macon_ui::app (app.rs)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventScope { /* mờ: không có hàm dựng công khai, không #[must_use] */ }
pub fn handle(&mut self, event: PlatformEvent, host: &mut dyn UiHost) -> EventScope;            // trước: ()
pub fn post(&mut self, scope: EventScope, messages: impl IntoIterator<Item = A::Msg>, host: &mut dyn UiHost); // trước: post(messages, host)
```

### Kiểm từng mục trên mã (6208d50)

| Mục r5 | Kết luận | Cách sửa |
|---|---|---|
| Chặn: `handle(Ctrl+V)` để lại lần xin của ô; `App` tự cài gọi `post([xin đọc])` **trước** `handle(ClipboardText)`; `note_app_clipboard` đặt `app = true` trên chính lần xin của ô, rồi `handle(ClipboardText)` giao câu trả lời cho app (`app.rs:248`, `:1101`, `:1590`) | Đúng, kiểm bằng đọc mã (không chạy test trên mã cũ: API cũ không có scope) | API mới: `post` cần scope mà chỉ `handle` trả, nên `post` trước `handle` của cùng `App::event` không viết được nếu `App` không giữ scope của một `App::event` trước. Test `a_post_records_a_clipboard_request_only_in_the_scope_of_the_latest_handle` (a), (b), (c). **Còn lại**: `App` giữ scope của sự kiện trước rồi `post` với nó trước `handle(ClipboardText)` thì scope đó vẫn là của lần `handle` gần nhất, `UiApp` không phân biệt được với `post` hợp lệ và lỗi cũ vẫn xảy ra. Tài liệu của `UiApp::post` gọi đó là sai hợp đồng mà `UiApp` không phát hiện được |
| Nên sửa: `post` xin đọc trước `handle(Ctrl+V)` trong **một** `App::event`: `handle` làm lần xin hết hạn (`late += 1`), engine gộp hai lần xin thành một câu, `late` lệch 1 mãi (`app.rs:1101`, `:1590`) | Đúng, kiểm bằng đọc mã | Như trên: không có scope trước `handle` thì không gọi được `post`. Cùng giới hạn khi `App` giữ scope cũ. Mục "Chưa kiểm" của mục 10 thay bằng mô tả API |
| Nhỏ: mục 3 nói "đọc thấy chuỗi vừa ghi chỉ khi hệ điều hành ghi được" (`changes/U-CLIPBOARD.md:83`) | Đúng: test `a_dropped_cut_write_over_the_same_text_still_deletes_and_keeps_it_in_the_clipboard` và README nói khác | Mục 3: lần đọc lại xác nhận nội dung clipboard tại lúc đọc |
| Nhỏ: README chỉ nêu một test headless cần font; `run_wrapped` (của `handle_then_post_in_one_engine_event_share_one_answer`) cũng `panic!` khi `Error::Font` (`README.md:23`, `tests/clipboard.rs:1640`) | Đúng. `grep Error::Font` trong `tests/`: chỉ hai test này panic; `app_headless`, `canvas_textgen`, `engine_contract`, `headless_scripted` in `SKIPPED` | README nêu cả hai |
| Nhỏ: commit `6e72da8` lẫn sửa tài liệu `Context::set_title` | Đúng, đã ghi ở mục 5, đã push | Không làm gì thêm |

### Thiết kế

- `UiApp::scope: u64` tăng ở đầu mỗi `handle` (`wrapping_add`), không đặt lại (kể cả `begin_rerun`, `exit`): scope cũ không
  trùng scope mới. `handle` trả `EventScope { event: scope }`.
- `ClipboardWait::recording`: lời gọi đang chạy ghi nhận lần xin. `begin_event(answering)`: `recording := !answering`;
  `begin_post(current)`: `recording := current && !answering`, với `current` = scope của `post` là của lần `handle` gần
  nhất. `ask()` trả `None` khi `recording` tắt: lần xin của ô hay app không được ghi, nhưng lệnh đọc vẫn tới host.
- Xoá: nhánh `answering` của `end_event` (`W := None` cuối `handle(ClipboardText)` và cuối mỗi `post` sau nó), vì lượt đó
  không ghi gì; trường `answer` (chốt lần xin ở đầu `handle(ClipboardText)`, uclip-fix3), vì `recording` tắt từ đầu lượt đó
  nên không callback nào đổi được lần xin trước khi `clipboard_answer` gọi `answered()`. Lượt đột biến đầu cho thấy điều
  này: C37 (bỏ việc chốt) sống. `post` không gọi `expire` (như uclip-fix3).
- Test trong crate gọi `post` qua `UiApp::last_scope()` (`#[cfg(test)]`, `pub(crate)`); test tích hợp giữ scope mà `handle`
  trả (`step`, `frame`, `tab`, `button`, `bare_click` trả scope; `Harness`, `Sut`, `Sim`, `Run` lưu scope của lần `handle`
  cuối). `Harness::post` dùng scope của lần `handle` cuối, như trước (`post` thuộc sự kiện đó).
- Test biên dịch-thất-bại: doctest `compile_fail,E0451` ở `EventScope` (dựng scope bằng struct literal: trường riêng tư).
  Không thêm công cụ (repo không có trybuild).
- Không hỗ trợ: xin đọc trong `post` ở một `App::event` không gọi `handle` (không có scope của nó). Ghi ở tài liệu của
  `UiApp::post`, `UiHost::request_clipboard_text`, README.

### Commit

| Commit | Nội dung |
|---|---|
| `7ce322b` | Test đỏ: `a_post_records_a_clipboard_request_only_in_the_scope_of_the_latest_handle`; `step`, `event_with_post`, `ctrl_v_scoped`, `ctrl_x_scoped`, `replace_a`, `Wrapper` dùng scope; mô hình: `post` với scope hiện tại hay cũ (`stale_scopes`), `Want`, ba bộ đếm mới |
| `e3ef694` | `EventScope`, `handle -> EventScope`, `post(scope, ..)`, `ClipboardWait::{recording, begin_post}`, `ask() -> Option`; bỏ nhánh `answering` của `end_event`; `Harness` lưu scope; mọi chỗ gọi `post` trong crate và `tests/`; tài liệu (`UiApp::post`, `UiCx::request_clipboard_text`, `UiHost::request_clipboard_text`, `text_input`, README "Known limits") |
| `2654f1c` | README: hai test headless cần font |
| `a422ea8` | Kit đột biến: C20, C38, C39 theo mã mới; thêm C40, C41, C42 |
| `a37e1ba` | CODEMAP |
| `d7a82d6` | Mục 3: đọc lại xác nhận nội dung clipboard tại lúc đọc |
| `b271332` | Bỏ trường `answer` (thừa vì `recording`), `clipboard_answer` gọi `answered()` |
| `d0ccbd9` | Kit đột biến: bỏ C37 (mã của nó đã bị xoá), C30 theo `begin_event` mới |
| `07dcf39` | CODEMAP |

### API

`python tools/api_surface.py` (CODEMAP của `6208d50` với bản mới), theo tên: `API công khai (tên) lệch 1 dòng: + item app
EventScope` (công cụ chỉ so tên). Chữ ký: `cargo doc --no-deps --locked -p macon-ui` rồi `tools/rustdoc_surface.py` trên
bản sao `git archive` của `6208d50` (`uclip-fix4-surf-old`) và của `d7a82d6` (`uclip-fix4-surf-new`, cùng API với HEAD:
`b271332` chỉ đổi mã riêng tư), REMOTE_EXIT=0 cả hai; `diff` chỉ có:

```text
> all.html | mục | app::EventScope
> app/index.html | mục | EventScope
> app/struct.EventScope.html | decl | pub struct EventScope { /* private fields */ }
> app/struct.EventScope.html | impl Clone / Copy / Debug / Eq / PartialEq for EventScope (+ trait tự động và blanket)
< ... | pub fn handle(&mut self, event: PlatformEvent, host: &mut dyn UiHost)
> ... | pub fn handle( &mut self, event: PlatformEvent, host: &mut dyn UiHost, ) -> EventScope
< ... | pub fn post( &mut self, messages: impl IntoIterator<Item = A::Msg>, host: &mut dyn UiHost, )
> ... | pub fn post( &mut self, scope: EventScope, messages: impl IntoIterator<Item = A::Msg>, host: &mut dyn UiHost, )
```

(`diff` có 67 dòng `app/struct.EventScope.html`; ở đây gộp thành hai dòng.)

### Đỏ trước, xanh sau

- `uclip-fix4-red1` trên `7ce322b` (`cargo test --locked -p macon-ui --no-fail-fast --lib --test clipboard`): REMOTE_EXIT=101.
  Đỏ là lỗi biên dịch, vì test dùng API chưa có: `E0432` (`EventScope` không có, ở test và mô hình), 9 `E0061` (`post` hai
  tham số), 2 `E0277` (`handle` trả `()`). Đổi chữ ký thì không có lượt đỏ theo hành vi trước khi có API.
- `uclip-fix4-green1` (clippy mọi target, rồi test lib và `clipboard`): REMOTE_EXIT=101, `E0308` ở `tests/scroll.rs` (hàm
  `button` còn dấu `;`, lỗi của tôi khi đổi chỗ gọi). Sửa trước commit.
- `uclip-fix4-green2` trên cây của `e3ef694`: REMOTE_EXIT=0; clippy sạch; lib 440 qua (6 `ignore` có từ trước),
  `clipboard` 44 qua, gồm test mới.

### Mô hình ngẫu nhiên

2.000 chuỗi × 40 bước, seed `0x5EED_C11B_0003`. Mới: `post` (ở `chord` và ở `post_msg`) dùng scope cũ 30% trong chuỗi ngẫu
nhiên (`stale_scopes`): thông điệp vẫn chạy (đổi focus, chép), lần xin đọc tới host nhưng mô hình không cho app nhận câu.
Thông điệp xin đọc chỉ dùng scope cũ khi host không giữ câu nào, và câu mà UI không chờ được giao ngay (host đúng hợp
đồng): câu của lần xin chỉ có ở host mà tới muộn, sau một câu khác, thì UI không phân biệt được (giới hạn dưới đây). Bất
biến `late + awaiting.is_some() == số câu host giữ` kiểm sau mỗi thao tác. Không lỗi:

```text
Coverage { pastes: 945, cuts_confirmed: 572, cuts_refused: 663, late: 6605, late_target_ready: 1583,
           late_over_newer_request: 2162, window_refused: 629, host_change_held: 575, merged_timely: 382,
           answer_posts: 1010, stale_posts: 6515, stale_asks: 1771, stale_merged_timely: 106 }
```

`stale_posts`: `post` với scope cũ; `stale_asks`: trong đó xin đọc; `stale_merged_timely`: câu đúng hạn của sự kiện mà ô
xin ở `handle` và app xin ở `post` với scope cũ (chỉ ô nhận). Cả ba được khẳng định > 0, cùng `merged_timely`,
`answer_posts`.

### Đột biến

Lượt đầu `uclip-fix4-mut1` trên bản sao `git archive` của `d7a82d6` ở `pm/tmp/uclip-fix4/mut` (ngoài worktree), lệnh
`python3 changes/U-CLIPBOARD/test_mutate.py && python3 changes/U-CLIPBOARD/mutate.py`: REMOTE_EXIT=1, 37/38 bị bắt, **C37
sống**. C37 bỏ việc chốt lần xin ở đầu `handle(ClipboardText)`; với `recording` tắt từ đầu lượt đó, việc chốt không còn đổi
hành vi (đột biến tương đương). Mã đó bị xoá ở `b271332`, C37 bỏ ở `d0ccbd9` (như C28 ở mục 10); C30 sửa chỗ thay theo
`begin_event` mới.

Lượt đầy đủ `uclip-fix4-mut2` trên bản sao `git archive` của `07dcf39` ở `pm/tmp/uclip-fix4/mut2`, cùng lệnh, REMOTE_EXIT=0:
- tự kiểm 28/28 OK;
- bản gốc xanh;
- **37/37 bị bắt**: 0 sống, 0 không biên dịch, 0 lỗi hạ tầng.

Dòng đầy đủ ở `changes/U-CLIPBOARD/mutations.txt`. Đột biến mới hay đổi:

| # | Đột biến | Test đỏ |
|---|---|---|
| C40 | **`post` bỏ kiểm scope hiện tại** (`begin_post(true)`) | 2: `a_post_records_a_clipboard_request_only_in_the_scope_of_the_latest_handle`, mô hình |
| C41 | **`handle` không phát scope mới** (bỏ `scope += 1`) | 2: như C40 |
| C42 | **Lần xin không được ghi nhận vẫn ghi vào lần xin đang chờ** (`ask()` bỏ kiểm `recording`: `post` với scope cũ ghi vào lần xin của ô như trước) | 6: test mới, `a_request_from_a_pending_canvas_callback_never_takes_the_answer`, `a_request_made_while_handling_an_answer_is_not_waited_for`, hai test `handle_then_post_*`, mô hình |
| C20 | Chờ cả lần xin trong lúc xử lý `ClipboardText` (`recording := true` ở `begin_event`) | 3: `a_request_from_a_pending_canvas_callback_never_takes_the_answer`, `a_request_made_while_handling_an_answer_is_not_waited_for`, mô hình |
| C39 | Chờ lần xin trong `post` sau `handle(ClipboardText)` (`begin_post`: `recording := current`) | 4: test mới, hai test `handle_then_post_*`, mô hình |
| C38 | `post` làm lần xin của sự kiện đang chạy hết hạn (chỗ thay theo chú thích mới của `post`) | 5 |
| C30 | Không làm lần xin hết hạn ở `handle` kế (chỗ thay theo `begin_event` mới) | 8 |

### Cổng (uclip-fix4)

Lượt đầu `uclip-fix4-gate` chạy trên cây của `d7a82d6`, REMOTE_EXIT=0 (1526 qua). Sau đó mã đổi (`b271332`), nên chạy lại
một lượt trên cây của `07dcf39` (mã cuối; sau đó chỉ tệp này và `mutations.txt` đổi). `uclip-fix4-gate2`: `cargo fmt --all
--check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo check --workspace --locked && cargo build
--workspace --examples --locked && RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked && cargo test
--workspace --locked -- --skip offscreen_ --nocapture && python3 -m unittest discover -s tools -p "test_*.py" && python3
changes/U-CLIPBOARD/test_mutate.py && python3 tools/check_boundaries.py --root . && python3 tools/generate_codemap.py
--check`. Kết quả REMOTE_EXIT=0:
- 52 dòng `test result`: 1526 qua, 0 đỏ (uclip-fix3: 1524; thêm test mới và doctest `compile_fail` của `EventScope`);
- 22 `ignored`, đều có từ trước: diff từ `6208d50` không thêm `#[ignore]` nào;
- 0 dòng `SKIPPED`, 0 `FAILED`, 0 `Traceback`, 0 `warning`;
- 9 dòng `panicked`, đều của test kiểm panic và đều báo `ok`;
- `error[E0639]` của doctest `compile_fail` `themes::SpacingTokens::new` và `error[E0451]` của doctest `compile_fail`
  `app::EventScope`, cả hai báo `ok`;
- `tools`: 280 test OK; `test_mutate.py`: 28 OK;
- "Ranh giới kiến trúc: OK", CODEMAP khớp.

```text
clipboard_answers_follow_the_immediate_answer_model: 2000 chuỗi x 40 bước, seed 0x5eedc11b0003: Coverage { pastes: 945, ... }
VERIFIED: copy_and_paste_go_through_the_real_engine_loop ran 27 engine events
VERIFIED: handle_then_post_in_one_engine_event_share_one_answer ran 4 headless engine loops
```

Số dòng (`git diff --numstat 6208d50 -- crates`): `app.rs` +99/−45 (phần lớn là tài liệu), `clipboard_model.rs` +112/−28, `tests/clipboard.rs` +132/−25;
phần còn lại là chỗ gọi `post`/`handle` trong test.

### Chưa kiểm (uclip-fix4)

| Điều | Trạng thái |
|---|---|
| `App` tự cài giữ `EventScope` sang `App::event` sau rồi `post` với nó trước `handle` | Không phát hiện được: scope đó vẫn là của lần `handle` gần nhất. Hai ca của r5 (app nhận câu của ô; `late` lệch) vẫn xảy ra theo cách này. Tài liệu của `UiApp::post` và README gọi đó là sai hợp đồng; không có test |
| Lần xin chỉ có ở host (`post` với scope cũ) mà host trả lời muộn, sau một câu khác | UI không đếm nó vào `late`, nên câu đó có thể bị coi là câu của lần xin kế. Cần cả hai vi phạm (scope cũ và host trả lời muộn); mô hình tránh ca này |
| Clipboard hệ điều hành, cửa sổ thật | Như mục 6 |
| Host bỏ một câu trả lời (không trả lời) | Như uclip-redesign |

## 12. Vòng sửa uclip-fix5 (Codex uclip-r6): định danh `UiApp` trong `EventScope`, `post` trong cùng sự kiện ở `Harness`

Vòng sửa cuối (r6: "CẦN SỬA TRƯỚC KHI MERGE", không còn chặn). Không đổi chữ ký công khai: chỉ trường riêng của
`EventScope` đổi.

### Kiểm từng mục trên mã (a175751)

| Mục r6 | Kết luận | Cách sửa |
|---|---|---|
| Nên sửa: `EventScope` chỉ có `event: u64`, mọi `UiApp` bắt đầu `scope: 0`, nên scope của A bằng scope của B sau cùng số lần `handle` và `B.post(scope của A, ..)` được ghi nhận (`app.rs:739`, `:946`, `:1636`) | Đúng. Test đỏ trên mã cũ: app của B nhận `[Ok("XY")]`; mô hình đỏ ở thao tác "+scope của UiApp khác" | `EventScope { instance, event }`; `instance` lấy từ `static NEXT_APP: AtomicU64` (`fetch_add(1, Relaxed)`) ở `UiApp::new`, không cấp lại (bộ đếm 64 bit chỉ quay vòng sau 2^64 lần tạo). `post` so cả hai (`scope == self.current_scope()`). Không `unsafe` |
| Nên sửa: `Harness::dispatch` gọi `host.end_event` trước khi trả về, nên `Harness::post` xin đọc sau đó bị `Err(NotAllowed)` và không gộp với câu `dispatch` đã giao (`testing/harness.rs:114`, `:419`, `testing/host.rs:206`, `:435`) | Đúng. Test đỏ (đường gọi `send` rồi `post`): app nhận `[Err(NotAllowed)]` thay vì `[Ok("XY")]` | `Harness::send_with_post` (`#[cfg(test)] pub(crate)`, không thêm API công khai): `begin_event → handle → post → end_event → câu trả lời → khung`, qua `dispatch_with` dùng chung với `dispatch`. Tài liệu của `Harness::post` và README nói ngữ nghĩa khi gọi riêng và cách đọc trong cùng sự kiện bằng `UiApp` với `FakeHost` |
| Nên sửa: `a_field_disabled_before_the_answer_gets_nothing` giao câu trả lời sau `RedrawRequested`, nên câu đã hết hạn trước cổng và test không cô lập C4 (`mutations.txt:9`) | Đúng: C4 ở uclip-fix4 không có test này trong danh sách đỏ | Giữ test đó (kiểm hết hạn). Thêm `the_answer_gate_refuses_a_disabled_field` dùng `answer_across` (đặt lại lần xin như chưa hết hạn), cho dán và cắt. Test riêng để tên nó hiện trong báo cáo đột biến. Phát hiện khi viết: ô vô hiệu **mất focus** ở lần dựng lại (đời giữ nguyên), nên trong cổng điều kiện "ô còn focus" chặn trước điều kiện vô hiệu; test khẳng định điều đó |
| Nhỏ: rustdoc `set_clipboard_available(false)` nói đọc là `Err(Unavailable)`, nhưng `take_clipboard_answer` xét `!allowed` trước (`testing/host.rs:260`, `:288`) | Đúng | Rustdoc của `FakeHost`, `take_clipboard_answer`, `set_clipboard_available` và mục 6 ghi thứ tự: `NotAllowed` (xét lúc xin), rồi `Unavailable`, `TooLarge`, `NotText` (xét lúc lấy câu trả lời). Test `fake_host_read_errors_follow_the_documented_precedence` ghim thứ tự đó |
| Nhỏ: commit `6e72da8` lẫn tài liệu `Context::set_title` | Đã giải thích ở mục 5, đã push | Không làm gì thêm |

### Commit

| Commit | Nội dung |
|---|---|
| `f2a4426` | Test đỏ: `a_post_never_records_a_request_with_the_scope_of_another_ui_app`; mô hình: `Scope::{Current, Stale, Foreign}`, `UiApp` thứ hai của rig cấp scope cùng số sự kiện, bộ đếm `foreign_posts`, `foreign_asks` |
| `d99ae31` | `EventScope { instance, event }`, `NEXT_APP`, `UiApp::instance`, `current_scope()`; `post` so cả định danh lẫn số sự kiện; tài liệu |
| `bd4d2c6` | Kit đột biến: C40 (chỉ kiểm định danh, nhận scope cũ) và chỗ neo của C38 theo mã mới; thêm C43 (chỉ kiểm số sự kiện, nhận scope của `UiApp` khác) |
| `7f7488a` | Test đỏ: `send_with_post_reads_the_clipboard_in_the_same_event`, `a_standalone_post_reads_outside_the_gesture` (`testing/harness.rs`), với `send_with_post` tạm là `send` rồi `post` |
| `55fdd4c` | `send_with_post` thật qua `dispatch_with`; tài liệu `Harness::post` |
| `f7725a1` | `the_answer_gate_refuses_a_disabled_field` |
| `5802836` | Thứ tự lỗi đọc của `FakeHost` (rustdoc, mục 6) và test ghim |
| `2ade368` | CODEMAP |
| `325ea77` | README: định danh của scope, `Harness::post` đọc ngoài cử chỉ |
| `eb7bd06` | `mutations.txt` |

### API

- `python tools/api_surface.py` (CODEMAP của `a175751` với bản mới): `API công khai (tên): giống nhau, 537 dòng`.
- Chữ ký: `cargo doc --no-deps --locked -p macon-ui` rồi `tools/rustdoc_surface.py target/doc/macon_ui` trên bản sao
  `git archive` của `a175751` (`uclip-fix5-docbase`) và trên cây của `2ade368` (`uclip-fix5-dochead`, cùng mã với HEAD),
  REMOTE_EXIT=0 cả hai: 7.228 dòng mỗi bản, `diff` **rỗng**. `EventScope` vẫn `pub struct EventScope { /* private fields */ }`
  với `Clone`, `Copy`, `Debug`, `Eq`, `PartialEq` (cùng các trait tự động như trước).

### Đỏ trước, xanh sau

- `uclip-fix5-red1` trên cây của `f2a4426`: test mới đỏ (`(scope của B: false) câu app của B nhận`, trái `[Ok("XY")]`, phải
  `[]`); mô hình đỏ ở seed `0x3c6f5260bfaff82d` bước 26, sau "+scope của UiApp khác" (app nhận `Ok("cd")` mà mô hình
  không dự kiến). (Lệnh nối bằng `;` nên REMOTE_EXIT=0 không có nghĩa; kết quả đọc trong log.)
- `uclip-fix5-green1` trên cây của `d99ae31`: REMOTE_EXIT=0; `clipboard` 45 qua, mô hình 4 qua, doctest `compile_fail` của
  `EventScope` qua.
- `uclip-fix5-red2` trên cây của `7f7488a`: REMOTE_EXIT=101, `send_with_post_reads_the_clipboard_in_the_same_event` đỏ ở (a):
  `[Err(NotAllowed)]` thay vì `[Ok("XY")]`; `a_standalone_post_reads_outside_the_gesture` qua (ghim ngữ nghĩa cũ của `post`).
- `uclip-fix5-green2` trên cây của `55fdd4c`: hai test của `Harness` qua, `clipboard` 45 qua (lệnh thứ ba nhắm một target
  không có, `--test harness`, nên REMOTE_EXIT=101; hai lệnh trước đã xong, xanh).
- Mục 3: `uclip-fix5-c4` (lần đầu) đỏ ở khẳng định "ô vô hiệu giữ focus" của chính test mới, REMOTE_EXIT=101: giả định sai
  của tôi, ô vô hiệu mất focus. Sửa khẳng định (mất focus, giữ đời). `uclip-fix5-c4b`: REMOTE_EXIT=0, test mới qua trên mã
  thật; `mutate.py C4`: bản gốc xanh, C4 bị bắt bởi 5 test, có `the_answer_gate_refuses_a_disabled_field`. Đây là lượt đỏ
  của mục 3 (test phủ hành vi đã đúng, nên chỉ đỏ dưới đột biến).
- Mục 4: test mới qua ngay (`uclip-fix5-item4`, REMOTE_EXIT=0): chỉ tài liệu đổi.

### Mô hình ngẫu nhiên

2.000 chuỗi × 40 bước, seed `0x5EED_C11B_0003`. Mới: scope không ghi nhận (30% khi `stale_scopes`) chia đều giữa scope cũ và
scope của `UiApp` khác (`Scope::Foreign`: `UiApp` thứ hai của rig, `scope` đặt bằng của rig trừ 1 rồi `handle(Woken)`, nên
cùng số sự kiện với scope hiện tại của rig). Không lỗi:

```text
Coverage { pastes: 897, cuts_confirmed: 604, cuts_refused: 509, late: 7086, late_target_ready: 1504,
           late_over_newer_request: 2287, window_refused: 644, host_change_held: 601, merged_timely: 374,
           answer_posts: 1736, stale_posts: 3077, stale_asks: 988, stale_merged_timely: 85,
           foreign_posts: 3058, foreign_asks: 803 }
```

`foreign_posts`, `foreign_asks` được khẳng định > 0, cùng các bộ đếm cũ. `stale_merged_timely` nay tính cả scope của
`UiApp` khác.

### Đột biến

`uclip-fix5-mut` trên cây của `5802836` (mã cuối; sau đó chỉ CODEMAP, README, `mutations.txt` và tệp này đổi), lệnh
`python3 changes/U-CLIPBOARD/test_mutate.py && python3 changes/U-CLIPBOARD/mutate.py`, REMOTE_EXIT=0:
- tự kiểm 28/28 OK;
- bản gốc xanh;
- **38/38 bị bắt**: 0 sống, 0 không biên dịch, 0 lỗi hạ tầng.

Dòng đầy đủ ở `changes/U-CLIPBOARD/mutations.txt`. Đột biến mới hay đổi:

| # | Đột biến | Test đỏ |
|---|---|---|
| C4 | Bỏ cả cổng lúc giao | 5: thêm **`the_answer_gate_refuses_a_disabled_field`** (mới), cùng `a_cut_confirmed_after_the_field_lost_the_focus_keeps_the_text`, `a_field_that_lost_the_focus_before_the_answer_gets_nothing`, `the_answer_gate_refuses_a_changed_target`, mô hình |
| C40 | `post` chỉ kiểm định danh (`scope.instance == self.instance`): nhận scope cũ | 2: `a_post_records_a_clipboard_request_only_in_the_scope_of_the_latest_handle`, mô hình |
| C43 | **`post` chỉ kiểm số sự kiện** (`scope.event == self.scope`): nhận scope của `UiApp` khác | 2: `a_post_never_records_a_request_with_the_scope_of_another_ui_app`, mô hình |
| C38 | `post` làm lần xin của sự kiện đang chạy hết hạn (chỗ neo theo chú thích mới) | 7 |
| C42 | Lần xin không được ghi nhận vẫn ghi vào lần xin đang chờ | 7 (thêm test mới của mục 1) |

### Cổng (uclip-fix5)

`uclip-fix5-gate` trên cây của `eb7bd06`: `cargo fmt --all --check && cargo clippy --workspace --all-targets --locked -- -D
warnings && cargo check --workspace --locked && cargo build --workspace --examples --locked && RUSTDOCFLAGS="-D warnings"
cargo doc --workspace --no-deps --locked && cargo test --workspace --locked -- --skip offscreen_ --nocapture && python3 -m
unittest discover -s tools -p "test_*.py" && python3 changes/U-CLIPBOARD/test_mutate.py && python3 tools/check_boundaries.py
--root . && python3 tools/generate_codemap.py --check`. Kết quả REMOTE_EXIT=0:
- 52 dòng `test result`: 1531 qua, 0 đỏ (uclip-fix4: 1526; thêm 5 test mới);
- 22 `ignored`, đều có từ trước: diff từ `a175751` không thêm `#[ignore]` nào;
- 0 dòng `SKIPPED`, 0 `FAILED`, 0 `Traceback`, 0 `warning`;
- 9 dòng `panicked`, như uclip-fix4 (test kiểm panic, đều `ok`);
- `error[E0639]` (doctest `compile_fail` `themes::SpacingTokens::new`) và `error[E0451]` (doctest `compile_fail`
  `app::EventScope`, nay báo hai trường `instance`, `event`), cả hai `ok`;
- `tools`: 280 test OK; `test_mutate.py`: 28 OK; "Ranh giới kiến trúc: OK"; CODEMAP khớp.

Số dòng (`git diff --numstat a175751 -- crates`): `app.rs` +32/−10, `clipboard_model.rs` +110/−42, `testing/harness.rs`
+149/−3 (phần lớn là test), `testing/host.rs` +10/−4 (tài liệu), `tests/clipboard.rs` +93/−0.

### Chưa kiểm (uclip-fix5)

| Điều | Trạng thái |
|---|---|
| App vô hiệu ô (`post(DisableA)`) trong cùng `App::event` với Ctrl+V, câu trả lời tới trước `RedrawRequested` | Cổng đọc khung đã chốt (chỉ mục input); khung chưa dựng lại thì ô còn bật, còn focus, nên dán vào. Suy từ mã, không có test; giống đường gõ phím tới trước khung (`Harness::send_before_redraw`). Không đổi ở vòng này |
| Điều kiện vô hiệu của cổng (`node.disabled` trong `dispatch::text_input_event`) đứng riêng | Không có test cô lập: ô vô hiệu mất focus ở lần dựng lại nên điều kiện focus chặn trước. Không có đột biến riêng cho nó |
| `NEXT_APP` quay vòng sau 2^64 lần tạo `UiApp` | Không kiểm (không đạt được trong thực tế) |
| `Harness` không có đường công khai cho `handle` rồi `post` trong một sự kiện | Cố ý (không thêm API công khai): `send_with_post` là `#[cfg(test)] pub(crate)`. Test ngoài crate dùng `UiApp` với `FakeHost` trực tiếp, như `tests/clipboard.rs` |
| Hai mục còn lại của uclip-fix4 (`App` giữ scope sang `App::event` sau; host trả lời muộn câu của lần xin chỉ có ở host) | Như mục 11 |
| Clipboard hệ điều hành, cửa sổ thật; host bỏ một câu trả lời | Như mục 6 và uclip-redesign |
