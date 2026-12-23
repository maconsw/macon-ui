# U-MULTILINE-EDITOR: ô soạn văn bản nhiều dòng `TextArea`

Trạng thái: **đã làm**. Mục 1–9 là thiết kế của bước 0 (viết trước mã), đã sửa lại ở các chỗ mã chọn khác (ghi rõ
"sửa sau khi làm"); kết quả, số đo, đột biến và mục chưa kiểm ở cuối.

## Phạm vi (theo mục 4.20 của `UI-TERM-WPS.md`)

`TextArea { value, on_change, placeholder, wrap: Wrap { None, Word, Anywhere }, min_rows, max_rows, on_submit }`, có
điều khiển như `TextInput` (U8b), dựng trên `TextEditState` (U8a). Kiểu chữ theo `Element::text_role` như mọi widget có
chữ (cùng quyết định 3 của U8b), nên không có trường `role` riêng.

Không làm (WP con, không làm bản tạm):

- **U-EDIT-UNDO**: undo/redo nhiều bước. Đã kiểm `text_edit.rs`: U8a **không** có undo/redo (không lệnh, không lịch sử).
- **U-TEXT-CLIPBOARD**: cắt/chép/dán qua `UiHost` (engine có API clipboard; nối qua `UiHost` là WP riêng).
- **U-TEXT-SYNTAX**: tô màu cú pháp. **U-TEXT-GUTTER**: hiển thị số dòng.
- **U-TEXT-CLICKS**: nhấp đúp chọn từ, nhấp ba chọn dòng (U8b cũng chưa có; cần chuỗi nhấp có hẹn giờ như `list`).
- **U-TEXT-HSCROLL**: cuộn ngang chữ `Wrap::None` bằng con lăn/trackpad (nay con lăn ngang đi tiếp lên tổ tiên; chữ
  chỉ cuộn ngang theo con trỏ, mục 6).
- Hai chiều (RTL). (Tab: ban đầu bị loại như ở U8a; từ ui#67 được giữ và hiển thị, xem ghi chú ở mục Thiết kế 1.)

## Điều kiện thật của engine (đã kiểm bằng mã)

- `Context` của engine ghim (`d27c7bf`, và `origin/main` của engine `6b908b3`) **không có** `layout_text`: chỉ
  `TextSystem::layout_text` công khai, `Context` chỉ lộ `measure_text` (`git grep "pub fn layout_text"`: chỉ
  `text/layout.rs:390`, trong `impl TextSystem`). Đây là quyết định 1 của U8b, vẫn đúng.
- Vì vậy "xuống dòng mềm bằng `layout_text` của engine" **không làm được** qua `UiHost` mà không bump engine (cấm đổi
  `Cargo.toml`/`Cargo.lock`). Thiết kế dưới dùng **cùng một nguồn số đo** với `TextInput`: bảng vị trí con trỏ
  `CaretStops` của từng đoạn, do `CaretMetrics::caret_positions` dựng (đường mặc định: `measure_text` của host theo đoạn
  có nhớ đệm; host có bố cục chữ riêng cài `UiHost::caret_metrics`). Ngắt dòng mềm là một hàm thuần trên bảng đó
  (dưới). Khi `Context` có `layout_text`, chỉ bản cài `CaretMetrics` của `Context` đổi; ngắt dòng không đổi.
- Chữ của phím Enter: engine lọc ký tự điều khiển khỏi `Key::text` (`runtime/input.rs:692 key_text`, test
  `key_text_the_window_path_never_emits_is_rejected` từ chối `"\r"`), nên Enter tới ô chỉ là phím, không kèm `TextInput`.

## Thiết kế

### 1. Lõi soạn thảo: `TextEditState` chế độ nhiều dòng (cộng thêm ở `text_edit.rs`)

- `TextEditState::multiline(text)` (mới): cùng state, cờ riêng. Quy tắc chữ nhiều dòng (hàm duy nhất
  `multiline_text`): `\r\n` và `\r` đơn thành `\n`; ngắt bắt buộc khác của UAX #14 (VT U+000B, FF U+000C, NEL U+0085,
  U+2028, U+2029) thành `\n`; mọi ký tự điều khiển khác (gồm tab) bị loại. Áp ở mọi đường vào: chèn, giá trị của app.
  Preedit vẫn theo quy tắc một dòng (preedit không chứa ngắt đoạn; nó vẫn có thể trải nhiều **dòng hiển thị**).
- `with_max_bytes(n)` (mới): trần **byte** của chuỗi (TextArea mặc định 1 MiB = 1.048.576 byte); chèn bị cắt ở ranh
  giới grapheme của phần chèn, giá trị dài hơn của app bị cắt ở ranh giới grapheme.
- **Đổi ở ui#67 (2026-12-23), thay hai điểm trên:** tab được **giữ** (preedit và ô một dòng vẫn loại; phím Tab vẫn chuyển
  focus), và giá trị của app **không bao giờ bị cắt**: trần byte chỉ chặn gõ, dán, IME làm chuỗi dài thêm, xoá và thay ngắn
  hơn vẫn chạy. Mốc tab tính từ đầu **dòng đã vẽ**, nên đoạn có tab bị ngắt mềm giữ hoành độ đo riêng từng dòng
  (`tabbed_lines`); đoạn không có tab đi đường một bảng như cũ.
- **Cục bộ theo đoạn.** `\n` luôn là một grapheme riêng và là ranh giới từ (UAX #29 GB4/GB5, WB3a/WB3b), nên mọi phép
  grapheme/từ (bước trái/phải, kẹp về ranh giới, Ctrl+←/→, Ctrl+Backspace) chỉ cần **đoạn** chứa vị trí. Ở chế độ nhiều
  dòng các phép đó cắt đúng đoạn (tìm `\n` hai phía) thay vì quét cả chuỗi (`text_index::check_grapheme_boundary` là
  O(n)); kết quả bằng phép trên cả chuỗi (test so hai cách ở mọi byte). Chế độ một dòng không đổi.
- `Motion::Home/End` của lõi giữ nghĩa "đầu/cuối chuỗi" (Ctrl+Home/End). Home/End theo **dòng hiển thị**, ↑/↓,
  PageUp/PageDown cần bố cục nên widget đổi chúng thành `SetCaret` từ khung đã vẽ (mục 4).

### 2. Nguồn duy nhất: khung đã vẽ nhiều dòng `AreaFrame`

Như U8b: mỗi lần vẽ `UiApp` dựng một `AreaFrame` **bất biến** cho mỗi `TextArea`, chỉ **chốt** khi lần vẽ thành công.
Vẽ, hit-test chuột, kéo chọn, ↑/↓, Home/End, PageUp/PageDown, vị trí con trỏ, vùng IME đều đọc khung đã chốt; không chỗ
nào đọc chuỗi của state để suy hình học. Khung giữ:

- chữ hiển thị (`shown`: chuỗi đã chốt có preedit thay vùng chọn) và độ dài chuỗi đã chốt lúc vẽ;
- **bảng đoạn** (mục 3): với mỗi đoạn của chữ hiển thị: vị trí byte, bố cục đoạn (`Arc<ParaLayout>`, có khi đã đo) hoặc
  số dòng ước lượng; tổng dồn số dòng (toạ độ dọc theo đơn vị dòng);
- gốc nội dung, độ lệch cuộn dọc/ngang đã chọn, clip, vùng IME;
- các dòng được vẽ (chỉ dòng giao khung nhìn + đệm), hộp chọn, gạch chân preedit (mỗi dòng một hộp), hộp con trỏ;
- tập đích của đoạn có preedit (mục 5).

Sự kiện tới trước khung kế (chữ vừa gõ chưa vẽ): mỗi lần sửa chuỗi đã chốt được ghi thành `Splice` (dùng lại của U8b,
neo tại chỗ sửa). Vị trí từ khung đưa **xuôi** qua các lần sửa (`Splice::map`) như U8b; vị trí con trỏ hiện tại đưa
**ngược** về khung (`Splice::unmap`: trước chỗ sửa giữ, trong phần mới chèn về đầu phần đó, sau dịch) để ↑/↓ đi từ chỗ
người dùng **đang thấy**. Quá 4.096 lần sửa hay lần sửa không khớp: lệnh cần bố cục (chuột, ↑/↓, Home/End, PageUp/Down)
bị bỏ tới khung kế (không đoán), giống U8b. Giá trị do app đổi chỉ vào state lúc dựng lại `view`, cùng lần vẽ với khung mới.

### 3. Bảng ngắt dòng theo đoạn

- Đoạn = phần giữa hai `\n` của chữ hiển thị. `ParaLayout` của một đoạn = `CaretStops` (hoành độ tại mọi ranh giới
  grapheme của đoạn, **một** lời gọi `caret_positions` cho cả đoạn) + danh sách đầu dòng mềm. Không ai đo từng tiền tố.
- Ngắt mềm (hàm thuần `wrap_lines(stops, text, width, wrap)`, quy tắc duy nhất):
  - `Wrap::None`: một dòng mỗi đoạn (cuộn ngang).
  - `Wrap::Anywhere`: tham lam theo grapheme: dòng dài nhất mà bề rộng `≤ width`, ít nhất một grapheme.
  - `Wrap::Word`: cơ hội ngắt là ranh giới ngay sau một grapheme khoảng trắng (đơn giản hoá UAX #14, ghi rõ); dòng dài
    nhất kết thúc ở cơ hội ngắt mà bề rộng **không tính khoảng trắng cuối** `≤ width` (khoảng trắng treo); từ dài hơn
    `width` thì ngắt theo grapheme như `Anywhere`.
  - `width` không hữu hạn hay `≤ 0`: không ngắt mềm.
  Không bao giờ ngắt giữa một grapheme (chữ Việt tổ hợp NFD, emoji ZWJ, cờ). Hoành độ trong dòng = `x(b) - x(đầu dòng)`.
  Giới hạn: kerning qua chỗ ngắt dòng không tính (như ranh giới đoạn đo của U8b).
- **Tính lại chỉ đoạn bị sửa.** Khung mới so bảng đoạn với khung đã chốt trước: khớp tiền tố và hậu tố các đoạn có chữ,
  kiểu chữ, thế hệ chữ, chế độ ngắt và bề rộng ngắt bằng nhau thì **dùng lại** `Arc<ParaLayout>` (hoặc trạng thái chưa
  đo); chỉ đoạn ở giữa (bị sửa) được đo và ngắt lại khi cần vẽ. Chế độ ngắt hay bề rộng đổi (ô hẹp lại): đoạn khớp được
  ngắt lại trên bảng cũ, **không** đo lại. Số đếm (sửa sau khi làm, theo mã): gõ một ký tự: đúng 1 đoạn đo + ngắt lại;
  Backspace nối hai đoạn: 1; Enter giữa một đoạn: tối đa 2 (hai nửa, nửa rỗng không cần đo); Enter ở cuối đoạn: 0 (đoạn
  cũ khớp tiền tố, đoạn mới rỗng). Bộ đếm tất định: `#[cfg(test)]` trong module (`PARA_MEASURES`, `PARA_WRAPS`) và số lời
  gọi `CaretMetrics::caret_positions` qua hook của host (test tích hợp, test thường của bench).
- **Lười theo khung nhìn (ảo hoá dòng tự làm, không qua U-VIRTUAL-LIST).** Chỉ đoạn chứa con trỏ (và một đoạn mỗi phía
  của nó, để ↑/↓ luôn chính xác) và các đoạn giao khung nhìn ± 3 dòng đệm được đo/ngắt. Đoạn chưa đo tính là **1 dòng**
  (sửa sau khi làm: thiết kế bước 0 định ước lượng theo bề rộng trung bình; mã chọn 1 dòng cho đơn giản và tất định —
  `Wrap::None` thì chính xác). Hệ quả: khung đầu (chưa đoạn nào đo) đo tối đa `số dòng thấy được + 3` đoạn, kể cả khi
  mỗi đoạn ngắt thành nhiều dòng. Khung đo xong một đoạn thì tính lại vùng nhìn và lặp tới khi mọi đoạn giao vùng nhìn đã
  đo (trần 64 vòng; sửa sau review: mọi đường ra của vòng, kể cả ở trần, trả hình học — bảng dòng, vị trí con trỏ, độ
  lệch cuộn, vùng nhìn — suy **sau** lần đo cuối, trong một giá trị `Settled` duy nhất mà khung lấy mọi thứ từ đó). Toạ
  độ dọc của mọi thứ trong **một** khung đều theo cùng bảng (nhất quán trong khung); một đoạn được
  đo lần đầu khi cuộn tới có thể đổi chiều cao, nội dung dưới nó dời và thanh cuộn (độ lệch tối đa) đổi (giới hạn ghi
  rõ). Quyết định về U-VIRTUAL-LIST: TextArea **không** dùng nó (không phụ thuộc mềm): ảo hoá ở đây là theo dòng chữ
  trong một node, không phải theo node con; không làm bản tạm của U-VIRTUAL-LIST.
- Chi phí mỗi khung còn lại là O(n) với hằng số nhỏ: sao chép chữ hiển thị, tìm `\n`, so chữ các đoạn (memcmp), cộng dồn
  số dòng của mọi đoạn. Phần đắt (đo chữ, ngắt dòng) tỉ lệ với số đoạn bị sửa + đoạn mới hiện.

### 4. Con trỏ, cột mong muốn, Home/End, PageUp/PageDown

- Vị trí trên màn hình của byte `c` (chuỗi đã chốt): đổi sang byte của chữ hiển thị (trước vùng preedit: giữ; sau: dịch
  theo chênh lệch; con trỏ trong preedit: theo `cursor` của IME), tìm đoạn (tìm nhị phân trên vị trí byte), rồi dòng
  mềm chứa nó. Một ranh giới tại chỗ ngắt mềm vừa là **cuối** dòng `k` vừa là **đầu** dòng `k+1`: mặc định vẽ ở đầu dòng
  `k+1` ("downstream"); cờ **upstream** (lưu cùng byte mà nó áp dụng) vẽ ở cuối dòng `k`. Upstream chỉ được đặt bởi End
  trên dòng có ngắt mềm, ↑/↓/PageUp/PageDown và nhấn chuột rơi vào cuối dòng đó; mọi đổi con trỏ khác xoá nó.
- **Cột mong muốn** (`goal_x`, dp tính từ đầu dòng): ↑/↓/PageUp/PageDown đầu tiên lấy hoành độ hiện tại của con trỏ trong
  khung làm cột mong muốn; các lần ↑/↓ kế tiếp dùng lại nó (qua dòng ngắn rồi dòng dài vẫn về cột cũ). Đích = ranh giới
  gần `goal_x` nhất trên dòng đích (quy tắc `nearest` của U8b: cách đều lấy điểm trước, dãy trùng lấy điểm đầu). Mọi lệnh
  khác (gõ, xoá, ←/→, Home/End, chuột, đặt/chốt/huỷ preedit, giá trị app đổi làm con trỏ đổi) xoá cột mong muốn. Cột được lưu **kèm byte con
  trỏ** mà nó áp dụng: state đổi con trỏ qua đường khác thì cột tự hết hiệu lực (không cần mọi đường nhớ xoá).
- ↑ trên dòng đầu: về đầu tài liệu; ↓ trên dòng cuối: về cuối (giữ cột mong muốn). Shift giữ điểm neo (chọn xuyên dòng).
- Home/End: đầu/cuối dòng hiển thị; Ctrl+Home/End: đầu/cuối tài liệu. PageUp/PageDown: dời con trỏ số dòng của khung
  nhìn (≥ 1); dòng đích ở đoạn chưa đo thì về đầu đoạn đó (giới hạn ghi rõ: cột mong muốn chỉ chính xác trên đoạn đã đo).
- Enter (không Ctrl/Alt/Logo, không Shift) chèn `\n` (lặp phím: chèn tiếp). Shift+Enter hoặc Ctrl+Enter phát
  `on_submit` khi có (không lặp); không có `on_submit` thì Shift+Enter chèn `\n`, Ctrl+Enter không làm gì. Esc không bị
  giữ (đi tiếp, ví dụ `on_dismiss` của modal). Tab vẫn chuyển focus.

### 5. Preedit (IME) nhiều dòng

- Preedit thay vùng chọn khi hiển thị (U8a); vùng chọn có thể trải nhiều đoạn, preedit không chứa `\n`, nên chữ hiển thị
  có **một** đoạn chứa preedit; preedit dài được ngắt mềm qua nhiều dòng như chữ thường. Gạch chân: một hộp mỗi dòng mà
  preedit chạm, theo quy tắc "dãy grapheme nhỏ nhất phủ preedit" của U8b (`CaretStops::x_in`).
- Hit-test **một tập đích**: chọn dòng theo `y` (dòng gần nhất trong các dòng đã vẽ), rồi điểm `nearest` theo `x` trong
  các đích của dòng đó. Đoạn không có preedit: đích là mọi ranh giới của dòng, byte đã chốt = byte hiển thị ± độ lệch
  của đoạn (grapheme không vượt `\n` nên hai chữ trùng nhau từng đoạn). Đoạn có preedit: tập đích dựng một lần (dùng lại
  giữa các khung như U8b) theo định nghĩa của `hit_targets` U8b, mỗi đích kèm dòng: ranh giới đã chốt **trước** đầu gạch
  chân (theo thứ tự dòng rồi hoành độ), hai đầu vùng bị thay tại hai đầu gạch chân, ranh giới đã chốt **sau** cuối gạch
  chân. Dòng nằm trọn dưới gạch chân (không có đích): đầu gần hơn theo số dòng (cách đều: đầu vùng).
- Vùng IME theo hộp con trỏ (con trỏ trong preedit theo `cursor` của IME) của dòng hiện hành, cắt vào vùng thấy được và
  cửa sổ như U8b (`ime_bounds`).
- `on_change` chỉ khi chuỗi **đã chốt** đổi (gõ, IME chốt, xoá, Enter); preedit, di chuyển, chọn, cuộn, app đổi giá trị
  không phát. Ô mất focus khi đang soạn thì chữ dở được chốt vào nó (ui#66, như U8b).

### 6. Cuộn

- Cuộn trong ô: dọc (`WidgetState::text_scroll_y`, mới) và ngang khi `Wrap::None` (`text_scroll_x` của U8b). Khung chọn
  độ lệch: nếu con trỏ đã đổi so với lần đã "đưa vào tầm nhìn" ghi trong state (khoá: con trỏ, điểm neo, độ dài chuỗi,
  vị trí con trỏ preedit) thì dời **tối thiểu** để hộp con trỏ nằm trong vùng nhìn; không thì giữ độ lệch đã lưu (để con
  lăn cuộn được xa con trỏ). Luôn kẹp vào `[0, nội dung - vùng nhìn]`. Ghi vào runtime khi khung được chốt (như U8b).
- Con lăn **dọc** trên ô: ô còn cuộn được theo chiều dọc về hướng đó thì nhận (bước như `ScrollView`: `Lines` ×
  `scroll_line_height`), đã chạm đầu/cuối thì đi tiếp ra `ScrollView` tổ tiên (cùng quy tắc leo của `dispatch::scroll`).
  Biên cuộn đọc từ khung đã chốt. (Sửa sau review r2.) Con lăn **ngang** (phần `x` của `ScrollDelta`) **không** được ô
  nhận, kể cả khi chữ `Wrap::None` còn tràn ngang: sự kiện đi tiếp lên tổ tiên (không `ScrollView` nào cuộn ngang, nên
  thường tới `on_platform_event` của app). Chữ `Wrap::None` chỉ cuộn ngang **theo con trỏ**; cuộn ngang bằng con
  lăn/trackpad là WP con U-TEXT-HSCROLL (mục "Không làm"). Ghi chú: "bằng `ScrollIntent` của U7" — bộ phân xử U7 dành cho `ScrollView`; cuộn trong ô là của riêng ô (như
  dải tab), không qua bộ phân xử; việc đưa **ô** vào tầm nhìn của `ScrollView` tổ tiên khi focus vẫn theo U7.

### 7. Layout, vẽ, hẹn giờ

- Rộng `Fill` mặc định. Cao = `số dòng × chiều cao dòng + đệm dọc`, số dòng = số **đoạn** của `value` kẹp vào
  `[min_rows, max_rows]` (mặc định `[3, 8]`; `min_rows` 0 thành 1, `max_rows < min_rows` thành `min_rows`). Dòng mềm
  **không** làm ô cao thêm (layout không đo chữ, giới hạn ghi rõ); nội dung cao hơn thì cuộn.
- Vẽ: nền, viền như `TextInput`; trong clip của vùng nội dung: hộp chọn, mỗi **dòng hiển thị đã chọn** một
  `TextPrimitive` (chữ một dòng, không ngắt bởi renderer: đúng chữ đã đo), gạch chân preedit, con trỏ. Chỉ dòng trong
  khung nhìn + đệm được vẽ.
- Nhấp nháy: dùng chung `CaretBlink` của U8b (một hẹn giờ cho cả UI; mọi huỷ qua `UiTimers::cancel`, recorder duy nhất).
  `focused_text_input` trả cả ô nhiều dòng.

### 8. Đường vào công khai của các bất biến

| Bất biến | Đường vào công khai | Chặn |
|---|---|---|
| Chữ của ô theo quy tắc nhiều dòng, ≤ trần byte | `TextArea::new` (value), `TextEditState::multiline`, `set_text`, `apply(Insert)` | mọi đường gọi `multiline_text` + cắt byte; `paint` không qua `UiApp` dùng `TextArea::display_value` (cùng hàm) |
| Hình học chỉ từ khung đã chốt | `UiRuntime::state_mut` (công khai) có thể sửa `edit`, `text_scroll_y`, `area_caret` | khung đọc state một lần lúc dựng; hit-test/↑/↓ không đọc chuỗi state để suy hình học; độ lệch không hữu hạn/âm bị kẹp; `area_caret` lệch byte con trỏ bị bỏ qua |
| `on_change` chỉ khi chữ đã chốt đổi | `respond` (chỗ duy nhất gọi `on_change`) | `EditOutcome::text_changed` |
| Một hẹn nhấp nháy, huỷ qua recorder | `CaretBlink::sync` + `UiTimers::cancel` (nội bộ) | không có đường huỷ khác |

### 9. Kiểm thử dự kiến (≥ 40) và đột biến (≥ 8)

- `tests/text_area.rs` (Harness/FakeHost, CPU): gõ nhiều dòng, Enter/Backspace/Delete nối dòng, `\r\n` chuẩn hoá, chữ Việt
  NFC/NFD và emoji ZWJ qua ranh giới dòng mềm, ↑/↓ giữ cột qua dòng ngắn, Home/End dòng mềm (upstream), Ctrl+Home/End,
  PageUp/PageDown, Shift chọn xuyên dòng rồi gõ thay, nhấn/kéo, preedit nhiều dòng (gạch chân, hit-test, vùng IME),
  giá trị app đổi giữa chừng (sự kiện trước khung vẽ), cuộn giữ con trỏ, con lăn, `on_change` chỉ khi chữ commit đổi,
  `on_submit`, Esc trong modal, trần byte, biên (rỗng, NaN/∞/âm/0 bề rộng, hàng 0), audit tương phản/vùng bấm, golden.
- `tests/text_area_model.rs`: **mô hình tham chiếu** viết riêng từ tài liệu này (chuỗi là dãy grapheme của một bảng chữ
  nhỏ + con trỏ theo chỉ số grapheme, ngắt dòng theo đặc tả ở mục 3 với bản đo cố định), chuỗi ngẫu nhiên tất định {gõ,
  Enter, xoá, ←/→, ↑/↓, PageUp/Down, Home/End, Ctrl+Home/End, chọn, nhấn, gõ rồi nhấn trước khung, đổi giá trị từ ngoài,
  preedit/chốt/huỷ}; so chữ, con trỏ, vùng chọn, `on_change`, chữ đã vẽ, vùng IME. (Sửa sau khi làm: resize không nằm
  trong mô hình; có test riêng `a_narrower_box_rewraps_without_changing_the_value` và test đếm của bench.)
- Unit trong module: ngắt dòng (bảng ca + so với cách ngắt ngây thơ), đếm đoạn ngắt lại, ánh xạ ngược `Splice`, lõi
  nhiều dòng so với phép trên cả chuỗi ở mọi byte.
- Đột biến dự kiến: dùng state thay khung cho ↑/↓; mất cột mong muốn; ngắt lại cả tài liệu mỗi khung; `on_change` khi
  preedit; hit-test đo từng tiền tố; cắt giữa grapheme khi ngắt; huỷ hẹn giờ không qua recorder; bỏ upstream; bỏ
  `unmap` (vị trí từ state); bỏ chuẩn hoá `\r\n`.
- Bench `bench_text_area` (`#[ignore]`, release, home1, chữ đo bằng `TextSystem::measure` của engine qua đường mặc định):
  tài liệu 5.000 dòng: gõ một ký tự p50 ≤ 4 ms, nhấn/kéo hit-test p50 ≤ 1 ms, khung đầu ≤ 20 ms; số đoạn ngắt lại khi sửa
  một đoạn = 1 (đếm tất định, test thường).

## Kết quả

### API công khai thêm (mọi mục `Experimental:`)

- `widgets::text_area`: `TextArea<Msg>` (`new`, `placeholder`, `wrap`, `rows(min, max)`, `on_submit`, `max_bytes`, `value`),
  `Wrap { None, Word, Anywhere }` (`#[non_exhaustive]`, mặc định `Word`), `AreaCaret` (mờ), `DEFAULT_MAX_BYTES` (1 MiB),
  `DEFAULT_MIN_ROWS` (3), `DEFAULT_MAX_ROWS` (8); `Element::text_area`; biến thể `ElementKind::TextArea` (ở cuối).
- `WidgetState::text_scroll_y` (độ lệch cuộn dọc của ô nhiều dòng), `WidgetState::area_caret`.
- `TextEditState::multiline`, `is_multiline`, `with_max_bytes`, `max_bytes`.

### Quyết định (ngoài mục 1–9)

1. Ngắt mềm trên bảng `CaretStops` của đoạn (cùng nguồn số đo với `TextInput`), không qua `layout_text` của engine: `Context`
   ghim không có `layout_text` (mục "Điều kiện thật của engine").
2. Đoạn chưa đo tính 1 dòng (mục 3, sửa sau khi làm).
3. Đặt, chốt hay huỷ preedit xoá cột mong muốn (như mọi lệnh không dọc); mô hình tham chiếu phát hiện điểm này lúc viết và
   được viết theo nó.
4. `wrap_lines`: chỗ ngắt đúng sau grapheme cuối (một grapheme quá rộng ở cuối đoạn) không mở dòng rỗng — lỗi tìm thấy
   bằng test đơn vị (bảng ca), đã sửa trước commit đầu của widget; mô hình tham chiếu ghi rõ "mỗi dòng mềm có ít nhất
   một grapheme".
5. Hiệu năng: phép quét ký tự điều khiển của quy tắc nhiều dòng (`needs_multiline_clean`, chạy vài lần mỗi lần sửa trên
   cả chuỗi: đồng bộ giá trị, layout, phân loại thay đổi) được viết lại theo khối 64 byte không dừng sớm (vector hoá
   được). Trước khi sửa, bench gõ p50 = 4,69 ms (vượt ngân sách 4 ms); sau: 2,28 ms. Có test so với định nghĩa theo ký
   tự ở mọi vị trí trong khối và vắt qua hai khối.

### Kiểm thử → yêu cầu

Số test của WP: 53 (`tests/text_area.rs`; 52 lúc đầu, thêm 1 khi sửa sau review r2) + 1 mô hình ngẫu nhiên 120 phiên ×
60 bước = 7.200 bước (`tests/text_area_model.rs`) + 1 test đếm thường và 1 bench `#[ignore]` (`tests/bench_text_area.rs`)
+ 10 test đơn vị (`widgets/text_area/tests.rs`; 9 lúc đầu, thêm 1 khi sửa sau review r1) + 6 test đơn vị lõi nhiều dòng
(`text_edit.rs`) = 71 test chạy ở cổng (bench không tính).

| Yêu cầu | Test |
|---|---|
| Enter chèn `\n`; Shift/Ctrl+Enter gửi `on_submit` (không lặp); không có `on_submit`: Shift+Enter chèn, Ctrl/Alt+Enter không làm gì | `enter_inserts_a_line_feed_…`, `shift_or_ctrl_enter_submits_once_…`, `without_on_submit_…`, `escape_in_a_modal_text_area_…` |
| Backspace/Delete nối đoạn; xoá trọn grapheme NFD, ZWJ | `backspace_at_a_paragraph_start_…`, `backspace_removes_whole_graphemes_…`, mô hình, `multiline_enter_inserts_a_break_…` |
| Quy tắc chữ nhiều dòng, trần byte | `commits_normalize_line_breaks_…`, `max_bytes_cuts_typing_…`, `multiline_text_normalizes_…`, `max_bytes_cuts_on_grapheme_boundaries`, `multiline_clean_check_matches_…` |
| Ngắt mềm theo quy tắc, không cắt giữa grapheme (Việt NFC/NFD, emoji ZWJ) | `wrap_lines_match_an_independent_model_…` (3.000 ca), `wrap_lines_start_on_grapheme_boundaries_…`, `word_wrap_breaks_after_spaces_…`, `soft_breaks_never_split_…`, `word_wrap_breaks_after_spaces_within_the_content_width`, `wrap_none_keeps_one_line_…`, `a_narrower_box_rewraps_…` |
| Biên bề rộng (NaN, 0, −0, âm, ±∞, `None`, rỗng, ô rộng 0/1/8/16/17) | `wrap_lines_keep_one_line_for_unusable_widths`, `an_empty_or_zero_width_box_never_panics` |
| ↑/↓ giữ cột mong muốn; ↑ dòng đầu → 0, ↓ dòng cuối → cuối; dòng mềm trong một đoạn | `up_and_down_keep_the_desired_column_…`, `up_on_the_first_line_…`, `up_and_down_step_through_soft_lines_…`, `area_caret_goal_and_side_hold_only_…`, mô hình |
| Home/End theo dòng hiển thị, phía upstream ở chỗ ngắt mềm; Ctrl+Home/End | `home_and_end_follow_the_visual_line_…`, `a_press_on_a_soft_break_end_…`, `para_layout_places_soft_break_boundaries_…`, mô hình |
| PageUp/PageDown | `page_down_and_page_up_move_by_the_visible_line_count`, mô hình |
| Chọn qua nhiều dòng rồi gõ thay; Ctrl+A | `shift_arrows_select_across_lines_…`, `ctrl_a_selects_every_paragraph`, `press_and_drag_select_across_lines`, mô hình |
| Nhấn/kéo qua bảng của khung, không đo tiền tố | `pressing_and_dragging_never_measure_text`, `a_press_past_a_line_end_…`, test đếm của bench, mô hình |
| Khung khác state (sự kiện trước khung vẽ; app đổi giá trị giữa chừng) | `a_press_before_the_redraw_maps_through_an_unpainted_line_break`, `arrow_keys_before_the_redraw_read_the_painted_frame_…`, `an_app_rewriting_the_value_reaches_state_and_frame_together`, mô hình (gõ rồi nhấn trước khung; app đổi giá trị) |
| Preedit nhiều dòng (gạch chân qua chỗ ngắt mềm, vùng IME theo `cursor`), preedit trên vùng chọn nhiều đoạn, preedit có ngắt dòng vẫn một dòng, rời focus chốt preedit | `preedit_is_painted_in_its_line_…`, `a_preedit_crossing_a_soft_break_…`, `a_preedit_over_a_selection_across_lines_…`, `a_preedit_with_line_breaks_stays_on_one_line`, `moving_focus_away_commits_the_preedit_once`, `preedit_targets_keep_bytes_monotonic_…` (1.500 ca), mô hình, golden `preedit_soft_break` |
| `on_change` chỉ khi chuỗi đã chốt đổi | `navigation_selection_and_presses_never_emit_on_change`, `preedit_is_painted_…`, `max_bytes_cuts_typing_…`, `an_app_rejecting_a_change_…`, mô hình (đếm mỗi bước) |
| Vùng IME theo dòng của con trỏ | `the_ime_area_follows_the_caret_line`, mô hình (mỗi bước) |
| Cuộn giữ con trỏ; con lăn dọc; chạm đầu; con lăn ngang không bị ô nhận (kể cả chữ tràn ngang) | `typing_past_the_last_row_scrolls_…`, `the_wheel_scrolls_the_text_and_the_next_edit_reveals_…`, `wrap_none_keeps_one_line_and_scrolls_horizontally_…`, `a_horizontal_wheel_passes_the_box_even_when_its_text_overflows_sideways` |
| Chỉ dựng/vẽ dòng thấy được + đệm; khung đầu chỉ đo phần thấy được | `only_visible_lines_and_their_padding_are_painted`, `the_first_frame_measures_only_the_visible_paragraphs`, test đếm của bench |
| Sửa một đoạn ⇒ đo + ngắt lại đúng 1 đoạn (đếm tất định) | `typing_a_character_measures_and_wraps_exactly_one_paragraph` (đơn vị, đếm cả ngắt dòng), `editing_one_paragraph_measures_exactly_that_paragraph`, `editing_one_wrapped_paragraph_of_a_large_document_measures_exactly_one` (5.000 đoạn có ngắt mềm) |
| Hàng của ô (`rows`, kẹp min/max, 0) | `the_box_height_follows_the_paragraph_count_…`, `enter_grows_the_box_up_to_max_rows` |
| Chữ gợi ý, giá trị bị app từ chối, vô hiệu | `the_placeholder_shows_its_lines_only_while_empty`, `an_app_rejecting_a_change_…`, `a_disabled_box_takes_no_focus_input_or_timer`, golden `placeholder` |
| Nhấp nháy: một hẹn, huỷ qua bộ ghi hẹn | `the_caret_blinks_only_while_focused`, `a_blink_timer_fired_in_the_same_batch_as_a_blur_never_reaches_the_app` |
| Tab rời ô, Esc không bị giữ (modal đóng) | `tab_leaves_the_box_while_arrows_stay_in_it`, `escape_in_a_modal_text_area_…` |
| Đầu vào xấu (điểm NaN/∞, con lăn NaN/∞/±1e30) | `hostile_pointer_and_wheel_input_never_panics` |
| Audit cỡ chữ, vùng bấm; golden | `the_box_passes_the_text_size_and_target_audits`, `golden_wrapped_text_with_a_selection_across_lines`, `golden_preedit_across_a_soft_break`, `golden_placeholder` |
| Phân loại thay đổi (invalidation) phủ mọi trường mới | các test vét cạn sẵn có của `invalidation.rs` (đã thêm hàng cho 8 trường của `TextArea` và 2 trường `WidgetState`) |

Golden mới chỉ ở `tests/golden/text_area/` (3 tệp); golden của WP khác không đổi.

### Số đo (home1, release, `cargo test --release -p macon-ui --test bench_text_area -- --ignored --nocapture`)

Lệnh bench **đòi font hệ thống** (sửa sau review r2): hàng `fixed` (không cần font) chạy trước, rồi thiếu font thì bench
panic "không có phông hệ thống: ngân sách engine không kiểm được"; trước đó nó `return` và báo đạt mà không kiểm ngân
sách nào.

Tài liệu 5.000 đoạn chữ Việt (~100 ký tự mỗi đoạn, ≈ 0,6 MB; mỗi đoạn ngắt mềm thành 2 dòng ở ô rộng 600), ô 600 × 20
dòng, qua `Harness`, đường đo mặc định của `UiApp` (bản đo theo đoạn có nhớ đệm trên `measure_text` của host).
`engine-measure`: host đo bằng `TextSystem::measure` của engine (font hệ thống thật); `fixed`: `FixedAdvanceMeasure`.

| Hàng | p50 | p95 | p99 | Ngân sách (p50) |
|---|---|---|---|---|
| engine-measure, khung đầu | 6,086 ms | 6,167 ms | 6,167 ms | ≤ 20 ms |
| engine-measure, gõ một chữ (kèm khung) | 2,284 ms | 3,218 ms | 3,649 ms | ≤ 4 ms |
| engine-measure, nhấn + nhả (không vẽ lại) | 0,215 ms | 0,227 ms | 0,229 ms | ≤ 1 ms |
| engine-measure, kéo (không vẽ lại) | 0,207 ms | 0,215 ms | 0,219 ms | ≤ 1 ms |
| engine-measure, kéo (kèm khung) | 0,752 ms | 0,763 ms | 0,769 ms | — |
| fixed, khung đầu | 3,467 ms | 4,086 ms | 4,086 ms | — |
| fixed, gõ một chữ (kèm khung) | 2,182 ms | 3,187 ms | 3,226 ms | — |
| fixed, nhấn + nhả / kéo (không vẽ lại) | 0,214 / 0,207 ms | 0,224 / 0,216 ms | 0,227 / 0,219 ms | — |

Bench **assert** bốn ngân sách trên hàng `engine-measure`. Khung đầu: 10 mẫu (2 khởi động); các hàng khác 200 mẫu (20
khởi động). Số đếm (test thường, tất định): sửa một đoạn ⇒ 1 đoạn đo + ngắt lại; khung đầu ≤ 23 đoạn đo (20 dòng + 3
đệm); di chuyển, nhấn, kéo, nhấp nháy, đổi bề rộng: 0 đoạn đo.

### Đột biến (mỗi đột biến chạy trên home1: test đơn vị của crate + `text_area`, `text_area_model`, `bench_text_area`)

| # | Đột biến | Bị bắt bởi |
|---|---|---|
| 1 | Khung khác state: hit-test trả byte của khung, không qua các lần sửa | `a_press_before_the_redraw_maps_through_an_unpainted_line_break` |
| 2 | Mất cột mong muốn (↑/↓ không ghi `goal_x`) | `up_and_down_keep_the_desired_column_across_short_lines` |
| 3 | Ngắt lại cả tài liệu (không dùng lại bố cục của khung trước) | `typing_a_character_measures_and_wraps_exactly_one_paragraph`, `editing_one_wrapped_paragraph_…` |
| 4 | `on_change` khi preedit đổi | 5 test preedit của `text_area`, mô hình |
| 5 | Đo lại đoạn của con trỏ mỗi khung (thay cho "hit-test/khung chỉ đọc bảng đã có"; hit-test của ô không có đường tới bản đo nên không đột biến trực tiếp được thành đo tiền tố) | `pressing_and_dragging_never_measure_text`, `editing_one_paragraph_…`, `editing_one_wrapped_paragraph_…` |
| 6 | Cắt giữa grapheme (chỗ ngắt mềm lùi một ký tự) | 4 test đơn vị ngắt dòng, 7 test của `text_area` (gồm 2 golden), mô hình |
| 7 | Huỷ hẹn nhấp nháy không qua bộ ghi hẹn (`host.cancel_timer`) | `a_blink_timer_fired_in_the_same_batch_as_a_blur_never_reaches_the_app` (TextArea), 2 test của `app::timer_model` |
| 8 | Shift+Enter không gửi `on_submit` | `shift_or_ctrl_enter_submits_once_…` |
| 9 | Bỏ phía upstream của End ở dòng mềm | `home_and_end_follow_the_visual_line_…`, mô hình, test đếm của bench |
| 10 | Không cuộn theo con trỏ | 4 test cuộn/vẽ của `text_area`, mô hình, test đếm của bench |
| 11 | Phép quét theo khối bỏ sót byte cuối của khối | `multiline_clean_check_matches_a_char_level_definition_at_every_chunk_offset` |
| 12 | PageUp/PageDown theo một dòng | `page_down_and_page_up_move_by_the_visible_line_count`, mô hình |
| 13 | Vẽ mọi dòng (bỏ giới hạn vùng nhìn + đệm) | `only_visible_lines_and_their_padding_are_painted`, `the_first_frame_measures_only_the_visible_paragraphs`, test đếm của bench |

13/13 bị bắt; mã được hoàn nguyên (`git checkout`) sau mỗi lần chạy.

### Sửa sau review (Codex u-textarea-r1)

1. **Hình học một thế hệ.** Trước: `first_line`, vị trí con trỏ và vùng nhìn được tính **trước** khi đo các đoạn của vòng;
   vòng dừng ở trần 64 khi vừa có đoạn đổi chiều cao thì khung ghép bảng dòng cũ với bảng đoạn mới. Nay một closure
   `settle` suy **mọi** giá trị dẫn xuất (bảng dòng, vị trí con trỏ, độ lệch cuộn dọc/ngang và tối đa, vùng nhìn) thành
   một giá trị `Settled`; vòng trả `Settled` suy **sau** lần đo cuối ở mọi đường ra (không còn đoạn phải đo, hay trần),
   và khung chỉ lấy hình học từ đó. Số lần duyệt O(n) mỗi khung không đổi.
   Test: `a_frame_stopped_at_the_round_cap_is_one_generation` (phiên ngẫu nhiên 12 seed × 40 thao tác — phím, gõ,
   Enter, con lăn, nhấn — trên tài liệu 20..119 đoạn, bản đo `Shifting` cho mỗi lần đo một bề rộng ký tự khác) kiểm
   sau mỗi thao tác: bảng dòng khớp số dòng của từng đoạn, độ lệch cuộn tối đa theo tổng, độ lệch trong biên, dòng đã vẽ
   đúng các dòng của vùng nhìn ± đệm có đoạn đã đo, hộp con trỏ ở dòng của bảng và trong vùng nhìn khi con trỏ/chuỗi vừa
   đổi. Trần hạ bằng `ROUND_CAP` (`#[cfg(test)]`): trần 0 (nhánh trần chạy thật: đếm `ROUND_CAP_HITS` > 0), trần 1..3,
   và trần thật 64 (0 lần chạm trần). Trước khi sửa, test đỏ ở trần 1 ("bảng dòng của đoạn 48 không cùng thế hệ").
   Ghi chú: một host đổi bề rộng mỗi lần đo **không** làm vòng mất hội tụ được, vì mỗi đoạn chỉ đo một lần mỗi khung và
   đoạn chỉ cao thêm (mục "Chưa kiểm / giới hạn"); vì vậy nhánh trần cần trần hạ trong test. Mô hình ngẫu nhiên tích hợp
   (`tests/text_area_model.rs`) không đặt được trần (test tích hợp không có `cfg(test)` của crate) và tài liệu của nó
   ≤ 11 dòng, nên phiên ngẫu nhiên với host này nằm ở test đơn vị trên.
2. **Mô hình so chữ đã vẽ đầy đủ.** Trước: mỗi chữ đã vẽ chỉ cần xuất hiện theo thứ tự trong các dòng của mô hình (không vẽ
   gì, hay thiếu dòng, vẫn đạt). Nay mô hình tính các dòng giao vùng nhìn ± 3 dòng đệm theo độ lệch cuộn của ô và so
   **bằng nhau** (cùng số phần tử, cùng thứ tự, cùng chữ, tung độ lệch < 0,51 dp) với các `TextPrimitive` đã vẽ; dòng
   rỗng không có chữ nên tài liệu rỗng phải vẽ đúng 0 chữ.
3. Tài liệu `TextEditState::set_text`: tách quy tắc chữ một dòng và nhiều dòng; nêu cả `max_len` và `max_bytes`.

Đột biến thêm (chạy trên home1, mỗi đột biến trên một bản sao ngoài worktree):

| # | Đột biến | Bị bắt bởi |
|---|---|---|
| 14 | Hết vòng thì dùng hình học tính trước lần đo cuối (hành vi cũ) | `a_frame_stopped_at_the_round_cap_is_one_generation` |
| 15 | Không vẽ dòng nào (`paint` bỏ mọi dòng của khung) | mô hình (bản mô hình trước khi sửa: **không** bắt) |
| 16 | Bỏ một dòng nhìn thấy (dòng đã vẽ đầu tiên) | mô hình (bản mô hình trước khi sửa: **không** bắt) |

Chạy lại hai đột biến cũ ở đoạn mã đã đổi: #10 (không cuộn theo con trỏ) bị bắt bởi 4 test của `text_area`, mô hình,
test đếm của bench và test mới; #13 (vùng nhìn = mọi dòng) bị bắt bởi `the_first_frame_measures_only_the_visible_paragraphs`,
`only_visible_lines_and_their_padding_are_painted`, test đếm của bench và test mới. 11 đột biến cũ còn lại ở mã không đổi
nên không chạy lại (không có script).

Số đo sau khi sửa (home1, release, cùng lệnh):

| Hàng | p50 | p95 | p99 | Ngân sách (p50) |
|---|---|---|---|---|
| engine-measure, khung đầu | 4,581 ms | 4,706 ms | 4,706 ms | ≤ 20 ms |
| engine-measure, gõ một chữ (kèm khung) | 1,801 ms | 2,461 ms | 2,723 ms | ≤ 4 ms |
| engine-measure, nhấn + nhả (không vẽ lại) | 0,179 ms | 0,183 ms | 0,186 ms | ≤ 1 ms |
| engine-measure, kéo (không vẽ lại) | 0,172 ms | 0,174 ms | 0,176 ms | ≤ 1 ms |

Sửa một đoạn ⇒ 1 đoạn đo + ngắt lại: các test đếm vẫn đạt. Golden không đổi.

### Sửa sau review (Codex u-textarea-r2)

1. **Hợp đồng con lăn.** Tài liệu cũ nói ô nhận con lăn "khi còn cuộn được theo chiều đó", nhưng mã chỉ xét trục dọc:
   con lăn ngang trên chữ `Wrap::None` còn tràn ngang vẫn đi tiếp lên tổ tiên. Theo quyết định của PM, hành vi giữ
   nguyên và tài liệu được sửa (mục 6, tài liệu module `text_area`, `dispatch::scroll`): con lăn **dọc** được ô nhận khi
   còn cuộn được theo chiều dọc; con lăn **ngang** đi tiếp lên tổ tiên; chữ `Wrap::None` chỉ cuộn ngang theo con trỏ.
   Cuộn ngang bằng con lăn/trackpad là WP con **U-TEXT-HSCROLL** (mục "Không làm"). Test mới
   `a_horizontal_wheel_passes_the_box_even_when_its_text_overflows_sideways`: chữ tràn cả trái lẫn phải, bốn sự kiện
   `Points` ngang (±40, ±3) và một `Lines` ngang đều tới `on_platform_event` của app, `text_scroll_x`/`text_scroll_y` không
   đổi; con lăn dọc thì bị ô nhận (không tới app, `text_scroll_y` giảm). Đột biến #17 (nhánh `TextArea` nhận mọi con lăn
   ngang): chỉ test mới bắt (`tests/scroll.rs` vẫn đạt).
2. **Bench thiếu font không còn "đạt".** Xem đầu mục "Số đo".
3. **Hit-test có preedit không cấp phát theo số đích.** `target_on_line` từng dựng `Vec<f32>` từ mọi đích của dòng rồi gọi
   `nearest`. Nay `nearest` là trường hợp riêng của `nearest_by` (cùng quy tắc, tìm nhị phân thẳng trên lát đích qua hàm
   đọc hoành độ), nên `nearest` của `TextInput` và hit-test của ô dùng **một** quy tắc như trước. Bench thêm hai hàng trên
   **một** đoạn 5.000 ký tự (ô 600 × 20 dòng) có preedit 600 ký tự vắt qua nhiều dòng thấy được (bench assert khung đã vẽ
   có ≥ 3 dòng chứa preedit và ≥ 1 dòng chữ đã chốt trước mỗi phép đo); nhấn + nhả và kéo, không vẽ lại, assert p50 ≤ 1 ms.
   Số đo (engine-measure, p50/p95/p99): **trước** khi sửa nhấn 0,023/0,038/0,042 ms, kéo 0,016/0,028/0,029 ms; **sau**
   nhấn 0,023/0,038/0,040 ms, kéo 0,016/0,028/0,029 ms. Cấp phát cũ không đo được thành khác biệt (một dòng ~85 đích);
   sửa để chi phí không tỉ lệ cấp phát theo số đích. Hit-test trên tài liệu 5.000 đoạn (≈ 0,2 ms) đắt hơn vì phần O(n)
   mỗi sự kiện ngoài hit-test (mục "Chưa kiểm / giới hạn"), không phải tập đích.

Số đo sau r2 (home1, release, cùng lệnh; cùng lượt với cổng):

| Hàng | p50 | p95 | p99 | Ngân sách (p50) |
|---|---|---|---|---|
| engine-measure, khung đầu | 6,131 ms | 6,250 ms | 6,250 ms | ≤ 20 ms |
| engine-measure, gõ một chữ (kèm khung) | 2,394 ms | 3,276 ms | 3,676 ms | ≤ 4 ms |
| engine-measure, nhấn + nhả (không vẽ lại) | 0,215 ms | 0,223 ms | 0,230 ms | ≤ 1 ms |
| engine-measure, kéo (không vẽ lại) | 0,206 ms | 0,210 ms | 0,212 ms | ≤ 1 ms |
| engine-measure, nhấn đoạn 5.000 ký tự + preedit 600 ký tự | 0,023 ms | 0,038 ms | 0,040 ms | ≤ 1 ms |
| engine-measure, kéo đoạn 5.000 ký tự + preedit 600 ký tự | 0,016 ms | 0,028 ms | 0,029 ms | ≤ 1 ms |

Khung đầu dao động giữa các lượt (4,6–6,1 ms ở r1/r2, cùng mã đo); vẫn dưới ngân sách. Golden không đổi.

### Chưa kiểm / giới hạn

- **IME thật chưa kiểm**: mọi test IME đưa sự kiện giả lập theo hợp đồng của engine. Cần kiểm tay trên cửa sổ thật:
  Telex, Unikey, IME tiếng Nhật với preedit dài vắt qua chỗ ngắt mềm, preedit trên vùng chọn nhiều đoạn, vị trí cửa sổ
  ứng viên khi ô cuộn. Chưa có ví dụ chạy được dành riêng cho `TextArea`.
- Không có GPU/cửa sổ ở máy dự án: chưa nhìn bằng mắt bản vẽ thật (chỉ golden display list).
- Tỉ lệ khác 1 (DPI) chưa có test riêng cho `TextArea` (đường làm tròn pixel dùng chung với `TextInput`).
- PageUp/PageDown tới đoạn chưa đo về đầu đoạn đó (cột mong muốn mất): có trong mã, chưa có test (mô hình giữ tài liệu ≤
  11 dòng nên mọi đoạn đã đo). Nhánh quá 4.096 lần sửa giữa hai khung của ô nhiều dòng chưa có test riêng (nhánh của
  U8b có test ở `TextInput`).
- Trần 64 vòng đo: không host nào chạm được nó bằng đường thật (mỗi đoạn đo tối đa một lần mỗi khung và đoạn chỉ cao
  thêm, nên vùng nhìn sau một vòng đo chỉ còn phủ đoạn đã đo; phiên thử với bản đo đổi bề rộng mỗi lần đo không chạm
  trần). Nhánh trần được kiểm bằng trần hạ trong test (`ROUND_CAP`, chỉ `#[cfg(test)]`): xem mục "Sửa sau review".
- Chi phí mỗi khung vẫn O(n) theo độ dài chuỗi với hằng số nhỏ (sao chép, tìm `\n`, so đoạn); con số trên là cho
  ≈ 0,6 MB. Tài liệu lớn hơn nhiều (ví dụ gần trần 1 MiB) chưa đo.
- Ngắt `Word` là đơn giản hoá của UAX #14 (chỉ khoảng trắng và U+200B); kerning qua chỗ ngắt mềm không tính; chữ hai
  chiều chưa hỗ trợ; ô không cao theo dòng mềm.
- Bench đo `TextSystem::measure` (đúng việc `Context::measure_text` làm) qua `FakeHost`, không qua `Context` thật.
