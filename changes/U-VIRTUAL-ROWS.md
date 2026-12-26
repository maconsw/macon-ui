# U-VIRTUAL-ROWS: widget trong hàng ảo ở khung chỉ cuộn

Từ khi `TableRow::widget` và `VirtualRow::content` nhận phần tử tuỳ ý, hàng ảo có thể chứa ô nhập, canvas, cả danh sách khác.
`UiApp::relayout` (khung do con lăn, không gọi `view`) ra đời trước đó và còn coi hàng chỉ có chữ. Test ở `tests/virtual_rows.rs`,
mỗi mục đỏ trên mã cũ.

## 1. Ô nhập trong hàng vừa cuộn tới bị trống

State soạn thảo của ô chỉ được tạo ở `dispatch::sync_text_values`, và chỉ `rebuild` gọi nó. Hàng do `relayout` dựng có ô với
`edit = None`: vẽ như ô trống và bỏ mọi phím tới lần `view` kế tiếp.

Nay `relayout` gọi `dispatch::init_text_values` khi khung có dựng hàng. Hàm chỉ đụng tới ô chưa có state, nên chữ IME đang soạn ở hàng
khác còn nguyên. Khung cuộn không dựng hàng nào thì không tốn thêm gì.

## 2. Canvas trong hàng bị cuộn đi không được báo

`CanvasLife::retire` xếp `CaptureLost`, `PointerLeft`, `FocusLost` cho đời vừa kết thúc, và `dispatch::next_transition` tìm bộ nhận của
nó trong chỉ mục của khung trước (`UiApp::retired`). `relayout` ghi đè chỉ mục mà không giữ bản cũ, nên thông báo bị bỏ.

Nay `relayout` giữ chỉ mục cũ như `rebuild` khi khung có dựng hàng. Khung không dựng hàng thì không đời nào kết thúc, và `retired` để
nguyên.

Một khung có thể vừa `rebuild` vừa `relayout` (`reveal_caret`: ô vừa gõ nằm ngoài vùng nhìn), và mỗi lần có thể kết thúc đời của canvas
khác nhau trước khi `settle` giao thông báo. Nên `retired` là danh sách: `rebuild` thay nó, `relayout` thêm vào, `settle` xoá khi hết
thông báo chờ. Test: `a_canvas_removed_in_a_frame_that_also_scrolls_to_the_caret_hears_that_the_pointer_left`.

## 3. Danh sách ảo lồng luôn trống mà không ai biết

`fill` không đi vào các hàng nó dựng, nên danh sách ảo hay bảng nằm trong hàng của danh sách ảo khác không có hàng. Đây là hành vi có chủ
ý, tài liệu bảng có ghi, còn `VirtualRow::content` lại nói nhận mọi phần tử.

- Tài liệu của `VirtualRow::content` và `widgets::virtual_list` nêu giới hạn.
- API cộng thêm: `VirtualListError::Nested { id }` (enum đã `#[non_exhaustive]`). Mọi khung có dựng hay layout lại mà cây có danh sách
  lồng **có hàng** đều ghi lỗi này vào `UiApp::last_error`; khung vẫn chốt và vẽ. Không dùng `debug_assert!`: bản debug sẽ sập ở app
  đang chạy được, và chỉ sập khi cuộn tới đúng hàng đó.

Chưa làm: cho phép lồng.

## 4. Cuộn sang hàng mới chép cả cây (ui#169)

`relayout` và vòng dựng thêm hàng của `build_frame` chép toàn bộ cây phần tử của app (mọi chuỗi, mọi thông điệp) chỉ để thay con của
danh sách; danh sách đo chiều cao có thể chép nhiều lần trong một khung.

Nay `virtual_list::fill` thay hàng ngay trên cây đang giữ và trả các hàng cũ (`runtime::OldRows`):

- **Áp**: chỉ các danh sách được thay hàng và hàng của chúng, xem mục 5. Dãy khoá con của danh sách được so với hàng cũ, để danh sách
  vẫn nhận bit `STRUCTURE` (oracle `invalidation_model` bắt được bản nháp thiếu bước này).
- **Lỗi** (khoá trùng, `key_of` lệch): hàng cũ được trả lại trước khi báo lỗi, nên cây còn đúng cây của lần áp trước (E1, E2, E3 giữ
  nguyên).
- Test: `building_rows_by_scrolling_does_not_copy_the_rest_of_the_tree` đếm số lần thông điệp ngoài danh sách bị chép, ở danh sách
  chiều cao cố định và danh sách đo chiều cao; trên mã cũ thừa đúng một bản mỗi lần dựng hàng.

## 5. Cuộn sang hàng mới áp lại cả cây (ui#169)

Sau mục 4, mỗi lần dựng hàng vẫn gán lại id và áp (tra bảng băm, so, ghi bit) cho mọi nút của cửa sổ, dù chỉ hàng của danh sách đổi.

- **Id**: `ResolvedIds::refill` chỉ gán id cho hàng mới và thay đúng đoạn đó trong dãy id đang giữ; trả đoạn của từng danh sách
  (`RowSpan`). Khoá trùng thì trả cùng lỗi với phân giải cả cây và không đổi gì.
- **Áp**: `UiRuntime::apply_rows` làm ba lượt của `apply` trên các đoạn đó. Nút đứng sau hàng chỉ được ghi lại vị trí, khi số hàng đổi.
  `apply` và `apply_rows` dùng chung `find_live`, `remove_unseen`, `place`, `classify_kept`, `end_lives`.
- **Bộ đếm**: `UiFrameStats::nodes_reconciled` và `nodes_classified` của khung cuộn không còn tính nút ngoài danh sách.
- Test: `building_rows_by_scrolling_applies_only_the_list_and_its_rows` (đỏ trên mã cũ) đòi bộ đếm của khung cuộn như nhau với 1 và 500 nút
  ngoài danh sách; `applying_only_the_replaced_rows_equals_applying_the_whole_tree` so ngẫu nhiên `apply_rows` với `apply` cả cây trên
  bản sao: báo cáo, state, đời, thứ tự, vị trí và bit của mọi nút.

Còn lại: khung cuộn vẫn phân giải id của cả cây một lần lúc đầu, duyệt cây để tìm danh sách, layout và dựng chỉ mục input cho cả cây, nên
chi phí vẫn tăng theo cỡ cửa sổ. Chưa đo thời gian; bench cuộn với nhiều nút ngoài danh sách chưa có.
