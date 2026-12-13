# U-TABS: thanh tab (`TabBar`)

Chỉ **cộng thêm** API công khai (mọi mục là `Experimental:`); không đổi chữ ký có sẵn. Gộp vào `CHANGELOG.md` mục
"Unreleased" ở mốc. Tuân hợp đồng Invalidation (ADR 0017 QĐ-2, QĐ-6 H1, H3, H5, H6).

## Thêm mới (`widgets::tabs`)

- `StatusBadge { icon, text, color, label }` (`#[non_exhaustive]`; dựng bằng `StatusBadge::new(icon, color, label)` và
  `.text(..)`: bên ngoài crate không dựng được struct `non_exhaustive` bằng literal).
- `Tab<Msg> { key, label, status, on_select, on_close }` (`#[non_exhaustive]`): `Tab::new`, `.status(..)`, `.closable(..)`.
- `TabBar<Msg>`: `TabBar::new`, `.selected(key)`, `.tab_width(min, max)` (mặc định 96 và 220 dp); thêm các hàm đọc `tabs()`,
  `selected_key()`, `selected_index()` (O(1): tính một lần ở `.selected`), `strip(rect, scroll_offset, theme, scale)`,
  `close_visible(strip, index, hovered)` (điều kiện chung của vẽ và hit-test cho nút đóng).
- `Element::tab_bar(TabBar) -> Element`: chiều rộng mặc định `Fill(1.0)`.
- `ElementKind::TabBar(TabBar<Msg>)` (biến thể mới, tag `"tab_bar"`).
- `TabStrip`: hình học một thanh trong một hình chữ nhật cụ thể, nguồn **duy nhất** cho vẽ và hit-test
  (`compute`, `tab_rect`, `close_rect`, `tab_at`, `prev_button`, `next_button`, `has_scroll_buttons`, `strip_rect`,
  `visible_range`, `reveal`, `clamp_scroll`, `can_scroll_prev/next`, ...). Chỉ số ngoài phạm vi (kể cả `usize::MAX`) cho
  hình chữ nhật rỗng.
- Sự kiện **thuần**: `TabBar::hit_test(strip, vị_trí, hovered)`, `TabBar::click(strip, vị_trí, nút, hovered)`, `TabBar::key`,
  `TabBar::wheel`, kết quả là `TabResponse::{Ignored, Select, Close, Scroll}`; vùng bấm là
  `TabHit::{Tab, Close, ScrollPrev, ScrollNext}`. `hovered` là tab đang vẽ ở trạng thái hover (nút đóng chỉ bấm được khi hiện).
- `WidgetState::hover_part: Option<usize>` (trường mới, `WidgetState` là `#[non_exhaustive]` nên không phá API): tab dưới con
  trỏ của thanh đang hover.

## Điểm nối đã sửa (đúng danh sách của quy tắc điểm nối)

`components.rs` (biến thể + `tag()`; thanh focus được mặc định), `layouts.rs` (`kind_layout`: lá cắt theo rect, sàn cao
`tab_bar_height`), `paint.rs` (nhánh vẽ, truyền tab hover, nhánh bán kính vòng focus), `widgets/mod.rs` (`pub mod tabs`),
`invalidation.rs` (xem dưới). Sau khi U6 merge (mục "Ghép với U6"): `dispatch.rs` (biến thể `Behavior::TabBar` và các nhánh của
nó), `app.rs` (`Env` mang theme và scale của khung; nhánh `Scroll`; `settle_tabs` khi chốt khung), `runtime.rs`
(`WidgetState::hover_part`, setter `set_hover_part` và `set_scroll_offset` trả `bool` theo H5). `keyboard.rs`: **không đụng**.

Trong `paint.rs` ngoài các nhánh trên chỉ đổi khả năng nhìn thấy: `Painter::new`, `set_clip`, `finish` và trường `scale` thành
`pub(crate)` để `widgets::tabs` đặt clip riêng cho dải tab và để test đơn vị của nó dựng `Painter`.

## Hành vi

- Cao `controls.tab_bar_height` (36). Tab rộng `clamp(rộng_thanh / số_tab, min_width, max_width)`; khi `số_tab × min_width` vượt bề rộng
  thì tab giữ `min_width` và thanh **cuộn ngang**: hai nút ◂ / ▸ rộng `controls.min_target` (24 dp) cao bằng thanh, độ lệch cuộn là
  `WidgetState::scroll_offset` (dp, ngang, được kẹp khi dùng: `NaN` về 0, `±∞` theo hướng). Nút ở đầu mút không cuộn thêm được
  thì **không vẽ** và không bấm được. Thanh hẹp hơn `3 × min_target` (72 dp) **không có nút cuộn**: dải tab là cả thanh, cuộn bằng
  con lăn và bàn phím (hai nút không bao giờ chồng nhau; trước đây ở 20 dp hai nút phủ cả thanh và nút phải không bấm được).
- Tab chọn: nền `surface` **và** vạch dưới 2 dp `primary`; chữ `on_surface`. Tab khác: chữ `text_secondary` trên nền thanh `surface_variant`.
- Nút đóng: cạnh `controls.tab_close_size` (28, không nhỏ hơn 24), sát mép phải tab; **hiện** ở tab đang chọn và tab đang hover, khi
  nằm trọn trong dải tab (`TabBar::close_visible`). Hit-test dùng **cùng** điều kiện: nút không hiện thì nhấp nút chính vào chỗ
  của nó là chọn tab; nút lộ một phần ở mép dải tab không hiện, không bấm được. **Luôn đóng được bằng bàn phím** qua Delete trên
  tab đang chọn, và bằng nhấp giữa.
- Huy hiệu trạng thái: icon + chữ ngắn tuỳ chọn cùng màu `StatusBadge::color`; `label` là tên đọc được.
- Chỉ các tab giao với dải tab được vẽ và được xét khi hit-test; tìm tab chọn là O(1) (chỉ số tính một lần ở `.selected`). Vẽ và
  hit-test là O(số tab thấy được). Dựng thanh (`view`), phân loại invalidation và dựng chỉ mục input (bản sao của thanh) là O(số tab).
- Bàn phím (roving focus; tab đang focus **là** tab đang chọn nên không thêm state focus): ←/→ chuyển và chọn ngay, **vòng tròn** (mẫu
  tablist của WAI-ARIA; đặc tả không nói rõ, chọn vòng tròn), Home/End, Delete đóng tab đang chọn nếu đóng được, Enter/Space chọn.
  Tổ hợp có Ctrl/Alt/Logo bị bỏ qua (dành cho phím tắt của app, ví dụ `Ctrl+Tab`).
- Chuột: nút chính chọn / đóng (nút ×) / cuộn một tab (nút ◂ ▸); nút giữa đóng tab dưới con trỏ nếu đóng được; con lăn cuộn ngang
  (`y < 0` sang phải, 48 dp mỗi dòng).

## Hợp đồng Invalidation (H1, H3, H5, H6)

- **H1**: `ElementKind::TabBar` có nhánh trong `kind_facts` (`match` đầy đủ) và hai hàm so có destructuring đầy đủ
  (`classify_tab_bar`, `classify_tab`); thêm trường vào `TabBar`/`Tab` mà chưa phân loại thì không biên dịch được. Test: `tab_bar_rows`
  trong `invalidation.rs` (20 hàng) cùng `table_covers_every_field` (đòi hàng cho mọi trường của `TabBar`, `Tab`, `StatusBadge`).
- Bảng QĐ-2 thêm: số tab/khoá/thứ tự/`min_width`/`max_width` đổi → `LAYOUT | PAINT` (không phải `STRUCTURE`: tab không có `WidgetId`
  riêng); `selected`, `label`, `status` (cả huy hiệu), `on_close` `Some` ↔ `None` → `PAINT`; giá trị `Msg` của `on_select`/`on_close`
  → không bit nào (như `Button.on_press`).
- **`WidgetState.scroll_offset` đổi từ `LAYOUT` thành `LAYOUT | PAINT`** (`classify_state`, bảng, test): đây là **điểm lệch so với
  ADR 0017 cần PM xem**. `scroll_offset` của `TabBar` dời các tab bên trong một node không đổi `rect`, nên quy tắc 3 ("layout ⇒ paint
  khi rect đổi") không bắt được và kết quả incremental sẽ khác kết quả toàn bộ (quy tắc 7). `classify_state` không biết `tag`, nên chọn
  siêu tập an toàn cho mọi node (đúng nguyên tắc bit sinh ra ⊇ bit tối thiểu); với `ScrollView` chỉ là dư một bit `PAINT`.
- **H3**: lệnh vẽ của thanh chỉ phụ thuộc thuộc tính của nó, `LayoutNode` của nó, `WidgetState::scroll_offset` của nó và `PaintInput`;
  không đọc state của anh em. Clip của thanh là `LayoutNode::clip` (= rect) giao với dải tab.
- **H5**: tái dùng `scroll_offset` cho độ lệch cuộn ngang; thêm **một** trường `WidgetState::hover_part` (tab dưới con trỏ) khi ghép
  với U6, có hàng `PAINT` trong bảng, nhánh trong `classify_state` (destructuring đầy đủ) và 4 hàng test (`state.hover_part`).
  Runtime chỉ đổi hai trường này qua setter `pub(crate)` trả `bool`: `set_scroll_offset`, `set_hover_part` (và `set_hover` xoá
  `hover_part` của widget cũ).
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

1. **Hit-test**: `Behavior::TabBar` (bản sao của thanh); hình học tính từ `rect` của layout, `scroll_offset`, theme và scale của khung
   đã vẽ (`Env` mang theme và scale).
2. **Chuột**: lần nhấn ghi `TabHit`, lần nhả trên cùng thanh và **cùng vùng** mới là cú nhấp (chọn, đóng, cuộn một tab). Tab dưới con
   trỏ là tab đang hover, nên nút đóng của nó đang hiện và bấm được (cùng điều kiện với vẽ). Nhấp giữa trên tab đóng được phát
   `on_close` và không tới app; ở chỗ khác chuyển tiếp như cũ (lần nhả đi theo lần nhấn).
3. **Bàn phím**: thanh focus được mặc định; ←/→/Home/End/Enter qua bước 1.5, Space/Delete qua bước 1.3 của U6; phím khác bị thanh
   nuốt (như nút).
4. **Con lăn**: `PlatformEvent::Scroll` trên thanh tràn cuộn dải tab; không cuộn được thì đi tiếp cho app (trước đây mọi `Scroll`
   tới app).
5. **Tab chọn đổi** (app đổi sau thông điệp của phím hay nhấp, tự chọn tab mới, hay chèn tab làm chỉ số dời): `dispatch::settle_tabs`
   khi chốt khung cuộn vừa đủ để tab chọn nằm trọn trong dải; tab chọn không đổi thì giữ độ lệch của người dùng.
6. **Hover theo tab**: `WidgetState::hover_part`, do `sync_pointer` ghi; `paint.rs` truyền vào `tabs::paint`.
7. **`disabled`**: dùng chính sách của U6 (không hover, nhấn, focus); thêm: nhấp giữa và cuộn trên thanh vô hiệu đi tiếp cho app.
8. **`audit_targets`**: test qua `Harness` (0 lỗi, thanh có trong `interactive_ids`); vùng bấm con kiểm ở
   `touch_targets_are_at_least_24_dp`.

Test qua `UiApp` thật (`Harness`, `tests/tabs.rs`, mục "Ghép sự kiện vào U6"): `clicking_a_tab_in_the_ui_selects_it_focuses_the_bar_and_passes_audit_targets`,
`hovering_a_tab_shows_its_close_button_and_clicking_it_closes_the_tab`, `a_press_and_a_release_on_different_tabs_is_not_a_click`,
`a_middle_click_closes_the_tab_under_the_pointer_without_reaching_the_app`, `the_wheel_scrolls_an_overflowing_bar_and_other_scrolls_reach_the_app`,
`scroll_buttons_scroll_one_tab_through_the_ui`, `the_keyboard_on_the_focused_bar_selects_closes_and_reveals_the_selected_tab`,
`an_app_side_selection_change_reveals_the_tab_and_leaves_user_scrolling_alone`, `a_disabled_bar_takes_no_focus_click_middle_click_or_wheel`;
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
| P9 | chính | × `t1` đang hiện (3 tab) | mất hover rồi trỏ lại cùng chỗ (× vẽ lại) | cùng chỗ | `on_close(t1)` |
| P10 | chính | thân `t1` (3 tab) | mất hover | cùng chỗ | `on_select(t1)` |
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
đã dời), P8 (đóng `t1` dù × không vẽ), P14 (đóng thay vì chọn), M4, M5, M8 (đóng `t1` dù lần nhấn đã mất hiệu lực).

## Test (`cargo test -p macon-ui --test tabs`)

Chạy trên home1 (`cargo test -p macon-ui --test tabs`): **48 test + 1 bench `#[ignore]`** (34 của bản đầu, 5 của Codex tabs-r1, 9 test
ghép qua `UiApp`), cộng 250 test của `lib` (gồm `tabs::tests`, 20 hàng `tab_bar_rows` và 4 hàng `state.hover_part` của `invalidation`).
Đối chiếu với danh sách của đặc tả 4.12 (≥ 18):

| Đặc tả | Test |
|---|---|
| golden 3 tab có trạng thái, sáng/tối | `golden_three_tabs_with_status_light`, `golden_three_tabs_with_status_dark` (`tests/golden/tabs/three_tabs_*.txt`) |
| tràn 30 tab | `golden_thirty_tabs_overflow_scrolled_to_the_selected_tab` (`overflow_30_light.txt`) và `scroll_buttons_step_one_tab_and_disappear_at_the_ends`, `wheel_scrolls_horizontally_clamped_and_leaves_a_fitting_bar_alone`, `reveal_brings_any_tab_fully_into_the_strip_with_minimal_movement`, `a_bar_too_narrow_for_scroll_buttons_has_none_and_still_works`; qua UI: `the_wheel_scrolls_an_overflowing_bar_and_other_scrolls_reach_the_app`, `scroll_buttons_scroll_one_tab_through_the_ui`, `an_app_side_selection_change_reveals_the_tab_and_leaves_user_scrolling_alone` |
| click chọn | `click_on_a_tab_selects_it_and_emits_on_select`; qua UI: `clicking_a_tab_in_the_ui_selects_it_focuses_the_bar_and_passes_audit_targets`, `a_press_and_a_release_on_different_tabs_is_not_a_click` |
| click × cho `on_close`, không cho `on_select` | `click_on_the_close_button_emits_on_close_and_never_on_select`, `tab_that_cannot_close_has_no_close_hit_area`, `a_primary_click_where_a_hidden_close_button_would_be_selects_the_tab`; qua UI: `hovering_a_tab_shows_its_close_button_and_clicking_it_closes_the_tab` |
| nhấp giữa đóng | `middle_click_closes_a_tab_anywhere_on_it_even_when_not_selected`; qua UI: `a_middle_click_closes_the_tab_under_the_pointer_without_reaching_the_app` |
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

## Chưa kiểm / không chắc

- Chưa chạy trên cửa sổ thật; chưa so GPU. Vị trí dọc của chữ và độ rộng chữ của huy hiệu dựa trên số đo danh nghĩa
  (0,5 em/ký tự, cao 1,25 em) vì `paint` không có `TextMeasure`; với font thật có thể lệch khoảng 1 dp. Nhãn dài bị **cắt** theo clip,
  không có "…". Ở `min_width` 96 dp, tab đóng được còn đúng 52 dp cho nhãn (96 − 8 đệm − 28 nút × − 4 − 4), tức khoảng 7 ký tự chữ 14 dp:
  đặc tả cố định 96 và nút × ≥ 24, nên nhãn ngắn thì vừa, nhãn dài (ví dụ "Phiên 12") có thể bị cắt ở tab thu nhỏ hết cỡ; app muốn nhiều chỗ
  hơn thì tăng `tab_width(min, ..)`.
- Chiều rộng `Hug` của thanh là 0 (lá không có kích thước tự nhiên theo chiều ngang); dùng `Fill` (mặc định) hoặc `Fixed`.
- Dấu của `ScrollDelta` ngang (`x > 0` sang phải) theo suy luận từ winit, chưa thử trên thiết bị; dọc theo tài liệu của engine
  (`y > 0` là nội dung cuộn lên).
  Tài liệu của `testing::Harness::scroll_at` (U6) viết "dương là cuộn xuống theo quy ước winit", dễ đọc ngược với câu của engine;
  test ghép U6 của thanh tab chỉ dựa vào dấu của `ScrollDelta` (âm là sang phải), không dựa vào câu đó. Không sửa mã U6 ở PR này.
