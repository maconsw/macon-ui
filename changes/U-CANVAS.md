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
- `ElementKind::Canvas { canvas }` (biến thể mới ở cuối; enum đã `#[non_exhaustive]`), tag `"canvas"`.
- `examples/canvas_grid.rs`: lưới 80×24 giả, con trỏ nhấp nháy bằng `paint_key`, `KeyCapture::ALL`, **tên** mỗi `CanvasEvent` in ra
  `stderr` (không in nội dung chữ của người dùng).

## Hợp đồng painter (ADR 0017 QĐ-6.1, H2): painter KHÔNG được gọi mỗi khung

Rustdoc `widgets::canvas` ghi đủ bảng K1–K8, câu "painter không được gọi mỗi khung" và mẫu nhấp nháy con trỏ. Cài đặt:
mỗi canvas giữ **một** mục theo `WidgetId` gồm khoá `(paint_key, rect, scale_factor, theme, focused, hovered, pressed,
window_focused)` và lệnh vẽ của lần painter chạy gần nhất. Khung sau cùng khoá thì dùng lại, không gọi painter.

| Hàng | Điều kiện | Cài đặt |
|---|---|---|
| K1 | canvas mới, hoặc reset (đổi loại tại cùng id, hoặc có tổ tiên đổi loại) | `UiRuntime::reconcile` bỏ lệnh vẽ của id bị gỡ hoặc đặt lại; `rebuild` quên cả cỡ đã báo (nhận lại `Resized`); `paint` bỏ mục của id không còn là canvas trong layout |
| K2 | `paint_key` khác | khoá |
| K3 | `rect` khác | khoá |
| K4 | `scale_factor` khác | khoá |
| K5 | theme khác | khoá |
| K6 | thế hệ chữ khác | **chưa có nguồn**: engine ghim (`1f6d193`, nay `ca8b31a` sau U6) chưa có `Context::text_generation`; thêm vào khoá khi engine có |
| K7 | `focused`/`hovered`/`pressed` đổi | khoá |
| K8 | đường toàn bộ | bộ nhớ đệm chỉ là tối ưu; test so kết quả với runtime mới (không có bộ nhớ đệm) |

Không kích hoạt (có test): painter/`Callback` mới với cùng `paint_key`, `request_redraw`, `view` dựng lại, thời gian trôi.

### Nơi giữ bộ nhớ đệm, và vì sao đụng `runtime.rs`

Bộ nhớ đệm phải sống qua các lần `view` (mỗi `view` tạo `Element` và closure mới) và `paint` chỉ nhận `&UiRuntime`. ADR
0017 mục 7.2 buộc U-CANVAS giữ cache này ngay từ bản đầu (khi `UiApp` còn paint toàn cây). Chỗ gọn nhất không đổi chữ ký
công khai nào là **một trường `pub(crate)`** trong `UiRuntime`: `canvas: CanvasStore` (`Mutex<HashMap<WidgetId, Slot>>`, lệnh vẽ trong `Arc<DisplayList>`)
và accessor `pub(crate) canvas_store()`. Đây là chỗ **duy nhất** WP đụng `runtime.rs` (7 dòng, chỉ thêm). Bản đầu không đụng
`app.rs`/`dispatch.rs`/`keyboard.rs`; phần ghép U6 sửa `app.rs` và `dispatch.rs` (mục "Điểm ghép với U6"), vẫn không đụng
`keyboard.rs`. Chi tiết:

- Mỗi bản runtime **sở hữu** bảng của nó (vòng đời L6): `Clone` sao chép bảng, còn lệnh vẽ nằm trong `Arc<DisplayList>` bất
  biến nên clone (mỗi lần `rebuild` làm giao dịch) không sao chép hàng nghìn primitive. Bản đầu dùng chung cả bảng qua
  `Arc<Mutex<..>>` với lý do "mục chỉ khớp khi khoá khớp"; Codex canvas-r2 chỉ ra lý do đó sai: khoá không gồm painter, nên bản
  clone đặt lại canvas (cha đổi loại) rồi vẽ bằng painter khác cùng khoá thì bản gốc lấy lệnh vẽ của bản clone.
- Khoá của `Mutex` không giữ khi gọi painter (mã của app); `PoisonError` được bỏ qua (dữ liệu thuần).
- Sau mỗi `paint`, mục của id không còn là canvas trong layout bị bỏ (K1, và không rò bộ nhớ khi canvas biến mất).
  Canvas bị clip hết khỏi khung vẫn giữ mục (nó vẫn có trong layout).
- Bản gốc của painter được **chuyển** (không clone) vào `ClipGroup`; một bản clone được giữ trong bộ nhớ đệm mỗi khi painter
  chạy, và khung trúng clone bản đó vào danh sách đầu ra. Bỏ clone khi có `Arc<DisplayList>` (U-P1).

## Vòng đời canvas (viết sau Codex canvas-r2, trước khi sửa)

Hai vòng Codex (r1, r2) cùng chỉ ra **một lớp lỗi**: trạng thái theo id của canvas (bộ nhớ đệm lệnh vẽ, cỡ đã báo, vùng IME đã
muốn báo, focus/hover/capture "đã báo") sống sót qua một biến cố làm canvas **không còn là canvas cũ**, dù id giữ nguyên. Bảng
dưới liệt kê mọi biến cố của vòng đời và bất biến cho từng phần trạng thái; mỗi hàng có test.

Trạng thái: **cache** = lệnh vẽ và khoá (`CanvasStore`, `Slot::cached`); **cỡ** = `Slot::last_size` (`Resized`); **IME** =
`Slot::last_ime`; **đã báo** = `CanvasSeen` (focus/hover/capture đã báo cho bộ nhận) trong `InputState`; **bộ nhận** = closure
`on_event` của khung nào nhận sự kiện.

| # | Biến cố | Bất biến | Test |
|---|---|---|---|
| L1 | **Tạo**: id lần đầu là canvas (hoặc xuất hiện lại sau L3/L5) | Không có mục nào: painter chạy, `Resized` phát lần đầu, không chuyển trạng thái nào | `resized_is_sent_at_the_first_frame_and_once_per_change`, `k1_canvas_that_reappears_after_being_removed_runs_the_painter_again` |
| L2 | **Giữ qua khung**: cùng id, cùng loại, không tổ tiên nào đổi loại | Cache dùng lại khi khoá khớp; `Resized` chỉ khi cỡ/scale đổi; focus/hover/capture giữ, không báo lại | `unchanged_inputs_never_call_the_painter_again_and_reuse_the_same_output`, `t_c1_idle_frames_do_not_call_the_painter`, `a_focus_set_by_the_app_reaches_the_canvas_exactly_once` |
| L3 | **Đổi loại tại cùng id** (canvas thành widget khác) | Cache, cỡ, IME bị bỏ (`reconcile`: `drop_cached`; `rebuild`: `forget`; `paint`: `retain`); focus/capture/hover bị huỷ; `CaptureLost`/`PointerLeft`/`FocusLost` tới **bộ nhận của khung trước** | `k1_canvas_reset_by_a_kind_change_at_the_same_id_runs_the_painter_again`, `a_canvas_replaced_at_the_same_id_loses_its_state_through_its_old_receiver` |
| L4 | **Tổ tiên đổi loại** (canvas giữ id và loại) | Như L3 cho canvas cũ, dù chỉ mục mới có canvas cùng id: mất trạng thái báo cho bộ nhận **khung trước**, không cho bộ nhận mới, kể cả khi con trỏ vẫn nằm trên canvas (canvas mới được hover lặng lẽ). Canvas mới là L1: painter chạy, `Resized` lại, không kế thừa focus/capture | `k1_canvas_under_an_ancestor_that_changes_kind_runs_the_painter_again`, `a_canvas_reset_by_an_ancestor_kind_change_hears_its_size_again`, `a_canvas_reset_by_an_ancestor_kind_change_loses_its_state_through_its_old_receiver` |
| L5 | **Gỡ khỏi cây** | Như L3; mục bị bỏ hẳn (không rò) | `removing_a_focused_canvas_that_holds_the_capture_tells_it_what_it_lost`, `retain_drops_entries_of_vanished_canvases` |
| L6 | **Clone runtime** (`UiRuntime: Clone`; `rebuild` dùng bản clone làm giao dịch) | Mỗi bản runtime **sở hữu** bộ nhớ canvas của nó: ghi ở bản này (bỏ cache khi reconcile, lệnh vẽ mới, cỡ, IME) không bao giờ thấy ở bản kia. `rebuild` lỗi bỏ bản clone nên bản đã chốt không bị đụng | `a_cloned_runtime_keeps_its_own_canvas_cache` (A → B → A, so nội dung), `a_cloned_store_does_not_share_writes` (đơn vị) |
| L7 | **Đổi chủ focus trong một sự kiện** (`UiCx::focus` trong `on_key`/`on_message`, Tab, nhấp) | Chuyển trạng thái (`FocusLost`, `FocusGained`) tới bộ nhận **trước** mọi input giao cho chủ mới trong cùng sự kiện | `a_canvas_focused_by_on_key_hears_focus_gained_before_the_key`, `tab_reaches_a_canvas_that_holds_every_key_and_the_escape_chord_leaves_it` |
| L8 | **Vùng IME đổi chủ**: canvas mất focus, hoặc canvas đang focus bỏ `ime_cursor_area` | IME (vùng canvas đã muốn báo) bị quên; lần canvas khai báo lại được xét với vùng host đang giữ lúc đó | `the_ime_area_is_absolute_while_focused_and_reported_only_when_it_changes`, `a_canvas_that_drops_its_ime_area_claims_it_again_after_the_app_moved_it` |

Ngoài vòng đời (cùng vòng r2): canvas có bộ nhận là widget **tương tác** (đếm nhấp, `interactive_ids`, `audit_targets`) dù
`focusable(false)`; canvas chỉ có `cursor` thì không (như nhãn chỉ có `cursor_icon`). Test:
`a_canvas_with_a_receiver_is_an_interactive_target_and_a_cursor_only_canvas_is_not`.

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
2. **K6 chưa cài** (xem bảng): chưa có `text_generation` ở engine ghim.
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
`CanvasStore::{resized, ime_changed, ime_forget}`, `ime_area_absolute`) nay đều được `dispatch` gọi; mọi
`#[allow(dead_code)]` của chúng đã gỡ. Quy tắc giao sự kiện ghi ở `//!` của `dispatch` (mục "Canvas") và của
`widgets::canvas` (mục "Sự kiện"). Canvas có `Behavior::Canvas` riêng trong chỉ mục input (một nhánh `match`, theo quy tắc
điểm nối). Thông điệp canvas đi qua `Ui::on_message`; phần của canvas **không** tới `Ui::on_platform_event`.

| # | Điểm ghép (bản đầu) | Trạng thái | Cách làm | Test (`tests/canvas.rs` trừ khi ghi khác) |
|---|---|---|---|---|
| 1 | Hit-test, `translate`, `PointerLeft`, `FocusGained`/`FocusLost` | **đã ghép** | Canvas có bộ nhận (hoặc `cursor` khác mặc định) là đích con trỏ. `PointerMoved` tới chủ capture nếu là canvas, không thì canvas đang hover. Chuyển trạng thái do `canvas_transitions` phát: so focus/hover/chủ capture với lần báo trước (`InputState`), nên mỗi lần đổi một sự kiện dù đổi ở đâu (nhấp, Tab, `UiCx::focus`, chốt khung) | `pointer_events_are_local_and_follow_the_capture_outside_the_canvas`, `a_focus_set_by_the_app_reaches_the_canvas_exactly_once` |
| 2 | Chuỗi focus, `Canvas::key_capture`, Tab tới canvas có `KeyCapture::ALL` | **đã ghép** | `Element::is_focusable`: mặc định của canvas là `Canvas::is_focusable`. Phím giữ = hợp `Canvas::key_capture` và `Element::key_capture`. Phím/chữ/IME mà dispatch chuyển tiếp tới canvas được `deliver_to_canvas` giao cho bộ nhận thay vì cho app | `tab_reaches_a_canvas_that_holds_every_key_and_the_escape_chord_leaves_it`, `without_key_capture_tab_leaves_the_canvas` |
| 3 | Pointer capture khi kéo, `window_focus_events` khi `FocusChanged`, `CaptureLost` khi canvas bị gỡ | **đã ghép** | Capture của U6 (nút chính); lần nhả ngoài canvas vẫn tới canvas, toạ độ cục bộ âm. `FocusChanged`: `canvas_window_focus` (`CaptureLost` rồi `WindowFocus`). Canvas bị gỡ/đổi loại khi đang giữ capture/focus/hover nhận `CaptureLost`/`PointerLeft`/`FocusLost` qua bộ nhận của **khung trước**. Người dùng tự nhả không phải `CaptureLost` | `losing_window_focus_while_dragging_sends_capture_lost_then_window_focus`, `removing_a_focused_canvas_that_holds_the_capture_tells_it_what_it_lost` |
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
- **Thông điệp của chuyển trạng thái do chính `on_message` gây ra** (ví dụ app gọi `UiCx::focus` khi nhận `FocusLost`) được
  báo ở sự kiện kế tiếp (thường là khung mà `apply_focus` đã xin), không lặp trong cùng sự kiện: chặn vòng vô hạn khi app
  đổi focus qua lại.

Còn chờ (không làm được trong phạm vi ghép U6):

- **K6** (thế hệ chữ): chờ engine có `Context::text_generation` (rev `ca8b31a` chưa có).
- **K9** (`window_focused` trong khoá): chờ PM sửa ADR 0017 (lệch 1).
- **`painter_calls` trong `UiFrameStats`**: chờ có `UiFrameStats` (lệch 4).
- **U-R3**: setter state phải đánh dấu `PAINT` cho canvas khi `focused`/`hovered`/`pressed`/`window_focused` đổi (ghi ở
  rustdoc `invalidation`); hiện `UiApp` vẽ lại cả cây nên đúng.
- **`E-TEXTSRC`** (việc engine của U6): `TextInput` không có nguồn nên chữ IME tới canvas theo cùng phép đoán của U6.
- **Canvas trong `ScrollView`**: cuộn tới canvas có bộ nhận dưới con trỏ, chưa xét chuyện chuyển cuộn lên `ScrollView` cha (U7).
- **Kiểm tay** `examples/canvas_grid.rs` trên cửa sổ thật (gõ phím, IME thật trên Windows): **chưa làm** (quy tắc dự án:
  không chạy cargo trên máy dev; home1 không có màn hình).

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

### Phát hiện Codex r1, r2 → bất biến → test

| Vòng | Phát hiện | Bất biến (vòng đời ở mục "Vòng đời canvas") | Test |
|---|---|---|---|
| r1 | Canvas dưới tổ tiên đổi loại dùng lệnh vẽ cũ | L4: canvas đặt lại không dùng lại cache | `k1_canvas_under_an_ancestor_that_changes_kind_runs_the_painter_again` |
| r1 | Canvas đặt lại vì tổ tiên không nhận lại `Resized` | L4: canvas đặt lại là canvas mới (L1), cỡ đã báo bị quên | `a_canvas_reset_by_an_ancestor_kind_change_hears_its_size_again` |
| r1 | Lần nhấn bắt lại cùng canvas mất `CaptureLost` | Mỗi lần mất capture không do người dùng nhả phát đúng một `CaptureLost`, trước lần kéo mới | `a_new_press_that_recaptures_the_same_canvas_reports_the_lost_drag_first` |
| r1 | `scale_factor` `NaN` tạo vòng khung | Tỉ lệ không hữu hạn hoặc không dương bị bỏ ở biên `UiApp`; so cỡ theo bit | `a_non_finite_or_non_positive_scale_factor_is_ignored_and_does_not_loop`, `resized_compares_bits_so_a_nan_is_reported_once` |
| r1 | Hai bộ nhớ vùng IME làm host giữ sai vùng (A, B, A) | Vùng cuối cùng thực sự gửi host là một trạng thái chung app/canvas | `the_ime_area_the_host_really_holds_is_one_state_shared_by_the_app_and_the_canvas` |
| r1 | Tài liệu `Key`/`Text` lệch quy tắc phím vật lý | Lần nhả đi theo đích lần nhấn | `a_key_release_follows_its_press_to_the_canvas_after_the_focus_moved` |
| r2 (chặn) | Clone runtime chia sẻ bảng canvas: A lấy lệnh vẽ của B | L6: mỗi bản runtime sở hữu bảng của nó (`Clone` sao chép bảng, lệnh vẽ trong `Arc` bất biến) | `a_cloned_runtime_keeps_its_own_canvas_cache`, `a_cloned_store_does_not_share_writes` |
| r2 | Tổ tiên đổi loại: `CaptureLost`/`FocusLost` tới bộ nhận mới, mất `PointerLeft` khi con trỏ còn trên canvas | L3–L5: id bị gỡ hoặc đặt lại (`ReconcileReport::removed`/`reset`, truyền vào `canvas_transitions` qua `Committed`) mất trạng thái qua bộ nhận khung trước, dù khung mới có canvas cùng id | `a_canvas_reset_by_an_ancestor_kind_change_loses_its_state_through_its_old_receiver`, `a_canvas_replaced_at_the_same_id_loses_its_state_through_its_old_receiver` |
| r2 | Canvas bỏ `ime_cursor_area` một khung rồi khai báo lại A: host giữ B | L8: canvas đang focus bỏ vùng thì vùng nó đã muốn báo bị quên | `a_canvas_that_drops_its_ime_area_claims_it_again_after_the_app_moved_it` |
| r2 | `on_key` focus canvas rồi `Continue`: `Key` tới trước `FocusGained` | L7: chuyển trạng thái phát trước input của chủ mới trong cùng sự kiện | `a_canvas_focused_by_on_key_hears_focus_gained_before_the_key` |
| r2 | Canvas có bộ nhận, `focusable(false)` đếm nhấp nhưng không trong `interactive_ids` | Canvas có bộ nhận là tương tác (đếm nhấp ⇔ `interactive`); canvas chỉ có `cursor` thì không | `a_canvas_with_a_receiver_is_an_interactive_target_and_a_cursor_only_canvas_is_not` |
| r2 (nhỏ) | Ví dụ nói painter chỉ chạy lại khi `paint_key` đổi; `list_or_empty` nói lỗi vẽ không chạm tới | Tài liệu theo mã: bảng khoá đầy đủ; lỗi clip của canvas tới được qua API công khai | (tài liệu; lỗi clip: `clip_groups_inside_the_painter_result_are_kept_and_too_deep_ones_are_an_error`) |
| r2 (nhỏ) | Ví dụ in nguyên văn `Text`/`ImePreedit` | Ví dụ chỉ in tên sự kiện | (ví dụ, không có test) |

Thay đổi hành vi nhỏ đi kèm: canvas **chỉ có `cursor`** (không bộ nhận) trước đây đếm nhấp, nay không (như nhãn chỉ có
`cursor_icon`: nhấn vào nó cắt chuỗi nhấp). Thông điệp chốt khung giữ thứ tự cũ: `Resized` (của canvas mới) rồi chuyển trạng
thái (của canvas cũ); test L4 kiểm theo từng bộ nhận, không theo thứ tự giữa hai bộ nhận.
- `src/invalidation.rs`: 11 hàng canvas trong bảng (2 hàng `kind.canvas.key_capture` thêm khi ghép U6), `samples()` có canvas
  (8 biến thể); hàng `state.focused` và `interaction.*` của U6 giữ nguyên.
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
khi có `Arc<DisplayList>` (U-P1).

Chưa đo: chi phí khi canvas nằm trong cây lớn; bộ nhớ của mục bộ nhớ đệm (một danh sách 12k primitive cho mỗi canvas, chưa tính vào ngân sách bộ nhớ dùng chung của ADR 0017 mục C).

## Gate

Chạy trên home1 (không cargo cục bộ), một chuỗi `&&`: `cargo fmt --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`,
`RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked`, `python3 tools/check_boundaries.py --root .`, `cargo test --workspace --locked`:
`REMOTE_EXIT=0`, mọi `test result` là `ok` (lib 230 test, `canvas` 26 test + 1 bench bị bỏ qua). `cargo fmt --all` chạy cục bộ.

Sau khi gộp U6 và ghép (cùng chuỗi lệnh, `cargo test ... -- --skip offscreen_`): commit gộp và cây đã ghép đều
`REMOTE_EXIT=0`, mọi `test result` là `ok` (lib 257 test; `canvas` 36 test + 1 bench bị bỏ qua).
