# U8b: widget `TextInput`

Ô nhập văn bản **một dòng**, có điều khiển (controlled), dựng trên lõi `text_edit` của U8a (`TextEditState`,
`EditCommand`, `command_for_key`: dùng lại, không viết lại). Chỉ **cộng thêm** API công khai (mọi mục `Experimental:`).
Không đổi `Cargo.toml`/`Cargo.lock`/`deny.toml`/`.github`.

## Thêm mới

- Module `macon_ui::widgets::text_input`:
  - `TextInput<Msg>`: `new(value, on_change)`, `placeholder`, `on_submit`, `on_cancel`, `max_len(graphemes)`, `value()`.
  - `Element::text_input(TextInput)` (rộng `Fill`, cao `controls.control_height`, focus được, con trỏ chuột `Text`).
  - Trait `CaretMetrics { caret_x, hit_test, selection_rects }` (chỉ `caret_x` bắt buộc; hai hàm còn lại có cài đặt mặc
    định dựng trên nó) và `MeasureCaret<M: TextMeasure>` (đo tiền tố chuỗi).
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
  gì. Hit-test chỉ đọc **một snapshot**: khung đã vẽ (chữ đã vẽ, kiểu chữ, gốc chữ, độ lệch cuộn của cùng một lần vẽ),
  không đọc chuỗi của state. Chỉ số tìm được trên chữ đã vẽ được đưa sang chuỗi hiện tại (state có thể đã đổi mà chưa vẽ
  lại: sự kiện chuột tới trước `RedrawRequested`) bằng `text_input::map_painted_byte`: gọi `p`, `s` là độ dài tiền tố,
  hậu tố chung dài nhất; vị trí `≤ p` giữ nguyên; hậu tố chung khác rỗng và vị trí `≥ len − s` thì giữ khoảng cách tới
  cuối; còn lại về `p` (đầu phần thay đổi); rồi kẹp lùi về ranh giới grapheme của chuỗi hiện tại. Kết quả `r` luôn là
  ranh giới grapheme của chuỗi hiện tại, `r ≤ p` hoặc (`s > 0` và `r ≥ len − s`), không giảm theo vị trí. Ví dụ đã vẽ
  `ab`, state `abx`: nhấn bên phải chữ đang thấy cho 2, không phải 3. Giá trị do app đổi chỉ vào state ở khung kế (`view`
  chạy lười ở `RedrawRequested`), cùng lúc với khung đã vẽ mới.
- **Khung đã vẽ** (`TextFrame`, nội bộ): ngay trước mỗi lần vẽ, `UiApp` tính một lần cho mọi ô (chỉ ô đang focus được đo):
  chữ đã vẽ (chuỗi có preedit, hoặc chữ gợi ý), gốc chữ đã trừ độ lệch cuộn, vùng chọn, gạch chân preedit, hộp con trỏ,
  vùng thấy được. Vẽ, hit-test chuột và vùng IME cùng đọc khung này.
- **Cuộn ngang**: độ lệch nhỏ nhất giữ con trỏ trong vùng nhìn, kẹp vào `[0, bề rộng chữ + con trỏ − vùng nhìn]`. Ô không
  focus hiện từ đầu chuỗi.
- **Vùng IME**: sau mỗi lần vẽ, hộp con trỏ của ô đang focus (1 dp × một dòng) cắt vào vùng thấy được của chữ, vào clip
  của tổ tiên và vào cửa sổ được báo bằng `set_ime_cursor_area` khi khác vùng host đang giữ. Con trỏ không thấy được (ô bị
  cuộn khuất một phần, ô rộng hơn cửa sổ) thì là hộp rỗng tại điểm gần nhất trong vùng thấy được. Luôn hữu hạn và trong cửa sổ, kể cả khi vùng nội dung của ô nằm hẳn ngoài cửa sổ (viền còn thấy): khi đó cửa sổ thắng clip tổ tiên (`text_input::ime_bounds`).
- **Nhấp nháy**: một hẹn giờ nội bộ (`set_timer_after(theme.motion.caret_blink)`) **khi và chỉ khi** có ô đang focus (không
  vô hiệu) và cửa sổ có focus; đồng bộ ở cuối mỗi `handle`/`post`. Hẹn cũ bị huỷ ở host **trước** khi hẹn mới được tạo (đổi
  chủ, sửa chữ, di chuyển con trỏ: con trỏ hiện lại ngay). Nhấp nháy chỉ vẽ lại, không dựng lại `view`. Host từ chối hẹn
  thì con trỏ đứng yên ở pha hiện. Chạy lại trên engine mới (`begin_rerun`) quên hẹn cũ.
- Ô mất focus (Tab, modal mở, bị cuộn khuất hoàn toàn theo chính sách vùng rỗng của U7, bị vô hiệu) thì preedit bị huỷ.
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
| Nhấn nút chính | `press` (focus + capture) → `PointerTo::Captor` | chủ capture lúc giao là ô → hit-test trên khung đã vẽ → `map_painted_byte` → `SetCaret` | `click_places_the_caret_and_drag_selects`, `shift_click_extends_the_selection_from_the_caret`, `press_on_a_stale_frame_maps_the_painted_position_to_the_current_text` |
| Rê khi giữ nút | `PointerTo::Hover` | chủ capture là ô → như trên → `SetCaret { select }` | `click_places_the_caret_and_drag_selects`, `drag_on_a_stale_frame_selects_between_mapped_positions` |
| Nhả nút chính | — | không tới ô (`text_event` → `None`) | hai test trên (nhả không đổi state), mô hình `random_typing_and_clicking_without_redraws_never_point_into_unpainted_text` |
| Bất kỳ, khi modal mở | phạm vi modal ở định tuyến; cổng kiểm lại `canvas_in_scope` | bị bỏ | `a_modal_blocks_keys_ime_and_clicks_to_the_background_input` |
| Bất kỳ, sau khi mất focus | — | preedit bị huỷ ở `sync_caret` | `blur_cancels_the_preedit_and_emits_nothing` |

## Hàng trong bảng `classify` (ADR 0017, bài học 3)

| Thuộc tính / state | Lớp | Ghi chú |
|---|---|---|
| `TextInput.value`, `TextInput.placeholder` | PAINT | không đổi kích thước (cao cố định, rộng theo `Length`) |
| `on_change`, `on_submit`, `on_cancel`, `max_len` | (không) | chỉ đọc khi có sự kiện / khi đồng bộ |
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
| 5 | Bản đo dựa trên `measure_text` có thể bỏ khoảng trắng cuối: con trỏ sau dấu cách không đi | `MeasureCaret` đo tiền tố kết thúc bằng khoảng trắng kèm chữ mốc rồi trừ | `measure_caret_counts_trailing_spaces_and_hit_tests_to_the_nearest_boundary` |
| r1-1 | Đường `paint` công khai (không có state soạn thảo) vẽ `spec.value` thô: bỏ qua việc `TextEditState::new` lọc ký tự điều khiển và `with_max_len` cắt, nên `value = "abcd"`, `max_len(2)` vẫn vẽ `"abcd"` (hai đường cho một việc, một đường bỏ qua quy tắc) | MỘT quy tắc chữ hiển thị, `text_edit::normalized` (loại ký tự điều khiển rồi cắt theo grapheme, mượn khi không đổi gì): `TextEditState::{new, set_text, with_max_len}` và `TextInput::display_value` (đường `paint` công khai) đều gọi nó; chỉ `paint` đọc `value`, qua `display_value`. Giá trị rỗng sau chuẩn hoá hiện chữ gợi ý ở cả hai đường | `tests/text_input_paint.rs`: `direct_paint_hides_control_characters`, `direct_paint_truncates_to_max_len`, `truncation_never_splits_a_grapheme` (NFD tiếng Việt, ZWJ, cờ), `controls_are_stripped_before_counting_graphemes`, `a_value_that_normalises_to_nothing_shows_the_placeholder`, `direct_paint_and_uiapp_draw_the_same_text_and_colors`, `random_specs_draw_the_same_text_and_colors_on_both_paths`; `text_input_model.rs` (`direct_paint_matches_uiapp` mỗi bước); unit `normalized_is_what_the_state_keeps_and_borrows_when_nothing_changes`; đột biến R1a |
| r1-2 | Ô cho đổi nền (`.surface(..)`) nhưng chữ và con trỏ luôn `on_surface`, bỏ qua `.color(..)`: nền `Primary` sáng #1A56DB mang chữ #1C1C1C | Màu theo nền hiệu lực của ô (`Painter::backdrop_over(nền riêng, nền tổ tiên)`, nền riêng mặc định `surface`) và `Painter::text_color_over`, cùng hàm với `Label`/`Button` (không có quy tắc thứ hai; `Label` cũng dùng `backdrop_over`): chữ, con trỏ, gạch chân = `.color(..)` nếu có, không thì màu "trên" nền (`on_color_over`). Chữ gợi ý: `text_secondary` trên `background`/`surface`/`surface_variant`, màu "trên" nền trên `Primary`/`Selection` (theme không có token chữ phụ cho hai nền đó). Viền: `outline` trên ba nền thường, màu "trên" nền trên hai nền kia. Vùng chọn: `selection` trên ba nền thường, màu "trên" nền ở alpha `state_layers.pressed` trên hai nền kia. Cùng một hàm `text_input::paint` cho hai đường nên màu không thể lệch | `text_input_paint.rs`: `text_color_follows_the_effective_surface_like_a_label` (so với chữ của `Label` trên cùng nền, 6 nền × 2 theme × 2 đường), `text_on_a_primary_input_uses_on_primary`, `an_explicit_color_wins_on_both_paths`, `placeholder_follows_the_effective_surface`, `caret_selection_and_border_follow_the_effective_surface`, `the_preedit_underline_follows_the_effective_surface`, `a_disabled_input_fades_text_and_border_once`, `contrast_audit_passes_on_every_surface_and_both_paths` (`audit_text_contrast`); K-row: 4 hàng `style.color`/`style.surface` của `TextInput` trong `invalidation.rs` (PAINT); đột biến R1b-R1f |
| r2-1 | `bounds = intersect(clip hoặc nội dung, cửa sổ)` dùng giao giữ `max` của hai gốc kể cả khi hai hình **rời nhau**: ô còn viền trong cửa sổ nhưng vùng nội dung bắt đầu sau mép phải (x = 403, cửa sổ rộng 400) cho `bounds` rỗng tại x = 403; `ime_area` kẹp con trỏ vào chính `bounds` nên báo vùng IME **ngoài cửa sổ**. Cùng giao ấy được chép ở ba nơi (`layouts`, `styles`, `tabs`) | MỘT phép giao, `layouts::intersect`: giao rỗng có kích thước 0 theo trục rời nhau và gốc là điểm của hình **thứ nhất** gần hình thứ hai nhất (luôn nằm trong hình thứ nhất); hai bản chép ở `styles.rs` và `tabs.rs` bị xoá, dùng chung. Chính sách vùng IME (`text_input::ime_bounds`, ghi ở rustdoc): `bounds` = `intersect(cửa sổ, clip tổ tiên hoặc vùng nội dung)`; hai hình rời nhau thì **cửa sổ thắng**: hộp rỗng tại điểm của cửa sổ gần vùng đó nhất, nên vùng IME luôn hữu hạn và trong cửa sổ, và trong clip tổ tiên mỗi khi giao khác rỗng. Hit-test, clip, tab đổi hành vi **chỉ ở gốc của hình rỗng** (hình rỗng không chứa điểm nào, `Rect::contains` nửa mở) | unit (`widgets/text_input.rs`): `ime_bounds_of_a_region_disjoint_from_the_window_is_a_point_in_the_window` (phải, trái, dưới, trên, hai chéo), `ime_area_of_content_outside_the_window_stays_in_the_window` (5 vùng × 6 vị trí con trỏ), `intersect_of_disjoint_rects_is_an_empty_rect_inside_the_first`; `tests/text_input.rs`: `an_input_whose_content_is_outside_the_window_keeps_the_ime_area_inside_the_window` (viền thò vào 1–8 dp, nội dung ngoài; có và không có `ScrollView` tổ tiên); `tests/text_input_model.rs`: `random_trees_with_inputs_beside_the_window_keep_the_ime_area_in_the_window` (160 cây ngẫu nhiên × 40 bước: cửa sổ, lệch ngang/dọc, ô trong/ngoài `ScrollView`; đòi có đủ ô focus được mà nội dung ngoài cửa sổ); đột biến R2a |
| r2-2 | `examples/form.rs` và `tests/text_input.rs` đòi kiểm Telex, Unikey, IME Nhật trên cửa sổ thật, mà các test chỉ đưa sự kiện giả lập; không có bằng chứng IME thật | Không sửa mã: sửa **lời**. Ví dụ, đầu `tests/text_input.rs`, rustdoc của `TextInput`, test `telex_preedit_...` và mục "Chưa kiểm" ghi rõ "đã kiểm bằng giả lập sự kiện; chưa kiểm bằng IME thật"; việc kiểm là mục "U8b TextInput" của `MANUAL-CHECKS.md` (PM), **chờ kiểm tay ban đêm**. Không câu nào khẳng định IME thật hoạt động | không có test (việc cần người ngồi máy); đã rà `grep Telex\|Unikey\|Nhật\|IME thật` trên `crates`, `changes`, `docs` |
| r3-1 | Hit-test lấy gốc và kiểu chữ từ khung đã vẽ nhưng lấy **chuỗi** từ state hiện tại (`edit.text()`): chữ chèn rồi sự kiện nhấn tới trước `RedrawRequested` thì khung còn `ab` mà state đã `abx`, nhấn bên phải chữ đang thấy đặt con trỏ sau `x` chưa vẽ (trái cam kết dùng khung đã vẽ). Cùng gốc lỗi: khi preedit đã vẽ, hình học là của chuỗi có preedit mà chuỗi đo là chuỗi đã chốt (nhấn sau preedit lệch đúng độ dài preedit) | Hit-test chỉ đọc **một snapshot**: `TextFrame::painted()` (chữ đã vẽ ở khung đó; rỗng khi đang hiện chữ gợi ý), cùng `origin`, `style` của khung; chỉ số được đưa sang chuỗi hiện tại bằng **một** quy tắc, `map_painted_byte` (tiền tố/hậu tố chung, xem "Hành vi"): kết quả luôn là ranh giới grapheme của chuỗi hiện tại, `r ≤ p` hoặc (`s > 0` và `r ≥ len − s`), không giảm theo vị trí, đồng nhất khi hai chuỗi bằng nhau. Vùng IME vốn đã đọc hộp con trỏ của cùng khung (không đổi) | `tests/text_input_stale_frame.rs`: bảng 8 trạng thái {khớp, dài hơn (chèn cuối, chèn đầu), ngắn hơn, thay giữa, app đổi giá trị, preedit đã vẽ, preedit chưa vẽ} × {nhấn, kéo, nhả} (`press_on_a_stale_frame_maps_the_painted_position_to_the_current_text`, `drag_on_a_stale_frame_selects_between_mapped_positions`), mô hình ngẫu nhiên `random_typing_and_clicking_without_redraws_never_point_into_unpainted_text` (200 kịch bản × 50 bước: chèn, xoá, di chuyển, preedit, nhấn, kéo, nhả xen kẽ, chỉ thỉnh thoảng vẽ; ¼ kịch bản app viết hoa giá trị; so con trỏ với mô hình hit-test + ánh xạ viết độc lập, kiểm ranh giới grapheme và không vào phần chưa vẽ; đòi ≥ 300 lần nhấn/kéo trên khung cũ); unit `map_painted_byte_examples`, `map_painted_byte_lands_on_a_current_boundary_outside_unpainted_text` (mọi cặp chuỗi ≤ 3 mảnh trên bảng có dấu tổ hợp, ZWJ, chữ nhiều byte, mọi byte); đột biến R3a, R3b |
| r3-2 | Hit-test mặc định tìm nhị phân nhưng mỗi bước gọi `caret_x` (bản mặc định đo một tiền tố) **và** `grapheme_to_byte` từ đầu chuỗi; bench chỉ đo gõ và nhấp nháy với `FixedAdvanceMeasure`, không đo nhấn/kéo trên chuỗi dài hay đo chữ thật | Hit-test mặc định: O(log n) lần `caret_x`, chỉ tại ranh giới grapheme; điểm dò được kẹp về ranh giới bằng phép tách **cục bộ** (`grapheme_around`, O(độ dài grapheme)) thay vì các hàm `text_index` quét từ đầu chuỗi; ánh xạ cũng kẹp cục bộ. Đo thật ở mục "Hiệu năng": ngân sách PM (≤ 0,5 ms với 10.000 grapheme) đạt với bản đo dựng trên bố cục chữ của engine (80 µs) và bản đo giả (357 µs); **không** đạt với `MeasureCaret` trên `measure` của engine (42 ms), đường duy nhất `Context` ghim có: giới hạn ghi ở "Giới hạn" | `default_hit_test_measures_logarithmically_many_times` (cổng CI: ≤ 2 + log2(số byte) + 2 lần đo với 1.000 / 10.000 / 100.000 grapheme, chỉ tại ranh giới grapheme), unit `grapheme_around_matches_the_whole_string_segmentation` (cờ, ZWJ, CRLF, Hangul, 50 dấu tổ hợp, mọi byte), `default_hit_test_matches_a_linear_scan`; bench `hit_test_bench` |
| r3-3 | Tài liệu ghi Telex, Unikey, IME Nhật chưa kiểm trên cửa sổ thật (đúng) | Không đổi mã. Mục "Chưa kiểm" liệt kê đúng bốn việc (Telex, Unikey, IME tiếng Nhật, vị trí khung gợi ý); WP không khẳng định IME thật đã xác minh; việc kiểm là mục "U8b TextInput" của `MANUAL-CHECKS.md` (PM) | không có test (cần người ngồi máy) |
| r3-4 | Merge commit `ad4cebd` còn khối `# Conflicts:` trong body | Lịch sử đã đẩy: **không** viết lại. Commit mới giữ message gọn | — |

## Quyết định (lệch đặc tả, cần PM xem)

1. **`Context::layout_text` không có ở engine được ghim** (`d27c7bf`; đã kiểm bằng `git show d27c7bf:...`: `Context` không
   lộ `TextSystem`, chỉ có `measure_text`). E-TXT1 chưa vào rev đang ghim, nên `Context` dùng bản mặc định
   `MeasureCaret` trên `measure_text`. Test hợp đồng `context_layout_text_*` (đặc tả: "sau bump") **chưa** viết.
2. `UiHost::caret_metrics` trả `Option<&mut dyn CaretMetrics>` (đặc tả: `&mut dyn CaretMetrics`) và có mặc định `None`:
   không phá host ngoài crate đang cài `UiHost`, và cho `UiApp` một chỗ duy nhất chọn bản đo (`with_caret_metrics`).
3. Kiểu chữ theo `Element::text_role` như mọi widget có chữ, không có trường `role` riêng trong `TextInput`.
4. `set_ime_allowed` (E-TXT5, có ở `d27c7bf`) **không** được bật/tắt: widget "app đóng vai" (terminal) nhận IME qua
   chuyển tiếp và UI không biết nó có cần IME không; tắt IME khi focus rời ô nhập sẽ phá nó. Đề xuất: thêm cờ khi có
   chính sách rõ.
5. Vùng IME báo ở **cuối khung vẽ** (sau khi khung đã vẽ được tính), không ngay trong sự kiện sửa chữ: mỗi sửa chữ xin một
   khung, nên host nhận vùng mới trong cùng lượt sự kiện → khung.
6. Chỉ ô đang focus được đo mỗi khung (ô khác vẽ từ đầu vùng nội dung, không đo): chi phí đo không tăng theo số ô.

## Giới hạn

- Nhấp đúp chọn từ, nhấp ba chọn hết: chưa làm.
- Nhấn chuột lúc đang có preedit: hit-test trên chữ đã vẽ (có preedit), rồi ánh xạ sang chuỗi đã chốt (nhấn trên preedit:
  về chỗ chèn); preedit bị huỷ bởi `SetCaret` như mọi lệnh của U8a.
- **Hiệu năng hit-test với engine được ghim** (r3, số ở mục "Hiệu năng"): `Context` chỉ có `measure_text`, nên `UiApp`
  dùng `MeasureCaret` (đo tiền tố): mỗi lần hit-test shape O(log n) tiền tố, mỗi tiền tố O(n). Đo thật: 1,1 ms với 1.000
  grapheme, 42 ms với 10.000, 0,5 s với 100.000: **vượt** ngân sách PM (0,5 ms với 10.000) từ khoảng 1.000 grapheme;
  mỗi khung vẽ của ô đang focus cũng shape hai tiền tố (con trỏ, bề rộng chữ). Không sửa được ở UI mà không có API bố cục
  chữ (bảng vị trí con trỏ tính một lần mỗi khung cần n lần đo tiền tố). Hướng sửa: khi engine ghim có
  `Context::layout_text` (E-TXT1, quyết định 1), cài `CaretMetrics` cho `Context` trên một bố cục mỗi chuỗi như
  `LayoutCaret` của bench (80 µs với 10.000 grapheme, 0,77 ms với 100.000).
- Đo con trỏ bằng tiền tố: không tính kerning qua ranh giới con trỏ, chưa hỗ trợ chữ hai chiều.
- Vùng IME chỉ báo khi có ô nhập đang focus; vùng cũ không bị xoá khi ô mất focus (engine không có lệnh xoá vùng).
- Ô không focus luôn hiện từ đầu chuỗi (độ lệch cuộn về 0 khi mất focus).
- `keyboard.rs` vẫn ghép `TextInput` với lần nhấn theo phỏng đoán "phím có thể sinh chữ" của U6, chưa đọc `Key::text`.
- Ô bị cuộn khuất hoàn toàn mất focus (chính sách vùng rỗng của U6/U7, không đổi ở WP này).
- Chốt chặn phạm vi modal ở cổng (`canvas_in_scope` trong `text_input_event`) là **thừa** với các đường công khai: định
  tuyến đã lọc (focus rời ô nền, capture bị bỏ khi modal mở). Đột biến M7 bỏ nó vẫn xanh; giữ lại cho cùng luật với canvas.

## Kiểm thử

- `tests/text_input.rs` (39 test): gõ "Việt Nam" qua `Key{text}` + `TextInput` và qua `ImePreedit` + `TextInput`;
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
- `tests/bench_text_input.rs`: ba test xác định (số lần đo mỗi khung không tăng theo số ô; nhấp nháy đúng một khung, không
  dựng lại view; r3: hit-test mặc định O(log n) lần đo) và hai bench `#[ignore]` (`text_input_bench`, r3: `hit_test_bench`).
- `tests/text_input_stale_frame.rs` (r3, 3 test): hit-test khi state đổi mà chưa vẽ lại (`Harness::send_before_redraw`):
  bảng 8 trạng thái × {nhấn, kéo, nhả} và mô hình ngẫu nhiên (xem hàng r3-1).
- Unit (r3, `widgets/text_input.rs`): `map_painted_byte_examples`,
  `map_painted_byte_lands_on_a_current_boundary_outside_unpainted_text`, `grapheme_around_matches_the_whole_string_segmentation`,
  `default_hit_test_matches_a_linear_scan`.
- `invalidation.rs`: hàng mới của bảng (xem trên).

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

## Hiệu năng (bench `text_input_bench`, release, home1)

Cách đo: `cargo test --release -p macon-ui --test bench_text_input -- --ignored --nocapture`. Mỗi mẫu là một lần gõ
(`TextInput("y")` qua `Harness`: định tuyến, cổng, `on_message`, dựng lại `view`, layout, tính khung đã vẽ, vẽ, báo vùng
IME) hoặc một khung nhấp nháy (hẹn bắn → vẽ lại, không dựng lại). 20 lần khởi động, 200 mẫu. Đo chữ `FixedAdvanceMeasure`
(không font, không shaping), `MeasureCaret` mặc định. Thời gian chỉ in, không assert.

| Số ô | Ký tự trong ô focus | Gõ p50 | p95 | p99 | Nhấp nháy p50 |
|---|---|---|---|---|---|
| 1 | 100 | 14.77 µs | 17.40 µs | 26.63 µs | 3.53 µs |
| 1 | 1.000 | 18.76 µs | 22.74 µs | 34.64 µs | 4.02 µs |
| 1 | 10.000 | 47.05 µs | 55.93 µs | 73.03 µs | 9.29 µs |
| 50 | 100 | 271.02 µs | 326.51 µs | 343.74 µs | 59.82 µs |
| 50 | 1.000 | 298.72 µs | 351.85 µs | 379.92 µs | 68.94 µs |
| 50 | 10.000 | 335.82 µs | 377.67 µs | 392.42 µs | 73.32 µs |

Chi phí theo số ô đến từ đường ống chung (dựng lại `view`, layout, vẽ cả cây), không từ việc đo con trỏ (test xác định:
số lần `caret_x` mỗi khung bằng nhau với 1 và 50 ô). Phần GPU (vẽ chữ thật, tải glyph): **chờ chạy ban đêm**.

### Hit-test và kéo chọn (r3, bench `hit_test_bench`, release, home1)

Cách đo: `cargo test --release -p macon-ui --test bench_text_input hit_test_bench -- --ignored --nocapture`. Chuỗi 1.000 /
10.000 / 100.000 grapheme chữ Việt **tổ hợp** (`Tiếng Việt ` phân rã NFD lặp lại, có grapheme ba ký tự; `ế` = `e` + U+0302 + U+0301). "hit" gọi thẳng
`CaretMetrics::hit_test` tại x rải đều trên cả chuỗi; "nhấn" là nhấn + nhả qua `Harness` (định tuyến, hit-test trên khung
đã vẽ, ánh xạ, `SetCaret`, khung vẽ lại); "kéo" là một lần rê khi giữ nút + khung vẽ lại (ô rộng 300, điểm trong vùng nhìn).
Mẫu: 200 / 50 / 10 (theo độ dài), 3 lần khởi động. Ba bản đo:

- `fixed`: `MeasureCaret(FixedAdvanceMeasure)` (không font);
- `engine-measure`: `MeasureCaret` trên `TextSystem::measure` của engine với font hệ thống (headless, không GPU): **đúng
  đường** `UiApp` chạy trên `Context` của engine được ghim (`Context::measure_text` gọi chính hàm này);
- `engine-layout`: `LayoutCaret` của bench, dựng trên `TextSystem::layout_text` (một bố cục mỗi chuỗi; con trỏ từ
  `TextLayout::caret_rect`, hit-test từ `TextLayout::hit_test`): đường của host có API bố cục chữ (`UiHost::caret_metrics`).

| Bản đo | Grapheme | hit p50 | p95 | p99 | nhấn p50 | p95 | kéo p50 | p95 |
|---|---|---|---|---|---|---|---|---|
| fixed | 1.000 | 42.75 µs | 70.65 µs | 90.00 µs | 110.85 µs | 127.97 µs | 86.30 µs | 113.94 µs |
| fixed | 10.000 | 357.18 µs | 533.16 µs | 591.12 µs | 921.70 µs | 1.10 ms | 874.10 µs | 959.29 µs |
| fixed | 100.000 | 3.64 ms | 5.53 ms | 5.53 ms | 10.37 ms | 10.94 ms | 10.36 ms | 10.80 ms |
| engine-measure | 1.000 | 1.14 ms | 3.15 ms | 4.13 ms | 36.51 µs | 787.19 µs | 30.69 µs | 32.08 µs |
| engine-measure | 10.000 | 42.56 ms | 80.77 ms | 83.86 ms | 91.02 ms | 98.99 ms | 91.03 ms | 102.83 ms |
| engine-measure | 100.000 | 506.58 ms | 791.64 ms | 791.64 ms | 1.31 s | 1.44 s | 1.31 s | 1.37 s |
| engine-layout | 1.000 | 7.83 µs | 7.90 µs | 7.92 µs | 75.73 µs | 87.74 µs | 68.76 µs | 93.26 µs |
| engine-layout | 10.000 | 79.62 µs | 104.14 µs | 148.13 µs | 528.94 µs | 670.98 µs | 673.80 µs | 763.86 µs |
| engine-layout | 100.000 | 766.47 µs | 786.23 µs | 786.23 µs | 5.17 ms | 5.34 ms | 6.50 ms | 6.52 ms |

Trước tối ưu r3 (cùng máy, cùng bench): `fixed` hit 10.000 = 841 µs, 100.000 = 7.38 ms (mỗi bước tìm nhị phân gọi
`grapheme_to_byte` từ đầu chuỗi); bản giữa (tách mọi ranh giới một lần) 640 µs / 6.47 ms.

Ngân sách PM (đặc tả 4.15 không nêu số): hit-test ≤ 0,5 ms với 10.000 grapheme. **Đạt**: `engine-layout` (80 µs), `fixed`
(357 µs p50; p95 533 µs). **Không đạt**: `engine-measure` (42 ms): chi phí là shape O(log n) tiền tố, mỗi tiền tố O(n), không
phải phần của UI; `engine-measure` 1.000 grapheme "nhấn" nhanh hơn "hit" vì các tiền tố ≤ 16 KiB trúng bộ nhớ đệm bố cục
của engine khi nhấn lặp quanh cùng vùng. Giới hạn và hướng sửa: mục "Giới hạn". "nhấn"/"kéo" gồm cả khung vẽ lại (vẽ và
đo con trỏ, bề rộng chữ của ô đang focus) nên lớn hơn "hit".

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
  bấm giờ (bench r3), chưa so vị trí.
- Phần GPU của bench: chờ chạy ban đêm.
