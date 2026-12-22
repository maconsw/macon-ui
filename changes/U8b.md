# U8b: widget `TextInput`

Ô nhập văn bản **một dòng**, có điều khiển (controlled), dựng trên lõi `text_edit` của U8a (`TextEditState`,
`EditCommand`, `command_for_key`: dùng lại, không viết lại). Chỉ **cộng thêm** API công khai (mọi mục `Experimental:`).
Không đổi `Cargo.toml`/`Cargo.lock`/`deny.toml`/`.github`.

## Thêm mới

- Module `macon_ui::widgets::text_input`:
  - `TextInput<Msg>`: `new(value, on_change)`, `placeholder`, `on_submit`, `on_cancel`, `max_len(graphemes)`, `value()`.
  - `Element::text_input(TextInput)` (rộng `Fill`, cao `controls.control_height`, focus được, con trỏ chuột `Text`).
  - Trait `CaretMetrics { caret_positions }` (r4: **một** hàm, trả hoành độ con trỏ tại mọi ranh giới cho trước trong
    một lời gọi; thay `caret_x`/`hit_test`/`selection_rects` của r1–r3) và `MeasureCaret<M: TextMeasure>` (đo theo đoạn:
    tiền tố chỉ trong một đoạn ≤ 32 grapheme kết thúc sau khoảng trắng, cộng dồn bề rộng các đoạn).
- `ElementKind::TextInput(TextInput<Msg>)` (tag `"text_input"`).
- `WidgetState`: `edit: Option<TextEditState>`, `text_scroll_x: f32` (struct đã `#[non_exhaustive]`).
- `UiHost::caret_metrics(&mut self) -> Option<&mut dyn CaretMetrics>` (mặc định `None`).
- `FakeHost::set_caret_metrics`, `HarnessBuilder::caret_metrics`, `Harness::send_before_redraw` (r3: đưa một sự kiện mà
  không phát `RedrawRequested` sau đó, mô phỏng sự kiện tới trước khung).
- `examples/form.rs` (chỉ build, không chạy cửa sổ ở WP này).

## Hành vi

- **Có điều khiển.** App giữ chuỗi; widget giữ con trỏ, vùng chọn, preedit, độ lệch cuộn ngang trong `WidgetState` theo
  `WidgetId`. Mỗi lần `view` được dựng lại, `value` được đồng bộ bằng `TextEditState::set_text` (trùng thì không làm gì;
  khác thì thay chuỗi, kẹp con trỏ/điểm neo về ranh giới grapheme, giữ preedit).
- **`on_change` chỉ khi chuỗi đã chốt đổi** (gõ, IME chốt, xoá). Preedit, di chuyển, chọn, app tự đặt giá trị: không phát.
  App trả lại đúng giá trị nhận được không tạo vòng lặp; app từ chối (giữ giá trị cũ) thì khung sau hiện lại giá trị
  của app.
- **Một cổng giao.** Phím nhấn/lặp, `TextInput` (đi kèm phím hay độc lập), `ImePreedit`, `ImeDisabled`, nhấn nút chính và
  kéo khi giữ capture đều đi qua định tuyến chung của `dispatch` rồi `UiApp::deliver_input` (như canvas, cùng vị từ phạm
  vi modal); không tới `Ui::on_platform_event`. Chữ chỉ vào qua `TextInput`: `Key::text` không bao giờ được chèn, nên
  `Key { text: Some(t) }` + `TextInput(t)` chèn đúng một lần.
- Phím: `command_for_key` của U8a; Enter (không Ctrl/Alt/Logo, không lặp) → `on_submit`; Esc → `on_cancel`. Ô chỉ giữ
  Enter/Esc khi có thông điệp tương ứng, nên Esc ở ô không có `on_cancel` trong modal đóng modal (`on_dismiss`). Mũi tên,
  Home/End luôn thuộc ô khi focus; Tab vẫn chuyển focus.
- Chuột: nhấn đặt con trỏ tại grapheme gần nhất (Shift: mở rộng vùng chọn), kéo khi giữ nút thì chọn, nhả không đổi
  gì. Kéo chỉ chọn khi **chính lần nhấn đang giữ** đã đặt được con trỏ (r5: `InputState::text_drag`, chỉ `respond` bật;
  lần nhấn bị bỏ vì không có khung đã chốt thì lần rê sau đó cũng bị bỏ, kể cả khi vẽ đã phục hồi trước khi nhả). Hit-test chỉ đọc **khung đã vẽ đã chốt** (`TextFrame`, xem dưới), không đọc chuỗi của state, không đo chữ: tìm
  nhị phân (O(log n)) trên **tập đích** của khung (`TextFrame::targets`), **một** bước từ hoành độ ra byte của chuỗi đã
  chốt **lúc vẽ** (r7: không chọn ranh giới của chữ đã vẽ rồi mới quy đổi); quy tắc duy nhất `nearest`: cách đều hai
  điểm: điểm trước; nhiều điểm cùng hoành độ (grapheme rộng 0): điểm **đầu** của dãy. Không có preedit, tập đích là
  bảng vị trí con trỏ của chữ đã vẽ. Có preedit, tập đích (định nghĩa duy nhất `hit_targets`) là: ranh giới grapheme của
  chuỗi đã chốt trước vùng bị preedit thay mà hoành độ **nhỏ hơn hẳn** đầu gạch chân, hai đầu vùng bị thay ở hai đầu
  gạch chân, và ranh giới sau vùng bị thay mà hoành độ (của byte tương ứng trên chữ đã vẽ) **lớn hơn hẳn** cuối gạch
  chân. Gạch chân là dãy grapheme nhỏ nhất phủ preedit (`CaretStops::x_in`), nên có thể phủ cả grapheme đã chốt mà
  preedit ghép vào; nhấn trên gạch chân luôn cho đầu hay cuối vùng IME đang thay, đầu nào gần điểm nhấn hơn trên màn
  hình (cách đều: đầu). Rồi qua **từng lần sửa** chuỗi đã chốt ghi lại từ sau lần vẽ (`Splice` {đầu, cuối trước, cuối sau}, suy từ lệnh sửa và
  được kiểm lại trên hai chuỗi; state có thể đã đổi mà chưa vẽ lại: sự kiện chuột tới trước `RedrawRequested`), rồi kẹp
  lùi về ranh giới grapheme của chuỗi hiện tại (không lùi vào chữ vừa chèn ở lần sửa cuối). Không có quy tắc đoán theo
  tiền tố/hậu tố chung. Lần sửa không khớp vùng suy từ lệnh, quá 4.096 lần sửa, hay độ dài suy ra không khớp
  chuỗi hiện tại (chuỗi đổi qua đường không ghi lần sửa): nhấn/kéo trên ô đó bị **bỏ** tới khung kế (không đoán). Ví dụ đã vẽ
  `ab`, state `abx` (chèn cuối): nhấn bên phải chữ đang thấy cho 2, không phải 3; `aaaa`, con trỏ 2, preedit `a` (đã vẽ
  `aaaaa`): nhấn ngay sau preedit cho 2. Giá trị do app đổi chỉ vào state ở khung kế (`view` chạy lười ở
  `RedrawRequested`), cùng lúc với khung đã vẽ mới.
- **Khung đã vẽ** (`TextFrame`, nội bộ, bất biến, trường riêng): dựng một lần cho mọi ô ngay trước mỗi lần vẽ và
  **chỉ được chốt cùng kết quả vẽ thành công** (vẽ lỗi: không chốt khung nào, khung cũ cũng bị bỏ). Giữ: chữ đã vẽ (chuỗi
  có preedit, hoặc chữ gợi ý), tập đích của hit-test khi có preedit (r7, thay cho cấu trúc preedit), độ dài chuỗi
  đã chốt, bảng vị trí con trỏ (`CaretStops`: ranh giới grapheme và hoành độ, hữu hạn, ≥ 0, không giảm; chung `Arc` giữa
  các khung khi chữ, kiểu chữ, thế hệ font không đổi), gốc chữ đã trừ độ lệch cuộn, độ lệch cuộn, vùng chọn, gạch chân
  preedit, hộp con trỏ, vùng thấy được. Vẽ, hit-test, kéo chọn, vùng IME và hộp chọn cùng đọc khung này; bảng được đo bằng
  **một** lời gọi `CaretMetrics::caret_positions` mỗi lần chữ đã vẽ đổi (không theo khung, không theo số ô).
- **Cuộn ngang**: độ lệch nhỏ nhất giữ con trỏ trong vùng nhìn, kẹp vào `[0, bề rộng chữ + con trỏ − vùng nhìn]`. Ô không
  focus hiện từ đầu chuỗi.
- **Vùng IME**: sau mỗi lần vẽ, hộp con trỏ của ô đang focus (1 dp × một dòng) cắt vào vùng thấy được của chữ, vào clip
  của tổ tiên và vào cửa sổ được báo bằng `set_ime_cursor_area` khi khác vùng host đang giữ. Con trỏ không thấy được (ô bị
  cuộn khuất một phần, ô rộng hơn cửa sổ) thì là hộp rỗng tại điểm gần nhất trong vùng thấy được. Luôn hữu hạn và trong cửa sổ, kể cả khi vùng nội dung của ô nằm hẳn ngoài cửa sổ (viền còn thấy): khi đó cửa sổ thắng clip tổ tiên (`text_input::ime_bounds`).
- **Nhấp nháy**: một hẹn giờ nội bộ (`set_timer_after(theme.motion.caret_blink)`) **khi và chỉ khi** có ô đang focus (không
  vô hiệu) và cửa sổ có focus; đồng bộ ở cuối mỗi `handle`/`post`. Hẹn cũ bị huỷ ở host **trước** khi hẹn mới được tạo (đổi
  chủ, sửa chữ, di chuyển con trỏ: con trỏ hiện lại ngay). Hẹn đang chờ nhớ chu kỳ của nó: theme đổi chu kỳ (kể cả từ
  dương sang dương khác khi cùng ô giữ focus) thì hẹn cũ bị huỷ và hẹn lại theo chu kỳ mới (r5). Nhấp nháy chỉ vẽ lại, không dựng lại `view`. Host từ chối hẹn
  thì con trỏ đứng yên ở pha hiện. Chạy lại trên engine mới (`begin_rerun`) quên hẹn cũ. Mọi lần huỷ hẹn **nội bộ**
  (nhấp nháy, nhấp đúp) đi qua **một** hàm, `dispatch::UiTimers::cancel`, luôn ghi nhận kết quả: host không xác nhận thì
  id được nhớ tới khi `Timer` của nó tới rồi bị tiêu thụ (không tới app, không đổi pha hay hẹn hiện tại); không trần (r9-1).
- **Một dòng** (r9-2): value, chữ gợi ý và preedit đi qua **một** quy tắc, `text_edit::single_line_text`: loại mọi ký tự
  điều khiển (Cc, gồm LF, CR, tab, VT, FF, NEL) và mọi ngắt bắt buộc của UAX #14 (lớp BK, CR, LF, NL: thêm U+2028,
  U+2029). Loại, không thay bằng khoảng trắng (như "strip newlines" của `<input type=text>` trong HTML).
- Ô mất focus (Tab, modal mở, bị cuộn khuất hoàn toàn theo chính sách vùng rỗng của U7, bị vô hiệu, `cx.blur()`) thì
  preedit rời ô **ngay lúc focus đổi**, ở setter duy nhất của focus (`UiRuntime::set_focus`, qua `set_edit`), không
  chờ cuối lượt: rời ô rồi focus lại chính ô đó trong cùng một lô thông điệp cũng vậy (r4). **Từ ui#66** chữ dở không bị
  huỷ mà được chốt vào chính ô đó (mục dưới).
- **Phiên soạn bị ngắt (ui#66; đổi hợp đồng "mất focus thì huỷ preedit").** Đang có preedit mà ô mất focus, hay người dùng
  nhấp (hay kéo chọn) trong chính ô đó:
  - chữ dở được chốt vào ô đang soạn đúng một lần (`TextEvent::Commit`: `max_len`/`max_bytes`, một `on_change`), trước lần
    nhấn hay thông điệp của đích mới. Ô bị gỡ, đặt lại hay vô hiệu: chữ mất cùng ô;
  - ngoại lệ về thời điểm: code app (`on_message`, `on_key`, `on_platform_event`, `app_mut`) đã chạy sau lần `view` được
    dựng gần nhất thì chuỗi trong state có thể đã cũ, nên chữ dở chờ tới sau lần dựng lại rồi chèn vào giá trị mới;
    `on_change` không bao giờ khôi phục giá trị app vừa đổi khi ô mất focus. Phiên IME vẫn bị tắt ngay;
  - `UiApp` gọi `UiHost::set_ime_allowed(false)` ở sự kiện đó và `true` ở sự kiện kế, để hệ điều hành bỏ phiên cũ;
  - tới khi phiên kết thúc (`ImeDisabled`), phiên mới mở (`ImeEnabled`) hay có lần nhấn phím, `ImePreedit` và **một**
    `TextInput` độc lập tới muộn bị bỏ;
  - nhấp ở cuối gạch chân đặt con trỏ **sau** chữ vừa chốt.
  - Giới hạn: khi chữ phải chờ, `on_change` của nó tới ở khung kế, tức có thể sau thông điệp hay sự kiện của đích mới tới
    trước khung đó. Nhấp **trong** ô đang soạn (không mất focus) vẫn chốt ngay: app đổi giá trị mà chưa dựng lại thì
    `on_change` mang chuỗi cũ, như mọi phím gõ trong khoảng đó. Canvas tự giữ preedit của nó: ngoài phạm vi.
  - **Chưa kiểm bằng IME thật** (test chỉ giả lập sự kiện, `tests/ime_focus.rs`). Kiểm tay trên Windows 11 với bàn phím
    Telex của Windows (không phải Unikey), `TextInput` lẫn `TextArea`: gõ dở "viê" ở ô A rồi (1) nhấp ô B, (2) nhấp một nút,
    (3) nhấp giữa và cuối chữ trong chính ô A, (4) mở modal. Đạt khi A có "viê" đúng một lần, B rỗng, gõ tiếp ở B có dấu
    Telex bình thường. Lặp lại với một IME tiếng Nhật hoặc tiếng Hàn. Engine ghi rõ hành vi tắt IME giữa lúc soạn là chưa
    kiểm.
- Vẽ: nền `surface`, viền `outline` 1 dp (≥ 3:1 trên `surface`, test cả hai theme), bo `radius.small`; focus: vòng
  `focus_ring` `controls.focus_ring_width` (2 dp) như mọi widget; vùng chọn `colors.selection`; chữ gợi ý
  `text_secondary`; vô hiệu thì mờ (`Painter::fade`), không focus, không con trỏ.
- Không có clipboard (E-TXT4).

## Đường giao sự kiện của ô (bài học 1, 9)

| Đầu vào | Định tuyến | Cổng | Test |
|---|---|---|---|
| Phím nhấn (không phải Tab/Esc/Enter không giữ) | bước 1.3 → `Forward(ô)` | `text_input_event` → `respond` (`command_for_key`) | `ctrl_arrows_move_by_word_and_shift_extends_the_selection`, `backspace_removes_exactly_one_grapheme_zwj_emoji_and_nfd` |
| Phím lặp | đích đã ghi của lần nhấn (`route_key_repeat`, `forward_in_scope`) | như trên | `key_repeat_follows_the_press_destination` |
| Lần nhả | đích đã ghi | bị nuốt (`text_event` → `None`) | (mọi test gõ phím: `leaked` rỗng) |
| `TextInput` kèm phím | `keyboard.take_text()` → đích của lần nhấn | `Commit` → `Insert` | `typing_viet_nam_via_key_text_and_text_input_inserts_each_character_once` |
| `TextInput` độc lập (IME chốt) | `ime_to_focused` | `Commit`, đích phải còn focus (`focused_only`) | `independent_text_input_commit_inserts_viet_nam`, `telex_preedit_then_commit_emits_on_change_only_for_the_commit` |
| `ImePreedit` / `ImeDisabled` | `ime_to_focused` | `SetPreedit` / `ClearPreedit` | `preedit_is_underlined_and_caret_follows_the_preedit_cursor`, `ime_disabled_and_empty_preedit_clear_the_preedit_without_on_change` |
| `Key { text }` không có `TextInput` | như phím | không chèn | `key_text_alone_is_never_inserted` |
| Nhấn nút chính | `press` (focus + capture) → `PointerTo::Captor` | chủ capture lúc giao là ô → `TextFrames::hit` (bảng của khung đã chốt → cấu trúc preedit → lần sửa từ sau lần vẽ) → `SetCaret`; không có khung đã chốt: bỏ | `click_places_the_caret_and_drag_selects`, `shift_click_extends_the_selection_from_the_caret`, `press_on_a_stale_frame_maps_the_painted_position_to_the_current_text`, `a_failed_paint_commits_no_text_frame_for_clicks_or_the_ime_area` |
| Rê khi giữ nút | `PointerTo::Hover` | chủ capture là ô **và** lần nhấn đang giữ đã đặt con trỏ (`text_drag`) → như trên → `SetCaret { select }`; không thì bỏ | `click_places_the_caret_and_drag_selects`, `drag_on_a_stale_frame_selects_between_mapped_positions`, `a_press_that_placed_no_caret_does_not_drag_select_after_the_paint_recovers` |
| Nhả nút chính | — | không tới ô (`text_event` → `None`) | hai test trên (nhả không đổi state), mô hình `random_typing_preedit_and_clicking_on_stale_frames_follow_the_painted_structure` |
| Bất kỳ, khi modal mở | phạm vi modal ở định tuyến; cổng kiểm lại `canvas_in_scope` | bị bỏ | `a_modal_blocks_keys_ime_and_clicks_to_the_background_input` |
| Mất focus (mọi đường) | `UiRuntime::set_focus` | preedit rời ô ngay lúc đổi focus (`set_edit`), chữ dở được chốt ở lần `settle` kế, hay sau lần dựng lại nếu code app đã chạy (`commit_interrupted`) | `blur_commits_the_preedit_once`, `blurring_and_refocusing_the_same_input_in_one_batch_commits_the_preedit`, `tests/ime_focus.rs` |

## Hàng trong bảng `classify` (ADR 0017, bài học 3)

| Thuộc tính / state | Lớp | Ghi chú |
|---|---|---|
| `TextInput.value`, `TextInput.max_len` khi chữ **hiển thị** (`display_value`: quy tắc một dòng `single_line_text`, cắt theo `max_len`) đổi; `TextInput.placeholder` | PAINT | không đổi kích thước (cao cố định, rộng theo `Length`); r4: `value = "abcd"`, `max_len` 2 → 3 đổi `ab` → `abc` là PAINT (r3 xếp `max_len` vào "không", trong khi đường `paint` công khai đọc nó) |
| `value`, `max_len` mà chữ hiển thị không đổi (`max_len` `None` → 3 với `v`; `ab` → `a\nb`) | (không) | cả hai đường vẽ chỉ đọc chữ hiển thị; state soạn thảo đồng bộ khi dựng lại |
| `on_change`, `on_submit`, `on_cancel` | (không) | chỉ đọc khi có sự kiện / khi đồng bộ |
| `WidgetState.edit`, `WidgetState.text_scroll_x` | PAINT | setter `set_edit`/`set_text_scroll_x` không xin relayout; so bit (NaN) |

`kind_facts` và `classify_state` phân rã đủ trường (không `_ =>`); `table_covers_every_field` có tên của 6 trường mới
của kind và 2 trường state; mẫu thêm một biến thể (`changing_the_kind_of_any_variant_is_structure_only`: 10 → 11; sau khi gộp U-LIST: 13).

## Phát hiện → bất biến → test

| # | Phát hiện (trong lúc làm) | Bất biến sau khi sửa | Test |
|---|---|---|---|
| 1 | Vùng IME tính bằng `intersect(con trỏ, clip)` rồi kẹp vào `clip`: khi ô bị cuộn khuất **xuống dưới** (hay sang phải), giao rỗng có gốc nằm **ngoài** vùng nhìn, nên vùng IME báo cho host nằm ngoài `ScrollView` | `TextFrame` mang thêm `bounds` = clip của tổ tiên ∩ cửa sổ; giao rỗng thì kẹp **chính con trỏ** vào `bounds`, mọi hướng | `ime_area_of_a_caret_scrolled_out_in_any_direction_stays_in_bounds` (unit, 4 hướng), `an_input_wider_than_the_window_keeps_the_ime_area_inside_the_window`, `inside_a_scroll_view_focus_scrolls_the_input_into_view_and_the_ime_area_follows` |
| 2 | Hai đường chèn chữ có thể có (`Key::text` và `TextInput`) | Chỉ `TextInput` chèn; `TextEvent::Key` không mang chữ | `key_text_alone_is_never_inserted`; đột biến M1 |
| 3 | Preedit có thể lọt vào `on_change` qua `text_changed` của state hiển thị | `on_change` đọc **chỉ** `EditOutcome::text_changed` của chuỗi đã chốt, một chỗ duy nhất (`respond`) | `telex_preedit_then_commit_emits_on_change_only_for_the_commit`; đột biến M2 |
| 4 | Hẹn nhấp nháy có thể rò khi đổi chủ hay sửa chữ liên tục | `CaretBlink::sync` trả `cancel` trước `schedule`; `UiApp::sync_caret` huỷ ở host trước khi hẹn | `typing_restarts_the_blink_visible_and_never_leaks_timers`, `blink_keeps_one_timer_iff_focused_window_focused_and_period_nonzero`; đột biến M5, M8 |
| 5 | Bản đo dựa trên `measure_text` có thể bỏ khoảng trắng cuối: con trỏ sau dấu cách không đi | `MeasureCaret` đo tiền tố kết thúc bằng khoảng trắng kèm chữ mốc rồi trừ | `segmented_measure_caret_matches_prefix_widths` (có bản đo bỏ khoảng trắng cuối; thay `measure_caret_counts_trailing_spaces_and_hit_tests_to_the_nearest_boundary`, bỏ ở r4) |
| r1-1 | Đường `paint` công khai (không có state soạn thảo) vẽ `spec.value` thô: bỏ qua việc `TextEditState::new` lọc ký tự điều khiển và `with_max_len` cắt, nên `value = "abcd"`, `max_len(2)` vẫn vẽ `"abcd"` (hai đường cho một việc, một đường bỏ qua quy tắc) | MỘT quy tắc chữ hiển thị, `text_edit::normalized` (loại ký tự điều khiển rồi cắt theo grapheme, mượn khi không đổi gì): `TextEditState::{new, set_text, with_max_len}` và `TextInput::display_value` (đường `paint` công khai) đều gọi nó; chỉ `paint` đọc `value`, qua `display_value`. Giá trị rỗng sau chuẩn hoá hiện chữ gợi ý ở cả hai đường | `tests/text_input_paint.rs`: `direct_paint_hides_control_characters`, `direct_paint_truncates_to_max_len`, `truncation_never_splits_a_grapheme` (NFD tiếng Việt, ZWJ, cờ), `controls_are_stripped_before_counting_graphemes`, `a_value_that_normalises_to_nothing_shows_the_placeholder`, `direct_paint_and_uiapp_draw_the_same_text_and_colors`, `random_specs_draw_the_same_text_and_colors_on_both_paths`; `text_input_model.rs` (`direct_paint_matches_uiapp` mỗi bước); unit `normalized_is_what_the_state_keeps_and_borrows_when_nothing_changes`; đột biến R1a |
| r1-2 | Ô cho đổi nền (`.surface(..)`) nhưng chữ và con trỏ luôn `on_surface`, bỏ qua `.color(..)`: nền `Primary` sáng #1A56DB mang chữ #1C1C1C | Màu theo nền hiệu lực của ô (`Painter::backdrop_over(nền riêng, nền tổ tiên)`, nền riêng mặc định `surface`) và `Painter::text_color_over`, cùng hàm với `Label`/`Button` (không có quy tắc thứ hai; `Label` cũng dùng `backdrop_over`): chữ, con trỏ, gạch chân = `.color(..)` nếu có, không thì màu "trên" nền (`on_color_over`). Chữ gợi ý: `text_secondary` trên `background`/`surface`/`surface_variant`, màu "trên" nền trên `Primary`/`Selection` (theme không có token chữ phụ cho hai nền đó). Viền: `outline` trên ba nền thường, màu "trên" nền trên hai nền kia. Vùng chọn: `selection` trên ba nền thường, màu "trên" nền ở alpha `state_layers.pressed` trên hai nền kia. Cùng một hàm `text_input::paint` cho hai đường nên màu không thể lệch | `text_input_paint.rs`: `text_color_follows_the_effective_surface_like_a_label` (so với chữ của `Label` trên cùng nền, 6 nền × 2 theme × 2 đường), `text_on_a_primary_input_uses_on_primary`, `an_explicit_color_wins_on_both_paths`, `placeholder_follows_the_effective_surface`, `caret_selection_and_border_follow_the_effective_surface`, `the_preedit_underline_follows_the_effective_surface`, `a_disabled_input_fades_text_and_border_once`, `contrast_audit_passes_on_every_surface_and_both_paths` (`audit_text_contrast`); K-row: 4 hàng `style.color`/`style.surface` của `TextInput` trong `invalidation.rs` (PAINT); đột biến R1b-R1f |
| r2-1 | `bounds = intersect(clip hoặc nội dung, cửa sổ)` dùng giao giữ `max` của hai gốc kể cả khi hai hình **rời nhau**: ô còn viền trong cửa sổ nhưng vùng nội dung bắt đầu sau mép phải (x = 403, cửa sổ rộng 400) cho `bounds` rỗng tại x = 403; `ime_area` kẹp con trỏ vào chính `bounds` nên báo vùng IME **ngoài cửa sổ**. Cùng giao ấy được chép ở ba nơi (`layouts`, `styles`, `tabs`) | MỘT phép giao, `layouts::intersect`: giao rỗng có kích thước 0 theo trục rời nhau và gốc là điểm của hình **thứ nhất** gần hình thứ hai nhất (luôn nằm trong hình thứ nhất); hai bản chép ở `styles.rs` và `tabs.rs` bị xoá, dùng chung. Chính sách vùng IME (`text_input::ime_bounds`, ghi ở rustdoc): `bounds` = `intersect(cửa sổ, clip tổ tiên hoặc vùng nội dung)`; hai hình rời nhau thì **cửa sổ thắng**: hộp rỗng tại điểm của cửa sổ gần vùng đó nhất, nên vùng IME luôn hữu hạn và trong cửa sổ, và trong clip tổ tiên mỗi khi giao khác rỗng. Hit-test, clip, tab đổi hành vi **chỉ ở gốc của hình rỗng** (hình rỗng không chứa điểm nào, `Rect::contains` nửa mở) | unit (`widgets/text_input.rs`): `ime_bounds_of_a_region_disjoint_from_the_window_is_empty_inside_the_window` (phải, trái, dưới, trên, hai chéo), `ime_area_of_content_outside_the_window_stays_in_the_window` (5 vùng × 6 vị trí con trỏ), `intersect_of_disjoint_rects_is_an_empty_rect_inside_the_first`; `tests/text_input.rs`: `an_input_whose_content_is_outside_the_window_keeps_the_ime_area_inside_the_window` (viền thò vào 1–8 dp, nội dung ngoài; có và không có `ScrollView` tổ tiên); `tests/text_input_model.rs`: `random_trees_with_inputs_beside_the_window_keep_the_ime_area_in_the_window` (160 cây ngẫu nhiên × 40 bước: cửa sổ, lệch ngang/dọc, ô trong/ngoài `ScrollView`; đòi có đủ ô focus được mà nội dung ngoài cửa sổ); đột biến R2a |
| r2-2 | `examples/form.rs` và `tests/text_input.rs` đòi kiểm Telex, Unikey, IME Nhật trên cửa sổ thật, mà các test chỉ đưa sự kiện giả lập; không có bằng chứng IME thật | Không sửa mã: sửa **lời**. Ví dụ, đầu `tests/text_input.rs`, rustdoc của `TextInput`, test `telex_preedit_...` và mục "Chưa kiểm" ghi rõ "đã kiểm bằng giả lập sự kiện; chưa kiểm bằng IME thật"; việc kiểm là mục "U8b TextInput" của `MANUAL-CHECKS.md` (PM), **chờ kiểm tay ban đêm**. Không câu nào khẳng định IME thật hoạt động | không có test (việc cần người ngồi máy); đã rà `grep Telex\|Unikey\|Nhật\|IME thật` trên `crates`, `changes`, `docs` |
| r3-1 | Hit-test lấy gốc và kiểu chữ từ khung đã vẽ nhưng lấy **chuỗi** từ state hiện tại (`edit.text()`): chữ chèn rồi sự kiện nhấn tới trước `RedrawRequested` thì khung còn `ab` mà state đã `abx`, nhấn bên phải chữ đang thấy đặt con trỏ sau `x` chưa vẽ (trái cam kết dùng khung đã vẽ). Cùng gốc lỗi: khi preedit đã vẽ, hình học là của chuỗi có preedit mà chuỗi đo là chuỗi đã chốt (nhấn sau preedit lệch đúng độ dài preedit) | Hit-test chỉ đọc **một snapshot**: `TextFrame::painted()` (chữ đã vẽ ở khung đó; rỗng khi đang hiện chữ gợi ý), cùng `origin`, `style` của khung; chỉ số được đưa sang chuỗi hiện tại bằng **một** quy tắc, `map_painted_byte` (tiền tố/hậu tố chung, xem "Hành vi"): kết quả luôn là ranh giới grapheme của chuỗi hiện tại, `r ≤ p` hoặc (`s > 0` và `r ≥ len − s`), không giảm theo vị trí, đồng nhất khi hai chuỗi bằng nhau. Vùng IME vốn đã đọc hộp con trỏ của cùng khung (không đổi) | `tests/text_input_stale_frame.rs`: bảng 8 trạng thái {khớp, dài hơn (chèn cuối, chèn đầu), ngắn hơn, thay giữa, app đổi giá trị, preedit đã vẽ, preedit chưa vẽ} × {nhấn, kéo, nhả} (`press_on_a_stale_frame_maps_the_painted_position_to_the_current_text`, `drag_on_a_stale_frame_selects_between_mapped_positions`), mô hình ngẫu nhiên `random_typing_and_clicking_without_redraws_never_point_into_unpainted_text` (200 kịch bản × 50 bước: chèn, xoá, di chuyển, preedit, nhấn, kéo, nhả xen kẽ, chỉ thỉnh thoảng vẽ; ¼ kịch bản app viết hoa giá trị; so con trỏ với mô hình hit-test + ánh xạ viết độc lập, kiểm ranh giới grapheme và không vào phần chưa vẽ; đòi ≥ 300 lần nhấn/kéo trên khung cũ); unit `map_painted_byte_examples`, `map_painted_byte_lands_on_a_current_boundary_outside_unpainted_text` (mọi cặp chuỗi ≤ 3 mảnh trên bảng có dấu tổ hợp, ZWJ, chữ nhiều byte, mọi byte); đột biến R3a, R3b |
| r3-2 | Hit-test mặc định tìm nhị phân nhưng mỗi bước gọi `caret_x` (bản mặc định đo một tiền tố) **và** `grapheme_to_byte` từ đầu chuỗi; bench chỉ đo gõ và nhấp nháy với `FixedAdvanceMeasure`, không đo nhấn/kéo trên chuỗi dài hay đo chữ thật | Hit-test mặc định: O(log n) lần `caret_x`, chỉ tại ranh giới grapheme; điểm dò được kẹp về ranh giới bằng phép tách **cục bộ** (`grapheme_around`, O(độ dài grapheme)) thay vì các hàm `text_index` quét từ đầu chuỗi; ánh xạ cũng kẹp cục bộ. Đo thật ở mục "Hiệu năng": ngân sách PM (≤ 0,5 ms với 10.000 grapheme) đạt với bản đo dựng trên bố cục chữ của engine (80 µs) và bản đo giả (357 µs); **không** đạt với `MeasureCaret` trên `measure` của engine (42 ms), đường duy nhất `Context` ghim có: giới hạn ghi ở "Giới hạn" | `default_hit_test_measures_logarithmically_many_times` (cổng CI: ≤ 2 + log2(số byte) + 2 lần đo với 1.000 / 10.000 / 100.000 grapheme, chỉ tại ranh giới grapheme), unit `grapheme_around_matches_the_whole_string_segmentation` (cờ, ZWJ, CRLF, Hangul, 50 dấu tổ hợp, mọi byte), `default_hit_test_matches_a_linear_scan`; bench `hit_test_bench` |
| r3-3 | Tài liệu ghi Telex, Unikey, IME Nhật chưa kiểm trên cửa sổ thật (đúng) | Không đổi mã. Mục "Chưa kiểm" liệt kê đúng bốn việc (Telex, Unikey, IME tiếng Nhật, vị trí khung gợi ý); WP không khẳng định IME thật đã xác minh; việc kiểm là mục "U8b TextInput" của `MANUAL-CHECKS.md` (PM) | không có test (cần người ngồi máy) |
| r3-4 | Merge commit `ad4cebd` còn khối `# Conflicts:` trong body | Lịch sử đã đẩy: **không** viết lại. Commit mới giữ message gọn | — |
| r4-1 | Trên đường mặc định (`Context` chỉ có `measure_text`), hit-test 10.000 grapheme mất 42,56 ms p50 (~85× ngân sách 0,5 ms), nhấn/kéo ~91 ms: mỗi bước tìm nhị phân đo một tiền tố O(n) | Hit-test **không đo chữ**: tìm nhị phân trên bảng `CaretStops` của khung đã chốt (O(log n)). Bảng (ranh giới grapheme + hoành độ) đo **một lần mỗi lần chữ đã vẽ đổi** bằng một lời gọi `CaretMetrics::caret_positions`, dùng chung `Arc` giữa các khung khi chữ/kiểu chữ/thế hệ font không đổi; con trỏ, vùng chọn, gạch chân, bề rộng chữ, độ lệch cuộn đọc từ bảng. Đường mặc định của `UiApp` (không `caret_metrics`) dựng bảng bằng `CachedMeasureCaret`: đo theo đoạn ≤ 32 grapheme kết thúc sau khoảng trắng, tiền tố chỉ trong đoạn (O(n × 32) ký tự cho cả bảng thay vì O(n²)), bề rộng đoạn nhớ theo kiểu chữ trong `UiApp` (bỏ hết khi thế hệ font đổi; quá 16.384 đoạn thì chỉ giữ các đoạn của chuỗi vừa dựng, nên cả chuỗi nhiều đoạn hơn giới hạn cũng không tự đẩy đoạn của mình ra), nên gõ một chữ chỉ đo đoạn mới. **Không** nối được `layout_text` vào `Context`: engine ghim `d27c7bf` (cũng là `origin/main` của engine) **không có** `Context::layout_text` (quyết định 1). Số đo thật trên đường mặc định: mục "Hiệu năng" | cổng CI `tests/bench_text_input.rs`: `caret_tables_are_measured_once_per_text_change_not_per_frame_or_input` (1 và 50 ô: khung đầu đo mỗi ô một lần; đổi focus, mũi tên, nhấp nháy, nhấn, kéo: 0 lần; gõ: 1 lần), `the_default_caret_table_measures_linearly_many_characters` (1.000 / 10.000 / 100.000 grapheme NFD: ≤ 2n lần đo, ≤ 40n ký tự, đúng bề rộng tiền tố), `typing_at_the_end_of_a_long_text_measures_only_the_new_segment` (đường mặc định, 10.000 grapheme: một chữ gõ ≤ 70 lần đo ngắn; nhấn, kéo: 0), `blinking_repaints_without_rebuilding_the_view_or_measuring`; unit `segmented_measure_caret_matches_prefix_widths`, `cached_measure_caret_measures_only_new_segments`, `caret_stops_are_finite_nonnegative_and_nondecreasing`, `grapheme_boundaries_match_the_whole_string_segmentation`; bench `hit_test_bench` |
| r4-2 | `map_painted_byte` (tiền tố/hậu tố chung) đoán sai khi chữ lặp: `aaaa`, con trỏ 2, preedit `a` (đã vẽ `aaaaa`): nhấn ngay sau preedit cho 3, đúng là 2 | Bỏ hẳn quy tắc đoán. Khung giữ **cấu trúc** (`PreeditSpan { shown, replaced }`, độ dài chuỗi đã chốt); đã vẽ → đã chốt lúc vẽ bằng `TextFrame::to_committed` (trước preedit giữ; trên preedit về đầu/cuối vùng bị thay, gần hơn, cách đều: đầu; sau preedit dịch theo chênh lệch). State đổi sau lần vẽ: **chuỗi lần sửa có cấu trúc** (`Splice`, suy từ lệnh `Insert`/`Backspace`/`Delete`/`DeleteWord*` bằng `replaced_range` và kiểm lại bằng `Splice::replacing` trên chuỗi trước/sau; lần sửa không khớp, quá 4.096, hay độ dài suy ra khác chuỗi hiện tại: **bỏ** nhấn/kéo tới khung kế, xem bảng trạng thái của `TextFrame`) | unit: `repeated_letters_around_a_preedit_map_through_the_structure` (`aaaa` + preedit `a` ở 0..4, mọi điểm nhấn), `a_preedit_over_a_selection_maps_to_the_ends_of_the_replaced_range`, `a_telex_preedit_maps_to_its_insertion_point` (`viet` → preedit `việt`), `splices_come_from_the_command_and_are_checked`, `a_press_on_a_stale_frame_follows_the_recorded_edits`; mô hình `random_typing_preedit_and_clicking_on_stale_frames_follow_the_painted_structure` (bảng chữ nhỏ `a`, `b`, `ă` dựng sẵn và tổ hợp, `e`; preedit `a`, `ab`, `ă`, `e`; so với mô hình cấu trúc viết độc lập; đòi ≥ 300 lần nhấn/kéo trên khung cũ, ≥ 100 lần khi có preedit đã vẽ, ≥ 50 lần quy tắc tiền tố cũ cho kết quả khác); bảng 8 trạng thái của r3 giữ nguyên; đột biến R4a |
| r4-3 | `compute_text_frames` ghi `self.text_frames` **trước** khi `paint_tree` trả về: vẽ lỗi (danh sách rỗng gửi host) mà click và vùng IME vẫn đọc khung chưa từng hiện | Khung được dựng vào biến tạm và **chỉ chốt cùng kết quả vẽ thành công** (`commit_text_frames` sau `paint_tree`, cùng chỗ chốt `frames` của tab); vẽ lỗi: chốt `TextFrames` rỗng (khung cũ và lần sửa cũ bị bỏ cùng), nên nhấn bị bỏ và không báo vùng IME mới. `compute_text_frames` không đổi runtime (độ lệch cuộn cũng chỉ vào runtime khi chốt) | `a_failed_paint_commits_no_text_frame_for_clicks_or_the_ime_area` (canvas cạnh ô trả clip lồng quá `MAX_CLIP_DEPTH` → `PaintError::Clip`; chữ `abcd` → `abcdxyz` cùng lúc lỗi: danh sách rỗng; vùng IME host giữ vẫn là của khung tốt cuối, không theo chữ chưa vẽ; nhấn và kéo trên chỗ chữ chưa vẽ bị bỏ; hết lỗi thì vùng IME và nhấn theo khung mới); đột biến R4b |
| r4-4 | Preedit chỉ bị huỷ ở `sync_caret` cuối lô (`post` xử lý cả lô rồi mới đồng bộ): `cx.blur()` rồi focus lại chính ô đó trong một lô giữ nguyên preedit | Huỷ preedit **lúc focus đổi**, ở setter duy nhất của focus `UiRuntime::set_focus` (qua `set_edit`, quy tắc một setter H5); `sync_caret` chỉ còn lo hẹn nhấp nháy (`BlinkSync` bỏ trường `blurred`) | `blurring_and_refocusing_the_same_input_in_one_batch_cancels_the_preedit`, `blur_cancels_the_preedit_and_emits_nothing`, mô hình `text_input_model.rs` (rời ô và quay lại); đột biến R4c |
| r4-5 | Rustdoc của hit-test hứa "cách đều: ranh giới trước", nhưng với hoành độ `[0, 7, 7, 14]` (`abc`, `b` rộng 0) tại x = 7 trả 2, đúng là 1 | `CaretStops::hit_test` (hit-test duy nhất, của bảng ở r4-1): `partition_point` lấy đầu dãy trùng ở cả hai phía; dãy ranh giới cùng hoành độ cho ranh giới **nhỏ nhất**; cách đều: ranh giới trước | unit `hit_test_prefers_the_smallest_boundary_of_equal_positions_and_the_earlier_on_ties` (`[0, 7, 7, 14]`, dấu tổ hợp đứng riêng, ZWJ), `hit_test_matches_a_linear_scan_on_tables_with_repeats` (bảng ngẫu nhiên có dãy trùng, so với quét tuyến tính); đột biến R4d |
| r4-6 | `classify` xếp `max_len` vào "không bit nào", mà đường `paint` công khai đọc `display_value` (`abcd`, `max_len` 2 → 3: `ab` → `abc` không được vẽ lại) | `KindFacts.input_text` mang **chữ hiển thị** (`display_value`, `Cow`) thay cho `value` thô: `value`/`max_len` đổi chữ hiển thị ⇒ PAINT, không đổi ⇒ không bit nào. Bảng ở đầu `invalidation.rs` và mục "Hàng trong bảng `classify`" sửa theo | hàng `classify` mới trong `invalidation.rs`: `max_len` 2 → 3 trên `abcd` (PAINT), 2 → `None` trên `abcd` (PAINT), `value` `ab` → `a\nb` (không bit nào; chữ hiển thị như nhau); hàng `None` → 3 trên `v` giữ (không bit nào); đột biến R4e |
| r4-7 | `examples/form.rs` ghi con trỏ "đứng yên, hiện" khi chuyển cửa sổ, mà mã ẩn nó (`caret_on = window_focused && blink.visible()`) và test đã khoá hành vi ẩn | Sửa **lời** của bước kiểm tay: cửa sổ mất focus thì con trỏ **ẩn**, quay lại thì hiện ngay rồi nhấp nháy | (hành vi đã có test: `blink_keeps_one_timer_iff_focused_window_focused_and_period_nonzero` và các test nhấp nháy) |
| r4-8 | Merge commit `ad4cebd` còn `# Conflicts:` | Lịch sử đã đẩy: **không** viết lại (như r3-4) | — |
| r5-1 | Vẽ lỗi → nhấn (`frames.hit` = `None`, không đặt điểm neo, nhưng capture vẫn bắt đầu) → vẽ phục hồi **trước khi nhả** → rê: `SetCaret { select: true }` chọn từ điểm neo **cũ** (con trỏ trước lần nhấn) | Lần rê chỉ kéo chọn khi **chính lần nhấn đang giữ** đã đặt con trỏ: `InputState::text_drag` (ô đã đặt được con trỏ). Chỗ **duy nhất** bật nó là nhánh `Press` của `text_input::respond` (cùng hàm chuyển của nhấn/kéo, không có đường thứ hai): trúng khung đã chốt ⇒ `Some(ô)`, không ⇒ `None`; nhánh `Drag` chỉ ra lệnh khi `text_drag` là chính ô. `dispatch` tắt nó ở mỗi lần nhấn, nhả nút chính và khi cửa sổ mất focus (cùng chỗ với `scroll_drag`), nên lần nhấn không tới được `respond` (ô vô hiệu, ngoài phạm vi lúc giao) cũng không để lại cờ cũ | `a_press_that_placed_no_caret_does_not_drag_select_after_the_paint_recovers` (vẽ lỗi → nhấn → vẽ thành công khi vẫn giữ nút → rê: không chọn, con trỏ 7; lần nhấn kế trúng khung thì kéo chọn 2..5); đột biến R5a |
| r5-2 | `TextFrame::to_committed` chọn đầu "gần hơn" của vùng bị thay theo **byte** (`b − đầu ≤ cuối − b`): `abcd`, chọn `bc`, preedit `界ab`, 7 dp/ký tự: ranh giới sau `界` cách đầu 7 dp, cuối 14 dp, mà 3 byte > 2 byte nên ra cuối (3) | So **hoành độ** trong bảng `CaretStops` của chính khung (`x_at(b) − x_at(đầu preedit)` với `x_at(cuối preedit) − x_at(b)`); cách đều trên màn hình: đầu | unit `a_press_on_a_preedit_goes_to_the_end_of_the_replaced_range_nearer_on_screen` (`a界abd` → `[0,1,1,3,3,4]`, `aab界d` → `[0,1,1,3,3,4]` (byte cho 1 ở ký tự 3), cách đều `a界ad` → đầu (byte cho cuối)); các unit preedit cũ (`a_preedit_over_a_selection_maps_to_the_ends_of_the_replaced_range`, Telex, chữ lặp) giữ nguyên; đột biến R5b |
| r5-3 | `CaretBlink::sync` chỉ huỷ hẹn khi `!active` hay `reset`: theme đổi chu kỳ từ dương sang dương khác khi cùng ô giữ focus thì hẹn cũ vẫn chạy theo chu kỳ trước | `CaretBlink` nhớ chu kỳ của hẹn đang chờ (`period`, ghi khi `sync` xin hẹn); `sync` (hàm chuyển duy nhất) coi chu kỳ khác như `reset`: trả hẹn cũ trong `cancel`, xin hẹn mới trong `schedule`; `UiApp::sync_caret` huỷ ở host **trước** khi hẹn (không đổi) | unit `a_new_positive_period_reschedules_the_pending_blink` (800 ms ↔ 100 ms: huỷ đúng hẹn cũ, xin hẹn mới; cùng chu kỳ: giữ); `tests/text_input.rs`: `a_theme_with_a_new_positive_blink_period_reschedules_the_pending_blink` (đồng hồ giả `FakeHost`: chậm → nhanh đổi pha sau 100 ms; nhanh → chậm chưa đổi pha sau 200 ms, đổi ở 800 ms; luôn một hẹn); đột biến R5c |
| r5-4 | Mục "Chi phí" của `invalidation.rs` hứa phân loại một cặp node không cấp phát, mà nhánh `TextInput` gọi `display_value()` hai phía: `value = "a\nb"` đi qua `Cow::Owned(strip_controls(..))` | Sửa **hợp đồng** cho đúng sự thật (không đổi mã): `TextInput` là ngoại lệ, O(độ dài `value`) mỗi bên, mượn khi không có ký tự điều khiển, cấp phát một `String` cho bên có. Không chuẩn hoá lúc dựng `TextInput`: `value()` công khai phải trả đúng chuỗi app đưa vào, và chuẩn hoá trong `view` tốn ở **mỗi** lần dựng thay vì chỉ khi so. `text_edit::normalized` (dòng 495–499) vốn đã ghi đúng "mượn khi không đổi gì" | — (tài liệu; hành vi phân loại đã có hàng `ab` → `a\nb` từ r4-6) |
| r5-5 | Oracle của `the_default_caret_table_measures_linearly_many_characters` không kiểm `xs.len()` (bản đo trả `vec![0.0]` vẫn đạt) và đếm lại `text[..b].chars()` từ đầu cho mỗi mẫu | Kiểm `xs.len() == stops.len()`, ranh giới cuối là `text.len()` và hoành độ cuối là bề rộng cả chuỗi; số ký tự tích luỹ trong **một lượt**, kiểm **mọi** ranh giới (không còn `step_by(97)`) | chính test đó |
| r5-6 | Bảng dẫn tên test cũ: hàng 5 (`measure_caret_counts_trailing_spaces_…`, đã bỏ ở r4), hàng r2-1 (`…_is_a_point_in_the_window`) | Dẫn hai test hiện hành: `segmented_measure_caret_matches_prefix_widths`, `ime_bounds_of_a_region_disjoint_from_the_window_is_empty_inside_the_window` | — |
| r5-7 | Merge commit `ad4cebd` còn khối `# Conflicts:` (bảy đường dẫn) trong thân | Lịch sử đã đẩy: **không** viết lại (như r3-4, r4-8). **Ghi chú cho PM:** khi merge PR #32 bằng squash, dùng thông điệp gọn, bỏ khối `# Conflicts:` | — |
| r6-1 | `CaretStops::x_at` làm tròn xuống ranh giới grapheme: chuỗi đã chốt `\u{301}`, con trỏ 0, preedit `a` → chữ đã vẽ `a\u{301}` (ranh giới 0, 3), preedit 0..1 nên `x_at(0) == x_at(1)`: gạch chân rộng 0, con trỏ IME ở cuối preedit nằm trước `a` | **Một** quy tắc cho điểm nằm giữa một grapheme của chữ đã vẽ, ở **một** hàm `CaretStops::x_in`: vùng preedit vẽ như dãy grapheme nhỏ nhất phủ nó (đầu: ranh giới ≤, cuối: ranh giới ≥); điểm cuối vùng là cuối dãy, điểm khác lùi về ranh giới ≤. Gạch chân, con trỏ IME trong preedit và ánh xạ nhấn trên preedit (`to_committed`) đều gọi nó | `a_preedit_merged_with_a_committed_combining_mark_underlines_the_whole_grapheme` (`tests/text_input.rs`, qua `Harness`); thuộc tính 2, 3 của `text_frames_match_the_grapheme_model` |
| r6-2 | `FakeHost::set_caret_metrics` chỉ thay bản đo; khung dùng lại `Arc` bảng khi chữ, kiểu chữ, thế hệ chữ bằng nhau, mà `FakeHost` luôn trả thế hệ 0: đổi bản đo sau khung đầu rồi vẽ lại cùng chữ dùng bảng cũ | Sửa gốc: `FakeHost` có thế hệ chữ riêng, tăng ở `set_caret_metrics` và `set_measure` (`UiHost::text_generation`); rustdoc của `UiHost::text_generation` và `UiHost::caret_metrics` ghi hợp đồng: host mà kết quả đo có thể đổi cho cùng chuỗi **phải** đổi thế hệ chữ | `replacing_the_host_caret_metrics_after_a_frame_remeasures_the_same_text` (vị trí con trỏ, vùng IME, hit-test theo bản đo mới; đo lại đúng một lần) |
| r6-3 | `begin_rerun` đổi engine nhưng giữ `InputState::ime_area`: host mới cần đúng hình chữ nhật host cũ đã nhận thì lần báo đầu bị lọc là trùng | Một hàm `dispatch::host_replaced` (gọi duy nhất từ `begin_rerun`) đặt lại **mọi** trạng thái "đã gửi cho host" về trạng thái của host mới: `ime_area = None`, hình con trỏ `Default` (cùng loại lỗi: `set_cursor` cũng lọc trùng) và vùng IME đã báo của mọi canvas (`CanvasLife::forget_host_ime`, cũng lọc trùng theo đời) | `a_rerun_reports_the_same_ime_area_and_cursor_to_the_new_host` (`app.rs`, ô nhập và canvas, cùng toạ độ ở hai lượt) |
| r6-4 | `MeasureCaret::caret_positions` (công khai) cắt `text[stops[j-1]..stops[j]]` thẳng: `text = "é"`, `stops = [0, 1, 2]` panic | `valid_stops` kiểm trước khi cắt (tăng ngặt, bắt đầu 0, kết thúc `text.len()`, mọi phần tử trên ranh giới ký tự); không hợp lệ → `Vec` rỗng, ghi ở rustdoc (`# stops không hợp lệ`) và ở hợp đồng `CaretMetrics::caret_positions`. Một chỗ (`segmented_positions`) nên cả bản đo có nhớ của `UiApp` | `measure_caret_returns_nothing_for_invalid_stops_and_never_panics`; thuộc tính 6 (`measure_caret_never_panics_and_answers_by_the_validity_of_stops`) |
| r6-5 | Rustdoc `TextInput::placeholder` ghi `text_secondary`, `paint` dùng màu "trên" nền khi nền là `Primary`/`Selection` | Rustdoc ghi đủ quy tắc màu của `paint` (nền thường, nền khác, vô hiệu) | — |
| r6-6 | Merge commit `ad4cebd` còn `# Conflicts:` | Như r5-7: **không** viết lại lịch sử đã đẩy; PM dùng thông điệp merge gọn | — |
| r7-1 | `TextFrames::hit` chọn ranh giới của **chữ đã vẽ** trước rồi mới quy đổi (`to_committed`): `abc`, chọn `b` (1..2), preedit U+0301 → đã vẽ `a\u{301}c`, gạch chân phủ `a\u{301}`; nhấn ở nửa trái gạch chân chọn ranh giới 0 rồi `b <= shown.start` trả 0, **ngoài** vùng IME đang thay (đầu là 1). Kiểm lại khi sửa: chỉ loại theo byte (`c < L`) vẫn sót grapheme rộng 0 ngay trước gạch chân (`\u{301}` đứng đầu, con trỏ 2, preedit `a`: byte 0 cùng hoành độ với đầu gạch chân, nhỏ hơn, nên quy tắc "đầu dãy trùng" chọn nó) | **Một** bước từ hoành độ ra byte trên tập đích của khung đã ghép preedit. Tập đích định nghĩa **một** lần (`hit_targets`, đọc qua `TextFrame::targets`, dựng trong `frame_of`): ranh giới grapheme của chuỗi đã chốt ngoài vùng bị thay mà hoành độ nằm **ngoài hẳn** gạch chân, cộng hai đầu vùng bị thay ở hai đầu gạch chân (`x_in`, cùng hàm vẽ gạch chân). Hit-test là `nearest` (quy tắc duy nhất, cũng là quy tắc của `CaretStops::hit_test`) trên tập đó. `to_committed` bị **bỏ** (đường quy đổi thứ hai sẽ là định nghĩa thứ hai của tập); mô hình độc lập của `text_input_stale_frame.rs` đổi sang một bước | unit `a_press_on_a_preedit_merged_with_the_grapheme_before_stays_on_the_replaced_range`; `a_press_on_a_preedit_goes_to_the_end_of_the_replaced_range_nearer_on_screen` (thêm 14,5 dp → 3: hai bước cho 1); props `hit_tests_on_merged_and_replacing_preedits_match_hand_computed_targets`, `text_frames_match_the_grapheme_model` (thuộc tính 5 mới); đột biến R7a–R7f |
| r7-2 | Oracle hit-test của `props.rs` chỉ kiểm `committed_b.contains(&b)` (byte 0 của ca trên vẫn đạt); ánh xạ chỉ kiểm không giảm, trong chuỗi, ở biên UTF-8 | Oracle **tính chính xác**: `reference_targets` (theo nghĩa, ranh giới oracle, quét tuyến tính, không gọi mã crate) cho tập đích; tập đích của khung phải **bằng từng điểm**; mỗi hoành độ mẫu (NaN, ±∞, mỗi đích ± 0,5, đúng và ± 0,25 quanh trung điểm hai đích liền nhau, hai phía trung điểm gạch chân, sát hai đầu bên trong) phải cho **đúng** byte của `reference_nearest` (khoảng cách nhỏ nhất, bằng nhau: chỉ số nhỏ nhất; quá cuối: cuối); thêm bất biến độc lập: ranh giới oracle, không trong vùng bị thay, nhấn trong gạch chân cho đúng một đầu vùng bị thay, thuộc tập đích của khung. Ca cố định viết tay (tập đích và byte ở từng hoành độ): Codex `abc`/`b`/U+0301, U+0301 chèn sau `a`, preedit ghép với dấu tổ hợp **sau**, chèn giữa, thay vùng chọn, CJK thay vùng chọn, dấu tổ hợp đứng đầu rộng 0, ZWJ ghép với emoji sau, emoji ghép sau ZWJ đã chốt; mỗi ca có hoành độ mà cách hai bước cho byte khác. Test tự kiểm độ phủ: > 1/4 trường hợp có tập đích preedit, có trường hợp byte 0 bị gạch chân nuốt | như cột trước; đột biến R7a–R7f |
| r8-1 | `RedrawRequested` dựng lại cây và đổi focus (modal mở đặt focus vào ô của nó, `UiCx::focus` đang chờ) **trong** `rebuild`, nhưng `compute_text_frames` đọc `self.blink.visible()` của chủ **cũ**; `sync_caret` chỉ chạy cuối `handle`, sau `host.draw`. Con trỏ ô nền đang ẩn thì khung đầu của ô mới cũng ẩn | Pha nhấp nháy thuộc chủ (ô đang focus): **một** hàm `UiApp::caret_phase`, chỗ duy nhất cho `FrameInput::caret_on`, đồng bộ nhấp nháy với ô đang focus của **khung đang dựng** (`sync_blink`: huỷ/xin hẹn, đổi chủ → pha hiện) rồi mới đọc pha; khung đó vẽ đúng pha nên không xin thêm khung. `sync_caret` (cuối `handle`/`post`) gọi cùng `sync_blink` | `the_first_frame_of_a_modal_shows_its_caret_while_the_background_caret_is_hidden` (display list **đầu tiên** của modal qua một `RedrawRequested` duy nhất có con trỏ của ô trong modal; một hẹn; một chu kỳ sau mới ẩn); đột biến R8a |
| r8-2 | `sync_caret` bỏ id hẹn khi xin huỷ và bỏ qua kết quả `host.cancel_timer` (`false` khi hẹn đã bắn): `Timer` của hẹn đó tới sau thì `owns_timer` sai và nhánh `Timer` chuyển nó cho app | Hẹn đã xin huỷ mà host **không** xác nhận được nhớ trong `CaretBlink::stale` (tối đa `MAX_STALE_BLINKS` = 8, đầy thì bỏ cái cũ nhất; xoá ở `forget_timer` khi chạy lại trên engine mới). Nhánh `Timer` tiêu thụ sự kiện muộn của chúng (`take_stale`, một lần mỗi hẹn): không tới app, không đổi pha hay hẹn hiện tại. **Hợp đồng timer của engine ghim (`d27c7bf`), đã đọc mã:** đường cửa sổ `Runner::fire_due_timers` → `due_events` → `Timers::take_due` gỡ **cả lô** hẹn đến hạn khỏi hàng đợi rồi mới `dispatch_in_order` từng `Timer(id)`; `Context::cancel_timer` → `Scheduler::cancel` chỉ gỡ hẹn còn trong `live`, nên huỷ một hẹn cùng lô (trong lúc xử lý sự kiện trước nó) trả `false` và sự kiện **vẫn được giao**. Đường headless của engine (`Source::Timer` → `pop_next`) gỡ từng hẹn một nên huỷ ở đó có hiệu lực. `FakeHost::advance_to` + `Harness::fire_due` giống đường cửa sổ (cả lô) | unit `unconfirmed_blink_cancels_are_consumed_once_and_bounded`; `a_blink_timer_fired_in_the_same_batch_as_a_blur_never_reaches_the_app` (giờ của app và hẹn nhấp nháy cùng hạn, giờ của app bỏ focus, `FakeHost` trả `false` khi huỷ; app chỉ thấy giờ của nó); đột biến R8b |
| r8-3 | `truncate_to_max` (r6 trở đi) gọi `normalized(&self.text, self.max_len)`, mà `normalized` quét `is_control` cả chuỗi trước khi xét giới hạn: `set_text` không giới hạn quét chuỗi đã lọc lần thứ hai | `truncate_to_max` thoát ngay khi không có giới hạn và chỉ cắt grapheme (`first_graphemes`, dừng sau `max` grapheme) trên chữ **đã lọc**; `normalized` cắt bằng **một** lượt `first_graphemes` (bỏ `grapheme_count` cả chuỗi). Lượt quét điều khiển gom vào `has_controls` (đếm trong test) | unit `syncing_a_value_scans_for_controls_once_with_or_without_a_limit` (`set_text` 10.001 ký tự: đúng một lượt quét với `None`, `Some(5)`, `Some(20000)`; `with_max_len` trên chữ đã lọc: 0); đột biến R8c |
| r8-4 | Có preedit thì `frame_of` dựng lại tập đích (`hit_targets`: tách cả chuỗi đã chốt, hai `Vec`, `x_at` mỗi ranh giới) mỗi lần vẽ, kể cả khung nhấp nháy, dù bảng đã dùng lại | `preedit_targets`: dùng lại `Arc<HitTargets>` của khung **đã chốt** khi bảng cùng `Arc` (cùng chữ đã vẽ, kiểu chữ, thế hệ chữ), cấu trúc preedit (`shown`, `replaced`) bằng nhau **và** phần bị che của chuỗi đã chốt bằng nhau (khoá lưu trong `HitTargets`; chuỗi đã chốt = tiền tố của chữ đã vẽ + phần bị che + hậu tố, nên ba khoá xác định đủ đầu vào của `hit_targets`, hàm thuần). Chỉ khung đã chốt (vẽ thành công) được dùng lại, như bảng | props `preedit_targets_are_reused_exactly_when_their_inputs_match` (đếm lần dựng: cùng đầu vào 0, khác phần bị che 1, khác cấu trúc 1, kết quả bằng tập dựng từ đầu); thuộc tính 1 của `text_frames_match_the_grapheme_model` thêm `Arc::ptr_eq` cho tập đích; bench `preedit_redraw_bench` (ngân sách, mục Hiệu năng); đột biến R8d, R8e |
| r8-5 | Rustdoc module `text_input.rs`, đoạn "Hit-test", còn tả cách cũ (chọn ranh giới của chữ đã vẽ rồi quy đổi qua cấu trúc preedit) | Đoạn viết lại theo tập đích hiện hành (một bước `nearest` trên `TextFrame::targets`; không preedit: bảng; có preedit: ranh giới ngoài hẳn gạch chân + hai đầu vùng bị che; dùng lại giữa các khung); đoạn "Nhấp nháy" thêm r8-1, r8-2 | — |
| r8-6 | Merge commit `ad4cebd` còn `# Conflicts:` | Như r5-7, r6-6: **không** viết lại lịch sử đã đẩy; PM dùng thông điệp merge gọn | — |
| r9-1 | `CaretBlink` chỉ nhớ 8 hẹn huỷ chưa xác nhận, đầy thì bỏ cái cũ nhất: host giao id đó sau 9 lần huỷ chưa xác nhận thì `owns_timer` và `take_stale` đều sai, `Timer` tới app. Cùng lớp (kiểm bằng mã): hẹn nhấp đúp bị huỷ ở `rebuild` (`take_retired_timers`) và khi chuỗi nhấp bị cắt (`HostClickTimers::cancel`) cũng bỏ kết quả `cancel_timer`, nên `Timer` của hẹn nhấp đúp đã bắn cùng lô cũng tới app | **Hợp đồng engine ghim (`d27c7bf`), đã đọc mã:** `TimerId` là `u64` đếm tăng của `Scheduler`, "không tái sử dụng trong một `Scheduler`" (rustdoc của `TimerId`), một bộ đếm chung cho hẹn của app và của UI, không có không gian tên hay epoch; `Scheduler::cancel` trả `false` khi id lạ, đã huỷ, hoặc **đã bắn** (`take_due` gỡ cả lô khỏi `live`, `fire_due_timers` giao hết lô qua `dispatch_in_order`, chỉ dừng khi app thoát). Với hẹn do chính host cấp và chưa từng huỷ, `false` ⇒ hẹn ở lô đang giao và `Timer(id)` **sẽ** tới đúng một lần (hoặc vòng lặp kết thúc). Mỗi lô chỉ chứa hẹn tạo **trước** khi lô được lấy, và UI chỉ giữ ≤ 1 hẹn nhấp nháy, ≤ 1 hẹn nhấp đúp đang chờ, nên với engine ghim số huỷ chưa xác nhận còn chờ tại một thời điểm ≤ 2; trần 8 không bao giờ đầy với engine ghim, nhưng `UiHost` là trait mở và sai khi giao muộn hơn. **Chọn (a):** tập id chờ giao **không trần**, bị chặn bởi số sự kiện thật còn chờ: phần tử vào khi host trả `false`, ra khi sự kiện tới; (b) không làm được vì engine không cho không gian id hay epoch (`TimerId` mờ, thứ tự `Ord` không thuộc hợp đồng). **Một** đường huỷ: `dispatch::UiTimers::cancel` (dùng bởi `sync_blink`, tức mọi chuyển của `CaretBlink::sync`: đổi chủ, tắt, đổi chu kỳ, sửa chữ, cửa sổ mất focus; bởi `cancel_click`: chuỗi nhấp bị cắt và chuỗi của widget bị gỡ ở `rebuild`). `CaretBlink::stale`, `MAX_STALE_BLINKS`, `cancel_unconfirmed`, `take_stale` bị bỏ. Nhánh `Timer`: hẹn nhấp nháy đang sở hữu → đổi pha; `take_cancelled` → bỏ; `take_click` → hết hạn chuỗi; còn lại → app. Rustdoc `UiHost::cancel_timer` ghi hợp đồng mà `UiApp` dựa vào | `app::timer_model` (mô hình ngẫu nhiên, 240 ca × 120 bước, xem "Kiểm thử"); `twenty_unconfirmed_blink_cancels_and_a_retired_click_timer_are_all_consumed`; `a_blink_timer_fired_in_the_same_batch_as_a_blur_never_reaches_the_app` (giữ); đột biến R9a–R9e |
| r9-2 | Ô cam kết một dòng nhưng `.placeholder(..)` gán thẳng `text.into()` và cả hai đường vẽ đưa nguyên chữ gợi ý vào `TextPrimitive` (`"a\nb"` tới renderer có LF); value chỉ lọc `char::is_control`, nên U+2028 và U+2029 lọt qua (NEL U+0085, VT, FF là Cc nên đã bị lọc) | **Một** quy tắc `text_edit::single_line_text` (`breaks_single_line`: Cc ∪ ngắt bắt buộc UAX #14 BK/CR/LF/NL; ngoài Cc chỉ thêm U+2028, U+2029), dùng cho value (`normalized`, chèn), preedit (`single_line_preedit`, khoảng con trỏ ánh xạ sang chuỗi đã lọc) và chữ gợi ý (lọc ngay ở `TextInput::placeholder`, mượn khi sạch: chữ gợi ý không có getter công khai nên không vướng lý do của r5-4; một lượt quét chuỗi ngắn mỗi lần dựng). **Loại**, không thay bằng khoảng trắng: giữ quy tắc cũ (`"a\nb"` → `"ab"`, các test r1/r4), `max_len` đếm trên chuỗi đã lọc và chỉ số preedit ánh xạ thẳng | `tests/text_input_paint.rs`: `line_breaks_in_the_value_and_placeholder_never_reach_the_renderer` (cả đường `paint` công khai và `UiApp`), `line_breaks_in_a_preedit_never_reach_the_renderer`, `random_specs_draw_the_same_text_and_colors_on_both_paths` (bảng chữ thêm CR, VT, FF, NEL, U+2028, U+2029; chữ gợi ý ngẫu nhiên; preedit ngẫu nhiên qua `UiApp`; mọi chữ tới renderer kiểm bằng oracle liệt kê tay); `tests/text_edit.rs`: `random_commands_keep_invariants` (chèn và preedit có ngắt dòng; chuỗi, hiển thị, preedit một dòng); unit `single_line_text_drops_controls_and_every_mandatory_break`; đột biến R9f–R9h |
| r9-3 | Rustdoc của `normalized` nói `TextEditState::with_max_len` gọi nó; thực tế `truncate_to_max` gọi `first_graphemes` (và test yêu cầu `with_max_len` không quét) | Rustdoc sửa: `new`, `set_text`, `display_value` gọi `normalized`; `with_max_len` nhận chuỗi đã lọc nên chỉ cắt, qua cùng `first_graphemes` | — (tài liệu) |
| r9-4 | Merge commit `ad4cebd` còn `# Conflicts:` | Như r8-6: **không** viết lại lịch sử; PM dùng thông điệp merge sạch | — |

**Kiểm tra theo thuộc tính (r6, đóng lớp lỗi).** Bảy vòng review của cùng khu vực (`TextFrame`, ánh xạ preedit/con trỏ,
bảng `CaretStops`) đều thuộc **một lớp**: trường hợp biên Unicode/preedit (grapheme ghép qua biên preedit, dấu tổ hợp
đứng đầu, emoji ZWJ, cờ, ký tự rộng khác nhau, bảng đo sai hợp đồng). `widgets/text_input/props.rs` đóng lớp đó bằng mô
hình tham chiếu thay cho ví dụ: PRNG `SplitMix64` tự viết, seed cố định, 3000 trường hợp mỗi thuộc tính, không thêm phụ
thuộc. Oracle không dùng bộ tách của engine: bộ tách grapheme viết riêng cho bảng chữ thử (GB9, GB11, GB12/13; bảng chữ
không có ký tự mà luật khác áp dụng) và hoành độ mô hình = tổng bề rộng ký tự; test riêng kiểm oracle khớp bộ tách của
crate trên bảng chữ. Thuộc tính: (1) bảng có đúng ranh giới oracle, hữu hạn, ≥ 0, không giảm, dùng lại khi chữ không đổi;
(2) gạch chân = dãy grapheme nhỏ nhất phủ preedit, rộng > 0 khi các grapheme đó có bề rộng; (3) con trỏ IME trong gạch
chân, ở hai đầu đúng hai đầu; không preedit: đúng ranh giới con trỏ, vùng chọn đúng hai đầu; (4) vùng IME hữu hạn, trong
`bounds` và cửa sổ; (5) (r7, thay "nhấn cho một ranh giới bất kỳ") tập đích của khung bằng từng điểm tập đích của mô
hình tham chiếu, và nhấn ở mọi hoành độ mẫu cho **đúng** byte của mô hình (xem hàng r7-2); (6) `MeasureCaret` với `stops` hợp lệ/không hợp lệ không panic và trả
đúng theo rustdoc. Mọi bản đo: mô hình, `MeasureCaret` thật, và host sai hợp đồng (NaN, vô cực, âm, thiếu/thừa phần tử).
Test tự kiểm độ phủ: > 1/4 trường hợp có preedit, > 1/50 có biên preedit nằm giữa một grapheme của chữ đã vẽ.

## Trạng thái khung đã vẽ (`TextFrame`, r4)

| Trạng thái | Tạo khi | Ai đọc | Xoá / thay khi |
|---|---|---|---|
| Khung chờ (biến tạm `pending` trong `redraw`) | `compute_text_frames`, ngay trước `paint_tree`, **một lần** mỗi lần vẽ; không đổi runtime | chỉ `paint_tree` (chữ, vùng chọn, gạch chân, con trỏ) | hết lần vẽ: thành khung đã chốt nếu vẽ thành công, bị bỏ nếu vẽ lỗi |
| Khung đã chốt (`UiApp::text_frames`) | `commit_text_frames` **sau** `paint_tree` thành công (cùng chỗ chốt khung của tab); vẽ lỗi: chốt rỗng | `TextFrames::hit` (nhấn, kéo), `report_text_ime` (vùng IME), `compute_text_frames` lần sau (dùng lại bảng) | lần vẽ kế (khung mới, hay rỗng nếu lỗi); không bao giờ sửa tại chỗ |
| Lần sửa từ sau lần vẽ (`TextFrames::edits`, `Splice`) | `respond`, sau mỗi lệnh đổi chuỗi đã chốt của ô (`text_changed`) | `TextFrames::hit` | cùng khung khi chốt khung mới; thành `None` (bỏ nhấn/kéo tới khung kế) khi lần sửa không khớp vùng suy từ lệnh hay quá 4.096 lần |
| Bảng vị trí con trỏ (`CaretStops`, `Arc`) | `frame_of` khi chữ đã vẽ, kiểu chữ hay thế hệ font khác khung đã chốt trước (một lời gọi `caret_positions`) | khung chứa nó (hit-test, con trỏ, vùng chọn, gạch chân, độ lệch cuộn) | khi không còn khung nào giữ |
| Bề rộng đoạn (`UiApp::segment_widths`, chỉ đường mặc định) | `CachedMeasureCaret` khi dựng bảng | `CachedMeasureCaret` | thế hệ font đổi (bỏ hết); sau một lần dựng mà tổng quá 16.384 đoạn: chỉ giữ đoạn của chuỗi vừa dựng |
| Độ lệch cuộn ngang (`WidgetState::text_scroll_x`) | `commit_text_frames` (setter `set_text_scroll_x`), từ khung đã chốt | `frame_of` lần sau (cuộn tối thiểu) | khung mới được chốt |

## Quyết định (lệch đặc tả, cần PM xem)

1. **`Context::layout_text` không có ở engine được ghim** (`d27c7bf`; đã kiểm bằng `git show d27c7bf:...`: `Context` không
   lộ `TextSystem`, chỉ có `measure_text`). E-TXT1 chưa vào rev đang ghim, nên `Context` dùng bản mặc định
   `MeasureCaret` trên `measure_text`. Test hợp đồng `context_layout_text_*` (đặc tả: "sau bump") **chưa** viết.
   r4 kiểm lại: `origin/main` của engine cũng là `d27c7bf`, không nhánh nào có `Context::layout_text`. Yêu cầu r4-1 "nối
   `layout_text` vào đường mặc định của `Context`/`UiHost`" **không làm được** mà không bump engine (cấm đổi
   `Cargo.toml`/`Cargo.lock`); thay vào đó đường mặc định dựng bảng bằng `measure_text` theo đoạn có nhớ đệm (r4-1).
   Khi bump: cài `UiHost::caret_metrics` cho `Context` bằng một `layout_text` mỗi bảng, đọc mọi vị trí con trỏ trong
   **một lượt** qua bố cục (không gọi `caret_rect` từng ranh giới: hàng `engine-layout` của bench cho thấy cách đó O(n²)).
2. `UiHost::caret_metrics` trả `Option<&mut dyn CaretMetrics>` (đặc tả: `&mut dyn CaretMetrics`) và có mặc định `None`:
   không phá host ngoài crate đang cài `UiHost`, và cho `UiApp` một chỗ duy nhất chọn bản đo (`with_caret_metrics`).
3. Kiểu chữ theo `Element::text_role` như mọi widget có chữ, không có trường `role` riêng trong `TextInput`.
4. `set_ime_allowed` (E-TXT5): UI không tắt IME chỉ vì focus rời ô nhập, vì widget "app đóng vai" (terminal) nhận IME
   qua chuyển tiếp và UI không biết nó có cần IME không. **Từ ui#66** có một ngoại lệ: một phiên soạn của ô nhập bị ngắt
   thì `UiApp` tắt ở sự kiện đó và bật lại ở sự kiện kế (mục "Phiên soạn bị ngắt").
5. Vùng IME báo ở **cuối khung vẽ** (sau khi khung đã vẽ được tính), không ngay trong sự kiện sửa chữ: mỗi sửa chữ xin một
   khung, nên host nhận vùng mới trong cùng lượt sự kiện → khung.
6. r4 (thay "chỉ ô đang focus được đo mỗi khung" của r1–r3): mỗi ô có bảng vị trí con trỏ, đo **một lần mỗi lần chữ đã
   vẽ đổi** (khung đầu: mọi ô một lần; sau đó chỉ ô có chữ đổi). Khung không đổi chữ (nhấp nháy, di chuyển con trỏ, đổi
   focus, nhấn, kéo) không đo. `CaretMetrics` đổi API (`caret_x`/`hit_test`/`selection_rects` → `caret_positions`):
   API `Experimental:` chưa phát hành, không có host ngoài nào cài nó.

## Giới hạn

- Nhấp đúp chọn từ, nhấp ba chọn hết: chưa làm.
- Nhấn chuột lúc đang có preedit: một bước trên tập đích của khung (nhấn trên gạch chân: về đầu hay cuối vùng bị thay);
  preedit bị huỷ bởi `SetCaret` như mọi lệnh của U8a. Ranh giới đã chốt mà preedit ghép vào (nằm dưới gạch chân, như
  byte 0 của `a` khi preedit là U+0301 ngay sau nó, hay cuối `👩` khi preedit `👨` + ZWJ đứng trước nó) **không** đặt
  được bằng chuột cho tới khi preedit kết thúc.
- Nhấn/kéo tới trước khung vẽ lại sau một lần sửa không suy được vùng, sau hơn 4.096 lần sửa, hay khi lần vẽ cuối lỗi:
  bị **bỏ** (không đoán); khung kế dùng lại được.
- **Hiệu năng với engine được ghim** (r4, số ở mục "Hiệu năng"): hit-test không còn đo chữ; chi phí đo dời sang việc
  dựng bảng khi chữ đổi. `Context` chỉ có `measure_text`, nên bảng của đường mặc định là n lần đo **chuỗi ngắn** (≤ 32
  grapheme mỗi đoạn), nhớ theo đoạn: dựng lần đầu (hay sau khi font đổi) tỉ lệ với n, gõ một chữ đo lại đoạn chứa nó.
  Hướng sửa tận gốc vẫn là E-TXT1 (quyết định 1).
- Đo con trỏ bằng `measure_text` theo đoạn: không tính kerning/shaping **qua ranh giới đoạn** (sau khoảng trắng, hay
  mỗi 32 grapheme trong một từ quá dài) và giữa các tiền tố trong đoạn; chưa hỗ trợ chữ hai chiều. Bộ nhớ đệm đoạn có
  chặn: ≤ max(16.384, số đoạn của chuỗi vừa dựng) + số đoạn của một lần dựng.
- Vùng IME chỉ báo khi có ô nhập đang focus; vùng cũ không bị xoá khi ô mất focus (engine không có lệnh xoá vùng).
- Ô không focus luôn hiện từ đầu chuỗi (độ lệch cuộn về 0 khi mất focus).
- `keyboard.rs` vẫn ghép `TextInput` với lần nhấn theo phỏng đoán "phím có thể sinh chữ" của U6, chưa đọc `Key::text`.
- Ô bị cuộn khuất hoàn toàn mất focus (chính sách vùng rỗng của U6/U7, không đổi ở WP này).
- Chốt chặn phạm vi modal ở cổng (`canvas_in_scope` trong `text_input_event`) là **thừa** với các đường công khai: định
  tuyến đã lọc (focus rời ô nền, capture bị bỏ khi modal mở). Đột biến M7 bỏ nó vẫn xanh; giữ lại cho cùng luật với canvas.

## Kiểm thử

- `tests/text_input.rs` (42 test sau r4): gõ "Việt Nam" qua `Key{text}` + `TextInput` và qua `ImePreedit` + `TextInput`;
  Backspace/Delete/mũi tên theo grapheme (NFD, emoji ZWJ); CR/LF bị lọc; lặp phím; Ctrl+←/→, Shift chọn, Ctrl+A; chuột
  đặt con trỏ, kéo chọn, Shift+nhấn; vùng IME hữu hạn = hộp con trỏ, sau cuộn ngang, trong `ScrollView` (cuộn vào tầm nhìn
  khi Tab, theo con lăn), ô rộng hơn cửa sổ; nhấp nháy (hẹn chỉ khi focus và cửa sổ focus, 0 hẹn khi không, không dựng lại
  view, sửa chữ không rò hẹn); Enter → `on_submit`; Esc trong modal → `on_cancel` hoặc `on_dismiss`; modal chặn phím, IME,
  chuột tới ô nền; giá trị điều khiển ngắn lại kẹp con trỏ; app từ chối; app trả lại cùng giá trị không lặp; `max_len`;
  vô hiệu; hook `caret_metrics` của host lái vẽ, hit-test, vùng IME; viền ≥ 3:1 và vòng focus 2 dp; `audit_text_sizes`,
  `audit_targets` không lỗi; golden `tests/golden/text_input/{empty_placeholder,text_selection,preedit_underlined}.txt`.
- `tests/text_input_model.rs`: mô hình tham chiếu viết tay (chuỗi theo danh sách grapheme, con trỏ, điểm neo, preedit,
  focus, modal), 160 kịch bản × 60 bước, SplitMix64 hạt cố định; so chuỗi đã chốt, số `on_change`, chữ đang vẽ, vùng IME
  sau **mỗi** bước. Thao tác: gõ phím, chữ độc lập, preedit có/không con trỏ, huỷ preedit (rỗng, `ImeDisabled`),
  Backspace, Delete, ←/→/Home/End ± Shift, Ctrl+A, app đổi giá trị giữa chừng, rời ô và quay lại, mở modal và đóng bằng Esc.
- `tests/text_input_model.rs`: thêm (r2) `random_trees_with_inputs_beside_the_window_keep_the_ime_area_in_the_window`: 160 cây ngẫu nhiên
  (cửa sổ, lệch ngang/dọc, ô trong/ngoài `ScrollView`) × 40 bước, vùng IME hữu hạn và trong cửa sổ sau mỗi bước.
- `tests/text_input_paint.rs` (15 test, sửa r1): hai đường vẽ (`paint` công khai không có state soạn thảo, và `UiApp`) cho
  cùng chữ và màu: ký tự điều khiển, `max_len` ở ranh giới grapheme (NFD tiếng Việt, ZWJ, cờ), màu chữ/gợi ý/con trỏ/gạch
  chân/vùng chọn/viền theo nền hiệu lực trên 6 nền × 2 theme, `.color(..)` tường minh, vô hiệu mờ đúng một lần, audit
  tương phản; so sánh ngẫu nhiên 300 ô (SplitMix64).
- Unit (`widgets/text_input.rs`): vùng IME (thấy được, khuất 4 hướng, không hữu hạn), `CaretBlink`, `MeasureCaret`.
- `tests/bench_text_input.rs` (r4): bốn test xác định (bảng đo một lần mỗi lần chữ đổi, không theo khung hay số ô; nhấp
  nháy đúng một khung, không dựng lại view, không đo; bảng mặc định đo O(n) ký tự; gõ ở cuối chuỗi dài chỉ đo đoạn mới)
  và hai bench `#[ignore]` (`text_input_bench`, `hit_test_bench`). Bỏ (r4): `caret_measuring_per_frame_does_not_grow_with_the_number_of_inputs`,
  `default_hit_test_measures_logarithmically_many_times` (hit-test không còn đo).
- `tests/text_input_stale_frame.rs` (3 test): hit-test khi state đổi mà chưa vẽ lại (`Harness::send_before_redraw`):
  bảng 8 trạng thái × {nhấn, kéo, nhả} (r3, kỳ vọng không đổi) và mô hình ngẫu nhiên viết lại ở r4 (hàng r4-2).
- Unit (r3 còn giữ): `grapheme_around_matches_the_whole_string_segmentation`. Bỏ ở r4 cùng `map_painted_byte` và
  hit-test đo chữ: `map_painted_byte_examples`, `map_painted_byte_lands_on_a_current_boundary_outside_unpainted_text`,
  `default_hit_test_matches_a_linear_scan`, `measure_caret_counts_trailing_spaces_and_hit_tests_to_the_nearest_boundary`
  (khoảng trắng cuối nay nằm trong `segmented_measure_caret_matches_prefix_widths`).
- Unit (r4): xem cột "Test" của các hàng r4 ở bảng "Phát hiện → bất biến → test".
- `tests/text_input.rs` (r4): `blurring_and_refocusing_the_same_input_in_one_batch_cancels_the_preedit`,
  `a_failed_paint_commits_no_text_frame_for_clicks_or_the_ime_area`.
- `invalidation.rs`: hàng mới của bảng (xem trên).
- r5: `tests/text_input.rs`: `a_press_that_placed_no_caret_does_not_drag_select_after_the_paint_recovers`,
  `a_theme_with_a_new_positive_blink_period_reschedules_the_pending_blink`; unit (`widgets/text_input.rs`):
  `a_press_on_a_preedit_goes_to_the_end_of_the_replaced_range_nearer_on_screen`,
  `a_new_positive_period_reschedules_the_pending_blink`; oracle chặt hơn ở
  `the_default_caret_table_measures_linearly_many_characters`.
- r6: `tests/text_input.rs`: `a_preedit_merged_with_a_committed_combining_mark_underlines_the_whole_grapheme`,
  `replacing_the_host_caret_metrics_after_a_frame_remeasures_the_same_text`; unit (`app.rs`):
  `a_rerun_reports_the_same_ime_area_and_cursor_to_the_new_host`; unit (`widgets/text_input.rs`):
  `measure_caret_returns_nothing_for_invalid_stops_and_never_panics`; thuộc tính (`widgets/text_input/props.rs`):
  `the_oracle_segmentation_matches_the_crate_on_the_alphabet`, `measure_caret_never_panics_and_answers_by_the_validity_of_stops`,
  `text_frames_match_the_grapheme_model`.
- r7: unit (`widgets/text_input.rs`): `a_press_on_a_preedit_merged_with_the_grapheme_before_stays_on_the_replaced_range`,
  thêm ca 14,5/13,5 dp ở `a_press_on_a_preedit_goes_to_the_end_of_the_replaced_range_nearer_on_screen` (ca cũ "nhấn ở
  ký tự 2 của `a界ad`" đổi 1 → 3: điểm 15 dp gần cuối gạch chân (21) hơn đầu (7); hai bước từng cho 1); thuộc tính
  (`props.rs`): `hit_tests_on_merged_and_replacing_preedits_match_hand_computed_targets` (9 ca cố định), thuộc tính 5
  của `text_frames_match_the_grapheme_model` viết lại; `tests/text_input_stale_frame.rs`: mô hình một bước.
- r8: `tests/text_input.rs`: `the_first_frame_of_a_modal_shows_its_caret_while_the_background_caret_is_hidden`,
  `a_blink_timer_fired_in_the_same_batch_as_a_blur_never_reaches_the_app`; unit (`widgets/text_input.rs`):
  `unconfirmed_blink_cancels_are_consumed_once_and_bounded`; unit (`text_edit.rs`):
  `syncing_a_value_scans_for_controls_once_with_or_without_a_limit`; thuộc tính (`props.rs`):
  `preedit_targets_are_reused_exactly_when_their_inputs_match`, thuộc tính 1 của `text_frames_match_the_grapheme_model`
  kiểm thêm tập đích dùng lại (`Arc::ptr_eq`); bench `preedit_redraw_bench` (`#[ignore]`, có ngân sách).
- r9: mô hình (`src/app/timer_model.rs`): `internal_timers_never_reach_the_app_under_any_cancel_race`: host
  `RaceHost` giữ đúng hợp đồng `cancel_timer` của engine ghim (id duy nhất từ `Scheduler` thật; huỷ một hẹn đang chờ có
  thể gặp "đã bắn cùng lô" với xác suất 0 %, 30 %, 100 % theo ca: trả `false`, sự kiện vào lô chờ giao; sự kiện giao đúng
  một lần, thứ tự bất kỳ, sớm hay muộn, xen giữa mọi thao tác); thao tác ngẫu nhiên: Tab, `UiCx::focus`/`blur`, gõ, nhấp
  nút (hẹn nhấp đúp), nhấp ô, gỡ/thêm ô và nút, vô hiệu ô, đổi chu kỳ (cả 0), cửa sổ mất/được focus, app hẹn/huỷ giờ của
  nó, bắn một lô, giao một sự kiện, vẽ. Sau **mỗi** bước so với mô hình tham chiếu: `Timer` tới app đúng bằng dãy giờ của
  app đã giao; tập huỷ chưa giao của UI **bằng** tập hẹn nội bộ trong lô chờ giao mà host đã trả `false`; giao hẹn nhấp
  nháy đã huỷ không đổi pha, không xin/huỷ hẹn, không dựng lại `view`, giao hẹn đang sở hữu thì đổi pha; ≤ 1 hẹn nhấp
  nháy, ≤ 1 hẹn nhấp đúp đang chờ. Test tự kiểm độ phủ: đỉnh của tập > 8. Ca cố định
  `twenty_unconfirmed_blink_cancels_and_a_retired_click_timer_are_all_consumed`. Unit `unconfirmed_blink_cancels_are_consumed_once_and_bounded`
  bị **bỏ** (nó khoá chính hành vi bỏ id cũ). Một dòng: xem hàng r9-2.

### Đột biến (home1, mỗi đột biến chạy `--lib --test text_input --test text_input_model`, rồi hoàn lại)

| # | Đột biến | Test đỏ |
|---|---|---|
| M1 | chèn `Key::Character` khi nhấn phím (đường chữ thứ hai) | 4 (gồm mô hình) |
| M2 | `on_change` cả khi preedit đổi | 4 (gồm mô hình) |
| M3 | mất focus không huỷ preedit | 2 (gồm mô hình) |
| M4 | bỏ đồng bộ `value` khi dựng lại | 30 |
| M5 | không huỷ hẹn nhấp nháy cũ | 3 |
| M6 | vùng IME không cắt/kẹp | 3 |
| M7 | bỏ `canvas_in_scope` ở cổng của ô | **0** (chốt chặn thừa, xem Giới hạn) |
| M8 | hẹn nhấp nháy cả khi cửa sổ mất focus | 2 |

Sửa r1 (home1, mỗi đột biến chạy `--test text_input_paint --test text_input_model`, rồi hoàn lại):

| # | Đột biến | Test đỏ |
|---|---|---|
| R1a | `paint` trực tiếp vẽ `spec.value` thô | 7 |
| R1b | chữ luôn `on_surface` | 7 |
| R1c | bỏ qua `.color(..)` | 1 |
| R1d | chữ gợi ý luôn `text_secondary` | 2 |
| R1e | viền luôn `outline`, vùng chọn luôn `selection` | 2 |
| R1f | nền hiệu lực luôn là nền tổ tiên (bỏ nền riêng của ô) | 7 |

Sửa r2 (home1, đột biến chạy `--lib --test text_input --test text_input_model`, rồi hoàn lại):

| # | Đột biến | Test đỏ |
|---|---|---|
| R2a | `layouts::intersect` trở lại giao cũ (gốc = `max` của hai gốc, kể cả khi rời nhau) | 5: ba unit (`ime_bounds_of_a_region_disjoint_from_the_window_is_empty_inside_the_window`, `ime_area_of_content_outside_the_window_stays_in_the_window`, `intersect_of_disjoint_rects_is_an_empty_rect_inside_the_first`), `an_input_whose_content_is_outside_the_window_keeps_the_ime_area_inside_the_window`, `random_trees_with_inputs_beside_the_window_keep_the_ime_area_in_the_window` (kịch bản 5: vùng IME ở x = 175 trong cửa sổ rộng 173) |

Sửa r3 (home1, đột biến chạy `--lib --test text_input_stale_frame` (R3a thêm `--test text_input --test text_input_model`), rồi hoàn lại):

| # | Đột biến | Test đỏ |
|---|---|---|
| R3a | hit-test đo chuỗi của state như cũ (`let painted = current;` trong `hit`) | 3: cả ba test của `text_input_stale_frame.rs` (ví dụ "state dài hơn (chèn cuối)": nhấn ở ký tự 40 trên `abcd` cho 6 trong `abcdxy`; mô hình: con trỏ 4 trong `ệa` khi chưa vẽ gì). `--lib`, `text_input`, `text_input_model` vẫn xanh (không có khung cũ) |
| R3b | bỏ điều kiện `s > 0` của nhánh hậu tố (cuối chữ đã vẽ luôn về cuối chuỗi hiện tại) | 2 unit: `map_painted_byte_examples` (`abcd` → `ABCDX` tại 4 cho 5), `map_painted_byte_lands_on_a_current_boundary_outside_unpainted_text` (`a` → `e` tại 1 cho 1, p 0, s 0). `text_input_stale_frame` không chạy ở lần này (cargo dừng ở binary đỏ đầu tiên) |

Sửa r4 (home1, mỗi đột biến trên một bản sao của cây, `cargo test -p macon-ui --no-fail-fast` với các target ghi
trong cột; không hoàn lại gì trong worktree):

| # | Đột biến | Target | Test đỏ |
|---|---|---|---|
| R4a | `TextFrames::hit` trở lại quy tắc tiền tố chung (bỏ cấu trúc preedit và lần sửa: vị trí ≤ tiền tố chung giữ, còn lại về cuối tiền tố) | `--lib --test text_input_stale_frame` | 6: unit `repeated_letters_around_a_preedit_map_through_the_structure`, `a_preedit_over_a_selection_maps_to_the_ends_of_the_replaced_range`, `a_press_on_a_stale_frame_follows_the_recorded_edits`; cả ba test của `text_input_stale_frame.rs` (gồm mô hình `random_typing_preedit_and_clicking_on_stale_frames_follow_the_painted_structure`) |
| R4b | chốt khung chờ cả khi vẽ lỗi (`let text_frames = pending;`) | `--test text_input` | 1: `a_failed_paint_commits_no_text_frame_for_clicks_or_the_ime_area` |
| R4c | `set_focus` không huỷ preedit (`if false && composing`) | `--lib --test text_input --test text_input_model` | 3: `blur_cancels_the_preedit_and_emits_nothing`, `blurring_and_refocusing_the_same_input_in_one_batch_cancels_the_preedit`, `random_sequences_match_the_reference_model` |
| R4d | hit-test bỏ quy tắc dãy trùng (`partition_point(v <= x)`, trả `bytes[after - 1]`) | `--lib` | 2: `hit_test_prefers_the_smallest_boundary_of_equal_positions_and_the_earlier_on_ties`, `hit_test_matches_a_linear_scan_on_tables_with_repeats` |
| R4e | `classify` đọc `value` thô thay cho chữ hiển thị (`max_len` lại thành "không bit nào") | `--lib` | 2: `every_row_of_the_table_classifies_as_expected`, `classification_is_symmetric` |

Sửa r5 (home1, mỗi đột biến trên một bản sao của cây ngoài worktree, `cargo test -p macon-ui --locked --no-fail-fast
--lib --test text_input`):

| # | Đột biến | Test đỏ |
|---|---|---|
| R5a | nhánh `Drag` của `respond` bỏ điều kiện `text_drag` (`Some(armed) if armed == id` → `_`) | 1: `a_press_that_placed_no_caret_does_not_drag_select_after_the_paint_recovers` (`--lib` xanh) |
| R5b | `to_committed` so byte như cũ (`b − đầu ≤ cuối − b`) | 1: `a_press_on_a_preedit_goes_to_the_end_of_the_replaced_range_nearer_on_screen` (`text_input` xanh) |
| R5c | `sync` bỏ qua chu kỳ đổi (`if false && …`) | 2: `a_new_positive_period_reschedules_the_pending_blink`, `a_theme_with_a_new_positive_blink_period_reschedules_the_pending_blink` |

Sửa r6 (home1, mỗi đột biến trên bản sao của cây ở home1, `cargo test -p macon-ui --locked --no-fail-fast` với target
ghi trong cột, rồi hoàn lại; không đổi gì trong worktree). `props` = `widgets::text_input::props::text_frames_match_the_grapheme_model`
trừ khi ghi khác. Kiểm tra theo thuộc tính bắt **cả bảy** đột biến của khung/bảng (R6a–R6g); R6f chỉ nó bắt.

| # | Đột biến | Target | Test đỏ |
|---|---|---|---|
| R6a | `x_in` luôn lùi về ranh giới ≤ (lỗi r6-1 cũ: `if false`) | `--lib --test text_input` | 2: `a_preedit_merged_with_a_committed_combining_mark_underlines_the_whole_grapheme`, `props` |
| R6b | `x_ceil` lấy ranh giới **sau** (`b <= byte`) | `--lib` | 3: `props`, `a_preedit_over_a_selection_maps_to_the_ends_of_the_replaced_range`, `a_press_on_a_preedit_goes_to_the_end_of_the_replaced_range_nearer_on_screen` |
| R6c | `valid_stops` luôn đúng (`true \|\| …`) | `--lib` | 2: `measure_caret_never_panics_and_answers_by_the_validity_of_stops` (props), `measure_caret_returns_nothing_for_invalid_stops_and_never_panics` |
| R6d | `from_parts` cho hoành độ giảm/âm (`x` thay `x.max(last)`) | `--lib` | 2: `props`, `caret_stops_are_finite_nonnegative_and_nondecreasing` |
| R6e | `ime_area` không cắt vào `bounds` | `--lib` | 2: `props`, `ime_area_of_content_outside_the_window_stays_in_the_window` |
| R6f | `hit` không kẹp về ranh giới grapheme (`snapped = byte`) | `--lib` | 1: `props` |
| R6g | `to_committed` sau preedit dịch theo **đầu** vùng bị thay | `--lib` | 3: `props`, `a_preedit_over_a_selection_maps_to_the_ends_of_the_replaced_range`, `a_press_on_a_preedit_goes_to_the_end_of_the_replaced_range_nearer_on_screen` |
| R6h | `set_caret_metrics` không tăng thế hệ chữ (r6-2) | `--test text_input` | 1: `replacing_the_host_caret_metrics_after_a_frame_remeasures_the_same_text` |
| R6i | `begin_rerun` không gọi `host_replaced` (r6-3) | `--lib` | 1: `a_rerun_reports_the_same_ime_area_and_cursor_to_the_new_host` |
| R6j | `host_replaced` không quên vùng IME của canvas (r6-3) | `--lib` | 1: `a_rerun_reports_the_same_ime_area_and_cursor_to_the_new_host` |

Sửa r7 (home1, một lượt `python3` trên bản sao của cây ở home1: mỗi đột biến thay chuỗi trong
`widgets/text_input.rs`, chạy `cargo test -p macon-ui --locked --no-fail-fast --lib --test text_input --test
text_input_stale_frame`, rồi hoàn lại; không đổi gì trong worktree). Cả sáu bị bắt; `props` (thuộc tính 5 và ca cố
định) bắt cả sáu.

| # | Đột biến | Test đỏ |
|---|---|---|
| R7a | Đảo thứ tự: chọn ranh giới của chữ đã vẽ trước rồi mới quy đổi (`nearest` trên `stops`, rồi tìm đích ở hoành độ đó) | 3: `hit_tests_on_merged_and_replacing_preedits_match_hand_computed_targets`, `text_frames_match_the_grapheme_model`, `a_press_on_a_preedit_goes_to_the_end_of_the_replaced_range_nearer_on_screen` |
| R7b | Bỏ ràng buộc vùng: mọi ranh giới ngoài vùng bị thay đều là đích (`if x < x0` và `if x > x1` → `if true`) | 3: hai test `props` trên, `a_press_on_a_preedit_merged_with_the_grapheme_before_stays_on_the_replaced_range` |
| R7c | Tie sai: cách đều chọn điểm sau (`<=` → `<` trong `nearest`) | 7: hai test `props`, `a_press_on_a_preedit_goes_to_the_end_of_the_replaced_range_nearer_on_screen`, `a_press_on_a_preedit_merged_with_the_grapheme_before_stays_on_the_replaced_range`, `hit_test_matches_a_linear_scan_on_tables_with_repeats`, `hit_test_prefers_the_smallest_boundary_of_equal_positions_and_the_earlier_on_ties`, `random_typing_preedit_and_clicking_on_stale_frames_follow_the_painted_structure` |
| R7d | Bảng cũ: `hit` đọc thẳng bảng `stops` của chữ đã vẽ, không qua tập đích | 9: hai test `props`, 4 unit preedit (`a_preedit_over_a_selection_…`, `a_press_on_a_preedit_goes_…`, `a_press_on_a_preedit_merged_…`, `repeated_letters_around_a_preedit_…`), cả ba test của `text_input_stale_frame.rs` |
| R7e | Đầu trái gạch chân tính vào vùng ngoài (`x < x0` → `x <= x0`: grapheme rộng 0 ngay trước gạch chân thành đích) | 3: hai test `props`, `a_press_on_a_preedit_merged_with_the_grapheme_before_stays_on_the_replaced_range` |
| R7f | Cuối gạch chân lùi về ranh giới ≤ (`x_at(shown.end)` thay `x_in`) | 2: hai test `props` |

Sửa r8 (home1, một lượt: `patch -p1` từng đột biến trên bản sao của cây ở home1, `cargo test -p macon-ui --locked
--no-fail-fast --lib --test text_input`, rồi `patch -R`; không đổi gì trong worktree). Cả năm bị bắt.

| # | Đột biến | Test đỏ |
|---|---|---|
| R8a | `caret_phase` không đồng bộ nhấp nháy (bỏ `sync_blink`, đọc pha của chủ cũ) | 1: `the_first_frame_of_a_modal_shows_its_caret_while_the_background_caret_is_hidden` |
| R8b | nhánh `Timer` bỏ tiêu thụ hẹn đã huỷ (`false && take_stale`) | 1: `a_blink_timer_fired_in_the_same_batch_as_a_blur_never_reaches_the_app` (app nhận `Timer` của hẹn nhấp nháy) |
| R8c | `truncate_to_max` trở lại `normalized(&self.text, self.max_len)` (quét lại, không thoát sớm) | 1: `syncing_a_value_scans_for_controls_once_with_or_without_a_limit` |
| R8d | bỏ dùng lại tập đích (`previous.filter(\|_\| false)`) | 2: `preedit_targets_are_reused_exactly_when_their_inputs_match`, `text_frames_match_the_grapheme_model`; bench `preedit_redraw_bench` đỏ (p50 1,17 ms > 100 µs) |
| R8e | khoá bỏ phần bị che (`replaced_text`) | 1: `preedit_targets_are_reused_exactly_when_their_inputs_match` |

Sửa r9 (home1, một lượt: script `python3` thay chuỗi từng đột biến trên bản sao của cây ở home1, `cargo test -p macon-ui
--locked --no-fail-fast --lib --test text_input_paint --test text_edit --test text_input --test click_timer_budget`, rồi
hoàn lại; không đổi gì trong worktree). Cả tám bị bắt; mô hình `app::timer_model` bắt cả năm đột biến hẹn giờ.

| # | Đột biến | Test đỏ |
|---|---|---|
| R9a | `rebuild` bỏ kết quả huỷ hẹn nhấp đúp của widget bị gỡ (`take_click` rồi `host.cancel_timer` thẳng) | 2: `internal_timers_never_reach_the_app_under_any_cancel_race`, `twenty_unconfirmed_blink_cancels_and_a_retired_click_timer_are_all_consumed` |
| R9b | LRU 8: `UiTimers::cancel` đầy 8 thì bỏ một id | 2: hai test `timer_model` |
| R9c | nhánh `Timer` bỏ tiêu thụ (`false && take_cancelled`) | 3: hai test `timer_model`, `a_blink_timer_fired_in_the_same_batch_as_a_blur_never_reaches_the_app` |
| R9d | `sync_blink` gọi `host.cancel_timer` thẳng, bỏ kết quả (lỗi r8-2) | 3: như R9c |
| R9e | cắt chuỗi nhấp (`HostClickTimers::cancel`) bỏ kết quả | 1: `internal_timers_never_reach_the_app_under_any_cancel_race` |
| R9f | `placeholder` gán thẳng, không lọc | 2: `line_breaks_in_the_value_and_placeholder_never_reach_the_renderer`, `random_specs_draw_the_same_text_and_colors_on_both_paths` |
| R9g | value (`normalized`) chỉ lọc `char::is_control` | 4: hai test paint trên, `single_line_text_drops_controls_and_every_mandatory_break`, `syncing_a_value_scans_for_controls_once_with_or_without_a_limit` (đường lọc riêng không qua lượt quét đếm) |
| R9h | preedit chỉ lọc `char::is_control` | 4: `line_breaks_in_a_preedit_never_reach_the_renderer`, `random_specs_draw_the_same_text_and_colors_on_both_paths`, `random_commands_keep_invariants`, `single_line_text_drops_controls_and_every_mandatory_break` |

## Hiệu năng (bench `text_input_bench`, release, home1)

Cách đo: `cargo test --release -p macon-ui --test bench_text_input -- --ignored --nocapture`. Mỗi mẫu là một lần gõ
(`TextInput("y")` qua `Harness`: định tuyến, cổng, `on_message`, dựng lại `view`, layout, tính khung đã vẽ, vẽ, báo vùng
IME) hoặc một khung nhấp nháy (hẹn bắn → vẽ lại, không dựng lại). 20 lần khởi động, 200 mẫu. Đo chữ `FixedAdvanceMeasure`
(không font, không shaping), `MeasureCaret` mặc định. Thời gian chỉ in, không assert.

r4 (cùng máy, cùng bench; đường mặc định với bảng vị trí con trỏ và bộ nhớ đệm đoạn):

| Số ô | Ký tự trong ô focus | Gõ p50 | p95 | p99 | Nhấp nháy p50 |
|---|---|---|---|---|---|
| 1 | 100 | 37.87 µs | 48.20 µs | 61.69 µs | 4.18 µs |
| 1 | 1.000 | 79.33 µs | 89.93 µs | 95.75 µs | 3.73 µs |
| 1 | 10.000 | 451.06 µs | 509.23 µs | 548.16 µs | 4.76 µs |
| 50 | 100 | 284.51 µs | 296.06 µs | 375.52 µs | 61.93 µs |
| 50 | 1.000 | 330.24 µs | 382.28 µs | 402.81 µs | 63.66 µs |
| 50 | 10.000 | 714.77 µs | 787.76 µs | 823.61 µs | 65.10 µs |

r3 (trước khi có bảng):

| Số ô | Ký tự trong ô focus | Gõ p50 | p95 | p99 | Nhấp nháy p50 |
|---|---|---|---|---|---|
| 1 | 100 | 14.77 µs | 17.40 µs | 26.63 µs | 3.53 µs |
| 1 | 1.000 | 18.76 µs | 22.74 µs | 34.64 µs | 4.02 µs |
| 1 | 10.000 | 47.05 µs | 55.93 µs | 73.03 µs | 9.29 µs |
| 50 | 100 | 271.02 µs | 326.51 µs | 343.74 µs | 59.82 µs |
| 50 | 1.000 | 298.72 µs | 351.85 µs | 379.92 µs | 68.94 µs |
| 50 | 10.000 | 335.82 µs | 377.67 µs | 392.42 µs | 73.32 µs |

Gõ chậm hơn r3 (10.000 ký tự: 47 → 451 µs p50): mỗi lần chữ đổi bảng được dựng lại, O(n) (tách ranh giới grapheme, tra
bộ nhớ đệm từng đoạn), trong khi r3 chỉ đo hai tiền tố mỗi khung bằng bản đo giả rẻ (với font thật, r3 trả giá đó ở **mỗi**
khung và mỗi lần nhấn: mục dưới). Vẫn dưới 1 ms mỗi lần gõ với 50 ô và 10.000 ký tự. Nhấp nháy không đo (test xác
định) nên không đổi hay nhanh hơn. Chi phí theo số ô đến từ đường ống chung (dựng lại `view`, layout, vẽ cả cây). Phần GPU
(vẽ chữ thật, tải glyph): **chờ chạy ban đêm**.

### Hit-test, nhấn, kéo, gõ trên chuỗi dài (r4, bench `hit_test_bench`, release, home1)

Cách đo: `cargo test --release -p macon-ui --test bench_text_input -- --ignored --nocapture`. Chuỗi 1.000 / 10.000 /
100.000 grapheme chữ Việt **tổ hợp** (NFD; `ế` = `e` + U+0302 + U+0301): "lặp" (`Tiếng Việt ` lặp lại) và "đa dạng" (âm
tiết ngẫu nhiên: phụ âm đầu, nguyên âm có dấu phụ, dấu thanh, phụ âm cuối; hầu hết các từ khác nhau). Cột:

- "bảng": **một** lời gọi `caret_positions` dựng cả bảng, gọi thẳng bản đo **không** có bộ nhớ đệm đoạn (chi phí khi
  chữ đổi lần đầu hay khi font đổi);
- "gõ": `TextInput("y")` ở cuối qua `Harness` + khung vẽ lại (dựng lại `view`, bảng mới qua bộ nhớ đệm đoạn của `UiApp`);
- "hit": nhấn qua `Harness::send_before_redraw` (định tuyến, `TextFrames::hit` trên bảng của khung đã chốt, `SetCaret`,
  **không** vẽ lại) — đúng đường thật của một lần nhấn, không phải gọi thẳng một hàm;
- "nhấn": nhấn + nhả qua `Harness::send` (kèm khung vẽ lại); "kéo": một lần rê khi giữ nút + khung vẽ lại.

Mẫu 200 / 50 / 10 theo độ dài ("bảng": tối đa 20), 3 lần khởi động. Hàng:

- `fixed`, `engine-measure`: **đường mặc định** của `UiApp` (`Harness` chỉ cài `TextMeasure`, không `caret_metrics`), đo
  bằng `FixedAdvanceMeasure` và bằng `TextSystem::measure` của engine với font hệ thống (đúng việc `Context::measure_text`
  làm: `Context` của engine ghim chỉ uỷ quyền cho hàm này, nên đây là đường của `Context` chạy headless);
- `engine-layout`: hook `UiHost::caret_metrics` với bản đo của bench dựng trên **một** `TextSystem::layout_text` mỗi bảng
  rồi `TextLayout::caret_rect` tại mỗi ranh giới.

| Bản đo | Chữ | Grapheme | bảng p50 | gõ p50 | p95 | **hit p50** | p95 | p99 | nhấn p50 | p95 | kéo p50 | p95 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| fixed | lặp | 1.000 | 129 µs | 118 µs | 141 µs | 21 µs | 22 µs | 38 µs | 29 µs | 33 µs | 22 µs | 38 µs |
| fixed | lặp | 10.000 | 801 µs | 717 µs | 789 µs | **151 µs** | 176 µs | 194 µs | 166 µs | 184 µs | 147 µs | 172 µs |
| fixed | lặp | 100.000 | 8.28 ms | 6.53 ms | 6.95 ms | 1.44 ms | 1.46 ms | 1.46 ms | 1.57 ms | 1.69 ms | 1.48 ms | 1.55 ms |
| fixed | đa dạng | 1.000 | 83 µs | 137 µs | 155 µs | 20 µs | 25 µs | 39 µs | 28 µs | 43 µs | 24 µs | 28 µs |
| fixed | đa dạng | 10.000 | 827 µs | 1.16 ms | 1.21 ms | **159 µs** | 196 µs | 207 µs | 171 µs | 198 µs | 163 µs | 188 µs |
| fixed | đa dạng | 100.000 | 8.35 ms | 10.57 ms | 11.52 ms | 1.68 ms | 1.81 ms | 1.81 ms | 1.66 ms | 1.72 ms | 1.70 ms | 1.85 ms |
| engine-measure | lặp | 1.000 | 209 µs | 99 µs | 125 µs | 20 µs | 25 µs | 38 µs | 29 µs | 35 µs | 21 µs | 37 µs |
| engine-measure | lặp | 10.000 | 2.13 ms | 689 µs | 796 µs | **142 µs** | 182 µs | 201 µs | 155 µs | 175 µs | 147 µs | 177 µs |
| engine-measure | lặp | 100.000 | 21.47 ms | 6.51 ms | 6.59 ms | 1.40 ms | 1.49 ms | 1.49 ms | 1.57 ms | 1.72 ms | 1.49 ms | 1.63 ms |
| engine-measure | đa dạng | 1.000 | 264 µs | 142 µs | 176 µs | 20 µs | 35 µs | 40 µs | 28 µs | 34 µs | 23 µs | 38 µs |
| engine-measure | đa dạng | 10.000 | 45.84 ms | 1.27 ms | 1.36 ms | **159 µs** | 181 µs | 200 µs | 171 µs | 225 µs | 164 µs | 182 µs |
| engine-measure | đa dạng | 100.000 | 429 ms | 10.94 ms | 11.32 ms | 1.71 ms | 1.77 ms | 1.77 ms | 1.67 ms | 1.69 ms | 1.62 ms | 1.72 ms |
| engine-layout | lặp | 1.000 | 7.19 ms | 10.27 ms | 11.76 ms | 20 µs | 22 µs | 38 µs | 28 µs | 32 µs | 21 µs | 25 µs |
| engine-layout | lặp | 10.000 | 751 ms | 755 ms | 773 ms | 142 µs | 166 µs | 217 µs | 165 µs | 188 µs | 148 µs | 166 µs |

`engine-layout` "đa dạng" và 100.000: không đo (bảng của bản đo này là O(n²), xem dưới; lần chạy bị dừng để giải phóng
home1; bench nay in `SKIPPED` cho 100.000).

So với r3 (cùng máy): `engine-measure` 10.000 "lặp" hit p50 **42,56 ms → 142 µs**, nhấn 91 ms → 155 µs, kéo 91 ms → 147 µs.

**Ngân sách PM (hit-test ≤ 0,5 ms với 10.000 grapheme): ĐẠT trên đường mặc định thật** (`engine-measure`, đường của
`Context` với engine ghim): p50 142 µs ("lặp") / 159 µs ("đa dạng"), p99 ≤ 201 µs; cả nhấn/kéo kèm khung vẽ lại cũng
≤ 225 µs p95. Ghi chú trung thực:

- Cột "hit" là cả đường nhấn (định tuyến, tra bảng, `SetCaret`, đồng bộ state), không chỉ phép tìm nhị phân. Nó tăng
  **tuyến tính** theo độ dài (≈ 15 ns mỗi grapheme: 1,4–1,7 ms với 100.000) dù tra bảng là O(log n): phần tuyến tính nằm
  ở các bước còn lại của đường nhấn (sao chép/đồng bộ state soạn thảo, kiểm ranh giới của lệnh `SetCaret` ở lõi U8a), không
  ở việc đo chữ (test CI: nhấn và kéo đo 0 lần). Với 100.000 grapheme nhấn vượt 0,5 ms; ngân sách chỉ nêu 10.000.
- Chi phí đo dời sang **lúc chữ đổi**: dựng bảng lần đầu (hay khi font đổi) trên đường mặc định là 2,1 ms ("lặp") đến
  45,8 ms ("đa dạng") với 10.000 grapheme, 429 ms với 100.000 "đa dạng" (mỗi đoạn một lượt `measure_text` cho từng tiền tố
  trong đoạn). Gõ một chữ sau đó chỉ đo đoạn mới: 0,7–1,3 ms với 10.000, 6,5–11 ms với 100.000 (phần còn lại tuyến tính:
  dựng lại `view` sao chép chuỗi, tách ranh giới grapheme, tra bộ nhớ đệm từng đoạn).
- `engine-layout` (một `layout_text` mỗi bảng, rồi `TextLayout::caret_rect` mỗi ranh giới) là **O(n²)**: 7 ms với 1.000,
  751 ms với 10.000 (mỗi `caret_rect` duyệt bố cục). Bản cài cho `Context` khi có E-TXT1 phải đọc mọi vị trí con trỏ trong
  **một lượt** qua các cụm glyph của bố cục, không gọi `caret_rect` từng ranh giới.

### Vẽ lại khi đang có preedit (r8, bench `preedit_redraw_bench`, release, home1)

Cách đo: `cargo test --release -p macon-ui --test bench_text_input -- --ignored --nocapture preedit_redraw_bench`. Ô
10.000 grapheme chữ Việt tổ hợp (đường mặc định, `FixedAdvanceMeasure`), focus, preedit `việ` (3 grapheme) ở cuối; mỗi
mẫu một `Harness::render` (khung vẽ lại, không dựng lại `view`), 5 lần khởi động, 200 mẫu. **Assert** p50 ≤ 100 µs.

| Lượt | Tập đích | p50 | p95 | p99 |
|---|---|---|---|---|
| 1 | dùng lại | 6.54 µs | 6.66 µs | 6.92 µs |
| 2 | dùng lại | 7.54 µs | 7.72 µs | 8.01 µs |
| 1 | dựng lại mỗi khung (đột biến R8d) | 738 µs | 882 µs | 963 µs |
| 2 | dựng lại mỗi khung (đột biến R8d) | 1.17 ms | 1.57 ms | 1.65 ms |

Ngân sách 100 µs: ≈ 13–15 lần số đo khi dùng lại (dư cho máy CI chậm hơn), dưới 1/7 số đo khi dựng lại, nên bench đỏ
khi bỏ bộ nhớ đệm (lượt 2). Phần còn lại của khung (sao chép chữ hiển thị, so chữ đã vẽ với khung trước) là O(n)
`memcpy`/`memcmp`.

### Hit-test và kéo chọn (r3, lịch sử)

Trước r4 (hit-test đo tiền tố mỗi bước tìm nhị phân, cùng máy): `engine-measure` hit p50 1,14 ms / 42,56 ms / 506,58 ms với
1.000 / 10.000 / 100.000 grapheme; nhấn p50 với 10.000: 91,02 ms. Chi tiết ở lịch sử git của tệp này (commit `f3f2663`).

## Gộp với `origin/main` (U-LIST, PR #30)

| # | Điểm giao | Bất biến sau khi gộp | Test |
|---|---|---|---|
| 1 | `Behavior`/`ElementKind` có thêm `List`, `ListEntry`: mọi `match` toàn phần (của U8b và của U-LIST) | Mỗi `match` liệt kê đủ biến thể, không `_ =>`; `focus_owner` (chỗ duy nhất chọn ai nhận focus khi nhấn) cho ô nhập là chính nó; lần lặp `KeyDest::Widget` không bao giờ là ô nhập (ô nhận phím qua `Forward`) | biên dịch; toàn bộ test |
| 2 | `KindFacts` có cả `input_text` và `list_entry`; `WidgetState` có cả `edit`, `text_scroll_x`, `active_item` | Hàng `classify` của hai WP cùng tồn tại; `state_fields` 8 trường, mẫu 13 biến thể | `table_covers_every_field`, `changing_the_kind_of_any_variant_is_structure_only` |
| 3 | `begin_rerun`: U-LIST thay `drop_chain` bằng `click_step(ClickStep::Cut)` | Giữ bước của U-LIST, thêm `blink.forget_timer()` | (test chạy lại có sẵn) |
| 4 | Định tuyến `Timer`: U-LIST đổi nhánh hẹn nhấp đúp sang `click_step(ClickStep::Expire)` | Hẹn nhấp nháy được nhận trước, rồi hẹn nhấp đúp, còn lại tới app | `blink_toggles_the_caret_without_rebuilding_the_view`, `tests/click_timer_budget.rs` |
| 5 | Ô tìm kiếm phía trên danh sách (bảng lệnh) | Ô giữ ↑/↓/Enter khi có focus (danh sách không dời); Tab tới danh sách; khi danh sách có focus chữ không vào ô, ô hết nhấp nháy | `a_search_input_above_a_list_keeps_its_keys_and_tab_reaches_the_list` |

## Chưa kiểm

- **IME thật: CHƯA kiểm.** WP này **không** khẳng định IME thật đã được xác minh. Bốn việc chờ kiểm trên cửa sổ thật với
  `cargo run -p macon-ui --example form` (cần người ngồi máy; mục "U8b TextInput" trong `MANUAL-CHECKS.md` của PM, **chờ
  kiểm tay ban đêm**):
  1. Telex của Microsoft;
  2. Unikey (Telex, Unicode dựng sẵn);
  3. IME tiếng Nhật;
  4. vị trí khung gợi ý của IME trên màn hình (theo con trỏ, cả khi ô đã cuộn ngang).

  Các test IME ở đây **đã kiểm bằng giả lập sự kiện; chưa kiểm bằng IME thật**: chuỗi sự kiện tổng hợp theo hợp đồng của
  engine (`Key.text`, `ImePreedit`, `TextInput`) đi qua `Harness`/`FakeHost`. Không có bằng chứng nào về hành vi của IME thật
  hay về vị trí khung gợi ý IME trên màn hình thật (chỉ kiểm giá trị `set_ime_cursor_area` mà `FakeHost` nhận).
- Vị trí con trỏ với font thật (khoảng trắng cuối, kerning, dấu tổ hợp): test chỉ dùng bản đo giả; font thật mới chỉ được
  bấm giờ (bench r3, r4), chưa so vị trí với bố cục thật.
- Phần GPU của bench: chờ chạy ban đêm.
