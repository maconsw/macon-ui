# U-TABS: thanh tab (`TabBar`)

Chỉ **cộng thêm** API công khai (mọi mục là `Experimental:`); không đổi chữ ký có sẵn. Gộp vào `CHANGELOG.md` mục
"Unreleased" ở mốc. Tuân hợp đồng Invalidation (ADR 0017 QĐ-2, QĐ-6 H1, H3, H5, H6).

## Thêm mới (`widgets::tabs`)

- `StatusBadge { icon, text, color, label }` (`#[non_exhaustive]`; dựng bằng `StatusBadge::new(icon, color, label)` và
  `.text(..)`: bên ngoài crate không dựng được struct `non_exhaustive` bằng literal).
- `Tab<Msg> { key, label, status, on_select, on_close }` (`#[non_exhaustive]`): `Tab::new`, `.status(..)`, `.closable(..)`.
- `TabBar<Msg>`: `TabBar::new`, `.selected(key)`, `.tab_width(min, max)` (mặc định 96 và 220 dp); thêm các hàm đọc `tabs()`,
  `selected_key()`, `selected_index()`, `strip(rect, scroll_offset, theme, scale)`.
- `Element::tab_bar(TabBar) -> Element`: chiều rộng mặc định `Fill(1.0)`.
- `ElementKind::TabBar(TabBar<Msg>)` (biến thể mới, tag `"tab_bar"`).
- `TabStrip`: hình học một thanh trong một hình chữ nhật cụ thể, nguồn **duy nhất** cho vẽ và hit-test
  (`compute`, `tab_rect`, `close_rect`, `prev_button`, `next_button`, `strip_rect`, `visible_range`, `reveal`, `clamp_scroll`,
  `can_scroll_prev/next`, ...).
- Sự kiện **thuần** (không phụ thuộc mã U6): `TabBar::hit_test`, `TabBar::click`, `TabBar::key`, `TabBar::wheel`, kết quả là
  `TabResponse::{Ignored, Select, Close, Scroll}`; vùng bấm là `TabHit::{Tab, Close, ScrollPrev, ScrollNext}`.

## Điểm nối đã sửa (đúng danh sách của quy tắc điểm nối)

`components.rs` (biến thể + `tag()`), `layouts.rs` (`kind_layout`: lá cắt theo rect, sàn cao `tab_bar_height`), `paint.rs` (nhánh
vẽ và nhánh bán kính vòng focus), `widgets/mod.rs` (`pub mod tabs`), `invalidation.rs` (xem dưới). `dispatch.rs`, `runtime.rs`,
`app.rs`, `keyboard.rs`: **không đụng**.

Trong `paint.rs` ngoài các nhánh trên chỉ đổi khả năng nhìn thấy: `Painter::new`, `set_clip`, `finish` và trường `scale` thành
`pub(crate)` để `widgets::tabs` đặt clip riêng cho dải tab và để test đơn vị của nó dựng `Painter`.

## Hành vi

- Cao `controls.tab_bar_height` (36). Tab rộng `clamp(rộng_thanh / số_tab, min_width, max_width)`; khi `số_tab × min_width` vượt bề rộng
  thì tab giữ `min_width` và thanh **cuộn ngang**: hai nút ◂ / ▸ rộng `controls.min_target` (24 dp) cao bằng thanh, độ lệch cuộn là
  `WidgetState::scroll_offset` (dp, ngang, được kẹp khi dùng). Nút ở đầu mút không cuộn thêm được thì **không vẽ** và không bấm được.
- Tab chọn: nền `surface` **và** vạch dưới 2 dp `primary`; chữ `on_surface`. Tab khác: chữ `text_secondary` trên nền thanh `surface_variant`.
- Nút đóng: cạnh `controls.tab_close_size` (28, không nhỏ hơn 24), sát mép phải tab; vẽ ở tab đang chọn và tab đang hover; **luôn bấm được
  bằng bàn phím** qua Delete trên tab đang chọn.
- Huy hiệu trạng thái: icon + chữ ngắn tuỳ chọn cùng màu `StatusBadge::color`; `label` là tên đọc được.
- Chỉ các tab giao với dải tab được vẽ (O(số tab thấy được)).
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
- **H5**: **không thêm trường `WidgetState`** (không đụng `runtime.rs`): tái dùng `scroll_offset` cho độ lệch cuộn ngang. Mọi lần đổi nó
  phải qua setter của U6/U-R3 (trả `bool`, đánh dấu `LAYOUT | PAINT`).
- **H6**: mỗi tab có `key`; `TabBar::selected` so theo khoá, không theo chỉ số.

## Điểm ghép sau U6 (không viết bản tạm)

U6 (PR #21) chưa merge nên `dispatch.rs` còn là khung rỗng và module này không phụ thuộc mã U6. Khi U6 merge, nhánh `ElementKind::TabBar`
của `dispatch` cần (giao diện đã có sẵn, chỉ ghép):

1. **Hit-test**: tìm node `tab_bar` theo `LayoutTree`, lấy `strip = bar.strip(node.rect, scroll_offset, theme, scale)`.
2. **Chuột**: gọi `bar.click(&strip, vị_trí, nút)` khi nhả chuột trên cùng vùng đã nhấn; `Select`/`Close` → phát `msg`; `Scroll(v)` → ghi
   `scroll_offset = v` bằng setter của U6.
3. **Bàn phím**: node `tab_bar` là widget focus được; gọi `bar.key(&phím, &modifiers)` cho sự kiện nhấn khi nó có focus; `Select` → phát `msg`
   rồi đưa tab vào khung bằng `strip.reveal(index)`.
4. **Con lăn**: `bar.wheel(&strip, delta)`; `Ignored` thì sự kiện đi tiếp.
5. **Tab được chọn do app đổi** (ví dụ thêm tab mới và chọn nó): cần gọi `strip.reveal(index)` khi `selected` đổi; chưa có nơi nào làm việc đó.
6. **Hover theo tab** (lớp hover và nút × của tab không chọn): `tabs::paint` đã nhận `hovered: Option<usize>`, nhưng `paint.rs` truyền
   `None` vì `WidgetState` chỉ có `hovered` cho cả node. Cần một chỗ lưu "tab đang hover" (trường `WidgetState` hoặc state riêng của
   U6) và gán ở `paint.rs`. Việc này đã có test đơn vị (`hovered_unselected_tab_shows_its_close_button_and_keeps_aa_contrast`).
7. **`disabled`**: `dispatch` phải bỏ qua thanh có `style.disabled` (các hàm thuần không biết `StyleProps`).
8. **`testing::audit_targets` (U6)**: chỉ thấy node `tab_bar` (36 × rộng), không thấy vùng bấm con. Test `touch_targets_are_at_least_24_dp`
   kiểm cùng điều kiện (mọi vùng nhận click ≥ 24×24 dp: tab, nút ×, nút ◂ ▸) trên `TabStrip` ở scale 1; 1,25; 1,5; 2. Khi
   `audit_targets` có, thêm lời gọi trên node thanh và giữ test hiện có cho các vùng con.

## Test (`cargo test -p macon-ui --test tabs`)

Chạy trên home1 (`cargo test -p macon-ui --test tabs`): **34 test + 1 bench `#[ignore]`**, cộng 222 test của `lib` (gồm `tabs::tests` và
20 hàng `tab_bar_rows` của `invalidation`). Đối chiếu với danh sách của đặc tả 4.12 (≥ 18):

| Đặc tả | Test |
|---|---|
| golden 3 tab có trạng thái, sáng/tối | `golden_three_tabs_with_status_light`, `golden_three_tabs_with_status_dark` (`tests/golden/tabs/three_tabs_*.txt`) |
| tràn 30 tab | `golden_thirty_tabs_overflow_scrolled_to_the_selected_tab` (`overflow_30_light.txt`) và `scroll_buttons_step_one_tab_and_disappear_at_the_ends`, `wheel_scrolls_horizontally_clamped_and_leaves_a_fitting_bar_alone`, `reveal_brings_any_tab_fully_into_the_strip_with_minimal_movement` |
| click chọn | `click_on_a_tab_selects_it_and_emits_on_select` |
| click × cho `on_close`, không cho `on_select` | `click_on_the_close_button_emits_on_close_and_never_on_select`, `tab_that_cannot_close_has_no_close_hit_area` |
| nhấp giữa đóng | `middle_click_closes_a_tab_anywhere_on_it_even_when_not_selected` |
| bàn phím | `arrows_move_and_select_at_once_and_wrap_around`, `home_and_end_jump_to_the_ends`, `delete_closes_the_selected_tab_only_when_it_can_close`, `enter_and_space_select_the_current_tab`, `keys_with_ctrl_alt_or_logo_and_unrelated_keys_are_left_to_the_app`, `keyboard_without_a_selected_tab_enters_at_the_ends` |
| `audit_targets` 0 lỗi | **chưa dùng được** (hàm của U6): `touch_targets_are_at_least_24_dp` kiểm cùng điều kiện trên `TabStrip` ở scale 1; 1,25; 1,5; 2 (xem điểm ghép 8) |
| `audit_text_contrast` 0 lỗi | mọi golden (`assert_clean` chạy cả `audit_text_contrast` lẫn `audit_text_sizes(12)`), `badges_keep_aa_contrast_in_both_themes_for_every_status_role` (4 vai trò × 2 theme), `hovered_unselected_tab_shows_its_close_button_and_keeps_aa_contrast` |
| mỗi `StatusBadge` có `label` và glyph khác nhau | `every_status_icon_has_its_own_glyph_and_readable_label` |

Thêm: vạch dưới 2 dp và nền khác màu (`selected_tab_has_a_two_dp_underline_and_a_different_fill_not_just_a_colour`), nút × chỉ ở tab chọn
(`close_button_shows_only_on_the_selected_tab_when_nothing_is_hovered`), cạnh tab dùng chung và nằm trên lưới pixel
(`tab_edges_share_borders_and_stay_on_the_pixel_grid`), `scroll_offset` là đầu vào vẽ và được kẹp (`scroll_offset_is_a_paint_input_of_the_node`),
vô hiệu làm mờ mọi màu, đầu vào thù địch không panic (`hostile_inputs_never_panic`), tái dùng state qua reconcile.

Golden **chỉ của WP này** (`tests/golden/tabs/`, 3 tệp); không sinh lại golden nào của WP khác.

## Ngân sách hiệu năng (đo, không đặt ngưỡng)

Đặc tả 4.12 không có ngưỡng; hai điều kiện **xác định** (chạy mọi lượt) và một bảng số đo:

- `work_is_bounded_by_the_visible_tabs_not_by_the_tab_count`: số primitive của một khung và số tab được xét **bằng nhau** ở 30, 1.000 và
  100.000 tab (7 tab giao với dải 552 dp), và hit-test tab thứ 99.999 đúng. Việc vẽ và hit-test là O(số tab thấy được).
- Bench `tab_bar_bench` (`#[ignore]`; `cargo test --release -p macon-ui --test tabs -- --ignored --nocapture`), một lần chạy trên home1
  (Xeon E5-2660 v4, máy dùng chung, 300 vòng, thanh rộng 1.280 dp; đo giả `FixedAdvanceMeasure`, không có font), cột sau là p50 / p95:

| số tab | `layout` (cả cây Column+TabBar) | `paint` |
|---|---|---|
| 3 | 3,59 / 3,76 µs | 5,59 / 5,76 µs |
| 30 | 2,19 / 2,50 µs | 11,60 / 16,88 µs |
| 1.000 | 2,16 / 2,24 µs | 11,39 / 13,33 µs |
| 100.000 | 2,13 / 2,23 µs | 11,46 / 13,04 µs |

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
