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
