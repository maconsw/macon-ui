# U-TABS: thanh tab (`TabBar`)

Chỉ **cộng thêm** API công khai (mọi mục là `Experimental:`); không đổi chữ ký có sẵn. Gộp vào `CHANGELOG.md` mục
"Unreleased" ở mốc. Tuân hợp đồng Invalidation (ADR 0017 QĐ-2, QĐ-6 H1, H3, H5, H6).

## Thêm mới (`widgets::tabs`)

- `StatusBadge { icon, text, color, label }` (`#[non_exhaustive]`; dựng bằng `StatusBadge::new(icon, color, label)` và
  `.text(..)`: bên ngoài crate không dựng được struct `non_exhaustive` bằng literal).
- `Tab<Msg> { key, label, status, on_select, on_close }` (`#[non_exhaustive]`): `Tab::new`, `.status(..)`, `.closable(..)`.
- `TabBar<Msg>`: `TabBar::new`, `.selected(key)`, `.tab_width(min, max)` (mặc định 96 và 220 dp); thêm các hàm đọc `tabs()`,
  `selected_key()` (khoá của tab **thật sự** được chọn: `None` khi chưa chọn hoặc khoá không khớp tab nào, cùng điều kiện với
  `selected_index()`), `selected_index()` (O(1): tính một lần ở `.selected`), `strip(rect, scroll_offset, theme, scale)`,
  `close_visible(strip, index, hovered)` (cờ "nút đóng đã vẽ" của khung tính từ `strip`, xem "Khung đã vẽ" dưới).
- `Element::tab_bar(TabBar) -> Element`: chiều rộng mặc định `Fill(1.0)`.
- `ElementKind::TabBar(TabBar<Msg>)` (biến thể mới, tag `"tab_bar"`).
- `TabStrip`: hình học một thanh trong một hình chữ nhật cụ thể, nguồn **duy nhất** cho vẽ và hit-test
  (`compute`, `tab_rect`, `close_rect`, `tab_at`, `prev_button`, `next_button`, `has_scroll_buttons`, `strip_rect`,
  `visible_range`, `reveal`, `clamp_scroll`, `can_scroll_prev/next`, ...). Chỉ số ngoài phạm vi (kể cả `usize::MAX`) cho
  hình chữ nhật rỗng.
- Sự kiện **thuần**: `TabBar::hit_test(strip, vị_trí, hovered)`, `TabBar::click(strip, vị_trí, nút, hovered)`, `TabBar::key`,
  `TabBar::wheel`, kết quả là `TabResponse::{Ignored, Select, Close, Scroll}`; vùng bấm là
  `TabHit::{Tab, Close, ScrollPrev, ScrollNext}`. `hovered` là tab đang vẽ ở trạng thái hover (nút đóng chỉ bấm được khi hiện).
  Ba hàm `hit_test`, `click`, `close_visible` dựng **cùng** cấu trúc khung (`TabFrame`) mà `UiApp` vẽ và hit-test, từ `strip`
  (thanh không bị tổ tiên cắt).
- `WidgetState::hover_part: Option<usize>` (trường mới, `WidgetState` là `#[non_exhaustive]` nên không phá API): tab hover của
  khung đang vẽ (thanh đang hover); `UiApp` ghi nó một lần mỗi khung, ngay trước khi vẽ.

## Điểm nối đã sửa (đúng danh sách của quy tắc điểm nối)

`components.rs` (biến thể + `tag()`; thanh focus được mặc định), `layouts.rs` (`kind_layout`: lá cắt theo rect, sàn cao
`tab_bar_height`), `paint.rs` (nhánh vẽ, truyền tab hover, nhánh bán kính vòng focus), `widgets/mod.rs` (`pub mod tabs`),
`invalidation.rs` (xem dưới). Sau khi U6 merge (mục "Ghép với U6"): `dispatch.rs` (biến thể `Behavior::TabBar` và các nhánh của
nó; `TabPresses`, `commit_hover`, `frame_committed`), `app.rs` (`Env` mang khung đã vẽ `frames`; nhánh `Scroll`; `settle_tabs` khi
dựng khung; `redraw` ghi tab hover, vẽ rồi chốt khung), `runtime.rs` (`WidgetState::hover_part`, setter `set_hover_part` và
`set_scroll_offset` trả `bool` theo H5). `keyboard.rs`: **không đụng**.

Trong `paint.rs` ngoài các nhánh trên: `Painter::new`, `set_clip`, `finish` và trường `scale` thành `pub(crate)` để `widgets::tabs` đặt
clip riêng cho dải tab và để test đơn vị của nó dựng `Painter`; thêm `paint_frames` (`pub(crate)`: như `paint`, kèm khung đã vẽ của các
thanh tab; `paint` công khai gọi nó, chữ ký không đổi). Test mô hình nằm ở `src/widgets/tabs/model_tests.rs` (module con `#[cfg(test)]`
của `widgets::tabs`, cùng tệp widget theo quy tắc điểm nối; cần truy cập khung đã vẽ nội bộ qua `UiApp::tab_frames`, chỉ có khi test).

## Hành vi

- Cao `controls.tab_bar_height` (36). Tab rộng `clamp(rộng_thanh / số_tab, min_width, max_width)`; khi `số_tab × min_width` vượt bề rộng
  thì tab giữ `min_width` và thanh **cuộn ngang**: hai nút ◂ / ▸ rộng `controls.min_target` (24 dp) cao bằng thanh, độ lệch cuộn là
  `WidgetState::scroll_offset` (dp, ngang, được kẹp khi dùng: `NaN` về 0, `±∞` theo hướng). Nút ở đầu mút không cuộn thêm được
  thì **không vẽ** và không bấm được. Thanh hẹp hơn `3 × min_target` (72 dp) **không có nút cuộn**: dải tab là cả thanh, cuộn bằng
  con lăn và bàn phím (hai nút không bao giờ chồng nhau; trước đây ở 20 dp hai nút phủ cả thanh và nút phải không bấm được).
- Tab chọn: nền `surface` **và** vạch dưới 2 dp `primary`; chữ `on_surface`. Tab khác: chữ `text_secondary` trên nền thanh `surface_variant`.
- Nút đóng: cạnh `controls.tab_close_size` (28, không nhỏ hơn 24), sát mép phải tab; **hiện** ở tab đang chọn và tab hover của
  khung, khi nằm trọn trong phần thấy được của **chính** tab đó (tab ∩ dải tab ∩ clip của tổ tiên, cả hai chiều; tab hẹp hơn
  nút + `spacing.xs`, ví dụ `tab_width(24, 24)`, không có nút: mục "Codex tabs-r4"). Hit-test đọc **chính** khung đã vẽ (mục "Codex
  tabs-r3"): nút không vẽ ở khung đang hiển thị (chưa có khung nào vẽ nó, bị cắt bởi mép dải hay clip của tổ tiên) thì nhấp nút
  chính vào chỗ của nó là chọn tab. Nút cuộn bị clip của tổ tiên cắt cũng không vẽ, không bấm được. **Luôn đóng được bằng bàn
  phím** qua Delete trên tab đang chọn, và bằng nhấp giữa.
- Huy hiệu trạng thái: icon + chữ ngắn tuỳ chọn cùng màu `StatusBadge::color`; `label` là tên văn bản của trạng thái (khoá/kiểm thử/dự phòng; xem mục "Codex tabs-r5").
- Chỉ các tab giao với dải tab được vẽ và được xét khi hit-test; tìm tab chọn là O(1) (chỉ số tính một lần ở `.selected`). Vẽ và
  hit-test là O(số tab thấy được). Dựng thanh (`view`), phân loại invalidation và dựng chỉ mục input (bản sao của thanh) là O(số tab).
- Bàn phím (roving focus; tab đang focus **là** tab đang chọn nên không thêm state focus): ←/→ chuyển và chọn ngay, **vòng tròn** (mẫu
  tablist của WAI-ARIA; đặc tả không nói rõ, chọn vòng tròn), Home/End, Delete đóng tab đang chọn nếu đóng được, Enter/Space chọn.
  Tổ hợp có Ctrl/Alt/Logo bị bỏ qua (dành cho phím tắt của app, ví dụ `Ctrl+Tab`).
- Chuột: nút chính chọn / đóng (nút ×) / cuộn một tab (nút ◂ ▸); nút giữa đóng tab dưới con trỏ nếu đóng được; con lăn cuộn ngang
  (`y < 0` hoặc `x < 0` sang phải, 48 dp mỗi dòng). Lần nhấn chốt đích (loại vùng, **khoá** tab) theo khung đã vẽ; lần nhả là cú nhấp khi khung
  đã vẽ lúc nhả còn vùng đó tại điểm nhả; lần nhấn mất hiệu lực (vùng biến mất ở một khung, mất focus cửa sổ, nhấn nút khác...) bị
  huỷ và lần nhả của nó không tới app (mục "Codex tabs-r3").
- Đưa tab chọn vào khung (`TabStrip::reveal`): thấy trọn khi dải tab rộng ít nhất một tab (thanh tràn rộng ≥ `min_width + 2 × min_target`,
  144 dp với mặc định); dải hẹp hơn thì mép trái tab căn với mép trái dải (thấy huy hiệu rồi đầu nhãn). Luôn idempotent. Tab chọn đang
  thấy thì vẫn thấy qua mọi lần dựng (reset do tổ tiên đổi loại, chèn/xoá tab, thu hẹp), trừ khi người dùng tự cuộn nó ra (quy tắc R7).

## Hợp đồng Invalidation (H1, H3, H5, H6)

- **H1**: `ElementKind::TabBar` có nhánh trong `kind_facts` (`match` đầy đủ) và hai hàm so có destructuring đầy đủ
  (`classify_tab_bar`, `classify_tab`); thêm trường vào `TabBar`/`Tab` mà chưa phân loại thì không biên dịch được. Test: `tab_bar_rows`
  trong `invalidation.rs` (20 hàng; hai hàng cuối mang tên `tab.on_select`, `tab.on_close`) cùng `table_covers_every_field` (đòi hàng cho mọi trường của `TabBar`, `Tab`, `StatusBadge`).
- Bảng QĐ-2 thêm: số tab/khoá/thứ tự/`min_width`/`max_width` đổi → `LAYOUT | PAINT` (không phải `STRUCTURE`: tab không có `WidgetId`
  riêng); `selected`, `label`, `status` (cả huy hiệu), `on_close` `Some` ↔ `None` → `PAINT`; giá trị `Msg` của `on_select`/`on_close`
  → không bit nào (như `Button.on_press`).
- **`WidgetState.scroll_offset` → `LAYOUT | PAINT`** (`classify_state`, bảng, test): **quyết định đã chốt** của PM (brief U7 giao cùng
  quy tắc cho `ScrollView`), không phải điểm lệch; Codex tabs-r3 nêu lại (#5b), không đổi mã. Lý do: `scroll_offset` của `TabBar` dời
  các tab bên trong một node không đổi `rect`, nên quy tắc 3 ("layout ⇒ paint khi rect đổi") không bắt được và kết quả incremental sẽ
  khác kết quả toàn bộ (quy tắc 7); `classify_state` không biết `tag`, nên dùng siêu tập an toàn cho mọi node. Ghi chú kiểm: trên
  `origin/main` (sau U6) `classify_state` vẫn cho `LAYOUT`; bit `PAINT` đến từ commit `3348a96` của nhánh này, nên cụm "đã merge ở U6"
  trong yêu cầu không khớp mã, còn quyết định thì khớp brief U7.
- **H3**: lệnh vẽ của thanh chỉ phụ thuộc thuộc tính của nó, `LayoutNode` của nó, `WidgetState::scroll_offset` của nó và `PaintInput`;
  không đọc state của anh em. Clip của thanh là `LayoutNode::clip` (= rect) giao với dải tab.
- **H5**: tái dùng `scroll_offset` cho độ lệch cuộn ngang; thêm **một** trường `WidgetState::hover_part` (tab hover của khung) khi
  ghép với U6, có hàng `PAINT` trong bảng, nhánh trong `classify_state` (destructuring đầy đủ) và 4 hàng test (`state.hover_part`).
  Runtime chỉ đổi hai trường này qua setter `pub(crate)` trả `bool`: `set_scroll_offset`, `set_hover_part` (chỉ gọi ở
  `dispatch::commit_hover`, ngay trước khi vẽ; `set_hover` xoá `hover_part` của widget cũ). Khung đã vẽ (`TabFrame`) là hàm thuần của
  các đầu vào H3 nên H3 giữ nguyên.
- **Chi phí phân loại** (Codex tabs-r1 #7): mục "Chi phí" của `invalidation.rs` nay nêu ngoại lệ `TabBar`: một cặp node `TabBar` là
  O(T + Bₜ) với T số tab ghép cặp và Bₜ số byte khoá, nhãn, chuỗi huy hiệu được so; cả cây O(N + T + B).
- `TabBar::selected_index` (trường nội bộ mới, suy ra từ `selected` và `tabs`) có trong destructuring của `classify_tab_bar` với `_`:
  không phải thuộc tính riêng, đổi nó luôn kèm đổi `selected` hoặc `tabs` (đã cho bit).
- **H6**: mỗi tab có `key`; `TabBar::selected` so theo khoá, không theo chỉ số.

## Ghép với U6 (sau khi U6 merge vào `main`)

Đã gộp `origin/main` (U6: focus, hover, nhấn, capture, phím vật lý). Xung đột duy nhất ở `invalidation.rs` (U6 thêm
`WidgetState.focused` vào `classify_state`, U-TABS thêm `classify_tab_bar` và đổi `scroll_offset` thành `LAYOUT | PAINT`): giữ cả hai,
`classify`/`classify_state` vẫn destructuring đầy đủ (không nhánh `_`), bảng test có hàng cho mọi trường của cả hai bên.
`behavior_of` của U6 không có nhánh `_` nên commit gộp thêm ngay nhánh `TabBar` (tạm `Inert`) để biên dịch.

Đặc tả 4.12 đòi nhấp chọn, nhấp × đóng, nhấp giữa đóng, cuộn bằng con lăn và nút, bàn phím roving, nút đóng hiện khi hover; U6 có đủ
điểm ghép (chỉ mục input, `Behavior`, `key_action`, `sync_pointer`, setter state), nên cả 8 điểm ghép ghi ở bản trước đều đã làm
(chi tiết ở `//!` của `dispatch`, mục "Thanh tab"):

1. **Hit-test**: `Behavior::TabBar` (bản sao của thanh) chọn thanh; vùng con đọc từ **khung đã vẽ** (`TabFrame`, `UiApp::frames`,
   `Env::frames`), dựng trong `paint` và thay khi vẽ khung mới (mục "Codex tabs-r3").
2. **Chuột**: máy trạng thái `TabPresses` (mục "Codex tabs-r3", quy tắc R3–R6): lần nhấn ghi **đích** (thân tab, nút × đã vẽ, ◂, ▸;
   tab theo khoá) từ khung đã vẽ, lần nhả là cú nhấp khi khung đã vẽ lúc nhả còn vùng đó tại điểm nhả. Nhấp giữa trên tab đóng được
   phát `on_close` (nhả trên tab cùng khoá) và không tới app; ở chỗ khác chuyển tiếp như cũ. Lần nhấn bị huỷ (một chỗ:
   `TabPresses::cancel`) khi chốt khung (`dispatch::frame_committed`), mất focus cửa sổ, nhấn nút khác; lần nhả của nó không tới app.
3. **Bàn phím**: thanh focus được mặc định; ←/→/Home/End/Enter qua bước 1.5, Space/Delete qua bước 1.3 của U6; phím khác bị thanh
   nuốt (như nút).
4. **Con lăn**: `PlatformEvent::Scroll` trên thanh tràn cuộn dải tab; không cuộn được thì đi tiếp cho app (trước đây mọi `Scroll`
   tới app).
5. **Tab chọn trong dải** (`dispatch::settle_tabs`, quy tắc R7): khi dựng khung, so với **khung đã vẽ** (không phải chỉ mục cũ): thanh
   mới hay bị reset, tab chọn đổi (khoá hay chỉ số), hay tab chọn đang thấy ở khung đã vẽ mà độ lệch chưa bị người dùng đổi thì
   `TabStrip::reveal`; còn lại giữ độ lệch người dùng chọn.
6. **Hover theo tab**: `WidgetState::hover_part`, ghi ở `dispatch::commit_hover` ngay trước khi vẽ (cùng `TabFrame::compute`);
   `PointerMoved` chỉ xin khung khi tab dưới con trỏ khác tab hover của khung đã vẽ.
7. **`disabled`**: dùng chính sách của U6 (không hover, nhấn, focus); thêm: nhấp giữa và cuộn trên thanh vô hiệu đi tiếp cho app.
8. **`audit_targets`**: test qua `Harness` (0 lỗi, thanh có trong `interactive_ids`); vùng bấm con kiểm ở
   `touch_targets_are_at_least_24_dp`.

Test qua `UiApp` thật (`Harness`, `tests/tabs.rs`, mục "Ghép sự kiện vào U6"): `clicking_a_tab_in_the_ui_selects_it_focuses_the_bar_and_passes_audit_targets`,
`hovering_a_tab_shows_its_close_button_and_clicking_it_closes_the_tab`, `a_press_and_a_release_on_different_tabs_is_not_a_click`,
`a_middle_click_closes_the_tab_under_the_pointer_without_reaching_the_app`, `the_wheel_scrolls_an_overflowing_bar_and_other_scrolls_reach_the_app`,
`scroll_buttons_scroll_one_tab_through_the_ui`, `the_keyboard_on_the_focused_bar_selects_closes_and_reveals_the_selected_tab`,
`an_app_side_selection_change_reveals_the_tab_and_leaves_user_scrolling_alone`, `a_disabled_bar_takes_no_focus_click_middle_click_or_wheel`;
sau Codex tabs-r2 thêm `press_rebuild_release_table` (22 hàng) và `a_narrow_bar_reveals_the_start_of_the_selected_tab_and_stays_put`;
cộng 4 hàng `state.hover_part` trong `invalidation.rs`.

Giới hạn còn lại: lần lặp của phím mà thanh đã xử lý bị nuốt (quy tắc lặp của U6: lặp không kích hoạt lại widget), nên giữ ←/→ chỉ
chuyển một tab; chưa có nhập cảm ứng (nút đóng của tab không chọn chỉ hiện bằng hover chuột); `Behavior::TabBar` sao chép thanh mỗi lần
dựng khung (O(số tab), cùng bậc với `view`); `settle_tabs` duyệt mọi node mỗi lần dựng khung (O(số node)).

## Sau Codex tabs-r1

Không mục nào chặn. Cả 7 mục được kiểm bằng mã thật và đều đúng; không bác bỏ mục nào.

- **#1 (sửa)**: hit-test trả `Close` chỉ theo `on_close` và `close_rect`, trong khi nút chỉ vẽ ở tab chọn hoặc hover (và `paint.rs`
  truyền `hovered = None`). Nay một hàm `TabBar::close_visible` cho cả hai; `hit_test`/`click` nhận `hovered`. Test:
  `a_primary_click_where_a_hidden_close_button_would_be_selects_the_tab`, `a_close_button_cut_by_the_strip_edge_is_neither_drawn_nor_clickable`,
  `hovering_a_tab_shows_its_close_button_and_clicking_it_closes_the_tab` (qua UI).
- **#2 (sửa)**: thanh 20 dp có hai nút cuộn chồng nhau phủ cả thanh. Nay nút chỉ có khi thanh rộng ≥ `3 × min_target`
  (`has_scroll_buttons`); test `a_bar_too_narrow_for_scroll_buttons_has_none_and_still_works` (72 dp có nút; 71 và 20 dp không).
- **#3 (sửa test, chốt chính sách)**: test vùng bấm đo `tab_rect` nguyên vẹn. Nay đo phần nhận click (`tab_rect ∩ strip_rect`) và kiểm
  hit-test đúng bằng phần đó (có offset 80 dp như ví dụ của Codex). Chính sách như `audit_targets` của U6: tab nằm trọn trong dải
  ≥ 24 dp; tab ở mép bị cuộn khuất một phần chỉ nhận click ở phần lộ ra (có thể < 24 dp, phụ thuộc vị trí cuộn); chọn tab hay `reveal`
  đưa tab trọn vào dải (test cho mọi tab); nút đóng chỉ hiện khi nằm trọn trong dải nên luôn ≥ 24 dp.
- **#4 (sửa)**: chỉ số tab chọn tìm tuyến tính mỗi lần vẽ. Nay tính một lần ở `.selected` (`selected_index` là O(1)). Test
  `work_is_bounded_by_the_visible_tabs_not_by_the_tab_count` chọn tab cuối, khoá không có và tab đầu; bench chọn tab cuối.
- **#5 (sửa)**: `tab_rect(usize::MAX)` tràn ở `index + 1`. Nay chỉ số ≥ số tab cho hình chữ nhật rỗng (cả `close_rect`), phép tính
  trên f32 sau khi kiểm; test `out_of_range_tab_indices_give_empty_rects` và `hostile_inputs_never_panic` (thêm `usize::MAX`).
- **#6 nhỏ (sửa)**: `Lines { x: f32::MAX }` × 48 thành `+∞` rồi bị kẹp về 0. Nay bước cuộn tính bằng f64 và kẹp theo hướng;
  `clamp_scroll` cũng kẹp `±∞` theo hướng, `max_scroll` luôn hữu hạn. Test `huge_wheel_steps_clamp_in_their_direction` (từ offset 100),
  `huge_tab_counts_and_widths_keep_the_scroll_finite`.
- **#7 nhỏ (sửa)**: mô tả chi phí (mục "Hợp đồng Invalidation" ở trên và `classify_tab_bar`).

## Codex tabs-r2: nhấn–nhả khi khung được dựng lại giữa hai sự kiện

Lớp lỗi: lần nhả được đối chiếu với lần nhấn bằng một **chỉ số** hay một **trạng thái** có thể đổi khi app dựng lại khung giữa hai
sự kiện. Quy tắc (viết trước khi sửa):

- Lần nhấn chốt một **đích** theo khung đang hiển thị: thanh (`WidgetId`), loại vùng (thân tab, nút ×, ◂, ▸) và **khoá** tab
  (`Tab::key`), không phải chỉ số. Nút × là đích chỉ khi nó đang hiện, theo `TabBar::close_visible` với tab hover lấy từ
  `WidgetState` (`hovered` + `hover_part`), đúng nguồn mà vẽ dùng.
- Lần nhả là cú nhấp khi và chỉ khi điểm nhả nằm **trong đích đó** ở khung lúc nhả: đích thân → bất kỳ chỗ nào của tab có khoá đó
  (kể cả chỗ của ×); đích × → nút × của tab có khoá đó, và nút đang hiện; đích ◂ / ▸ → cùng nút, còn dùng được. Nút giữa: đích là
  khoá của tab đóng được dưới con trỏ; nhả trên tab có cùng khoá thì đóng tab đó.
- Khung chốt mà thanh biến mất, bị reset, bị vô hiệu hay có vùng rỗng (bị cắt hoàn toàn) thì lần nhấn **mất khả năng kích hoạt**
  (nút chính: `settle_capture` huỷ capture; nút giữa: lần nhấn bị tước khi chốt khung), dù khung sau thanh trở lại. Lần nhả
  tương ứng vẫn bị nuốt (không tới app) nếu lần nhấn đã được thanh nhận.

Bảng (thanh rộng 600 dp, tab chọn `t0`; "30 tab" là thanh tràn, tab rộng 96 dp, `t1` ở 120–216 dp, chèn `moi` ở đầu thì `t0` sang đúng
ô của `t1`; "3 tab" là tab rộng 200 dp, thu hẹp về 300 dp thì tab rộng 100 dp). Mọi hàng: thứ tự nhấn → dựng khung (đổi) → nhả, và
không sự kiện nút nào tới app. Test: `press_rebuild_release_table` (`tests/tabs.rs`), mỗi hàng một lần chạy `Harness`.

| # | Nút | Nhấn ở | Đổi giữa nhấn và nhả (mỗi đổi một khung) | Nhả ở | Kết quả đúng |
|---|---|---|---|---|---|
| P1 | chính | thân `t1` (3 tab) | không đổi | cùng chỗ | `on_select(t1)` |
| P2 | chính | × `t1` đang hiện (hover) (3 tab) | không đổi | cùng chỗ | `on_close(t1)` |
| P3 | chính | thân `t1` (30 tab) | chèn tab ở đầu | cùng chỗ (nay là `t0`) | không gì |
| P4 | chính | thân `t1` (30 tab) | chèn tab ở đầu | thân `t1` ở chỗ mới | `on_select(t1)` |
| P5 | chính | × `t1` đang hiện (30 tab) | chèn tab ở đầu | cùng chỗ (nay là × của `t0`) | không gì |
| P6 | chính | thân `t1` (3 tab) | vô hiệu thanh, rồi bật lại | cùng chỗ | không gì |
| P7 | chính | thân `t1` (3 tab) | gỡ thanh, rồi thêm lại | cùng chỗ | không gì |
| P8 | chính | × `t1` đang hiện (3 tab) | con trỏ rời cửa sổ (mất hover, × của `t1` không còn vẽ) | cùng chỗ, không `PointerMoved` | không gì |
| P9 | chính | × `t1` đang hiện (3 tab) | mất hover rồi trỏ lại cùng chỗ (× vẽ lại) | cùng chỗ | không gì (từ Codex tabs-r3: × thôi vẽ ở một khung ⇒ huỷ; trước đó `on_close(t1)`) |
| P10 | chính | thân `t1` (3 tab) | mất hover | cùng chỗ | không gì (ui#136, `U-TOUCH-CANCEL.md`; trước đó `on_select(t1)`) |
| P11 | chính | thân `t1` (3 tab) | thu hẹp thanh còn 300 dp | cùng chỗ (nay là `t2`) | không gì |
| P12 | chính | × `t1` đang hiện (3 tab) | thu hẹp thanh còn 300 dp | cùng chỗ (nay ngoài thanh) | không gì |
| P13 | chính | thân `t1` (3 tab) | thanh rộng 0 (vùng rỗng), rồi rộng lại | cùng chỗ | không gì |
| P14 | chính | chỗ của × `t1` khi × **chưa vẽ** (không hover trước) (3 tab) | không đổi | cùng chỗ | `on_select(t1)` |
| M1 | giữa | `t1` (3 tab) | không đổi | cùng chỗ | `on_close(t1)` |
| M2 | giữa | `t1` (30 tab) | chèn tab ở đầu | cùng chỗ (nay là `t0`) | không gì |
| M3 | giữa | `t1` (30 tab) | chèn tab ở đầu | `t1` ở chỗ mới | `on_close(t1)` |
| M4 | giữa | `t1` (3 tab) | vô hiệu thanh, rồi bật lại | cùng chỗ | không gì |
| M5 | giữa | `t1` (3 tab) | gỡ thanh, rồi thêm lại | cùng chỗ | không gì |
| M6 | giữa | `t1` (3 tab) | mất hover | cùng chỗ | `on_close(t1)` |
| M7 | giữa | `t1` (3 tab) | thu hẹp thanh còn 300 dp | cùng chỗ (nay là `t2`) | không gì |
| M8 | giữa | `t1` (3 tab) | thanh rộng 0 (vùng rỗng), rồi rộng lại | cùng chỗ | không gì |

Mã trước khi sửa cho kết quả sai ở P3, P5, M2 (phát thông điệp của `t0`), P4, M3 (bỏ cú nhấp trên chính tab đã nhấn vì chỉ số
đã dời), P8 (đóng `t1` dù × không vẽ), P14 (đóng thay vì chọn), M4, M5, M8 (đóng `t1` dù lần nhấn đã mất hiệu lực). Đã kiểm trên
home1: chạy `tests/tabs.rs` mới trên mã của `cad3ec9` (mỗi hàng bắt lỗi riêng) thì đúng 10 hàng này hỏng, cùng
`a_press_and_a_release_on_different_tabs_is_not_a_click` và hai test `reveal` dưới.

## Sau Codex tabs-r2 (lịch sử, đã được r3 thay thế)

> **Lịch sử.** Mục này ghi cách sửa ở vòng r2; thiết kế đó đã được **thay thế** ở mục "Codex tabs-r3" dưới. Các tên
> `MiddlePress::Armed`/`Disarmed`, `TabBar::release`, `TabBar::middle_release`, `dispatch::settle_tab_presses` và `tabs::painted_hover`
> **không còn trong mã**: nay là `dispatch::TabPresses` (ô `Idle` / `Armed` / `Cancelled` cho nút chính và nút giữa),
> `TabFrame::target_at` / `middle_target` / `release_at` trên khung **đã vẽ**, và huỷ khi chốt khung (`TabFrame::has`, quy tắc R5).
> Đọc mục r3 cho API và hành vi hiện hành; "Nay" dưới đây là "nay" của r2.

Không mục nào chặn. Cả 5 mục được kiểm bằng mã thật và đều đúng; không bác bỏ mục nào.

- **#1 (sửa)**: nút chính lưu `TabHit` (chỉ số), nút giữa lưu `(WidgetId, usize)`. Nay đích là `TabTarget` (khoá tab) và
  `MiddlePress::Armed { bar, key }`; lần nhả đối chiếu khoá của tab dưới con trỏ (`TabBar::release`, `TabBar::middle_release`, O(1)).
  Test: hàng P3, P4, P5, M2, M3.
- **#2 (sửa)**: chốt khung chỉ huỷ capture của nút chính. Nay `dispatch::settle_tab_presses` (gọi khi chốt khung, sau `settle_capture`)
  tước lần nhấn giữa (`MiddlePress::Disarmed`, lần nhả chỉ bị nuốt) nếu thanh biến mất, bị reset, vô hiệu hay có vùng rỗng, và bỏ đích
  nút chính khi thanh không còn giữ capture. Test: hàng P6, P7, P13, M4, M5, M8 (vô hiệu đặt **sau** khi tạo `Harness`).
- **#3 (sửa test, chốt hợp đồng)**: dispatch lấy `tab_at(vị trí)` làm tab hover, vẽ lấy `WidgetState`. Nay một hàm `tabs::painted_hover`
  cho cả hai (vẽ, lần nhấn, lần nhả), cùng `TabBar::close_visible`. `a_press_and_a_release_on_different_tabs_is_not_a_click` nay đòi
  `on_select(t1)` khi × của `t1` chưa vẽ, rồi `on_close(t1)` khi đã vẽ. Test: hàng P8, P9, P14 và test vừa nêu.
- **#4 (sửa)**: thanh 72 dp có dải 24 dp hẹp hơn tab 96 dp; `reveal(0)` từ 0 cho 72, gọi lại cho 0. Nay dải hẹp hơn một tab thì
  `reveal` căn mép trái tab với mép trái dải (không phụ thuộc độ lệch hiện tại), so sánh "đã thấy" có dung sai `SCROLL_EPS`, nên luôn
  idempotent. Quy tắc chọn: căn mép trái **tab** (đệm trong, huy hiệu rồi nhãn hiện ra), không căn đầu nhãn, để huy hiệu trạng thái
  không bị đẩy khuất. Test: `reveal_is_idempotent_and_aligns_the_tab_start_when_the_strip_is_narrower_than_a_tab` (20, 71, 72, 143,
  144, 600 dp × 4 tab × 4 độ lệch đầu), `a_narrow_bar_reveals_the_start_of_the_selected_tab_and_stays_put` (qua `UiApp`, 72 dp).
- **#5 nhỏ (sửa)**: `tab_bar_rows` có 19 hàng, ghi chú ghi 20; hàng cuối tên `kind.tab_bar.tabs.count` nhưng đổi giá trị `Msg`. Nay
  tách thành hai hàng `tab.on_select` và `tab.on_close` (giá trị khác ở **mọi** tab, `NONE`): đúng 20 hàng.

### Phát hiện → bất biến → test (r1 và r2)

| Phát hiện | Bất biến | Test |
|---|---|---|
| r1 #1: hit-test `Close` không theo điều kiện vẽ | nút × bấm được ⇔ nút được vẽ: một vị từ `TabBar::close_visible` cho vẽ và hit-test | `a_primary_click_where_a_hidden_close_button_would_be_selects_the_tab`, `a_close_button_cut_by_the_strip_edge_is_neither_drawn_nor_clickable`, `hovering_a_tab_shows_its_close_button_and_clicking_it_closes_the_tab` |
| r1 #2: hai nút cuộn chồng nhau ở thanh 20 dp | có nút cuộn ⇒ thanh ≥ `3 × min_target`, hai nút không chồng, dải tab ≥ `min_target` | `a_bar_too_narrow_for_scroll_buttons_has_none_and_still_works` |
| r1 #3: test vùng bấm đo `tab_rect` nguyên vẹn | vùng bấm đo trên phần nhận click thật (`tab_rect ∩ strip_rect`) và hit-test khớp đúng phần đó | `touch_targets_are_at_least_24_dp` |
| r1 #4: tìm tab chọn tuyến tính mỗi lần vẽ | vẽ và hit-test O(số tab thấy được); `selected_index` O(1) | `work_is_bounded_by_the_visible_tabs_not_by_the_tab_count` |
| r1 #5: `tab_rect(usize::MAX)` tràn | chỉ số ≥ số tab cho hình chữ nhật rỗng; không panic với đầu vào bất kỳ | `out_of_range_tab_indices_give_empty_rects`, `hostile_inputs_never_panic` |
| r1 #6: bước con lăn cực lớn thành `+∞` rồi kẹp về 0 | độ lệch cuộn kẹp theo hướng; `max_scroll` hữu hạn | `huge_wheel_steps_clamp_in_their_direction`, `huge_tab_counts_and_widths_keep_the_scroll_finite` |
| r1 #7: mô tả chi phí phân loại | cặp `TabBar` là O(T + Bₜ) (ghi ở `invalidation.rs`) | (tài liệu) |
| r2 #1: nhấn–nhả theo chỉ số | đích lần nhấn là (thanh, loại vùng, **khoá** tab); lần nhả chỉ phát thông điệp của tab có cùng khoá | `press_rebuild_release_table` P3, P4, P5, M2, M3 |
| r2 #2: nhấn giữa sống qua khung vô hiệu thanh | khung chốt mà thanh biến mất/reset/vô hiệu/rỗng ⇒ lần nhấn (cả hai nút) không bao giờ kích hoạt nữa; lần nhả bị nuốt | `press_rebuild_release_table` P6, P7, P13, M4, M5, M8 |
| r2 #3: hover của hit-test khác hover của vẽ | `hovered` của vẽ, lần nhấn, lần nhả cùng một nguồn (`tabs::painted_hover` của `WidgetState`) | `press_rebuild_release_table` P8, P9, P14; `a_press_and_a_release_on_different_tabs_is_not_a_click` |
| r2 #4: `reveal` dao động khi dải hẹp hơn tab | `reveal(reveal(x)) == reveal(x)`; dải ≥ tab ⇒ tab trọn trong dải; dải < tab ⇒ mép trái tab ở mép trái dải | `reveal_is_idempotent_and_aligns_the_tab_start_when_the_strip_is_narrower_than_a_tab`, `a_narrow_bar_reveals_the_start_of_the_selected_tab_and_stays_put` |
| r2 #5: số hàng và tên hàng sai | mỗi hàng mang tên trường nó đổi; số hàng ghi đúng (20) | `table_covers_every_field` (tên hàng phải là tên trường) |

## Codex tabs-r3: thiết kế lại (khung đã vẽ là nguồn duy nhất)

Ba vòng review cùng một lớp lỗi: nhấn, nhả, hover và nút × được nhận diện bằng một trạng thái **khác** với khung đang hiện trên
màn hình (r1 #1: hit-test không theo điều kiện vẽ; r2 #1: chỉ số thay khoá; r2 #3: hover của hit-test khác hover của vẽ; r3 #1: hover
ghi ngay ở `PointerMoved` đi trước khung; r3 #2: điều kiện hiện của × bỏ qua clip theo chiều dọc; r3 #3: lần nhấn bị quên khi mất
focus; r3 #4: `settle_tabs` so với chỉ mục cũ, không thấy state đã reset). Theo AGENT-POLICY, sửa bằng thiết kế lại, không vá từng mục.

### Kiểm các phát hiện bằng mã thật (trước khi sửa)

Cả năm mục đúng với mã (mục #5 có hai phần; phần sau không phải lỗi mã). Sáu test mới/sửa (dưới) chạy trên mã của `a0163fb` (trước khi
sửa, home1): **cả sáu hỏng** (`selected_key_that_matches_no_tab_selects_nothing`, bốn test "Codex tabs-r3", hàng P9 của
`press_rebuild_release_table`).

- **#1 đúng**: `sync_pointer` ghi `hover_part` ngay ở `PointerMoved`; `press` đọc `tabs::painted_hover(WidgetState)`. `PointerMoved` →
  nhấn → nhả trước `RedrawRequested` đóng tab bằng một × chưa từng vẽ.
- **#2 đúng**: `close_inside` chỉ so hai mép ngang của × với dải tab; `LayoutNode::clip` của tổ tiên cắt theo chiều dọc không được xét,
  nên × bị cắt mất glyph vẫn nhận click ở phần thân còn thấy.
- **#3 đúng**: `window_focus_lost` đặt `middle_press = None`; lần nhả sau đó rơi vào nhánh "không có lần nhấn" và tới app.
- **#4 đúng**: reset (tổ tiên đổi loại) đưa `scroll_offset` về 0; `settle_tabs` thấy `(selected_key, selected_index)` của chỉ mục cũ
  bằng của mới nên bỏ qua; `t29` ra khỏi dải.
- **#5a đúng**: `selected_key()` trả khoá đã yêu cầu kể cả khi không khớp tab nào.
- **#5b** (`scroll_offset` → `LAYOUT | PAINT`): quyết định đã chốt, không phải điểm lệch (mục "Hợp đồng Invalidation"); không đổi mã.

### Thiết kế

1. **`TabFrame`** (`widgets::tabs`, nội bộ crate): khung đã vẽ của một thanh: hình học (`TabStrip`, độ lệch đã kẹp) và độ lệch chưa kẹp
   đã dùng; với mỗi tab giao dải tab: **khoá** (`Tab::key`), chỉ số, thân thấy được (tab ∩ dải tab ∩ clip hiệu lực, cả hai chiều), nút
   × **đã vẽ** (`Some` ⇔ hiện), đóng được hay không; nút ◂ / ▸ đã vẽ; tab hover; tab chọn (chỉ số, khoá, có nằm ở chỗ `reveal` đặt
   không). Dựng **trong** `paint` (`paint::paint_frames`, nhánh `TabBar`) bằng `TabFrame::compute` từ node (rect, `LayoutNode::clip`),
   `scroll_offset` và tab hover; `tabs::paint` vẽ lớp hover, × và nút cuộn **từ** nó. `UiApp::redraw` lưu đúng các khung vừa vẽ
   (`UiApp::frames`): thay ở bước chốt khung, không bao giờ ở `PointerMoved`. Vẽ lỗi thì không có khung nào (không gì bấm được).
2. **Dispatch đọc chính khung đó**: lần nhấn (`TabFrame::target_at`), lần nhả (`release_at`), nút giữa (`middle_target`, `release_at`),
   yêu cầu vẽ lại theo hover (`sync_pointer`: tab dưới con trỏ ≠ tab hover của khung), huỷ khi chốt khung (`has`), hình học của con lăn
   và nút cuộn (độ lệch lấy từ state để các bước liên tiếp trước khung mới cộng dồn). Không còn đường nào tính vùng bấm từ state.
   Hàm thuần công khai `hit_test`, `click`, `close_visible` dựng cùng cấu trúc từ một `TabStrip`.
3. **Tab hover** ghi một lần mỗi khung, ngay trước khi vẽ (`dispatch::commit_hover`, cùng `TabFrame::compute`; thân tab không phụ thuộc
   hover).
4. **Máy trạng thái nhấn** `TabPresses` (`dispatch`): một ô mỗi nút (chính, giữa), `Idle` / `Armed { thanh, đích }` / `Cancelled`;
   `TabPresses::cancel` là chỗ **duy nhất** đặt `Cancelled`.
5. **`settle_tabs`** so với khung **đã vẽ** (quy tắc R7), biết thanh nào mới/reset ở lần dựng này (`report.added ∪ report.reset`).
6. **`selected_key()`** trả `None` khi khoá không khớp tab nào.

Bàn phím không có quyết định hình học hay hover: đọc `TabBar` của chỉ mục, là cây của chính khung đã vẽ (chỉ mục và khung được thay
trong cùng một `RedrawRequested`; dựng lỗi thì cả hai giữ của khung tốt cuối).

### Quy tắc

- **R1 (vùng đã vẽ)**: thân tab = tab ∩ dải tab ∩ clip hiệu lực (`LayoutNode::clip` ∩ thanh), cả hai chiều; × hiện, và bấm được, ⇔
  tab đóng được ∧ (tab chọn ∨ tab hover của khung) ∧ × ⊆ thân của **chính** tab đó (r4; trước r4: × ⊆ dải tab ∩ clip); ◂ / ▸ hiện ⇔ thanh có nút cuộn ∧ cuộn được theo hướng đó ∧
  nút ⊆ clip. Vùng bấm của × và nút cuộn là cả nút (≥ 24 dp); thân tab nhận click ở phần thấy được.
- **R2 (hover)**: tab hover của một khung là tab có thân chứa con trỏ, khi thanh là widget hover (không vô hiệu), tính lúc vẽ khung đó.
- **R3 (nhấn)**: nhấn nút `b` ở `p`: ô `b` = `Armed(thanh, loại, khoá)` theo khung đã vẽ cuối tại `p` (nút chính: ◂ ▸, rồi × đã vẽ,
  rồi thân; nút giữa: thân của một tab đóng được), không thì `Idle`. Nhấn một nút huỷ ô của nút kia ("nhấn nút khác"); nhấn nút khác
  (phải, lùi...) huỷ cả hai.
- **R4 (nhả)**: lấy ô `b` (về `Idle`). `Armed` là cú nhấp ⇔ khung đã vẽ cuối còn vùng cùng loại, cùng khoá chứa điểm nhả (nút chính:
  thêm điều kiện của U6, thanh còn giữ capture và điểm nhả trên thanh). `Cancelled`: nuốt. `Idle`: nút giữa đi tiếp cho app, nút chính
  như U6 (không tới app).
- **R5 (huỷ)**: `Armed` → `Cancelled` khi: chốt một khung mà thanh bị gỡ, bị reset, bị vô hiệu, có vùng rỗng, hoặc khung không còn vùng
  của đích (cùng loại, cùng khoá), hoặc (nút chính) thanh mất capture; mất focus cửa sổ; nhấn nút khác. Huỷ là vĩnh viễn cho lần nhấn
  đó (vùng hiện lại ở khung sau không làm nó sống lại).
- **R6 (tới app)**: lần nhả của lần nhấn mà thanh đã nhận (`Armed` hay `Cancelled`) không bao giờ tới app; chỉ lần nhấn `Idle` của nút
  giữa (và lần nhả của nó) tới app.
- **R7 (tab chọn trong dải)**: khi dựng khung, độ lệch = `reveal(tab chọn)` trên hình học mới, **trừ khi** thanh không mới, không bị
  reset, khung đã vẽ có cùng tab chọn (khoá và chỉ số), và (khung đã vẽ không cho thấy tab chọn, hoặc độ lệch đã đổi sau lần vẽ đó):
  khi ấy giữ độ lệch người dùng chọn. `reveal` idempotent.

### Bảng trạng thái nhấn

`T` là tab bị nhấn (đóng được); "chỗ cũ" là điểm đã nhấn, "chỗ mới" là chỗ của `T` ở khung lúc nhả. Pha **nhấn** / **nhả**: thay đổi
đã có trong app nhưng **chưa vẽ** khi sự kiện tới. Các pha khác xảy ra giữa nhấn và nhả; trừ "mất focus" và "cancel", mỗi pha kết thúc
bằng một khung mới được vẽ (chốt). Cột "× chưa hiển thị" / "× bị clip": nhấn vào chỗ của × khi × không được vẽ (chưa có khung vẽ nó,
hay clip của tổ tiên cắt nó) hoặc, ở các pha giữa, × thôi được vẽ / bị cắt ở khung mới. "huỷ" = R5 (nhả không làm gì, không tới app).

**Nút chính** (đích: thân `T`, hoặc × của `T` ở hai cột cuối và khi ghi "đích ×"):

| Pha \ thay đổi | chèn tab ở đầu | xoá `T` | đổi tab chọn | × chưa hiển thị | × bị clip |
|---|---|---|---|---|---|
| nhấn | đích theo khung đang hiện: thân `T`; khung sau `T` dời: nhả chỗ cũ không gì, chỗ mới `on_select(T)` | đích thân `T` (còn hiện); khung sau `T` mất → huỷ | đích theo khung đang hiện (× của tab chọn cũ vẫn là ×; × của tab chọn mới chưa vẽ là thân) | đích **thân** `T`; nhả cùng chỗ `on_select(T)` (P14, r3 #1) | đích **thân** `T`; nhả cùng chỗ `on_select(T)` (r3 #2) |
| dựng khung | thân `T` còn (dời): nhả chỗ cũ không gì (P3), chỗ mới `on_select(T)` (P4); đích ×: còn ⇔ × của `T` còn vẽ (`T` chọn hay hover), không thì huỷ (P5) | huỷ | đích thân: giữ, `on_select(T)`; đích × mà `T` thôi chọn, không hover: huỷ | đích × mà × thôi vẽ (con trỏ rời `T`, rời cửa sổ): huỷ, kể cả × vẽ lại sau (P8, P9) | đích × bị cắt ở khung mới: huỷ; đích thân còn phần thấy được: giữ |
| nhả | khung đã vẽ chưa có tab mới: nhả trên `T` (chỗ đang hiện) `on_select(T)` | khung đã vẽ còn `T`: `on_select(T)`/`on_close(T)` của cây đã vẽ (app bỏ khoá không còn) | đích × của tab chọn cũ, × còn trên khung đã vẽ: `on_close(T)` | không có đích × (theo R3) | không có đích × (theo R3) |
| mất focus | huỷ (capture cũng huỷ) | huỷ | huỷ | huỷ | huỷ |
| cancel (capture bị huỷ; nhấn nút khác) | huỷ; lần nhấn mới (nếu có) theo R3 | huỷ | huỷ | huỷ | huỷ |
| vô hiệu | khung vô hiệu → huỷ, bật lại không sống lại (P6) | huỷ | huỷ | huỷ | huỷ |
| resize / clip đổi | đích còn phần thấy được → giữ (P11: nhả chỗ cũ là tab khác, không gì); mất (cuộn khuất, cắt hết, vùng rỗng) → huỷ (P13) | huỷ | như cột đầu | đích × ra ngoài thanh / thôi vẽ → huỷ (P12) | đích × bị cắt → huỷ |
| tổ tiên đổi loại (reset) | huỷ (state mới chưa thấy lần nhấn); tab chọn vẫn trong dải (R7, r3 #4) | huỷ | huỷ | huỷ | huỷ |

**Nút giữa** (đích: thân của `T` đóng được; nhấn chỗ khác: `Idle`, cả hai lần tới app):

| Pha \ thay đổi | chèn tab ở đầu | xoá `T` | đổi tab chọn | × chưa hiển thị | × bị clip |
|---|---|---|---|---|---|
| nhấn | đích theo khung đang hiện: `T`; nhả chỗ cũ (khung sau) không gì, chỗ mới `on_close(T)` | đích `T`; khung sau `T` mất → huỷ | không ảnh hưởng | không ảnh hưởng: nút giữa nhận cả chỗ của × (`on_close(T)`) | thân còn thấy được: `on_close(T)` |
| dựng khung | giữ; nhả chỗ cũ không gì (M2), chỗ mới `on_close(T)` (M3) | huỷ | giữ (M1) | giữ | thân còn phần thấy được: giữ; cắt hết: huỷ |
| nhả | khung đã vẽ cũ: nhả trên `T` `on_close(T)` | khung đã vẽ còn `T`: `on_close(T)` của cây đã vẽ | `on_close(T)` | `on_close(T)` | `on_close(T)` ở phần thấy được |
| mất focus | huỷ; lần nhả **không** tới app (r3 #3) | huỷ, không tới app | huỷ, không tới app | huỷ, không tới app | huỷ, không tới app |
| cancel (nhấn nút chính / nút khác) | huỷ, không tới app | huỷ | huỷ | huỷ | huỷ |
| vô hiệu | huỷ, bật lại không sống lại (M4) | huỷ | huỷ | huỷ | huỷ |
| resize / clip đổi | thân còn: giữ (M7: nhả chỗ cũ là tab khác, không gì); mất: huỷ (M8) | huỷ | như cột đầu | như cột đầu | như cột đầu |
| tổ tiên đổi loại (reset) | huỷ, không tới app | huỷ | huỷ | huỷ | huỷ |

Kiểm bằng test: `press_rebuild_release_table` (P1–P14, M1–M8 qua `Harness`, nay P9 là "không gì"); bốn test "Codex tabs-r3" (dưới);
và **test mô hình tham chiếu** `widgets::tabs::model_tests::random_sequences_match_the_reference_model`.

### Test mô hình tham chiếu ngẫu nhiên

Mô hình là máy trạng thái của bảng (R1–R7) viết riêng bằng dữ liệu thuần (`src/widgets/tabs/model_tests.rs`): không dùng `TabFrame`,
`dispatch` hay `UiApp`; chỉ dùng hình học công khai của `TabStrip` (đã có test riêng) và layout (`rect`, `clip`) của thanh do `UiApp`
tính. 2.000 chuỗi × 40 sự kiện (PRNG xorshift64* tự viết, hạt cố định `0x7AB5_0003_D1CE_5EED`), mỗi chuỗi một cảnh ngẫu nhiên (3, 8
hay 30 tab, tab chọn, bề rộng thanh, `ScrollView` cắt theo hai chiều, tổ tiên `Row`/`Column`, vô hiệu) chạy trên `UiApp` thật với
`FakeHost` (không qua `Harness`, để `RedrawRequested` chỉ tới khi chuỗi chọn) và trên mô hình. Sự kiện: `PointerMoved` (ưu tiên tâm
nút ×, thân tab, nút cuộn), `PointerLeft`, nhấn/nhả nút chính, giữa, phải, `RedrawRequested`, thay đổi app (chèn tab đầu, xoá tab, đổi
chọn kể cả khoá không có, vô hiệu, gỡ/thêm thanh, đổi loại tổ tiên, đổi bề rộng/clip), con lăn, mất/có focus cửa sổ, `Resized`. Sau
**mỗi** sự kiện so: thông điệp (`on_select`, `on_close`), sự kiện nút/cuộn tới app, `scroll_offset` (hiệu ứng của nút cuộn, con lăn,
`reveal`); sau mỗi khung so thêm vùng đã vẽ (thân tab, × đã vẽ, ◂ ▸, tab hover, độ lệch đã kẹp, tab chọn trong dải) và số glyph ×, ◂, ▸
trong `DisplayList`. Test còn đòi độ phủ (khung có × của tab hover, khung có nút cuộn, bước có lần nhấn bị huỷ, thông điệp: mỗi loại
> 100). Thời gian: khoảng 4 s (debug, home1).

**Đột biến đã thử** (`.mut/apply.py` cục bộ, không commit; mỗi đột biến áp lên mã rồi chạy riêng test mô hình trên home1):

| Đột biến | Mã đổi | Kết quả |
|---|---|---|
| bỏ kiểm khoá khi nhả | `TabFrame::release_at` bỏ `t.key == *key`; `tab_click` và `TabBar::close_keyed` bỏ kiểm khoá | **đỏ** ở chuỗi 23: thật `[Select("t2"), Close("t2")]`, mô hình `[Select("t2")]` |
| đọc hover thô | lần nhấn nút chính tính đích từ state lúc sự kiện tới (tab dưới con trỏ làm tab hover), không từ khung đã vẽ | **đỏ** ở chuỗi 10: thật `[Close("t1")]`, mô hình `[Select("t1")]` |
| bỏ cắt clip theo y | clip hiệu lực của `TabFrame` chỉ giữ hai mép ngang | **đỏ** ở chuỗi 0: vùng tab và nút cuộn khác (thanh bị `ScrollView` cắt dọc vẫn có ◂ ▸) |
| bỏ reset khi tổ tiên đổi | `fresh` của `settle_tabs` chỉ còn `report.added` (thiếu `report.reset`) | **đỏ** ở chuỗi 27: `scroll_offset` thật 0, mô hình 1656 |

### Phát hiện → bất biến → test (r1, r2, r3; r4 ở mục sau)

| Phát hiện | Bất biến | Test |
|---|---|---|
| r1 #1: hit-test `Close` không theo điều kiện vẽ | × bấm được ⇔ × đã vẽ: cả hai đọc `FrameTab::close` của **một** `TabFrame` (R1) | `a_primary_click_where_a_hidden_close_button_would_be_selects_the_tab`, `a_close_button_cut_by_the_strip_edge_is_neither_drawn_nor_clickable`, `hovering_a_tab_shows_its_close_button_and_clicking_it_closes_the_tab`; mô hình (× đã vẽ, glyph ×) |
| r1 #2: hai nút cuộn chồng nhau ở thanh 20 dp | có nút cuộn ⇒ thanh ≥ `3 × min_target`, hai nút không chồng | `a_bar_too_narrow_for_scroll_buttons_has_none_and_still_works`; mô hình (thanh 60, 72 dp) |
| r1 #3: test vùng bấm đo `tab_rect` nguyên vẹn | vùng bấm là phần thấy được (`tab ∩ dải ∩ clip`) | `touch_targets_are_at_least_24_dp`; mô hình (thân tab đã cắt) |
| r1 #4: tìm tab chọn tuyến tính mỗi lần vẽ | vẽ, hit-test, dựng `TabFrame` O(số tab thấy được); `selected_index` O(1) | `work_is_bounded_by_the_visible_tabs_not_by_the_tab_count` |
| r1 #5: `tab_rect(usize::MAX)` tràn | chỉ số ≥ số tab cho hình chữ nhật rỗng; không panic | `out_of_range_tab_indices_give_empty_rects`, `hostile_inputs_never_panic` |
| r1 #6: bước con lăn cực lớn kẹp về 0 | độ lệch kẹp theo hướng; `max_scroll` hữu hạn | `huge_wheel_steps_clamp_in_their_direction`, `huge_tab_counts_and_widths_keep_the_scroll_finite` |
| r1 #7: mô tả chi phí phân loại | cặp `TabBar` là O(T + Bₜ) | (tài liệu) |
| r2 #1: nhấn–nhả theo chỉ số | đích là (thanh, loại, **khoá**); nhả chỉ kích hoạt vùng cùng khoá (R3, R4) | P3, P4, P5, M2, M3; mô hình + đột biến "bỏ kiểm khoá" |
| r2 #2: nhấn giữa sống qua khung vô hiệu | khung chốt mà thanh gỡ/reset/vô hiệu/rỗng ⇒ huỷ vĩnh viễn (R5) | P6, P7, P13, M4, M5, M8; mô hình |
| r2 #3: hover của hit-test khác hover của vẽ | một `TabFrame` cho vẽ và hit-test; hover ghi một lần mỗi khung (R2) | P8, P9, P14, `a_press_and_a_release_on_different_tabs_is_not_a_click`; mô hình |
| r2 #4: `reveal` dao động khi dải hẹp hơn tab | `reveal(reveal(x)) == reveal(x)` | `reveal_is_idempotent_and_aligns_the_tab_start_when_the_strip_is_narrower_than_a_tab`, `a_narrow_bar_reveals_the_start_of_the_selected_tab_and_stays_put` |
| r2 #5: số hàng và tên hàng sai | mỗi hàng mang tên trường nó đổi | `table_covers_every_field` |
| r3 #1: × chưa vẽ nhận click giữa `PointerMoved` và `RedrawRequested` | dispatch chỉ đọc khung **đã vẽ**; khung thay khi vẽ, không khi `PointerMoved` (thiết kế 1–3) | `a_close_button_not_yet_painted_takes_no_click_before_the_next_frame` (`UiApp` + `FakeHost`, không tự vẽ); mô hình + đột biến "đọc hover thô" |
| r3 #2: × bị clip theo y vẫn nhận click | × và nút cuộn hiện ⇔ nằm trọn trong dải ∩ clip **cả hai chiều**; thân tab cắt theo clip cả hai chiều (R1) | `controls_cut_by_an_ancestor_clip_are_neither_drawn_nor_clickable` (× và ▸, clip 20 và 36 dp); mô hình + đột biến "bỏ cắt clip theo y" |
| r3 #3: mất focus quên lần nhấn giữa, lần nhả tới app | mất focus **huỷ** (không quên); lần nhả của lần nhấn thanh đã nhận không tới app (R5, R6) | `a_press_cancelled_by_window_focus_loss_never_reaches_the_app` (nút giữa và chính, có/không lấy lại focus); mô hình (so sự kiện tới app) |
| r3 #4: reset làm tab chọn ra khỏi dải | tab chọn đang thấy vẫn thấy qua mọi lần dựng (reset, chèn, xoá, thu hẹp) trừ khi người dùng tự cuộn (R7) | `an_ancestor_kind_change_keeps_the_selected_tab_in_the_strip`, `an_app_side_selection_change_reveals_the_tab_and_leaves_user_scrolling_alone`; mô hình + đột biến "bỏ reset" |
| r3 #5a: `selected_key` trả khoá không khớp | `selected_key().is_some()` ⇔ `selected_index().is_some()` | `selected_key_that_matches_no_tab_selects_nothing` |
| r3 #5b: `scroll_offset` → `LAYOUT \| PAINT` | quyết định đã chốt (không đổi mã) | hàng `state.scroll_offset` của bảng invalidation (có sẵn) |
| r4 chặn: × của tab hẹp lấn sang tab trước | vùng bấm của khung đôi một không giao; × ⊆ thân của chính tab đó; tab quá hẹp không có × (R1) | `hit_regions_never_overlap_and_each_belongs_to_its_own_tab`, `tab_width_24_has_no_close_button_reaching_into_the_previous_tab`; mô hình (cùng điều kiện) + đột biến (mục "Codex tabs-r4") |
| r4 nên sửa: mục r2 mô tả API cũ như hiện hành | mục "Sau Codex tabs-r2" ghi rõ là lịch sử, chỉ sang tên hiện hành | (tài liệu) |

## Codex tabs-r4: nút × lấn sang tab khác

**Kiểm bằng mã (trước khi sửa): đúng.** `tab_width(24, 24)` hợp lệ (bề rộng tab kẹp dưới về `min_target`, không về cạnh nút ×).
Theme mặc định: `min_target` 24, `tab_close_size` 28, `spacing.xs` 4. Tab 1 ở x = 24..48, `close_rect(1)` = x 16..44 (sát mép phải
tab trừ `xs`), tràn 8 dp sang tab 0. `TabFrame::from_strip` chỉ đòi × ⊆ dải ∩ clip (`inside(close, view)`), và `hit` xét × trước
thân: nhấp x = 20 (thân tab 0) khi tab 1 đang chọn cho `TabHit::Close(1)`, tức `on_close` của tab 1.

**Quy tắc (R1, chọn "không có nút", không co nút):** × hiện, và bấm được, ⇔ tab đóng được ∧ (chọn ∨ hover) ∧ `close_rect` ⊆ thân thấy
được của **chính** tab đó (tab ∩ dải ∩ clip, sai số `SCROLL_EPS`); vùng lưu trong `FrameTab::close` là `close_rect ∩ thân`, nên ⊆ thân
chính xác. Tab hẹp hơn cạnh nút + `spacing.xs` (32 dp ở theme mặc định) **không có ×** ở mọi khung: nhấp chỗ đó là chọn tab; vẫn đóng
được bằng Delete (tab chọn) và nhấp giữa. Không co nút vì nút co dưới `min_target` sẽ vi phạm vùng bấm ≥ 24 dp. Sửa ở **một** chỗ
(`TabFrame::from_strip`); vẽ (`tabs::paint`), hit-test, `target_at`, `release_at`, `close_visible` và mô hình tham chiếu đều đọc
`FrameTab::close` (mô hình: viết lại cùng điều kiện).

**Bất biến:** các vùng bấm của một `TabFrame` (◂, ▸, và mỗi tab: thân ∪ × của nó) đôi một không giao nhau; × ⊆ thân của chính tab
đó; thân ⊆ tab ∩ dải ∩ clip; tab của khung mang khoá của tab cùng chỉ số; × đã vẽ ≥ `min_target` trừ tối đa một pixel thiết bị (hai mép của `close_rect` làm tròn lưới độc lập); tại mọi
điểm, `hit` / `target_at` / `release_at` trả đúng chủ của điểm đó, và nhả trên một tab không bao giờ kích hoạt vùng của tab khác.

**Test** (`src/widgets/tabs/frame_tests.rs`):

- `hit_regions_never_overlap_and_each_belongs_to_its_own_tab`: test thuộc tính, 6.000 mẫu (xorshift64* tự viết, hạt cố định
  `0x7AB5_0004_C105_E5ED`). Mỗi mẫu ngẫu nhiên: số tab (1–40), tab đóng được, tab chọn (kể cả khoá không khớp), tab hover;
  `tab_width(min, max)` gồm đúng `min_target`, nhỏ hơn cạnh nút, quanh cạnh nút + `xs`; gốc và kích thước thanh (0 tới tràn), clip của
  tổ tiên (80% mẫu snap thanh và clip vào pixel vật lý như layout, 20% để cạnh lẻ), độ lệch cuộn (cả `∞`, và đúng `reveal` của tab
  chọn), scale (1–3 và ngẫu nhiên 0,5–4); theme sáng/tối với token hợp lệ ngẫu nhiên (`min_target`,
  `tab_close_size` kể cả < `min_target`, `spacing.xs`, `spacing.sm`, `icon_size`). Kiểm mọi bất biến trên, với 24 điểm ngẫu nhiên và
  7 điểm trong/quanh mỗi ×. Đòi độ phủ: ≥ 1.000 × đã vẽ, ≥ 100 × trong tab vừa khít, ≥ 500 tab cần × mà `close_rect` tràn khỏi tab,
  ≥ 20.000 điểm thuộc một tab (lần chạy trên home1: 1.059 × đã vẽ, 226 vừa khít, 1.880 tràn, 42.502 điểm; khoảng 0,4 s debug).
- `tab_width_24_has_no_close_button_reaching_into_the_previous_tab`: đúng ca của review (600 dp, 3 tab, tab 1 chọn; không hover, hover tab
  0, hover tab 1): không tab nào có ×, x = 20 là thân tab 0 (`target_at` = `Tab("k0")`, nhả với đích `Close("k1")` không gì), x = 40 là
  thân tab 1; tab 32 dp thì × vừa khít (x 32..60) và x = 31 là thân tab 0.

**Đột biến** (bản sao cục bộ, không commit; chạy `cargo test -p macon-ui --lib -- frame_tests` trên home1): trả `from_strip` về điều kiện
cũ (`inside(close, view)`, lưu `close` nguyên, tức bỏ giao với vùng tab) → **đỏ** cả hai test: `hit_regions_never_overlap_and_each_belongs_to_its_own_tab` hỏng ở
mẫu 8 (× của tab 1 x 1,6..25,6 không nằm trong thân x 2,4..29,6 của chính nó: lấn 0,8 dp sang tab 0), `tab_width_24_has_no_close_button_reaching_into_the_previous_tab` hỏng ở
khẳng định "không tab nào có ×". Mã đã sửa: cả hai xanh.

## Codex tabs-r5: huy hiệu lấn khỏi tab; tài liệu `label` hứa trợ năng chưa có

**#1 Kiểm bằng mã (trước khi sửa): đúng.** Lượt vẽ 1 chỉ cắt theo dải tab (∩ clip của node); icon và chữ huy hiệu vẽ ở vị trí `slots`,
mà `slots` tính chữ theo độ dài danh nghĩa nhưng không giới hạn trong tab. Chữ huy hiệu dài (hay icon của tab hẹp, `tab_width(24, 24)`)
tràn sang tab kế hoặc vùng nút ×; test cũ chỉ dùng chữ `"!"`. Đột biến trước khi sửa tương đương: chữ dài rộng 245 dp bắt đầu ở x = 52
trong tab 24..48.

**Quy tắc (chọn "cắt", không co, không ẩn theo độ dài):** icon và chữ huy hiệu được cắt theo `TabSlots::badge`: từ mép trái của **chính**
tab tới mép trái nút × (hoặc lề phải trong của tab nếu không đóng được), cao bằng tab; giao thêm với dải tab và clip của tổ tiên.
Vùng rỗng thì không vẽ huy hiệu. Cùng nguồn hình học (`TabStrip::slots`, `tab_rect`, `close_rect`) với vùng bấm; nhãn vẫn cắt theo
`TabSlots::label` như cũ (đã nằm trọn trong tab). Không co chữ vì paint không có số đo chữ thật (xem bảng "Vẽ" của module).

**#2 Kiểm bằng mã: đúng.** `rg` trong `crates/macon-ui/src` không thấy tích hợp trợ năng; `paint` chỉ đọc `icon`, `color`, `text`.
`UI-TERM-WPS.md` không có WP trợ năng (không có "trợ năng", "accessib", "AccessKit"). Sửa: tài liệu của `StatusBadge` nói `label` là tên văn bản
dùng cho khoá/kiểm thử/dự phòng, chưa được công bố cho công nghệ hỗ trợ; không ghi "chờ WP trợ năng" vì spec không có WP đó. Không đổi mã.

**Test** (`tests/tabs.rs`): `a_long_badge_in_a_narrow_tab_is_clipped_to_its_own_tab`: 30 tab `tab_width` 24/40/60, đóng được hoặc không, scale
1 và 1,5, 4 độ lệch cuộn, 5 tab chủ, chọn hoặc không. Chỉ tab chủ có huy hiệu (chữ 35 ký tự) và nhãn, nên mọi lệnh vẽ (trừ nền và glyph nút cuộn) là
của nó; phần thấy được (hộp lệnh ∩ mọi clip, duyệt danh sách vẽ) phải ⊆ `tab_rect ∩ strip_rect`; đòi có huy hiệu được vẽ và có chữ bị cắt (không rỗng).
**Đột biến** (bản sao cục bộ, không commit; home1): lượt vẽ huy hiệu chỉ cắt theo dải tab (bỏ cắt theo tab) → **đỏ**: chữ rộng 245 dp ở x = 52 ra ngoài tab 0
(24..48). Mã đã sửa: xanh.
**Golden** `three_tabs_light` / `three_tabs_dark` đổi (chủ ý, chỉ thêm 5 nhóm `clip` quanh huy hiệu của mỗi tab có huy hiệu; không primitive nào đổi vị trí hay màu); `overflow_30_light` (không có huy hiệu) không đổi.

## Test (`cargo test -p macon-ui --test tabs`)

Chạy trên home1 (`cargo test --workspace --locked -- --skip offscreen_`): `tests/tabs.rs` **56 test + 1 bench `#[ignore]`** (34 của bản
đầu, 5 của Codex tabs-r1, 9 test ghép qua `UiApp`, 3 của Codex tabs-r2, 4 của Codex tabs-r3, 1 của Codex tabs-r5), cộng các test của `lib` (gồm
`tabs::tests`, test mô hình `tabs::model_tests`, test thuộc tính vùng bấm `tabs::frame_tests` (Codex tabs-r4), 20 hàng `tab_bar_rows` và 4 hàng `state.hover_part` của `invalidation`).
Đối chiếu với danh sách của đặc tả 4.12 (≥ 18):

| Đặc tả | Test |
|---|---|
| golden 3 tab có trạng thái, sáng/tối | `golden_three_tabs_with_status_light`, `golden_three_tabs_with_status_dark` (`tests/golden/tabs/three_tabs_*.txt`) |
| tràn 30 tab | `golden_thirty_tabs_overflow_scrolled_to_the_selected_tab` (`overflow_30_light.txt`) và `scroll_buttons_step_one_tab_and_disappear_at_the_ends`, `wheel_scrolls_horizontally_clamped_and_leaves_a_fitting_bar_alone`, `reveal_brings_any_tab_fully_into_the_strip_with_minimal_movement`, `reveal_is_idempotent_and_aligns_the_tab_start_when_the_strip_is_narrower_than_a_tab`, `a_bar_too_narrow_for_scroll_buttons_has_none_and_still_works`, `a_narrow_bar_reveals_the_start_of_the_selected_tab_and_stays_put`; qua UI: `the_wheel_scrolls_an_overflowing_bar_and_other_scrolls_reach_the_app`, `scroll_buttons_scroll_one_tab_through_the_ui`, `an_app_side_selection_change_reveals_the_tab_and_leaves_user_scrolling_alone` |
| click chọn | `click_on_a_tab_selects_it_and_emits_on_select`; qua UI: `clicking_a_tab_in_the_ui_selects_it_focuses_the_bar_and_passes_audit_targets`, `a_press_and_a_release_on_different_tabs_is_not_a_click`, `press_rebuild_release_table` |
| click × cho `on_close`, không cho `on_select` | `click_on_the_close_button_emits_on_close_and_never_on_select`, `tab_that_cannot_close_has_no_close_hit_area`, `a_primary_click_where_a_hidden_close_button_would_be_selects_the_tab`; qua UI: `hovering_a_tab_shows_its_close_button_and_clicking_it_closes_the_tab`, `a_close_button_not_yet_painted_takes_no_click_before_the_next_frame`, `controls_cut_by_an_ancestor_clip_are_neither_drawn_nor_clickable`; mô hình: `random_sequences_match_the_reference_model` |
| nhấp giữa đóng | `middle_click_closes_a_tab_anywhere_on_it_even_when_not_selected`; qua UI: `a_middle_click_closes_the_tab_under_the_pointer_without_reaching_the_app`, `press_rebuild_release_table` (hàng M), `a_press_cancelled_by_window_focus_loss_never_reaches_the_app` |
| bàn phím | `arrows_move_and_select_at_once_and_wrap_around`, `home_and_end_jump_to_the_ends`, `delete_closes_the_selected_tab_only_when_it_can_close`, `enter_and_space_select_the_current_tab`, `keys_with_ctrl_alt_or_logo_and_unrelated_keys_are_left_to_the_app`, `keyboard_without_a_selected_tab_enters_at_the_ends`; qua UI: `the_keyboard_on_the_focused_bar_selects_closes_and_reveals_the_selected_tab` |
| `audit_targets` 0 lỗi | qua UI: `clicking_a_tab_in_the_ui_selects_it_focuses_the_bar_and_passes_audit_targets` (node thanh); vùng bấm con: `touch_targets_are_at_least_24_dp` (phần nhận click thật, scale 1; 1,25; 1,5; 2) |
| `audit_text_contrast` 0 lỗi | mọi golden (`assert_clean` chạy cả `audit_text_contrast` lẫn `audit_text_sizes(12)`), `badges_keep_aa_contrast_in_both_themes_for_every_status_role` (4 vai trò × 2 theme), `hovered_unselected_tab_shows_its_close_button_and_keeps_aa_contrast` |
| mỗi `StatusBadge` có `label` và glyph khác nhau | `every_status_icon_has_its_own_glyph_and_readable_label` |

Thêm: vạch dưới 2 dp và nền khác màu (`selected_tab_has_a_two_dp_underline_and_a_different_fill_not_just_a_colour`), nút × chỉ ở tab chọn
(`close_button_shows_only_on_the_selected_tab_when_nothing_is_hovered`), cạnh tab dùng chung và nằm trên lưới pixel
(`tab_edges_share_borders_and_stay_on_the_pixel_grid`), `scroll_offset` là đầu vào vẽ và được kẹp (`scroll_offset_is_a_paint_input_of_the_node`),
vô hiệu làm mờ mọi màu (và qua UI không nhận gì: `a_disabled_bar_takes_no_focus_click_middle_click_or_wheel`), đầu vào thù địch không
panic (`hostile_inputs_never_panic`, `out_of_range_tab_indices_give_empty_rects`, `huge_wheel_steps_clamp_in_their_direction`), tái dùng
state qua reconcile.

Golden **chỉ của WP này** (`tests/golden/tabs/`, 3 tệp); không sinh lại golden nào của WP khác.

## Ngân sách hiệu năng (đo, không đặt ngưỡng)

Đặc tả 4.12 không có ngưỡng; hai điều kiện **xác định** (chạy mọi lượt) và một bảng số đo:

- `work_is_bounded_by_the_visible_tabs_not_by_the_tab_count`: số primitive của một khung và số tab được xét **bằng nhau** ở 30, 1.000 và
  100.000 tab (7 tab giao với dải 552 dp), với tab chọn là tab cuối, khoá không khớp tab nào, và tab đầu; hit-test tab thứ 99.999 đúng.
  Việc vẽ và hit-test là O(số tab thấy được); tìm tab chọn là O(1) lúc vẽ (O(số tab) một lần ở `.selected`, khi dựng `view`). Số
  primitive không đo được thời gian, nên kèm bench dưới.
- Bench `tab_bar_bench` (`#[ignore]`; `cargo test --release -p macon-ui --test tabs -- --ignored --nocapture`), một lần chạy trên home1
  (Xeon E5-2660 v4, máy dùng chung, 300 vòng, thanh rộng 1.280 dp, tab chọn là tab **cuối**; đo giả `FixedAdvanceMeasure`, không có
  font), cột sau là p50 / p95:

| số tab | `layout` (cả cây Column+TabBar) | `paint` |
|---|---|---|
| 3 | 1,79 / 3,11 µs | 2,89 / 5,13 µs |
| 30 | 1,85 / 3,23 µs | 8,94 / 13,70 µs |
| 1.000 | 1,84 / 2,75 µs | 8,85 / 12,97 µs |
| 100.000 | 1,86 / 3,88 µs | 8,88 / 15,96 µs |

  Chỉ là một lần đo trên máy dùng chung: đọc là "không tăng theo số tab", không phải số tuyệt đối. Bench R0-BENCH (`bench_tree`) chưa có pha
  paint nên không dùng được cho widget này.

## Gộp vào U7 (`ScrollView` cuộn được)

Phần giao nhau với U7 (thanh tab trong `ScrollView` cuộn được) ở `changes/U7.md`, mục "Gộp `main` (U-TABS #23) vào U7", bảng m-1..m-6.
Tóm tắt phần chạm tới thanh tab, không đổi bảng nào ở trên:

- Con lăn thanh tab không dùng (không tràn, đã ở đầu mút, vô hiệu) đi lên `ScrollView` tổ tiên nếu nó còn cuộn được, không thì
  tới app (trước: tới app). Cuộn dải tab (con lăn, ◂ ▸) xin một khung layout lại qua setter chung.
- Dải thanh cuộn của `ScrollView` (vẽ sau thanh tab) che thanh tab: dưới nó không có tab hover, nhấn, nhả, nút giữa, con lăn.
- `settle_tabs` chạy ở mọi lần layout (dựng lại và layout lại do cuộn).
- Mô hình tham chiếu (`model_tests.rs`) được mở rộng, không nới: `ScrollView` bọc thanh nay cuộn được, độ lệch và hình thanh
  cuộn của nó là đầu vào đọc từ `UiApp` thật (như layout); mô hình tự quyết con lăn lên `ScrollView`, vùng bị thanh cuộn che, và
  khung layout lại. Thêm điểm thử trên dải thanh cuộn vào bộ sinh điểm và hai chỉ số độ phủ (con lăn lên `ScrollView`, thanh tab
  bị che: mỗi cái > 20).
- Test giao nhau ở `tests/scroll_tabs.rs`.

## Hành vi đổi

- Con lăn ngang và touchpad (`x`) cuộn dải tab cùng chiều với `scroll_row`: `x > 0` về đầu (trước đây sang phải). Trục dọc `y` giữ
  nguyên. Quyết định: ui#96 (`U-TABLES-DOCK-MANUAL.md`). Chưa thử trên touchpad thật.

## Chưa kiểm / không chắc

- Chưa chạy trên cửa sổ thật; chưa so GPU. Vị trí dọc của chữ và độ rộng chữ của huy hiệu dựa trên số đo danh nghĩa
  (0,5 em/ký tự, cao 1,25 em) vì `paint` không có `TextMeasure`; với font thật có thể lệch khoảng 1 dp. Nhãn dài bị **cắt** theo clip,
  không có "…". Ở `min_width` 96 dp, tab đóng được còn đúng 52 dp cho nhãn (96 − 8 đệm − 28 nút × − 4 − 4), tức khoảng 7 ký tự chữ 14 dp:
  đặc tả cố định 96 và nút × ≥ 24, nên nhãn ngắn thì vừa, nhãn dài (ví dụ "Phiên 12") có thể bị cắt ở tab thu nhỏ hết cỡ; app muốn nhiều chỗ
  hơn thì tăng `tab_width(min, ..)`.
- Chiều rộng `Hug` của thanh là 0 (lá không có kích thước tự nhiên theo chiều ngang); dùng `Fill` (mặc định) hoặc `Fixed`.
- Dấu của `ScrollDelta` ngang (`x > 0` về đầu) theo suy luận từ winit, chưa thử trên thiết bị; dọc theo tài liệu của engine
  (`y > 0` là nội dung cuộn lên).
  Tài liệu của `testing::Harness::scroll_at` (U6) viết "dương là cuộn xuống theo quy ước winit", dễ đọc ngược với câu của engine;
  test ghép U6 của thanh tab chỉ dựa vào dấu của `ScrollDelta` (âm là sang phải), không dựa vào câu đó. Không sửa mã U6 ở PR này.
- "Khung đang hiển thị" nay là khung **đã vẽ** (`TabFrame` của lần `paint` cuối), không còn là `WidgetState` (mục "Codex tabs-r3").
  "Đã vẽ" là đã đưa `DisplayList` cho `draw`; khung đó có thể lên màn hình chậm một vsync, nên trong khoảng ấy con trỏ vẫn có thể
  thấy khung trước nữa. Không có tín hiệu "đã present" từ engine để thu hẹp thêm.
- Cạnh nút × ở scale lẻ có thể hụt tới một pixel thiết bị dưới `min_target` (ví dụ 23,45 dp ở scale ≈ 1,7, gốc lẻ): `close_rect`
  làm tròn mép trên và mép dưới vào lưới pixel độc lập. Có từ trước r4 (test thuộc tính r4 tìm ra); `touch_targets_are_at_least_24_dp`
  ở scale 1; 1,25; 1,5; 2 với gốc nguyên vẫn ≥ 24. Không đổi hình học ở PR này (đổi cách làm tròn ảnh hưởng golden).
- Hàng P8, P9: nhấn × đang hiện, con trỏ rời cửa sổ (khung sau không vẽ ×) thì lần nhấn bị huỷ, kể cả khi con trỏ trở lại và × vẽ lại
  (P9 trước đây đóng). Chọn: "vùng biến mất ở một khung đã vẽ ⇒ huỷ" là một quy tắc chung (như vô hiệu rồi bật lại); chưa thử trên
  thiết bị xem người dùng có hay rê ra ngoài rồi vào lại khi giữ nút ×.
- Kéo khi giữ nút × của một tab chưa chọn: rê khỏi tab đó làm khung sau thôi vẽ × (tab hover đổi), nên lần nhấn bị huỷ; rê lại vào
  không khôi phục (khác nút thường của U6, nơi nhả trong nút sau khi ra vào vẫn là cú nhấp). Hệ quả trực tiếp của R5, cố ý.
- Lần nhả trước khi khung có thay đổi của app được vẽ (pha "nhả" trong bảng) phát thông điệp theo **cây đã vẽ**, kể cả khi app đã
  xoá tab đó: app nhận `on_select`/`on_close` của một khoá nó không còn và tự bỏ qua.
- Thanh tab bị cuộn khuất hẳn khỏi một `ScrollView` rồi hiện lại: độ lệch dải tab người dùng tự cuộn bị thay bằng "đưa tab chọn
  vào dải" (không có khung đã vẽ trong lúc khuất; xem `changes/U7.md`, mục gộp).
