# U-SCROLL-KEYS: bàn phím trong `ScrollView` (ui#86)

## ui#86: focus tới widget đã cuộn khuất

Trước đây "có vùng thấy được rỗng" quyết định chung cho con trỏ và bàn phím (U6 r1 #4, giữ ở U7). Nay tách đôi:

| Widget không có vùng thấy được vì | Con trỏ | Thứ tự focus | Đang focus thì |
|---|---|---|---|
| đã cuộn khỏi vùng nhìn, cuộn thì hiện ra | không | **có**, được cuộn vào | **giữ** focus, phím, chữ, phiên IME |
| cỡ 0, ngoài cửa sổ, lệch ngang, ô chia cắt, modal không có vùng | không | không | mất focus (như cũ) |

- **Một phép tính**: `scroll::can_reveal` thử đúng các bước của `scroll::apply_request` (chung `revealing_offset`), nên widget vào vòng
  Tab khi và chỉ khi focus nó làm nó hiện ra. `LayoutNode::clips` (nội bộ) cho biết tổ tiên nào cắt.
- Tab khi widget đang focus là widget duy nhất và đang khuất: focus không đổi nhưng vẫn cuộn nó về.
- Modal không có `initial_focus`: chọn widget đang thấy được trước, để modal có nội dung dài không mở ra ở cuối.
- Modal nằm trong `ScrollView` và đang khuất: nội dung của nó vẫn tới được bằng bàn phím (test cây ngẫu nhiên tìm ra).
- Con trỏ của ô nhập đang khuất không nhấp nháy: không hẹn giờ, không xin khung.
- Không có API công khai mới. Pointer capture vẫn mất khi chủ của nó bị cuộn khuất.

Quyết định cần người duyệt xem: Enter/Space vẫn kích hoạt nút đang focus mà đã cuộn khuất, và không cuộn nó về.

Test: `tests/scroll.rs` (mục ui#86), `tests/dispatch.rs`, `tests/text_input.rs`, `tests/modal_scroll.rs`, `tests/scroll_intent_model.rs`
(thứ tự focus của mô hình không còn phụ thuộc độ lệch), và `tests/hit_audit_model.rs`: trên 1.000 cây ngẫu nhiên, vòng Tab gồm đúng các
nút mà `UiCx::scroll_into_view` thật sự làm hiện ra. Chỉ sự kiện giả lập; chưa thử IME thật hay cửa sổ thật.

## ui#95: focus lại và gõ phím cũng cuộn về

| Việc | Trước | Nay |
|---|---|---|
| `UiCx::focus`, `focus_next`, `focus_prev` tới widget **đang** giữ focus mà đã khuất | không cuộn | cuộn nó về, như Tab |
| gõ chữ, soạn IME, dời con trỏ, cắt, dán trong ô nhập đang khuất | không cuộn | cuộn ô về |
| `ScrollView` thò ra ngoài cửa sổ (hay bị ô chia cắt bớt) | căn theo cả `ScrollView`; widget rơi ra ngoài cửa sổ thì không focus được | căn theo phần thấy được |

- "Khuất" là không còn vùng thấy được ở khung hiện tại (`FocusIndex::is_hidden`), một định nghĩa cho Tab, `UiCx` và gõ phím. Focus
  lại widget còn thấy được không đổi gì, nên `scroll_into_view` app gọi trước đó vẫn chạy.
- Phím không đổi gì trong ô (End khi đã ở cuối, chép) không cuộn. Con lăn sau lần gõ vẫn thắng (bộ phân xử không đổi).

Giới hạn:

- Ô nhập còn thấy một phần thì gõ không cuộn nó. `TextArea` cao hơn vùng nhìn: cuộn về căn đỉnh ô, không theo dòng con trỏ.
- Cuối nội dung của một `ScrollView` thò ra ngoài cửa sổ vẫn nằm ngoài cửa sổ khi đã cuộn hết: widget ở đó không focus được.
- Chỉ `ScrollView` ngoài cùng tính theo phần thấy được; `ScrollView` lồng bên trong căn theo cả hộp của nó rồi vùng ngoài cuộn tiếp.
- Chỉ sự kiện giả lập; chưa thử trên cửa sổ thật.

Test: `tests/scroll.rs` (mục ui#95), `tests/text_input.rs`, `tests/scroll_intent_model.rs`.
