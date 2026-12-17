# U-R2: gọi `classify` trong dựng lại, bit invalidation cho từng nút

Theo ADR 0017 của macon-engine (bản `main`): QĐ-2 (phân loại thuộc tính → bit), QĐ-5 (A) (diff sau `view`, không đổi `Ui`),
bảng WP mục 7.2 (U-R2). Dựng trên U-R1 (arena `NodeId`) và U-R2a (`invalidation.rs`). Engine rev **không đổi**. Không đổi
`Cargo.toml`, `Cargo.lock`, `deny.toml`, `rust-toolchain.toml`, `.github`.

**Không đổi hành vi ngoài**: bit được sinh, lưu và đếm, nhưng **chưa pha nào dùng bit để bỏ việc**. Như trước U-R2, mỗi
`RedrawRequested` vẽ cả cây; layout cả cây chạy khi dựng lại `view` hoặc khi có yêu cầu layout lại (cuộn) (U-R3 mới có cờ
bẩn và lan truyền). Không file test hay golden có sẵn nào bị sửa.

## Phạm vi

1. **Khung bit.** Mỗi `RedrawRequested` mở một khung bit mới (`UiRuntime::begin_frame_bits`, O(1): nút lưu số khung của bit
   của nó, khác khung hiện tại thì bit coi như rỗng). Bit của một nút trong khung là hợp của:
   - **lúc dựng lại**, ở bước áp `reconcile` (`UiRuntime::apply`): nút **giữ đời** nhận `classify(phần tử cũ, phần tử mới)`;
     nút **mới** hay bị **đặt lại** nhận `FRESH = STRUCTURE | LAYOUT | PAINT` (quy tắc 5: coi như thêm, và nút mới mang
     `LAYOUT | PAINT`); `STRUCTURE` trên cha khi dãy khoá con đổi là của `classify` (U-R2a). Đời kết thúc (gỡ, hoặc đời cũ
     của nút bị đặt lại) được **ghi lại** theo `NodeId` (`retired_nodes`, trong khung) và đếm (`nodes_removed`);
   - **ngay trước khi vẽ** (`UiRuntime::seal_frame_bits`, gọi từ `UiApp::seal_invalidation`), so với **lần vẽ thành công
     gần nhất** (mốc "đã vẽ"): `WidgetState` (`classify_state`; nút giữ bản chụp `painted`); thay đổi môi trường cho
     **mọi** nút: theme của cây đã dựng, viewport/`scale_factor`/thế hệ chữ của **layout đã áp** (`classify_env`), tỉ lệ
     hay thế hệ chữ chỉ painter đọc (`PAINT`; xem "Trường mốc"); focus của **cửa sổ**
     đổi thì nút đang focus nhận `PAINT` (vòng focus chỉ vẽ khi cửa sổ có focus; ADR giao việc này cho U-R3, làm ở đây vì
     rẻ và oracle cần), và **mọi canvas** cũng vậy (painter nhận `CanvasPaint::window_focused`, trường đó nằm trong khoá
     đệm; Codex u-r2-r3 #1); khung chữ của ô nhập mà **chính lần vẽ này** dùng khác khung đã vẽ ở độ lệch cuộn ngang hay pha
     nhấp nháy của con trỏ (`TextFrame::differs_outside_state`) thì ô nhận `PAINT`; ô nhiều dòng (`TextArea`, merge từ
     `main`, PR #39) theo cùng quy tắc với **khung vùng** của nó (`AreaFrame::differs_outside_state`: độ lệch cuộn ngang
     **và dọc** mà khung chọn, pha nhấp nháy). Không có mốc (khung đầu, lần vẽ trước **lỗi**, hoặc khung trước vẽ trên
     **layout cũ**) thì mọi nút nhận `FRESH`.
   - **mốc "đã vẽ" chỉ chốt sau khi vẽ thành công trên layout hiện hành** (`UiRuntime::commit_painted`, sau
     `commit_text_frames`): state của các nút đã đổi (ghi vào bộ đệm `unpainted` lúc chốt bit, và lúc `commit_text_frames`
     ghi state đã vẽ qua `set_text_scroll_x`, `set_text_scroll_y`, `set_area_caret`) thành mốc, môi trường của khung thành
     mốc môi trường. Mỗi nút tối đa một mục (cờ `Node::queued`), dù state được ghi trước hay sau khi chốt bit. Vẽ lỗi, hay
     vẽ khi lần dựng khung lỗi (`layout_stale`, bất biến ở "Trường mốc"): không chốt gì, mốc môi trường bỏ
     (`discard_painted`).
2. **Phần tử cũ của một nút.** `UiApp` giữ cây đã dựng lần trước (`tree`); nút giữ `pos`, vị trí của nó trong cây đã áp lần
   trước. Bước áp duyệt cây cũ và cây mới theo thứ tự duyệt trước (`runtime::Preorder`, **cùng thứ tự** với `walk`, không
   gán id), **song song** với lượt (3) của nó, và lấy phần tử cũ ở `pos`: nút không dời chỗ (`pos == i`) lấy thẳng phần tử
   cũ đang ở vị trí `i`; lần đầu gặp nút dời chỗ thì thu danh sách phần tử của cả cây cũ một lần (`OldElements`, tối ưu
   2026-12-15; trước đó mỗi lần dựng lại thu hai danh sách). Không có cây cũ (`reconcile` công khai), cây cũ khác số nút
   với lần áp trước, hay phần tử ở `pos` khác loại: nút nhận `FRESH` (siêu tập an toàn) và không được tính là đã phân loại.
   Số nút của cây cũ chỉ biết khi đi hết nó, nên trường hợp khác số nút được sửa **sau** vòng lặp: mọi nút hợp thêm `FRESH`
   và bộ đếm phân loại về 0; vì `classify` chỉ trả bit trong `FRESH` (`debug_assert`), kết quả giống hệt việc không phân
   loại (`an_old_tree_of_another_size_gives_fresh_bits`, `a_moved_node_is_classified_against_its_own_old_element`).
3. **Bộ đếm** (`UiFrameStats`, `#[non_exhaustive]`, thêm không phá): `nodes_classified` (nút giữ đời đã so),
   `nodes_removed` (đời kết thúc), `bit_counts: InvalidationCounts` (kiểu công khai mới ở `macon_ui::invalidation`,
   `#[non_exhaustive]`: `paint`, `composite`, `layout`, `structure` = số nút mang từng bit, chốt ngay trước khi vẽ).
   Tất định (số đếm, không phải thời gian).
4. `classify`, `classify_state`, `classify_env`/`EnvChange` hết `#[allow(dead_code)]` (đã có người gọi).
5. Hạ tầng test: `paint::paint_traced` (`cfg(test)`) ghi **chủ** của từng lệnh vẽ. Để có nó, thân `paint_frames` tách thành
   `paint_into` (nhận và trả `Painter`); `Painter` có trường `owner`/`trace` chỉ khi `cfg(test)`, `set_owner` ngoài test là
   hàm rỗng. Danh sách vẽ không đổi (golden và mọi test vẽ có sẵn xanh; fuzz assert vết vẽ bằng đúng danh sách gửi host).

## Quyết định và điểm lệch (cần PM xem)

- **Bit của state lấy bằng so bản chụp**, không phải setter đánh dấu (H5 là của U-R3): bắt được mọi đường đổi state, kể cả
  `state_mut` công khai và đổi giữa hai khung không dựng lại `view` (hover, nhấn, cuộn). Từ tối ưu 2026-12-15, phép so chỉ
  chạy trên nút có cờ `Node::touched`: cờ bật ở **mọi** đường mượn state để ghi (`node_mut`, nên cả `state_mut`, và các
  setter `set_text_scroll_x`, `set_text_scroll_y`, `set_area_caret`, `set_hover_part`), tắt khi mốc được chép hoặc khi so
  thấy bằng mốc. Nút không có cờ thì state bằng mốc (`debug_assert` trong `seal_frame_bits` kiểm điều đó ở mọi nút trong
  bản debug, nên oracle, fuzz và mọi test đều chạy với phép kiểm này). Cờ là bảo thủ (mượn mà không đổi vẫn so), nên vẫn
  là so bản chụp, không phải setter tự khai bit; `clone_from` chỉ khi khác. U-R3 có thể thay bằng setter.
- **Nút mới = `STRUCTURE | LAYOUT | PAINT`** (WP ghi "node mới ⇒ STRUCTURE"; ADR quy tắc 5 ghi nút mới mang `LAYOUT |
  PAINT`): lấy hợp, là siêu tập của cả hai.
- **`reconcile` công khai** (không có cây cũ) mở khung bit mới và cho nút giữ đời `FRESH`. Đường dựng lại cũ trong test
  (`rebuild_by_clone`) dùng `reconcile_from` (`cfg(test)`) với cây cũ, nên bộ đếm của nó bằng đường mới (oracle U-R1 so cả
  `frame_stats`).
- **Chưa có lần vẽ thành công làm mốc** (khung đầu, hoặc sau một lần vẽ lỗi): mọi nút `FRESH`. Khung đầu không đổi (mọi
  nút đã là đời mới). Sau vẽ lỗi, màn hình là danh sách rỗng, nên coi như chưa vẽ gì (Codex u-r2-r1 #1); phần cây và state
  của khung lỗi không phải mốc.
- **Khung vẽ trên layout cũ không chốt mốc** (Codex u-r2-r4 #1): sau một lần dựng khung lỗi, mọi khung tới khung đầu tiên
  vừa áp được layout vừa vẽ thành công mang `FRESH` (dư bit có chủ ý; bit chưa dùng để bỏ việc). Xem bất biến ở "Trường
  mốc".

## Nguồn vẽ: lúc ghi, lúc đọc (Codex u-r2-r1 #2)

Một `RedrawRequested` (`UiApp::redraw`) theo thứ tự: mở khung bit → dựng lại (`rebuild`) hoặc layout lại (`relayout`) →
`commit_hover` → `measure_list_rows` (số đo chữ của hàng danh sách, merge từ `main`, U-LIST-MEASURE) →
`compute_text_frames` (khung chữ **chờ**, pha nhấp nháy) → **chốt bit** (`seal_invalidation`) → `paint` →
`commit_text_frames` → **chốt mốc "đã vẽ"** (chỉ khi vẽ thành công) → `frame_committed`, `draw`, `settle`. Mọi thay đổi ghi
**sau** khi chốt mốc (trong `settle`, hay ở sự kiện trước khung kế) chưa được vẽ, nên thuộc khung kế: chúng được so với mốc
ở lần chốt bit sau (đúng).

| Nguồn (đầu vào của `paint`) | Ghi lúc | Đọc (sinh bit) lúc | Ghi chú |
|---|---|---|---|
| Cây phần tử (`Element`) | `rebuild`, trước chốt bit | bước áp `reconcile` (`classify`), trước chốt bit | mốc là cây của lần dựng trước; sau vẽ lỗi khung kế `FRESH` nên mốc này không cần chốt lại |
| `scroll_offset` | sự kiện (cuộn, phím), bộ phân xử cuộn trong `build_frame` (trước chốt bit) | chốt bit | |
| `hovered`, `hover_part` | sự kiện, `commit_hover` (trước chốt bit); `settle` (sau mốc: khung kế) | chốt bit | |
| `pressed`, `focused` | sự kiện, focus chờ áp trong `rebuild` (trước chốt bit); `settle` (khung kế) | chốt bit | |
| `edit` | sự kiện, `sync_text_values` trong `rebuild` (trước chốt bit) | chốt bit | |
| `active_item` | sự kiện (`press`, `list_navigate`), `settle_active` trong `build_frame` (trước chốt bit) | chốt bit | |
| `text_scroll_x` | **sau** `paint` (`commit_text_frames`, đúng độ lệch lần vẽ đã dùng; ô một dòng và ô nhiều dòng) | độ lệch **hiệu lực** là `TextFrame::scroll` / `AreaFrame::scroll` của khung chờ, so với khung đã vẽ lúc chốt bit | đã sửa: trước đây so state (cũ một khung) nên bit muộn một khung; giờ lần ghi sau vẽ vào thẳng mốc (`unpainted`) |
| `text_scroll_y` (`TextArea`) | sự kiện con lăn trên ô (trước chốt bit, `dispatch`); **sau** `paint` (`commit_text_frames`: độ lệch dọc mà khung vùng đã vẽ, sau khi đưa con trỏ vào tầm nhìn và kẹp theo nội dung) | lần ghi của sự kiện: chốt bit (`classify_state`, `PAINT`); độ lệch hiệu lực của khung: so khung vùng chờ với khung đã vẽ (`AreaFrame::differs_outside_state`) | u-r2-ta: setter ghi nút vào `unpainted` (như `text_scroll_x`); trước đó lần ghi sau vẽ thành "thay đổi mới" ở khung kế (bit muộn/thừa: ca "ô cao hơn" của `area_frame_sources…`, N01) |
| `area_caret` (`TextArea`: cột mong muốn, phía chỗ ngắt mềm, khoá con trỏ đã đưa vào tầm nhìn) | sự kiện của ô (`text_area::respond`, trước chốt bit); **sau** `paint` (`commit_text_frames`: khoá mà khung vừa đưa vào tầm nhìn) | lần ghi của sự kiện: chốt bit (`PAINT`); khoá ghi sau vẽ không được vẽ (chỉ quyết khung kế có đưa con trỏ vào tầm nhìn nữa không) | u-r2-ta: setter ghi nút vào `unpainted`. Mọi đường hiện có ghi khoá sau vẽ chỉ khi state của ô đã đổi lúc chốt bit (chữ, con trỏ, focus), nên ở mức `UiApp` lần ghi mục này chưa quan sát được; hợp đồng được kiểm ở mức runtime (`state_written_after_the_seal…`, N04) |
| Khung vùng của `TextArea` (`AreaFrame`: độ lệch ngang/dọc khung chọn, `caret_visible`) | `compute_text_frames` (trước chốt bit, cùng khung chữ) | so khung vùng chờ với khung vùng đã vẽ lúc chốt bit; ô có khung ở một bên mà không ở bên kia: `PAINT` | u-r2-ta: trước đây `seal_invalidation` chỉ nhận khung chữ, khung vùng không sinh bit (nhịp nháy và độ lệch kẹp của ô nhiều dòng không có `PAINT`, N02) |
| Pha nhấp nháy con trỏ (`caret_visible`) | hẹn giờ nhấp nháy (sự kiện `Timer`), đồng bộ trong `compute_text_frames` (trước chốt bit) | so khung chờ với khung đã vẽ lúc chốt bit (khung chữ và khung vùng) | đã sửa: trước đây **không có bit** (ghi ở "Chưa kiểm") |
| Theme, viewport, `scale_factor`, thế hệ chữ, focus cửa sổ | `rebuild` (theme), sự kiện `Resized`/`FocusChanged`, `observe_text_generation` (đầu `handle`) | chốt bit, so với môi trường của lần vẽ thành công | mốc là đầu vào mà lần vẽ **đã đọc**, lấy từ trạng thái đã chốt (layout đã áp), không từ `Resized` chưa được chấp nhận: bảng "Trường mốc" (Codex u-r2-r2 #1) |
| Lệnh của canvas | painter, theo khoá đệm (`paint_key` của phần tử, `rect`, state, môi trường) | qua các nguồn trên | dữ liệu chia sẻ đổi mà `paint_key` giữ nguyên là lỗi của app (U-CANVAS) |
| Số đo chữ của hàng danh sách (`RowTexts`, merge từ `main`, U-LIST-MEASURE) | `measure_list_rows` (trước chốt bit), đo bằng host, khoá theo chuỗi, thế hệ chữ và tỉ lệ | qua các nguồn khác: chữ của hàng là thuộc tính phần tử (`classify`), thế hệ chữ và tỉ lệ là môi trường (`PAINT` mọi nút), vị trí hàng là hình học | không có bit riêng: cùng chuỗi, thế hệ chữ và tỉ lệ thì số đo của host coi là tất định (đo lại sau khi bộ nhớ đệm bị dọn cho cùng số) |
| Hình học (layout) | `rebuild`/`relayout` | không có bit riêng theo nút | chưa lan truyền (U-R3), xem "Chưa kiểm" |

Giữa chốt bit và chốt mốc, state chỉ được ghi bởi `commit_text_frames` (`text_scroll_x`, `text_scroll_y`, `area_caret`,
đúng giá trị lần vẽ đó đã dùng), và mọi lần ghi đó đi qua setter ghi mục `unpainted` (`UiRuntime::queue_painted`, một mục
mỗi nút), nên chúng thành mốc cùng lần vẽ. `paint` chỉ đọc; `TabFrames`, khung chữ và khung vùng không phải state.

## Trường mốc: nguồn, lúc chốt, đường lỗi (Codex u-r2-r2 #1)

Vòng 1 và 2 của Codex cùng một lớp lỗi: giá trị mốc lấy từ nguồn **chưa chốt**. Quy tắc từ vòng này: mỗi trường mốc là
**đúng giá trị mà lần vẽ đã đọc**, lấy từ trạng thái đã chốt (layout đã áp, cây đã dựng), không từ `self.size` hay đầu
vào mà lần dựng khung vừa từ chối. Trước khi sửa, `seal_invalidation` lấy `size: self.size`: một `Resized` có viewport
hỏng (lần dựng lỗi ở `check_layout_input`, khung vẽ cây dự phòng trên layout cũ) cho `LAYOUT` ×N ở khung đó **và** ở
khung trở về kích thước cũ (cả hai khung vẽ đúng danh sách cũ); `view` hỏng cùng `Resized` hợp lệ rồi layout lại do cuộn
thì `LAYOUT` toàn cây rơi vào khung **không** đổi hình học và thiếu ở khung đổi; font đổi khi `view` hỏng thì khung đo
lại chữ không có bit môi trường nào. Sau khi sửa, `PaintedEnv` tách đầu vào của layout đã áp (`LaidOutEnv`, ghi cùng
`UiApp::layout` từ `CheckedLayoutInput`) khỏi đầu vào chỉ painter đọc.

Mọi trường chốt cùng một lúc: `painted_env = Some(env)` (và `commit_painted`) **chỉ** sau khi `paint_tree` thành công
**và** layout hiện hành (`layout_stale` tắt); ngược lại `painted_env = None`, `discard_painted` (vẽ lỗi: thêm khung chữ
và khung vùng rỗng). Cột "test" là ca của `invalidation_model::baselines_come_from_the_committed_frame_across_build_errors` (A1–G2, mỗi
khung kiểm `last_error`, bit từng nút và `bit_counts`; khung vẽ cây dự phòng mà đầu vào vẽ không đổi còn được kiểm gửi
**đúng** danh sách của khung trước), `a_frame_drawn_from_a_stale_layout_commits_no_baseline` và các test có sẵn.

**Bất biến kết thúc lớp lỗi (Codex u-r2-r4 #1, vòng 5 của lớp "mốc so quanh đường lỗi").** Bốn vòng trước vá từng
trường mốc trên từng đường lỗi; vòng 4 còn một tổ hợp: viewport bị từ chối, cuộn trên cây dự phòng (độ lệch vào state,
`relayout` lỗi ở `check_layout_input`), vẽ dự phòng thành công chốt độ lệch chưa áp làm mốc; trở về đúng viewport ban đầu
thì layout áp độ lệch đó (hình học đổi) trong khi mốc môi trường và mốc state đều bằng giá trị hiện tại: khung đổi hình
học không có `LAYOUT` (đã chạy, đỏ: oracle báo "hình học đổi, không nút nào có LAYOUT/STRUCTURE"). Thay vì xét tổ hợp,
vòng này dùng **một** bất biến:

> Khung mà layout **không** áp được (bất kỳ lỗi nào ở `rebuild`: `resolve`, `check_layout_input`; hay ở `relayout`) vẽ
> cây dự phòng trên layout cũ và **không chốt mốc nào** (`painted_env`, `Node::painted`, mọi trường của bảng dưới). Cờ
> `UiApp::layout_stale` bật khi lần dựng khung lỗi và chỉ tắt ở nơi ghi `laid_out` (layout áp thành công). Khung vẽ khi cờ
> bật bỏ mốc (`painted_env = None`), nên mọi khung sau nó, tới khung đầu tiên vừa áp được layout vừa vẽ thành công, mang
> `STRUCTURE | LAYOUT | PAINT` trên mọi nút.

Khung dự phòng **đầu tiên** vẫn so với mốc của khung đã chốt trước nó (mốc đó đúng là thứ đang trên màn hình), nên bit của
nó không đổi so với trước. Chỉ "không chốt" mà vẫn giữ mốc cũ cho các khung sau thì **sai**: hover bật ở khung dự phòng
thứ nhất rồi tắt ở khung thứ hai làm state bằng lại mốc cũ, khung thứ hai mất `PAINT` dù màn hình đổi; vì vậy mốc bị bỏ,
không chỉ giữ. Giá: các khung dự phòng sau khung đầu và khung phục hồi mang bit đầy đủ (dư bit, cho phép: bit chưa dùng để
bỏ việc; đường lỗi dựng khung hiếm). Bất biến này bao mọi tổ hợp (cuộn, đổi state, đổi tỉ lệ, font, theme, focus cửa sổ
xen giữa viewport bị từ chối và lúc phục hồi), nên các hàng dưới chỉ còn mô tả khung dự phòng đầu và khung phục hồi.

| Trường mốc | Nguồn giá trị (đầu vào nào của `paint`) | Đường lỗi có thể làm lệch → hành vi | Test |
|---|---|---|---|
| `theme` | `UiApp::theme`: theme của cây đã dựng, chỉ gán khi dựng thành công (layout và vẽ cùng đọc) | `view` hỏng hay viewport hỏng: theme mới của app không áp, vẽ dùng theme cũ → khung dự phòng đầu: bit rỗng; khung dựng được sau nó → `FRESH` ×N (bất biến) | E1 (rỗng), E2 (`FRESH`); ca tính tay bước 9 (`LAYOUT \| PAINT` ×N, không qua đường lỗi) |
| `layout.viewport` | viewport của `CheckedLayoutInput` của layout **đã áp** (`rebuild`, `relayout`), không phải `self.size` | `Resized` hỏng: `check_layout_input` lỗi, layout không áp → khung dự phòng: bit rỗng; trở về kích thước cũ → `FRESH` ×13 (bất biến; trước u-r2-r2: `LAYOUT` ×13 ở cả hai khung, đã chạy, đỏ; u-r2-r2..r3: rỗng, thiếu `LAYOUT` khi có cuộn xen giữa, Codex u-r2-r4 #1); `view` hỏng + `Resized` hợp lệ: không áp → rỗng; layout lại do cuộn trên cây dự phòng áp viewport mới → `FRESH` ×13 ở **đúng** khung đó, khung kế rỗng | A1, A2, C1–C3; `a_frame_drawn_from_a_stale_layout…`; ca tính tay bước 11 |
| `layout.scale` | `scale_factor` của `CheckedLayoutInput` của layout đã áp | `Resized` hỏng kèm tỉ lệ mới: layout giữ tỉ lệ cũ; khung dựng lại được ở tỉ lệ mới → `FRESH` ×N (bất biến); khung đổi tỉ lệ kế đó → `LAYOUT \| PAINT` ×N | B2, B3; ca tính tay bước 10 |
| `layout.text_generation` | `UiApp::text_generation` lúc layout áp (bản đo của host lúc đó; `observe_text_generation` chạy đầu `handle`) | font đổi khi `view` hỏng: layout giữ số đo cũ; dựng lại (hay layout lại do cuộn) đo lại → `FRESH` ×N ở khung đó (bất biến; trước u-r2-r2: khung đo lại không bit môi trường) | D2; ca tính tay bước 12 |
| `paint_scale` | `UiApp::scale`: painter đọc thẳng (`PaintInput`); đã lọc hữu hạn, dương ở `Resized`, không có đường từ chối riêng | `Resized` hỏng kèm tỉ lệ mới: painter dùng tỉ lệ mới trên layout cũ → `PAINT` ×N (không `LAYOUT`) | B1 |
| `paint_text_generation` | `UiApp::text_generation`: `PaintInput` (khoá canvas K6, chữ do host vẽ) | font đổi khi dựng lỗi: vẽ đọc thế hệ mới trên layout cũ → `PAINT` ×N | D1 |
| `window_focused` | `UiApp::window_focused`: `PaintInput` đọc thẳng (vòng focus; painter canvas qua `CanvasPaint::window_focused`), không có đường từ chối | không đường lỗi nào làm lệch: cây dự phòng vẫn vẽ vòng focus và canvas theo giá trị hiện tại → khung dự phòng đầu: `PAINT` trên nút đang focus **và mọi canvas**; khung sửa `view` sau nó: `FRESH` (bất biến) | G1 (nút), G2 (`FRESH`); `window_focus_marks_the_focused_node_and_every_canvas` (nút + canvas không giữ focus); ca tính tay bước 16 |
| có mốc hay không (`painted_env`) | kết quả `paint_tree` và `layout_stale` | `PaintError`: danh sách rỗng tới host → `None`, khung kế `FRESH` ×N tới lần vẽ thành công; khung vẽ trên layout cũ → `None` (dưới) | `the_frame_after_a_failed_paint…`, `every_frame_after_failed_paints…`, `a_failed_paint_drops_the_painted_text_frames` |
| `Node::painted` (bản chụp `WidgetState`) | state lúc chốt bit (nút vào `unpainted` ở `seal_frame_bits`) và state ghi sau vẽ (`set_text_scroll_x`, `set_text_scroll_y`, `set_area_caret`); mỗi nút một mục, một lần chép mỗi khung (`Node::queued`, `painted_copies`) | dựng lỗi: khung dự phòng đầu so với mốc (F1 `PAINT`) và **không chốt**; khung dự phòng sau và khung sửa `view` → `FRESH` (F2, F3); độ lệch cuộn đặt trên cây dự phòng (layout chưa áp) không thành mốc (Codex u-r2-r4 #1); `PaintError`: mốc giữ, khung kế `FRESH`; layout lại do cuộn thành công: `scroll_offset` là state → bit ở khung cuộn, khung kế rỗng | F1–F3; `a_frame_drawn_from_a_stale_layout…`; ca tính tay bước 13; `text_frame_sources…`; `the_frame_after_a_failed_paint…` |
| `layout_stale` (cờ của `UiApp`, không phải giá trị so) | bật ở `redraw` khi `rebuild` hay `relayout` lỗi; tắt **chỉ** ở nơi ghi `laid_out` (`rebuild`, `rebuild_by_clone`, `relayout` thành công) | bật: khung không chốt mốc nào, `painted_env = None`, `discard_painted` → các khung sau `FRESH` ×N tới khung đầu tiên áp được layout và vẽ thành công; khung đó chốt. `relayout` chỉ lỗi khi viewport hỏng, mà `Resized` luôn đặt `dirty` nên `rebuild` của khung đó đã lỗi trước: ở U-R2 phép bật ở `relayout` không đổi kết quả (giữ cho đường lỗi mới; M30 sống, tương đương). **Từ U-VIRTUAL-LIST:** `relayout` có đường lỗi thật (khoá trùng, hay `key_of` lệch `row`, trong dải hàng vừa cuộn tới), nên phép bật này có tác dụng và M30 hết tương đương (đột biến V13 của WP đó) | `a_frame_drawn_from_a_stale_layout_commits_no_baseline` (viewport hợp lệ → cuộn → viewport hỏng → cuộn trên cây dự phòng → trở về: hình học đổi, oracle `check` ở mọi khung kể cả khung dự phòng, `FRESH` ×13, bộ đếm (13, 13, 13), khung kế rỗng); A–G; fuzz (đột biến "viewport bị từ chối") |
| `UiApp::text_frames` (khung chữ đã vẽ) | khung chờ (`pending`) mà chính lần vẽ dùng | `PaintError`: khung rỗng, khung kế `FRESH` | `a_failed_paint_drops_the_painted_text_frames` (đường lỗi: ô đã vẽ có khung, canvas cùng cây làm vẽ lỗi → khung chữ rỗng ở chính lần lỗi, phục hồi có lại khung và `FRESH`, khung kế rỗng); `text_frame_sources…` chỉ cho đường thành công (khung chờ thành khung đã vẽ) (Codex u-r2-r3 #3) |
| `UiApp::area_frames` (khung vùng đã vẽ của `TextArea`) | khung vùng chờ (`pending_areas`) mà chính lần vẽ dùng; `seal_invalidation` so khung chờ với nó | `PaintError`: khung vùng rỗng (cùng nhánh với khung chữ), khung kế `FRESH`; layout cũ (`layout_stale`): khung vùng dựng trên layout cũ vẫn được chốt cho hit-test (như khung chữ) nhưng mốc bị bỏ, nên khung trở về `FRESH` | `a_failed_paint_drops_the_painted_area_frames` (sáu dòng đã cuộn, vẽ lỗi cùng khung con lăn: khung vùng rỗng ở chính lần lỗi, độ lệch đã cuộn còn trong state; phục hồi: khung vùng có lại, `FRESH` ×4; khung kế rỗng); `an_area_drawn_from_a_stale_layout…`; fuzz ô nhiều dòng (nhóm "viewport bị từ chối") |
| `text_scroll_y` trong `Node::painted` (`TextArea`) | lần ghi sau vẽ của `commit_text_frames` (độ lệch khung vùng đã vẽ) vào `unpainted` qua `set_text_scroll_y` | vẽ lỗi: `commit_text_frames` nhận khung rỗng, không ghi; độ lệch con lăn đặt **trước** lần vẽ lỗi nằm trong state, mốc giữ → khung phục hồi `FRESH`; layout cũ: độ lệch ghi trên cây dự phòng (`discard_painted`) không thành mốc | `area_frame_sources…` (ô cao hơn: độ lệch kẹp về 0 chỉ do khung vùng, khung kế rỗng), `a_failed_paint_drops_the_painted_area_frames`, `an_area_drawn_from_a_stale_layout…`, `state_written_after_the_seal…` |
| `area_caret` trong `Node::painted` (`TextArea`) | lần ghi sau vẽ (khoá con trỏ đã đưa vào tầm nhìn) qua `set_area_caret` | như `text_scroll_y` | `state_written_after_the_seal…` (mức runtime); `area_frame_sources…` (con trỏ lên: một lần chép, khung kế rỗng) |
| cây cũ của `classify` (`UiApp::tree`) và `Node::pos` | cây của lần dựng **thành công** gần nhất; `pos` ghi ở bước áp | mọi lỗi dựng (`resolve`, `check_layout_input`) trả **trước** bước áp: cây, `pos` không đổi → dựng lại cây y hệt sau lỗi: 13 nút so (bit của `classify` rỗng; khung mang `FRESH` nếu khung trước vẽ trên layout cũ, F3); vẽ lỗi sau một lần dựng thành công: khung kế `FRESH` nên bit so với cây chưa vẽ không được dùng một mình | C3 (13 so, rỗng), F3 (13 so, `FRESH`); `retained_model::a_failed_build_then_a_good_one…` |

Không phải mốc: `self.size` (chỉ là đầu vào chờ kiểm; ngoài layout nó chỉ vào `FrameInput::window` của khung chữ, dùng
để kẹp vùng IME, không phải đầu vào vẽ) và `self.frames` (khung thanh tab cho hit-test, không phải đầu vào vẽ).
Mutation M18–M22 (dưới) đưa lại từng nguồn chưa chốt và đều bị ca trên bắt.

## Test → yêu cầu

| Yêu cầu | Test |
|---|---|
| (a) Fuzz: bit sinh ra ⊇ bit tối thiểu suy từ oracle độc lập (khung trước/sau của đường vẽ toàn cây: hình học + lệnh vẽ theo nút; oracle không gọi hàm phân loại) | `invalidation_model::generated_bits_cover_the_minimal_bits_of_random_mutations`: 60 seed × 40 bước, **một** đột biến mỗi khung, 24 loại: màu, nền, viền, vô hiệu, rộng, cao, đệm, khoảng cách, chữ, `on_press`, khoá, thêm, xoá, đổi chỗ, loại; theme, `scale_factor`, viewport, font (đổi bản đo chữ của host: thế hệ chữ tăng, đo khác); hover, nhấn/nhả, focus (Tab), cuộn, focus cửa sổ; cộng hai loại không đổi (dựng lại cây y hệt, chỉ vẽ). Lần chạy ghi: 2.504 khung; mọi loại đột biến đều có khung có bit (assert). Chạy lại sau Codex u-r2-r1 (phép so theo thứ tự phát toàn cục): cùng 2.504 khung, xanh. **Sau Codex u-r2-r4**: thêm loại thứ 25 "viewport bị từ chối" (nhiều khung: viewport hỏng, 0–2 khung dự phòng nữa, mỗi khung dự phòng có thể kèm cuộn, hover hay focus cửa sổ, rồi trở về **đúng** viewport và tỉ lệ cũ); mọi khung, kể cả khung dự phòng (`capture_with`, `last_error` = `Layout`), qua oracle (a), (a'); assert có khung trở về đổi hình học. Lần chạy ghi: 2.734 khung, 318 khung của loại mới (230 có bit), 2 khung trở về đổi hình học (cuộn trong cây ngẫu nhiên ít khi đổi độ lệch: loại "scroll" 17/109 khung có bit), xanh |
| Bit tối thiểu theo nút | đời mới ⇒ `STRUCTURE`; danh sách id con đổi ⇒ `STRUCTURE`; lệnh vẽ đổi mà hình học của nút và của cha không đổi ⇒ `PAINT` (trừ phụ thuộc khai báo: tổ tiên đổi `surface` và mang `PAINT`); hình học đổi ⇒ có nút mang `LAYOUT`/`STRUCTURE` (xem giới hạn) |
| (a') Bit **đủ** để dựng lại khung | mô phỏng đường tăng dần chỉ theo bit phải ra **đúng** khung đầy đủ, mỗi khung. Cấu trúc **theo nút** (Codex u-r2-r2 #2): nút không có `STRUCTURE` giữ danh sách con của khung trước, đời mới không có `STRUCTURE` không được tạo; `STRUCTURE` của nút khác không thay cho bit đó. Hình học giữ hay tính lại cả cây; lệnh vẽ giữ hay phát lại theo nút |
| (b) Bỏ bit thì lệch | mỗi khung, bỏ từng bit `PAINT`/`LAYOUT`/`STRUCTURE` của từng nút (tối đa 12 nút có bit mỗi khung) rồi mô phỏng lại; mỗi loại phải có ca lệch, và **mọi** lần bỏ `STRUCTURE` của đời mới hay của cha có danh sách con đổi phải lệch (assert). Lần chạy ghi (sau Codex u-r2-r2): `PAINT` lệch 872/2.108, `LAYOUT` 349/2.235, `STRUCTURE` **360/360** (đời mới 290/290, cha có con đổi 70/70, khác 0/0). Sau Codex u-r2-r4 (thêm loại mới): `PAINT` 920/2.954, `LAYOUT` 320/3.145, `STRUCTURE` bắt buộc 386/386 (đời mới 311/311, cha có con đổi 75/75); `STRUCTURE` loại "khác" 0/633 là `FRESH` của khung dự phòng và khung phục hồi (dư bit có chủ ý). Trước khi sửa `STRUCTURE` là 117/360: mô phỏng cũ chỉ kiểm cây khi **không nút nào** có `STRUCTURE`, nên 243 lần bỏ `STRUCTURE` bắt buộc (của cha khi con mới vẫn `FRESH`, hay của một đời mới khi nút khác còn `STRUCTURE`) bị đếm là bit dư. `PAINT`, `LAYOUT` không đổi (cùng khung, cùng số lần thử: phép kiểm cấu trúc chỉ đọc `STRUCTURE`). Ca không lệch còn lại là bit dư (siêu tập, cho phép): `LAYOUT` khi nút khác còn `LAYOUT`/`STRUCTURE` (hình học cả cây, giới hạn của mô phỏng), `PAINT` khi hình học của nút đã đổi |
| Bit reset giữa các khung; khung không đổi có bit rỗng **chính xác** | fuzz (241 khung không đổi: 114 dựng lại cây y hệt, 127 chỉ vẽ; sau u-r2-r4: 239 = 109 + 130; assert mọi nút `NONE` và bộ đếm 0), `invalidation_model::bits_of_a_frame_without_changes_are_empty_after_a_frame_with_changes` |
| Ca có kết quả kỳ vọng **tính tay** từ bảng QĐ-2 (không qua oracle) | `invalidation_model::hand_computed_bits_match_the_adr_table`, cây 13 widget, 18 bước, bit **từng nút** và bộ đếm: khung đầu `FRESH` ×13; chỉ vẽ: rỗng, 0 nút so; cây y hệt: rỗng, 13 nút so, 0 nút cấp; màu nhãn: `PAINT`; rộng nút: `LAYOUT`; chữ nhãn: `LAYOUT \| PAINT`; thêm nhãn: `STRUCTURE` trên panel + `FRESH` trên nhãn; xoá: `STRUCTURE` trên panel, `retired_nodes` = đúng `NodeId` của nhãn; theme, scale: `LAYOUT \| PAINT` ×13; viewport: `LAYOUT` ×13; font: `LAYOUT \| PAINT` ×13; cuộn: `LAYOUT \| PAINT` chỉ trên `ScrollView`; hover, Tab, mất focus cửa sổ, nhấn: `PAINT` chỉ trên nút; đổi loại: `FRESH` trên nút đó, cha không bit, 12 nút so, đời cũ ghi lại |
| Bộ đếm tất định, cây 10.001 widget; `node_allocs = 0` khi cây không đổi | `tests/invalidation_counts.rs` (API công khai): khung đầu (0 so, 10.001 cấp, `FRESH` ×10.001); cây không đổi ×3: 10.001 so, 0 bit, 0 cấp; màu một nhãn: `PAINT` 1; thêm hàng: `STRUCTURE` 5, `LAYOUT`/`PAINT` 4, 4 cấp; bỏ hàng: `STRUCTURE` 1, 4 đời kết thúc; đổi loại hàng: 9.997 so, 4 cấp, 4 đời kết thúc; khung chỉ vẽ: 0 so, 0 bit. `tests/retained.rs` (U-R1, không sửa) vẫn xanh |
| Bộ đếm khớp bit đã lưu | mỗi khung của fuzz: `bit_counts` = đếm lại từ bit của từng nút |
| (d) Thêm biến thể `ElementKind` / trường `StyleProps` mà không sửa `classify` thì đỏ | hợp đồng của U-R2a không đổi: destructuring đầy đủ trong `invalidation.rs`, `invalidation::tests::table_covers_every_field`, `components::tests::every_element_field_is_known_to_classify` (xanh, không sửa) |
| Đường dựng lại mới == đường cũ (oracle U-R1), giờ cả bộ đếm mới | `retained_model::rebuild_matches_the_clone_oracle_on_random_event_sequences` (không sửa; so cả `frame_stats`) |
| Vẽ lỗi không phải "đã vẽ" (Codex u-r2-r1 #1) | `invalidation_model::the_frame_after_a_failed_paint_is_marked_as_never_painted`: khung lỗi vẽ (canvas trả clip quá sâu) có hover trên nút; khung phục hồi (cùng state, cùng môi trường): `FRESH` ×4, bộ đếm (4, 4, 4); khung kế không đổi: bit rỗng (oracle, `exact_none`); con trỏ rời nút: chỉ nút `PAINT`. `every_frame_after_failed_paints_is_marked_until_one_succeeds`: ba khung lỗi liên tiếp đều `FRESH`, rồi khung thành công `FRESH`, khung kế rỗng. Trước khi sửa: khung phục hồi chỉ canvas có `PAINT`, nút hover và nhãn `NONE` (đã chạy, đỏ) |
| Nguồn vẽ của khung chữ thuộc **chính** khung vẽ nó (Codex u-r2-r1 #2) | `invalidation_model::text_frame_sources_mark_the_frame_that_paints_them`, mỗi khung qua oracle (`check`): gõ chuỗi dài hơn ô (độ lệch cuộn > 0): chỉ ô `PAINT`; khung kế: rỗng (`exact_none`; trước khi sửa: ô `PAINT` muộn một khung, đã chạy, đỏ); ô rộng hơn (độ lệch nhỏ lại, chữ giữ nguyên): ô `LAYOUT \| PAINT` ngay khung đó, khung kế rỗng; hai nhịp nháy: ô `PAINT` ở khung vẽ pha mới, khung kế rỗng. Sau Codex u-r2-r4 #3: khung gõ (state đổi lúc chốt bit **và** độ lệch đổi sau khi vẽ) chép state thành mốc đúng **một** lần (`painted_copies`, `cfg(test)`) |
| Mô phỏng so **thứ tự phát toàn cục** (Codex u-r2-r1 #3) | `invalidation_model::simulation_compares_the_global_paint_order`: khung y hệt: bằng; vòng focus (lệnh cuối, của nút) đưa lên đầu: lệch; **mọi** cặp lệnh liền nhau của hai chủ khác nhau đổi chỗ: lệch (≥ 5 cặp). Trước khi sửa (so theo nhóm lệnh của từng nút): "vòng focus lên trước" không bị bắt (đã chạy, đỏ). Fuzz và mọi ca tính tay dùng phép so mới |
| Mốc so lấy từ khung đã chốt qua các đường lỗi dựng khung (Codex u-r2-r2 #1) | `invalidation_model::baselines_come_from_the_committed_frame_across_build_errors`, cây 13 widget, mỗi khung kiểm `last_error`, bit từng nút, `bit_counts`: A viewport hỏng (`Layout`) rồi trở về: rỗng, `FRESH` ×13 (cùng danh sách vẽ); B viewport hỏng kèm tỉ lệ 2: `PAINT` ×13, rồi layout ở tỉ lệ 2: `FRESH` ×13, rồi tỉ lệ 1: `LAYOUT \| PAINT` ×13; C `view` hỏng (`Reconcile`) + viewport mới: rỗng, layout lại do cuộn (0 lần dựng lại): `FRESH` ×13, sửa `view`: rỗng, 13 so; D font đổi khi `view` hỏng: `PAINT` ×13, sửa: `FRESH` ×13; E theme khi `view` hỏng: rỗng, sửa: `FRESH` ×13; F hover khi `view` hỏng: nút `PAINT`, chỉ vẽ (khung dự phòng thứ hai): `FRESH` ×13, sửa: `FRESH` ×13; G mất focus cửa sổ khi `view` hỏng: nút `PAINT`, có lại focus khi sửa: `FRESH` ×13. Trước khi sửa vòng u-r2-r2: A1 `LAYOUT` ×13 (đã chạy, đỏ). Vòng u-r2-r4 đổi các khung sau khung dự phòng đầu sang `FRESH` (bất biến ở "Trường mốc") |
| Layout không áp được thì không chốt mốc nào (Codex u-r2-r4 #1) | `invalidation_model::a_frame_drawn_from_a_stale_layout_commits_no_baseline`, cây 13 widget: viewport hợp lệ → cuộn xuống (layout lại, chốt) → viewport hỏng (khung dự phòng) → cuộn lên trên cây dự phòng (độ lệch vào state, `relayout` lỗi, hình học không đổi) → trở về đúng viewport ban đầu (hình học đổi: assert) → khung kế. Mỗi khung qua oracle `check` so với khung đã hiện ngay trước (kể cả khung dự phòng: `capture_with`): hình học, lệnh vẽ từng nút, danh sách ghép lại so với danh sách đầy đủ. Khung trở về: `FRESH` trên **mọi** nút, bộ đếm (13, 13, 13); khung kế rỗng (`exact_none`). Trước khi sửa: oracle báo "/#2: hình học đổi, không nút nào có LAYOUT/STRUCTURE" ở khung trở về (đã chạy trên home1, đỏ) |
| Mô phỏng cấu trúc theo nút (Codex u-r2-r2 #2) | `invalidation_model::simulation_needs_structure_on_each_changed_parent_and_new_life`: bit đầy đủ: bằng; bỏ `STRUCTURE` của cha khi thêm con (con mới vẫn `FRESH`): lệch; bỏ `STRUCTURE` của con mới (vẫn `LAYOUT \| PAINT`): lệch; xoá con, bỏ của cha: lệch; đổi loại, bỏ của đời mới: lệch; thêm con vào hai cha, bỏ của **một** cha: lệch (cả hai cha). Trước khi sửa: "bỏ STRUCTURE của cha" không lệch (đã chạy, đỏ). Fuzz assert mọi lần bỏ `STRUCTURE` bắt buộc đều lệch |
| Bộ đệm `unpainted` dùng lại dung lượng (Codex u-r2-r2 #4) | `invalidation_model::the_unpainted_buffer_keeps_its_capacity_across_frames`: sau hover (cấp lần đầu), rời nút, chỉ vẽ, vẽ lỗi có state đổi (`discard_painted`), khung phục hồi: độ dài 0, cùng dung lượng |
| Focus của cửa sổ là đầu vào của painter canvas (Codex u-r2-r3 #1) | `invalidation_model::window_focus_marks_the_focused_node_and_every_canvas`: cột nút + canvas có màu theo `window_focused`, nút giữ focus bàn phím; mất rồi có lại focus cửa sổ, mỗi lần qua oracle (`check`): lệnh của canvas đổi thật (assert), bit từng nút = nút `PAINT` + canvas `PAINT`, `bit_counts` (2, 0, 0); khung kế rỗng (`exact_none`). Trước khi sửa (chỉ nút giữ focus): oracle báo canvas "lệnh vẽ đổi, hình học không đổi, thiếu PAINT" (đã chạy, đỏ) |
| Nguồn vẽ của khung vùng (`TextArea`) thuộc **chính** khung vẽ nó; state ghi sau vẽ là mốc (u-r2-ta) | `invalidation_model::area_frame_sources_mark_the_frame_that_paints_them`, ô `TextArea` ba dòng (cột: ô, nút, canvas), mỗi khung qua oracle (`check`), mỗi bước: đúng **một** lần chép mốc (`painted_copies`), chỉ ô có bit và có `PAINT`, khung kế rỗng (`exact_none`). Bước: gõ 12 dòng (độ lệch dọc > 0); ↑ ×11 (khung đưa con trỏ vào tầm nhìn, độ lệch về 0); con lăn xuống (độ lệch ghi **trước** chốt bit: vẫn một lần chép); ô 13 dòng (số dòng chỉ cho `LAYOUT`, độ lệch kẹp về 0 **chỉ** trong khung vùng: `PAINT` đến từ `AreaFrame::differs_outside_state`, lần ghi sau vẽ là mục duy nhất); hai nhịp nháy (`PAINT` chỉ trên ô, không chép mốc). `state_written_after_the_seal_becomes_the_painted_baseline` (mức runtime, từng setter `set_text_scroll_x`/`_y`, `set_area_caret`): ghi sau chốt bit → khung kế `NONE`, một lần chép; ghi trước chốt bit → `PAINT`, `discard_painted` → khung sau vẫn `PAINT`; ghi trước **và** sau chốt bit trong một khung → một lần chép. `debug_assert` trong `commit_painted`/`discard_painted` bắt mục trùng ở mọi test |
| Vẽ lỗi xoá khung vùng; layout cũ không chốt (u-r2-ta) | `a_failed_paint_drops_the_painted_area_frames`; `an_area_drawn_from_a_stale_layout_commits_no_baseline` (`Wrap::None`, sáu dòng: viewport hỏng → con lăn và ↑ ×4 trên cây dự phòng (độ lệch đổi, khung vùng trên layout cũ) → trở về: `FRESH` mọi nút, khung kế rỗng; mọi khung kể cả khung dự phòng qua oracle) |
| Fuzz ô nhiều dòng (u-r2-ta) | `invalidation_model::area_bits_cover_the_minimal_bits_of_random_edits`: 24 seed × 30 bước, cây cố định (ô `TextArea` với `Wrap` ngẫu nhiên, nút, canvas), mỗi bước một nhóm: gõ (kể cả chữ dài để ngắt dòng, `é`), Enter, phím con trỏ (↑ ↓ ← → Home End PageUp PageDown, 1–3 lần), con lăn trên ô, nhịp nháy, số dòng, bề rộng, Tab, focus cửa sổ, viewport, viewport bị từ chối (0–2 khung dự phòng kèm con lăn/phím/gõ, rồi trở về: assert `FRESH` mọi nút), dựng lại cây y hệt, chỉ vẽ; mọi khung qua oracle (a), (a'); **sau mỗi bước** một khung chỉ vẽ phải rỗng chính xác (bắt bit muộn của state ghi sau vẽ). Lần chạy ghi: 1.528 khung; mọi nhóm có sự kiện đều có khung có bit (assert): gõ 80/114, Enter 36/50, con trỏ 46/88, con lăn 21/59, nháy 18/42, số dòng 58/58, bề rộng 62/62, focus 23/54, focus cửa sổ 56/56, viewport 60/60, viewport bị từ chối 111/128; noop 0/22, chỉ vẽ 0/15 |
| Đời mới mang **đúng** `FRESH` (Codex u-r2-r5 #1) | `check` (mọi khung của mọi test qua oracle, cả hai fuzz): nút mới hay bị đặt lại có bit bằng `FRESH`, không chỉ chứa `STRUCTURE` như (a), (a'). Trước khi sửa: N11 (đời mới chỉ `STRUCTURE`) qua được fuzz (đã chạy, xanh) |
| Chuỗi sự kiện của fuzz không phụ thuộc bit (Codex u-r2-r5 #2) | (b) lấy mẫu bằng RNG riêng sinh từ (seed, bước, khung) (`drop_seed`). `invalidation_model::drop_sampling_keeps_the_event_sequence`: bốn seed chạy hai lần, lần hai (b) nhận `FRESH` trên mọi nút (như một bộ phân loại đánh dấu nhiều nút hơn; assert lần đó rút mẫu nhiều hơn): chuỗi sự kiện (nhãn, cây mô tả, theme, viewport, tỉ lệ, cỡ chữ, sự kiện nền tảng của từng khung) bằng nhau từng mục. Đổi RNG làm đổi chuỗi sự kiện của 60 seed so với các lần chạy trước: lần chạy ghi 2.738 khung (trước: 2.734), 2 khung trở về đổi hình học; (b): `PAINT` lệch 940/3.097, `LAYOUT` 323/3.279, `STRUCTURE` bắt buộc 379/379 (đời mới 305/305, cha có con đổi 74/74), loại "khác" 0/687 |
| Độ lệch ngang của khung vùng thuộc **chính** khung vẽ nó (Codex u-r2-r5 #3) | `invalidation_model::area_horizontal_scroll_marks_the_frame_that_paints_it`: ô `Wrap::None` rộng 200, gõ một dòng 30 ký tự: độ lệch ngang > 0 (dọc 0); ô rộng 300: độ lệch ngang kẹp về 0, chỉ ô có bit và có `PAINT` ngay khung đó (state không đổi lúc chốt bit: `PAINT` chỉ đến từ phép so `scroll_x`), một lần chép mốc, khung kế rỗng; mỗi khung qua oracle. Trước khi sửa: N10 sống (đã chạy, xanh) |
| Vết vẽ của oracle chỉ ghi khi cần (Codex u-r2-r5 #6) | `paint::tests::only_paint_traced_records_a_trace`: `paint_frames` không ghi lệnh nào vào vết (bộ đếm theo luồng, `cfg(test)`), `paint_traced` ghi đúng một lần mỗi lệnh của vết, hai đường cùng danh sách vẽ |
| Vết vẽ khớp danh sách đã gửi host từng lệnh, đúng thứ tự, cả clip (Codex ur2-opt2-r2 #3) | `trace_mismatch`, gọi ở mọi khung của mọi test qua oracle (`capture_with` → `frame_of`). `invalidation_model::a_trace_that_differs_from_the_drawn_list_is_rejected`: giữ nguyên danh sách, sửa vết (bỏ, lặp, đổi clip của **từng** lệnh; đổi chỗ từng cặp liền nhau khác nhau), mọi lần sửa phải bị bắt; cây 13 widget có focus (nhóm clip của `ScrollView`, thanh cuộn, vòng focus) và cây có canvas (nhóm clip dựng sẵn), assert có đủ các dạng đó. `the_paint_trace_of_a_list_matches_the_drawn_frame` so thêm vết của `ListView` |
| Vẽ lỗi xoá khung chữ đã vẽ (Codex u-r2-r3 #3) | `invalidation_model::a_failed_paint_drops_the_painted_text_frames`: ô nhập (đã gõ, độ lệch cuộn > 0) trên canvas; canvas làm vẽ lỗi (`PaintError`, danh sách rỗng tới host): `UiApp::text_frames` rỗng ở chính lần lỗi; phục hồi: khung của ô có lại, `FRESH` ×3; khung kế rỗng (oracle, `exact_none`). Hành vi đã đúng trước vòng này (test xanh ngay); test đỏ dưới mutation M27 |

### Oracle: độc lập tới đâu (giới hạn)

- Oracle **không** dùng hàm phân loại hay bit. Nhưng nó **dùng chung layout và paint** với đường thật (khung "đầy đủ" là
  chính khung `UiApp` vẽ; vết vẽ lấy bằng `paint_traced`, mỗi khung được đối chiếu từng lệnh với danh sách đã gửi host:
  `trace_mismatch`). Thứ được kiểm là bit, không
  phải layout/paint: một lỗi chung của layout/paint làm hai khung cùng sai, và bit vẫn được so với khung sai đó. Layout có ca
  tính tay ở `tests/rebuild_layout.rs` (U-R1), paint có golden; ca bit tính tay ở trên không qua oracle.
- Kiểm `LAYOUT` là **toàn cây** ("hình học đổi ⇒ có nút mang `LAYOUT`/`STRUCTURE`"), không theo nút: bit là nông, chưa
  lan truyền (U-R3), nên nút dời chỗ vì cha, anh em hay con cháu đổi thì không có bit riêng; tập nút có thể gây ra một thay
  đổi hình học là cả cây. Phần theo nút do mô phỏng (b) và ca tính tay gánh. Mô phỏng cũng giữ/tính lại hình học **cả
  cây** (chưa có cache layout theo nút, U-L*).
- Cây thử chỉ có `column`, `row`, `stack`, `panel`, `scroll_view`, `label`, `button`. Ngoài fuzz: `text_input` (nhấp
  nháy con trỏ, khung chữ), `canvas` (bảng K1–K8), `modal` (khung nội dung theo `rect` con đầu), `tab_bar`, `list` (vòng focus
  hàng hoạt động). Phụ thuộc vẽ khai báo mà oracle cho qua đúng một: nền (`surface`) của tổ tiên. `text_area` có fuzz
  **riêng** trên cây cố định (ô, nút, canvas; `area_bits_cover…`), không nằm trong cây ngẫu nhiên của fuzz chung (thêm loại
  lá vào đó đổi dòng số ngẫu nhiên của mọi seed và các số đã ghi ở trên).
- `paint_trace` (vết vẽ của oracle) phải nhận **cả** khung vùng đã chốt: trước u-r2-ta nó chỉ nhận khung chữ, nên lần vẽ
  lại của oracle vẽ `TextArea` không khung (mỗi đoạn một dòng, không con trỏ) và khác danh sách đã gửi host; mọi ca có ô
  nhiều dòng sẽ dừng ở assert "vết vẽ khác khung đã vẽ" (merge chỉ thêm khung vùng vào `paint_tree`).

## Mutation (M1–M34, N1–N23, O01–O10, P01, P02, T01–T05: 73 bị giết, M30 sống vì tương đương ở U-R2, hết tương đương từ U-VIRTUAL-LIST; O ở "Mutation (opt2)", N23 và P ở "Codex ur2-opt2-r1", T ở "Codex ur2-opt2-r2")

Áp từng mutation bằng script trên **bản sao ngoài worktree** (không commit), chạy `cargo test -p macon-ui --lib --
invalidation_model retained_model` và `--test invalidation_counts` trên home1. Riêng test fuzz giết cả 10.

| Mutation | Bị giết bởi |
|---|---|
| M1 `classify` bỏ phần `StyleProps` (trả `NONE` khi chỉ style đổi) | fuzz, ca tính tay, khung không đổi, 10k |
| M2 quên `LAYOUT` khi đổi kích thước (bỏ `classify_layout`) | fuzz, ca tính tay, khung không đổi |
| M3 nút mới chỉ `LAYOUT \| PAINT` (quên `STRUCTURE`) | fuzz, ca tính tay, 10k |
| M4 bit không reset giữa khung (`Node::mark` không xoá bit khung cũ) | fuzz (khung không đổi), ca tính tay, khung không đổi, 10k, `retained_model::frame_stats_…` |
| M5 bỏ môi trường (theme/scale/viewport/font) | fuzz, ca tính tay |
| M6 lưu bit cho `NodeId` sai (nút đứng trước trong thứ tự cây) | fuzz, ca tính tay, 10k |
| M7 bỏ `classify_state` (hover/nhấn/focus/cuộn) | fuzz, ca tính tay |
| M8 bỏ focus của cửa sổ | fuzz, ca tính tay |
| M9 bỏ `STRUCTURE` trên cha khi dãy khoá con đổi | fuzz, ca tính tay, 10k |
| M10 không cập nhật `pos` (so với phần tử cũ sai chỗ) | fuzz, ca tính tay, 10k |

Sau Codex u-r2-r1 (cùng cách: script `python3` thay chuỗi trên bản sao ngoài worktree, `cargo test -p macon-ui --lib --
invalidation_model retained_model` và `--test invalidation_counts` trên home1; bản gốc xanh 18 + 1 test):

| Mutation | Bị giết bởi |
|---|---|
| M11 (#1) mốc "đã vẽ" chốt cả khi vẽ lỗi (`if ok` → `if true`) | `the_frame_after_a_failed_paint…`, `every_frame_after_failed_paints…` |
| M12 (#1) vẽ lỗi không bỏ mốc môi trường (khung kế không `FRESH`) | `the_frame_after_a_failed_paint…` |
| M13 (#2) bỏ phép so khung chữ với khung đã vẽ | `text_frame_sources…` |
| M14 (#2) độ lệch cuộn ghi sau khi vẽ không vào mốc (bit muộn một khung) | `text_frame_sources…` |
| M15 (#2) bỏ pha nhấp nháy khỏi phép so khung chữ | `text_frame_sources…` |
| M16 (#3) thanh cuộn phát **trước** nội dung của `ScrollView` (đổi thứ tự giữa hai chủ, lệnh chồng nhau) | fuzz, `simulation_compares_the_global_paint_order` |
| M17 (#3) vòng focus phát ngay sau thân nút thay vì sau cùng | fuzz, `simulation_compares…`, `text_frame_sources…` |

Bằng chứng cho #3: M16 và M17 áp lên bản **trước khi sửa** (`8723ae3`, oracle gom lệnh theo chủ) thì mọi test của
`invalidation_model`, `retained_model` và `invalidation_counts` **vẫn xanh** (14 + 1 test): oracle cũ không thấy thứ tự
giữa các chủ. M1–M10 không chạy lại: phép so mới chặt hơn phép cũ (so theo từng phần rồi cả danh sách theo thứ tự), nên
mutation đã bị giết vẫn bị giết **theo lập luận**, chưa theo lần chạy. (Vòng u-r2-r2: đã chạy lại thật, xem dưới.)

### Chạy lại thật M1–M17 và mutation mới (Codex u-r2-r2)

Script cũ không còn, nên viết lại: `mutate.py` (thay đúng **một** chỗ khớp, không khớp thì dừng; khôi phục bằng chép
lại bản gốc, mtime mới nên cargo biên dịch lại) và `run.sh`, trên bản sao ngoài worktree của code `ec6ed6e`, chạy trên
home1: mỗi mutation áp → `cargo test -p macon-ui --locked --lib -- invalidation_model retained_model` và `--test
invalidation_counts` → khôi phục. Bản gốc trước và sau loạt chạy: 21 + 1 test xanh. M1–M17 dựng lại theo mô tả ở trên
trên mã hiện tại (M3: `new_node` cho `LAYOUT | PAINT`; M6: bit ghi vào nút đứng trước trong `order`; M12: vẽ lỗi không
đặt `painted_env = None`; M13: `if false && changed`; M17: vòng focus phát ngay sau thân nút). Mọi mutation biên dịch
được và **bị giết** (không mutation nào sống):

| Mutation | Test đỏ |
|---|---|
| M1 | fuzz, ca tính tay, khung không đổi, 10k |
| M2 | fuzz, ca tính tay, khung không đổi, `text_frame_sources…` |
| M3 | fuzz, ca tính tay, `simulation_needs_structure…`, 10k |
| M4 | fuzz, ca tính tay, khung không đổi, mốc (A–G), hai test vẽ lỗi, `text_frame_sources…`, `retained_model::frame_stats_…`, 10k |
| M5 | fuzz, ca tính tay, mốc (A–G) |
| M6 | fuzz, ca tính tay, `simulation_needs_structure…`, `text_frame_sources…` |
| M7 | fuzz, ca tính tay, mốc (A–G), `the_frame_after_a_failed_paint…` |
| M8 | fuzz, ca tính tay, mốc (A–G) |
| M9 | fuzz, ca tính tay, `simulation_needs_structure…`, 10k |
| M10 | fuzz, ca tính tay, 10k |
| M11 | hai test vẽ lỗi |
| M12 | `the_frame_after_a_failed_paint…` |
| M13, M14, M15 | `text_frame_sources…` |
| M16 | fuzz, `simulation_compares…`, `simulation_needs_structure…` |
| M17 | fuzz, `simulation_compares…`, `text_frame_sources…` |
| M18 (#1) viewport mốc lấy lại từ `self.size` | mốc (A–G) |
| M19 (#1) tỉ lệ của layout mốc lấy từ tỉ lệ của painter | mốc (A–G) |
| M20 (#1) thế hệ chữ của layout mốc lấy từ thế hệ hiện tại | mốc (A–G) |
| M21 (#1) `relayout` không ghi đầu vào của layout đã áp | mốc (A–G) |
| M22 (#1) tỉ lệ/thế hệ chữ chỉ painter đọc không cho `PAINT` | mốc (A–G) |
| M23 (#1) `rebuild` không ghi đầu vào của layout đã áp | fuzz, ca tính tay, mốc (A–G), `retained_model::rebuild_matches_the_clone_oracle…` |
| M24 (#2, oracle) mô phỏng chỉ kiểm cấu trúc khi không nút nào có `STRUCTURE` (mô phỏng cũ) | `simulation_needs_structure…`, fuzz (assert mọi lần bỏ `STRUCTURE` bắt buộc đều lệch) |
| M25 (#4) `commit_painted` lấy bộ đệm bằng `mem::take` (mất dung lượng) | `the_unpainted_buffer_keeps_its_capacity…` |

"mốc (A–G)" là `baselines_come_from_the_committed_frame_across_build_errors`; "10k" là `tests/invalidation_counts.rs`.

### Chạy lại M1–M25 và hai mutation mới (Codex u-r2-r3)

Cùng `mutate.py` và `run.sh` (thêm M26, M27), bản sao `git archive` ngoài worktree của `a580a9a`, cùng lệnh test trên
home1. Bản gốc trước và sau loạt chạy: 23 + 1 test xanh. Cả 27 mutation áp được (đúng một chỗ khớp) và **bị giết**. M1–M25
bị giết bởi đúng các test ở bảng trên, cộng thêm ở vài mutation: `window_focus_marks…` (M4, M8, M17), `a_failed_paint_drops…`
(M4, M11, M12, M17).

| Mutation | Test đỏ |
|---|---|
| M26 (#1) focus cửa sổ chỉ đánh dấu nút giữ focus bàn phím (bỏ phần canvas) | `window_focus_marks_the_focused_node_and_every_canvas` |
| M27 (#3) vẽ lỗi vẫn chốt khung chữ chờ (`text_frames = pending`) | `a_failed_paint_drops_the_painted_text_frames` |

### Chạy lại M1–M27 và mutation mới (Codex u-r2-r4)

Cùng `mutate.py` và `run.sh`, bản sao ngoài worktree của mã `cedc3ca` (cây làm việc, không `.git`), cùng lệnh test trên
home1. Mẫu của M11, M14, M21, M23 sửa theo mã mới, cùng ý nghĩa (M11: chốt cả khi vẽ lỗi, giữ điều kiện layout hiện hành;
M14: `set_text_scroll_x` không ghi nút vào `unpainted`; M21, M23: không ghi `laid_out`, giữ dòng tắt cờ). Bản gốc trước và
sau loạt chạy: 24 + 1 test xanh. Cả 34 mutation áp được (đúng một chỗ khớp). M1–M27 **bị giết**, mỗi cái bởi ít nhất các
test ở bảng trên (thêm `a_frame_drawn_from_a_stale_layout…` ở M4, M7, M12, M16).

| Mutation | Test đỏ |
|---|---|
| M28 (#1) chốt mốc cả khi layout cũ (`if ok && !self.layout_stale` → `if ok`) | `a_frame_drawn_from_a_stale_layout…`, mốc (A–G), fuzz |
| M29 (#1) `rebuild` lỗi không bật `layout_stale` | mốc (A–G), fuzz |
| M30 (#1) `relayout` lỗi không bật `layout_stale` | **sống**: tương đương. `relayout` chỉ lỗi khi viewport hỏng (cây đã dựng thì `resolve` không lỗi); `Resized` luôn đặt `dirty`, nên khung đầu sau viewport hỏng chạy `rebuild`, lỗi và đã bật cờ; cờ chỉ tắt khi layout áp được, tức viewport đã hợp lệ. Phép bật ở `relayout` giữ cho đường lỗi mới sau này. **Từ U-VIRTUAL-LIST hết tương đương:** cuộn có thể vật chất hoá hàng mới nên `relayout` lỗi được ở `resolve`; V13 của WP đó là chính đột biến này và phải bị giết |
| M31 (#1) `rebuild` thành công không tắt cờ | `a_frame_drawn_from_a_stale_layout…`, mốc (A–G), fuzz, `retained_model::rebuild_matches_the_clone_oracle…` |
| M32 (#1) `relayout` thành công không tắt cờ | mốc (A–G) (C3) |
| M33 (#3) `set_text_scroll_x` ghi trùng nút đã có mục | `text_frame_sources…` (hai lần chép) |
| M34 (#3) `set_text_scroll_x` coi mọi nút là đã có mục | `text_frame_sources…` (bit muộn một khung) |

### Chạy lại M1–M34 và mutation mới (tích hợp `TextArea`, u-r2-ta)

Cùng `run.sh`; `mutate.py` thêm N1–N9, bản sao `git archive` ngoài worktree của `d38fa78`, cùng lệnh test trên home1. Mẫu
của năm mutation sửa theo mã mới, cùng ý nghĩa: M14 (`set_text_scroll_x` không ghi mục: bỏ lời gọi `queue_painted`), M25
(`mem::take` chỉ ở `commit_painted`: `discard_painted` giờ cũng rút bằng `drain`), M27 (nhánh lỗi chốt khung chữ chờ, khung
vùng vẫn rỗng), M33 (`queue_painted` bỏ qua cờ `queued`: ghi trùng), M34 (`queue_painted` không bao giờ ghi mục). Bản gốc
trước và sau loạt chạy: 29 + 1 test xanh. Cả 43 mutation áp được (đúng một chỗ khớp, kiểm trước bằng một script đếm chỉ
đọc). M1–M34: 33 **bị giết**, mỗi cái bởi ít nhất các test ở các bảng trên (thêm các test mới của ô nhiều dòng ở M4–M8,
M11, M12, M14, M17, M23, M28, M29, M31, M33, M34); M30 sống (tương đương, như trên). Mới:

| Mutation | Test đỏ |
|---|---|
| N1 `set_text_scroll_y` không ghi nút vào `unpainted` | `area_frame_sources…` (ô cao hơn), `state_written_after_the_seal…`, fuzz ô nhiều dòng |
| N2 `seal_invalidation` bỏ khung vùng (`if false && area_changed`) | `area_frame_sources…`, fuzz ô nhiều dòng |
| N3 vẽ lỗi vẫn chốt khung vùng chờ | `a_failed_paint_drops_the_painted_area_frames` |
| N4 `set_area_caret` không ghi nút vào `unpainted` | `state_written_after_the_seal…` (chỉ test mức runtime: xem "Chưa kiểm") |
| N5 `AreaFrame::differs_outside_state` bỏ độ lệch dọc | `area_frame_sources…` (ô cao hơn: độ lệch kẹp không có `PAINT`) |
| N6 `AreaFrame::differs_outside_state` bỏ pha nhấp nháy | `area_frame_sources…`, fuzz ô nhiều dòng |
| N7 `seal_frame_bits` ghi mục bỏ qua cờ (trùng với mục của setter ghi trước chốt bit) | `state_written_after_the_seal…`, `area_frame_sources…`, `a_failed_paint_drops_the_painted_area_frames`, `an_area_drawn_from_a_stale_layout…`, fuzz ô nhiều dòng |
| N8 `discard_painted` không tắt cờ (nút kẹt "đã có mục", mốc không bao giờ chốt lại) | `state_written_after_the_seal…`, `the_frame_after_a_failed_paint…`, `a_failed_paint_drops_the_painted_area_frames`, `an_area_drawn_from_a_stale_layout…`, `a_frame_drawn_from_a_stale_layout…`, cả hai fuzz |
| N9 `paint_tree` không nhận khung vùng (ô vẽ không khung) | `area_frame_sources…`, `a_failed_paint_drops_the_painted_area_frames`, `an_area_drawn_from_a_stale_layout…`, fuzz ô nhiều dòng |

Bằng chứng "đỏ trước khi sửa": các test mới chạy trên `847dc1b` (merge của PM) cộng **chỉ** sửa `paint_trace` (không có
nó, mọi ca có ô nhiều dòng dừng ở "vết vẽ khác khung đã vẽ"): 15 + 3 đỏ. `area_frame_sources…` đỏ ở bước "ô cao hơn" (0 lần
chép: độ lệch ghi sau vẽ không vào mốc); `state_written_after_the_seal…` đỏ ở `text_scroll_x: hai lần ghi, một mục` (2
lần chép: phép đoán `state != painted` của `set_text_scroll_x` cũ ghi trùng khi setter chạy trước chốt bit, đúng đường
của con lăn và `text_area::respond` nếu `set_text_scroll_y`/`set_area_caret` dùng cùng phép đoán); fuzz ô nhiều dòng đỏ ở
seed 0 bước 19 (nhịp nháy: "lệnh vẽ đổi, hình học không đổi, thiếu PAINT" trên ô). `a_failed_paint_drops_the_painted_area_frames`
và `an_area_drawn_from_a_stale_layout…` xanh ngay (đường lỗi đã đúng sau merge; chúng giết N3, N7–N9).

### Chạy lại M1–M34, N1–N9 và mutation mới (Codex u-r2-r5)

`mutate.py` thêm N10–N13 (mẫu cũ không đổi: cả 47 khớp đúng một chỗ, kiểm trước bằng script đếm chỉ đọc), `run.sh` thêm
`paint::tests` vào bộ lọc; bản sao `git archive` ngoài worktree của mã `143c3b0`, trên home1. Bản gốc trước và sau loạt
chạy: 32 + 1 test xanh. M1–M34, N1–N9: 42 **bị giết**, mỗi cái bởi ít nhất các test ở các bảng trên (thêm
`area_horizontal_scroll…` ở M2, M4, M6, M14, M17, M33, M34, N2, N7, N9, và `drop_sampling…` ở phần lớn các mutation mà
fuzz cây ngẫu nhiên bắt, vì test đó chạy `check` trên bốn seed); M30 sống (tương đương, như trên). Mới:

| Mutation | Test đỏ |
|---|---|
| N10 (#3) `AreaFrame::differs_outside_state` bỏ riêng độ lệch ngang (`scroll_x`) | `area_horizontal_scroll_marks_the_frame_that_paints_it` (bước "ô rộng hơn": ô chỉ `LAYOUT`) |
| N11 (#1) đời mới chỉ mang `STRUCTURE` (`new_node`: `bits: Invalidation::STRUCTURE`) | fuzz cây ngẫu nhiên, `drop_sampling…`, ca tính tay, 10k |
| N12 (#2, test) (b) lấy mẫu bằng `rng` của bộ sinh sự kiện thay vì RNG riêng của khung | `drop_sampling_keeps_the_event_sequence` |
| N13 (#6) `paint_frames` dựng painter có ghi vết (`Painter::traced`) | `paint::tests::only_paint_traced_records_a_trace` (bản build không `cfg(test)` của `--test invalidation_counts` không biên dịch được vì `traced` chỉ có khi test: lỗi của chính mutation) |

Bằng chứng "lọt trước khi sửa": N10 và N11 áp lên bản sao của `e595da5` (trước vòng này), cùng bộ lọc lib: N10 **sống**
(29/29 xanh: ca tích hợp cũ chỉ đổi độ lệch dọc); N11 chỉ bị `hand_computed_bits_match_the_adr_table` bắt, fuzz và mọi ca
qua oracle xanh (oracle chỉ đòi `STRUCTURE` ở đời mới). Sau vòng này N11 bị fuzz bắt qua phép kiểm `FRESH` chính xác của
`check`. N12 không áp được lên `e595da5` (chưa có RNG riêng); đó là chính lỗi cần sửa.

### Chạy lại M1–M34, N1–N13 và mutation mới (tối ưu 2026-12-15)

Mẫu của M07, M14, M25, N01, N04, N07 sửa theo mã mới (chỗ thay đổi, không đổi ý của mutation). `run.sh` thêm
`runtime::runtime_tests` vào bộ lọc, vì các test mới của bước áp nằm ở đó. Script đếm chỉ đọc xác nhận cả 56 mẫu khớp
đúng một chỗ trên mã được chạy. Mỗi lượt là một bản sao `git archive` ngoài worktree, chạy trên home1, mở đầu bằng
`cargo clippy -p macon-ui --all-targets --locked -- -D warnings`.

- `ur2opt-mut1`, mã của `4ac6ee1`: bản gốc trước và sau loạt chạy 56 + 1 test xanh. M1–M34, N1–N13: 46 bị giết, M30 sống
  (tương đương, như trên). Mới: 8/9 bị giết, **N19 sống**.
- `ur2opt-mut2`, mã của `46bd3e4` (thêm test `every_state_write_reaches_the_next_seal`): bản gốc trước và sau loạt chạy 57 + 1 test xanh. **55 bị giết**, M30 sống
  (tương đương). N19 bị giết bởi đúng một test, test mới (`every_state_write_reaches_the_next_seal`).
  Mọi mutation khác bị giết bởi ít nhất các test như ở lượt 1.

| Mutation | Test đỏ (`ur2opt-mut1`) |
|---|---|
| N14 bỏ lượt sửa sau vòng lặp khi cây cũ khác số nút (`if false && …`) | `runtime::runtime_tests::an_old_tree_of_another_size_gives_fresh_bits` |
| N15 nút không dời chỗ nhận phần tử cũ khi `pos >= i` (thay `pos == i`) | `a_moved_node_is_classified_against_its_own_old_element`, `hand_computed_bits_match_the_adr_table`, `bit_counts_of_a_10k_tree_follow_each_change` |
| N16 `has_len` đi thiếu một phần tử (`take(…)` thay `take(… + 1)`): cây cũ dài hơn coi như khớp | `an_old_tree_of_another_size_gives_fresh_bits` |
| N17 lần chép mốc đầu của một đời không tạo hộp (`None => {}`) | 19 test, gồm `state_written_after_the_seal…`, `area_frame_sources…`, `the_frame_after_a_failed_paint…`, fuzz ô nhiều dòng |
| N18 `node_mut` không bật `touched` | 21 test, gồm `text_frame_sources…`, `area_frame_sources…`, `a_failed_paint_drops_the_painted_text_frames`, fuzz ô nhiều dòng |
| N19 `set_hover_part` không bật `touched` | **không test nào** trong bộ lọc (xem dưới) |
| N20 đảo điều kiện cờ (`if !n.touched`) | 9 test, gồm `state_written_after_the_seal…`, `the_unpainted_buffer_keeps_its_capacity…`, `baselines_come_from_the_committed_frame…` |
| N21 `set_text_scroll_y` không bật `touched` | `state_written_after_the_seal…`, fuzz ô nhiều dòng |
| N22 `set_area_caret` không bật `touched` | `state_written_after_the_seal…` |

N19 **không** tương đương. `dispatch::commit_hover` ghi `hover_part` ngay trước khi vẽ. Khi con trỏ đi từ tab này sang
tab khác của cùng một thanh, thanh vẫn hover từ khung trước, nên không có `node_mut` nào bật cờ trong khung đó. Thiếu cờ
thì chốt bit bỏ qua phép so, và thanh mất `PAINT`. Bộ lọc của `run.sh` không có test nào đi đường này. Chạy N19 trên mã
của `4ac6ee1` với **cả** bộ test lib của macon-ui (`ur2opt-n19full`, `cargo test -p macon-ui --locked`): chỉ
`widgets::tabs::model_tests::random_sequences_match_the_reference_model` đỏ, và đỏ ở `debug_assert` của
`seal_frame_bits` ("state khác mốc mà không có cờ"), không ở một phép kiểm bit. (Lib đỏ nên cargo dừng trước các test tích
hợp.) Test mới `runtime::runtime_tests::every_state_write_reaches_the_next_seal` (`444af8f`) kiểm trực tiếp bất biến
"mọi đường ghi `WidgetState` làm khung kế mang bit": sau một mốc đã chép, ghi qua từng đường (`state_mut`, `set_focus`,
`set_hover`, `set_hover_part` trên nút đã hover từ khung trước, `set_scroll_offset`, `set_edit`, `set_active_item`,
`set_text_scroll_x`, `set_text_scroll_y`, `set_area_caret`), rồi đòi bit khác `NONE` ở khung kế và `NONE` ở khung sau.

## Số đo (ngân sách: classify không làm chậm dựng lại cây không đổi quá 10%)

`tests/bench_rebuild.rs` (U-R1, không sửa): `handle(RedrawRequested)` của `UiApp` thật với `FakeHost`, 100 khung mỗi loại
sau 10 khung khởi động, `--release`. TRƯỚC = `2d0653a` (`main` sau U-R1), SAU = nhánh này, cùng file bench. Ba vòng **xen
kẽ** trong một phiên home1 (vòng 1 và 3: TRƯỚC rồi SAU; vòng 2: SAU rồi TRƯỚC). Máy dùng chung, **tải 12–17** suốt lượt đo
(28 lõi), nên nhiễu lớn. p50, ms; cột "chênh" là SAU so với TRƯỚC trong cùng vòng.

| | TRƯỚC (vòng 1 / 2 / 3) | SAU (vòng 1 / 2 / 3) | chênh (vòng 1 / 2 / 3) |
|---|---|---|---|
| Keyed `rebuild_same` (10.001 widget, cây không đổi) | 33,92 / 44,33 / 45,88 | 35,76 / 43,75 / 46,51 | +5,4% / −1,3% / +1,4% |
| Flat `rebuild_same` (10.000 widget, cây không đổi) | 24,05 / 25,44 / 30,17 | 25,57 / 26,35 / 29,71 | +6,3% / +3,6% / −1,5% |
| Keyed `rebuild_churn` | 34,51 / 48,23 / 46,46 | 34,70 / 37,30 / 39,95 | (nhiễu) |
| Flat `rebuild_churn` | 24,20 / 27,99 / 31,61 | 25,19 / 27,53 / 28,69 | (nhiễu) |
| Keyed `paint` (khung chỉ vẽ) | 3,71 / 4,96 / 5,79 | 4,39 / 4,42 / 5,13 | (nhiễu) |
| Flat `paint` (khung chỉ vẽ) | 4,87 / 6,24 / 5,98 | 3,96 / 3,12 / 6,08 | (nhiễu) |

Đọc số: dựng lại cây không đổi chậm hơn **tối đa +6,3%** ở một vòng (Flat, vòng 1), các vòng khác từ −1,5% tới +5,4%:
**trong ngân sách 10% ở cả ba vòng** của cả hai hình dạng. Với tải 12–17, khác biệt giữa các vòng của cùng một bản (Keyed
TRƯỚC 33,9 → 45,9 ms) lớn hơn nhiều so với chênh TRƯỚC/SAU, nên con số chỉ đủ nói "không thấy vượt 10%", không đủ để định
lượng chi phí của phân loại. Khung chỉ vẽ giờ thêm một lượt so state O(N) (`seal_frame_bits`); số đo khung chỉ vẽ nhiễu quá
để thấy nó, ngân sách của WP không đặt cho khung này.

`node_allocs = 0` khi cây không đổi: test tất định ở trên (10.001 widget). Bước áp (từ tối ưu 2026-12-15) duyệt cây cũ và
cây mới song song với lượt (3), chỉ khi có cây cũ để so: cấp phát **hai** ngăn xếp duyệt (`vec![root]`, lớn tới số phần tử
chờ thăm lớn nhất), cộng **một** danh sách tham chiếu phần tử của cây cũ chỉ khi có nút dời chỗ; không cấp nút. (Trước tối
ưu: hai lần `runtime::preorder`, mỗi lần một danh sách và một ngăn xếp; Codex u-r2-r3 #4.) Số lần cấp
phát bộ nhớ thật không đo được (bộ cấp phát đếm cần `unsafe`, workspace `forbid`). Sau Codex u-r2-r1 #4, `ResolvedTree` không
còn giữ danh sách phần tử: đường layout lại do cuộn (`relayout`, không phân loại) **không thu thêm danh sách tham chiếu
phần tử nào để phân loại** (từ U-VIRTUAL-LIST: trừ khung cuộn phải vật chất hoá hàng mới của danh sách ảo, khung đó `apply`
với cây cũ nên có phân loại). Nhận định cũ "không cấp phát thêm gì so với trước U-R2" là **sai** (Codex u-r2-r2 #4): mọi
khung vẽ (kể cả khung layout lại do cuộn) chốt bit, và nút có state đổi được `push` vào bộ đệm `unpainted` (cùng nút có
độ lệch cuộn chữ đổi sau khi vẽ); `Vec` đó cấp phát khi thiếu dung lượng, và `commit_painted` chép state thành mốc bằng
`clone_from`. `WidgetState` dùng `Clone` dẫn xuất, nên `clone_from` là bản mặc định (`*painted = state.clone()`): nó
**không** dùng lại dung lượng của bản chụp cũ, mỗi lần chép một state có state soạn thảo (`edit`, chứa `String`) cấp phát
chuỗi mới (Codex u-r2-r4 #3: ghi chú vòng trước nói lần chép thứ hai "dùng lại dung lượng" là **sai**). Từ tối ưu
2026-12-15 bản chụp nằm trong hộp (`Node::painted: Option<Box<WidgetState>>`, `None` là state mặc định): lần chép **đầu**
của một đời cấp thêm hộp đó, các lần sau chép vào hộp. Bộ đệm
`unpainted` thì **dùng lại dung lượng** giữa các khung: `commit_painted` (vẽ thành công) và `discard_painted` (vẽ lỗi hay vẽ
trên layout cũ) đều rút nó bằng `drain(..)`, giữ dung lượng; chỉ cấp phát khi **số mục** trong một khung vượt mức cao nhất
đã có (`the_unpainted_buffer_keeps_its_capacity_across_frames`; khung không có mục nào thì không cấp phát). Mỗi nút tối đa
một mục mỗi khung (Codex u-r2-r4 #3) nhờ cờ `Node::queued`: bật khi nút được ghi mục (`seal_frame_bits` khi state khác mốc;
`queue_painted` của các setter `set_text_scroll_x`, `set_text_scroll_y`, `set_area_caret`, gọi sau khi vẽ hay trước khi
chốt bit), tắt khi mục được rút (`commit_painted`, `discard_painted`); nút đang có cờ không được ghi lần nữa. Giá: đọc và
ghi một cờ mỗi lần ghi mục (O(1), không so `WidgetState`, không cấp phát), cộng một lượt O(số mục) khi rút. (Mô tả trước
vòng u-r2-r5, "`clear` khi không chốt" và "setter so cả `WidgetState` với mốc, O(độ dài chữ)", là của mã trước u-r2-ta,
đã cũ.) Được: ô vừa sửa chữ vừa đổi độ lệch chỉ chép state một lần (`text_frame_sources…`, `area_frame_sources…` assert
đúng một lần chép, bộ đếm `painted_copies` chỉ có khi `cfg(test)`).

### Đo lại sau Codex u-r2-r1

Cùng cách đo, thêm một bench **tạm** (không commit, chỉ chép vào bản sao đo): khung chỉ layout lại do cuộn (`Scroll` rồi
`RedrawRequested`, `ScrollView` cao 600 chứa 10.000 nhãn, assert `rebuilds = 0`), 100 khung sau 10 khởi động. Ba bản:
MAIN = `2d0653a`, HEAD = `8723ae3` (U-R2 trước khi sửa), MỚI = nhánh này. Ba vòng xen kẽ trong một phiên home1 (vòng 1:
MAIN, HEAD, MỚI; vòng 2: MỚI, HEAD, MAIN; vòng 3: HEAD, MAIN, MỚI), `--release`, `--test-threads=1`. **Tải 11–20** (28 lõi).
p50, ms.

| | MAIN (1 / 2 / 3) | HEAD (1 / 2 / 3) | MỚI (1 / 2 / 3) | MỚI so MAIN | MỚI so HEAD |
|---|---|---|---|---|---|
| Flat `rebuild_same` | 26,43 / 24,76 / 38,72 | 26,56 / 28,50 / 28,87 | 23,89 / 26,15 / 22,15 | −9,6% / **+5,6%** / −42,8% | −10,0% / −8,2% / −23,3% |
| Keyed `rebuild_same` | 69,11 / 67,55 / 47,86 | 52,02 / 41,20 / 45,77 | 25,55 / 38,35 / 44,79 | −63,0% / −43,2% / −6,4% | −50,9% / −6,9% / −2,1% |
| Flat `paint` (chỉ vẽ) | 4,09 / 4,54 / 3,90 | 4,78 / 9,40 / 5,12 | 3,27 / 3,98 / 3,07 | (nhiễu) | (nhiễu) |
| Keyed `paint` (chỉ vẽ) | 9,26 / 9,94 / 6,01 | 4,87 / 5,14 / 4,81 | 2,77 / 4,40 / 5,51 | (nhiễu) | (nhiễu) |
| Chỉ layout lại (cuộn) | 31,97 / 24,11 / 22,43 | 20,51 / 24,74 / 37,87 | 21,99 / 23,11 / 24,39 | −31,2% / −4,2% / +8,7% | +7,2% / −6,6% / −35,6% |

Đọc số: `rebuild_same` của MỚI so với MAIN lớn nhất **+5,6%** (Flat, vòng 2), các ô khác âm: **trong ngân sách 10%**, ngân
sách không nới. Nhiễu (cùng một bản giữa các vòng: MAIN Keyed 47,9 → 69,1 ms; HEAD chỉ layout lại 20,5 → 37,9 ms) lớn hơn
nhiều so với mọi chênh lệch có thể có của các sửa đổi, nên các số âm **không** có nghĩa là nhanh hơn. Chi phí của #4 trên
khung chỉ layout lại (một `Vec` N con trỏ ít hơn) ước tính cỡ chục µs trên khung ~20 ms (< 0,5%): **không đo được** trên
máy này; số đo chỉ cho thấy không có hồi quy lớn. Lượt chốt mốc sau khi vẽ (`commit_painted`) chỉ duyệt các nút đã đổi
state, không thêm lượt O(N).

Lệnh: `cargo test --release --locked -p macon-ui --test bench_rebuild -- --ignored --nocapture` trong từng bản, xen kẽ.

### Đo lại sau Codex u-r2-r2

Cùng bench (`rebuild_frame_bench`, `--release`, `--test-threads=1`), bản sao `git archive` của MAIN = `2d0653a` và MỚI =
`ec6ed6e`, mỗi bản target riêng, ba vòng xen kẽ mỗi phiên (MAIN, MỚI / MỚI, MAIN / MAIN, MỚI), hai phiên home1 (28 lõi).
p50, ms; chênh = MỚI so với MAIN trong cùng vòng.

| Phiên (tải) | Flat `rebuild_same` MAIN → MỚI | Keyed `rebuild_same` MAIN → MỚI |
|---|---|---|
| 1, vòng 1 (13,9) | 15,83 → 17,00 (+7,4%) | 22,84 → 23,96 (+4,9%) |
| 1, vòng 2 (10,2) | 16,01 → 16,88 (+5,4%) | 23,48 → 23,77 (+1,3%) |
| 1, vòng 3 (7,6) | 15,77 → 16,92 (+7,3%) | 22,69 → 26,00 (**+14,6%**; cùng lần chạy, Keyed `rebuild_churn` 22,8 → 37,7 ms) |
| 2, vòng 1 (15,5) | 16,73 → 18,95 (**+13,2%**) | 31,82 → 24,65 (−22,5%) |
| 2, vòng 2 (11,5) | 15,75 → 18,50 (**+17,4%**) | 22,72 → 23,75 (+4,5%) |
| 2, vòng 3 (8,6) | 17,30 → 17,06 (−1,4%) | 23,05 → 23,98 (+4,1%) |

Khung chỉ vẽ (`paint`), MỚI so MAIN: +4,6% tới +10,5% ở phiên 1 (một lượt so state O(N) mỗi khung vẽ, đã biết).

Đọc số: **chưa khẳng định được** ngân sách 10%. Trung vị sáu vòng: Flat +7,3%, Keyed +4,3%; phiên 1 (tải thấp hơn) cho
Flat +5,4% tới +7,4%, khớp các lần đo trước (+5,6%, +6,3%); nhưng 3/12 ô vượt 10% (+13,2%, +17,4% ở phiên 2; +14,6% ở
vòng mà `rebuild_churn` của cùng bản nhảy +65%, dấu hiệu nhiễu). Một phiên thứ ba có thêm bản `f49f5df` (U-R2 trước vòng
này) để tách chi phí của vòng này **không dùng được**: cùng một bản dao động 17 → 52 ms giữa các vòng (tải 9–18). Thay đổi
của vòng này trên đường dựng lại là O(1) mỗi khung (chép một `LaidOutEnv` khi áp layout, so vài trường khi chốt bit),
nên phần chênh so với MAIN là chi phí của U-R2 nói chung (phân loại + chốt bit), không phải của vòng này; điều đó là lập
luận, chưa đo được trên máy này.

### Nợ: đo lại ngân sách trên máy rảnh (Codex u-r2-r3 #2)

Ngân sách `rebuild_same` ≤ +10% so với `main` **chưa đạt được bằng số đo**: không tuyên bố đạt, không nới ngân sách. Máy
đo hiện có (home1, dùng chung) luôn tải (7–20 trên 28 lõi ở các lượt đo trước), nên PM quyết **không** đo lại ở vòng này mà ghi thành nợ, theo
dõi cùng các số đo cần lặp lại của U-R1 ở issue macon-ui #36. Vòng u-r2-r3 chỉ thêm một phép so `tag` mỗi nút khi focus
cửa sổ đổi (không ở khung dựng lại cây không đổi), nên không đổi phép đo cần làm. Vòng u-r2-r4 thêm một phép đọc cờ
`layout_stale` mỗi khung và một phép so state khi độ lệch cuộn chữ đổi (không ở khung dựng lại cây không đổi), nên cũng
không đổi phép đo; MỚI khi đo lại là commit mã cuối của nhánh lúc đó. Từ vòng u-r2-ta, đường dựng lại và chốt bit có
thêm phần tích hợp `TextArea` (khung vùng, `Node::queued`), nên `a580a9a` **không** còn là bản để đo: đo bản ghim ở dưới.
Vòng u-r2-r5 chỉ sửa test và ghi chú, cộng vết vẽ của `paint` chỉ có khi `cfg(test)` (không có trong bản `--release` của
bench).

Ngân sách **CHƯA chứng minh**; đo lại trên máy rảnh là **điều kiện MỞ U-R3** (issue macon-ui #36). Ngoại lệ merge do chủ
dự án quyết. Sau tối ưu 2026-12-15 vẫn **chưa** chứng minh theo tiêu chí này: Flat trung vị +7,1 % ở cả hai lượt sạch,
nhưng 2/48 vòng vượt +10 %. Lề PM đặt (≤ +6 %, 0/48) cũng chưa đạt; xem "Tối ưu `rebuild_same`". Sau opt2 (lối tắt
`classify`, `8367f78`) và cách đo opt2 (PM duyệt, đăng ký trước): **`8367f78` so với `7b10219`** được Flat +5,2 % ở cả hai
lượt, 0/48 vòng sạch > +10 %, tức **đạt lề** theo quy tắc đó ("Lượt đo cuối (opt2)"). Số đó là của đúng cặp SHA này. Bản
mã cuối (`5c7b991`) đo riêng, một lượt 12 vòng sạch: Flat +4,7 %, 0/12, cũng đạt ("Đo bản mã cuối"). Việc coi đó là trả nợ ngân sách và mở U-R3 là của PM.

Cách đo lại (máy không có tiến trình nặng khác; ghi `cat /proc/loadavg` trước mỗi vòng):

- Bản: MAIN = `987e995` (`main` đã merge vào nhánh ở `847dc1b`, gốc chung hiện tại; `2d0653a` của các lượt đo trước
  không có `TextArea` của PR #39 nên chênh với nó gồm cả PR đó), MỚI = `5c7b991` (bản mã cuối; trước đó `8367f78`, `143c3b0`; ghi SHA của **commit mã cuối**, không phải commit tài
  liệu: commit cuối của nhánh chạm `crates/`; các commit sau nó chỉ sửa ghi chú này. Nhánh có thêm commit mã thì cập
  nhật SHA này). Mỗi bản là một bản sao `git archive <commit>` riêng, **target riêng** (không dùng chung
  `CARGO_TARGET_DIR`: bản sao `git archive` mang mtime của commit, target chung có thể chạy nhầm binary cũ).
- Lệnh, trong gốc từng bản sao, sau một lần `--no-run` để biên dịch:
  `cargo test --release --locked -p macon-ui --test bench_rebuild -- --ignored --nocapture --test-threads=1 rebuild_frame_bench`
- Ba vòng xen kẽ: (MAIN, MỚI), (MỚI, MAIN), (MAIN, MỚI). Đọc p50 của Flat và Keyed `rebuild_same`.
- Tiêu chí: chênh MỚI so với MAIN trong **cùng vòng** ≤ +10% ở mọi vòng, cả Flat lẫn Keyed. Vòng nào vượt thì ghi số và tải,
  không bỏ vòng.

### Đo lại trên máy yên (2026-12-15)

Lượt đo trả nợ ở trên (issue macon-ui #36), sau khi merge `main` (`67f38c7`) vào nhánh. **Kết quả: ngân sách vẫn CHƯA
chứng minh** theo tiêu chí ghi ở mục nợ ("≤ +10 % ở **mọi** vòng"): 47/48 vòng của hai lượt sạch đạt, **một vòng Flat
`rebuild_same` +10,4 %**; trung vị theo cặp +9,5 % (Flat) và +6,9 % (Keyed). Flat nằm trong 8,8–9,9 % ở 46/48 vòng (một
vòng +0,9 % vì B chậm bất thường), tức chỉ cách ngưỡng 0,1–1,2 điểm phần trăm. Ngân sách không nới; phân tích theo pha và đề xuất sửa ở dưới.

Cách đo:

- Bản: A = nhánh đã merge, mã của `b46a6c0` (`b764550` + ghi chú; commit sau, `25be8d3`, chỉ sửa mã `cfg(test)`, không
  có trong bản `--release` của bench), B = `origin/main` = `67f38c7`. Mỗi bản là bản sao `git archive` riêng (ngoài
  worktree), mọi tệp `touch` sau khi giải nén, **target riêng**.
- Bench: `tests/bench_rebuild.rs` (`rebuild_frame_bench`, như các lượt trước), **cộng p99**: trong cả hai bản sao (giống
  hệt nhau, không commit) `run` trả thêm `percentile(&samples, 0.99)` và dòng in có `p99=`; lấy mẫu và đo giờ không đổi
  (100 khung sau 10 khởi động, nên p99 là mẫu chậm thứ hai). Cùng lượt, bench rẻ hơn có sẵn của `main`:
  `tests/bench_list_frames.rs` (U-LIST-MEASURE: khung không đổi, cuộn, dựng lại cây chỉ nhãn; 400 mẫu, có p99).
- Lệnh mỗi lần chạy, trong gốc bản sao: `taskset -c 5 cargo test --release --locked -p macon-ui --test bench_rebuild --
  --ignored --nocapture --test-threads=1 rebuild_frame_bench` (và `--test bench_list_frames ... bench_list_frames`). Mỗi
  lượt remote-check: biên dịch cả hai bản (`--no-run`), chờ tải 1 phút < 0,30, rồi **24 vòng ABBA** của
  `rebuild_frame_bench` (vòng chẵn A rồi B, vòng lẻ B rồi A) và 4 vòng ABBA của `bench_list_frames`. Chuỗi lệnh của lượt:
  `uptime && bash bench.sh && uptime`; script ghi `/proc/loadavg` trước và sau **mỗi** lần chạy.
- Tải do chính bench: bench chạy một luồng, chạy liền thì tải 1 phút tự tiến tới 1,0. Để tiêu chí "tải 1 phút < 1,0 suốt
  lượt" đo được tải của máy chứ không phải của bench, sau mỗi lần chạy script nghỉ 1,2 lần thời gian chạy. Tiêu chí áp cho
  phần đo (từ "bắt đầu đo" tới `uptime` cuối); bước biên dịch (`-j 8`) đẩy tải lên rồi được chờ tan trước khi đo.
- Máy: home1, 28 lõi, Linux 5.15, không phiên người dùng nào (`0 users`).

| Lượt | Giờ home1 | `uptime` đầu chuỗi (trước biên dịch) | Lúc bắt đầu đo | Tải 1 phút suốt phần đo (min … max, 113 mẫu) | `uptime` cuối | Dùng? |
|---|---|---|---|---|---|---|
| `ur2rb-bench1` | 23:12 → 23:56 | 1,72 / 1,98 / 1,56 (dư của lượt mutation vừa xong) | 0,28 / 2,27 / 2,05 | 0,19 … 0,81 | 0,28 / 0,43 / 0,61 | có |
| `ur2rb-bench2` | 23:56 → 00:40 | 0,20 / 0,40 / 0,59 | 0,23 / 1,79 / 1,42 | 0,19 … 0,83 | 0,31 / 0,45 / 0,56 | có |

Không lượt nào bị loại. Hai lượt chạy tuần tự (lượt 2 bắt đầu sau khi lượt 1 trả `REMOTE_EXIT=0`).

`rebuild_frame_bench`, ms; "A so B" là trung vị qua các vòng của chênh **theo cặp** (A so với B trong cùng vòng); "dải"
là chênh p50 thấp nhất và cao nhất của từng vòng.

| Lượt | Tình huống | A p50 / p95 / p99 (trung vị) | B p50 / p95 / p99 (trung vị) | A so B, p50 / p95 / p99 | vòng A chậm hơn (p50) | vòng > +10 % (p50) | dải p50 |
|---|---|---:|---:|---:|---:|---:|---:|
| 1 | Flat `rebuild_same` | 17,241 / 17,998 / 20,967 | 15,729 / 16,416 / 18,012 | **+9,6 / +11,6 / +12,6 %** | 24/24 | **1/24** | +0,9 … **+10,4 %** |
| 1 | Keyed `rebuild_same` | 24,520 / 25,516 / 29,361 | 22,949 / 23,851 / 27,486 | +6,9 / +6,8 / +7,4 % | 24/24 | 0/24 | +4,9 … +7,4 % |
| 1 | Flat `rebuild_churn` | 17,571 / 18,662 / 21,005 | 16,109 / 16,794 / 18,332 | +9,0 / +10,4 / +12,6 % | 24/24 | 2/24 | +7,7 … +10,4 % |
| 1 | Keyed `rebuild_churn` | 24,563 / 25,508 / 29,100 | 23,014 / 24,098 / 27,630 | +6,7 / +5,4 / +5,4 % | 24/24 | 0/24 | +4,8 … +8,1 % |
| 1 | Flat `paint` (chỉ vẽ) | 3,346 / 3,502 / 3,571 | 3,236 / 3,381 / 3,481 | +3,4 / +4,3 / +5,2 % | 22/24 | 0/24 | −0,4 … +8,5 % |
| 1 | Keyed `paint` (chỉ vẽ) | 2,538 / 2,633 / 2,679 | 2,360 / 2,436 / 2,527 | +8,0 / +8,9 / +7,3 % | 24/24 | 1/24 | +4,5 … +10,2 % |
| 2 | Flat `rebuild_same` | 17,246 / 17,912 / 20,626 | 15,742 / 16,266 / 16,714 | **+9,5 / +9,9 / +10,3 %** | 24/24 | 0/24 | +8,8 … +9,9 % |
| 2 | Keyed `rebuild_same` | 24,547 / 25,557 / 29,259 | 22,968 / 23,880 / 27,634 | +6,9 / +7,1 / +5,1 % | 24/24 | 0/24 | +6,4 … +7,8 % |
| 2 | Flat `rebuild_churn` | 17,514 / 18,767 / 20,983 | 16,193 / 16,842 / 17,518 | +8,6 / +11,3 / +10,4 % | 24/24 | 3/24 | +7,5 … +11,2 % |
| 2 | Keyed `rebuild_churn` | 24,601 / 25,452 / 28,514 | 23,050 / 23,991 / 27,811 | +6,8 / +5,5 / +2,5 % | 24/24 | 0/24 | +6,3 … +7,3 % |
| 2 | Flat `paint` (chỉ vẽ) | 3,345 / 3,471 / 3,573 | 3,238 / 3,370 / 3,427 | +3,1 / +2,9 / +2,8 % | 23/24 | 0/24 | +0,0 … +8,7 % |
| 2 | Keyed `paint` (chỉ vẽ) | 2,538 / 2,608 / 2,681 | 2,413 / 2,492 / 2,537 | +5,8 / +5,7 / +7,1 % | 23/24 | 3/24 | −0,0 … +13,5 % |

Gộp 48 vòng của hai lượt: Flat `rebuild_same` p50 / p95 / p99 trung vị **+9,5 / +10,6 / +11,6 %**, p50 > +10 % ở **1/48**
vòng (lượt 1, vòng 8: +10,4 %), p95 > +10 % ở 25/48, p99 > +10 % ở 25/48; Keyed `rebuild_same` +6,9 / +6,8 / +6,7 %,
p50 > +10 % ở 0/48 (p95: 14/48, p99: 16/48). Chênh p50 từng vòng của Flat (lượt 1): +9,8 +9,5 +9,8 +9,6 +9,8 +0,9 +9,6 +9,5
**+10,4** +9,7 +9,7 +9,3 +9,5 +9,8 +9,8 +9,3 +9,6 +9,5 +9,5 +9,5 +9,8 +9,7 +9,3 +9,5; (lượt 2): +9,9 +9,9 +9,3 +9,4 +9,4
+9,4 +9,5 +9,4 +9,5 +9,6 +9,4 +8,8 +9,9 +9,1 +9,8 +9,7 +9,3 +9,3 +9,3 +9,6 +9,8 +9,4 +9,6 +9,8. Máy yên nên chênh rất
đều (dải 8,8–10,4 % trừ một vòng B chậm bất thường ở lượt 1): con số **là chi phí thật**, không phải nhiễu; các lượt cũ
trên máy tải (+13,2 %, +17,4 %, +14,6 %) là nhiễu, nhưng chi phí thật nằm ngay dưới ngưỡng.

`bench_list_frames` (4 vòng mỗi lượt, p50 / p95 / p99 trung vị theo cặp, A so B): lượt 1: không đổi +3,1 / +2,6 / +2,8 %
(A 3,175 ms, B 3,080 ms), cuộn +1,8 / +2,1 / +1,1 % (69,5 / 68,4 ms), dựng lại cây chỉ nhãn +2,4 / +3,2 / +0,3 %
(82,3 / 80,6 ms); lượt 2: +2,8 / +2,3 / +3,4 %, +0,2 / +1,2 / −0,9 %, +0,8 / +0,1 / −0,4 %. Không vòng nào > +10 %.

#### Theo pha (lượt `ur2rb-ladder1`)

Để biết phần chênh nằm ở đâu, một lượt riêng (00:40 → 01:01 giờ home1, tải 1 phút 0,29 … 0,68 suốt phần đo, 66 mẫu) đo
bốn bản theo hình vuông Latin, 8 vòng (mỗi bản một lần mỗi vòng, vị trí đổi), cùng script, `taskset -c 5`, nghỉ giữa các
lần chạy: A; **C** = A nhưng `classify(before, after)` trong `UiRuntime::apply` thay bằng `Invalidation::NONE` (cây không
đổi nên `classify` vốn trả `NONE`: cùng kết quả, bớt đúng lời gọi); **P** = C và không thu hai danh sách `preorder` (mọi
nút giữ đời nhận `NONE`); B. C và P chỉ có trong bản sao đo. Chênh là trung vị theo vòng của hiệu p50 (ms):

| Tình huống | A − B (tổng) | A − C: `classify` | C − P: hai lượt `preorder` | P − B: phần còn lại của U-R2 |
|---|---:|---:|---:|---:|
| Flat `rebuild_same` (B 15,764 ms) | +1,467 (+9,2 %) | +0,467 (32 %) | +0,380 (26 %) | +0,621 (42 %) |
| Keyed `rebuild_same` (B 22,955 ms) | +1,611 (+6,9 %) | +0,622 (39 %) | +0,281 (17 %) | +0,671 (42 %) |
| Flat `paint` (chỉ vẽ, B 3,243 ms) | +0,165 | (+0,075) | (+0,098) | (+0,090) |
| Keyed `paint` (chỉ vẽ, B 2,353 ms) | +0,186 | (+0,014) | (−0,114) | (+0,276) |

Khung chỉ vẽ không đi qua `apply`, nên A, C, P **cùng mã** ở đó: hiệu giữa chúng (trong ngoặc, tới ±0,11 ms) là nhiễu do
bố trí mã của từng bản build; mỗi ô của hàng dựng lại có sai số cỡ đó. Cùng lượt, `invalidation::tests::classify_cost_bench`
(bản A, `--release`, lõi 5): `classify` cây không đổi 58,1 ns/nút (phẳng, 10.000 nút) và 63,6 ns/nút (hàng, 9.997 cặp),
tức 0,58 và 0,64 ms mỗi lần dựng lại, khớp A − C (0,47 và 0,62 ms).

Đọc số (Flat, nơi sát ngưỡng): ~1,47 ms thêm mỗi khung dựng lại = **`classify` ~0,47 ms** (gọi trên 10.000 cặp, ~47 ns
mỗi cặp trong đường ống) + **hai lượt `preorder` ~0,38 ms** (duyệt cây cũ và cây mới, cấp hai `Vec` 10.000 con trỏ cộng
ngăn xếp duyệt) + **~0,62 ms còn lại**. Phần còn lại có ~0,1–0,17 ms chung với khung chỉ vẽ (A − B của `paint`: chốt bit
`seal_frame_bits` so `WidgetState` với mốc ở mọi nút và đếm bit), phần kia chỉ ở khung dựng lại; lượt này **không tách
tiếp** được nó. Ứng viên (chưa đo riêng): `Node` lớn hơn (thêm `pos`, `bits`, `bits_frame`, `painted: WidgetState`,
`queued`) làm mọi lượt duyệt arena của đường dựng lại (`apply`, gán `pos`, `mark`) đụng nhiều bộ nhớ hơn, và `mark` mỗi nút.

#### Đề xuất sửa (PM chọn 1 và 3, đã làm: xem "Tối ưu `rebuild_same`"; ngân sách không nới)

1. **Bỏ hai lượt `preorder` trên đường dựng lại** (~0,3–0,4 ms, ~2–2,5 điểm phần trăm): so cây cũ và cây mới bằng một
   lượt duyệt **song song** theo thứ tự duyệt trước khi cấu trúc khớp (cùng số nút, cùng loại ở từng vị trí, điều `apply`
   đã kiểm), không thu danh sách; chỉ rơi về đường hiện tại khi lệch. Hoặc để `ResolvedTree::resolve` ghi phần tử của
   cây **mới** trong lượt duyệt nó vốn có, chỉ khi có cây cũ (đường dựng lại; đường layout lại do cuộn không trả giá này,
   giữ được kết luận Codex u-r2-r1 #4). Ước lượng sau sửa: Flat ~+7 %.
2. **Giảm giá `classify` cho nút không đổi** (~0,47 ms): so trường rẻ, hay đổi nhất trước (chữ, khoá) và thoát sớm khi
   khác; với cây không đổi vẫn phải so hết, nên mức lợi phải đo bằng `classify_cost_bench` trước khi làm.
3. **Phần còn lại** (~0,5–0,6 ms): đo riêng trước (một biến thể bản sao bỏ `seal_frame_bits`, một biến thể chuyển
   `painted` ra bảng bên cạnh để `Node` nhỏ lại); nếu đúng là cỡ `Node`, giữ bản chụp `painted` ngoài `Node` (chỉ cho nút
   có state khác mặc định) hay thay so bản chụp bằng cờ do setter bật (H5, đã ghi là việc của U-R3).

Đề xuất 1 một mình đủ đưa Flat xuống dưới ngưỡng với biên ~3 điểm; cần một lượt đo lại cùng cách sau khi sửa. Quyết định
làm ở U-R2 hay đầu U-R3 là của PM.

### Tối ưu `rebuild_same` (2026-12-15)

PM quyết: không nới ngân sách; làm đề xuất 1 và 3 trong U-R2. Mục tiêu lề: Flat `rebuild_same` p50 trung vị **≤ +6 %** so
với `main` và **0/48 vòng > +10 %** qua hai lượt sạch; p95/p99 ghi lại, mục tiêu ≤ +10 %. **Kết quả của vòng này: CHƯA đạt lề** (vòng opt2 sau đó đạt: "Lượt đo cuối (opt2)"; số của vòng này ở
"Lượt sạch sau tối ưu"). Flat p50 trung vị giảm từ +9,5 % xuống **+7,1 %** ở cả hai lượt sạch. Mỗi lượt có một vòng
vượt +10 % (2/48), cả hai do "chế độ chậm" của tiến trình đo; chế độ này gặp ở cả hai bản.

Ba commit mã, mỗi commit một ý. Số là trung vị theo vòng của hiệu p50 so với commit trước, trong cùng một lượt đo; trong
ngoặc là số vòng commit này nhanh hơn:

| Commit | Thay đổi | Flat `rebuild_same` | Keyed `rebuild_same` | Flat `paint` | Lượt |
|---|---|---:|---:|---:|---|
| `8adc682` | Bỏ hai lượt `preorder`: duyệt cây cũ và mới song song với lượt (3) (Phạm vi, mục 2) | −0,111 ms (10/10) | −0,198 ms (9/10) | +0,005 ms (4/10) | ladder1 |
| `9cec4cc` | Mốc `painted` vào hộp (`Option<Box<WidgetState>>`): `size_of::<Node>()` **584 → 344 B** (`main`: 312 B; `WidgetState`: 248 B) | −0,197 ms (8/10) | −0,385 ms (10/10) | +0,038 ms (4/10) | ladder1 |
| `4ac6ee1` | Chốt bit chỉ so state của nút có cờ `Node::touched` ("Quyết định") | −0,082 ms (10/12) | −0,105 ms (9/12) | −0,040 ms (8/12) | ladder4 |

`size_of` in bằng test CPU `a_node_holds_one_widget_state` (`--nocapture`). Test này assert `Node` nhỏ hơn hai
`WidgetState`, nên bản chụp thứ hai không thể quay lại `Node` mà không đỏ test.

Lợi của commit 1 nhỏ hơn ước lượng (0,38 ms). Ước lượng là C − P của "Theo pha", tức bỏ hẳn việc duyệt hai cây. Cách
mới vẫn duyệt hai cây; nó chỉ bỏ hai danh sách. Bất biến cũ "cây cũ khác số nút thì mọi nút `FRESH`" vẫn giữ, nhưng nay được
sửa **sau** vòng lặp. Nó dựa vào điều mới: `classify` chỉ trả bit trong `FRESH`. Điều đó có `debug_assert` và test
`an_old_tree_of_another_size_gives_fresh_bits`.

Các biến thể đo rồi bỏ. Chúng chỉ có trong bản sao đo, không commit. Hai biến thể "cận trên" sai ngữ nghĩa và chỉ dùng
để biết trần của lợi:

| Biến thể (so với `9cec4cc`) | Flat `rebuild_same` | Keyed `rebuild_same` | Flat `paint` | Quyết định |
|---|---:|---:|---:|---|
| N2: `Node` và `Slot` `repr(C)`, trường nóng của đường dựng lại đứng đầu (ladder1) | −0,077 ms (7/10) | −0,030 ms (6/10) | +0,001 ms | bỏ: không phân biệt được với nhiễu |
| R: `ResolvedTree` giữ phần tử cây mới khi có cây cũ, `apply` không duyệt cây mới (ladder2) | −0,015 ms (6/10) | +0,087 ms (3/10) | +0,021 ms | bỏ: không lợi |
| S, cận trên: `seal_frame_bits` không duyệt nút nào (ladder2) | −0,235 ms (10/10) | −0,216 ms (10/10) | −0,209 ms | chỉ đo |
| C, cận trên: `classify` thay bằng `NONE` (ladder2) | −0,608 ms (10/10) | −0,375 ms (9/10) | −0,030 ms | chỉ đo |

Cách đo các lượt so commit: `rebuild_frame_bench` (có thêm p99 như trên), mỗi bản là bản sao `git archive` riêng với
target riêng. Mỗi vòng chạy mỗi bản một lần theo hình vuông Latin, `taskset -c 5`, nghỉ 1,2 lần thời gian chạy sau mỗi lần.
Script ghi `/proc/loadavg` trước và sau mỗi lần chạy.

- `ur2opt-ladder1`: 5 bản (`09e25a0`, `8adc682`, `9cec4cc`, N2, B = `67f38c7`), 10 vòng, đo từ 01:43 giờ home1, tải 1 phút
  0,24 … 0,72 (101 mẫu).
- `ur2opt-ladder2`: 5 bản (`9cec4cc`, R, S, C, B), 10 vòng, đo từ 02:15, tải 0,28 … 0,72 (101 mẫu).
- `ur2opt-ladder4`: 3 bản (`9cec4cc`, `4ac6ee1`, B), 12 vòng, đo 05:14 → 05:58. Mỗi lần chạy chờ tải 1 phút < 0,30 trước
  khi bắt đầu. Tải 0,25 … 0,64 (73 mẫu), 12/12 vòng sạch.

Hai lượt trước ladder4 (`ur2opt-ladder3`, `-ladder3b`) đo cùng ba bản nhưng **không** chờ tải trước từng lần chạy. Máy
nhận tải ngoài từng đợt, tới 6,75, nên chỉ còn 8 vòng có tải < 1,0. Các vòng đó cho `4ac6ee1` − `9cec4cc` = −0,368 ms,
nhưng số này **lệch**: bản `9cec4cc` hay rơi vào lần chạy ngay sau một đợt tải. Bỏ hai lượt đó; ladder4 thay chúng.

#### Lượt sạch sau tối ưu

Cách đo như "Đo lại trên máy yên", với hai điểm khác:

- A là mã của `4ac6ee1`. Các commit sau chỉ thêm một test trong `cfg(test)` (`444af8f`, không có trong bản `--release`
  của bench) và sinh lại `docs/CODEMAP.*`. B = `67f38c7`.
- Trước **mỗi** lần chạy, script chờ tải 1 phút < 0,30. Vòng có một mẫu tải ≥ 1,0 bị loại. Script chạy tới khi đủ 24
  vòng sạch, tối đa 44 vòng, rồi chạy 4 vòng `bench_list_frames`.

| Lượt | Giờ home1 | Vòng | Tải 1 phút lúc đo (min … max) | Tải ở vòng sạch (max) |
|---|---|---|---|---|
| `ur2opt-final1` | 03:46 → 05:03 | 25; vòng 1 bị loại (tải 2,19); 24 sạch | 0,20 … 7,52 (117 mẫu; 7,52 sau vòng list cuối) | 0,50 |
| `ur2opt-final2` | đo từ 06:28 | 26; vòng 23 và 24 bị loại (tải 7,62 và 2,78); 24 sạch | 0,24 … 7,62 (104 mẫu, phần `rebuild_frame_bench`) | 0,77 (vòng cuối; các vòng khác ≤ 0,54) |

Lượt 2 chờ tải ngoài trước khi đo: tải 4,20 lúc bắt đầu chuỗi, và chờ quá 10 phút trước lần chạy đầu (tải 0,64 lúc bắt
đầu đo). Bộ chạy cục bộ của `remote-check` dừng ở giới hạn 2 giờ trong vòng list thứ 3, nên log không có `uptime` cuối
và `REMOTE_EXIT`. Phần `rebuild_frame_bench` đã đủ 24 vòng sạch trước đó.

`rebuild_frame_bench`, 24 vòng sạch mỗi lượt (ms; "A so B" là trung vị của chênh theo cặp trong cùng vòng):

| Lượt | Tình huống | A p50 / p95 / p99 | B p50 / p95 / p99 | A so B, p50 / p95 / p99 | vòng A chậm hơn | vòng > +10 % (p50) | dải p50 |
|---|---|---:|---:|---:|---:|---:|---:|
| 1 | Flat `rebuild_same` | 16,883 / 17,655 / 19,436 | 15,770 / 16,418 / 18,130 | **+7,1 / +6,3 / +6,2 %** | 24/24 | **1/24** | +3,0 … +15,9 % |
| 1 | Keyed `rebuild_same` | 23,848 / 24,999 / 28,489 | 22,998 / 23,977 / 27,297 | +3,9 / +3,2 / +4,6 % | 22/24 | 0/24 | −3,6 … +4,9 % |
| 1 | Flat `rebuild_churn` | 17,328 / 18,535 / 19,565 | 16,199 / 17,236 / 18,886 | +7,3 / +7,7 / +8,6 % | 23/24 | 2/24 | −0,1 … +11,5 % |
| 1 | Keyed `rebuild_churn` | 23,980 / 25,040 / 28,393 | 23,055 / 24,168 / 27,294 | +4,2 / +3,5 / +3,1 % | 24/24 | 0/24 | +2,6 … +5,6 % |
| 1 | Flat `paint` (chỉ vẽ) | 3,286 / 3,433 / 3,524 | 3,238 / 3,390 / 3,487 | +1,5 / +1,4 / +0,3 % | 19/24 | 0/24 | −9,1 … +6,9 % |
| 1 | Keyed `paint` (chỉ vẽ) | 2,392 / 2,539 / 2,631 | 2,422 / 2,503 / 2,594 | +0,4 / +1,9 / +0,7 % | 13/24 | 0/24 | −9,6 … +7,6 % |
| 2 | Flat `rebuild_same` | 16,876 / 17,619 / 18,386 | 15,759 / 16,504 / 18,397 | **+7,1 / +6,5 / +6,0 %** | 22/24 | **1/24** | −0,8 … +11,8 % |
| 2 | Keyed `rebuild_same` | 23,856 / 25,178 / 28,849 | 22,996 / 23,962 / 27,475 | +3,7 / +4,0 / +3,9 % | 24/24 | 0/24 | +2,9 … +7,1 % |
| 2 | Flat `rebuild_churn` | 17,401 / 18,643 / 20,915 | 16,144 / 16,932 / 18,322 | +7,8 / +10,0 / +10,7 % | 24/24 | 3/24 | +5,8 … +12,4 % |
| 2 | Keyed `rebuild_churn` | 23,962 / 25,123 / 29,234 | 23,034 / 23,921 / 26,898 | +4,1 / +5,1 / +8,7 % | 24/24 | 0/24 | +2,7 … +6,7 % |
| 2 | Flat `paint` (chỉ vẽ) | 3,288 / 3,467 / 3,623 | 3,247 / 3,395 / 3,506 | +1,7 / +0,8 / +2,8 % | 19/24 | 0/24 | −2,8 … +8,4 % |
| 2 | Keyed `paint` (chỉ vẽ) | 2,397 / 2,562 / 2,651 | 2,387 / 2,463 / 2,546 | +3,0 / +3,9 / +3,9 % | 17/24 | 1/24 | −3,8 … +11,9 % |

Flat `rebuild_same` theo từng vòng sạch (A so B, %):

- Lượt 1, p50: +8,4 **+15,9** +7,3 +6,8 +6,8 +6,4 +6,9 +7,5 +6,7 +6,1 +7,3 +3,0 +6,0 +7,4 +7,2 +6,7 +7,1 +7,2 +7,2
  +7,3 +6,8 +7,2 +7,0 +7,3
- Lượt 1, p95: +17,7 +15,8 +13,8 +3,4 +3,1 +1,4 +6,3 +2,8 −0,6 +4,0 +5,1 −4,7 +9,4 +9,9 +8,6 +2,9 +12,1 +15,8 +8,7
  +6,4 −1,5 +7,1 +3,7 +7,8
- Lượt 1, p99: +24,3 +15,4 +16,9 −14,1 −11,1 +0,1 +14,7 −0,3 +2,4 −11,3 +5,0 +8,0 +3,9 +23,2 +24,8 −8,4 +12,7 +22,5
  +20,1 +4,9 −13,9 +7,4 +4,3 +10,7
- Lượt 2, p50: +7,2 +8,0 +6,6 +7,2 +7,0 +8,4 +8,9 −0,7 +7,0 +7,1 +7,6 +7,1 +6,8 +7,1 +6,9 +7,4 +7,2 +6,6 +4,9 +6,9
  −0,8 +7,1 +7,0 **+11,8**
- Lượt 2, p95: +12,1 +9,8 −0,4 +11,5 +3,1 −6,3 +17,2 +6,5 +6,9 +6,4 +21,1 +8,2 −4,9 +7,3 +5,3 +16,0 +6,4 +3,4 +7,8
  +4,3 −2,6 +3,6 +6,3 +14,0
- Lượt 2, p99: +12,1 +9,0 +3,8 +21,3 −10,9 −11,3 +30,6 +6,6 +2,8 +5,5 +3,6 +24,3 −12,4 +7,1 +10,7 +18,4 +0,3 −9,7
  +16,2 −5,9 −10,1 −9,7 +8,0 +15,0

Gộp 48 vòng của hai lượt, Flat `rebuild_same`: p50 trung vị +7,1 %, **2/48** vòng > +10 %. p95 và p99 trung vị của
từng lượt (+6,3 / +6,2 % và +6,5 / +6,0 %) dưới mục tiêu +10 %, nhưng theo từng vòng p95 vượt +10 % ở 11/48 vòng và
p99 ở 18/48 vòng (trước tối ưu: 25/48 và 25/48). p99 là mẫu chậm thứ hai của 100 khung, nên nhiễu lớn theo vòng.
Keyed `rebuild_same`: +3,9 và +3,7 %, 0/48.

`bench_list_frames`, lượt 1: vòng 1 và 3 bị tải ngoài (tải sau lần chạy 2,49 và 7,52). Hai vòng sạch (0 và 2), p50 A so
B: không đổi −3,1 / −3,3 %, cuộn −0,2 / +2,3 %, dựng lại cây chỉ nhãn −0,0 / +3,9 %. Lượt 2: chỉ vòng 0 sạch (vòng 1: A
chạy ở tải 2,05 → 6,25; vòng 2 không xong): không đổi −4,2 %, cuộn −1,5 %, dựng lại cây chỉ nhãn −1,2 %. Không vòng
sạch nào > +10 %.

Đọc số:

- Hai vòng > +10 % (lượt 1: +15,9 %; lượt 2: +11,8 %) đều do **A** rơi vào "chế độ chậm" của cả một tiến trình: A =
  18,26 và 17,59 ms, trong khi A thường ≈ 16,9 ms; B của hai vòng đó bình thường. (Vòng +11,8 % là vòng sạch cuối của
  lượt 2, ngay sau hai vòng bị loại vì tải; tải tối đa của vòng là 0,77, nên không loại trừ được ảnh hưởng của tải còn sót.) Chế độ
  này **cũng gặp ở B**: lượt 2,
  vòng có chênh −0,7 % và −0,8 % là B = 17,06 và 17,01 ms (B thường ≈ 15,76 ms), tức chậm thêm khoảng 1,2–1,3 ms (≈ +8 %).
  Tải lúc các lần chạy đó 0,25 … 0,29. Vậy đây là nhiễu theo tiến trình, chung cho cả hai bản, không phải chi phí riêng
  của U-R2. Nguyên nhân **chưa tìm được**; bố trí trang vật lý hay xung đột cache chỉ là phỏng đoán, chưa kiểm.
- Hệ quả cho tiêu chí "0 vòng > +10 %": với A ở +7 %, mỗi lần A rơi vào chế độ chậm (+8 %) là một vòng vượt +10 %.
  Cách đo hiện tại (một tiến trình mỗi bản mỗi vòng) chỉ đạt tiêu chí đó một cách chắc chắn khi chi phí thật dưới
  khoảng +2 %, hoặc khi cách đo tách được chế độ này (ví dụ nhiều tiến trình mỗi vòng). Đây là nhận định từ số đo, không
  phải đề xuất nới ngân sách.
- Bỏ bốn vòng có một bản ở chế độ chậm (lượt 1: +15,9 %; lượt 2: +11,8 %, −0,7 %, −0,8 %), Flat p50 của 44 vòng còn
  lại nằm trong +3,0 … +8,9 %, 42/44 vòng trong +6,0 … +8,9 %. Mức thật của Flat là khoảng **+7 %**, khớp
  ladder4 (`4ac6ee1` − B = +1,097 ms, ≈ +7,0 %). Mục tiêu ≤ +6 % trung vị không đạt.
- Phần chênh còn lại của Flat, khoảng 1,1 ms, chia theo các cận trên:
  - `classify`: tới 0,61 ms (C).
  - Lượt duyệt O(N) còn lại của `seal_frame_bits` (bit, bộ đếm): tới khoảng 0,15 ms (S − `4ac6ee1`).
  - Phần còn lại, khoảng 0,35 ms: duyệt hai cây song song, `mark`, `Node` lớn hơn `main` 32 B.

#### Đề xuất tiếp (chưa làm; cần PM quyết)

1. **`classify` rẻ hơn cho cặp phần tử bằng nhau.** Trần lợi là 0,6 ms, khoảng 3,8 điểm phần trăm (C). Với cây không đổi,
   mọi cặp đều phải so hết, nên chỉ thoát sớm khi khác thì không có lợi. Cần làm mỗi phép so rẻ hơn, ví dụ so cả `Props`
   bằng một `==` trước khi phân loại từng phần. Đo trước bằng `classify_cost_bench`. Đây là đề xuất 2 cũ, PM chưa chọn.
2. **Tìm nguyên nhân "chế độ chậm", hoặc đo sao cho tách được nó.** Nó gây cả hai vòng vượt +10 % và gặp ở cả `main`.
   Ví dụ: chạy nhiều tiến trình mỗi bản mỗi vòng và ghi riêng số lần chạy ở chế độ chậm. Đổi cách đo cần PM duyệt, vì nó
   đổi cách đọc tiêu chí "mọi vòng".
3. **Bỏ lượt duyệt O(N) của chốt bit khi không có thay đổi.** Ví dụ giữ danh sách nút có cờ thay vì đọc cờ của mọi nút.
   Trần lợi khoảng 0,15 ms (S − `4ac6ee1`); bộ đếm bit vẫn cần đếm.

### Vòng tối ưu thứ hai (opt2, 2026-12-15)

PM chọn đề xuất 1 (lối tắt `classify` cho cặp bằng nhau), đề xuất 3 chỉ khi số đo cho thấy cần, và đổi cách đo theo
đề xuất 2 (PM duyệt). Ngân sách và lề **không đổi**: Flat `rebuild_same` p50 trung vị ≤ +6 % so với `main`, và 0 vòng
sạch > +10 % trên hai lượt.

#### Cách đo opt2 (đăng ký trước khi đo, PM duyệt)

Quy tắc này được ghi và commit **trước** lượt đo cuối, và không đổi sau khi thấy số.

- Bản: A = bản sao `git archive` của commit mã cuối của nhánh (SHA ghi cùng số đo), B = `origin/main` (`7b10219`; mã
  `crates/` như `67f38c7` của các lượt trước). Mỗi bản target riêng; `bench_rebuild.rs` của hai bản giống hệt nhau, có
  thêm p99 (như "Đo lại trên máy yên"; không commit).
- Lệnh mỗi lần chạy, trong gốc bản sao: `taskset -c 5 cargo test --release --locked -p macon-ui --test bench_rebuild --
  --ignored --nocapture --test-threads=1 rebuild_frame_bench`. Trước **mỗi** lần chạy chờ tải 1 phút < 0,30 (tối đa
  10 phút); sau mỗi lần nghỉ 1,2 lần thời gian chạy; ghi `/proc/loadavg` trước và sau mỗi lần.
- **Một vòng = bốn tiến trình theo thứ tự A1 B1 B2 A2.** Giá trị của vòng: A = trung bình của A1 và A2, B = trung bình
  của B1 và B2 (từng phân vị p50, p95, p99); chênh của vòng = A / B − 1.
- **Vòng NHIỄM TẢI**: một mẫu tải 1 phút ≥ 1,0 trong vòng (quy tắc cũ, giữ nguyên).
- **Vòng NHIỄM CHẾ ĐỘ**: hai lần chạy **cùng bản** trong vòng chênh nhau > 3 % (max / min − 1 của p50, A1 với A2 hoặc
  B1 với B2) ở Flat **hoặc** Keyed `rebuild_same`. Đây là dấu hiệu của "chế độ chậm" của tiến trình (+1,2–1,3 ms ở Flat,
  gặp ở cả A và B, xem "Lượt sạch sau tối ưu"), không phải chi phí của mã: phép thử chỉ so một bản với chính nó.
- **Vòng SẠCH** = không nhiễm tải và không nhiễm chế độ. Số liệu chính (p50/p95/p99 trung vị, số vòng > +10 %) tính
  trên vòng sạch. **Báo cả hai**: số vòng nhiễm trên tổng (từng loại), và cùng bảng trên số liệu **chưa lọc** (chỉ bỏ
  vòng nhiễm tải; và mọi vòng). Báo thô p50 từng vòng: A1, A2, B1, B2.
- **≥ 24 vòng sạch mỗi lượt, hai lượt.** Bộ chạy cục bộ của `remote-check` dừng ở 2 giờ, mà một vòng bốn lần chạy mất
  khoảng 5 phút, nên một lượt gồm các **phần** liên tiếp (mỗi phần một lần gọi `remote-check`, tối đa 12 vòng sạch hoặc
  20 vòng; phần sau bắt đầu sau khi phần trước trả `REMOTE_EXIT`), cho tới khi tổng vòng sạch của lượt ≥ 24. Mọi phần
  và mọi vòng (kể cả vòng nhiễm) đều báo. Số vòng mỗi phần chỉ do quy tắc dừng này quyết, không theo kết quả.
- **Tiêu chí (không đổi):** Flat `rebuild_same` p50 trung vị trên vòng sạch ≤ +6 % ở mỗi lượt, và 0 vòng sạch có p50
  > +10 % ở cả hai lượt; p95/p99 ghi lại. Keyed ghi lại cùng cách. Không vòng sạch nào bị bỏ sau khi đo.
- Script: `bench2.sh` (vòng, cờ nhiễm, quy tắc dừng) và `parse2.py` (bảng), ngoài worktree.

#### Lối tắt `classify` cho cặp không đổi (`8367f78`)

`classify` giờ thử `unchanged_common` trước: với cặp **nhãn–nhãn**, **nút–nút** hay cùng một loại vùng chứa không có dữ
kiện riêng (`Panel`, `Row`, `Column`, `Stack`, `ScrollView`, `List`), nó so đúng các giá trị mà đường đầy đủ
(`classify_fields`, thân cũ của `classify`) so, bằng cùng phép `==`: chữ (và `on_press` có/không của nút), dãy khoá
con, cờ padding tường minh, cả `LayoutProps` và cả `StyleProps` (`==` dẫn xuất = hội của `==` từng trường, đúng phủ định
của phép `!=` từng trường ở `classify_layout`/`classify_style`). Bằng hết thì trả `NONE` mà không dựng `KindFacts` cho
hai bên; khác bất kỳ chỗ nào, hay loại khác, thì đi đường đầy đủ. Không đổi API, hành vi, golden.

- **Bất biến:** `unchanged_common(a, b)` ⇒ `classify_fields(a, b) == NONE`; vì vậy `classify == classify_fields` với mọi
  cặp. `NaN` làm `==` sai nên cặp đó đi đường đầy đủ (vẫn nhận bit, `nan_is_never_reported_as_unchanged` xanh). Trường
  mới của `LayoutProps`/`StyleProps` tự vào `==` dẫn xuất (chặt hơn, vẫn an toàn); biến thể mới của `ElementKind` rơi vào
  nhánh `_` (đường đầy đủ, nơi `match` đầy đủ buộc phải phân loại nó).
- **Kiểm:** `debug_assert_eq!(classify_fields(a, b), NONE)` mỗi lần lối tắt trả `NONE`, nên mọi test bản debug (oracle,
  hai fuzz, ca tính tay) so lối tắt với đường đầy đủ ở mọi cặp đi qua `apply`. Test mới
  `invalidation::tests::the_shortcut_agrees_with_the_full_classification`: mọi hàng của bảng QĐ-2 (hai chiều, và mỗi bên
  với bản sao của nó; bảng có một hàng cho mỗi trường), mọi cặp biến thể, hai ca `NaN`: lối tắt `true` ⇒ đường đầy đủ
  `NONE`, và `classify` = đường đầy đủ; cộng lối tắt phải được dùng cho cặp không đổi của đúng tám loại đó.
- `classify_cost_bench` (home1, `--release`, `taskset -c 5`, hai lần mỗi bản xen kẽ H V V H, lượt `ur2opt2-lad1`), ns
  mỗi nút, p50, 10.000 nút: cây không đổi **57,0 → 26,9** (phẳng) và **63,4 → 36,9** (hàng); đổi chữ mọi nhãn 55,5 →
  40,1 và 62,3 → 44,7 (nút và vùng chứa vẫn đi lối tắt); đổi màu mọi lá **56,6 → 64,4** và 61,9 → 65,6/74,9 (lối tắt
  so chữ và layout rồi mới thấy khác ở kiểu dáng: giá thêm ~8 ns mỗi nút đổi). `==` của cả cây (`derive(PartialEq)`,
  tham chiếu): 21,6 và 26,0.

Ladder `ur2opt2-lad1` (`rebuild_frame_bench`, bản sao `git archive`, target riêng, hình vuông Latin 3×3, chờ tải 1 phút
< 0,30 trước mỗi lần chạy, nghỉ 1,2 lần thời gian chạy; 11 vòng, vòng 7 bị loại vì tải 2,20, còn 10): H = `1d28235`
(nhánh sau merge `main`, mã = `4ac6ee1`), V = H + lối tắt (mã của `8367f78`), B = `origin/main` `7b10219`.

| Tình huống | H so B, p50 / p95 / p99 | V so B, p50 / p95 / p99 | V − H (trung vị theo vòng) | dải p50 V so B |
|---|---:|---:|---:|---:|
| Flat `rebuild_same` | +7,1 / +8,4 / +5,6 % | **+5,2 / +4,9 / +9,1 %** | **−0,300 ms** | +4,0 … +6,8 % |
| Keyed `rebuild_same` | +3,4 / +1,9 / −0,6 % | +2,8 / +0,3 / −9,0 % | −0,147 ms | +2,3 … +3,7 % |
| Flat `rebuild_churn` | +7,2 / +8,8 / +7,4 % | +5,7 / +7,0 / +5,5 % | −0,210 ms | +2,9 … +7,4 % |
| Keyed `rebuild_churn` | +3,9 / +3,6 / +4,2 % | +3,2 / +3,9 / +3,2 % | −0,188 ms | +2,2 … +4,0 % |
| Flat `paint` (chỉ vẽ) | +1,7 / +2,4 / +1,4 % | +2,2 / +3,1 / +3,0 % | +0,014 ms | +1,3 … +7,6 % |
| Keyed `paint` (chỉ vẽ) | +3,3 / +1,8 / +0,3 % | +4,3 / +8,2 / +12,0 % | +0,085 ms | −2,7 … +15,4 % |

Khung chỉ vẽ không gọi `classify`, nên H và V **cùng mã** ở đó: hiệu của chúng (tới +0,085 ms, 2/10 vòng Keyed `paint`
V > +10 %) là nhiễu do bố trí mã của từng bản build, như ở "Theo pha". Lợi trên Flat `rebuild_same` (0,30 ms) khớp
`classify_cost_bench` (30 ns × 10.000 nút).

**Đề xuất 3 (bỏ lượt duyệt O(N) khi chốt bit) không làm.** Brief chỉ cho làm nếu số đo cho thấy cần để đạt +6 %; ladder
cho V +5,2 % trung vị (10/10 vòng ≤ +6,8 %), nên chưa cần. Quyết định này dựa trên ladder, trước lượt đo cuối.

#### Mutation (opt2)

`mutate.py` thêm O01–O10 cho lối tắt; 66 mẫu (M1–M34, N1–N22, O01–O10) khớp đúng một chỗ trên mã của `255f81a` (script
đếm chỉ đọc). `run.sh` thêm `invalidation::tests` vào bộ lọc. Hai lượt trên home1 (bản sao `git archive` ngoài worktree,
mở đầu bằng `cargo clippy -p macon-ui --all-targets --locked -- -D warnings`): `ur2opt2-mut1` (M01–M34) và
`ur2opt2-mut2` (N01–N22, O01–O10); bản gốc trước và sau mỗi lượt: 78 + 1 test xanh. **65/66 bị giết**, M30 sống (tương
đương, như trước). M1–M34, N1–N22 bị giết bởi ít nhất các test như ở các lượt trước (N19 bởi
`every_state_write_reaches_the_next_seal`).

| Mutation | Test đỏ |
|---|---|
| O01 lối tắt nhãn chỉ so độ dài chữ | `every_row…`, `classification_is_symmetric`, `composite_has_no_producer`, `the_shortcut_agrees…`, fuzz cây ngẫu nhiên, `drop_sampling…` |
| O02 lối tắt nút bỏ so nhãn | như O01 |
| O03 lối tắt nút bỏ `on_press` có/không | `every_row…`, `classification_is_symmetric`, `composite_has_no_producer`, `the_shortcut_agrees…`, fuzz |
| O04 bỏ cờ padding | như O01 |
| O05 bỏ `LayoutProps` | 9 test, gồm `nan_is_never…`, `every_row…`, `the_shortcut_agrees…`, ca tính tay, fuzz |
| O06 bỏ `StyleProps` | 11 test, gồm `the_shortcut_agrees…`, ca tính tay, fuzz, `bit_counts_of_a_10k_tree…` |
| O07 bỏ dãy khoá con | 16 test, gồm `the_shortcut_agrees…`, oracle U-R1, ca tính tay, fuzz, 10k |
| O08 bỏ điều kiện bằng nhau (lối tắt khi cùng `tag`) | 32 test |
| O09 lối tắt nhận cả `Canvas` (có `paint_key`) | 9 test, gồm `every_row…`, `the_shortcut_agrees…`, hai test vẽ lỗi |
| O10 lối tắt không bao giờ dùng (đúng, chỉ mất lợi) | `the_shortcut_agrees…` (phần "được dùng cho tám loại") |

O01–O09 đỏ ở test bảng (so `classify` với bit mong đợi), không chỉ ở `debug_assert`.

#### Lượt đo cuối (opt2), `8367f78` so với `7b10219`: **đạt lề** theo quy tắc đã đăng ký

Đo theo "Cách đo opt2" (quy tắc commit ở `255f81a`, trước lượt đo đầu tiên). A = mã của `8367f78` (bản sao `git archive`
của `255f81a`; các commit sau `8367f78` chỉ sửa ghi chú và `docs/CODEMAP.*`), B = `origin/main` `7b10219`. Bốn lần gọi
`remote-check`, tuần tự (mỗi phần bắt đầu sau khi phần trước trả `REMOTE_EXIT=0`): `ur2opt2-final1a` (16 vòng, 12 sạch),
`-final1b` (14 vòng, 12 sạch), `-final2a` (17 vòng, 12 sạch), `-final2b` (15 vòng, 12 sạch). Tải 1 phút suốt phần đo:
0,25 … 2,46 (500 mẫu); mọi mẫu ≥ 1,0 (tải ngoài theo đợt) nằm trong vòng đã đánh dấu nhiễm tải; tải tối đa ở vòng sạch
0,63.

| Lượt | Vòng | Nhiễm tải | Nhiễm chế độ | Sạch |
|---|---:|---:|---:|---:|
| 1 | 30 | 1 | 6 (5 trong vòng không nhiễm tải) | 24 |
| 2 | 32 | 3 | 8 (5 trong vòng không nhiễm tải) | 24 |

`rebuild_frame_bench`, vòng sạch (A, B: trung vị qua vòng của giá trị vòng = trung bình hai lần chạy cùng bản; "A so B"
là trung vị của chênh theo vòng):

| Lượt | Tình huống | A p50 / p95 / p99 (ms) | B p50 / p95 / p99 (ms) | A so B, p50 / p95 / p99 | vòng > +10 % (p50 / p95 / p99) | dải p50 |
|---|---|---:|---:|---:|---:|---:|
| 1 | Flat `rebuild_same` | 17,123 / 17,881 / 19,663 | 16,289 / 17,040 / 18,509 | **+5,2 / +4,4 / +7,5 %** | **0** / 1 / 9 (của 24) | +3,5 … +6,6 % |
| 1 | Keyed `rebuild_same` | 24,483 / 26,080 / 28,679 | 23,755 / 24,595 / 26,373 | +3,1 / +6,6 / +9,2 % | 0 / 1 / 10 | +2,3 … +3,6 % |
| 2 | Flat `rebuild_same` | 16,576 / 17,246 / 18,938 | 15,761 / 16,746 / 18,510 | **+5,2 / +3,9 / +2,9 %** | **0** / 2 / 7 (của 24) | −1,9 … +5,7 % |
| 2 | Keyed `rebuild_same` | 23,672 / 24,796 / 28,044 | 22,986 / 24,288 / 26,544 | +3,0 / +2,7 / +4,8 % | 0 / 0 / 7 | +2,3 … +3,6 % |
| 1+2 | Flat `rebuild_same` (48 vòng) | 16,606 / 17,622 / 19,332 | 15,786 / 17,011 / 18,510 | **+5,2 / +4,4 / +5,9 %** | **0/48** / 3 / 16 | −1,9 … +6,6 % |
| 1+2 | Keyed `rebuild_same` (48 vòng) | 23,697 / 25,313 / 28,517 | 23,025 / 24,476 / 26,373 | +3,1 / +4,8 / +6,6 % | 0/48 / 1 / 17 | +2,3 … +3,6 % |
| 1+2 | Flat `rebuild_churn` | 17,371 / 18,774 / 20,220 | 16,221 / 17,364 / 18,813 | +6,8 / +8,0 / +6,6 % | 0 / 18 / 19 | +5,2 … +8,4 % |
| 1+2 | Keyed `rebuild_churn` | 23,818 / 25,365 / 28,121 | 23,102 / 24,695 / 27,052 | +3,1 / +2,7 / +3,4 % | 0 / 3 / 13 | +1,6 … +5,5 % |
| 1+2 | Flat `paint` (chỉ vẽ) | 3,373 / 3,584 / 3,681 | 3,301 / 3,545 / 3,646 | +1,8 / +0,3 / −0,6 % | 0 / 5 / 7 | −2,2 … +6,8 % |
| 1+2 | Keyed `paint` (chỉ vẽ) | 2,468 / 2,640 / 2,712 | 2,417 / 2,572 / 2,636 | +2,9 / +1,7 / +2,0 % | 1 / 6 / 9 | −1,6 … +10,6 % |

Số **chưa lọc** (cùng bảng, Flat `rebuild_same` p50): chỉ bỏ vòng nhiễm tải: lượt 1 +5,2 % (29 vòng, 0 > +10 %, dải
+0,4 … +8,8 %), lượt 2 +5,2 % (29 vòng, 0 > +10 %, dải −1,9 … +9,4 %); không lọc gì: lượt 1 +5,2 % (30 vòng, 0 > +10 %),
lượt 2 +5,2 % (32 vòng, **1** > +10 %: p0v04, +28,7 %, A1 chạy lúc tải 1,88). Keyed chưa lọc tải: +3,1 % và +3,0 %, 0 > +10 %.

**Kết luận theo tiêu chí đã đăng ký, cho cặp `8367f78` / `7b10219`** (mã sau đó đo ở "Đo bản mã cuối"): Flat
`rebuild_same` p50 trung vị trên vòng sạch +5,2 % ở cả hai lượt (≤ +6 %), 0/48 vòng sạch > +10 %: **đạt lề PM**. p95 +4,4 / +3,9 %, p99 +7,5 / +2,9 % (trung vị, dưới +10 %); theo từng vòng p99 > +10 % ở
16/48 vòng (p99 là mẫu chậm thứ hai của 100 khung). Không ghi vào issue #36 (PM quyết).

Đọc số và giới hạn của quy tắc:

- Chế độ chậm gặp ở **cả hai bản**, cỡ +1,2 … +1,4 ms ở Flat (A 17,92 so 16,61; B 17,12 so 15,75). Trong 10 vòng nhiễm chế
  độ mà không nhiễm tải, 5 do B, 4 do A, 1 cả hai; vòng do B có chênh thấp (+0,4 … +3,6 %), vòng do A cao (+6,2 … +9,4 %),
  nên lọc bỏ chúng không kéo trung vị về một phía (trung vị chưa lọc chế độ cũng +5,2 % ở cả hai lượt). Tính cả 4 vòng
  nhiễm tải: 14 vòng nhiễm chế độ, 6 do B, 6 do A, 2 cả hai.
- Quy tắc chỉ bắt chế độ chậm ở **một** trong hai lần chạy cùng bản. Vòng p1v01 của lượt 2 có **cả hai** lần B chậm (16,945
  và 16,957, B thường ≈ 15,75), nên được tính sạch với −1,9 %: vòng đó làm A trông tốt hơn, không đổi được kết luận "0 vòng
  > +10 %" và gần như không đổi trung vị (bỏ vòng đó: trung vị lượt 2 vẫn +5,2 %). Ở lượt 1 phần b, cả A và B cùng chậm hơn
  khoảng 0,5 ms suốt phần (A ≈ 17,1, B ≈ 16,3 so 16,6 và 15,8 ở phần a), chênh theo cặp không đổi (+5,2 %).
- Mức thật của Flat khoảng **+5,2 %** (ladder `ur2opt2-lad1`: +5,2 %), Keyed +3,0 %. So với trước opt2 (+7,1 %, +3,9 %)
  là −0,30 ms ở Flat, đúng phần `classify` của cặp không đổi.

Số thô từng vòng, p50 ms, thứ tự A1 A2 B1 B2 → chênh A so B (%); `p0`/`p1` = phần a/b của lượt; cờ: **T** nhiễm tải, **C**
nhiễm chế độ (không cờ: sạch). p95/p99 từng vòng trong log của từng phần (`parse2.py`).

- lượt 1, Flat rebuild_same:
  p0v00 16,609 16,555 15,758 15,747 → +5,3; p0v01 16,550 16,651 15,705 15,794 → +5,4; p0v02 16,587 16,538 15,786 15,763 → +5,0; p0v03 16,558 16,582 15,802 16,996 → +1,0 C; p0v04 16,605 16,633 15,997 15,736 → +4,7; p0v05 16,582 16,572 15,788 15,722 → +5,2; p0v06 16,552 16,599 21,014 15,887 → -10,2 TC; p0v07 16,636 16,587 15,706 15,734 → +5,7; p0v08 16,527 16,557 16,966 15,987 → +0,4 C; p0v09 16,573 16,553 15,812 16,178 → +3,6 C; p0v10 16,585 16,558 15,774 15,734 → +5,2; p0v11 16,601 16,636 15,781 15,731 → +5,5; p0v12 17,090 17,152 16,408 16,332 → +4,6; p0v13 17,554 17,149 16,189 16,362 → +6,6; p0v14 17,125 17,119 16,180 16,409 → +5,1; p0v15 17,130 17,168 16,306 16,295 → +5,2; p1v00 17,264 18,427 16,332 16,460 → +8,8 C; p1v01 17,104 17,187 16,227 16,354 → +5,2; p1v02 17,273 17,119 16,300 16,390 → +5,2; p1v03 17,253 17,144 16,225 16,345 → +5,6; p1v04 17,250 17,202 16,422 16,426 → +4,9; p1v05 17,136 17,234 16,176 16,333 → +5,7; p1v06 17,204 17,180 16,355 16,311 → +5,3; p1v07 17,225 17,163 16,324 16,251 → +5,6; p1v08 17,132 17,118 16,350 16,233 → +5,1; p1v09 17,136 17,706 16,480 16,313 → +6,2 C; p1v10 17,083 17,103 16,342 16,381 → +4,5; p1v11 17,228 17,113 16,481 16,383 → +4,5; p1v12 16,985 17,098 16,344 16,581 → +3,5; p1v13 17,378 17,173 16,344 16,381 → +5,6
- lượt 1, Keyed rebuild_same:
  p0v00 23,537 23,633 22,895 23,000 → +2,8; p0v01 23,720 23,629 23,109 22,968 → +2,8; p0v02 23,670 23,643 23,096 22,913 → +2,8; p0v03 23,624 23,651 22,972 22,892 → +3,1 C; p0v04 23,664 23,791 23,122 22,920 → +3,1; p0v05 23,733 23,664 22,886 22,931 → +3,4; p0v06 23,596 23,720 30,454 23,113 → -11,7 TC; p0v07 23,759 23,681 23,020 22,959 → +3,2; p0v08 23,588 23,719 23,009 22,928 → +3,0 C; p0v09 23,558 23,605 23,046 24,230 → -0,2 C; p0v10 23,645 23,647 23,183 23,042 → +2,3; p0v11 23,637 23,713 22,851 22,989 → +3,3; p0v12 24,596 24,641 23,979 23,686 → +3,3; p0v13 24,404 24,557 23,680 23,701 → +3,3; p0v14 24,427 24,447 23,676 23,894 → +2,7; p0v15 24,441 24,473 23,732 23,786 → +2,9; p1v00 24,470 24,395 23,754 24,315 → +1,7 C; p1v01 24,329 24,586 23,827 23,602 → +3,1; p1v02 24,755 24,652 23,919 23,925 → +3,3; p1v03 24,430 24,541 23,832 23,752 → +2,9; p1v04 24,626 25,048 24,126 23,922 → +3,4; p1v05 24,591 24,646 23,770 23,765 → +3,6; p1v06 24,622 24,574 23,861 23,974 → +2,8; p1v07 24,479 24,518 23,886 23,648 → +3,1; p1v08 24,499 24,488 23,768 23,743 → +3,1; p1v09 24,577 24,391 23,702 23,772 → +3,1 C; p1v10 24,342 24,654 23,830 23,681 → +3,1; p1v11 24,641 24,441 23,886 23,923 → +2,7; p1v12 24,480 24,554 23,688 23,738 → +3,4; p1v13 24,571 24,403 23,880 23,724 → +2,9
- lượt 2, Flat rebuild_same:
  p0v00 16,537 16,529 15,761 15,813 → +4,7; p0v01 16,610 17,923 15,770 15,914 → +9,0 C; p0v02 16,588 16,636 15,850 15,783 → +5,0; p0v03 17,953 16,825 15,765 16,985 → +6,2 C; p0v04 25,704 16,640 17,131 15,764 → +28,7 TC; p0v05 16,518 16,576 15,750 15,832 → +4,8; p0v06 16,585 16,576 15,694 16,903 → +1,7 C; p0v07 16,560 16,611 15,804 15,740 → +5,2; p0v08 16,638 16,558 15,710 15,802 → +5,3; p0v09 16,551 16,572 15,754 15,749 → +5,1; p0v10 16,559 16,542 15,728 15,968 → +4,4; p0v11 16,640 16,582 15,708 15,722 → +5,7; p0v12 16,565 16,586 15,809 15,737 → +5,1; p0v13 16,577 17,851 15,724 15,740 → +9,4 C; p0v14 16,670 16,648 15,770 15,782 → +5,6; p0v15 16,529 16,541 15,740 15,725 → +5,1; p0v16 16,555 16,553 15,722 15,751 → +5,2; p1v00 16,539 16,610 15,747 15,725 → +5,3; p1v01 16,701 16,569 16,945 16,957 → -1,9; p1v02 16,561 16,605 15,798 15,736 → +5,2; p1v03 16,673 16,590 15,748 17,117 → +1,2 C; p1v04 17,415 16,675 15,769 15,786 → +8,0 TC; p1v05 17,752 16,605 15,767 15,804 → +8,8 TC; p1v06 16,534 16,619 15,736 15,758 → +5,3; p1v07 16,578 16,555 15,737 15,725 → +5,3; p1v08 16,592 16,560 15,760 15,751 → +5,2; p1v09 16,570 16,572 15,869 15,733 → +4,9; p1v10 16,621 16,541 15,747 15,824 → +5,0; p1v11 16,622 16,546 15,761 15,721 → +5,4; p1v12 16,659 16,599 15,732 15,738 → +5,7; p1v13 16,592 16,557 15,804 15,840 → +4,8; p1v14 16,550 16,562 15,741 15,767 → +5,1
- lượt 2, Keyed rebuild_same:
  p0v00 23,569 23,655 23,043 23,133 → +2,3; p0v01 23,564 23,653 23,107 22,899 → +2,6 C; p0v02 23,699 23,715 23,090 23,028 → +2,8; p0v03 23,704 23,810 22,948 22,873 → +3,7 C; p0v04 33,818 23,692 22,988 23,009 → +25,0 TC; p0v05 23,661 23,625 22,973 22,945 → +3,0; p0v06 23,646 23,693 22,950 22,887 → +3,3 C; p0v07 23,712 23,680 22,998 22,976 → +3,1; p0v08 23,745 23,595 23,023 23,021 → +2,8; p0v09 23,608 23,620 22,889 22,929 → +3,1; p0v10 23,633 23,702 22,996 22,930 → +3,1; p0v11 23,685 23,755 23,053 23,042 → +2,9; p0v12 23,699 23,625 22,883 22,944 → +3,3; p0v13 23,665 23,647 22,996 23,120 → +2,6 C; p0v14 23,701 23,724 23,005 22,930 → +3,2; p0v15 23,606 23,675 22,974 23,015 → +2,8; p0v16 23,666 23,670 22,947 22,908 → +3,2; p1v00 23,599 23,679 23,005 23,027 → +2,7; p1v01 23,619 23,734 23,041 23,039 → +2,8; p1v02 23,651 23,632 22,952 23,104 → +2,7; p1v03 23,612 23,707 23,032 22,804 → +3,2 C; p1v04 25,649 23,697 22,892 22,917 → +7,7 TC; p1v05 37,624 23,653 22,872 22,900 → +33,9 TC; p1v06 23,612 23,706 23,044 22,893 → +3,0; p1v07 23,708 23,725 22,939 22,862 → +3,6; p1v08 23,729 23,659 22,928 23,013 → +3,1; p1v09 23,659 23,627 23,148 23,045 → +2,4; p1v10 23,774 23,572 22,986 23,008 → +2,9; p1v11 23,695 23,674 22,897 22,981 → +3,2; p1v12 23,726 23,866 23,029 22,943 → +3,5; p1v13 23,645 23,731 22,948 23,095 → +2,9; p1v14 23,580 23,770 22,964 22,937 → +3,2

#### Bảng đầy đủ và dữ liệu thô (opt2; Codex ur2-opt2-r1 #2)

"Cách đo opt2" đòi **cùng bảng** trên số liệu chưa lọc. Phần trên chỉ có nó cho Flat `rebuild_same` p50. Phần còn lại ở
`changes/U-R2-opt2/`, sinh từ đúng các log đã báo (A = mã của `8367f78`, B = `7b10219`; không đo lại):

- `runs.csv`: mỗi tiến trình một dòng (248 = 62 vòng × 4): lượt, phần, vòng, tải 1 phút trước và sau, p50/p95/p99 của sáu
  tình huống. p95/p99 của từng vòng tính được từ đây, không cần log ngoài.
- `tables.md`: sáu tình huống × ba cách chọn vòng (sạch, chỉ bỏ nhiễm tải, mọi vòng) × lượt 1, lượt 2, 1+2.
- `parse.py`: rút CSV từ log và sinh bảng (`python parse.py tables runs.csv`), cùng quy tắc với `parse2.py`. Đã so: 54 hàng
  của `tables.md` giống bảng của `parse2.py`, 10 hàng vòng sạch giống bảng đã công bố ở trên.

`rebuild_same` của hai lượt:

| Lượt | Vòng được tính | Số vòng | Tình huống | A p50 / p95 / p99 (ms) | B p50 / p95 / p99 (ms) | A so B, p50 / p95 / p99 | vòng > +10 % (p50 / p95 / p99) | dải p50 |
|---|---|---:|---|---:|---:|---:|---:|---:|
| 1 | sạch | 24 | Flat `rebuild_same` | 17,123 / 17,881 / 19,663 | 16,289 / 17,040 / 18,509 | +5,2 / +4,4 / +7,5 % | 0 / 1 / 9 | +3,5 … +6,6 % |
| 1 | chỉ bỏ nhiễm tải | 29 | Flat `rebuild_same` | 17,122 / 17,852 / 19,645 | 16,291 / 17,242 / 18,569 | +5,2 / +4,3 / +7,1 % | 0 / 1 / 10 | +0,4 … +8,8 % |
| 1 | mọi vòng | 30 | Flat `rebuild_same` | 17,122 / 17,849 / 19,599 | 16,293 / 17,244 / 18,571 | +5,2 / +4,2 / +7,0 % | 0 / 1 / 10 | −10,2 … +8,8 % |
| 2 | sạch | 24 | Flat `rebuild_same` | 16,576 / 17,246 / 18,938 | 15,761 / 16,746 / 18,510 | +5,2 / +3,9 / +2,9 % | 0 / 2 / 7 | −1,9 … +5,7 % |
| 2 | chỉ bỏ nhiễm tải | 29 | Flat `rebuild_same` | 16,581 / 17,293 / 18,973 | 15,772 / 16,822 / 18,465 | +5,2 / +4,7 / +3,9 % | 0 / 4 / 10 | −1,9 … +9,4 % |
| 2 | mọi vòng | 32 | Flat `rebuild_same` | 16,582 / 17,302 / 19,082 | 15,774 / 16,843 / 18,495 | +5,2 / +5,0 / +4,9 % | 1 / 7 / 13 | −1,9 … +28,7 % |
| 1 | sạch | 24 | Keyed `rebuild_same` | 24,483 / 26,080 / 28,679 | 23,755 / 24,595 / 26,373 | +3,1 / +6,6 / +9,2 % | 0 / 1 / 10 | +2,3 … +3,6 % |
| 1 | chỉ bỏ nhiễm tải | 29 | Keyed `rebuild_same` | 24,457 / 25,943 / 28,578 | 23,737 / 24,624 / 26,476 | +3,1 / +6,1 / +9,1 % | 0 / 1 / 10 | −0,2 … +3,6 % |
| 1 | mọi vòng | 30 | Keyed `rebuild_same` | 24,457 / 25,855 / 28,640 | 23,746 / 24,663 / 26,550 | +3,1 / +5,9 / +8,6 % | 0 / 1 / 10 | −11,7 … +3,6 % |
| 2 | sạch | 24 | Keyed `rebuild_same` | 23,672 / 24,796 / 28,044 | 22,986 / 24,288 / 26,544 | +3,0 / +2,7 / +4,8 % | 0 / 0 / 7 | +2,3 … +3,6 % |
| 2 | chỉ bỏ nhiễm tải | 29 | Keyed `rebuild_same` | 23,669 / 24,801 / 27,759 | 22,986 / 24,252 / 26,568 | +3,0 / +2,8 / +4,7 % | 0 / 0 / 8 | +2,3 … +3,7 % |
| 2 | mọi vòng | 32 | Keyed `rebuild_same` | 23,672 / 24,828 / 28,396 | 22,978 / 24,210 / 26,348 | +3,1 / +3,2 / +5,3 % | 2 / 3 / 11 | +2,3 … +33,9 % |

Đọc thêm từ bảng (số đã công bố không đổi):

- Câu "Keyed chưa lọc tải: +3,1 % và +3,0 %, 0 > +10 %" ở trên là số của cách chọn **chỉ bỏ vòng nhiễm tải**. Tính **mọi
  vòng** thì Keyed p50 là +3,1 % và +3,1 %, và lượt 2 có **2** vòng > +10 % (p0v04 +25,0 %, p1v05 +33,9 %, cả hai nhiễm tải,
  có trong số thô ở trên).
- Không lọc thì đuôi của lượt 2 xấu hơn: Flat p95 > +10 % ở 7/32 vòng và p99 ở 13/32 (vòng sạch: 2/24 và 7/24). Tiêu chí đã
  đăng ký chỉ dùng p50 của vòng sạch, nên kết luận không đổi.

### Codex ur2-opt2-r1

**#1, `NaN` và cờ `Node::touched`.** Đúng, và rộng hơn phát hiện: không chỉ panic ở bản debug. Quy tắc đã công bố
(`invalidation.rs`): `NaN` không bằng chính nó nên **luôn** cho bit, ở mọi khung, theo hàng của trường trong
`classify_state` (`scroll_offset`: `LAYOUT | PAINT`; `text_scroll_x`, `text_scroll_y`, `area_caret`: `PAINT`). Từ `4ac6ee1`
(cờ `touched`), `commit_painted` tắt cờ vô điều kiện sau khi chép, nên từ khung thứ hai bản release **mất** bit đó. Sửa:
cờ chỉ tắt khi state bằng bản vừa chép (`PartialEq`, cùng phép so với `seal_frame_bits`); bất biến "cờ tắt ⇒ state == mốc"
giờ đúng cả với `NaN`.

Đối chứng trên home1 (`ur2opt2r1-ctl2`, bản sao `git archive` cộng test, mỗi bản target riêng), test
`runtime_tests::a_nan_state_carries_its_bits_in_every_frame`:

| Bản | debug | release |
|---|---|---|
| `main` `7b10219` | `classify_state(s, s.clone())` với `NaN`: `LAYOUT \| PAINT` / `PAINT` đúng hàng | (không chạy) |
| `9cec4cc` (nhánh, ngay trước cờ `touched`) | xanh | xanh |
| `d46cfa9` (trước khi sửa) | đỏ: panic ở `debug_assert` của `seal_frame_bits` | đỏ: khung 1 `NONE`, cần `PAINT \| LAYOUT` |
| bản sửa | xanh | xanh |

`main` **chưa có** `seal_frame_bits` hay bit theo khung (U-R2 thêm chúng; ở đó `classify_state` chưa có người gọi), nên không so
được "bit mỗi khung" với `main`: chỉ so được quy tắc của hàm. Đối chứng của hành vi theo khung là `9cec4cc`.

Đường host → state `NaN` trong `UiApp`: **không có**. Đọc mọi nơi ghi trường số của state:

- `scroll_offset`: `dispatch::scroll_to` bỏ `NaN` rồi kẹp; con lăn cần `change.is_finite()`; `tabs::scroll_to` và
  `TabStrip::clamp_scroll` đưa `NaN` về 0; `scroll::sync_offsets` đưa `NaN` về 0 sau mỗi layout;
- `text_scroll_x`, `text_scroll_y`: `frame_of` của hai loại ô lọc giá trị cũ không hữu hạn rồi kẹp; hoành độ đến từ
  `CaretStops::from_parts`, nơi thay số đo không hữu hạn bằng giá trị trước đó;
- `area_caret.goal_x`: hoành độ của `CaretStops` (hiệu hai số hữu hạn), hoặc cột cũ đã lọc `is_finite`;
- viewport và tỉ lệ hỏng bị từ chối trước khi vào layout; `UiApp::runtime` chỉ cho mượn `&UiRuntime`.

Test `invalidation_model::a_host_with_broken_measures_puts_no_nan_into_the_state`: bản đo chữ và bản đo con trỏ trả `NaN`,
+∞, −∞; con lăn và `Resized` mang số hỏng; state của mọi nút được kiểm sau **mỗi** sự kiện. Chỉ code trong crate dùng
`state_mut` hay setter mới tạo được ca này, nên lỗi không lộ ra ở bản đã đẩy; sửa để bất biến không dựa vào lập luận đó.

**#2, bảng opt2.** Xem "Bảng đầy đủ và dữ liệu thô".

**#3, `PaintInput`.** `paint_tree` và `paint_trace` dựng nó qua `UiApp::paint_input`. Test
`the_paint_trace_of_a_list_matches_the_drawn_frame` giữ nguyên, nhưng giờ hai đường luôn thiếu hay đủ nguồn **cùng nhau**,
nên nó không còn bắt một nguồn bị quên: việc đó do các test vẽ (P01, P02 dưới đây).

**#4, rustdoc.** `UiFrameStats::bit_counts` và tóm tắt của `invalidation.rs` liệt kê mọi nguồn trong `seal_invalidation`: thêm
focus của cửa sổ, và khung vùng của `TextArea` (cuộn ngang, cuộn dọc, nhấp nháy).

**Mutation** (`ur2opt2r1-mut1`, mã của `84a28f6`; bản gốc trước và sau: 80 + 1 xanh): 27/27 bị giết. Chạy lại nhóm cờ và mốc
(M07, M14, M25, N01, N04, N07, N08, N17–N22) và lối tắt (O01–O10). N09 sửa mẫu theo `paint_input`. Mới:

| Mutation | Test đỏ |
|---|---|
| N23 `commit_painted` tắt `touched` vô điều kiện | chỉ `a_nan_state_carries_its_bits_in_every_frame` |
| P01 `paint_input` thiếu `with_row_texts` | 11 test, gồm `rows_that_appear_after_scrolling_are_drawn_with_the_host_widths`, `list_text_clip` |
| P02 `paint_input` thiếu `with_text_frames` | 20 test (ô nhập: con trỏ, preedit, golden) |

**Không đo lại ABBA ở vòng này** (đã đo ở vòng sau: "Đo bản mã cuối"). Vòng lặp O(N) của `seal_frame_bits` và `classify` không đổi. Phép so thêm nằm ở `commit_painted`, một lần
cho mỗi nút **có mục** (state đã đổi), cạnh lần chép đã có; cây không đổi không có mục nào.

### Codex ur2-opt2-r2

**#1, `parse.py` nhận dữ liệu ABBA sai.** Đúng. Dòng đóng (`-- sau B1 …`) gán tải cho lần chạy đang mở dù khác nhãn, và
dòng CSV trùng ghi đè dòng trước; kiểm tập nhãn vẫn đạt. Giờ thứ tự A1 B1 B2 A2 được kiểm theo vị trí, dòng đóng phải cùng
nhãn với lần chạy đang mở, số vòng phải liên tiếp, đủ số đo, log phải tới dòng "hết đo"; sai thì dừng với tệp, dòng và
vòng, không in bảng. `test_parse.py` (20 test, dữ liệu giả; một test so `tables.md` với `runs.csv` đã commit): parser mới
20/20 xanh, parser cũ đỏ 17/20 (`ur2opt2r2-parse1`, `-parsectl1`). Chạy lại trên bốn log gốc: `runs.csv` và `tables.md`
giống từng byte, nên số đã công bố không đổi.

**#3, vết vẽ chỉ được so với chính nó.** Đúng: `Frame::list` và lệnh theo nút cùng lấy từ vết, nên lệnh có trong danh sách
đã gửi host mà vết bỏ sót thì không phép so nào thấy. Sửa bằng `trace_mismatch` (xem "Test → yêu cầu").

**#4, rustdoc.** `rebuild_by_clone` gọi `reconcile_from`; `relayout` dùng viewport, tỉ lệ và bản đo hiện tại, có thể chưa
từng được áp sau một lần dựng bị từ chối, nên trả lỗi được.

#### Đo bản mã cuối (#2; đăng ký trước khi đo)

Từ `8367f78` tới bản cuối, mã ngoài `cfg(test)` đổi ở hai commit: `a4e284c` (`commit_painted` so state trước khi tắt cờ) và
`3de3e08` (dựng `PaintInput` ở một chỗ). Hai lượt 24 vòng ở trên không đo chúng. Mục này được commit trước lượt đo:

- A = bản sao `git archive` của commit chứa mục này (SHA ghi cùng kết quả), B = `origin/main` `7b10219`.
- Mọi quy tắc của "Cách đo opt2" (`255f81a`) giữ nguyên: bản `bench_rebuild.rs` có p99 giống hệt nhau, vòng A1 B1 B2 A2,
  chờ tải, cờ nhiễm tải và nhiễm chế độ, cách tính giá trị vòng, cùng `bench2.sh`.
- Khác duy nhất: **một** lượt, tới khi đủ **12** vòng sạch. Một phần dừng ở 12 vòng sạch hoặc 20 vòng; chưa đủ thì chạy phần
  kế tới khi tổng ≥ 12. Mọi phần và mọi vòng đều báo.
- Tiêu chí không đổi: Flat `rebuild_same` p50 trung vị trên vòng sạch ≤ +6 % và 0 vòng sạch > +10 %. Không đạt thì dừng và
  báo PM.

**Kết quả: bản cuối đã đo, đạt lề.** A = `5c7b991` (commit cuối chạm `crates/` là `ccf8b86`), B = `7b10219`. Một phần
(`ur2opt2r2-final3a`, `REMOTE_EXIT=0`), 20 vòng: 12 sạch, 3 nhiễm tải, 7 nhiễm chế độ (2 vòng nhiễm cả hai). Flat
`rebuild_same` p50 **+4,7 %** (≤ +6 %), **0/12** vòng sạch > +10 %, dải +4,4 … +5,0 %; Keyed +3,3 %, 0/12. Tải 1 phút
0,24 … 6,48 (160 mẫu), ở vòng sạch tối đa 0,48.

| Lượt | Vòng được tính | Số vòng | Tình huống | A p50 / p95 / p99 (ms) | B p50 / p95 / p99 (ms) | A so B, p50 / p95 / p99 | vòng > +10 % (p50 / p95 / p99) | dải p50 |
|---|---|---:|---|---:|---:|---:|---:|---:|
| 3 | sạch | 12 | Flat `rebuild_same` | 16,488 / 17,402 / 18,773 | 15,751 / 16,545 / 18,076 | +4,7 / +3,8 / +1,6 % | 0 / 4 / 5 | +4,4 … +5,0 % |
| 3 | chỉ bỏ nhiễm tải | 17 | Flat `rebuild_same` | 16,488 / 17,538 / 18,899 | 15,755 / 16,715 / 18,101 | +4,7 / +4,7 / +3,6 % | 0 / 5 / 7 | +0,0 … +9,0 % |
| 3 | mọi vòng | 20 | Flat `rebuild_same` | 16,494 / 17,543 / 19,320 | 15,758 / 16,754 / 18,165 | +4,7 / +4,8 / +4,1 % | 2 / 6 / 8 | +0,0 … +15,4 % |
| 3 | sạch | 12 | Keyed `rebuild_same` | 23,704 / 24,628 / 26,952 | 22,968 / 24,598 / 26,241 | +3,3 / +2,3 / +3,3 % | 0 / 2 / 4 | +2,6 … +3,6 % |
| 3 | chỉ bỏ nhiễm tải | 17 | Keyed `rebuild_same` | 23,698 / 24,654 / 27,032 | 22,971 / 24,354 / 26,252 | +3,2 / +3,0 / +2,1 % | 0 / 3 / 5 | +1,2 … +5,4 % |
| 3 | mọi vòng | 20 | Keyed `rebuild_same` | 23,704 / 24,840 / 27,675 | 22,973 / 24,285 / 26,241 | +3,2 / +3,3 / +3,5 % | 0 / 4 / 7 | +1,2 … +9,4 % |

- p95 và p99 ghi lại, không thuộc tiêu chí: ở vòng sạch, Flat vượt +10 % ở 4/12 vòng (p95) và 5/12 vòng (p99).
- Không lọc thì Flat có 2/20 vòng > +10 % (v16 +15,4 %, v17 +14,3 %): cả hai nhiễm tải, sau khi chờ quá 10 phút mà tải
  ngoài chưa xuống dưới 0,30. Trong 5 vòng chỉ nhiễm chế độ, 3 do B và 2 do A.
- +4,7 % thấp hơn +5,2 % của `8367f78`, nhưng hai số thuộc hai lượt khác nhau và bản cuối không có thay đổi nhằm tăng tốc:
  không coi đó là cải thiện. Hai lượt 24 vòng ở trên vẫn là số của `8367f78`.
- `runs.csv` thêm lượt 3 (80 dòng), `tables.md` thêm phần "bản mã cuối" (sáu tình huống); các dòng cũ không đổi.

Số thô p50 (ms), A1 A2 B1 B2 → chênh (%), cờ **T** nhiễm tải, **C** nhiễm chế độ; p95/p99 từng vòng ở `runs.csv`:

- Flat rebuild_same p50:
  p0v00 16,477 16,489 15,845 15,733 → +4,4; p0v01 16,521 16,491 15,766 15,757 → +4,7; p0v02 16,480 16,496 15,700 15,788 → +4,7; p0v03 16,481 16,495 15,762 15,745 → +4,7; p0v04 16,506 16,485 15,736 15,774 → +4,7; p0v05 16,546 16,717 15,825 15,761 → +5,3 T; p0v06 16,492 16,520 15,755 16,400 → +2,7 C; p0v07 16,476 16,510 15,720 15,713 → +4,9; p0v08 16,469 16,463 15,733 15,759 → +4,6; p0v09 16,487 16,465 15,751 15,774 → +4,5; p0v10 16,526 16,486 15,862 17,053 → +0,3 C; p0v11 16,467 16,484 15,736 15,760 → +4,6; p0v12 16,824 16,499 15,743 15,851 → +5,5 C; p0v13 16,503 16,448 17,111 15,830 → +0,0 C; p0v14 17,835 16,472 15,747 15,732 → +9,0 C; p0v15 16,493 16,482 15,782 15,754 → +4,6; p0v16 16,492 19,947 15,808 15,774 → +15,4 TC; p0v17 19,446 16,505 15,701 15,755 → +14,3 TC; p0v18 16,452 16,476 15,730 15,729 → +4,7; p0v19 16,533 16,498 15,741 15,728 → +5,0
- Keyed rebuild_same p50:
  p0v00 23,662 23,925 22,948 23,044 → +3,5; p0v01 23,746 23,668 22,915 22,830 → +3,6; p0v02 23,774 23,730 23,006 22,935 → +3,4; p0v03 23,681 23,613 23,116 23,001 → +2,6; p0v04 23,605 23,746 23,049 23,034 → +2,8; p0v05 23,724 23,735 23,053 22,972 → +3,1 T; p0v06 23,711 23,643 23,037 23,777 → +1,2 C; p0v07 23,710 23,714 22,936 22,849 → +3,6; p0v08 23,613 23,788 22,889 22,904 → +3,5; p0v09 23,821 23,727 22,902 23,027 → +3,5; p0v10 23,720 23,660 23,187 23,013 → +2,6 C; p0v11 23,680 23,717 22,953 23,067 → +3,0; p0v12 24,836 23,567 22,903 23,009 → +5,4 C; p0v13 23,753 23,638 22,911 22,980 → +3,3 C; p0v14 23,607 23,654 23,062 22,887 → +2,9 C; p0v15 23,689 23,725 22,967 23,077 → +3,0; p0v16 23,661 28,583 22,832 24,932 → +9,4 TC; p0v17 25,173 23,649 22,838 22,902 → +6,7 TC; p0v18 23,663 23,638 22,897 22,952 → +3,2; p0v19 23,700 23,673 22,956 22,942 → +3,2

**Mutation** (`ur2opt2r2-mutA`, `-mutB`, mã của `5595f9a`; bản gốc trước và sau: 81 + 1 xanh). Phép đối chiếu nằm ở mọi test
qua oracle nên chạy lại cả bộ: M1–M34, N1–N23, O01–O10, P01, P02 và T01–T05 mới: 73/74 bị giết, M30 sống (tương đương, như
trước).

| Mutation | Test đỏ |
|---|---|
| T01 bỏ phép đối chiếu vết với danh sách đã gửi host | chỉ `a_trace_that_differs_from_the_drawn_list_is_rejected` |
| T02 đối chiếu bỏ qua clip | chỉ test đó |
| T03 không báo lệnh thừa của vết | chỉ test đó |
| T04 `Painter::push` không ghi lệnh thanh cuộn vào vết | 6 test, gồm fuzz |
| T05 `Painter::push` ghi vết không kèm clip | 14 test |
| Đối chứng T01 + T04 (vết bỏ sót, oracle như trước khi sửa) | chỉ test mới: fuzz và mọi test cũ **xanh**, đúng lỗ hổng #3 |
| Đối chứng T01 + T05 | test mới và `the_paint_trace_of_a_list…` (đã thêm phép so); mọi test khác xanh |

## Chưa kiểm / giới hạn

- **Bit chưa được dùng** để bỏ việc (U-R3); chưa có lan truyền (QĐ-3): con dời chỗ vì cha, anh em hay cuộn không có bit
  riêng; `surface` của tổ tiên chưa đánh dấu con cháu.
- Nguồn vẽ **chưa có bit**: phụ thuộc `rect` con đầu của `modal`, vòng focus hàng hoạt động của `list` khi hàng dời chỗ
  (quy tắc 4 của module, việc của U-R3). Fuzz không có các widget này. Khung chữ của ô nhập (độ lệch cuộn, nhấp nháy) đã
  có bit (Codex u-r2-r1 #2) nhưng chỉ có ca tính tay, chưa vào fuzz; khung vùng của ô nhiều dòng có fuzz riêng (u-r2-ta).
- Mô hình thứ tự phát (`paint_order`) chỉ mô tả các phần có trong cây thử (thân, thanh cuộn, vòng focus); widget có thứ
  tự riêng (`modal` phủ, canvas) chưa được mô hình.
- Số đo cũ trên máy dùng chung tải cao (xem trên); lượt máy yên (2026-12-15) định lượng được chi phí theo pha ("Theo
  pha"), trừ ~0,5 ms "phần còn lại" chỉ ở khung dựng lại, chưa tách.
- Lượt so state ở khung chỉ vẽ (O(N)) chưa đo riêng.
- Bit môi trường của painter (tỉ lệ, thế hệ chữ khác layout đã áp) là `PAINT` toàn cây, siêu tập. Từ vòng u-r2-r4,
  oracle chạy được ở khung lỗi dựng (`capture_with`: khung dự phòng là danh sách đã tới host) cho viewport bị từ chối
  (fuzz, `a_frame_drawn_from_a_stale_layout…`); khung lỗi do `view` hỏng (`Reconcile`) và các khung D (font), B (tỉ lệ)
  vẫn chỉ có kết quả tính tay (A–G), fuzz không sinh `view` hỏng.
- Khung dự phòng sau khung đầu và khung phục hồi mang `FRESH` (dư bit có chủ ý, bất biến u-r2-r4): U-R3 khi dùng bit để
  bỏ việc sẽ làm lại toàn bộ ở các khung đó; đúng, không tối ưu.
- Các commit sửa theo Codex u-r2-r1: gate đầy đủ chỉ chạy ở commit cuối; từng commit trung gian chỉ được kiểm bằng
  `cargo clippy -p macon-ui --all-targets -- -D warnings` và các test `invalidation_model`, `retained_model`,
  `invalidation_counts` (xanh cả bốn).
- Các commit sửa theo Codex u-r2-r2: gate đầy đủ chạy trên code của `ec6ed6e`; ba commit trung gian (`510658c`,
  `4595137`, `572777f`) chỉ được kiểm bằng `cargo clippy -p macon-ui --all-targets --locked -- -D warnings` và cùng ba
  nhóm test (xanh cả ba).
- Các commit sửa theo Codex u-r2-r3: gate đầy đủ (fmt, clippy, rustdoc `-D warnings`, `check_boundaries.py`, build
  examples, `cargo test --workspace`, không skip) chạy trên `a580a9a`; ba commit trung gian (`a16321a`, `c5eab77`,
  `1f1c29b`) chỉ được kiểm bằng `cargo clippy -p macon-ui --all-targets --locked -- -D warnings` và cùng ba nhóm test
  (xanh cả ba).
- Các commit sửa theo Codex u-r2-r4: gate đầy đủ (fmt, clippy, rustdoc `-D warnings`, `check_boundaries.py`, build
  examples, `cargo test --workspace`, không skip) chạy trên mã của `cedc3ca`; ba commit trung gian (`55d9864`, `3efdedc`,
  `b41e382`) chỉ được kiểm bằng `cargo clippy -p macon-ui --all-targets --locked -- -D warnings` và cùng ba nhóm test
  (xanh cả ba).
- Fuzz chỉ có 2 khung trở về sau viewport bị từ chối mà hình học đổi (2.734 khung): ca của Codex u-r2-r4 #1 được chặn chủ
  yếu bởi ca tính tay `a_frame_drawn_from_a_stale_layout…`; fuzz vẫn giết M28.
- **Ngân sách `rebuild_same` ≤ +10% CHƯA chứng minh** (PM giữ quyết định, Codex u-r2-r4 #2). Đo lại trên máy yên
  (2026-12-15, hai lượt sạch, tải 1 phút ≤ 0,83 suốt phần đo, 48 vòng ABBA): Flat p50 trung vị **+9,5 %**, **1/48 vòng
  +10,4 %**; Keyed +6,9 %, 0/48. Theo tiêu chí "mọi vòng" vẫn chưa đạt, và Flat chỉ cách ngưỡng 0,1–1,2 điểm ở 46/48
  vòng (chi phí thật, không phải nhiễu). U-R2 **không** tuyên bố đạt. Phân tích theo pha và đề xuất sửa ở "Đo lại trên
  máy yên (2026-12-15)". Sau tối ưu (đề xuất 1 và 3, "Tối ưu `rebuild_same`"), hai lượt sạch: Flat p50 trung vị +7,1 %,
  2/48 vòng > +10 % (+15,9 %, +11,8 %: A rơi vào "chế độ chậm" của tiến trình, gặp ở cả B, chưa rõ nguyên nhân); lề PM
  đặt (≤ +6 %, 0/48 vòng > +10 %) **chưa đạt**. Sau opt2 (`8367f78` so với `7b10219`; lối tắt `classify` cho cặp không đổi, cách đo A1 B1 B2 A2 với
  vòng nhiễm chế độ bị loại, PM duyệt): Flat +5,2 % / +5,2 %, 0/48 vòng sạch > +10 %, Keyed +3,1 % / +3,0 %: **đạt lề**
  theo quy tắc đã đăng ký ("Lượt đo cuối (opt2)"). Bản mã cuối `5c7b991`, một lượt 12 vòng sạch: Flat +4,7 %, 0/12, Keyed
  +3,3 % ("Đo bản mã cuối"). Lượt cũ trên máy tải: 3/12 vòng vượt (+13,2 %,
  +17,4 %, +14,6 %), là nhiễu. U-R2 không đổi hành vi dựng/vẽ (bit chỉ được lưu, chưa dùng để bỏ việc), nên rủi ro là
  chi phí phân loại. Ngân sách được chứng minh vẫn là **điều kiện MỞ của U-R3** (issue macon-ui #36); ngoại lệ merge
  khi ngân sách chưa chứng minh do chủ dự án quyết. Vòng u-r2-r4 không đo lại và không sửa mã vì mục này.
- Phụ thuộc vẽ của focus cửa sổ (Codex u-r2-r3 #1) đánh dấu **mọi** canvas theo tag (siêu tập: canvas có painter không
  đọc `window_focused` cũng nhận `PAINT`); chưa có cách biết painter nào đọc trường đó.
- `TextArea` (u-r2-ta): fuzz ô nhiều dòng không sinh IME (preedit), nhấn/kéo chuột, chọn bằng Shift, dán, `max_bytes`,
  chữ gợi ý hay ô vô hiệu; preedit chỉ có trong test của PR #39 (không qua oracle bit). Ô nằm trong cây cố định, không trong
  cây ngẫu nhiên (không có ca ô bị thêm/xoá/đổi loại qua fuzz; đời mới vẫn là `FRESH` theo quy tắc chung).
- `set_area_caret` ghi mục sau vẽ: ở mức `UiApp` chưa tìm được đường nào ghi khoá con trỏ sau vẽ khi state của ô **không**
  đổi lúc chốt bit (khoá chỉ đổi khi chữ, con trỏ, vùng chọn, preedit hay focus đổi: đều là state), nên bỏ lần ghi mục đó
  chỉ bị test mức runtime bắt (N04). Giữ vì hợp đồng "mọi lần ghi sau vẽ là mốc" không nên dựa vào lập luận đó.
- `WidgetState` so bằng `PartialEq` dẫn xuất: một `f32` `NaN` trong state làm state khác mốc mãi, nên nút mang bit và một lần
  chép mỗi khung (siêu tập, không sai). Đã kiểm: host không đưa được `NaN` vào state qua `UiApp` ("Codex ur2-opt2-r1").
- Các commit sửa theo Codex u-r2-r5: gate đầy đủ (fmt, clippy, rustdoc `-D warnings`, `check_boundaries.py`, build
  examples, `cargo test --workspace`, không skip) chạy trên mã của `143c3b0` (commit sau chỉ sửa ghi chú này); mutation
  trên cùng mã. Các commit mã trung gian (`c09f411`, `f23f338`, `b2948a7`) không được kiểm riêng; `clippy -p macon-ui` và
  các test `invalidation_model`, `retained_model`, `paint::tests` chạy một lần trên `143c3b0` trước loạt mutation.
- Thay đổi mã duy nhất của vòng u-r2-r5 nằm trong `cfg(test)` (`Painter::trace` thành `Option`, chỉ `paint_traced` bật):
  không đổi kết quả vẽ (test so danh sách của hai đường; golden không đổi).
- Các commit tích hợp `TextArea` (u-r2-ta): gate đầy đủ (fmt, clippy, rustdoc `-D warnings`, `check_boundaries.py`, build
  examples, `cargo test --workspace`, không skip) chạy trên `cb12179` và trên commit cuối (chỉ khác ghi chú này); mutation
  trên mã của `d38fa78` (giống mã của hai commit đó). Hai commit mã trung gian (`e0a9f90`, `7a32bd4`) không được biên dịch
  riêng.
- Merge `main` (`67f38c7`: U-LIST-MEASURE, UI-CODEMAP) vào nhánh (`b764550`, 2026-12-15): xung đột duy nhất ở
  `app.rs` (`measure_list_rows`/`row_texts` của `main` cạnh tài liệu `commit_text_frames` của U-R2), giữ cả hai;
  `docs/CODEMAP.*` sinh lại. Lỗi merge ngữ nghĩa tìm thấy khi đọc diff: `UiApp::paint_trace` (`cfg(test)`, vết vẽ của
  oracle) dựng `PaintInput` riêng, thiếu `with_row_texts` mà `paint_tree` của `main` có, nên vết của cây có `ListView`
  khác danh sách đã vẽ; sửa ở `25be8d3` cùng test `the_paint_trace_of_a_list_matches_the_drawn_frame` (đỏ trước khi sửa,
  xanh sau). Fuzz và cây thử của oracle không có `ListView`, nên các test U-R2 có sẵn không bắt được lỗi này. Gate đầy đủ
  (fmt, clippy, rustdoc `-D warnings`, `check_boundaries.py`, build examples, `cargo test --workspace`, unittest
  `tools`, `generate_codemap.py --check`, không skip) chạy trên `b46a6c0` và trên `25be8d3`; 47 mutation (mẫu N09 sửa theo
  dòng `with_row_texts` mới) chạy trên cả hai: 46 bị giết, M30 sống (tương đương, như trước).
- Các commit tối ưu 2026-12-15. Gate đầy đủ (fmt, clippy, rustdoc `-D warnings`, `check_boundaries.py`, build examples,
  `cargo test --workspace`, unittest `tools`, `generate_codemap.py --check`, không skip) chạy trên mã của `4ac6ee1` cộng
  CODEMAP sinh lại (`ur2opt-gate1`) và trên commit cuối của vòng này. Kiểm riêng từng commit mã trung gian:
  - `8adc682`: `cargo clippy -p macon-ui --all-targets --locked -- -D warnings`, các test lib `runtime`,
    `invalidation_model`, `retained_model`, `paint::tests` và `--test invalidation_counts` (69 + 1 xanh);
  - `9cec4cc`: cùng các lệnh (71 + 1 xanh);
  - `4ac6ee1`: thêm `cargo test -p macon-ui --locked` (xanh).
- "Chế độ chậm" của tiến trình đo (khoảng +1,2–1,4 ms ở Flat `rebuild_same`, gặp ở cả A và B) chưa tìm được nguyên nhân;
  nó quyết định tiêu chí "mọi vòng ≤ +10 %" (xem "Lượt sạch sau tối ưu"). Cách đo opt2 tách nó bằng hai lần chạy mỗi bản mỗi
  vòng (14/62 vòng nhiễm chế độ), nhưng **không** bắt được vòng mà cả hai lần chạy cùng bản đều chậm (p1v01 của lượt 2,
  tính sạch với −1,9 %).
- Opt2: gate đầy đủ (fmt, clippy, rustdoc `-D warnings`, build examples, `cargo test --workspace`, `check_boundaries.py`,
  unittest `tools`, `generate_codemap.py --check`, không grep, không skip) chạy trên `255f81a` (`ur2opt2-gate1`,
  `REMOTE_EXIT=0`: 47 nhóm test ok, lib 417 passed, unittest 208 OK, CODEMAP khớp); commit sau chỉ sửa ghi chú này.
  Commit mã `8367f78` không có commit mã trung gian. Mutation chạy trên mã của `255f81a`.
- Codex ur2-opt2-r1: gate đầy đủ (cùng các lệnh, không grep, không skip) chạy trên `4365acd` (`ur2opt2r1-gate1`,
  `REMOTE_EXIT=0`: 47 nhóm test ok, lib 419 passed, unittest 208 OK, CODEMAP khớp); commit sau chỉ sửa ghi chú này. Các
  commit trung gian không được kiểm riêng.
- Codex ur2-opt2-r2: gate đầy đủ (cùng các lệnh, không grep, không skip, thêm test của `parse.py`) chạy trên `5c7b991`
  (`ur2opt2r2-gate1`, `REMOTE_EXIT=0`: 47 nhóm test ok, lib 420 passed, unittest 208 và 20 OK, CODEMAP khớp). Commit sau chỉ
  sửa `changes/`. Các commit trung gian không được kiểm riêng.
- Bản mã cuối chỉ được đo **một** lượt 12 vòng sạch, trong một cửa sổ khoảng 75 phút; không có lượt lặp lại để thấy độ lệch
  giữa các lượt.
- Merge `origin/main` (`7b10219`: chỉ thêm `changes/U-ARCH-HARDEN-design.md` và một bước CI kiểm CODEMAP) vào nhánh ở
  `1d28235`, trước opt2: không xung đột, `generate_codemap.py --check` khớp ngay sau merge.
- Opt2 không làm đề xuất 3 (lượt O(N) khi chốt bit): ladder cho +5,2 %, đã dưới lề, nên brief không cho làm. Lượt O(N) đó
  vẫn còn ở mọi khung vẽ (~0,15 ms cận trên ở Flat).
- Lượt đo cuối opt2 không chạy `bench_list_frames` (brief chỉ đặt tiêu chí cho `rebuild_same`); `classify_cost_bench` và
  ladder chỉ một lượt. Khung chỉ vẽ không đi qua `classify`: chênh của nó (Keyed `paint` +2,9 %, 1/48 vòng > +10 %) là
  của U-R2 trước opt2 cộng nhiễu bố trí mã, không phải của lối tắt.
- `bench_list_frames` của lượt sạch 2 chỉ có một vòng sạch. Lượt 2 không có `uptime` cuối vì bộ chạy cục bộ dừng ở giới
  hạn 2 giờ; không biết phần còn lại của lượt trên home1 có chạy tiếp hay không.
- Cận trên S và C và biến thể R, N2 chỉ đo một lượt ladder mỗi biến thể (10 vòng).
