# U-CANVAS: widget vẽ tuỳ ý (`Canvas`), chỗ cắm `term_view`

Chỉ **cộng thêm** API công khai (mọi mục là `Experimental:`); không có thay đổi phá vỡ, không đổi
`Cargo.toml`/`Cargo.lock`/`deny.toml`/`.github`. Gộp vào `CHANGELOG.md` mục "Unreleased" ở mốc.

WP này dựng trên `main` **trước U6** (PR #21 chưa merge lúc đó). Sau khi U6 merge (`main` `f6c756b`), nhánh đã gộp
`main` và **ghép** canvas vào `dispatch` của U6: hit-test, focus, Tab, pointer capture, phím/chữ/IME, con trỏ chuột,
`Resized`, vùng IME. Trạng thái từng điểm ghép (đã ghép, còn chờ gì) ở mục "Điểm ghép với U6".

## API công khai

- `widgets::canvas::Canvas<Msg>`: `new(painter)`, `on_event`, `focusable`, `key_capture` (thêm khi ghép U6), `ime_cursor_area`,
  `cursor`, **`paint_key`**.
- `widgets::canvas::CanvasPaint<'a>` (`#[non_exhaustive]`): `rect` (tuyệt đối, đã snap), `scale_factor`, `theme`,
  `focused`, `hovered`, `window_focused`.
- `widgets::canvas::CanvasEvent` (`#[non_exhaustive]`): `PointerMoved`, `PointerButton`, `PointerLeft`, `CaptureLost`,
  `Scroll`, `Key`, `Text`, `ImePreedit`, `ImeEnabled`, `ImeDisabled`, `FocusGained`, `FocusLost`, `WindowFocus`,
  `Resized`. Toạ độ cục bộ.
- `Element::canvas(Canvas) -> Element`: layout mặc định `Fill × Fill`.
- `ElementKind::Canvas { canvas }` (biến thể mới, đặt giữa `ScrollView` và `TabBar`; enum đã `#[non_exhaustive]`), tag `"canvas"`.
- `examples/canvas_grid.rs`: lưới 80×24 giả, con trỏ nhấp nháy bằng `paint_key`, `KeyCapture::ALL`, **tên** mỗi `CanvasEvent` in ra
  `stderr` (không in nội dung chữ của người dùng).

## Hợp đồng painter (ADR 0017 QĐ-6.1, H2): painter KHÔNG được gọi mỗi khung

Rustdoc `widgets::canvas` ghi đủ bảng K1–K8, câu "painter không được gọi mỗi khung" và mẫu nhấp nháy con trỏ. Cài đặt:
mỗi canvas giữ **một** mục theo **đời** (`WidgetId` và thế hệ, mục "Vòng đời canvas") gồm khoá `(paint_key, rect,
scale_factor, theme, text_generation, focused, hovered, pressed, window_focused)` (`text_generation` thêm ở U-TEXTGEN) và lệnh vẽ của lần painter chạy gần nhất. Khung sau cùng
khoá thì dùng lại, không gọi painter.

| Hàng | Điều kiện | Cài đặt |
|---|---|---|
| K1 | canvas mới, hoặc reset (đổi loại tại cùng id, hoặc có tổ tiên đổi loại) | `UiRuntime::reconcile` cấp thế hệ mới cho id xuất hiện hoặc bị đặt lại và gọi `CanvasLife::retire` cho id bị gỡ hoặc đặt lại (quên lệnh vẽ, cỡ, vùng IME, kết thúc đã báo và chuỗi nhấp); mục khoá theo đời nên đời mới không đọc được mục cũ; `paint` bỏ mục của id không còn là canvas trong layout |
| K2 | `paint_key` khác | khoá |
| K3 | `rect` khác | khoá |
| K4 | `scale_factor` khác | khoá |
| K5 | theme khác | khoá |
| K6 | thế hệ chữ khác | khoá (`text_generation`): **đã làm trong U-TEXTGEN** (`changes/U-TEXTGEN.md`); trước đó hoãn theo quyết định của PM 2026-12-13, xem lệch 2 |
| K7 | `focused`/`hovered`/`pressed` đổi | khoá |
| K8 | đường toàn bộ | bộ nhớ đệm chỉ là tối ưu; test so kết quả với runtime mới (không có bộ nhớ đệm) |

Không kích hoạt (có test): painter/`Callback` mới với cùng `paint_key`, `request_redraw`, `view` dựng lại, thời gian trôi.

### Nơi giữ bộ nhớ đệm, và vì sao đụng `runtime.rs`

Bộ nhớ đệm phải sống qua các lần `view` (mỗi `view` tạo `Element` và closure mới) và `paint` chỉ nhận `&UiRuntime`. ADR
0017 mục 7.2 buộc U-CANVAS giữ cache này ngay từ bản đầu (khi `UiApp` còn paint toàn cây). Sau thiết kế lại (Codex
canvas-r3, mục "Vòng đời canvas"), `UiRuntime` có một trường `pub(crate)` `canvas: CanvasLife` (mọi trạng thái theo đời
canvas, kể cả bộ nhớ đệm) cùng accessor `canvas_life()`/`canvas_life_mut()`, và mỗi mục state (`Entry`) có thêm
`generation` (thế hệ của đời widget) cùng `life()`/`generation()`. `reconcile` cấp thế hệ và gọi `CanvasLife::retire`.
Không đổi chữ ký công khai nào; `keyboard.rs` không bị đụng. Chi tiết:

- Mỗi bản runtime **sở hữu** bảng của nó (vòng đời, cột "clone runtime"): `Clone` sao chép bảng, còn lệnh vẽ nằm trong
  `Arc<DisplayList>` bất biến nên clone (mỗi lần `rebuild` làm giao dịch) không sao chép hàng nghìn primitive. Bản đầu dùng
  chung cả bảng qua `Arc<Mutex<..>>`; Codex canvas-r2 chỉ ra lý do đó sai: khoá không gồm painter, nên bản clone đặt lại canvas
  (cha đổi loại) rồi vẽ bằng painter khác cùng khoá thì bản gốc lấy lệnh vẽ của bản clone.
- Chỉ phần vẽ (`slots`) nằm dưới `Mutex` (vì `paint` chỉ có `&UiRuntime`); khoá không giữ khi gọi painter (mã của app);
  `PoisonError` được bỏ qua (dữ liệu thuần).
- Sau mỗi `paint` thành công, mục của id không còn là canvas trong layout bị bỏ (không rò bộ nhớ). Canvas bị clip hết khỏi
  khung vẫn giữ mục (nó vẫn có trong layout).
- Bản gốc của painter được **chuyển** (không clone) vào `ClipGroup`; một bản clone được giữ trong bộ nhớ đệm mỗi khi painter
  chạy, và khung trúng clone bản đó vào danh sách đầu ra. Đã bỏ clone này (ui#168), xem mục "Lệnh vẽ dùng chung `Arc`" ở cuối tệp.

## Vòng đời canvas (THIẾT KẾ LẠI sau Codex canvas-r3)

Ba vòng Codex (r1, r2, r3) cùng chỉ ra **một lớp lỗi**: trạng thái theo id của canvas sống sót qua một biến cố làm canvas
**không còn là canvas cũ** dù id giữ nguyên (r1: bộ nhớ đệm, cỡ; r2: đã báo tới bộ nhận mới, vùng IME, thứ tự `FocusGained`;
r3: chuỗi nhấp, IME tới trước `FocusGained`, `last_error` cũ). Theo AGENT-POLICY (vòng 3), bản vá lẻ được thay bằng thiết kế
dưới đây; bảng cũ L1–L8 (viết sau r2) được giữ làm chỉ mục, nhưng nguồn sự thật là ma trận ở mục con "Bảng vòng đời đầy đủ".

### Thiết kế

1. **Đời** (`widgets::canvas::Life`) = `(WidgetId, generation)`. `UiRuntime::reconcile` cấp thế hệ mới (đếm tăng, không dùng
   lại) cho mỗi widget **xuất hiện** hoặc **bị đặt lại**: đổi loại tại cùng id, hoặc có tổ tiên đổi loại, kể cả khi chính
   widget giữ id **và** loại. Chỉ mục input (`InputNode::generation`) chụp thế hệ cùng khung.
2. **Một cấu trúc** `CanvasLife` (trong `UiRuntime`) giữ **mọi** trạng thái gắn theo canvas: lệnh vẽ và khoá, cỡ đã báo, vùng
   IME canvas đã muốn báo (theo đời, `Slot::generation`), focus/hover/capture đã báo (`Seen`, theo đời), chuỗi nhấp (theo đời),
   thông báo mất trạng thái chờ giao (`farewells`) và hẹn giờ của chuỗi nhấp chờ huỷ. Grep sau thiết kế lại: không còn
   `InputState::click`, `InputState::click_count`, `InputState::canvas`, `CanvasSeen`, `CanvasStore`, `drop_cached`, `forget`.
   Trạng thái còn ở `InputState` là của **cửa sổ**, không của canvas: vị trí con trỏ, hình con trỏ đã đặt cho host, phím bổ
   trợ, vùng IME host đang giữ (chung app/canvas), máy trạng thái bàn phím (U6; đường phím của id bị gỡ/đặt lại được quên
   cùng lúc với `retire`, ở `Keyboard::frame_committed(&gone)`).
3. **Một hàm** `CanvasLife::retire(&gone)`, gọi trong `reconcile` ngay khi biết id nào bị gỡ hoặc đặt lại (chạy trên bản clone
   của giao dịch dựng khung: khung lỗi bỏ cả bản clone), kết thúc **cùng lúc** mọi trạng thái của đời cũ: quên lệnh vẽ, cỡ, vùng
   IME; chuyển focus/hover/capture đã báo thành `CaptureLost`, `PointerLeft`, `FocusLost` chờ giao cho **bộ nhận của đời cũ**;
   huỷ chuỗi nhấp (hẹn giờ được `UiApp` huỷ ở host khi khung chốt). Bộ nhận của một đời được tìm theo **id và thế hệ** (chỉ mục
   hiện tại, rồi chỉ mục khung trước), nên sự kiện của đời cũ không bao giờ tới canvas mới cùng id.
4. **Máy trạng thái thứ tự** (bảng dưới): **một cổng giao** (sau Codex canvas-r6, mục "Cổng giao duy nhất"): bước định tuyến
   của `dispatch` không bao giờ gọi bộ nhận; mọi lần gọi bộ nhận nằm ở `UiApp::settle` (chuyển trạng thái, `Resized`, **từng
   cái** qua `dispatch::next_transition`) và `UiApp::deliver_input` (sự kiện đầu vào: settle → tính lại đích → giao), và sau
   **mỗi** lần gọi, `on_message` của thông điệp nó trả chạy ngay, trước lần gọi kế. Chuyển trạng thái focus/capture/hover vì
   vậy được phát **ngay** sau mỗi lượt `on_message` (sau Codex canvas-r5; lồng tối đa `MAX_SETTLE_DEPTH` = 8 tầng đổi focus,
   vượt thì `UiError::SettleLimit` ở `UiApp::settle_error`), ở đầu, cuối mỗi `UiApp::handle`, sau `on_key` trước khi chọn đích
   của phím, trước mỗi sự kiện đầu vào của canvas, và sau khi vẽ một khung; không còn dời sang sự kiện kế. Phím, chữ, IME, con
   trỏ tới đích tính **lúc giao** (sau settle). Cổng giao phím (`dispatch::ready_for_keys`): lần nhấn phím, văn bản độc lập và
   `Ime*` chỉ tới canvas mà **đời hiện tại đã nhận `FocusGained`**.
5. `last_error` nói về **khung vừa vẽ**: khung vẽ thành công xoá lỗi `Paint` cũ (kể cả khung không dựng lại `view`); lỗi dựng
   khung (`Reconcile`, `Layout`) giữ tới lần dựng thành công kế tiếp, kể cả khi cây dự phòng vẽ lỗi.
6. **Ghi sau khi giao** (sau Codex canvas-r4): mọi trạng thái "đã báo" của `CanvasLife` (`Seen::{focus, hover, capture}`,
   `Slot::last_size`, `Slot::last_ime`) chỉ được ghi khi điều đó **đã tới nơi nhận**: `Seen::focus` khi `FocusGained` đã tới
   bộ nhận; `Seen::hover`/`Seen::capture` (nhận vào lặng lẽ) khi đời có bộ nhận lúc ghi; `last_size` sau khi `Resized` đã giao
   (`CanvasLife::size_event` chỉ hỏi, `size_delivered` ghi); `last_ime` sau khi host nhận vùng (`ime_changed` chỉ hỏi,
   `ime_delivered` ghi; host từ chối thì không ghi). Canvas `focusable(true)` chưa có `on_event` vì vậy không bao giờ thành
   "đã nhận `FocusGained`" hay "đã biết cỡ": khung đầu tiên app gắn bộ nhận (cùng đời) báo `Resized` của cỡ hiện tại rồi
   `FocusGained` nếu đang focus, trước mọi phím (cổng `ready_for_keys` đọc `Seen::focus`). Mất trạng thái thì luôn xoá (thông
   báo tới bộ nhận đời đó nếu lúc ấy có).

### Bảng thứ tự trong một `UiApp::handle`

| Bước | Việc | Chuyển trạng thái phát ra (thứ tự) | Bất biến sau bước |
|---|---|---|---|
| T0 | `settle` đầu sự kiện | còn sót từ sự kiện trước (chỉ khi lần trước chạm giới hạn 8 tầng, `UiError::SettleLimit`) | `Seen` = runtime (theo đời) |
| T1 | Con trỏ: hover/nhấn/capture/focus đổi trong `dispatch` (không gọi bộ nhận; ghi `CanvasInput::Pointer` với quy tắc đích `PointerTo`) | qua cổng (T7): `CaptureLost` (kể cả của lần nhả bị mất, xếp vào hàng thông báo mất), `PointerLeft`, `FocusLost`, `FocusGained`, mỗi cái rồi `on_message` của nó (và chuyển trạng thái nó gây ra), **rồi** thông điệp kích hoạt (nút, thanh tab), **rồi** bộ nhận của canvas đích (tính lúc giao) được gọi cho sự kiện con trỏ | bộ nhận nhận lần nhấn **sau** `on_message` của `FocusGained` mà lần nhấn gây ra (Codex canvas-r6) |
| T2 | Phím nhấn: `Ui::on_key` (có thể `UiCx::focus`) → `Continue` | **settle** (T5) ngay, **trước** khi chọn đích: `on_message` của các chuyển trạng thái chạy xong (có thể đổi focus tiếp) | phím tới đích tính từ focus **sau** settle, sau `FocusGained` của đích đó (Codex canvas-r5) |
| T3 | Phím/chữ/IME tới canvas | không | đích chọn lúc giao, không thông điệp nào đứng trước; cổng: lần nhấn, chữ độc lập, `Ime*` chỉ tới đời đã nhận `FocusGained`; lần lặp, lần nhả, chữ đi kèm theo đích lần nhấn |
| T4 | `RedrawRequested`: `reconcile` (cấp thế hệ, `retire`) → layout → chỉ mục → chốt → `paint` → `draw` → settle | **sau** `draw`, trước khi `handle` trả về (trước khung kế): `Resized` (theo thứ tự cây, `PendingSizes` chỉ được đặt sau `draw`), mất trạng thái của đời đã kết thúc (qua bộ nhận khung trước, chỉ mục giữ ở `UiApp::retired` tới khi giao xong), chuyển trạng thái do chốt khung; không gọi bộ nhận nào trong `rebuild` | painter chạy, rồi `draw`, rồi bộ nhận nhận `Resized` (Codex canvas-r6); đời mới không kế thừa gì; `last_error` theo khung vừa vẽ |
| T5 | Settle (`UiApp::settle`; sau mỗi thông điệp ở T0–T4, `post`, và ở T7) | lặp: `next_transition` giao **một** việc (`Resized` chờ, thông báo mất, `CaptureLost`, `PointerLeft`, `FocusLost`, `FocusGained`) → `on_message` của thông điệp nó trả → tính lại việc kế từ trạng thái lúc đó; hết việc thì đồng bộ vùng IME; mỗi `on_message` đổi focus tốn một tầng, ≤ 8, vượt thì dừng và `UiApp::settle_error` = `SettleLimit` | đổi do `on_message` (ví dụ `UiCx::focus` khi nhận `FocusGained`) đã báo xong trước thông điệp kế, trước sự kiện đầu vào kế và trước sự kiện kế; `on_message` của `FocusLost` chuyển focus thì `FocusGained` tới đích mới |
| T6 | `settle` cuối sự kiện | đổi do `on_platform_event`, Tab... | `Seen` = runtime khi `handle` trả về |
| T7 | Cổng `UiApp::deliver_input` (con trỏ, phím, chữ, IME, `WindowFocus`) | (a) settle (T5); (b) tính lại đích (`dispatch::deliver_input`: con trỏ theo `PointerTo`, phím độc lập phải còn focus và đã nhận `FocusGained`, `WindowFocus` tới đời đã nhận `FocusGained`; mọi loại: đích phải nằm trong phạm vi modal, `dispatch::canvas_in_scope`, sau khi gộp U-OVERLAY); (c) gọi bộ nhận **một** lần → `on_message` → settle | không có lần gọi bộ nhận nào giữa một lần gọi khác và `on_message` của nó; canvas dưới modal trên cùng không nhận đầu vào (bảng "Đường giao sự kiện × trạng thái modal" ở `changes/U-OVERLAY.md`) |

### Bảng thứ tự: sự kiện × nguồn đổi focus (sau Codex canvas-r5)

Họ lỗi: thứ tự giữa đổi focus do `on_message` và việc giao sự kiện hiện tại. Quy tắc "xử lý một sự kiện đầu vào": (1) sự
kiện được giao cho đích chọn **lúc giao**, tính từ focus ngay trước khi giao, sau khi mọi chuyển trạng thái đang chờ đã phát
và `on_message` của chúng đã chạy; (2) sau **mỗi** `on_message`, đồng bộ ngay (phát `FocusLost`/`FocusGained` đúng đời) trước
`on_message` kế trong lô; (3) lặp tới khi không còn chuyển trạng thái mới, lồng tối đa 8 tầng, vượt thì `UiError::SettleLimit`
(`UiApp::settle_error`), không treo. Con trỏ khác phím: đích của nó (chủ capture, đích hover, theo vị trí) không phụ thuộc focus,
thứ duy nhất `on_message` đổi được qua `UiCx`, nên nó tới canvas được nhấn dù focus đã bị chuyển đi.

Nguồn (A, B, C theo thứ tự đổi; `w0`, `w1` là canvas, "nút" không phải canvas). Phím: `on_key` focus A rồi `Continue` (cùng
sự kiện); con trỏ: nhấn rồi nhả trên A (lần nhấn focus A, cùng sự kiện); chữ, IME (không tự đổi focus): `post` ngay trước.
Cột lô: `post([focus A, focus B])` rồi sự kiện (con trỏ nhấn A). "↓↑": nhấn, nhả (phím hay nút chính).

| Sự kiện | `FocusGained(A)` → `UiCx::focus(B)` (A=`w0`, B=`w1`) | Lô: focus A rồi B (A=`w0`, B=`w1`) | Chuỗi A → B → C (C = nút) | Vòng A → B → A (A=`w1`, B=`w0`) |
|---|---|---|---|---|
| Key | A: G, L · B: G, Key↓, Key↑ | A: G, L · B: G, Key↓, Key↑ | A: G, L · B: G, L · không canvas nào nhận phím | A: G, L, G, Key↓, Key↑ · B: G, L |
| Text | A: G, L · B: G, Text | A: G, L · B: G, Text | A: G, L · B: G, L · không ai | A: G, L, G, Text · B: G, L |
| IME | A: G, L · B: G, Preedit | A: G, L · B: G, Preedit | A: G, L · B: G, L · không ai | A: G, L, G, Preedit · B: G, L |
| Pointer | A: G, L, ↓, ↑ · B: G | (sau lô) A: G, L, G, ↓, ↑ · B: G, L | A: G, L, ↓, ↑ · B: G, L | A: G, L, G, ↓, ↑ · B: G, L |

(G = `FocusGained`, L = `FocusLost`.) Mỗi ô là một test (`the_order_table_holds_for_every_event_and_focus_source`); hai ô viết
tường minh: `a_key_goes_to_the_canvas_that_focus_gained_moved_focus_to` (chặn r5),
`each_message_of_a_batch_reports_its_own_focus_change` (nên sửa r5). Trước r5, ô (Key, cột 1/3/4) giao phím cho A (đích chọn
trước khi `on_message` của `FocusGained(A)` chạy) và ô cột lô thiếu "A: G, L" (đồng bộ một lần sau cả lô).

### Cổng giao duy nhất (sau Codex canvas-r6)

Họ lỗi r5 → r6: quy tắc "settle trước khi giao" của r5 chỉ áp cho đường **phím**; đường **chuột** vẫn gọi bộ nhận của
`FocusGained` rồi ngay bộ nhận của `PointerButton` lúc định tuyến, còn `on_message` của `FocusGained` chạy sau, khi `finish`
xả hàng thông điệp. Thứ tự **thông điệp** đúng nhưng thứ tự **gọi bộ nhận** sai: bộ nhận đọc trạng thái chia sẻ với app thấy
trạng thái cũ. Tương tự, `Resized` được gọi ở `rebuild`, trước `paint` và `draw`. Sửa theo một cổng cho **mọi** đường:

1. `dispatch` chỉ định tuyến (đổi focus, hover, capture, chuỗi nhấp; chọn có chuyển tiếp cho app không) và ghi sự kiện chờ giao
   (`CanvasInput`: con trỏ với quy tắc đích `PointerTo::{Captor, Released(đời), Hover, Listening(điểm)}`, phím/chữ/IME với đích
   của máy trạng thái bàn phím, `WindowFocus`). Chỗ duy nhất gọi bộ nhận là `dispatch::call_receiver`; chỉ `next_transition` và
   `deliver_input` dẫn tới nó, và chỉ `UiApp::settle`, `UiApp::deliver_input` gọi hai hàm đó (kiểm bằng grep: không còn
   `to_canvas`, `deliver_to_canvas`, `canvas_transitions`, `canvas_resized`, `canvas_window_focus`; `.emit(` chỉ còn trong
   `call_receiver`).
2. Mỗi lần giao: (a) giao mọi chuyển trạng thái đang chờ **từng cái**, mỗi cái rồi `on_message` của nó, tới khi ổn định (≤ 8 tầng
   đổi focus); (b) tính lại đích theo trạng thái lúc đó; (c) gọi bộ nhận một lần, rồi `on_message`, rồi settle.
3. `Resized` vào cùng luồng (đầu hàng ưu tiên của `next_transition`) nhưng chỉ có việc sau khi `redraw` đã `draw` khung dựng lại
   (`InputState::sizes`); thứ tự cũ "`Resized` rồi chuyển trạng thái do chốt khung" giữ nguyên.

Bảng sự kiện × cổng (`tests/canvas_gate.rs::every_input_reaches_its_canvas_only_after_the_focus_chain_it_caused_has_run`; mỗi
hàng một ca). Chung: canvas A đang focus; bước của hàng làm focus sang B; `on_message(FocusGained(B))` gọi `UiCx::focus(C)`.
Nhật ký gọi chung (bộ nhận và `on_message` ghi vào một `Arc<Mutex<..>>`) phải đúng **từng cặp** "bộ nhận(X), `on_message`(X)"
theo dãy: `A:L, B:G, B:L, C:G`, rồi phần đuôi của hàng. "Cùng sự kiện": bước đổi focus nằm trong chính sự kiện được giao.

| Loại sự kiện | Bước làm focus sang B | Đuôi (sau `A:L, B:G, B:L, C:G`) | Quy tắc đích lúc giao |
|---|---|---|---|
| Key nhấn | `on_key` của phím `b` (cùng sự kiện) | `C:Key↓` | focus lúc giao, đã nhận `FocusGained` |
| Key nhả | như trên, rồi nhả | `C:Key↓, C:Key↑` | đi theo đích lần nhấn |
| Text đi kèm phím | như trên, rồi `TextInput` | `C:Key↓, C:Text` | đi theo đích lần nhấn |
| Text độc lập | `post` ngay trước | `C:Text` | focus lúc giao |
| `ImePreedit`, `ImeEnabled`, `ImeDisabled` | `post` ngay trước | `C:Preedit` / `C:ImeOn` / `C:ImeOff` | focus lúc giao |
| PointerButton nhấn (nút chính) | nhấn trên B (cùng sự kiện) | `B:↓(1)` | chủ capture (B), không theo focus |
| PointerButton nhả | như trên, rồi nhả trên B | `B:↓(1), B:↑(1)` | đời vừa nhả capture |
| PointerMoved (kéo) | như trên, rồi rê sang C | `B:↓(1), B:PointerLeft, B:Moved` | chủ capture nếu là canvas, không thì canvas hover |
| Nút phụ | `post` ngay trước; nhấn nút phụ trên A | `A:Secondary↓` | canvas có bộ nhận giữ capture, không thì dưới điểm |
| Scroll | `post` ngay trước; cuộn trên A | `A:Scroll` | như nút phụ |
| FocusChanged(false) (`CaptureLost`, `WindowFocus`) | nhấn trên B (sự kiện trước) | `B:↓(1), B:CaptureLost, C:WindowFocus(false)` | `CaptureLost` là chuyển trạng thái (bước a); `WindowFocus` tới đời đã nhận `FocusGained` |

Trước r6 hàng "PointerButton nhấn" cho `A:L(bộ nhận), B:G(bộ nhận), B:↓(bộ nhận), A:L(on_message), B:G(on_message), ...`. Test
tường minh: `a_pointer_press_reaches_its_receiver_after_on_message_of_the_focus_gained_it_caused` (chặn r6),
`resized_is_delivered_after_the_frame_is_painted_and_drawn` (nhật ký `Paint → Draw → bộ nhận Resized → on_message`, lần đầu và
khi cỡ đổi; nên sửa r6). Mô hình ngẫu nhiên kiểm cùng bất biến xen kẽ sau mỗi bước (`receivers_alternate_with_on_message`) và có
thêm bước nút phụ, cuộn. Trên mã trước r6 (`git archive` của `b8a80a4` + hai tệp test mới, ở home1): cả 3 test của
`tests/canvas_gate.rs` đỏ (hàng đầu tiên đỏ đã là "Key nhấn": mã cũ gọi bộ nhận của `FocusLost(A)` và `FocusGained(B)` cùng một
lượt, trước `on_message` của cái đầu), và 4 test của `tests/canvas_model.rs` đỏ ở bất biến xen kẽ (`Resized` của hai canvas gọi
liền nhau ở `rebuild`; `FocusGained` rồi lần nhấn gọi liền nhau).

Đổi hành vi đi kèm (có chủ ý): `FocusLost` và `FocusGained` là hai bước giao; `on_message` của `FocusLost(A)` chuyển focus sang D
thì đích cũ B (chưa ai báo) không nhận `FocusGained`, D nhận. Vùng IME được đồng bộ khi settle hết việc (sau `on_message` của
`FocusGained`), không còn cùng lượt với lần gọi bộ nhận. `canvas::window_focus_events` và test đơn vị của nó bị bỏ: `CaptureLost`
khi mất focus cửa sổ nay là chuyển trạng thái thường (bước a), `WindowFocus` là sự kiện đầu vào; hành vi do mô hình (bước
`Window`) và hàng "FocusChanged(false)" ở trên kiểm. Tầng của `MAX_SETTLE_DEPTH` nay đếm số `on_message` **đổi focus** liên tiếp
trong một lần settle (việc hữu hạn như `Resized` của nhiều canvas không tốn tầng); ping-pong vẫn dừng ở 8 với `SettleLimit`.

### Bảng vòng đời đầy đủ

Trạng thái (hàng) × biến cố (cột). "Đời cũ" là đời vừa kết thúc; "đời mới" là canvas cùng id ở khung mới.

| Trạng thái | Khung bình thường (cùng đời) | Tổ tiên đổi loại / đổi loại tại id (đặt lại, giữ id) | Gỡ khỏi cây | Đổi chủ bộ nhận (`view` mới, closure mới, cùng đời) | Clone runtime (giao dịch; khung lỗi) | Focus đổi trong `on_message` | IME giữa chừng (IME tới trước `RedrawRequested`) | Lỗi vẽ rồi phục hồi |
|---|---|---|---|---|---|---|---|---|
| **cache** (lệnh vẽ) | dùng lại khi khoá khớp; painter không chạy | `retire` quên; mục theo đời nên đời mới không đọc được: painter chạy (K1) | `retire` quên; `paint` bỏ mục của id không còn là canvas | không đổi (painter/closure mới không kích hoạt) | mỗi bản sở hữu bảng; khung lỗi bỏ bản clone, bản chốt không đổi | `focused` trong khoá (K7): painter chạy ở khung kế | không đổi | lệnh vẽ lỗi giữ theo khoá; khoá đổi (hover rời) thì painter chạy lại |
| **cỡ** (`Resized`) | chỉ khi cỡ/scale khác lần đã báo cho đời này (so bit) | đời mới nhận `Resized` lần đầu | quên; xuất hiện lại là đời mới, nhận lại | không đổi | khung lỗi không phát; bản chốt giữ cỡ đã báo | không đổi | không đổi | không đổi |
| **chuỗi nhấp** | đếm tiếp khi cùng **đời** và hẹn 500 ms còn; đổi đích, hết hạn, nhấn chỗ không tương tác, mất focus cửa sổ: cắt | `retire` huỷ chuỗi và hẹn giờ (huỷ ở host khi chốt); lần nhấn đầu của đời mới là 1 | như cột trước | không đổi | khung lỗi: chuỗi giữ nguyên (retire chạy trên bản clone bị bỏ) | không đổi | không đổi | không đổi |
| **capture** (đã báo) | giữ; mất không do người dùng nhả (mất focus cửa sổ, vô hiệu, bị cắt hết, lần nhấn mới khi lần nhả trước mất): một `CaptureLost`; người dùng tự nhả: không | `CaptureLost` tới bộ nhận **đời cũ**; đời mới không có capture; lần nhả sau đó không tới ai | như cột trước | cùng đời: sự kiện tới bộ nhận mới của đời đó | khung lỗi: capture giữ, không báo | không đổi | không đổi | không đổi |
| **focus** (đã báo) | `FocusLost`/`FocusGained` đúng một lần mỗi lần đổi | `FocusLost` tới đời cũ; đời mới không tự nhận focus | như cột trước | không báo lại | khung lỗi: focus giữ, không báo | báo **ngay** sau `on_message` đó (`FocusLost` cũ rồi `FocusGained` mới), trước thông điệp kế của lô và mọi sự kiện kế; ≤ 8 tầng (`SettleLimit`) | IME chỉ tới đời đã nhận `FocusGained`; nhờ T0/T5 nó luôn tới **sau** `FocusGained` | không đổi |
| **IME** (vùng canvas muốn báo) | báo host khi vùng của chính canvas đổi hoặc canvas vừa nhận focus, và khác vùng host đang giữ (chung với `UiCx`) | `retire` quên vùng của đời cũ; đời mới xét lại khi nhận focus | như cột trước | vùng đọc từ `Canvas` mới ở mỗi lần đồng bộ | khung lỗi không đụng | canvas mất focus: quên; canvas nhận focus: báo, cùng lượt đồng bộ | không đổi | không đổi |
| **con trỏ** (hover đã báo; hình con trỏ host) | `PointerLeft` khi hover rời (vào thì lặng lẽ); hình con trỏ đặt khi đổi (trạng thái cửa sổ) | `PointerLeft` tới đời cũ; con trỏ còn trên canvas mới thì đời mới được hover lặng lẽ | `PointerLeft` tới đời cũ; hình con trỏ tính lại từ chỉ mục mới | không đổi | khung lỗi: hover giữ | không đổi | không đổi | hover đổi xin khung vẽ lại (không dựng `view`) |
| **last_error** | `None` khi khung dựng và vẽ thành công | theo khung | theo khung | theo khung | `Reconcile`/`Layout`, giữ tới lần dựng thành công kế tiếp; cây dự phòng vẽ được hay vẽ lỗi đều không thay lỗi gốc | theo khung | theo khung | `Paint` khi khung vẽ lỗi; khung vẽ thành công kế tiếp **xoá** (kể cả khung chỉ đổi hover, không dựng `view`) |

### Gắn/gỡ bộ nhận (cùng đời; sau Codex canvas-r4)

Canvas trong bảng này luôn focus được (`focusable(true)`), nên gắn/gỡ `on_event` không đổi focus, hover, capture hay chuỗi
nhấp của runtime: chỉ đổi việc sự kiện có tới ai. Quy tắc: thiết kế, điểm 6.

| Trạng thái | Lúc chưa có bộ nhận | Khung gắn bộ nhận | Khung gỡ bộ nhận | Đổi trong lúc đã gỡ, rồi gắn lại |
|---|---|---|---|---|
| **focus** (đã báo) | nhận focus: không ai nghe, **không** ghi; phím/chữ/IME bị nuốt (cổng) | đang focus mà chưa ghi: `FocusGained` (sau `Resized` cùng khung), rồi phím tới được | không báo; đã ghi thì giữ | mất focus lúc gỡ: xoá, `FocusLost` không ai nhận; có lại focus rồi gắn: `FocusGained` |
| **cỡ** (`Resized`) | cỡ được cấp: không giao, **không** ghi | cỡ khác cỡ đã giao (hoặc chưa giao lần nào): `Resized` của cỡ hiện tại, dù cỡ không đổi từ khi canvas xuất hiện | không báo; cỡ đã giao giữ | cỡ/scale đổi lúc gỡ: `Resized` của cỡ mới khi gắn; không đổi: không báo |
| **hover**, **capture** (đã báo) | không ghi (nhận vào lặng lẽ) | đang hover/giữ capture mà chưa ghi: ghi lặng lẽ (sau đó `PointerLeft`/`CaptureLost` tới bộ nhận này) | không báo; đã ghi thì giữ | mất lúc gỡ: xoá, không ai nhận |
| **IME** (vùng host đã nhận) | không có `Seen::focus` nên không báo host | báo host cùng lượt đồng bộ với `FocusGained` | vùng đọc từ `Canvas` mới; vẫn báo nếu đã ghi focus | như cột "khung bình thường" của ma trận |

Test: mô hình ngẫu nhiên (bước `Listen`; chuỗi có `n % 3 == 0` bắt đầu với `w0` chưa có bộ nhận, `n % 5 == 0` với `w1`),
`a_receiver_attached_to_a_focused_canvas_hears_its_size_and_focus_before_any_key`,
`reattaching_a_receiver_reports_only_what_changed_while_it_was_gone` (`tests/canvas_model.rs`),
`asking_without_delivering_records_nothing` (đơn vị).

Test của ma trận: mô hình ngẫu nhiên `tests/canvas_model.rs::random_sequences_match_the_lifecycle_model` (mọi ô trừ cache và
IME, vì mô hình so sự kiện chứ không so lệnh vẽ hay vùng host); ô cache: các test K1–K7 và
`a_cloned_runtime_keeps_its_own_canvas_cache` ở `tests/canvas.rs`, `a_new_generation_never_reads_the_state_of_the_old_one`,
`retire_ends_every_state_of_the_old_life_at_once` (đơn vị); ô IME: `the_ime_area_*`, `a_canvas_that_drops_its_ime_area_*`
(`tests/canvas.rs`) và hai test đơn vị trên.

### Mô hình tham chiếu ngẫu nhiên (`tests/canvas_model.rs`)

- Mô hình thuần dữ liệu (`Model`) của ma trận trên: mỗi đời canvas được app gắn thế hệ của nó vào bộ nhận khi `view` dựng
  canvas, nên mô hình so được **đời nào** nhận gì. App thật (`World`): nút, hai vỏ `Row`/`Column` cỡ cố định mỗi vỏ có thể chứa
  một canvas, và canvas `/@bad` chỉ có `cursor` (không bộ nhận) vẽ clip quá sâu khi được hover. `on_message`: nút chuyển focus
  sang canvas `w0` (`UiCx::focus`); khi bật `redirect`, `FocusGained` của `w0` chuyển focus sang `w1`. Thêm sau r5: `on_key`
  của phím `f`/`g` focus `w0`/`w1` rồi `Continue`; `focus_chain` làm `FocusGained` của `w1` chuyển focus sang nút (chuỗi
  `w0 → w1 → nút`); `bounce` làm `FocusGained` của `w1` chuyển focus về `w0` (vòng `w1 → w0 → w1` cùng `redirect`);
  `Msg::Focus(n)` để `post` một lô nhiều thông điệp lần lượt đổi focus. Mô hình chạy phản ứng của app với `FocusGained`
  **ngay** trong lần đồng bộ phát ra nó (hàng settle theo chiều sâu) và định tuyến phím theo focus sau phản ứng đó. Thêm sau
  r6: bộ nhận và `on_message` ghi vào nhật ký chung `World::trace` (thứ tự **gọi**), và bước nút phụ (`Secondary`), cuộn
  (`Scroll`) tới canvas có bộ nhận giữ capture hoặc dưới con trỏ.
- Bước ngẫu nhiên (SplitMix64 tự viết, hạt cố định `0x5EED_CA2A_0003`, 2.400 chuỗi × 40 bước): rê, nhấn, nhả, nhấp (nhấp đúp khi
  lặp lại trong 500 ms), con trỏ rời, tiến 600 ms, vỏ đổi loại (đặt lại giữ id), gỡ/thêm canvas, vỏ đổi loại trong khung lỗi
  layout rồi khung hợp lệ (bản clone bị bỏ), khung trùng khoá, bật/tắt `redirect`, `ImePreedit`, chữ độc lập, `ImeEnabled`,
  phím, Tab, `Resized` scale 1/2, cửa sổ nhận/mất focus, gắn/gỡ `on_event` của canvas một vỏ (r4); phím `f`/`g` đổi focus
  trong `on_key`, lô 2–3 `Msg::Focus`, bật/tắt `focus_chain`, đặt `bounce` (r5); nút phụ, cuộn (r6). Sau mỗi bước còn so `settle_error` là
  `None` (không chuỗi nào trong mô hình chạm giới hạn). Canvas hai vỏ luôn
  `focusable(true)`; một phần chuỗi bắt đầu với canvas chưa có bộ nhận. Mô hình giữ riêng trạng thái runtime và trạng thái
  đã báo (ghi sau khi giao).
- Chạy trên `UiApp` thật với `FakeHost`: chuỗi chẵn qua `Harness` (luôn bơm khung); chuỗi lẻ gọi `UiApp::handle` trực tiếp và
  **hoãn** ngẫu nhiên (1/3) các khung đang xin, để sự kiện kế tới trước `RedrawRequested` (cách duy nhất tái hiện r3 (2):
  `Harness` luôn bơm khung sau mỗi sự kiện).
- So sau mỗi bước: dãy `CanvasEvent` mỗi đời nhận (rút gọn: bỏ toạ độ, cỡ; giữ `click_count`, nhấn/nhả, scale), widget đang
  focus, `click_count`, số hẹn giờ đang chờ (chuỗi nhấp còn mở?), `last_error` (khi không còn khung chờ), và bất biến
  "phím/chữ/IME chỉ tới đời giữa `FocusGained` và `FocusLost` của nó", và (r6) "mỗi lần gọi bộ nhận ngay sau là `on_message`
  của thông điệp nó trả, trước lần gọi bộ nhận kế".
- Bốn test tất định cùng tệp cho từng phát hiện r3 (bảng dưới) và giới hạn đồng bộ (app đổi focus qua lại ở mỗi
  `FocusGained`: `handle` vẫn trả về, phím/IME không tới canvas chưa nhận `FocusGained`, và từ r5 `settle_error` là
  `SettleLimit { limit: 8 }`); hai test tất định cho r4 (gắn/gỡ bộ nhận); ba test tất định cho r5 (bảng sự kiện × nguồn đổi
  focus, và hai ô của nó viết tường minh).

### Bảng cũ L1–L8 (chỉ mục, cập nhật theo thiết kế lại)

| # | Biến cố | Bất biến | Test |
|---|---|---|---|
| L1 | **Tạo**: id lần đầu là canvas (hoặc xuất hiện lại) | Đời mới: painter chạy, `Resized` lần đầu, không chuyển trạng thái nào | `resized_is_sent_at_the_first_frame_and_once_per_change`, `k1_canvas_that_reappears_after_being_removed_runs_the_painter_again`, mô hình |
| L2 | **Giữ qua khung** (cùng đời) | Cache dùng lại khi khoá khớp; `Resized` chỉ khi cỡ/scale đổi; đã báo giữ, không báo lại | `unchanged_inputs_never_call_the_painter_again_and_reuse_the_same_output`, `t_c1_idle_frames_do_not_call_the_painter`, `a_focus_set_by_the_app_reaches_the_canvas_exactly_once`, mô hình |
| L3 | **Đổi loại tại cùng id** | Ma trận, cột "đặt lại" | `k1_canvas_reset_by_a_kind_change_at_the_same_id_runs_the_painter_again`, `a_canvas_replaced_at_the_same_id_loses_its_state_through_its_old_receiver` |
| L4 | **Tổ tiên đổi loại** (canvas giữ id và loại) | Ma trận, cột "đặt lại" (kể cả chuỗi nhấp, r3) | `k1_canvas_under_an_ancestor_that_changes_kind_runs_the_painter_again`, `a_canvas_reset_by_an_ancestor_kind_change_hears_its_size_again`, `a_canvas_reset_by_an_ancestor_kind_change_loses_its_state_through_its_old_receiver`, `a_canvas_reset_by_an_ancestor_kind_change_starts_a_new_click_chain`, mô hình |
| L5 | **Gỡ khỏi cây** | Ma trận, cột "gỡ"; mục bị bỏ hẳn | `removing_a_focused_canvas_that_holds_the_capture_tells_it_what_it_lost`, `retain_drops_entries_of_vanished_canvases`, mô hình |
| L6 | **Clone runtime** | Ma trận, cột "clone runtime" | `a_cloned_runtime_keeps_its_own_canvas_cache`, `a_cloned_store_does_not_share_writes`, mô hình (bước khung lỗi layout) |
| L7 | **Đổi chủ focus trong một sự kiện** (`UiCx::focus` trong `on_key`/`on_message`, Tab, nhấp) | Bảng thứ tự T2, T5 | `a_canvas_focused_by_on_key_hears_focus_gained_before_the_key`, `ime_sent_before_the_next_frame_reaches_the_canvas_focused_by_on_message_after_focus_gained`, mô hình |
| L8 | **Vùng IME đổi chủ** | Ma trận, hàng IME | `the_ime_area_is_absolute_while_focused_and_reported_only_when_it_changes`, `a_canvas_that_drops_its_ime_area_claims_it_again_after_the_app_moved_it` |
| L9 | **Lỗi vẽ rồi phục hồi** (r3) | Ma trận, hàng `last_error` | `a_good_frame_clears_an_old_paint_error_and_a_build_error_stays_while_the_fallback_is_drawn`, `a_good_paint_clears_an_old_paint_error_but_never_a_build_error`, mô hình |
| L10 | **Gắn/gỡ bộ nhận** (cùng đời, r4) | Bảng "Gắn/gỡ bộ nhận": ghi sau khi giao; bộ nhận gắn sau nhận `Resized` và `FocusGained` của trạng thái hiện tại trước mọi phím | `a_receiver_attached_to_a_focused_canvas_hears_its_size_and_focus_before_any_key`, `reattaching_a_receiver_reports_only_what_changed_while_it_was_gone`, `asking_without_delivering_records_nothing`, mô hình |

Thay đổi hành vi do thiết kế lại (cần PM xem): (1) lỗi dựng khung (`Reconcile`/`Layout`) nay thắng lỗi vẽ của cây dự phòng
trong `last_error`; (2) chuỗi nhấp của **mọi** widget bị gỡ hoặc đặt lại (không chỉ canvas) bị huỷ khi khung chốt, vì chuỗi
nhấp là một trạng thái theo đời; (3) khi app đổi focus qua lại lồng quá 8 tầng trong một sự kiện (từ r5 có lỗi rõ ràng `UiError::SettleLimit`), phím/chữ/IME tới canvas đang
focus mà chưa nhận `FocusGained` bị bỏ (không chuyển cho app) tới khi đồng bộ xong ở sự kiện kế.

Ngoài vòng đời (cùng vòng r2): canvas có bộ nhận là widget **tương tác** (đếm nhấp, `interactive_ids`, `audit_targets`) dù
`focusable(false)`; canvas chỉ có `cursor` thì không (như nhãn chỉ có `cursor_icon`). Test:
`a_canvas_with_a_receiver_is_an_interactive_target_and_a_cursor_only_canvas_is_not`; mô hình (canvas `/@bad` cắt chuỗi nhấp).

## Hợp đồng Invalidation (`invalidation.rs`, H1)

- `kind_facts` có nhánh `ElementKind::Canvas` và destructure **đủ** bảy trường của `Canvas` (không `..`; `key_capture` thêm
  khi ghép U6): thêm trường vào `Canvas` mà chưa phân loại thì không biên dịch được.
- Hàng mới ở bảng QĐ-2 (rustdoc module và test `kind_rows`):

  | Thay đổi | Bit |
  |---|---|
  | `Canvas.paint_key` | `PAINT` |
  | `Canvas.focusable` (hiệu lực, đã tính mặc định theo `on_event`) | `PAINT` |
  | `Canvas.painter`, `Canvas.on_event` (closure khác), `Canvas.cursor`, `Canvas.key_capture`, `Canvas.ime_cursor_area` | không bit nào |

  `focusable` cho `PAINT` vì vòng focus chỉ có ở widget nhận focus (dư bit chỉ tốn hiệu năng; painter vẫn chạy lại **chỉ**
  theo khoá). `cursor`, `key_capture` và vùng IME chỉ dùng khi dispatch định tuyến hoặc báo cho host, không đổi lệnh vẽ
  (cùng lý do với `InteractionProps.*` → không bit của U6).
- `classify_state` vẫn toàn phần: WP không thêm trường vào `WidgetState` (bộ nhớ canvas và trạng thái "đã báo" của
  chuyển trạng thái nằm ngoài `WidgetState`: `CanvasStore` và `InputState` của `dispatch`). Sau khi gộp U6, hàm có thêm
  `focused` (hàng của U6); bảng test giữ hàng của cả hai bên. Test `table_covers_every_field` đòi mỗi trường của `Canvas` có ít nhất một hàng;
  `samples()` có thêm canvas nên test "đổi loại là `STRUCTURE`" phủ cả biến thể mới.
- Cho U-R3: setter state phải đánh dấu `PAINT` cho canvas khi `focused`/`hovered`/`pressed` **và** `window_focused` đổi.

## Lệch so với đặc tả và ADR (cần PM xem)

1. **`window_focused` nằm trong khoá bộ nhớ đệm** dù bảng K1–K8 của ADR không có hàng này. Painter nhận `window_focused`
   (đặc tả 4.11), nên nếu khoá bỏ nó thì cửa sổ mất focus mà canvas vẫn dùng hình cũ: thiếu hàng, lỗi đúng-sai. Đề nghị
   thêm hàng "K9: `window_focused` khác" vào ADR (ADR nói thêm hàng phải sửa ADR; WP này không sửa ADR).
2. **K6 hoãn tới khi engine có `text_generation`; không phải khuyết tật của WP này.** *(Lịch sử: K6 đã được làm trong U-TEXTGEN, xem `changes/U-TEXTGEN.md`; đoạn dưới giữ nguyên như lúc viết.)* Đặc tả 4.11 ([WPS-UI]) không có hàng
   K6; ADR 0017 có: QĐ-6.1 (bảng kích hoạt, hàng K6 "Thế hệ chữ khác (`Context::text_generation`)", dòng 367 ở rev `ca8b31a`),
   "Điều khoản ADR này áp cho U-CANVAS" (khoá `(paint_key, rect, scale, theme, thế hệ chữ, state)`, dòng 1115–1119) và T-C4
   (mỗi hàng K1–K7 một test). Tức là ADR **yêu cầu** K6 trong phạm vi U-CANVAS. Engine ghim (`ca8b31a`) **chưa có** API này:
   `git grep text_generation ca8b31a` chỉ trúng `docs/adr/0017-retained-ui-incremental-rendering.md` (bảng K6 và phác thảo
   API ở dòng 978), không trúng mã nguồn nào.

   **Quyết định của PM (2026-12-13, đã kiểm ADR 0017, chấp nhận):** ADR 0017 §QĐ-3.4 định nghĩa
   `Context::text_generation(&self) -> u64` như một API **engine chưa có** ở rev ghim (grep xác nhận không có trong engine
   `main`); chiều K6 "thế hệ chữ" của khoá bộ nhớ đệm vẽ phụ thuộc API đó. Vì vậy K6 và test T-C4 cho K6 **hoãn** tới khi
   engine có `text_generation`: PM xếp WP engine `E-TEXTGEN`; sau khi nó vào, macon-ui nâng rev engine rồi thêm trường thế
   hệ chữ vào `CacheKey` (`widgets/canvas.rs`) và test T-C4 cho K6. Đây **không** phải khuyết tật của U-CANVAS.
3. **`Canvas::key_capture` có từ lúc ghép U6** (trước đó chưa có vì `KeyCapture` thuộc U6). Bản đầu dự định chuyển
   `focusable`/`cursor` của `Canvas` sang `InteractionProps` trong `Element::canvas`; khi ghép đã **không** làm vậy: chuyển thì
   `Canvas` giữ bản sao chết của ba trường và hai nơi lệch nhau khi app gọi builder ở cả hai cấp. Cách đã chọn: `Canvas` giữ
   mặc định **của canvas**, `InteractionProps` (builder cấp phần tử của U6) vẫn dùng được: `Element::focusable` và
   `Element::cursor_icon` đặt tường minh thì thắng; `key_capture` của hai nơi được **hợp** (`KeyCapture::union`, `pub(crate)`).
   Cần PM xem nếu muốn một nơi duy nhất.
4. **`painter_calls`**: ADR muốn bộ đếm trong `UiFrameStats` (chưa có) hoặc `FakeHost` (painter chạy trong `paint`, không
   thấy host). Test dùng bộ đếm trong closure của painter; thêm vào `UiFrameStats` khi nó có.
5. **Gốc luôn được cấp cả cửa sổ**: `Element::canvas(..).width(Fixed(..))` ở **gốc** bị layout bỏ qua (hành vi sẵn có của
   U3); đặt canvas trong một cột/panel khi cần cỡ cố định (test và ví dụ làm vậy).
6. **Canvas không vẽ nền/viền** và bỏ qua `StyleProps` (trừ vòng focus của `paint.rs` áp cho mọi widget đang focus, bo góc 0);
   `disabled` chưa có nghĩa với canvas.
7. **Clip lồng**: kết quả painter có `ClipGroup` riêng thì độ sâu thành 2 (canvas + nội dung); độ sâu vượt `MAX_CLIP_DEPTH`
   trả `PaintError::Clip` như mọi lỗi clip khác (`UiApp` coi là lỗi vẽ và draw danh sách rỗng).

## Điểm ghép với U6 (ghép khi gộp `main` `f6c756b`)

Hàm đã viết sẵn ở bản đầu (`translate`, `EventCtx`, `window_focus_events`, `Canvas::{emit, is_focusable}`,
`CanvasStore::{resized, ime_changed, ime_forget}` (nay `CanvasLife`, theo đời), `ime_area_absolute`) nay đều được `dispatch` gọi; mọi
`#[allow(dead_code)]` của chúng đã gỡ. Quy tắc giao sự kiện ghi ở `//!` của `dispatch` (mục "Canvas") và của
`widgets::canvas` (mục "Sự kiện"). Canvas có `Behavior::Canvas` riêng trong chỉ mục input (một nhánh `match`, theo quy tắc
điểm nối). Thông điệp canvas đi qua `Ui::on_message`; phần của canvas **không** tới `Ui::on_platform_event`.

| # | Điểm ghép (bản đầu) | Trạng thái | Cách làm | Test (`tests/canvas.rs` trừ khi ghi khác) |
|---|---|---|---|---|
| 1 | Hit-test, `translate`, `PointerLeft`, `FocusGained`/`FocusLost` | **đã ghép** | Canvas có bộ nhận (hoặc `cursor` khác mặc định) là đích con trỏ. `PointerMoved` tới chủ capture nếu là canvas, không thì canvas đang hover. Chuyển trạng thái do `canvas_transitions` phát: so focus/hover/chủ capture (theo đời) với lần báo trước (`CanvasLife::seen`), nên mỗi lần đổi một sự kiện dù đổi ở đâu (nhấp, Tab, `UiCx::focus`, chốt khung) | `pointer_events_are_local_and_follow_the_capture_outside_the_canvas`, `a_focus_set_by_the_app_reaches_the_canvas_exactly_once` |
| 2 | Chuỗi focus, `Canvas::key_capture`, Tab tới canvas có `KeyCapture::ALL` | **đã ghép** | `Element::is_focusable`: mặc định của canvas là `Canvas::is_focusable`. Phím giữ = hợp `Canvas::key_capture` và `Element::key_capture`. Phím/chữ/IME mà dispatch chuyển tiếp tới canvas được `deliver_to_canvas` giao cho bộ nhận thay vì cho app | `tab_reaches_a_canvas_that_holds_every_key_and_the_escape_chord_leaves_it`, `without_key_capture_tab_leaves_the_canvas` |
| 3 | Pointer capture khi kéo, `window_focus_events` khi `FocusChanged`, `CaptureLost` khi canvas bị gỡ | **đã ghép** | Capture của U6 (nút chính); lần nhả ngoài canvas vẫn tới canvas, toạ độ cục bộ âm. `FocusChanged`: `canvas_window_focus` (`CaptureLost` rồi `WindowFocus`). Canvas bị gỡ/đặt lại khi đang giữ capture/focus/hover nhận `CaptureLost`/`PointerLeft`/`FocusLost` qua bộ nhận của **đời cũ** (`CanvasLife::retire`). Người dùng tự nhả không phải `CaptureLost` | `losing_window_focus_while_dragging_sends_capture_lost_then_window_focus`, `removing_a_focused_canvas_that_holds_the_capture_tells_it_what_it_lost` |
| 4 | `Resized` sau mỗi layout | **đã ghép** | `canvas_resized` khi chốt khung (cỡ layout và `scale_factor`); thông điệp đưa vào `on_message` sau khi khung đã vẽ (một khung mới) | `resized_is_sent_at_the_first_frame_and_once_per_change` |
| 5 | Vùng IME tuyệt đối khi có focus, chỉ báo khi khác vùng cuối cùng đã gửi host | **đã ghép** | Trong `canvas_transitions`: `ime_area_absolute`, `ime_changed` (vùng của chính canvas đổi?) rồi `report_ime_area` với `InputState::ime_area`, trạng thái **chung** với `UiCx::set_ime_cursor_area` (vùng cuối cùng thực sự gửi host); host từ chối thì `ime_forget`; mất focus thì `ime_forget` | `the_ime_area_is_absolute_while_focused_and_reported_only_when_it_changes` (host đếm lời gọi), `the_ime_area_the_host_really_holds_is_one_state_shared_by_the_app_and_the_canvas` (A, B, A) |
| 6 | `host.set_cursor(canvas.cursor)` khi hover | **đã ghép** | `Canvas::cursor` là hình mặc định của nút canvas trong chỉ mục; `sync_pointer` của U6 đặt | trong test của mục 1 (`host().cursor()`) |
| 7 | Test còn thiếu (Tab, `Text`/IME qua dispatch thật, `CaptureLost` qua `FocusChanged(false)` thật, `set_ime_cursor_area` trên host giả) | **đã có** | chạy trên `Harness`/`UiApp` + `FakeHost` thật | 10 test mới, thêm `keys_text_and_ime_reach_the_canvas_only_while_it_has_focus`, `secondary_buttons_and_scroll_go_to_the_canvas_under_the_pointer` |
| 8 | `FocusChanged` phải xin khung (canvas vẽ theo `window_focused`) | **đã có sẵn ở U6** | U6 xin khung khi focus cửa sổ đổi (vòng focus) | `a_change_of_window_focus_runs_the_painter_again_because_the_painter_reads_it` (painter) |

Ngoài sáu mục trên, khi ghép đã quyết (cần PM xem):

- **Vùng IME là một trạng thái chung** (sửa sau Codex canvas-r1): `UiCx::set_ime_cursor_area` và canvas đang focus cùng ghi nhớ
  *vùng cuối cùng thực sự gửi cho host* (`InputState::ime_area`), nên A (app), B (canvas), A (app) tới host đủ ba lần. Canvas
  vẫn chỉ báo khi vùng của chính nó đổi hoặc khi nhận focus (không giành lại vùng ngay sau khi app đặt vùng khác). Hệ quả:
  mất rồi có lại focus mà host vẫn giữ đúng vùng của canvas thì **không** báo lại (trước đây luôn báo lại).
- **`scale_factor` không hữu hạn hoặc không dương** ở `Resized` bị `UiApp` bỏ, giữ tỉ lệ cũ (Codex canvas-r1: `NaN` làm `Resized`
  của canvas phát lại mỗi khung); so sánh cỡ/scale đã báo dùng so bit.
- **Lần nhấn bắt lại đúng canvas khi lần nhả trước bị mất** phát `CaptureLost` rồi mới tới lần nhấn mới.
- **Nút phụ và `Scroll`** tới canvas **có bộ nhận** đang giữ capture hoặc dưới con trỏ; không có thì chuyển tiếp cho app như U6
  (canvas trang trí không nuốt cuộn). Nút phụ không đổi focus, không bắt capture, `click_count` luôn 1. Canvas có bộ nhận là
  widget tương tác dù không focus được: đếm nhấp, có trong `interactive_ids` (nên trong `audit_targets`); canvas chỉ có `cursor`
  thì không, như nhãn chỉ có `cursor_icon` (sửa sau Codex canvas-r2: trước đó mọi canvas đếm nhấp nhưng chỉ canvas focus được
  có trong `interactive_ids`).
- **`ModifiersChanged`** được UI ghi lại cho `modifiers` của sự kiện con trỏ canvas và vẫn chuyển tiếp cho app.
- **Lần nhả, lần lặp và chữ đi kèm lần nhấn** tới canvas theo quy tắc phím vật lý của U6 (đích của lần nhấn), kể cả khi canvas
  đã mất focus giữa chừng; `EventCtx::focused` là `true` cho mọi sự kiện phím/chữ/IME mà dispatch đã chọn đích. Đặc tả 4.11
  "`Key` chỉ đến canvas khi có focus" được giữ cho **lần nhấn**, văn bản độc lập và `Ime*`.
- **Thông điệp của chuyển trạng thái do chính `on_message` gây ra** (ví dụ app gọi `UiCx::focus` khi nhận `FocusGained`) được
  báo **ngay** trong cùng sự kiện (sửa sau Codex canvas-r3; trước đó dời sang sự kiện kế nên IME tới trước `FocusGained`):
  hàng settle đồng bộ sau **mỗi** `on_message` (từ r5: không phải sau cả lô) và chạy chuyển trạng thái trước thông điệp kế,
  lồng tối đa 8 tầng để chặn vòng vô hạn khi app đổi focus qua lại (vượt thì `UiApp::settle_error` là
  `UiError::SettleLimit`); phần còn lại báo ở đầu sự kiện kế, và trong lúc đó cổng giao phím không cho phím/IME tới canvas
  chưa nhận `FocusGained`. Phím nhấn được settle sau `on_key` rồi mới chọn đích (r5).

Còn chờ (không làm được trong phạm vi ghép U6):

- ~~**K6** (thế hệ chữ) và T-C4 cho K6~~: **đã làm trong U-TEXTGEN** (`changes/U-TEXTGEN.md`): engine nâng lên `d27c7bf`
  (có `Context::text_generation`), `CacheKey` có `text_generation`, test K6 và mô hình ngẫu nhiên.
- **K9** (`window_focused` trong khoá): chờ PM sửa ADR 0017 (lệch 1).
- **`painter_calls` trong `UiFrameStats`**: chờ có `UiFrameStats` (lệch 4).
- **U-R3**: setter state phải đánh dấu `PAINT` cho canvas khi `focused`/`hovered`/`pressed`/`window_focused` đổi (ghi ở
  rustdoc `invalidation`); hiện `UiApp` vẽ lại cả cây nên đúng.
- **`E-TEXTSRC`** (việc engine của U6): `TextInput` không có nguồn nên chữ IME tới canvas theo cùng phép đoán của U6.
- **Canvas trong `ScrollView`**: cuộn tới canvas có bộ nhận dưới con trỏ, chưa xét chuyện chuyển cuộn lên `ScrollView` cha (U7).
- **Kiểm tay** `examples/canvas_grid.rs` trên cửa sổ thật (gõ phím, IME thật trên Windows): **chưa làm** (quy tắc dự án:
  không chạy cargo trên máy dev; home1 không có màn hình).

### Ghép với U-TABS (gộp `main` sau #23)

Hai WP cùng thêm biến thể `ElementKind` (`Canvas`, `TabBar`) và `Behavior`; mọi `match` (không nhánh `_`) có cả hai.
Bảng `classify` toàn phần: `KindFacts` mang cả `paint_key`/`focusable` (canvas) và `tab_bar`; hàng `kind.canvas.*` và
`kind.tab_bar.*` đều giữ, `samples()` có 9 biến thể. Chỗ hai hành vi chồng nhau:
- **Nút giữa, cuộn**: thanh tab dưới con trỏ xét trước (như U-TABS: nút giữa trên thân tab đóng được, con lăn trên thanh
  cuộn được); thanh không nhận (trả "chuyển tiếp") thì như nút phụ khác của U-CANVAS: tới canvas có bộ nhận đang giữ capture
  hoặc dưới con trỏ, không có thì tới app (`dispatch::untaken`, `secondary_to_canvas`). Nhấn nút phụ khác nút giữa vẫn huỷ lần
  nhấn đang giữ trên thanh tab (U-TABS) trước khi tới canvas.
- **Nút chính**: lần nhấn ghi đích thanh tab từ khung đã vẽ (U-TABS) **và** phát chuyển trạng thái rồi lần nhấn cho canvas
  (U-CANVAS); lần nhả: `tab_click` cho thanh tab, `activation_messages` cho nút, rồi chuyển trạng thái và lần nhả cho canvas.
- **Khung**: `rebuild` trả widget bị gỡ/reset (cho `frame_committed` của U-TABS) và không gọi bộ nhận canvas nào (r6);
  `redraw` vẽ, chốt khung thanh tab, `draw`, rồi settle (`Resized`, chuyển trạng thái do chốt khung) qua cổng. `list_or_empty` giữ quy tắc `last_error`
  của U-CANVAS (khung vừa vẽ) trên kiểu trả về kèm khung thanh tab.
- Thanh tab mặc định focus được và là đích nhấp, hình con trỏ `Pointer` (như U-TABS); không giữ phím thêm, không là đích
  con trỏ riêng ngoài lý do đó.

### Ghép với U7 (gộp `main` sau #26: `ScrollView`, `ScrollIntent`, `pointer_target`)

Gộp ngữ nghĩa, giữ cả hai hành vi: cổng giao duy nhất, `CanvasLife` theo đời, `retired`, `Resized` sau `draw` (U-CANVAS);
`ScrollView`, bộ phân xử `ScrollIntent`, kéo con trượt, `pointer_target` cho hover/nhấn/nhả/nút giữa/con lăn, `last_error` ở
lần layout lại, vị trí con trỏ lưu từ mọi sự kiện có toạ độ (U7). Mọi bảng "phát hiện → bất biến → test" của hai bên giữ
nguyên (ở đây và ở `changes/U7.md`); dưới đây chỉ là phần mới. Mục "Ghép với U-TABS" ở trên giữ nguyên làm lịch sử; đường con
lăn của nó (thanh tab trước, rồi canvas) nay là một trường hợp của đường leo U7 bên dưới.

| # | phát hiện (khi gộp) | bất biến | test |
|---|---|---|---|
| c7-1 | chọn đích canvas dùng `InputIndex::hit` (nhấn, nhả, nút phụ, `listening_canvas`) trong khi U7 cho thanh cuộn che widget bên dưới | mọi quyết định con trỏ của canvas qua `pointer_target`: trên dải thanh cuộn (có con trượt) canvas không được hover (rê vào là `PointerLeft`), không nhận nhấn/nhả (nút chính bắt đầu kéo thanh cuộn), nút phụ hay con lăn; hover của canvas là `runtime.hovered()` mà `sync_pointer` đã tính bằng `pointer_target` | `canvas_scroll::a_canvas_in_a_scrolled_view_gets_local_points_after_the_scroll_and_nothing_under_the_scrollbar` (bước 5, 6) |
| c7-2 | hai `dispatch::scroll` (U-CANVAS: thanh tab rồi canvas; U7: leo từ `pointer_target`) | một đường leo: bắt đầu ở `ScrollView` nếu con trỏ trên dải thanh cuộn, không thì nút trên cùng; nút trong cùng nhận: thanh tab cuộn được, `ScrollView` cuộn được, hoặc canvas có bộ nhận (luôn nhận, nếu `listening_canvas` có đích: chủ capture là canvas có bộ nhận thì nó); hết đường leo thì canvas có bộ nhận đang giữ capture, rồi app | như trên (bước 2, 4, 6); `canvas_gate` (con lăn qua cổng); `scroll_tabs`, `scroll` (đường leo U7 không đổi khi không có canvas) |
| c7-3 | `pointer_moved` của U-CANVAS ghi `input.pointer` riêng; U7 ghi ở một chỗ (`sync_pointer_position`) trước định tuyến và kéo thanh cuộn ở `pointer_moved` | `pointer_moved` = kéo thanh cuộn (U7) + hover + `CanvasInput::Pointer { Hover }`; vị trí chỉ ghi ở `sync_pointer_position` (cũng bỏ ghi trùng ở nút chính) | `canvas_scroll` (bước 3); `scroll::a_wheel_event_moves_the_stored_pointer_to_its_position` |
| c7-4 | `rebuild` của U-CANVAS (chỉ mục kèm thế hệ, huỷ hẹn giờ của chuỗi nhấp đã kết thúc, `retired`) và `build_frame` chung của U7 | `build_frame` dựng chỉ mục bằng `InputIndex::build(.., runtime)` (cả lần dựng lại sau `apply_request`); `rebuild` sau `build_frame` huỷ hẹn giờ đã kết thúc rồi giữ chỉ mục cũ ở `retired`; `relayout` không kết thúc đời nào (`gone` rỗng) nên không đụng `retired` và không xếp `Resized` (cuộn không đổi cỡ canvas) | `canvas_model` (mô hình vòng đời), `canvas_gate::resized_*`, `scroll::scrolling_asks_for_a_relayout_not_a_new_view` |
| c7-5 | phím: settle sau `on_key` (canvas-r5) chạy `on_message` (đặt `dirty`), rồi đường phím cuộn của U7 ghi đè `dirty = rebuild_unless_scrolled` → mất lần dựng lại của thông điệp đó | thông điệp mà lần settle đó chạy cộng vào cờ dựng lại: `rebuild_unless_scrolled \|\|= dirty sau settle` | `canvas_scroll::a_message_run_by_the_settle_after_on_key_still_rebuilds_the_view_when_the_key_only_scrolls` |
| c7-6 | `last_error`: U7 xoá lỗi dựng khi layout lại thành công (u7-r4 #4); U-CANVAS giữ lỗi dựng "tới lần dựng thành công kế tiếp" và xoá lỗi `Paint` ở lần vẽ thành công (canvas-r3) | "lần dựng khung" gồm dựng lại và layout lại; khung không dựng gì (chỉ hover) không xoá lỗi dựng; lỗi `Paint` do lần vẽ quyết (`list_or_empty`) | `scroll::a_successful_relayout_clears_the_error_of_a_failed_rebuild`, `app::tests::a_good_paint_clears_an_old_paint_error_but_never_a_build_error` |
| c7-7 | canvas trong `ScrollView`: clip và toạ độ | hit-test giao `clip` của khung đã cuộn; toạ độ cục bộ từ `rect` đã cuộn; vẽ trong `ClipGroup` = `rect ∩ clip` (đã gồm clip của `ScrollView`), thanh cuộn vẽ sau canvas; cuộn đổi `rect` tuyệt đối nên painter chạy lại (K3) | `canvas_scroll` (bước 3, 4) |
| c7-8 | `Behavior` có cả `Canvas` và `Scroll`; mọi `match` không nhánh `_` | mỗi `match` có cả hai nhánh (canvas: không phải đích thanh tab, phím chuyển tiếp tới chính nó; `ScrollView`: không clickable, nuốt phím không cuộn) | biên dịch; các test hai bên |
| c7-9 | vị trí con trỏ lưu từ mọi sự kiện có toạ độ (U7 r7): nút phụ hay con lăn ở chỗ khác vị trí đã lưu đồng bộ hover như một lần rê. Trên gate đầu tiên sau gộp, hai test U-CANVAS đỏ: `secondary_buttons_and_scroll_go_to_the_canvas_under_the_pointer` (con lăn ngoài canvas sau con lăn trên canvas: thật có `PointerLeft`, test chờ rỗng) và mô hình vòng đời (mô hình coi nút phụ/con lăn "không đổi hover") | canvas vừa thôi hover vì sự kiện có toạ độ nhận `PointerLeft` (chuyển trạng thái, giao trước chính sự kiện) và không nhận `Scroll`/nút nào; đã báo luôn khớp runtime. Test **siết**, không nới: `is_empty()` thành `== [PointerLeft]`; mô hình **mở rộng** (`Model::positioned`: khác vị trí đã lưu thì dời, đồng bộ hover, `sync`), so sánh của mô hình không đổi | `canvas::secondary_buttons_and_scroll_go_to_the_canvas_under_the_pointer`, `canvas_model::random_sequences_match_the_lifecycle_model` |

Giới hạn và điều không chắc của phần gộp:

- Canvas có bộ nhận trong `ScrollView` **luôn** nhận con lăn trên nó (bộ nhận không trả "không dùng"), nên con lăn trên canvas
  không cuộn trang; muốn cuộn trang thì cuộn ở chỗ khác, kéo thanh cuộn hay dùng phím. Muốn "chuỗi cuộn" qua canvas thì phải thêm
  vào API bộ nhận một giá trị "đã dùng/không dùng" (đổi hợp đồng, không làm ở lần gộp).
- Đột biến đã thử trên home1 (bản sao, cây cục bộ không đổi; cả hai làm test đỏ): (A) bỏ dòng cộng `dirty` sau settle vào
  `rebuild_unless_scrolled` (c7-5) → `a_message_run_by_the_settle_after_on_key_still_rebuilds_the_view_when_the_key_only_scrolls`
  đỏ (`view_count`); (B) tắt nhánh canvas của đường leo con lăn (c7-2) →
  `a_canvas_in_a_scrolled_view_gets_local_points_after_the_scroll_and_nothing_under_the_scrollbar` đỏ (bước 4). Chưa thử đột
  biến cho c7-1, c7-3, c7-4, c7-6, c7-7.

Test ở `tests/canvas_scroll.rs` (2 test).

## Test

- `tests/canvas.rs` (36 test + 1 bench `#[ignore]`; 10 test sự kiện qua `dispatch` thật thêm khi ghép U6, xem bảng điểm ghép):
  painter nhận đúng rect/scale/theme/cờ; rect snap ở scale 1,5; kết quả nằm trong
  `ClipGroup` đúng rect; clip giao với tổ tiên (painter vẫn nhận rect đầy đủ); rect rỗng và canvas bị clip hết không gọi painter;
  layout mặc định Fill; clip lồng của painter được giữ và quá sâu là lỗi; vòng focus; golden `grid_4x3`; K1 (hai cách), K2, K3, K4, K5,
  K7 (focus, hover, pressed), `window_focused`; painter mới cùng khoá không chạy; hai canvas độc lập; T-C1, T-C2, T-C3 trên `Harness`;
  `Element` với canvas là `Clone + PartialEq + Debug + Send + Sync`.
- `src/widgets/canvas.rs` (13 test đơn vị): toạ độ cục bộ (kể cả ngoài canvas), phím/`Text`/IME chỉ khi focus, `WindowFocus`/`CaptureLost`,
  `focusable` mặc định, `emit`, `Resized` một lần, vùng IME tuyệt đối không báo lại, `retain`, khoá bộ nhớ đệm, giao hình chữ nhật.
- Sau Codex canvas-r1 (đỏ trước khi sửa, chạy ở home1): `k1_canvas_under_an_ancestor_that_changes_kind_runs_the_painter_again`,
  `a_canvas_reset_by_an_ancestor_kind_change_hears_its_size_again`, `a_new_press_that_recaptures_the_same_canvas_reports_the_lost_drag_first`,
  `a_non_finite_or_non_positive_scale_factor_is_ignored_and_does_not_loop` (NaN, ±inf, 0, âm),
  `the_ime_area_the_host_really_holds_is_one_state_shared_by_the_app_and_the_canvas` (A, B, A); thêm
  `a_key_release_follows_its_press_to_the_canvas_after_the_focus_moved` (khoá hành vi đã có, xanh từ đầu).
- Sau Codex canvas-r2: bảng dưới. Sáu test mới (5 trong `tests/canvas.rs`, 1 đơn vị) đỏ trước khi sửa ở home1
  (`cargo test -p macon-ui --locked --test canvas` và `--lib widgets::canvas`, trên cây chỉ có test); test L3 xanh từ đầu (khoá
  hành vi đã đúng). `tests/canvas.rs` nay 48 test + 1 bench `#[ignore]`; `src/widgets/canvas.rs` 14 test đơn vị.

### Phát hiện Codex r1, r2, r3 → bất biến → test

| Vòng | Phát hiện | Bất biến (vòng đời ở mục "Vòng đời canvas") | Test |
|---|---|---|---|
| r1 | Canvas dưới tổ tiên đổi loại dùng lệnh vẽ cũ | L4: canvas đặt lại không dùng lại cache | `k1_canvas_under_an_ancestor_that_changes_kind_runs_the_painter_again` |
| r1 | Canvas đặt lại vì tổ tiên không nhận lại `Resized` | L4: canvas đặt lại là canvas mới (L1), cỡ đã báo bị quên | `a_canvas_reset_by_an_ancestor_kind_change_hears_its_size_again` |
| r1 | Lần nhấn bắt lại cùng canvas mất `CaptureLost` | Mỗi lần mất capture không do người dùng nhả phát đúng một `CaptureLost`, trước lần kéo mới | `a_new_press_that_recaptures_the_same_canvas_reports_the_lost_drag_first` |
| r1 | `scale_factor` `NaN` tạo vòng khung | Tỉ lệ không hữu hạn hoặc không dương bị bỏ ở biên `UiApp`; so cỡ theo bit | `a_non_finite_or_non_positive_scale_factor_is_ignored_and_does_not_loop`, `resized_compares_bits_so_a_nan_is_reported_once` |
| r1 | Hai bộ nhớ vùng IME làm host giữ sai vùng (A, B, A) | Vùng cuối cùng thực sự gửi host là một trạng thái chung app/canvas | `the_ime_area_the_host_really_holds_is_one_state_shared_by_the_app_and_the_canvas` |
| r1 | Tài liệu `Key`/`Text` lệch quy tắc phím vật lý | Lần nhả đi theo đích lần nhấn | `a_key_release_follows_its_press_to_the_canvas_after_the_focus_moved` |
| r2 (chặn) | Clone runtime chia sẻ bảng canvas: A lấy lệnh vẽ của B | L6: mỗi bản runtime sở hữu bảng của nó (`Clone` sao chép bảng, lệnh vẽ trong `Arc` bất biến) | `a_cloned_runtime_keeps_its_own_canvas_cache`, `a_cloned_store_does_not_share_writes` |
| r2 | Tổ tiên đổi loại: `CaptureLost`/`FocusLost` tới bộ nhận mới, mất `PointerLeft` khi con trỏ còn trên canvas | L3–L5: đời bị gỡ hoặc đặt lại mất trạng thái qua bộ nhận của chính đời đó (sau r3: `CanvasLife::retire` trong `reconcile`, bộ nhận tìm theo id và thế hệ), dù khung mới có canvas cùng id | `a_canvas_reset_by_an_ancestor_kind_change_loses_its_state_through_its_old_receiver`, `a_canvas_replaced_at_the_same_id_loses_its_state_through_its_old_receiver` |
| r2 | Canvas bỏ `ime_cursor_area` một khung rồi khai báo lại A: host giữ B | L8: canvas đang focus bỏ vùng thì vùng nó đã muốn báo bị quên | `a_canvas_that_drops_its_ime_area_claims_it_again_after_the_app_moved_it` |
| r2 | `on_key` focus canvas rồi `Continue`: `Key` tới trước `FocusGained` | L7: chuyển trạng thái phát trước input của chủ mới trong cùng sự kiện | `a_canvas_focused_by_on_key_hears_focus_gained_before_the_key` |
| r2 | Canvas có bộ nhận, `focusable(false)` đếm nhấp nhưng không trong `interactive_ids` | Canvas có bộ nhận là tương tác (đếm nhấp ⇔ `interactive`); canvas chỉ có `cursor` thì không | `a_canvas_with_a_receiver_is_an_interactive_target_and_a_cursor_only_canvas_is_not` |
| r2 (nhỏ) | Ví dụ nói painter chỉ chạy lại khi `paint_key` đổi; `list_or_empty` nói lỗi vẽ không chạm tới | Tài liệu theo mã: bảng khoá đầy đủ; lỗi clip của canvas tới được qua API công khai | (tài liệu; lỗi clip: `clip_groups_inside_the_painter_result_are_kept_and_too_deep_ones_are_an_error`) |
| r2 (nhỏ) | Ví dụ in nguyên văn `Text`/`ImePreedit` | Ví dụ chỉ in tên sự kiện | (ví dụ, không có test) |
| r3 | Chuỗi nhấp sống qua lần đặt lại: lần nhấn đầu ở canvas mới có `click_count` 2 | Chuỗi nhấp thuộc **đời**; `retire` huỷ chuỗi và hẹn giờ; lần nhấn đầu của đời mới là 1 | `a_canvas_reset_by_an_ancestor_kind_change_starts_a_new_click_chain`, `a_click_chain_counts_on_the_same_life_only`, `retire_ends_every_state_of_the_old_life_at_once` (đơn vị), mô hình (so `click_count` và số hẹn giờ chờ) |
| r3 | `on_message` gọi `UiCx::focus(B)`: IME tới B trước `FocusGained` | Bảng thứ tự T5 (đồng bộ ngay sau mỗi lượt `on_message`); cổng T3 (`Ime*`, lần nhấn, chữ độc lập chỉ tới đời đã nhận `FocusGained`) | `ime_sent_before_the_next_frame_reaches_the_canvas_focused_by_on_message_after_focus_gained`, `a_focus_ping_pong_is_bounded_and_keys_never_reach_a_canvas_before_its_focus_gained`, mô hình (bất biến "phím chỉ giữa `FocusGained` và `FocusLost`", backend hoãn khung) |
| r3 | `last_error()` giữ lỗi `Paint` cũ sau khi đã vẽ được | Ma trận, hàng `last_error`: khung vẽ thành công xoá lỗi `Paint`; lỗi dựng khung giữ tới lần dựng thành công | `a_good_frame_clears_an_old_paint_error_and_a_build_error_stays_while_the_fallback_is_drawn`, `a_good_paint_clears_an_old_paint_error_but_never_a_build_error` (đơn vị), mô hình |
| r3 (nhỏ) | Rustdoc mục Con trỏ (`dispatch.rs`) nói nút phụ và cuộn luôn chuyển tiếp cho app | Tài liệu theo mã: tới canvas có bộ nhận, ngược lại chuyển tiếp; dẫn tới mục Canvas | (tài liệu; hành vi: `secondary_buttons_and_scroll_go_to_the_canvas_under_the_pointer`) |
| r3 (nhỏ) | Subject commit `e4bc0c6` gộp hai mục tiêu | Không viết lại lịch sử đã đẩy; các commit sau giữ subject ngắn, một mục tiêu | (quy trình) |
| r3 | K6 chưa cài | Không phải khuyết tật của WP; lệch 2 | (chờ engine) |
| r4 (chặn) | Canvas `focusable(true)` chưa có `on_event` nhận focus: `Seen::focus` vẫn ghi dù `FocusGained` không tới ai; gắn bộ nhận sau (cùng đời, vẫn focus) thì không có `FocusGained` mà phím đi qua cổng | Thiết kế, điểm 6 (ghi sau khi giao); L10 | `a_receiver_attached_to_a_focused_canvas_hears_its_size_and_focus_before_any_key`, mô hình (bước `Listen`, chuỗi bắt đầu không có bộ nhận) |
| r4 | `canvas_resized` ghi cỡ đã báo trước khi giao: canvas chưa có bộ nhận rồi gắn bộ nhận, cỡ không đổi: không có `Resized` | Thiết kế, điểm 6; L10 | cùng test trên, `reattaching_a_receiver_reports_only_what_changed_while_it_was_gone`, `asking_without_delivering_records_nothing` (đơn vị), mô hình |
| r4 | K6 hoãn mà ghi chú vẫn nói "PM cần quyết" | PM đã quyết (2026-12-13): K6 và T-C4 cho K6 hoãn tới WP engine `E-TEXTGEN`; ghi ở lệch 2 và ở `CacheKey` | (đã làm trong U-TEXTGEN: `k6_*`, `changes/U-TEXTGEN.md`) |
| r5 (chặn) | `on_key` focus A; `canvas_transitions` tạo `lead` nhưng `key_pressed` chọn đích trước khi `on_message` của `lead` chạy: `FocusGained(A)` chuyển focus sang B mà phím vẫn tới A | Bảng thứ tự T2, T5; bảng sự kiện × nguồn đổi focus, quy tắc (1): settle **trước** khi chọn đích, đích tính lúc giao | `a_key_goes_to_the_canvas_that_focus_gained_moved_focus_to`, `the_order_table_holds_for_every_event_and_focus_source`, mô hình (bước `FocusKey`, `focus_chain`, `bounce`) |
| r5 | `post` chạy `on_message` cho cả lô rồi mới đồng bộ: lô focus A rồi B, A không nhận chuyển trạng thái | T5, quy tắc (2): đồng bộ sau **mỗi** `on_message`, chuyển trạng thái chạy trước thông điệp kế (hàng settle theo chiều sâu); quy tắc (3): ≤ 8 tầng, vượt thì `UiError::SettleLimit` | `each_message_of_a_batch_reports_its_own_focus_change`, cột lô của bảng, `a_focus_ping_pong_...` (lỗi rõ ràng), mô hình (bước `Batch`) |
| r5 (nhỏ) | Tài liệu `translate` nói `Key`/`TextInput`/`Ime*` chỉ tới canvas đang focus, trái với lần nhả đi theo lần nhấn | Tài liệu theo mã: đích bàn phím **độc lập** (lần nhấn, `Ime*`, chữ độc lập: canvas đang focus lúc giao, đã nhận `FocusGained`) và **đi theo lần nhấn** (lần lặp, lần nhả, chữ đi kèm: dù focus đã đổi); `EventCtx::focused` là "đích bàn phím", không phải "đang focus" | (tài liệu; hành vi: `a_key_release_follows_its_press_to_the_canvas_after_the_focus_moved`) |
| r6 (chặn) | Nhấn chuột: bộ nhận nhận `FocusGained` rồi ngay `PointerButton` lúc định tuyến; `on_message` của `FocusGained` chạy sau (ở `finish`), nên bộ nhận của lần nhấn đọc trạng thái chia sẻ cũ; quy tắc "settle trước khi giao" của r5 chỉ áp cho phím | Cổng giao duy nhất (mục trên): định tuyến không gọi bộ nhận; mỗi lần giao settle từng chuyển trạng thái (mỗi cái rồi `on_message`), tính lại đích, rồi gọi bộ nhận; bảng T1, T5, T7 | `every_input_reaches_its_canvas_only_after_the_focus_chain_it_caused_has_run` (13 loại sự kiện), `a_pointer_press_reaches_its_receiver_after_on_message_of_the_focus_gained_it_caused`, mô hình (nhật ký gọi chung, bước nút phụ/cuộn) |
| r6 | `rebuild` gọi bộ nhận với `Resized` trước `paint_tree` và `draw`, trái tài liệu "báo sau khi vẽ" | Chọn "sau khi vẽ, trước khung kế": `PendingSizes` chỉ đặt sau `draw`, giao ở settle cuối `redraw`; bảng T4 | `resized_is_delivered_after_the_frame_is_painted_and_drawn` (`Paint → Draw → Resized`) |
| r7 (nên sửa) | `paint` công khai trên runtime chưa `reconcile`: `runtime.life` trả `None`, bỏ qua bộ nhớ đệm, painter chạy mỗi lần vẽ, trái "painter KHÔNG được gọi mỗi khung" | Tiền điều kiện ghi rõ: `paint` cần runtime đã `reconcile` cây; thiếu đời thì trả `PaintError::NotReconciled(id)` (không panic, painter không chạy); `UiApp` luôn `reconcile` trước `paint` nên không chạm tới | `paint_on_an_unreconciled_runtime_is_an_error_and_never_calls_the_painter` |
| r7 (nhỏ) | Rustdoc `paint` chỉ nêu `PaintError::Clip` cho vùng clip không hữu hạn | Phần Lỗi của `paint` nêu thêm clip lồng của danh sách painter vượt độ sâu, và `NotReconciled` | (tài liệu) |
| r7 (nhỏ) | Ghi chú nói `ElementKind::Canvas` là "biến thể mới ở cuối" nhưng trong enum nó đứng trước `TabBar` | Sửa mô tả: đặt giữa `ScrollView` và `TabBar` (`components.rs` đã đúng, chỉ ghi chú sai) | (tài liệu) |
| r1–r3 (lớp lỗi) | Trạng thái theo id sống qua biến cố đặt lại | Thiết kế lại: mọi trạng thái canvas trong `CanvasLife`, theo đời, một `retire` | `random_sequences_match_the_lifecycle_model` (2.400 chuỗi), đột biến ở mục "Đột biến" |

Thay đổi hành vi nhỏ đi kèm: canvas **chỉ có `cursor`** (không bộ nhận) trước đây đếm nhấp, nay không (như nhãn chỉ có
`cursor_icon`: nhấn vào nó cắt chuỗi nhấp). Thông điệp chốt khung giữ thứ tự cũ: `Resized` (của canvas mới) rồi chuyển trạng
thái (của canvas cũ); test L4 kiểm theo từng bộ nhận, không theo thứ tự giữa hai bộ nhận.
- Sau Codex canvas-r3 (thiết kế lại): `tests/canvas_model.rs` (mô hình ngẫu nhiên + 4 test tất định, khoảng 17–22 s ở home1
  bản debug), 3 test đơn vị mới ở `src/widgets/canvas.rs` (nay 16), 1 ở `src/app.rs`. Cả 5 test của `tests/canvas_model.rs`
  **đỏ trên mã trước thiết kế lại** (`git archive HEAD` + tệp test mới, ở home1): chuỗi nhấp (hẹn giờ còn chờ), IME trước
  `FocusGained`, lỗi `Paint` cũ, ping-pong, mô hình ngẫu nhiên (bước khung lỗi `Reconcile`: mã cũ để lỗi `Paint` của cây dự
  phòng đè lỗi dựng khung; đây là thay đổi ngữ nghĩa có chủ ý, hàng `last_error` của ma trận).

### Đột biến (r3, r4, r5 và r6, ở home1)

Mỗi đột biến áp lên bản sao mã đã sửa, chạy `cargo test -p macon-ui --locked --no-fail-fast --lib --test canvas_model --test
canvas`. Script tạm (`.mutants/`), không commit. Mọi đột biến đều đỏ ít nhất một test. (Ở lượt chạy này test đơn vị
`a_good_paint_clears_...` đỏ ở **mọi** đột biến vì chính test so `NaN` bằng `assert_eq!`; đã sửa test, bảng dưới bỏ nó ra.)
r4: m10–m12 chạy cùng lệnh trên bản đã sửa r4 (patch tạm `.mut/`, không commit); m10, m11 đỏ, m12 là đột biến tương đương
(xem hàng của nó). r5: m13, m14 chạy cùng lệnh trên bản sao mã đã sửa r5 (script tạm ngoài repo, không commit); cả hai đỏ.
r6: m15, m16 áp tạm lên cây làm việc (khôi phục từ bản sao ngay sau đó, không commit), chạy `cargo test -p macon-ui --locked
[--no-fail-fast] --test canvas_gate --test canvas_model` ở home1; cả hai đỏ.

| Đột biến | Test đỏ |
|---|---|
| m1 `retire` không huỷ chuỗi nhấp (yêu cầu r3) | `random_sequences_...`, `a_canvas_reset_by_an_ancestor_kind_change_starts_a_new_click_chain`, `retire_ends_every_state_...` |
| m1b như m1 và chuỗi so theo id | m1 + `a_click_chain_counts_on_the_same_life_only` |
| m2 giao IME trước `FocusGained` (bỏ đồng bộ trong `post`, đầu `handle`, và cổng) (yêu cầu r3) | `random_sequences_...`, `ime_sent_before_...`, `a_focus_ping_pong_...` |
| m2a chỉ bỏ cổng `ready_for_keys` | `a_focus_ping_pong_...` |
| m2b chỉ bỏ đồng bộ | `random_sequences_...`, `ime_sent_before_...`, `a_focus_ping_pong_...` |
| m3 không xoá lỗi `Paint` cũ (yêu cầu r3) | `random_sequences_...`, `a_good_frame_clears_...` |
| m4 không tăng thế hệ khi đặt lại giữ id (yêu cầu r3) | `random_sequences_...`, `a_canvas_reset_by_an_ancestor_kind_change_loses_its_state_through_its_old_receiver`, `..._starts_a_new_click_chain` |
| m5 thông báo mất trạng thái tìm bộ nhận ở chỉ mục mới | `random_sequences_...`, 4 test L3–L5 của `tests/canvas.rs` và `tests/canvas_model.rs` |
| m6 `retire` không chuyển focus/hover/capture đã báo thành thông báo | chỉ `retire_ends_every_state_...` (đơn vị) |
| m7 `retire` không quên lệnh vẽ/cỡ/IME | chỉ `retire_ends_every_state_...` (đơn vị) |
| m8 tìm bộ nhận bỏ qua thế hệ | `random_sequences_...`, `a_canvas_reset_..._loses_its_state_through_its_old_receiver`, `..._starts_a_new_click_chain` |
| m9 chuỗi nhấp so theo id | chỉ `a_click_chain_counts_on_the_same_life_only` (đơn vị) |
| m10 ghi `Seen::focus` trước khi giao `FocusGained` (hành vi trước r4) (yêu cầu r4) | `random_sequences_...`, `a_receiver_attached_to_a_focused_canvas_...` |
| m11 ghi cỡ đã báo dù canvas không có bộ nhận (hành vi trước r4) (yêu cầu r4) | `random_sequences_...`, `a_receiver_attached_to_a_focused_canvas_...`, `reattaching_a_receiver_...` |
| m13 giao trước khi settle: sau `on_key` lấy `lead` rồi chọn đích phím ngay, `lead` chạy `on_message` sau (hành vi trước r5) (yêu cầu r5) | `random_sequences_...`, `the_order_table_...`, `a_key_goes_to_the_canvas_that_focus_gained_moved_focus_to` |
| m14 đồng bộ theo lô: `on_message` cả lô rồi mới `canvas_transitions` (hành vi trước r5) (yêu cầu r5) | `random_sequences_...`, `the_order_table_...`, `each_message_of_a_batch_reports_its_own_focus_change` |
| m15 giao thẳng ở đường chuột: `press` gọi bộ nhận của chủ capture lúc định tuyến (không qua cổng) (yêu cầu r6) | `every_input_reaches_...` (các hàng con trỏ), `a_pointer_press_reaches_its_receiver_...`, `random_sequences_...` và `a_canvas_reset_by_an_ancestor_kind_change_starts_a_new_click_chain` (bất biến xen kẽ: "bộ nhận được gọi trước khi on_message của sự kiện trước chạy") |
| m16 `Resized` giao trước khi vẽ (settle ngay sau `rebuild`, trước `paint`) (yêu cầu r6) | `resized_is_delivered_after_the_frame_is_painted_and_drawn` |
| m12 ghi `Seen::hover`/`Seen::capture` dù đời không có bộ nhận | **không test nào đỏ, đúng dự kiến**: nhận hover/capture không phát gì, và thông báo mất luôn tìm bộ nhận lúc mất, nên ghi hay không khi chưa có bộ nhận không quan sát được (đột biến tương đương); bộ lọc giữ để một quy tắc áp cho mọi trường của `Seen` |

Bị che ở mức tích hợp (có chủ ý, phòng thủ hai lớp; chỉ test đơn vị bắt): m6 bị che vì `canvas_transitions` còn so `Seen` theo
đời nên vẫn phát mất trạng thái cho đời cũ; m7 bị che vì mục vẽ/cỡ/IME kiểm thế hệ khi đọc; m9 bị che vì `retire` đã huỷ chuỗi
khi đặt lại. m2a chỉ ping-pong bắt được: khi đồng bộ đủ, cổng chỉ còn tác dụng lúc chạm giới hạn 8 tầng.

- `src/invalidation.rs`: 11 hàng canvas trong bảng (2 hàng `kind.canvas.key_capture` thêm khi ghép U6), `samples()` có canvas
  (9 biến thể sau khi gộp U-TABS: thêm `tab_bar`); hàng `state.focused` và `interaction.*` của U6 giữ nguyên.
- Chứng minh test sự kiện bắt được lỗi (đột biến `dispatch.rs` trên bản sao ở home1, `cargo test -p macon-ui --test canvas`):
  người dùng tự nhả cũng phát `CaptureLost` (đỏ 2: `pointer_events_...`, `keys_text_and_ime_...`); canvas bị gỡ không dùng
  bộ nhận của khung trước (đỏ `removing_a_focused_canvas_...`); phím/chữ chuyển tiếp tới canvas lại đi tới app (đỏ 2:
  `tab_reaches_...`, `keys_text_and_ime_...`); không quên vùng IME khi mất focus (đỏ `the_ime_area_...`).
- Golden: chỉ `tests/golden/canvas/grid_4x3.txt` (của WP này). Không audit tương phản trên nội dung canvas (đặc tả: app tự kiểm).

## Số đo (`cargo test -p macon-ui --release --test canvas -- --ignored --nocapture`)

Máy home1 (Xeon E5-2660 v4 2,0 GHz), **máy dùng chung đang tải** (load average khoảng 33 lúc đo), nên số chỉ mang tính tham khảo. p50 của 101 lần,
ba lượt chạy, canvas trả 12.000 primitive (6.000 rect + 6.000 chữ một ký tự), cửa sổ 1000×900:

| Mục | Lượt 1 | Lượt 2 | Lượt 3 |
|---|---|---|---|
| painter một mình (xây 12k primitive) | 684 µs | 703 µs | 838 µs |
| `paint()` cây rỗng (nền gốc) | 0,45 µs | 0,52 µs | 0,48 µs |
| `paint()` khung **trượt** (painter chạy) | 1,47 ms | 1,49 ms | 1,63 ms |
| — phần canvas thêm ngoài painter | 782 µs | 785 µs | 795 µs |
| `paint()` khung **trúng** (dùng lại bộ nhớ đệm) | 735 µs | 746 µs | 741 µs |

Đọc: phần canvas thêm vào `paint()` khoảng 0,74 đến 0,80 ms cho 12k primitive, gần như hoàn toàn là **một lần clone** danh sách (ở khung
trượt: clone để giữ trong bộ nhớ đệm; ở khung trúng: clone từ bộ nhớ đệm ra danh sách đầu ra). `ClipGroup::new` và việc chuyển vào `Painter` không đáng kể.
Khung đứng yên vì thế tốn khoảng 0,74 ms thay vì chạy lại painter (khoảng 0,7 ms cho painter giả này; painter thật của app nặng hơn). Bỏ clone
khi có `Arc<DisplayList>` (U-P1): đã làm ở ui#168, xem mục "Lệnh vẽ dùng chung `Arc`" ở cuối tệp; bảng trên là số **trước** đó.

Chưa đo: chi phí khi canvas nằm trong cây lớn; bộ nhớ của mục bộ nhớ đệm (một danh sách 12k primitive cho mỗi canvas, chưa tính vào ngân sách bộ nhớ dùng chung của ADR 0017 mục C).

## Gate

Chạy trên home1 (không cargo cục bộ), một chuỗi `&&`: `cargo fmt --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`,
`RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked`, `python3 tools/check_boundaries.py --root .`, `cargo test --workspace --locked`:
`REMOTE_EXIT=0`, mọi `test result` là `ok` (lib 230 test, `canvas` 26 test + 1 bench bị bỏ qua). `cargo fmt --all` chạy cục bộ.

Sau khi gộp U6 và ghép (cùng chuỗi lệnh, `cargo test ... -- --skip offscreen_`): commit gộp và cây đã ghép đều
`REMOTE_EXIT=0`, mọi `test result` là `ok` (lib 257 test; `canvas` 36 test + 1 bench bị bỏ qua).

Sau thiết kế lại canvas-r3 (cùng chuỗi lệnh, `cargo test ... -- --skip offscreen_`): `REMOTE_EXIT=0`, mọi `test result` là
`ok` (lib 263 test + 3 bị bỏ qua; `canvas` 48 test + 1 bench bị bỏ qua; `canvas_model` 5 test, khoảng 18 s). Clippy lần đầu
đỏ ở `tests/canvas_model.rs` (`needless_range_loop`, `wrong_self_convention`, `large_enum_variant`), đã sửa trong test.

Sau canvas-r6 (cùng chuỗi lệnh, `cargo test ... -- --skip offscreen_`): `REMOTE_EXIT=0`, mọi `test result` là `ok` (lib 271 test
+ 3 bị bỏ qua; `canvas` 48 test + 1 bench bị bỏ qua; `canvas_gate` 3 test; `canvas_model` 10 test, khoảng 17 s).

## Lệnh vẽ dùng chung `Arc` (ui#168)

Trước đây mỗi khung vẽ chép cả danh sách của painter một lần: khung trượt chép để cất, khung trúng chép ra. Nay bộ nhớ đệm và đầu ra
giữ cùng một `Arc<DisplayList>`: `ClipGroup` của canvas chứa đúng một `Primitive::Segment` trỏ tới nó, ở cả hai loại khung.

- **Khoá segment**: `UiRuntime::segment_key` (băm `WidgetId`, vai trò `Node`), ổn định qua các khung, mỗi canvas một khoá. Trùng
  khoá (cỡ 2^-64 mỗi cặp) không sai hình: engine tính khung đó là đổi toàn bộ, như khi không có segment. Segment mà painter tự phát nay
  nằm trong một mức riêng, nên khoá của app không đụng khoá của macon-ui hay của canvas khác.
- **Mã duyệt danh sách vẽ**: lệnh của painter sâu thêm một tầng. `testing::{audit_text_sizes, dump_display_list}` và `styles::audit_text_contrast` đi
  xuyên segment (`iter_flat`), nên kết quả và golden không đổi. App tự duyệt danh sách phải dùng `iter_flat` trên nội dung nhóm clip.
- **Độ sâu**: segment tính vào `MAX_SEGMENT_DEPTH` (64) của engine, không vào `MAX_CLIP_DEPTH` (16).
- Test: `the_painted_commands_are_never_copied` (đỏ trên mã cũ), `every_canvas_has_its_own_stable_segment_key`,
  `the_audits_and_the_dump_see_what_the_painter_drew` (`tests/canvas.rs`).

Chưa đo: thời gian khung sau khi đổi, và chi phí ghi damage theo segment của engine ở khung mà painter chạy.
