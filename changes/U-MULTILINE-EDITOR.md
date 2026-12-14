# U-MULTILINE-EDITOR: ô soạn văn bản nhiều dòng `TextArea`

Trạng thái: **bước 0, thiết kế** (viết trước mã). Các mục "Kết quả" ở cuối được điền khi WP xong.

## Phạm vi (theo mục 4.20 của `UI-TERM-WPS.md`)

`TextArea { value, on_change, placeholder, wrap: Wrap { None, Word, Anywhere }, min_rows, max_rows, on_submit }`, có
điều khiển như `TextInput` (U8b), dựng trên `TextEditState` (U8a). Kiểu chữ theo `Element::text_role` như mọi widget có
chữ (cùng quyết định 3 của U8b), nên không có trường `role` riêng.

Không làm (WP con, không làm bản tạm):

- **U-EDIT-UNDO**: undo/redo nhiều bước. Đã kiểm `text_edit.rs`: U8a **không** có undo/redo (không lệnh, không lịch sử).
- **U-TEXT-CLIPBOARD**: cắt/chép/dán qua `UiHost` (engine có API clipboard; nối qua `UiHost` là WP riêng).
- **U-TEXT-SYNTAX**: tô màu cú pháp. **U-TEXT-GUTTER**: hiển thị số dòng.
- **U-TEXT-CLICKS**: nhấp đúp chọn từ, nhấp ba chọn dòng (U8b cũng chưa có; cần chuỗi nhấp có hẹn giờ như `list`).
- Hai chiều (RTL), tab hiển thị (ký tự tab bị loại như ở U8a).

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
  đo); chỉ đoạn ở giữa (bị sửa) được ngắt lại khi cần vẽ. Gõ một ký tự: đúng 1 đoạn ngắt lại; Enter: 2 (hai nửa);
  Backspace nối dòng: 1. Có bộ đếm tất định (`#[cfg(test)]` và số liệu bench) đếm số đoạn được ngắt lại mỗi khung.
- **Lười theo khung nhìn (ảo hoá dòng tự làm, không qua U-VIRTUAL-LIST).** Chỉ đoạn chứa con trỏ (và một đoạn mỗi phía
  của nó, để ↑/↓ luôn chính xác) và các đoạn giao khung nhìn ± 3 dòng đệm được đo/ngắt. Đoạn chưa đo có số dòng **ước
  lượng**: `Wrap::None` luôn 1 (chính xác); có ngắt: `max(1, ceil(số byte × bề rộng trung bình mỗi byte của các đoạn đã
  đo trong khung / width))`, chưa đoạn nào được đo thì 1. Toạ độ dọc của mọi thứ trong **một** khung đều theo cùng bảng
  (nhất quán trong khung); một đoạn được đo lần đầu khi cuộn tới có thể đổi chiều cao, nội dung dưới nó dời (giới hạn ghi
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
  khác (gõ, xoá, ←/→, Home/End, chuột, giá trị app đổi làm con trỏ đổi) xoá cột mong muốn. Cột được lưu **kèm byte con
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
  không phát. Ô mất focus thì preedit bị huỷ (`UiRuntime::set_focus`, như U8b).

### 6. Cuộn

- Cuộn trong ô: dọc (`WidgetState::text_scroll_y`, mới) và ngang khi `Wrap::None` (`text_scroll_x` của U8b). Khung chọn
  độ lệch: nếu con trỏ đã đổi so với lần đã "đưa vào tầm nhìn" ghi trong state (khoá: con trỏ, điểm neo, độ dài chuỗi,
  vị trí con trỏ preedit) thì dời **tối thiểu** để hộp con trỏ nằm trong vùng nhìn; không thì giữ độ lệch đã lưu (để con
  lăn cuộn được xa con trỏ). Luôn kẹp vào `[0, nội dung - vùng nhìn]`. Ghi vào runtime khi khung được chốt (như U8b).
- Con lăn trên ô: ô còn cuộn được theo chiều đó thì nhận (bước như `ScrollView`: `Lines` × `scroll_line_height`), đã
  chạm đầu/cuối thì đi tiếp ra `ScrollView` tổ tiên (cùng quy tắc leo của `dispatch::scroll`). Biên cuộn đọc từ khung đã
  chốt. Ghi chú: "bằng `ScrollIntent` của U7" — bộ phân xử U7 dành cho `ScrollView`; cuộn trong ô là của riêng ô (như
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
- `tests/text_area_model.rs`: **mô hình tham chiếu** viết riêng từ tài liệu này (chuỗi `Vec<char>` + con trỏ theo chỉ
  số grapheme, ngắt dòng theo đặc tả ở mục 3 với bản đo cố định), chuỗi ngẫu nhiên tất định {gõ, Enter, xoá, ←/→, ↑/↓,
  Home/End, chọn, đổi giá trị từ ngoài, resize, preedit}; so chữ, con trỏ, vùng chọn, dòng của con trỏ.
- Unit trong module: ngắt dòng (bảng ca + so với cách ngắt ngây thơ), đếm đoạn ngắt lại, ánh xạ ngược `Splice`, lõi
  nhiều dòng so với phép trên cả chuỗi ở mọi byte.
- Đột biến dự kiến: dùng state thay khung cho ↑/↓; mất cột mong muốn; ngắt lại cả tài liệu mỗi khung; `on_change` khi
  preedit; hit-test đo từng tiền tố; cắt giữa grapheme khi ngắt; huỷ hẹn giờ không qua recorder; bỏ upstream; bỏ
  `unmap` (vị trí từ state); bỏ chuẩn hoá `\r\n`.
- Bench `bench_text_area` (`#[ignore]`, release, home1, chữ đo bằng `TextSystem::measure` của engine qua đường mặc định):
  tài liệu 5.000 dòng: gõ một ký tự p50 ≤ 4 ms, nhấn/kéo hit-test p50 ≤ 1 ms, khung đầu ≤ 20 ms; số đoạn ngắt lại khi sửa
  một đoạn = 1 (đếm tất định, test thường).
