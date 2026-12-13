# U-LIST: danh sách có nhóm (`ListView`)

Chỉ **cộng thêm** API công khai (mọi mục là `Experimental:`); không đổi chữ ký có sẵn. Gộp vào `CHANGELOG.md` mục
"Unreleased" ở mốc. Tuân hợp đồng Invalidation (ADR 0017 QĐ-2, QĐ-6 H1, H3, H5, H6). Đặc tả: `UI-TERM-WPS.md` §4.13; bố cục thanh bên:
`TERM-APP-SPEC.md` §7.2.

**Hai tài liệu đặc tả trên là kế hoạch của PM, nằm NGOÀI repo này** (không có trong `macon-ui`; Codex list-r2 #3 không tìm thấy chúng).
Để đối chiếu được ngay trong repo, các điểm đặc tả mà WP bám hoặc lệch được chép ngắn dưới đây (nguyên văn rút gọn); phần lệch có lý do
ở mục "Lệch so với đặc tả".

> **`UI-TERM-WPS.md` §4.13 (U-LIST)**, API: `ListItem<Msg> { key: Key, primary: String, secondary: Option<String>, leading:
> Option<StatusBadge>, trailing: Option<String>, selected: bool, on_select: Msg, on_activate: Option<Msg> }`;
> `ListSection<Msg> { key, title: Option<String>, collapsed: bool, on_toggle: Option<Msg>, items }`; `ListView::new(sections)`,
> `ListView::flat(items)`; `Element::list(ListView)`; `WidgetState` (non_exhaustive) thêm `active_item: Option<Key>`.
> Hành vi: hàng cao `list_row_height`, nằm trong ScrollView (U7); mục chọn có nền `selection` và vạch trái 2 dp; tiêu đề nhóm có ▾/▸;
> bàn phím: ↑/↓ dời mục hoạt động (tự cuộn vào khung), Home/End, Enter kích hoạt (`on_activate`, không có thì `on_select`), Space chọn,
> ←/→ thu/mở nhóm; chuột: click chọn, nhấp đúp kích hoạt. Test (≥ 18): golden thanh bên theo spec 7.2 (sáng/tối); 300 mục cuộn tới mục
> 250 bằng bàn phím; thu nhóm; nhấp đúp; audit tương phản và vùng bấm. Nghiệm thu: `cargo test -p macon-ui --test list`.
>
> **`TERM-APP-SPEC.md` §7.2 (bố cục thanh bên)**: cột "PHIÊN" rộng 240 dp; nhóm "▾ Máy này" gồm các hàng `◐ claude  chờ bạn`,
> `● pwsh  đang làm`, `✓ build  xong (0)`, `✕ test  lỗi (1)`; nhóm đã thu "▸ server-1 (gđ 2)". Mỗi hàng: biểu tượng trạng thái, tên, chữ
> trạng thái, số trong ngoặc ở mép phải. Biểu tượng trạng thái đi kèm chữ (không chỉ màu): ● đang làm (`primary`), ◐ + `!` chờ bạn
> (hổ phách), ✓ xong (xanh lá), ✕ lỗi (`error`), ○ rảnh (`text_secondary`); màu phải qua test tương phản.

Tương ứng trong repo: golden `sidebar_*` (`tests/golden/list/`) dựng đúng thanh bên §7.2 (nhóm "Máy này" mở, "server-1 (gđ 2)" thu, mục
chọn `pwsh`, huy hiệu, chữ phụ, chữ cuối hàng); API ở mục "Thêm mới" bên dưới; chỗ lệch ở "Lệch so với đặc tả".

## Thêm mới (`widgets::list`)

- `ListItem<Msg>`: `ListItem::new(key, primary, on_select)`, `.secondary(..)`, `.leading(StatusBadge)`, `.trailing(..)`,
  `.selected(bool)`, `.on_activate(msg)`.
- `ListSection<Msg>`: `ListSection::new(key, items)`, `.title(..)`, `.collapsed(bool)`, `.on_toggle(msg)`. Nhóm **không có tiêu đề**
  không có hàng tiêu đề, luôn mở và bỏ qua `collapsed`/`on_toggle`.
- `ListView<Msg>`: `ListView::new(sections)`, `ListView::flat(items)` (một nhóm không tiêu đề), `sections()`.
- `ListHeader`, `ListEntry::{Header, Item}` (kiểu của biến thể mới; app không dựng trực tiếp).
- `Element::list(ListView) -> Element`: chiều rộng mặc định `Fill(1.0)`.
- `ElementKind::List` và `ElementKind::ListEntry(ListEntry<Msg>)` (hai biến thể mới, tag `"list"` và `"list_entry"`).
- `WidgetState::active_item: Option<Key>` (trường mới; `WidgetState` là `#[non_exhaustive]`). Setter của nó, `UiRuntime::set_active_item`
  (H5: trả `true` khi đổi; chỉ đòi PAINT, không đòi layout), là **nội bộ** (`pub(crate)`): chỉ `dispatch` gọi, app ngoài crate không đổi
  được hàng hoạt động (chỉ đọc qua `WidgetState::active_item`). Codex list-r1 #3: bản đầu của note này ghi nhầm là API công khai.

### Lệch so với đặc tả (và vì sao)

- Đặc tả §4.13 nói `ListView` là một widget; ở đây `Element::list` dựng **một node `list` có các hàng `list_entry` là con có
  khoá** (phẳng: tiêu đề nhóm rồi các mục), thay vì một lá tự vẽ cả danh sách. Lý do: bài học 2. Hit-test, hover, nhấn,
  capture, modal, vùng rỗng khi cuộn khỏi khung, và kiểm vùng bấm đều là của `InputIndex`; một lá tự vẽ sẽ phải tự tính lại vùng
  của từng hàng (đúng lỗi mà U-TABS đã phải sửa bốn vòng). Cái giá: số node bằng số hàng (xem "Hiệu năng").
- Khoá nhóm và khoá mục **chung một không gian** (chúng là anh em cùng cha): trùng khoá là lỗi `reconcile`, có test.
- Không có PageUp/PageDown (đặc tả không nêu): hai phím này bị nuốt như mọi phím khác không thuộc danh sách.

## Điểm nối đã sửa (đúng danh sách của quy tắc điểm nối)

`components.rs` (hai biến thể, `tag()`, `is_focusable`: `List` có, `ListEntry` không; `Element::disabled` lan xuống các hàng
đang có), `layouts.rs` (`kind_layout`: `List` là cột, `ListEntry` sàn cao `list_row_height`), `paint.rs` (hai nhánh vẽ,
`list_ring`, nhánh bán kính vòng focus), `widgets/mod.rs` (`pub mod list`), `invalidation.rs` (xem dưới), `runtime.rs`
(`active_item` và setter), `dispatch.rs` (`Behavior::List`, `Behavior::ListEntry`, mọi `match` trên `Behavior` đều thêm nhánh,
không có `_ =>`), `app.rs` (`settle_active` sau lần dựng `InputIndex`), `widgets/scroll.rs` (hộp cuộn-vào-khung của danh sách),
`widgets/tabs.rs` (`nominal` và `paint_icon` thành `pub(crate)` để dùng chung, không đổi hành vi). `keyboard.rs`: **không đụng**.
Không đổi `Cargo.toml`, `Cargo.lock`, `deny.toml`, `rust-toolchain.toml`, `.github`.

## Hành vi

Chi tiết và bảng phím ở `//!` của `widgets/list.rs` và mục "Danh sách" của `//!` `dispatch.rs`. Tóm tắt:

- **Một điểm dừng Tab** cho cả danh sách; mũi tên dời trong danh sách. Danh sách rỗng không phải điểm dừng.
- **Mục hoạt động** (`active_item`, khoá của hàng, có thể là tiêu đề) tách khỏi **mục chọn** (`selected`, của app). Định nghĩa duy
  nhất là `resolve_active`: khoá đã lưu nếu hàng còn, không thì mục chọn đầu tiên, không thì hàng đầu tiên. `settle_active` chạy
  trong `build_frame` ngay sau `InputIndex::build` nên giá trị lưu luôn trỏ vào hàng đang có.
- **Phím**: ↑/↓ (không quay vòng; lặp khi giữ), Home/End (lặp không làm gì thêm), Enter (mục: `on_activate`, không có thì
  `on_select`; tiêu đề: `on_toggle`), Space (mục: `on_select`; tiêu đề: `on_toggle`), ← (tiêu đề đang mở: thu; mục trong nhóm đang
  mở: nhảy lên tiêu đề rồi thu), → (tiêu đề đang thu: mở). `on_toggle` không mang giá trị nên ← chỉ phát khi nhóm đang mở, → chỉ
  khi đang thu. Phím có Ctrl/Alt/Logo, PageUp/PageDown và phím khác bị nuốt (không tới app).
- **Chuột**: nhấn = danh sách nhận focus + hàng thành hoạt động, không cuộn; nhả trên cùng hàng = cú nhấp: lần lẻ chọn (tiêu
  đề: thu/mở), lần chẵn kích hoạt (không có `on_activate` thì chọn; tiêu đề: không làm gì). Số lần nhấp là số đếm **dự kiến** ghi lúc nhấn
  (trạng thái `Pressed` của chuỗi nhấp, vì hẹn giờ có thể đã hết khi nhả) và chuỗi chỉ **tăng** khi cú nhấp hoàn tất: xem mục
  "Chuỗi nhấp" bên dưới.
- **Cuộn**: dời mục hoạt động báo `ScrollIntent::KeyboardFocus(danh sách)`, hộp đưa vào khung là hàng hoạt động. Không có cuộn riêng.
- **Vẽ**: hàng chọn có nền `selection` và vạch trái 2 dp `primary`; chevron ▾/▸; vòng focus **bên trong** hàng hoạt động; chữ
  chính + chữ phụ là một đoạn chữ (phụ là span cỡ `caption`); chỉ hàng giao với clip phát lệnh vẽ.
- **Modal / vô hiệu**: hàng ngoài phạm vi modal không nhận phím, chuột, focus; `Element::disabled` trên `list` vô hiệu mọi hàng
  *đang có* (hàng thêm sau bằng `with_child` không bị ảnh hưởng, ghi ở doc của `Element::disabled`).

## Chuỗi nhấp (Codex list-r1 #1)

Lỗi: chuỗi nhấp (nhấp đúp kích hoạt) được tăng và mở khi **nhấn**. Nhấn hàng A rồi nhả ra ngoài hàng thì không có cú nhấp nào nhưng
chuỗi vẫn mở, nên một lần nhấp hợp lệ lên A trong 500 ms nhận số đếm 2 và phát `on_activate` thay vì `on_select`. Sửa gốc: vòng
đời chuỗi là **một máy trạng thái với một hàm chuyển** (`CanvasLife::click_step`, `widgets/canvas.rs`); `dispatch::click_step` là chỗ
duy nhất áp bước đó (huỷ hẹn giờ cũ ở host, hẹn giờ mới khi một cú nhấp được tính). Không còn `InputState::row_press` (số đếm nằm ở
đúng một chỗ: trạng thái `Pressed`).

| Trạng thái | Sự kiện | Trạng thái kế | Ghi chú |
|---|---|---|---|
| bất kỳ | `Press(t, Complete)` đang `Completed(t, n)` | `Pressed(t, n+1)` | huỷ hẹn giờ của `Completed`; `Pressed` không có hẹn giờ |
| bất kỳ | `Press(t, Complete)` còn lại | `Pressed(t, 1)` | nhấn khi đang `Pressed` (nhả bị mất) huỷ lần nhấn cũ |
| bất kỳ | `Press(t, Press)` | `Completed(t, n, hẹn)` | **chỉ canvas, nút, thanh tab** (hợp đồng cũ, xem dưới); huỷ hẹn giờ cũ **rồi** mới xin hẹn giờ mới; hết ngân sách: `Idle` (list-r2 #1) |
| `Pressed(t, n)` | `Complete(t)` (nhả trong đúng đích đã nhấn) | `Completed(t, n, hẹn 500 ms)` | `Pressed` không có hẹn giờ nên không có gì để huỷ trước; hết ngân sách hẹn giờ: `Idle`, cú nhấp vẫn tính |
| `Pressed(khác)` | `Complete(t)` | `Idle` | không phải cú nhấp |
| `Pressed` | `CancelPress` (nhả ra ngoài hàng, hoặc ở hàng khác) | `Idle` | chuỗi `Completed` (canvas) không bị đụng |
| bất kỳ | `Cut` (nhấn đích không đếm nhấp / thanh cuộn, mất focus cửa sổ, chạy lại engine) | `Idle` | |
| bất kỳ | `Lost(ids)` (đích bị gỡ/đặt lại; mất capture: vô hiệu, modal mở, cuộn khỏi khung) | `Idle` nếu đích thuộc `ids` | `retire` và `settle_capture` |
| `Completed(.., h)` | `Expire(h)` | `Idle` | hẹn giờ 500 ms bắn |

**Thứ tự hẹn giờ: huỷ → tạo (Codex list-r2 #1).** Bản đầu của hàm chuyển trả hẹn giờ cũ cho nơi gọi huỷ *sau* khi `arm` đã xin hẹn giờ
mới. Hẹn giờ cũ còn chiếm một chỗ của ngân sách nên khi ngân sách vừa đầy, `set_timer_after` từ chối, chuỗi về `Idle` và lần nhấn kế tiếp
bị tính lại từ 1 (canvas, nút, thanh tab; hàng danh sách không dính vì `Pressed` không có hẹn giờ lúc xin). Trước U-LIST, `register_click`
huỷ trước rồi mới tạo: đó là regression ở biên ngân sách. Sửa gốc: hàm chuyển nhận một `ClickTimers { cancel, arm }` thay cho closure
`arm` và **luôn** gọi `cancel(hẹn giờ cũ)` trước `arm()`; không còn `ClickEffect.cancel` để nơi gọi huỷ muộn. `arm` thất bại thì chuỗi về
`Idle`, hẹn giờ cũ đã huỷ, hẹn giờ mới không có: không có hẹn giờ mồ côi. Bốn nơi cài `ClickTimers`: host thật (`dispatch::HostClickTimers`,
huỷ và xin ở host, theo dõi `ui_timers`), `CanvasLife::click_lost` (không có host: gom hẹn giờ vào `retired_timers`, `UiApp` huỷ khi khung
chốt; dùng cho `retire` và `settle_capture`, nơi trước đây hẹn giờ bị bỏ quên ở host tới khi bắn), `NoTimers` (`Expire`, chạy lại engine) và
bản ghi thứ tự của test đơn vị.

Huỷ luôn về `Idle`, không về chuỗi trước (hẹn giờ của chuỗi trước đã bị huỷ lúc nhấn; một lần nhấn bị ngắt không phải nhịp của nhấp
đúp): sai về phía an toàn, không bao giờ kích hoạt nhầm.

**Cơ chế dùng chung, đã kiểm cả các bên** (`grep` mọi chỗ đụng chuỗi: `press`, `release`, `press_scrollbar`, `window_focus_lost`,
`settle_capture`, `CanvasLife::retire`, `UiApp::begin_rerun`, hẹn giờ `Timer` trong `app.rs`; tất cả qua `click_step`):
- **Hàng danh sách**: đếm khi hoàn tất (`CountOn::Complete`), vì số đếm quyết định thông điệp lúc nhả.
- **Canvas có bộ nhận, nút, thanh tab**: giữ `CountOn::Press`, tức hành vi cũ không đổi (đếm theo lần nhấn như hệ điều hành).
  Với canvas đây là hợp đồng U-CANVAS có test (`tests/canvas.rs`: nhả ngoài canvas vẫn là nhấp đúp lần sau; lần nhả bị mất rồi nhấn
  lại báo `CaptureLost` và số đếm 2). Với nút và thanh tab không có thông điệp nào phụ thuộc số đếm (chỉ `Harness::click_count` thấy).
  **Cần chủ dự án quyết**: nếu muốn canvas cũng đếm khi hoàn tất thì chỉ cần đổi một dòng ở `dispatch::press` (`CountOn`) và sửa 2 test
  canvas; tôi không đổi vì ngoài phạm vi list-r1 và đổi hợp đồng đã merge của U-CANVAS.
- Lỗi cùng loại ở widget khác: **không có** ở nút/thanh tab (số đếm không dẫn tới thông điệp nào); canvas là hợp đồng như trên.
- Nhả không còn chủ capture (nhả lạc) **không đụng chuỗi**: lần nhấn đang giữ không bao giờ mất chủ mà chuỗi còn `Pressed` (mọi
  đường mất capture đều qua `Cut`/`Lost`/lần nhấn mới).

## Hợp đồng Invalidation (H1, H3, H5, H6)

| Thay đổi | Cờ |
|---|---|
| `ListEntry`: tiêu đề/`collapsed`/chữ chính/phụ/`leading`/`trailing`/`selected`/`grouped`, tiêu đề ↔ mục | PAINT (không bao giờ LAYOUT: hàng cao cố định `list_row_height`) |
| `on_select`/`on_activate`/`on_toggle` | không cờ (H3: thông điệp không vào vẽ) |
| số hàng/thứ tự đổi (kể cả thu/mở nhóm) | STRUCTURE trên node `list`; hàng tiêu đề của nhóm chỉ PAINT |
| `state.active_item` | PAINT |

`classify` và `classify_state` vẫn exhaustive (không `_ =>`); mẫu của test phủ trường (`samples()`) có thêm `list` và
`list_entry`. Phụ thuộc mới của quy tắc 4 (danh sách đóng các thứ vẽ phụ thuộc): **rect của hàng hoạt động → node `list`**
(vòng focus). Test: `a_list_row_never_asks_for_layout`, `swapping_a_header_for_an_item_is_a_paint_only_change`,
`collapsing_a_section_is_structure_on_the_list_and_paint_on_its_header` (trong `invalidation.rs`), cộng test phủ trường có sẵn.

## Phát hiện → bất biến → test

Không có Codex review nào cho WP này tại thời điểm viết; bảng dưới là các bài học của chủ dự án (đề bài) và các lỗi tôi tự gặp khi
làm, mỗi dòng đã có test.

| # | Phát hiện / bài học | Bất biến | Test |
|---|---|---|---|
| 1 | Mọi đường input đi qua một cổng | ↑/↓/Home/End nhấn và lặp cùng qua `list_navigate`; lặp của Enter/Space/←/→ không làm gì | `holding_down_arrow_keeps_moving_but_enter_space_and_left_do_not_repeat`, `a_held_left_collapses_once_and_the_repeats_change_nothing`, `a_repeat_of_a_key_that_was_not_pressed_on_the_list_does_nothing`, mô hình ngẫu nhiên |
| 2 | Hit-test/audit/thứ tự focus dùng một định nghĩa vùng | hàng là node của `InputIndex`; không có phép tính vùng nào trong `list.rs` | `touch_targets_contrast_and_text_sizes_pass_in_both_themes`, `a_modal_blocks_keys_clicks_and_focus_of_the_list_below_it`, `only_rows_intersecting_the_clip_are_painted` |
| 3 | Thuộc tính mới có hàng trong `classify` | không có `_ =>`; `active_item` và các trường hàng có phân loại | mẫu `samples()` + 3 test ở trên |
| 4 | Mô hình tham chiếu ngẫu nhiên | 120 hạt × 40 thao tác (phím, nhấp, con lăn, Tab, đổi dữ liệu): thông điệp, mục chọn, thu/mở, hoạt động, focus, hình học hàng, đúng một vòng trên hàng hoạt động, hàng hoạt động nằm trong khung sau phím | `random_reference_model_agrees_with_the_widget`, `the_reference_model_is_deterministic_and_actually_exercises_every_key` |
| 5 | Doc không hứa hơn mã | câu "luôn/không bao giờ" có test; câu về vòng focus trong clip đã đổi thành điều kiện cụ thể | xem các test trên; doc vòng focus ở `widgets/list.rs` |
| 6a | Modal | hàng dưới modal không nhận phím/chuột/focus; modal mở giữa nhấn và nhả huỷ cú nhấp; phím nhấn trước khi modal mở bị quên | `a_modal_blocks_...`, `a_modal_opening_during_a_press_cancels_the_row_click`, `keys_pressed_before_a_modal_opens_are_forgotten` |
| 6b | ScrollView | reveal qua `ScrollIntent`, không cuộn riêng; nhấp không cuộn; con lăn huỷ reveal đang chờ; 300 hàng tới mục 250 đúng độ lệch `(250+1)*28-280` | `keyboard_scrolls_the_active_item_into_view_300_rows_to_item_250`, `moving_up_scrolls_back_and_stops_exactly_at_the_top_edge`, `clicking_a_row_does_not_scroll`, `wheel_over_rows_scrolls_the_scroll_view_and_cancels_the_pending_reveal` |
| 6c | Tab | một điểm dừng; Tab/Shift+Tab rời danh sách | `tab_is_one_stop_for_the_whole_list`, mô hình |
| 7 | Hàng bị gỡ/vô hiệu/cuộn khỏi khung/mất focus cửa sổ giữa nhấn và nhả | không phát cú nhấp nào; chuỗi nhấp sau đó là nhấp đơn | `a_row_removed_while_pressed_cancels_the_click`, `a_row_scrolled_out_of_view_or_disabled_while_pressed_cancels_the_click`, `losing_window_focus_between_press_and_release_cancels_the_click` |
| 8 | Nhấp đúp: hẹn giờ chuỗi hết trước khi nhả | số lần nhấp ghi lúc nhấn | `a_long_press_still_counts_the_click_it_started`, `a_double_click_activates_and_a_slow_second_click_selects_again` |
| 9 | Hàng hoạt động biến mất do app đổi dữ liệu | luôn có hàng hoạt động hợp lệ sau mỗi khung (mục chọn, rồi hàng đầu) | `a_removed_active_item_falls_back_to_the_selected_then_the_first_row`, `collapsing_the_active_items_section_from_the_app_keeps_a_valid_active_row`, mô hình |
| 10 | Tương phản: ● màu `success` trên nền `selection` (sáng) chỉ 3,59:1 | huy hiệu trên hàng chọn dùng màu `on_surface`; trạng thái vẫn có biểu tượng riêng và nhãn chữ | `touch_targets_contrast_and_text_sizes_pass_in_both_themes` |
| 11 | Chạy gốc chứ không chạy từng chỗ | chỗ **duy nhất** quyết định ai nhận focus khi nhấn (`focus_owner`), chỗ duy nhất định nghĩa hàng hoạt động (`resolve_active`, `active_row`), một hàm vẽ/cuộn chung `ring_box` | đột biến m5, m8, m10 ở dưới |
| 12 (list-r1 #1) | Chuỗi nhấp tăng khi nhấn: nhấn A, nhả ngoài, nhấp A trong 500 ms ra `on_activate` thay vì `on_select` | chuỗi nhấp chỉ tăng khi cú nhấp hoàn tất; mọi đường huỷ về `Idle` (bảng ở mục "Chuỗi nhấp"); một hàm chuyển duy nhất | `a_press_cancelled_any_way_leaves_no_chain_for_the_next_click` (tham số hoá: nhả ngoài danh sách, nhả ở hàng khác, nhả bị mất rồi nhấn lại, modal mở, hàng bị gỡ, cuộn khỏi khung, vô hiệu, mất focus cửa sổ; mỗi đường: nhấn A, huỷ, nhấp A trong hạn phải là `on_select` và số đếm 1), `a_cancelled_press_after_a_completed_click_drops_the_chain_instead_of_resuming_it`, `random_click_sequences_agree_with_the_chain_state_table` (300 hạt × 50 thao tác nhấn/nhả/thời gian/mất focus so với mô hình viết lại từ bảng, PRNG xorshift tự viết), test đơn vị `only_a_completed_press_extends_the_chain`, `a_canvas_counts_at_the_press_and_a_cancelled_press_keeps_its_chain` |
| 13 (list-r1 #2) | Mô hình "đúng một vòng focus" chỉ kiểm `<= 1`, rỗng thì bỏ qua kiểm vị trí | khi danh sách có focus và hàng hoạt động giao clip của `ScrollView`: **đúng một** vòng, đúng chỗ; không focus: 0 vòng | `random_reference_model_agrees_with_the_widget` (hàm `check`) |
| 14 (list-r1 #3) | Note ghi `UiRuntime::set_active_item` là API công khai nhưng mã là `pub(crate)` | doc đúng mã: setter nội bộ | không cần test (mục "Thêm mới") |
| 15 (list-r2 #1) | Hàm chuyển xin hẹn giờ mới **trước** khi huỷ hẹn giờ cũ: host đầy ngân sách từ chối, chuỗi về `Idle`, lần nhấn kế tính lại từ 1 (canvas, nút, thanh tab) | mọi bước đổi hẹn giờ huỷ cũ **rồi** tạo mới trong hàm chuyển duy nhất (`ClickTimers`); tạo thất bại thì `Idle` và không có hẹn giờ mồ côi | `tests/click_timer_budget.rs`: `a_full_timer_budget_does_not_break_the_click_chain` (canvas/nút/tab/hàng, host có ngân sách bằng số hẹn giờ đang dùng), `an_empty_timer_budget_counts_every_click_as_one_and_leaves_no_timer`, `losing_the_budget_midway_drops_the_chain_without_an_orphan_timer`, `random_clicks_with_a_random_timer_budget_match_the_model` (40 ca × 40 bước, ngân sách ngẫu nhiên 0/1/3, 4 loại widget, mô hình tối thiểu); đơn vị `a_step_cancels_the_old_timer_before_it_arms_a_new_one` |
| 16 (list-r2 #2) | Vùng cắt chữ huy hiệu kéo tới mép phải hàng, đè lên vùng chữ chính và chữ cuối hàng (vẽ sau): huy hiệu dài + `trailing` chồng chữ | **một** hàm bố cục hàng (`RowGeometry::compute`) cho icon, chữ huy hiệu, chữ chính, chữ cuối hàng: các vùng không giao nhau và nằm trong hàng; hàng hẹp cắt chữ chính trước, rồi huy hiệu; chữ cuối hàng giữ nguyên (tối đa 40% hàng, không đè icon). Hit-test và audit làm việc theo cả hàng (không có vùng con), nên không có chỗ nào khác tính lại | đơn vị `random_rows_have_disjoint_regions_inside_the_row` (2 theme × 3000 hàng: độ rộng 64–400 dp, huy hiệu ngắn/dài/không chữ, chữ cuối hàng ngắn/dài/không có, chữ chính/phụ, thụt vào; PRNG tự viết), `a_long_badge_text_and_a_trailing_text_do_not_overlap`, `narrow_rows_cut_the_main_text_before_the_badge_and_keep_the_trailing_text`; golden `narrow_badge_trailing_light` (hàng 140 dp, huy hiệu chữ dài + chữ cuối hàng; golden chỉ của WP này) |
| 17 (list-r2 #3) | Note viện dẫn `UI-TERM-WPS.md` §4.13 và `TERM-APP-SPEC.md` §7.2 không có trong repo | note nói rõ hai tài liệu nằm ngoài repo và chép các điểm đặc tả mà WP bám/lệch | không cần test (đầu note) |
| 18 (list-r3 #1) | Test `the_reference_model_is_deterministic_and_actually_exercises_every_key` chỉ so hai chuỗi PRNG rồi `let _ = m.key(key)` không kiểm kết quả: xanh dù một phím không có tác dụng, và không chứng minh kịch bản ngẫu nhiên đi qua mọi phím | mô hình ghi bộ đếm theo ô (phím × nhánh: dời / bị kẹp ở biên / bật-tắt nhóm / kích hoạt / chọn / không làm gì kèm lý do: tiêu đề không `on_toggle`, nhóm đã thu, mục không nhóm, mục của nhóm không `on_toggle`, danh sách rỗng); test ngẫu nhiên **assert mọi ô dự kiến (`model::EXPECTED`, 24 ô) có số đếm > 0** sau 120 hạt × 40 thao tác (kịch bản thật, không nhét kịch bản cố định). Danh sách rỗng không có trong `EXPECTED` vì kịch bản không bao giờ để danh sách rỗng có focus (Tab bỏ qua nó, `run` thả focus), nên do test xác định phủ. Mỗi phím còn có kết quả dự kiến cụ thể (trước -> sau, thông điệp) trên danh sách nhỏ, kiểm **cả trên mô hình lẫn widget thật** | `random_reference_model_agrees_with_the_widget` (so với widget sau mỗi thao tác **và** assert phủ đủ ô; thông báo lỗi liệt kê ô thiếu và bộ đếm), `every_key_has_the_expected_effect_on_small_lists_in_the_model_and_the_widget` (28 ca), `every_key_on_an_empty_list_does_nothing_in_the_model`, `the_random_scenarios_are_deterministic` (cùng hạt cho cùng chuỗi PRNG và cùng bộ đếm phủ; hạt khác cho chuỗi khác) |
| 19 (list-r3 #2, nhỏ) | Doc `widgets/list.rs` nói chỉ có "hai nơi" ghi `active_item` trong khi mã có ba đường ghi | doc nói đúng: ba đường ghi (`press`, `list_navigate`, `settle_active`) thuộc hai nhóm nguồn (thao tác của người dùng; chốt khung); doc của `settle_active` ở `dispatch.rs` gọi nó là đường thứ ba | không cần test (doc) |

## Test

`cargo test -p macon-ui --test list` (51 test + 1 bench `#[ignore]`) và 7 test đơn vị trong `widgets/list.rs`, 3 test mới trong
`invalidation.rs`.

- **Golden** (`tests/golden/list/`, chỉ của WP này): thanh bên sáng/tối (spec 7.2), thanh bên có vòng focus sáng/tối (4 tệp), và hàng hẹp
  140 dp có huy hiệu chữ dài cùng chữ cuối hàng (`narrow_badge_trailing_light`, list-r2 #2).
- **Hẹn giờ nhấp đúp khi hết ngân sách** (list-r2 #1): `tests/click_timer_budget.rs` (4 test, host giả có ngân sách).
- **Hình học hàng** (list-r2 #2): 3 test đơn vị trong `widgets/list.rs` (mô hình ngẫu nhiên các vùng không giao nhau).
- **Mô hình phím có đếm phủ** (list-r3 #1): `random_reference_model_agrees_with_the_widget` assert 24 ô (phím × nhánh) đều được kịch bản ngẫu nhiên chạm; `every_key_has_the_expected_effect_...` (28 ca trước -> sau trên 5 danh sách nhỏ, mô hình và widget).
- **Bàn phím**: một điểm dừng Tab; ↑/↓ kẹp ở hai đầu, Home/End; mục chọn làm hoạt động ban đầu; Enter/Space (có và không có
  `on_activate`); ←/→ thu/mở; tiêu đề không có `on_toggle`; phím có bổ trợ bị nuốt; giữ phím (lặp).
- **Cuộn**: 300 hàng tới mục 250 bằng phím; lên lại và dừng đúng mép; nhấp không cuộn; con lăn huỷ reveal; danh sách không nằm trong `ScrollView`.
- **Chuột**: nhấp chọn và lấy focus; nhấp đúp kích hoạt; nhấp chậm là nhấp đơn; hai hàng khác nhau không là nhấp đúp; tiêu đề thu/mở một
  lần; nhấn ở hàng này nhả ở hàng khác không là nhấp; con trỏ tay; hover/pressed.
- **Vô hiệu, modal**; kiểm `audit_text_contrast`, `audit_targets`, `audit_text_sizes` ở cả hai theme.
- **Khoá trùng giữa nhóm và mục** là lỗi `reconcile`.

## Đột biến (mutation) đã thử trên mã

Mỗi đột biến sửa một chỗ trong bản sao của cây, chạy `cargo test -p macon-ui --test list --lib` trên home1. Kết quả mong đợi: đỏ.

| Đột biến | Bị bắt bởi |
|---|---|
| ↓ quay vòng ở cuối | test đơn vị `up_down_clamp_at_the_ends_and_home_end_jump` |
| ← trên mục không nhảy lên tiêu đề | test đơn vị `left_collapses_and_right_expands_only_when_it_changes_something` |
| `settle_active` không ghi | 10 test tích hợp (kể cả mô hình) |
| bỏ `ScrollIntent::KeyboardFocus` khi dời mục | `keyboard_scrolls_the_active_item_into_view_300_rows_to_item_250`, `moving_up_...`, mô hình |
| `focus_owner` luôn `None` | `a_click_selects_focuses_...`, `clicking_a_row_does_not_scroll`, mô hình |
| nhấp lần ba cũng kích hoạt | test đơn vị `clicks_select_on_odd_counts_and_activate_on_even_counts` |
| bỏ nhánh "mục chọn" của `resolve_active` | test đơn vị `resolve_prefers_stored_then_selected_then_first` |
| cuộn cả danh sách thay vì hàng hoạt động | `keyboard_scrolls_...`, `moving_up_...`, mô hình |
| bỏ vạch chọn 2 dp | 3 golden + `rows_are_list_row_height_and_selection_has_fill_and_bar` |
| nhấn không đặt hàng hoạt động | `a_click_selects_...`, mô hình |
| nhấp bỏ qua số lần nhấp | 3 test nhấp + mô hình |
| **(list-r1)** tăng chuỗi lúc nhấn như cũ (hàng đếm `CountOn::Press`, số đếm lúc nhả đọc từ chuỗi) | đỏ 3 test: `a_press_cancelled_any_way_leaves_no_chain_for_the_next_click`, `a_cancelled_press_after_a_completed_click_drops_the_chain_instead_of_resuming_it`, `random_click_sequences_agree_with_the_chain_state_table` |
| **(list-r2 #1)** hàm chuyển xin hẹn giờ mới trước, huỷ hẹn giờ cũ sau (như bản r1) | đỏ 3 test: `a_full_timer_budget_does_not_break_the_click_chain`, `random_clicks_with_a_random_timer_budget_match_the_model`, đơn vị `a_step_cancels_the_old_timer_before_it_arms_a_new_one` (hai test còn lại của tệp không phụ thuộc thứ tự nên vẫn xanh) |
| **(list-r2 #2)** vùng chữ huy hiệu kéo tới mép phải hàng như cũ | đỏ 4 test: `a_long_badge_text_and_a_trailing_text_do_not_overlap`, `random_rows_have_disjoint_regions_inside_the_row`, `narrow_rows_cut_the_main_text_before_the_badge_and_keep_the_trailing_text`, golden `narrow_badge_trailing_light` |
| **(list-r3 #1)** một phím vô hiệu **trong widget** (Home hoặc End không làm gì; Space trên mục không gửi `on_select`; ← trên mục của nhóm không nhảy lên tiêu đề; → trên tiêu đề đã thu không gửi `on_toggle`) | mỗi đột biến làm đỏ cả `random_reference_model_agrees_with_the_widget` và `every_key_has_the_expected_effect_...` (`the_random_scenarios_are_deterministic` cũng đỏ vì nó chạy `model::run`) |
| **(list-r3 #1)** một phím vô hiệu **trong mô hình** (Home không dời; → không gửi thông điệp khi mở nhóm) | đỏ `random_reference_model_agrees_with_the_widget` và `every_key_has_the_expected_effect_...` (mô hình lệch widget; ô "Home moved" cũng về 0) |
| **(list-r3 #1)** kịch bản ngẫu nhiên không bao giờ bấm → (thay → bằng ← trong danh sách phím của `run`) | đỏ `random_reference_model_agrees_with_the_widget`: "không chạm các ô [... ArrowRight ...]" (mô hình và widget vẫn khớp nhau, chỉ phép đếm phủ bắt được) |
| tiêu đề thu/mở cả khi nhấp đúp | test đơn vị `clicks_select_on_odd_counts_...` |
| **Sống sót**: ← cũng được lặp khi giữ phím | **đột biến tương đương**: sau lần ← đầu nhóm đã thu và hàng hoạt động là tiêu đề đang thu, nên lần lặp ← là không làm gì dù có cho lặp hay không; không có hành vi quan sát được để viết test. Test `a_held_left_collapses_once_and_the_repeats_change_nothing` ghi lại kết quả quan sát được. |

(Lần chạy đầu của đột biến "bỏ `ScrollIntent`" không áp dụng đúng — mẫu sed không khớp nên không có kết quả; đã làm lại bằng `perl`
và bị bắt như trong bảng.)

## Hiệu năng (R0-BENCH)

`cargo test --release -p macon-ui --test list -- --ignored --nocapture bench` (`bench_list_rows`; chỉ in số, không assert thời gian;
có assert hàng hoạt động sau 100 lần ↓). Cây: cột [`ScrollView` (vùng nhìn 280 dp) chứa danh sách phẳng n mục, nút]; đo chữ giả
(không font). home1 (máy dùng chung, tải ~5 lúc đo: số có nhiễu), **một lượt đo** (30 khung ép vẽ, 100 lần nhấn ↓):

| số hàng | khung đầu (dựng từ đầu) | khung ép vẽ, không có gì đổi (p50) | **một lần nhấn ↓** (nhấn + nhả, dựng lại, cuộn vào khung) p50 / p95 / p99 |
|---:|---:|---:|---:|
| 300 | 2,9 ms | 20 µs | **2,8** / 3,0 / 3,0 ms |
| 10.000 | 69,7 ms | 196 µs | **106** / 110 / 118 ms |

- "Một lần nhấn ↓" gồm **hai** sự kiện (nhấn và nhả) mỗi sự kiện kéo theo một khung; không tách riêng trong số đo.
- **Ngân sách**: ở 300 hàng (cỡ thanh bên thật) một lần nhấn nằm dưới một khung 60 Hz (16,7 ms) với biên rộng. **Ở 10.000 hàng
  nó vượt** hàng chục lần ngân sách một khung (và cũng vượt dù chia đôi cho hai sự kiện): `ListView` **không ảo hoá**, mỗi hàng là
  một node, nên chi phí dựng khung là O(số hàng) (view, reconcile, layout, chỉ mục), đúng loại chi phí toàn cây mà U7 đã ghi nhận
  và ADR 0017 giao cho U-R3/U-L1..L3. Paint không phải nguồn: nhờ cắt theo clip, một khung chỉ vẽ phần thấy được (khung ép vẽ 0,2 ms
  ở 10.000 hàng). Không sửa ở WP này: ảo hoá danh sách là việc riêng (ADR mục 2 "Phi mục tiêu").
- Khuyến nghị cho app: danh sách dài hàng nghìn mục cần phân trang/lọc ở phía app cho đến khi có ảo hoá.
- Không đo được: số lần cấp phát (`unsafe_code = "forbid"`).

## Chưa kiểm / không chắc

- **Chờ chạy ban đêm (GPU/cửa sổ thật)**: nhóm `offscreen_*` và mọi thứ chạm GPU/cửa sổ thật không chạy ở đây (cổng bỏ `--skip
  offscreen_`; không chạy window/GPU trên máy này). Danh sách vẽ qua `DisplayList` thuần CPU nên golden là bằng chứng chính; hình
  thật (chữ thật, chevron ▾/▸ bằng font thật) chưa được nhìn trên GPU.
- **Chữ dùng số đo danh nghĩa** (0,5 em mỗi ký tự, như `tabs`): với font thật, chữ cuối hàng (`trailing`) có thể lệch vài dp khỏi mép phải
  và chữ chính dài bị cắt thô theo vùng (không có "…").
- **Không ảo hoá** (xem trên).
- **Mục hoạt động không tự theo mục chọn do app đổi**: app đặt `selected` cho mục khác thì hàng hoạt động giữ nguyên (chỉ rơi về mục chọn
  khi hàng đã lưu biến mất). Đây là chủ ý (hoạt động là con trỏ bàn phím), ghi ở `//!` của `widgets/list.rs`.
- **`Element::disabled` chỉ vô hiệu các hàng có lúc gọi**; hàng thêm sau bằng `with_child` thì không (doc của hàm nói rõ).
- **Huy hiệu trên hàng chọn dùng `on_surface`** thay vì màu trạng thái (lý do ở bảng, dòng 10): màu trạng thái chỉ còn ở hàng không chọn.
- **PageUp/PageDown** và gõ-để-tìm chưa có (đặc tả không nêu).
- Chưa merge `main` mới nhất vào nhánh này sau lần gộp đầu (xem lịch sử commit cho lần gộp cuối).
