# U-OVERLAY: lớp phủ bẫy focus (`Modal`)

API công khai chỉ được **cộng thêm** (mọi mục mới là `Experimental:`), trừ **một** thay đổi chữ ký có chủ đích ở
overlay-r8: `testing::audit_targets` nhận `&UiApp` thay cho `&LayoutTree` (mục "Quyết định" số 8). `Cargo.toml`, `Cargo.lock`, `deny.toml`,
`rust-toolchain.toml` và `.github` không đổi. Mốc: dựng trên `main` đã có U6 và U-R2a (ADR 0017 QĐ-1..QĐ-3, H1..H8).

## Thêm mới

- `widgets::modal` (module mới): `Placement` (`Center`, `TopCenter { offset }`; `#[non_exhaustive]`), `Modal<Msg>`
  (`new`, `on_dismiss`, `placement`, `width`, `scrim`, `initial_focus`) và `Element::modal(Modal<Msg>)`. Đặt làm con
  **cuối** của một `Stack` (thường là gốc).
- `components::ElementKind::Modal { on_dismiss, placement, scrim, initial_focus }` (biến thể mới, `tag()` = `"modal"`).
  `ElementKind` đã `#[non_exhaustive]` nên không phá API.
- `testing::TargetIssue::region` (trường mới, `TargetIssue` đã `#[non_exhaustive]`): vùng bấm đã đo, đúng vùng hit-test
  dùng (overlay-r8).
- Không có hàm công khai nào khác: ngăn xếp khôi phục focus (`OverlayEntry`) và mọi hàm của `dispatch` là `pub(crate)`.

## Hành vi

Chi tiết ở `//!` của `widgets/modal.rs` (cấu trúc, layout, vẽ) và `dispatch.rs` (phím, con trỏ).

- **Layout.** Nút `modal` đầy vùng nội dung của `Stack` cha (`Fill` hai trục) và đặt nội dung bằng `align`/`justify`/
  `padding` do `Element::modal` đặt sẵn theo `Placement`. Luật layout riêng duy nhất (`KindLayout::contains`): nội dung
  bị kẹp vào rect của nút `modal`, nên `TopCenter { offset }` lớn hơn chỗ trống đưa nội dung xuống sát mép dưới chứ
  không ra ngoài cửa sổ; nội dung lớn hơn cửa sổ bám mép trên/trái. Widget nằm hoàn toàn ngoài viewport (trong modal
  hay không, từ overlay-r3) có vùng rỗng ở chỉ mục input (không bấm, không focus).
- **Vẽ** (ở vị trí của nút trong cây): scrim (`colors.scrim`) phủ cả vùng, rồi khung của nội dung (`surface`, viền
  `outline`, `radius.large`), rồi nội dung. Clip vuông (E5-CLIP-R).
- **Chặn lớp dưới.** Hit-test, hover, nhấn và `interactive_ids` chỉ xét cây con của modal **trên cùng** (modal đứng sau
  cùng theo thứ tự duyệt trước). Nhấn rồi nhả lên scrim (chính nút `modal`) phát `on_dismiss`; chỗ trống của nội dung
  không làm gì. `scrim(false)` chỉ bỏ nền mờ, vẫn chặn.
- **Phạm vi focus.** Tab/Shift+Tab, thoát focus (`Ctrl+Shift+F6`) và `UiCx::focus` chỉ xét cây con của modal trên cùng
  (hook `focus_scope_root` mà U6 để sẵn).
- **Mở.** Widget đang focus được lưu vào ngăn xếp trong `UiRuntime`; focus vào `initial_focus` (khóa của widget
  trong modal), không có thì widget focus được đầu tiên, không có nữa thì không ai giữ focus. Khóa chỉ được tra trong cây
  con của chính modal (không nhìn nền hay modal khác); nhiều khớp trong modal thì chọn khớp nông nhất rồi sớm nhất theo
  thứ tự cây (overlay-r4). Nút `modal` không bao giờ nhận focus (kể cả `.focusable(true)`): tìm khóa và "widget đầu tiên"
  chỉ trong hậu duệ của modal, và modal không nằm trong thứ tự Tab (overlay-r5).
- **Đóng** (modal biến mất, hoặc bị đặt lại vì đổi loại): focus về ký ức của tầng ngay dưới theo cây nếu nó còn focus
  được trong phạm vi mới, không thì widget ban đầu của modal ngay dưới, hoặc `None` nếu bên dưới là nền (mục "Vòng đời
  `restore`"). `UiCx::focus` đang chờ thắng focus ban đầu và focus trả về.
- **Esc** là bước **1.6** của thứ tự phím (sau `Ui::on_key`, sau widget đang focus nếu nó giữ Esc, sau hành động mặc
  định của widget): phát `on_dismiss` của modal trên cùng; bị nuốt kể cả khi modal không có `on_dismiss` hay bị vô hiệu.
  **Yêu cầu cho U8b** (crate chưa có `TextInput`): khi U8b thêm `TextInput`, nó phải khai `KeyCapture::escape` chỉ khi
  thật sự dùng Esc (ví dụ khi app đặt handler hủy), để ô nhập không có handler hủy không nuốt Esc của modal chứa nó.
- **Hai modal chồng nhau:** modal đứng sau trong cây là modal trên, **bất kể thứ tự mở**: nó giữ focus, Tab, nhấp và Esc.
  Ngăn xếp khôi phục focus luôn theo thứ tự cây và tính lại mỗi khung từ ký ức của từng tầng: đóng modal trên thì focus
  về widget cũ trong modal dưới; đóng modal dưới trước thì modal trên nay trả về nền; modal mở sau nhưng nằm dưới không
  lấy focus và chưa có ký ức (đóng modal trên thì focus vào widget ban đầu của nó); đổi chỗ hai modal thì modal lên trên
  cùng nhận lại focus nó đã có.
- **Vô hiệu** (`.disabled(true)` trên modal): vẫn chặn và vẫn giữ phạm vi focus; không phát `on_dismiss` ở đường nào
  (`activation_messages` trả rỗng cho nút vô hiệu, dùng chung cho nhả chuột, phím và Esc); scrim, nền, viền mờ theo alpha
  vô hiệu. Không lan xuống nội dung (như `Panel`).

## Bảng hành động × trạng thái (review overlay-r1)

**Một định nghĩa "modal trên cùng":** nút `modal` đứng sau cùng theo thứ tự duyệt trước (`focus_scope_root`). Phạm vi
focus, hit-test, Esc (bước 1.6) và việc ai nhận focus khi mở (`settle_overlays`) đều đọc cùng một giá trị đó, không đọc
thứ tự mở. **Một luật vô hiệu:** nút vô hiệu không phát thông điệp ở mọi đường (`activation_messages` trả rỗng), nhưng
vẫn chặn phần bên dưới. **Một luật vùng nhìn:** widget nằm hoàn toàn ngoài viewport có vùng rỗng (không bấm được, không
focus được, không có trong `interactive_ids`); r1 áp cho cây con của modal, overlay-r3 áp cho mọi widget;
`Placement::TopCenter` kẹp nội dung vào trong vùng phủ.

| Trạng thái \ Hành động | Nhấn (chuột chính) | Nhả | Esc | Tab / Shift+Tab | Kích hoạt phím (Enter/Space) |
|---|---|---|---|---|---|
| Nút trong modal trên cùng | focus + capture | trên chính nó: `on_press` | widget không giữ Esc: `on_dismiss` của modal trên cùng | vòng trong modal trên cùng | `on_press` |
| Scrim của modal trên cùng | capture, không focus | trên scrim: `on_dismiss` | `on_dismiss` | (không focus được) | (không focus được) |
| Scrim của modal trên cùng **vô hiệu** | không gì (không capture), vẫn chặn | không gì | nuốt, **không** `on_dismiss`, không lọt ra app | vẫn vòng trong modal | (không focus được) |
| Nút trong modal **dưới** (bị modal khác che), mở trước hay sau modal trên | thuộc scrim của modal trên | `on_dismiss` của modal **trên** | `on_dismiss` của modal **trên** | không vào vòng | không focus được nên không nhận |
| Nút ở lớp nền (bị modal che) | thuộc scrim | `on_dismiss` | `on_dismiss` | không vào vòng | không focus được (đang focus thì mất focus khi modal mở) |
| Nút trong modal **ngoài viewport** (nội dung cao hơn cửa sổ) | không trúng | không click | (như hàng 1, theo widget đang focus) | bỏ qua | không focus được |
| **Cả modal** ngoài viewport / bị clip hết (`reachable_rect` rỗng; overlay-r6) | nền **vẫn bị chặn** (không widget nào trúng, kể cả modal) | không click | `on_dismiss` của modal đó (Esc không cần focus) | không ai nhận focus, không lọt ra nền | không focus được; nền mất focus khi modal mở, đóng thì trả về nền |
| Mở modal **dưới** khi modal trên đang mở | | | | focus ở modal trên không đổi | |
| Đóng modal trên cùng | | | | focus về nơi đã lưu: widget cũ trong modal ngay dưới, hoặc (nếu modal dưới mở sau) widget đầu/`initial_focus` của nó | |

## Vòng đời `restore` của modal (review overlay-r2)

Lớp lỗi chung của r1 (thứ tự modal) và r2 (đích trả focus): `restore` từng được **lưu cố định** vào mục ngăn xếp lúc
modal mở và chỉ được vá ở vài đường (đóng modal dưới), nên thay modal trong cùng khung hay đổi thứ tự hai modal làm mất
đích trả. Mô hình mới tính lại từ **ký ức của từng tầng**, mỗi khung:

- **Tầng** = nền + mỗi modal đang mở (định danh bằng id của nút `modal`), xếp theo **thứ tự cây** (`modal_layers`); tầng
  cuối là tầng trên cùng (`focus_scope_root`).
- **Ký ức** của một tầng = widget giữ focus lần cuối khi tầng đó ở trên cùng. Ký ức của tầng trên cùng là chính focus
  hiện tại; ký ức của các tầng dưới được lưu.
- **`restore` của modal ở vị trí k** = ký ức của tầng ngay dưới nó (k − 1; modal dưới cùng: nền). Đây là đích trả focus
  khi modal đó đóng: chuỗi trả đi theo **thứ tự tầng hiện tại**, không theo thứ tự mở hay chỉ số cũ.
- **Mỗi khung** (`settle_overlays`, sau `reconcile`, trước `settle_focus`): (1) đọc ký ức cũ từ ngăn xếp cũ (tầng trên
  cùng cũ: focus sau `reconcile`); (2) modal đã đóng (biến mất, hoặc trong `gone`: bị xoá/đặt lại) mất tầng cùng ký ức;
  modal mới (kể cả mở lại cùng id) có ký ức rỗng; (3) ký ức trỏ tới widget đã rời cây (không còn nút, hoặc trong `gone`)
  bị **xoá ngay**: widget cùng id quay lại sau là widget mới, không được trả; widget vô hiệu hay vùng rỗng **giữ** ký
  ức (trạng thái tạm), chỉ được kiểm lúc trả; (4) dựng ngăn xếp mới theo thứ tự cây với `restore` = ký ức tầng dưới;
  (5) **tầng trên cùng đổi** (id khác, hoặc cùng id nhưng vừa mở) thì focus = ký ức của tầng trên cùng mới nếu nó còn
  focus được trong phạm vi mới; không thì widget ban đầu của modal (`initial_focus`, rồi widget focus được đầu tiên) hoặc
  `None` cho nền; tầng trên cùng không đổi thì focus không đổi; (6) `UiCx::focus` đang chờ rồi `settle_focus` áp sau.

Ký hiệu: `[A(c), B(a2)]` = cây có modal A rồi B (B trên cùng), `restore` của A là `c` (canvas), của B là `a2` (widget của
A); `—` = ký ức rỗng; `đầu(X)` = `initial_focus`/widget focus được đầu tiên của X. Hàng 1–12: test `row_N_...` ở
`tests/modal_lifecycle.rs`; hàng 13: `a_modal_replaced_by_another_kind_counts_as_closed`, hàng 14:
`a_failed_rebuild_keeps_the_modal_and_the_saved_focus` (cả hai ở `tests/modal.rs`).

| # | Sự kiện | Trước (ngăn xếp, focus) | Sau: focus | Sau: ngăn xếp |
|---|---|---|---|---|
| 1 | Mở A | `[]`, `c` | `đầu(A)` | `[A(c)]` |
| 2 | Mở B trên A | `[A(c)]`, `a2` | `đầu(B)` | `[A(c), B(a2)]` |
| 3 | Đóng B (trên cùng) | `[A(c), B(a2)]`, `b1` | `a2` nếu còn focus được, không thì `đầu(A)` | `[A(c)]` |
| 4 | Đóng A (cuối cùng) | `[A(c)]`, `a1` | `c` nếu còn focus được, không thì `None` | `[]` |
| 5 | Thay A bằng B trong cùng khung | `[A(c)]`, `a1` | `đầu(B)` | `[B(c)]`: B **kế thừa** ký ức nền; đóng B → `c` |
| 6 | Đổi thứ tự `[A,B]` → `[B,A]` | `[A(c), B(a2)]`, `b2` | `a2` (ký ức của A) nếu còn focus được, không thì `đầu(A)` | `[B(c), A(b2)]`; đóng A → `b2`; đóng B → `c` |
| 7 | Mở A **dưới** B (cây `[A,B]`, A mới) | `[B(c)]`, `b2` | `b2` (không đổi) | `[A(c), B(—)]`; đóng B → `đầu(A)` |
| 8 | Đóng A **dưới** B | `[A(c), B(a2)]`, `b1` | `b1` (không đổi) | `[B(c)]` |
| 9 | Hai modal mở cùng khung | `[]`, `c` | `đầu(B)` | `[A(c), B(—)]` |
| 10 | Widget đích bị **xoá** (`c` rời cây khi A mở) | `[A(c)]`, `a1` | `a1` | `[A(—)]`; `c` quay lại rồi đóng A → `None` |
| 11 | Widget đích **vô hiệu** hoặc **ẩn** (vùng rỗng) | `[A(c)]`, `a1` | `a1` | `[A(c)]`; đóng A khi `c` còn vô hiệu/ẩn → `None` (nền) / `đầu` (modal); đã bật lại → `c` |
| 12 | **Nền đổi** (thêm/xoá/đổi chỗ widget khác, id của `c` giữ) | `[A(c)]`, `a1` | `a1` | `[A(c)]`; đóng A → `c` |
| 13 | Modal bị **đặt lại** (đổi loại tại cùng id) | `[A(c)]`, `a1` | như đóng A rồi (nếu vẫn là modal) mở A mới | như 4 rồi 1 |
| 14 | Khung **lỗi** (`view`/`reconcile`/`layout`) | bất kỳ | không đổi | không đổi (runtime cũ được giữ) |

**Mô hình ngẫu nhiên.** `tests/modal_lifecycle.rs` có một mô hình thuần dữ liệu của bảng trên (không đọc gì của
`macon-ui` ngoài id), so với `UiApp` thật qua `Harness` trên 1.200 chuỗi (PRNG splitmix64 tự viết, hạt cố định), mỗi
chuỗi 16 bước chọn ngẫu nhiên trong: mở modal ở vị trí bất kỳ (kể cả dưới modal khác), đóng, thay trong cùng khung,
đổi chỗ hai modal, hai thay đổi bất kỳ trong cùng một khung, xoá/thêm lại, vô hiệu/bật, ẩn/hiện một widget bất kỳ (nền
hoặc modal), Tab, nhấp một widget; so focus sau mỗi bước và sau khi đóng lần lượt mọi modal còn lại ở cuối chuỗi.

## Đường giao sự kiện × trạng thái modal (review overlay-r3)

Lớp lỗi chung của r1 (thứ tự modal), r2 (đích trả focus) và r3 (phím lặp rò qua bẫy focus): **một ràng buộc phạm vi của
modal phải được kiểm tại mọi đường giao sự kiện, tính từ trạng thái hiện tại**. "Phạm vi" là cây con của modal trên cùng
(`focus_scope_root`), hoặc cả cây khi không có modal, **của khung đã chốt gần nhất** (chỉ mục input đổi cùng lúc với
`Keyboard` và capture, trong một giao dịch dựng khung). r3: lần nhấn đã giao cho widget nền trước khi modal mở để lại đường
phím `Forward(nền)`; `frame_committed` chỉ quên đích bị xoá nên lần lặp, chữ đi kèm và lần nhả vẫn tới widget nền.

Quy tắc sau khi sửa: đích chuyển tiếp của phím đang giữ (`KeyDest::Forward(W)`) được kiểm bằng **một** vị từ,
`dispatch::key_target_in_scope` (W có trong chỉ mục và nằm trong phạm vi), ở **hai** chỗ: (a) khi chốt khung
(`Keyboard::frame_committed(gone, vị từ)`): W bị xoá/đặt lại **hoặc ra ngoài phạm vi mới** thì đường phím và chữ chờ của
nó thành `Nobody`, **vĩnh viễn** cho lần nhấn đó (modal đóng lại cũng không hồi); (b) lúc giao (lặp, nhả, `TextInput`):
W ngoài phạm vi hiện tại thì nuốt. Không chuyển phím đang giữ sang modal: widget trong modal chưa thấy lần nhấn.

Trạng thái: **S0** không modal; **S1** modal mở (lần nhấn/nhấn chuột xảy ra khi modal đã mở); **S2** modal mở **trong lúc**
đang giữ phím hay nhấn chuột từ trước (lần nhấn đã giao cho widget nền); **S3** modal đóng (kể cả khi phím còn giữ từ S1/S2).
Cột là đích hợp lệ; `T` = widget nhận lần nhấn; "nuốt" = không tới widget nào và không tới app.

| Đường giao | S0 không modal | S1 modal mở | S2 modal mở khi đang giữ/nhấn từ trước | S3 modal đóng | Test |
|---|---|---|---|---|---|
| `Ui::on_key` (phím tắt app, bước 1.1) | thấy mọi lần nhấn và lặp | như S0 (cấp app, không phải widget; app biết modal của nó đang mở) | như S0 | như S0 | `on_key_still_sees_presses_and_repeats_while_a_modal_is_open` |
| Phím nhấn | widget đang focus (cả cây), Tab trong cả cây | widget đang focus, luôn trong modal (`settle_focus`); Tab vòng trong modal; Esc không ai dùng: `on_dismiss` của modal trên cùng | (lần nhấn mới là S1) | như S0, hoặc S1 của modal còn lại | `a_key_pressed_inside_the_modal_repeats_and_releases_there`, `tests/modal.rs` (Tab, Esc) |
| Lặp phím (`route_key_repeat`) | đích của lần nhấn: `Forward(T)` → T | `Forward(T)`, T trong modal → T | `Forward(T)`, T ngoài phạm vi mới → **nuốt** (thành `Nobody` khi chốt khung); giữ Tab (`Navigation`) → điều hướng tiếp **trong modal**; `Widget(S)` của `ScrollView` S (U7: lần lặp cuộn tiếp S) ngoài phạm vi mới → **nuốt** như `Forward` (thành `Nobody` khi chốt khung, kiểm lại lúc giao) | lần nhấn đã bị cắt ở S2 → vẫn **nuốt** tới khi nhả (S nền không cuộn tiếp); T nằm trong modal vừa đóng (bị xoá) → nuốt | `a_modal_over_a_scrollable_background_takes_keys_wheel_and_bar_away_from_it` (`tests/modal_scroll.rs`), `a_key_held_on_the_base_stops_repeating_into_it_once_a_modal_opens`, `holding_tab_from_the_base_keeps_navigating_inside_the_modal`, `a_cut_key_stays_cut_after_the_modal_closes_until_pressed_again`, `a_key_held_in_a_modal_that_closes_is_swallowed`, `a_key_held_in_the_lower_modal_is_cut_when_another_modal_covers_it` |
| Nhả phím (`key_released`) | `Forward(T)` → T (kể cả T mất focus, vô hiệu, bị cắt) | như S0 trong modal | `Forward(T)`, T ngoài phạm vi → **nuốt** (bẫy focus tuyệt đối, như capture chuột; app tự mở modal nên tự biết bỏ trạng thái phím giữ của T) | cắt từ S2 → nuốt; T bị xoá → nuốt | `a_release_on_the_base_after_a_modal_opened_is_swallowed`, các test của hàng trên |
| `TextInput` của lần nhấn (ô văn bản) | theo đích lần nhấn (`Forward(T)` → T) | như S0 | ô `Forward(T)`, T ngoài phạm vi → **nuốt** | (ô hết hạn ở sự kiện kế tiếp) | `the_text_of_a_press_on_the_base_is_dropped_once_a_modal_opens` |
| `TextInput` độc lập, `Ime*` | widget đang focus (nút nuốt) | widget đang focus, luôn trong modal | focus đã vào modal khi chốt khung → widget của modal | widget nhận lại focus | `standalone_text_and_ime_go_to_the_focused_widget_of_the_modal` |
| Con lăn (`Scroll`), nút chuột phụ, `ModifiersChanged` | thanh tab (U-TABS) dưới con trỏ (`hit`) cuộn dải nếu tràn, nút giữa trên tab đóng được thuộc thanh; còn lại chuyển tiếp cho app, `event_target` = `None` (không widget nào) | `pointer_target` (U7) trong modal: điểm bắt đầu leo và lần leo tổ tiên chỉ trong phạm vi, nên thanh tab và `ScrollView` dưới modal không cuộn, thanh tab không nhận nút giữa; sự kiện tới app không đích. `ScrollView` trong modal cuộn bằng con lăn | như S0 với lần nhấn nút giữa: xem hàng "Nhả chuột" | như S0 | `scroll_and_secondary_buttons_reach_the_app_without_a_target_while_a_modal_is_open`, `the_wheel_over_a_tab_bar_under_a_modal_does_not_scroll_it`, `a_modal_over_a_scrollable_background_takes_keys_wheel_and_bar_away_from_it` |
| Nhấn chuột chính | `hit` cả cây: focus + capture | `pointer_target` trong modal; ngoài nội dung là scrim, kể cả trên thanh cuộn của `ScrollView` nền (U7: thanh ngoài phạm vi không bao giờ là `Scrollbar`, nên không kéo, không capture nền) | — (kéo thanh cuộn nền đang diễn ra: capture bị `settle_capture` huỷ, lần rê sau bỏ lần kéo) | `pointer_target` cả cây | `tests/modal.rs`: `widgets_below_get_no_hover_and_no_click`, `clicking_the_scrim_dismisses`; `tests/modal_scroll.rs`: `a_click_on_the_covered_background_bar_is_a_click_on_the_scrim` |
| Nhả chuột (chính, giữa) | click nếu nhả trên chủ capture; thanh tab: theo lần nhấn `Armed` | như S0 trong modal | capture nền **bị huỷ** khi chốt khung (`settle_capture`, chủ ngoài phạm vi), trạng thái nhấn xoá; lần nhấn của thanh tab nền (nút chính, nút giữa) **bị huỷ** khi chốt khung (`dispatch::frame_committed`, thanh ngoài phạm vi); nhả → không click, không chọn/đóng tab, không tới app, kể cả khi modal đã đóng trước lúc nhả; lúc giao, click cũng cần `hit` (đã giới hạn) | như S0 | `a_modal_opening_while_a_lower_button_is_pressed_cancels_that_click` (`tests/modal.rs`), `a_press_held_on_a_tab_bar_is_cut_by_a_modal_even_if_it_closes_before_the_release` |
| Hover | `hit` cả cây | `hit` trong modal | widget nền đang hover mất hover khi chốt khung (con trỏ đứng yên) | `hit` cả cây | `a_hovered_base_widget_loses_hover_when_a_modal_opens_under_a_still_pointer` |
| Esc | widget đang focus nếu nó giữ Esc, không thì không ai | widget đang focus giữ Esc, không thì `on_dismiss` của modal trên cùng | Esc giữ trên widget nền giữ Esc → lặp/nhả **nuốt** (như mọi phím) | như S0 | `a_key_held_on_the_base_stops_repeating_into_it_once_a_modal_opens` (có Esc), `tests/modal.rs` (Esc) |
| Canvas (U-CANVAS): đầu vào qua cổng giao `UiApp::deliver_input` (con trỏ, phím, chữ, IME, `WindowFocus`) | đích tính lúc giao (`PointerTo`, focus) | đích tính lúc giao **và** trong phạm vi (`dispatch::canvas_in_scope`, kiểm ở cổng cho mọi loại): canvas nền không nhận gì, kể cả khi con trỏ nằm trên nó (scrim che); canvas trong modal trên cùng nhận như S0 | lần chốt khung bỏ focus (`settle_overlays`/`settle_focus`), hover (`sync_pointer`) và capture (`settle_capture`) của canvas nền; cổng giao cho nó đúng các thông báo mất trạng thái, theo thứ tự của `next_transition`: `CaptureLost`, `PointerLeft`, `FocusLost`; lần nhả/lần rê sau đó không tới nó | focus trả về canvas nền (ký ức của tầng nền): `FocusGained` qua cổng, tới **đời hiện tại** (canvas nền bị đặt lại khi modal mở: ký ức bị quên, không ai nhận focus, đời mới không nhận `FocusGained`); rồi nhận sự kiện như S0 | `tests/canvas_modal.rs` (4 test), `the_delivery_gate_drops_input_for_a_canvas_under_the_modal` (`dispatch.rs`) |

**Mô hình ngẫu nhiên** (`tests/modal_key_scope.rs`): mô hình thuần dữ liệu của các hàng phím trên (phạm vi tính từ danh
sách modal theo thứ tự cây, không đọc mã của crate), so với `UiApp` thật qua `Harness` trên 1.200 chuỗi × 40 bước (PRNG
splitmix64 tự viết, hạt cố định): nhấn/lặp/nhả phím (kèm chữ hay không), chữ độc lập, nhấp một terminal trong phạm vi,
Tab, mở modal ở vị trí bất kỳ, đóng, đổi thứ tự hai modal, xoá/thêm lại một terminal (nền hoặc modal). So nhật ký sự kiện
app nhận (cùng `event_target`) sau mỗi bước, và kiểm độc lập: mọi sự kiện có đích tới app đều có đích trong phạm vi hiện tại.

## Hàng trong bảng `classify` (ADR 0017 QĐ-2, H1)

| Thay đổi | Bit | Vì sao |
|---|---|---|
| `Modal.placement` | `LAYOUT` | đổi chỗ đặt nội dung |
| `Modal.scrim` | `PAINT` | thêm/bớt lệnh vẽ nền mờ |
| `Modal.on_dismiss` (`Some` ↔ `None`, hoặc giá trị `Msg` khác) | không bit | chỉ mục input dựng lại mỗi khung; layout và vẽ không đọc |
| `Modal.initial_focus` | không bit | chỉ đọc lúc modal mở |

- Không có trường mới của `WidgetState`, `StyleProps`, `LayoutProps`, `InteractionProps` hay `Element`: ngăn xếp khôi phục
  focus nằm ở `UiRuntime`, không phải `WidgetState`, nên không có hàng `classify_state`. Hệ quả nhìn thấy được của mở/đóng
  modal (focus vào/ra, hover bị chặn) đi qua `WidgetState.focused`/`hovered`, đã là `PAINT`.
- `kind_facts` có thêm hai ô (`placement`, `scrim`); `kind_fields`, `samples` và 7 hàng test mới (`kind.modal.*`) ở
  `invalidation.rs`; `table_covers_every_field` đòi đủ.
- **Phụ thuộc vẽ mới cần ghi (quy tắc 4 của `invalidation.rs`, đã thêm vào danh sách):** node `modal` vẽ **khung của nội
  dung** từ `rect` của con đầu, nên `rect` của con đầu đổi thì chính node `modal` cũng phải vẽ lại. Quy tắc 3 chỉ cho
  `PAINT` lên con. U-R3 phải coi đây là một phụ thuộc khai báo (con đầu của `modal` → `modal`).

## Quyết định cần PM/chủ dự án xem

1. **Khung do nút `modal` vẽ, không bọc nội dung trong `Panel`.** Bọc sẽ chèn một đoạn id vị trí vô hình giữa `modal`
   và nội dung (`from_keys(["dialog", "body", "ok"])` thành sai) và cần mẹo "bán kính của Panel đổi khi cha là modal" để
   đạt `radius.large`. Đổi lại: (a) có phụ thuộc vẽ ở trên; (b) nội dung phải tự đặt padding (không có token padding hộp
   thoại) và **đừng dùng `Panel` làm gốc nội dung** (nó vẽ nền `radius.medium` đè lên góc bo `radius.large`). Đã ghi ở
   rustdoc. Nếu chủ dự án muốn có padding mặc định, thêm token vào `SpacingTokens`/`ControlTokens` rồi để `kind_layout`
   dùng, nhưng khi đó ID của nội dung vẫn không đổi.
2. **Nhấp scrim cần nhấn rồi nhả** (dùng capture như nút), không phát ngay lúc nhấn. Nhấn trên scrim rồi kéo ra ngoài
   cửa sổ rồi nhả ở chỗ khác thì không đóng.
3. **`Modal::width` là `Option` bên trong**: không gọi thì giữ chiều rộng nội dung tự đặt (spec ghi `width: Length`).
   `Fixed` rộng hơn cửa sổ thì tràn (như mọi `Fixed`); không có lề tối thiểu quanh modal (không có token).
4. **`interactive_ids` (và `audit_targets` qua nó) nay chỉ trả widget trong phạm vi modal.** Chưa có modal nào trước WP
   này nên không đổi hành vi hiện có. Từ overlay-r3 nó cũng không trả widget nằm hoàn toàn ngoài cửa sổ (đổi hành vi
   U6 có chủ đích, xem mục 6).
5. **Phụ thuộc H4 (segment có vai trò) chưa có:** scrim và khung vẽ ngay trong thứ tự cây của node `modal`, vì engine chưa
   có `Primitive::Segment` (E-D1). Khi có, nhánh `Modal` ở `paint.rs` là chỗ gắn vai trò `overlay`.
6. **(overlay-r3) Widget ngoài cửa sổ không focus được ở mọi nơi**, không chỉ trong modal: một quy tắc vùng nhìn cho cả
   cây thay cho ngoại lệ "ngoài modal như U6". Không test có sẵn nào đổi kết quả. Hệ quả: cột tràn khỏi cửa sổ (chưa
   cuộn được) không còn Tab tới phần bị khuất; trước U7 không có cách nào làm phần đó hiện ra.
7. **(overlay-r3) Lần nhả của phím đã bị modal cắt bị nuốt**, không giao cho widget nền. Bẫy focus tuyệt đối, như capture
   chuột (huỷ khi modal mở). Đổi lại, app thấy lần nhấn mà không thấy lần nhả của widget nền đó; app là bên mở modal nên
   tự biết lúc đó để bỏ trạng thái "phím đang giữ" của widget nền. Phương án khác (giao lần nhả cho widget nền để đóng
   cặp, chỉ nuốt lặp và chữ) cần một biến thể `KeyDest` mới giữ đích bị cắt; chọn nuốt theo yêu cầu "kiểm phạm vi tại
   mọi đường giao".
8. **(overlay-r8) `audit_targets(app: &UiApp<A>, interactive, min)` thay cho `audit_targets(layout: &LayoutTree, ..)`**
   (API `Experimental`, phá chữ ký). Vùng hit-test chỉ có trong chỉ mục input (phép cắt theo cửa sổ và theo modal không có
   vùng với tới được không có trong `LayoutTree`), nên giữ tham số `&LayoutTree` là giữ một định nghĩa vùng thứ hai, đúng
   gốc của r6 và r8. Nơi gọi đổi `h.layout()` thành `h.ui_app()`. Mọi nơi gọi trong repo đã đổi; chưa có crate ngoài nào
   dùng (`macon-engine` không phụ thuộc `macon-ui`).
   **PM chấp nhận phá chữ ký này (overlay-r9, 2026-12-14):** API ở bậc `Experimental` (chưa cam kết tương thích), không có
   nơi gọi ngoài repo, và giữ chữ ký cũ nghĩa là giữ lại phép đo sai (vùng của layout, không có phép cắt của chỉ mục input)
   hoặc thêm một API song song, tức là hai định nghĩa vùng. Chuyển đổi: `audit_targets(h.layout(), ..)` thành
   `audit_targets(h.ui_app(), ..)`. Chủ dự án được báo trong báo cáo PM.

## Giới hạn / việc để WP khác

- **Cuộn bánh xe** (`PlatformEvent::Scroll`) vẫn chuyển tiếp cho app như U6; `ScrollView` cuộn được là U7: U7 phải dùng
  `InputIndex::hit` (đã giới hạn theo modal) để cuộn không lọt xuống lớp dưới. Chưa kiểm vì U7 chưa merge.
- **TextInput (U8b):** chưa có trong crate. Yêu cầu cho U8b: Esc đi qua widget đang focus trước (bước 1.3), nên `TextInput`
  chỉ được đặt `KeyCapture::escape` khi nó thật sự dùng Esc (ví dụ khi có handler hủy).
- **Bảng lệnh thật** (Modal + TextInput + ListView lọc) là việc của U-DEMO-TERM; golden ở đây dựng bảng lệnh giả bằng
  nhãn (không có widget focus được).
- **Chưa có hoạt ảnh** mở/đóng. Test cũ dùng một `Panel` focus được giữ mọi phím làm "terminal" (viết trước khi U-CANVAS
  merge); canvas thật trong và dưới modal: mục "Đã gộp U-CANVAS" dưới đây.
- **Chờ chạy ban đêm (cần GPU):** dò pixel của scrim (alpha đen phủ lên chữ lớp dưới) và vòng focus trong modal trên
  adapter thật (U-VISUAL); ảnh PNG cho mắt người. Golden ở đây là `DisplayList` văn bản, không chứng minh pha trộn alpha
  trên GPU.

## Kiểm thử

- `tests/modal.rs`: 49 test + 1 bench `#[ignore]` (9 test mới của review overlay-r1, xem mục cuối). Phủ: layout (giữa, `TopCenter`, `Fixed`/`Fill`/`Hug`, offset độc), vẽ
  (scrim, khung `radius.large`, `scrim(false)`), mở (phần tử đầu, `initial_focus`, khóa lạ, không có widget, khung đầu),
  phạm vi (Tab, Shift+Tab, thoát focus, `UiCx::focus`, `interactive_ids`), chặn (hover, nhấp, nhấn dở lúc modal mở),
  đóng (nhấp scrim, nhấp nội dung, Esc, Esc không `on_dismiss`, widget giữ Esc), trả focus (canvas, nút Mở, widget đã
  biến mất, khung lỗi, modal đổi loại), hai modal chồng nhau (3 kịch bản), số `view` mỗi lần mở/đóng, nút `modal` dựng tay
  không con, 4 golden (hộp xác nhận và bảng lệnh, sáng và tối) kèm audit tương phản, cỡ chữ ≥ 12 dp và vùng bấm ≥ 24 dp
  (0 lỗi). Review overlay-r2 thêm 3 test (52 test + 1 bench): `Fill` dưới offset `TopCenter`, `Harness::click` vào
  nút bị mép cửa sổ cắt, và nút ngoài cửa sổ.
- `tests/modal_key_scope.rs` (overlay-r3): 16 test: 14 test theo hàng của bảng "Đường giao sự kiện × trạng thái modal" (2 cho thanh tab của U-TABS, thêm khi gộp main),
  mô hình ngẫu nhiên (1.200 chuỗi × 40 bước, kiểm độ phủ: lần giao bị nuốt vì phạm vi > 300, lần lặp tới đích > 1.000),
  kiểm PRNG tất định. `tests/modal.rs` thêm `widgets_outside_the_window_are_not_interactive_without_a_modal_either`
  (53 test + 1 bench); `keyboard.rs` thêm `a_committed_frame_forgets_forward_targets_that_left_the_focus_scope`.
- `tests/canvas_modal.rs` (gộp U-CANVAS): 4 test giao canvas × modal (mục "Đã gộp U-CANVAS").
- `tests/modal_lifecycle.rs` (overlay-r2): 16 test: 13 test theo hàng của bảng "Vòng đời `restore`", mô hình ngẫu nhiên
  (1.200 chuỗi), kiểm độ phủ của chuỗi ngẫu nhiên (mỗi hàng khó ≥ 100 lần), kiểm hạ tầng ba modal.
- **Bằng chứng test không rỗng (đột biến, mỗi lần một thay đổi, `tests/modal.rs` giữ nguyên):** (1) `focus_scope_root`
  luôn `None`: 14 test đỏ; (2) bỏ `block` trong `hit`: `clicking_empty_space_inside_the_content_does_not_dismiss` đỏ;
  (3) bỏ trả focus: 6 test đỏ; (4) bỏ bước Esc 1.6: 10 test đỏ; (5) bỏ huỷ capture ngoài phạm vi: lần đầu **sống sót**
  (test cũ chỉ kiểm không có `Press`, mà hit-test đã chặn sẵn), nên thêm kịch bản "nhấn dở, mở modal, đóng modal, rồi
  nhả" và kiểm `pressed`; đột biến sau đó đỏ.
- Gate trên home1: xem báo cáo cuối của WP (dòng kết quả thật).

## Hiệu năng (bench `modal_bench`, release, home1)

Chạy: `cargo test --release -p macon-ui --test modal -- --ignored --nocapture`. Mô phỏng `UiApp` bằng `Harness` (FakeHost,
đo chữ giả), cây nền = hàng × 3 widget, mỗi cặp (đóng, mở) đo **xen kẽ** 300/100/40 lần, đơn vị µs, p50 / p95. Máy dùng
chung nên p95 cao có thể do tải; không đặt ngưỡng (như roadmap 3.1 mục 7).

| Cây nền | khung, modal đóng | khung, modal mở | khung không đổi | khung đóng↔mở | rê chuột, đóng | rê chuột, mở |
|---|---|---|---|---|---|---|
| 100 hàng (300 widget) | 1508 / 1682 | 1504 / 1683 | 1523 / 1777 | 1532 / 1797 | 0,5 / 1,2 | 0,1 / 0,2 |
| 1.000 hàng (3.000) | 14.202 / 15.382 | 13.778 / 15.148 | 13.325 / 15.231 | 13.260 / 15.079 | 8,8 / 10,0 | 0,2 / 0,2 |
| 3.000 hàng (9.000) | 48.412 / 57.679 | 47.114 / 55.626 | 47.541 / 91.524 | 46.557 / 90.585 | 25,6 / 45,5 | 0,2 / 0,2 |

Đọc: (1) **không kết luận được** modal thêm hay bớt chi phí khung. Ở cặp *khung, modal đóng / mở*, p50 khi mở **thấp hơn**
khi đóng ở cả ba cỡ (1.504 < 1.508, 13.778 < 14.202, 47.114 < 48.412 µs; chênh 0,3%, 3,0%, 2,7%): không đổi dấu. Dấu đổi
ở cặp *khung không đổi / khung đóng↔mở* (1.532 > 1.523, rồi 13.260 < 13.325 và 46.557 < 47.541). Bench chỉ là một lần
chạy, không có ước lượng sai số (không lặp lại, không khoảng tin cậy); khoảng p50→p95 trong cùng một cột là 8–93%, lớn
hơn mọi chênh lệch p50 ở trên, nên các chênh lệch đó nằm trong dao động đo và không đọc thành "modal làm khung nhanh hơn".
Về cấu trúc, toàn bộ chi phí là đường ống `view → reconcile → layout → paint` của cây nền (ADR 0017: chưa có tăng dần),
modal chỉ thêm 5 node và một lượt quét `settle_overlays` có chi phí O(số node + số modal × (số modal cũ + |gone|) +
(số modal + 1) × |gone|) (`gone` = id bị xoá hay đặt lại; tra tuyến tính trong `old` và `gone`, không dùng chỉ mục băm; số modal
thường chỉ vài, |gone| chỉ gồm id bị xoá hay đặt lại ở khung đó); (2) rê chuột khi modal mở là **O(cây
con của modal)** (0,2 µs ở mọi cỡ) so với O(cây) khi đóng (0,5 → 25,6 µs), vì hit-test bị giới hạn theo phạm vi. Số liệu
của lần đo đầu (đo tuần tự, không xen kẽ) lệch tới 2× giữa "đóng" và "mở" do thứ tự chạy và tải máy, nên bench được viết
lại theo kiểu xen kẽ.

## Gộp với các WP đang review (U-TABS #23, U-CANVAS #24, U7 #26)

Xung đột nhẹ dự kiến, đều là "cả hai cùng thêm", giữ điểm đăng ký tối thiểu: `components.rs` (biến thể cuối `ElementKind`,
nhánh `tag()`, `use`), `layouts.rs` (nhánh `kind_layout`), `paint.rs` (nhánh `match` và nhánh `default_radius` của vòng focus),
`dispatch.rs` (biến thể `Behavior`, nhánh `behavior_of`/`handles_key`/`forwards_unhandled`/`activation_messages`, literal `InputNode` ở test
cần `block: false`, `focus_scope_root`), `invalidation.rs` (`KindFacts`, `kind_facts`, `samples`, `kind_fields`, số `8` ở
`changing_the_kind_of_any_variant_is_structure_only`: cộng thêm một mẫu mỗi WP), `widgets/mod.rs` (`pub mod`).
`runtime.rs` chỉ thêm một trường và một struct `pub(crate)`; `app.rs` chỉ đổi thứ tự trong `rebuild` (tính `gone` trước và gọi
`settle_overlays` trước `settle_focus`).

**Đã gộp U-TABS (#23, vào main) sau overlay-r3.** Ngoài xung đột văn bản, có một chỗ **ngữ nghĩa**: lần nhấn đang giữ trên
thanh tab (`TabPresses`, nút chính và nút giữa) là một đường giao mới mà bảng "Đường giao sự kiện × trạng thái modal" phải
phủ. Nút chính đã bị cắt gián tiếp (capture nền bị `settle_capture` huỷ, rồi `dispatch::frame_committed` thấy thanh mất
capture); nút giữa không dùng capture nên còn sống qua modal và đóng tab khi nhả nếu modal đã đóng trước đó. Sửa:
`dispatch::frame_committed` của U-TABS huỷ lần nhấn khi thanh ra ngoài phạm vi (`InputIndex::in_scope`), cùng vị từ phạm vi
như đường phím. Con lăn và hover của thanh đã đi qua `InputIndex::hit` (giới hạn theo phạm vi) nên không đổi. Bảng
`classify` của hai WP không giao nhau (mỗi bên thêm hàng của loại mình); không xoá test nào của hai bên.
Test: `a_press_held_on_a_tab_bar_is_cut_by_a_modal_even_if_it_closes_before_the_release`,
`the_wheel_over_a_tab_bar_under_a_modal_does_not_scroll_it`.
Đột biến (home1): bỏ `index.in_scope(bar)` khỏi `dispatch::frame_committed`: `a_press_held_on_a_tab_bar_is_cut_by_a_modal_even_if_it_closes_before_the_release` đỏ (15/16 qua).

**Đã gộp U7 (#26, vào main) sau overlay-r5.** Xung đột văn bản ở `app.rs`, `dispatch.rs`, `invalidation.rs`, `keyboard.rs`,
`layouts.rs`, `paint.rs`, `runtime.rs`, `widgets/tabs/model_tests.rs`; giữ cả hai hành vi. U7 gom `rebuild` và layout lại vào
`build_frame`: `settle_overlays` và `frame_committed` có phạm vi chạy ở đó (chỉ layout lại: cùng cây, `gone` rỗng, ngăn xếp
và focus không đổi). `Behavior` có cả `Modal` và `Scroll`, mọi `match` liệt kê đủ (không `_`); `KindLayout` có cả `contains`
và `scrolls`. Bảng `classify` không đổi (U7 không thêm trường; hàng `Modal.*` giữ nguyên, `samples` vẫn 9 mẫu).

| # | Điểm giao (phát hiện khi gộp) | Bất biến sau khi gộp | Test |
|---|---|---|---|
| 1 | U7 cho lần lặp của `KeyDest::Widget(S)` cuộn tiếp `ScrollView` S, còn vị từ phạm vi của overlay-r3 chỉ xét `Forward`: giữ ArrowDown trên S nền rồi mở modal thì S tiếp tục cuộn dưới modal | `Keyboard::frame_committed` quên cả `Forward(W)` và `Widget(W)` khi W bị xoá/đặt lại **hoặc** ra ngoài phạm vi (vĩnh viễn, không hồi khi modal đóng); `route_key_repeat` kiểm lại `key_target_in_scope` trước khi cuộn S. S trong modal cuộn bằng phím như cũ | `a_committed_frame_forgets_widget_targets_that_left_the_focus_scope` (`keyboard.rs`), `a_modal_over_a_scrollable_background_takes_keys_wheel_and_bar_away_from_it` |
| 2 | `pointer_target` (U7) dùng chung cho hover/nhấn/nhả/nút giữa/con lăn: thanh cuộn nền nằm dưới scrim có thể nhận nhấn nếu tìm ngoài phạm vi | `top_at`, `scrollbar_at` và lần leo con lăn chỉ đi trong `InputIndex::range()` (phạm vi modal), nên thanh cuộn và `ScrollView` nền không bao giờ là đích khi modal mở; nhấn ở đó là nhấn lên scrim; con lăn leo tới nút `modal` thì dừng và tới app | `a_modal_over_a_scrollable_background_takes_keys_wheel_and_bar_away_from_it`, `a_click_on_the_covered_background_bar_is_a_click_on_the_scrim` |
| 3 | Focus do modal đặt (`settle_overlays`: widget ban đầu, đích trả về) đi bằng `set_focus` trực tiếp nên không qua bộ phân xử cuộn: `initial_focus` trong `ScrollView` bị cắt một phần không được cuộn vào tầm nhìn; báo `KeyboardFocus` ngay trong `settle_overlays` lại đè yêu cầu cuộn của `UiCx::focus` đang chờ (thắng widget ban đầu ngay sau đó) | Nguồn mới `ScrollIntent::ModalFocus(M)` (quy tắc 3b ở `widgets::scroll`, bảng phân xử toàn phần): báo **sau** `settle_focus` và chỉ khi M còn giữ focus; thay `None`/`Focus(_)` bằng `Focus(M)`, giữ `Explicit(B)` của `scroll_into_view` trong cùng lượt | `the_initial_focus_inside_a_scroll_view_is_scrolled_into_view`, `a_pending_focus_beats_the_initial_focus_and_keeps_its_own_scroll`, `scroll_into_view_in_the_same_update_wins_over_the_initial_focus_scroll`, `the_focus_restored_on_close_is_scrolled_into_view`, `modal_focus_replaces_focus_requests_and_yields_to_scroll_into_view` (`widgets/scroll.rs`) |
| 4 | `layouts.rs`: vùng phủ (`contains`) và clip/cuộn của `ScrollView` | Hai cờ độc lập của `KindLayout`: kẹp nội dung modal tính trên toạ độ chưa cuộn, phép dời cuộn tịnh tiến cả modal lẫn nội dung (modal lồng trong `ScrollView` vẫn kẹp đúng); `ScrollView` trong nội dung modal cắt con theo rect của nó như mọi nơi. Chỉ mục input giao clip với cửa sổ (overlay-r3) cho mọi nút, kể cả `ScrollView` | (test có sẵn của hai bên; `the_geometry_puts_the_background_scroll_view_and_its_bar_under_the_scrim_only`) |
| 5 | Mô hình tham chiếu của U-TABS (`widgets/tabs/model_tests.rs`): U7 thêm `ScrollView` bọc thanh và vùng che của thanh cuộn, overlay cắt vùng thấy được của thanh theo cửa sổ | `Model::visible` = phần vẽ ∩ cửa sổ, `covered` của thanh cuộn dùng `SvGeometry` có `clip` đã giao cửa sổ (như chỉ mục input), hover cần cả hai; bảng thuộc tính và mọi bước so của hai bên giữ nguyên | `random_sequences_match_the_reference_model` |

Tài liệu đi kèm: mục "Cuộn" và "Lần lặp" ở `//!` của `dispatch`, bảng `Keyboard` ở `keyboard.rs`, thứ tự `build_frame` ở `app.rs`,
quy tắc 3b và hàng `ModalFocus` ở bảng phân xử của `widgets::scroll`.

**Đã gộp U-CANVAS (#24, vào main) sau overlay-r7.** Xung đột văn bản ở `components.rs`, `dispatch.rs`, `invalidation.rs`,
`paint.rs`, `runtime.rs`; giữ cả hai hành vi. `ElementKind` có cả `Modal` và `Canvas`, `Behavior` có cả `Modal` và `Canvas`,
mọi `match` liệt kê đủ (không `_`): canvas không phải đích Esc hay scrim, modal không bao giờ là đích phím (`forwards_unhandled`
`false`, `ready_for_keys` `true` cho đủ nhánh) và không phải widget tương tác (`clickable` `false`, vẫn là đích con trỏ của
scrim). `UiRuntime` giữ cả ngăn xếp modal (`overlays`) lẫn thế hệ đời và `CanvasLife`; `build_frame` không đổi thứ tự
(`settle_overlays` → `settle_focus` → `settle_capture` → `sync_pointer`), chuyển trạng thái canvas do chốt khung vẫn giao **sau**
`draw` (T4 của `changes/U-CANVAS.md`). `samples` của `invalidation.rs` có 10 mẫu.

| # | Điểm giao | Bất biến sau khi gộp | Test |
|---|---|---|---|
| 1 | Cổng giao canvas (`deliver_input`) và phạm vi modal | Cổng kiểm phạm vi **lúc giao** cho mọi loại đầu vào (`dispatch::canvas_in_scope`, cùng `InputIndex::in_scope` với đường phím và thanh tab): canvas dưới modal trên cùng không nhận phím, chữ, IME, con trỏ hay `WindowFocus`; canvas trong modal nhận bình thường. Bước định tuyến (`pointer_target`, `key_target_in_scope`) đã chọn đích trong phạm vi nên vị từ ở cổng là chốt chặn cuối (như kiểm lúc giao của overlay-r3) | `a_base_canvas_goes_quiet_while_a_modal_is_open_and_resumes_when_it_closes`, `window_focus_reaches_the_modal_canvas_not_the_base_one` (`tests/canvas_modal.rs`); `the_delivery_gate_drops_input_for_a_canvas_under_the_modal` (`dispatch.rs`) |
| 2 | Canvas nền giữ focus/hover/capture khi modal mở | Theo bảng overlay: **huỷ**, không giữ tới lúc nhả. Lần chốt khung bỏ cả ba (focus vào modal, hover sang scrim, capture vì chủ ra ngoài phạm vi), `next_transition` báo `CaptureLost`, `PointerLeft`, `FocusLost` cho đời của canvas nền (thông báo mất trạng thái không qua vị từ phạm vi); lần nhả tới sau không tới canvas, không click | `a_base_canvas_holding_the_pointer_loses_capture_when_a_modal_opens`, `a_base_canvas_goes_quiet_while_a_modal_is_open_and_resumes_when_it_closes` |
| 3 | Focus trả về canvas khi modal đóng | `settle_overlays` trả focus về ký ức của tầng nền; `next_transition` giao `FocusGained` cho đời hiện tại (thế hệ trong chỉ mục mới) qua cổng; ký ức trỏ tới đời đã kết thúc (canvas nền bị đặt lại dưới modal) bị quên nên đời mới không nhận `FocusGained` | `a_base_canvas_goes_quiet_while_a_modal_is_open_and_resumes_when_it_closes`, `a_base_canvas_reset_under_the_modal_does_not_get_focus_back` |
| 4 | Bảng `classify` | `KindFacts` có đủ ô của hai bên (`placement`, `scrim`, `paint_key`, `focusable`), mọi biến thể điền đủ; hàng `kind.modal.*` và `kind.canvas.*` giữ nguyên; `table_covers_every_field` đòi đủ. Mở/đóng modal đổi focus/hover của canvas qua setter state (đã là `PAINT`, K7), không thêm hàng | (test có sẵn của hai bên ở `invalidation.rs`) |

Đột biến (home1, bản sao): `canvas_in_scope` luôn `true`: `the_delivery_gate_drops_input_for_a_canvas_under_the_modal` đỏ;
`tests/canvas_modal.rs` 4/4 vẫn xanh. Đó là kỳ vọng (như M3 của overlay-r3): bước định tuyến và lần chốt khung đã chặn
canvas nền trước khi tới cổng, nên vị từ ở cổng là chốt chặn cuối, chỉ test đơn vị gọi thẳng `deliver_input` bắt được.

## Chưa kiểm

- Giá trị `FixedAdvanceMeasure` 0,5 em khác font thật nên chiều rộng `Hug` của nội dung trong ảnh thật sẽ khác golden.
- Hành vi trên Windows với IME khi modal mở (focus chuyển ngay lúc mở nên cửa sổ gợi ý IME có thể còn ở vị trí cũ cho tới khi
  widget mới đặt lại `set_ime_cursor_area`): chờ U8b.
- Nhiều modal lồng nhau theo cây (modal trong nội dung modal) chưa có test riêng; `focus_scope_root` chọn nút `modal`
  sau cùng theo thứ tự duyệt trước (luôn là hậu duệ), nên phạm vi là modal trong cùng.
- Luật "ngoài viewport là vùng rỗng" nay áp cho cả cây (overlay-r3): widget tràn hoàn toàn khỏi cửa sổ không còn vào vòng
  Tab như ở U6. Khi chưa có cuộn bằng tay, người dùng bàn phím không với tới widget đó (trước đây với tới được nhưng
  focus nằm ngoài cửa sổ, không thấy). U7 đã gộp và giữ nguyên chính sách này (widget cắt một phần được Tab tới và cuộn
  vào tầm nhìn; cắt hết thì không), nên `initial_focus` trỏ tới widget bị cắt **hết** trong `ScrollView` của modal cũng
  không khớp (rơi về widget focus được đầu tiên). Giới hạn đã biết, để PM/chủ dự án xét cùng chính sách vùng rỗng.

## Review overlay-r1: phát hiện → bất biến → test

| # | Phát hiện (Codex) | Bất biến sau khi sửa | Test (`tests/modal.rs`) |
|---|---|---|---|
| 1 | `focus_scope_root` theo thứ tự cây nhưng `settle_overlays` theo thứ tự mở và `set_focus` cho mọi modal mới: mở B rồi A thì B mất focus, đóng B không trả focus | Một định nghĩa modal trên cùng (`focus_scope_root` = nút `modal` cuối của `modal_layers`) cho phạm vi focus, hit-test, Esc và việc nhận focus khi mở; ngăn xếp khôi phục theo thứ tự cây; chỉ modal trên cùng nhận focus | `opening_a_lower_modal_after_the_top_one_keeps_focus_in_the_top_one`, `opening_b_then_a_and_closing_a_first_keeps_focus_in_b_then_restores_the_canvas`, `two_modals_opening_in_the_same_frame_focus_only_the_top_one`, `a_lower_modal_is_covered_by_the_top_one_in_either_opening_order` (cả hai thứ tự; ba test A rồi B có sẵn giữ nguyên) |
| 2 | `TopCenter { offset: 1e9 }` đặt nội dung ở `y = 300` (ngoài viewport) mà nút vẫn focus được | Layout kẹp nội dung vào rect của nút `modal`; trong chỉ mục input, widget của modal bị cắt theo viewport, nằm hoàn toàn ngoài thì vùng rỗng (không bấm, không focus) | `a_top_center_offset_larger_than_the_room_keeps_the_content_inside` (1e9, 1e30, `f32::MAX`), `an_invalid_top_center_offset_puts_the_content_at_the_top_edge` (âm, NaN, ±∞), `widgets_of_a_modal_outside_the_viewport_are_neither_focusable_nor_clickable` |
| 3 | Modal `.disabled(true)`: chuột lọc vô hiệu nhưng Esc vẫn phát `on_dismiss`; vẽ bỏ qua alpha vô hiệu | `activation_messages` trả rỗng cho mọi nút vô hiệu (một luật cho nhả chuột, phím, Esc); modal vô hiệu vẫn chặn, vẫn nuốt Esc; `modal::paint` mờ scrim/nền/viền bằng `Painter::fade` | `a_disabled_modal_blocks_but_never_dismisses`, `a_disabled_modal_paints_a_faded_scrim_and_frame` |
| 4 | Rustdoc `UiApp::interactive_ids` còn nói "mọi widget" | Rustdoc của `UiApp::interactive_ids` và `Harness::interactive_ids` nêu phạm vi modal, vùng rỗng, vô hiệu | (tài liệu; `only_widgets_of_the_modal_are_interactive` có sẵn) |
| 5 | Diễn giải bench "đổi dấu giữa các cỡ" sai cặp cột, không có sai số | Mục Hiệu năng gắn nhận xét với đúng cặp cột và nói rõ không kết luận được | (tài liệu) |

## Review overlay-r2: phát hiện → bất biến → test

Cả năm phát hiện đã được kiểm trên mã trước khi sửa và đều đúng. Lớp chung của (1), (2) với r1: vòng đời `restore` của
modal (xem mục "Vòng đời `restore`", bảng viết trước khi sửa).

| # | Phát hiện (Codex) | Bất biến sau khi sửa | Test |
|---|---|---|---|
| 1 | Thay modal A bằng B trong cùng khung: canvas bị loại vì phạm vi đã là B, B lưu focus `None`, đóng B không về canvas | `restore` là ký ức của **tầng** ngay dưới, tính lại mỗi khung; modal mới ở cùng tầng kế thừa ký ức nền chưa bị xoá | `row_5_replacing_a_with_b_in_one_frame_keeps_the_way_back_to_the_base` + mô hình ngẫu nhiên |
| 2 | Đổi `[A,B]` → `[B,A]`: `restore` giữ theo mục cũ, focus rơi, đường về nền mất | Ký ức gắn với id của modal, không với chỉ số; tầng trên cùng đổi thì focus = ký ức của nó (không thì widget ban đầu); chuỗi trả theo thứ tự tầng hiện tại | `row_6_swapping_two_open_modals_restores_each_layer_and_the_base`, `row_6_swapping_onto_a_disabled_memory_falls_back_to_the_first_widget` + mô hình ngẫu nhiên |
| 3 | `TopCenter` offset ≥ chiều cao vùng phủ ép nội dung `Fill` về 0 (ngoài cửa sổ, không focus được) | Trong lớp phủ (`contains`), `Fill` đầy phần dưới offset nhưng không thấp hơn chiều cao tự nhiên của con (tối đa cả rect); phép kẹp đưa nội dung lên cho vừa | `a_fill_height_content_keeps_its_natural_height_under_any_top_center_offset` (offset = viewport, viewport + 1, lấn một phần, 1e9, `f32::MAX`, 100, âm, NaN, ±∞) |
| 4 | `Harness::click` lấy trung điểm từ `rect`/`clip` của layout, có thể ngoài vùng hit-test (nút `y = 64..96`, cửa sổ 70: nhấp `y = 80`) | `Harness::click` nhấp giữa `rect ∩ clip` của chỉ mục input ∩ cửa sổ (`UiApp::hit_region`, `InputIndex::hit_region`); rỗng thì panic nêu id và vùng | `click_by_id_hits_the_visible_part_of_a_button_cut_by_the_window_edge`, `click_by_id_refuses_a_button_entirely_outside_the_window` |
| 5 | Rustdoc `UiRuntime::overlays` ghi "theo thứ tự mở" | Rustdoc nêu thứ tự cây (phần tử cuối là modal trên cùng) và `OverlayEntry::restore` là đích trả focus khi đóng = ký ức tầng ngay dưới | (tài liệu) |

**Thay đổi hành vi cố ý:** tầng trên cùng đổi thì focus luôn được đặt lại theo bảng (trước đây khi đóng chỉ đặt nếu focus
hiện tại không dùng được: hai cách cho cùng kết quả trên mọi test có sẵn vì focus trong modal vừa đóng đã bị `reconcile`
bỏ). Đóng modal trên mà ký ức của modal dưới không còn focus được thì focus vào widget ban đầu của modal dưới (trước đây:
`None`).

**Đột biến (mỗi lần một thay đổi trên bản sao, test giữ nguyên, chạy trên home1):** (M1) `settle_overlays` của
`61f946e` (trước sửa): `tests/modal.rs` 52/52 qua (hành vi cũ được giữ), `tests/modal_lifecycle.rs` 6 đỏ (`row_3_…`,
`row_5_…`, hai `row_6_…`, `row_10_…`, mô hình ngẫu nhiên); (M2) bỏ bước xoá ký ức của widget đã rời cây: 2 đỏ (`row_10_…`,
mô hình ngẫu nhiên); (M3) `Fill` trong lớp phủ lại co theo `ch`: `a_fill_height_…` đỏ; (M4) `Harness::click` cũ: hai test
nhấp theo id đỏ.

## Review overlay-r3: phát hiện → bất biến → test

Cả ba phát hiện đã được kiểm trên mã trước khi sửa và đều đúng. Lớp chung với r1, r2: xem mục "Đường giao sự kiện ×
trạng thái modal" (bảng viết trước khi sửa).

| # | Phát hiện (Codex) | Bất biến sau khi sửa | Test |
|---|---|---|---|
| 1 (chặn) | Modal mở khi đang giữ phím trên widget nền: `frame_committed(&gone)` chỉ quên đích bị xoá, `KeyDest::Forward(nền)` còn, `route_key_repeat` và `text_input` vẫn chuyển tiếp lần lặp, chữ (và lần nhả) tới widget nền | Một vị từ `dispatch::key_target_in_scope` (đích có trong chỉ mục và trong phạm vi focus của khung đã chốt), kiểm khi chốt khung (`frame_committed(gone, vị từ)`: ra ngoài phạm vi thì đường phím và chữ chờ thành `Nobody`, vĩnh viễn) và lúc giao (lặp, nhả, `TextInput`). Capture chuột nền đã bị huỷ khi modal mở (`settle_capture`, có từ r1); con lăn và nút phụ không có đích widget | 12 test hàng + mô hình ngẫu nhiên ở `tests/modal_key_scope.rs`; `a_committed_frame_forgets_forward_targets_that_left_the_focus_scope` |
| 2 (nhỏ) | Rustdoc `interactive_ids` nói "vùng thấy được không rỗng" nhưng chỉ widget trong modal bị giao với viewport | Một quy tắc: chỉ mục input giao `clip` của **mọi** nút với viewport; widget nằm hoàn toàn ngoài cửa sổ có vùng rỗng ở mọi nơi. Rustdoc `UiApp::interactive_ids`, `InputIndex::{interactive_ids, hit_region}`, `Harness::click` và `//!` của `dispatch` nói đúng điều đó; `UiApp::hit_region` không còn giao viewport lần hai | `widgets_outside_the_window_are_not_interactive_without_a_modal_either` |
| 3 (nhỏ) | Chú thích `focus_order` ghi `focus_scope_root` "còn luôn trả `None`" | Chú thích nói `build` truyền cây con của modal cuối theo thứ tự cây; chú thích cũ cùng loại ở test `modal_scoped` cũng sửa | (tài liệu) |

**Đột biến (mỗi lần một thay đổi trên bản sao, test giữ nguyên, chạy trên home1; cargo dừng ở binary test đỏ đầu tiên):**
(M1) `key_target_in_scope` luôn `true` (bỏ kiểm phạm vi ở cả hai chỗ): `tests/modal_key_scope.rs` 6 đỏ (`a_key_held_on_the_base_…`,
`a_release_on_the_base_…`, `the_text_of_a_press_…`, `a_cut_key_stays_cut_…`, `a_key_held_in_the_lower_modal_…`, mô hình
ngẫu nhiên); (M2) chỉ bỏ kiểm khi chốt khung (`frame_committed(&gone, |_| true)`): 2 đỏ (`a_cut_key_stays_cut_…`, mô hình
ngẫu nhiên: lần lặp hồi lại sau khi modal đóng); (M3) chỉ bỏ kiểm lúc giao: **sống sót** (cả 5 binary liên quan xanh). Đây
là kỳ vọng, không phải lỗ hổng test: chỉ mục input và `Keyboard` đổi trong cùng một giao dịch dựng khung, nên sau khi
`frame_committed` đã cắt, lúc giao không bao giờ còn `Forward` ngoài phạm vi; kiểm lúc giao là lớp phòng thủ thứ hai (cùng
vị từ), giữ cho đường phím đúng nếu sau này có chỗ đổi chỉ mục mà quên gọi `frame_committed`. (M4) giao viewport chỉ cho
cây con của modal (như trước): `widgets_outside_the_window_are_not_interactive_without_a_modal_either` đỏ.

## Review overlay-r5: phát hiện → quy tắc → test

Phát hiện đã được kiểm trên mã trước khi sửa và đúng: `Element::modal` trả `Element` nên gọi được `.focusable(true)`;
`is_focusable` chấp nhận, nút `modal` vào thứ tự Tab (`focus_order` duyệt cả gốc phạm vi) và `initial_focus_target` tìm trên
`nodes[root..end]` gồm chính modal, chọn nó (đầu tiên, nông nhất) thay cho widget trong nội dung.

**Quy tắc (đơn giản nhất, nhất quán với bảng trên):** nút `modal` **không bao giờ** nhận focus; `.focusable(true)` trên nó
bị bỏ qua (`Element::is_focusable` trả `false` cho `ElementKind::Modal`, rustdoc của `Element::focusable` và `widgets::modal`
ghi rõ). Hệ quả: (1) modal không nằm trong thứ tự Tab, thoát focus hay `UiCx::focus`; (2) `đầu(X)` ở bảng "Vòng đời `restore`"
và `initial_focus` chỉ tìm trong **hậu duệ** của X (`nodes[root + 1..end]`); (3) modal không có hậu duệ focus được thì không
ai giữ focus, đúng như hàng "modal không có widget" sẵn có (không "tự nhận"). Không đổi hành vi của modal không đặt
`.focusable`.

| # | Phát hiện (Codex) | Bất biến sau khi sửa | Test |
|---|---|---|---|
| 1 (nên sửa) | `modal.focusable(true)`: modal tự nhận focus thay cho widget đích, hoặc thắng `initial_focus` trùng khóa modal | Modal không bao giờ là ứng viên focus (gốc: `is_focusable`; phòng thủ thứ hai: `initial_focus_target` tìm từ `root + 1`) | `a_modal_element_is_never_focusable_even_when_asked` (`components.rs`), `initial_focus_target_never_picks_the_modal_node_itself` (`dispatch.rs`), `a_focusable_modal_element_never_takes_the_initial_focus_from_its_content`, `a_focusable_modal_element_loses_to_initial_focus_and_stays_out_of_the_tab_order`, `a_focusable_modal_element_without_focusable_content_leaves_nobody_focused` (`tests/modal.rs`) |

Các chỗ khác dùng `nodes[root..end]` cho modal: chỉ `initial_focus_target`; `settle_overlays`/`modal_layers`/`focus_scope_root`
dùng nút modal làm gốc phạm vi (cần giữ gốc), còn thứ tự focus lọc theo cờ `focusable` đã tắt cho modal.

## Review overlay-r6: phát hiện → quy tắc → test

Cả ba phát hiện đã được kiểm trên mã trước khi sửa và đều đúng (#2 đúng ở chỗ chính sách chưa được nêu và chưa có test; hành
vi thực tế đã là "vẫn chặn nền", xem dưới). Một định nghĩa duy nhất của vùng với tới được: `layouts::reachable_rect(rect,
clip, viewport)` = `rect` giao `clip` giao `viewport` (rect của gốc). Hit-test (`InputNode::contains`, `InputIndex::hit_region`),
cờ `empty` của chỉ mục input (thứ tự focus, `interactive_ids`) và `audit_targets` (qua `LayoutTree::reachable_rect`; **lịch sử: các hàm này đã bị xoá ở r8, mục r8 bên dưới**) đều gọi
đúng hàm này; `LayoutNode::visible_rect` (chỉ `rect` giao `clip`) bị bỏ.

**Chính sách modal vô hình (chọn MỘT):** modal không có vùng với tới được **vẫn là phạm vi input** (vẫn chặn nền), không bị
loại khỏi `modal_layers`. Lý do: an toàn. Loại nó thì nền nhận Tab, nhấp và phím trong lúc app tin rằng một modal đang chặn
nó, mà người dùng không thấy modal để đóng. Vì mọi widget trong modal đó có vùng rỗng, không ai nhận focus (focus rơi về không
ai), hit-test không trúng gì, còn Esc vẫn phát `on_dismiss` của modal (`top_modal`, không cần focus) nên người dùng thoát
được. Hành vi này đã đúng trước r6; r6 ghi lại thành chính sách và thêm test.

| # | Phát hiện (Codex) | Bất biến sau khi sửa | Test |
|---|---|---|---|
| 1 (nên sửa) | Hit-test cắt theo cửa sổ nhưng `audit_targets` dùng `visible_rect` (không cắt theo cửa sổ): nút 40 x 40 chỉ còn 4 x 40 trong cửa sổ vẫn được đo 40 x 40 | Cùng một hàm `reachable_rect` cho hit-test, `empty`, `hit_region` và audit; audit đo theo cửa sổ là rect của nút đầu tiên của layout | `the_target_is_measured_through_the_window_edge` (`testing/targets.rs`) |
| 2 (nên sửa) | `modal_layers` không xét vùng rỗng: modal ngoài cửa sổ vẫn là phạm vi focus/hit-test | Chính sách trên: vẫn chặn nền; không focus; Esc đóng; đóng thì focus về nền | `a_modal_clipped_out_of_the_window_still_blocks_the_base_and_esc_closes_it` (`tests/modal.rs`) |
| 3 (nhỏ) | Rustdoc `widgets::modal` ghi "chưa có bẫy cuộn bánh xe cho phần bên dưới (U7)" nhưng U7 đã chặn `ScrollView` nền | Rustdoc phân biệt "`ScrollView`/thanh tab nền không nhận con lăn" với "con lăn không ai nhận vẫn tới app" | (tài liệu; `a_modal_over_a_scrollable_background_takes_keys_wheel_and_bar_away_from_it`) |

## Review overlay-r7: phát hiện → quy tắc → test

Phát hiện đã được kiểm trên mã trước khi sửa và đúng: `kind_layout` của `Modal` kế thừa `clips: false`, chỉ mục input
tính vùng của từng nút độc lập (`reachable_rect` của chính nút, giao cửa sổ) rồi `focusable = is_focusable() && !empty`.
`Element::modal(..)` trả `Element` nên gọi được `.width(Length::Fixed(0.0))`; nội dung `Fixed` lớn hơn vùng phủ bám mép
trái/trên và tràn vào cửa sổ, nên vẫn focus được và bấm được dù rect của modal rỗng. Rustdoc của `widgets::modal` và
`modal_layers` khẳng định ngược lại.

**Quy tắc (đơn giản):** modal **không có vùng với tới được** (rect rỗng sau layout, rộng hoặc cao 0; hay nằm ngoài cửa sổ,
bị clip hết, tức đúng cờ `empty` của nút `modal`) thì `InputIndex::build` cắt **mọi hậu duệ** của nó theo vùng rỗng đó
(clip của chỉ mục input là một rect cỡ 0): không focus được, không trúng hit-test, không có trong `interactive_ids`, không
vào `audit_targets` qua `interactive_ids`. Modal vẫn là phạm vi input và vẫn chặn nền (chính sách r6), Esc vẫn đóng nó.
Cờ `empty` nay tính bằng `reachable_rect(rect, clip của chỉ mục, None)`, cùng biểu thức với hit-test và `hit_region`
(trước đó tính riêng bằng `LayoutNode::reachable_rect(viewport)`, cho cùng cỡ khi không có cắt). Layout và vẽ **không** đổi:
nội dung tràn vẫn được vẽ (ghi ở rustdoc; app không nên ép modal về cỡ 0 để ẩn nó). Gộp thêm trường hợp "ngoài cửa sổ" vào
cùng quy tắc để câu "mọi widget trong nó có vùng rỗng" của r6 đúng cả khi nội dung tràn ngược vào cửa sổ.

| # | Phát hiện (Codex) | Bất biến sau khi sửa | Test |
|---|---|---|---|
| 1 (nên sửa) | Modal có rect rỗng nhưng nội dung `Fixed` tràn vào cửa sổ vẫn focus được, trái với tài liệu | Hậu duệ của modal không có vùng với tới được có vùng rỗng (`voids` ở `InputIndex::build`); tài liệu ở `widgets::modal`, `modal_layers`, mục "Widget có vùng rỗng" của `dispatch` và `kind_layout` nói đúng điều đó | `a_zero_width_modal_cuts_its_overflowing_content`, `a_zero_height_modal_cuts_its_overflowing_content` (`tests/modal.rs`; tiền đề: nút `ok` nằm trọn trong cửa sổ, ngoài rect của modal) |

Đột biến (home1, bản sao): bỏ cắt hậu duệ (`voids` không bao giờ áp): hai test trên đỏ (61/63 của `tests/modal.rs` qua).

## Review overlay-r8: phát hiện → quy tắc → test

Phát hiện #1 đã được kiểm trên mã trước khi sửa và đúng: `audit_targets` đo `LayoutTree::reachable_rect(id)` (hộp layout
giao clip của layout giao rect của gốc), còn hit-test đọc clip của chỉ mục input, có thêm phép cắt `voids` của overlay-r7.
Truyền thẳng id của nút `ok` tràn ra ngoài modal rộng 0 (nút 160 x 40 trọn trong cửa sổ) thì audit đo 160 x 40, đạt, dù
hit-test không bao giờ nhận nút đó. Đây là **lần thứ hai** cùng một họ lỗi (r6: `visible_rect` không cắt theo cửa sổ), nên
sửa gốc chứ không vá thêm một phép cắt vào layout.

**Quy tắc (một định nghĩa, một nguồn):** vùng hit-test của một widget có **đúng một** định nghĩa, `dispatch::hit_rect(rect,
clip của chỉ mục)`, và **một** điểm truy cập từ ngoài chỉ mục, `InputIndex::effective_hit_rect(id)` (qua
`InputNode::effective_hit_rect`). Mọi phép cắt (tổ tiên, cửa sổ, modal không có vùng với tới được) được gộp vào clip của chỉ
mục ở `InputIndex::build`; không nơi nào khác tự tính vùng bấm từ layout. Người gọi: hit-test (`InputNode::contains`), cờ
`empty` (thứ tự focus, `interactive_ids`), góc của vùng rỗng `voids`, `UiApp::effective_hit_rect` → `Harness::click` và
`audit_targets`. `layouts::reachable_rect`, `LayoutNode::reachable_rect` và `LayoutTree::reachable_rect` bị **xoá** (sau
khi chuyển, không còn ai gọi; `grep reachable_rect|visible_rect|hit_region` trên `crates/` chỉ còn tên test của thanh tab
`hit_regions_never_overlap_…`, không liên quan). `audit_targets` nhận `&UiApp` (mục "Quyết định" số 8) và báo thêm
`TargetIssue::region`.

| # | Phát hiện (Codex) | Bất biến sau khi sửa | Test |
|---|---|---|---|
| 1 (nên sửa) | `audit_targets` đo vùng của layout, thiếu phép cắt hậu duệ của modal không có vùng với tới được: id truyền thẳng vào audit được báo đủ lớn dù hit-test không nhận | Audit đọc `InputIndex::effective_hit_rect`, cùng hàm với hit-test; vùng audit của **mọi** nút bằng vùng hit-test dùng | (a) `a_zero_width_modal_cuts_its_overflowing_content`, `a_zero_height_modal_cuts_its_overflowing_content` (`tests/modal.rs`: truyền thẳng id `ok`, phải bị báo với vùng rỗng); (b) `the_audited_region_of_every_node_is_the_region_the_hit_test_uses` (`tests/hit_audit_model.rs`, mô hình tham chiếu ngẫu nhiên, dưới đây); `audit_targets_measures_the_target_through_the_window_edge` (`tests/dispatch.rs`, chuyển từ test đơn vị r6 vì audit không còn đọc `LayoutTree` dựng tay) |
| 2 (nhỏ) | Merge commit `2a4fdcd` còn mục `# Conflicts:` trong body | Không viết lại lịch sử đã đẩy (PM merge bằng merge commit); commit mới không có mục như thế | (quy trình) |

**Mô hình tham chiếu (b):** 1.000 cây ngẫu nhiên (splitmix64 tự viết, hạt cố định) gồm `Stack`, `Column`, `Row`, `Panel`,
`ScrollView` (cắt con), modal (rộng hoặc cao 0 với nội dung tràn, hay bị padding đẩy ra ngoài cửa sổ; có khi lồng trong
`Stack` con), kích thước 0, kích thước tràn cửa sổ và padding đẩy widget ra ngoài. Với mỗi cây, `audit_targets(app, mọi id,
∞)` cho vùng của **mọi** nút; từ các vùng đó mô hình dự đoán đích con trỏ tại mỗi điểm lấy mẫu theo quy tắc hit-test đã
công bố (nút sau cùng trong phạm vi modal trên cùng có vùng chứa điểm, leo lên tới nút bấm hay modal, con trực tiếp của
modal chặn), rồi so với đích thật (`Harness::hover`, `UiRuntime::hovered`). Thêm một khẳng định trực tiếp: đích thật luôn
nằm trong vùng audit của chính nó. Điểm lấy mẫu: ngẫu nhiên (kể cả ngoài cửa sổ), giữa hộp layout và giữa vùng audit của
mỗi nút, sát hai bên mỗi mép vùng audit; lệch lưới nguyên 0,25 dp; điểm trên dải thanh cuộn bị bỏ. Test tự kiểm độ phủ
(điểm trúng nút, trúng modal, không trúng gì, điểm trong hộp layout mà ngoài vùng audit, nút của modal rỗng có hộp lộ
trong cửa sổ, nút có vùng rỗng) để không qua vì cây toàn rỗng.

**Đột biến (c)** (home1, bản sao; mỗi lần một thay đổi, test giữ nguyên): `audit_targets` quay về vùng của layout (`rect ∩
clip ∩ rect của gốc`, đúng biểu thức của `LayoutTree::reachable_rect` cũ): (a) đỏ cả hai test (`tests/modal.rs`, 61/63 qua),
(b) đỏ ở cây 6 (điểm `(123,25; 23,25)` trong vùng audit 20 x 32 của một nút, bằng hộp layout của nó: mô hình dự đoán
trúng nút, hit-test thật không trúng gì).
