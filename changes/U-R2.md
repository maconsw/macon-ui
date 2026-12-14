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
     gần nhất** (mốc "đã vẽ"): `WidgetState` (`classify_state`; nút giữ bản chụp `painted`); thay đổi môi trường
     (`classify_env`: theme của cây đã dựng, viewport, `scale_factor`, thế hệ chữ) cho **mọi** nút; focus của **cửa sổ**
     đổi thì nút đang focus nhận `PAINT` (vòng focus chỉ vẽ khi cửa sổ có focus; ADR giao việc này cho U-R3, làm ở đây vì
     rẻ và oracle cần); khung chữ của ô nhập mà **chính lần vẽ này** dùng khác khung đã vẽ ở độ lệch cuộn ngang hay pha
     nhấp nháy của con trỏ (`TextFrame::differs_outside_state`) thì ô nhận `PAINT`. Chưa có lần vẽ thành công làm mốc
     (khung đầu, hoặc lần vẽ trước **lỗi**) thì mọi nút nhận `FRESH`.
   - **mốc "đã vẽ" chỉ chốt sau khi vẽ thành công** (`UiRuntime::commit_painted`, sau `commit_text_frames`): state của
     các nút đã đổi (ghi vào bộ đệm `unpainted` lúc chốt bit, và lúc `set_text_scroll_x` ghi độ lệch cuộn đã vẽ) thành
     mốc, môi trường của khung thành mốc môi trường. Vẽ lỗi: mốc giữ nguyên, mốc môi trường bỏ (`discard_painted`).
2. **Phần tử cũ của một nút.** `UiApp` giữ cây đã dựng lần trước (`tree`); nút giữ `pos`, vị trí của nó trong cây đã áp lần
   trước. Bước áp duyệt cây cũ theo thứ tự duyệt trước (`runtime::preorder`, **cùng thứ tự** với `walk`, không gán id) và lấy
   phần tử ở `pos`. Không có cây cũ (`reconcile` công khai), cây cũ khác số nút với lần áp trước, hay phần tử ở `pos` khác
   loại: nút nhận `FRESH` (siêu tập an toàn) và không được tính là đã phân loại.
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
  `state_mut` công khai và đổi giữa hai khung không dựng lại `view` (hover, nhấn, cuộn). Giá: một phép so `WidgetState` mỗi
  nút mỗi khung **vẽ** (kể cả khung chỉ vẽ), `clone_from` chỉ khi khác. U-R3 có thể thay bằng setter.
- **Nút mới = `STRUCTURE | LAYOUT | PAINT`** (WP ghi "node mới ⇒ STRUCTURE"; ADR quy tắc 5 ghi nút mới mang `LAYOUT |
  PAINT`): lấy hợp, là siêu tập của cả hai.
- **`reconcile` công khai** (không có cây cũ) mở khung bit mới và cho nút giữ đời `FRESH`. Đường dựng lại cũ trong test
  (`rebuild_by_clone`) dùng `reconcile_from` (`cfg(test)`) với cây cũ, nên bộ đếm của nó bằng đường mới (oracle U-R1 so cả
  `frame_stats`).
- **Chưa có lần vẽ thành công làm mốc** (khung đầu, hoặc sau một lần vẽ lỗi): mọi nút `FRESH`. Khung đầu không đổi (mọi
  nút đã là đời mới). Sau vẽ lỗi, màn hình là danh sách rỗng, nên coi như chưa vẽ gì (Codex u-r2-r1 #1); phần cây và state
  của khung lỗi không phải mốc.

## Nguồn vẽ: lúc ghi, lúc đọc (Codex u-r2-r1 #2)

Một `RedrawRequested` (`UiApp::redraw`) theo thứ tự: mở khung bit → dựng lại (`rebuild`) hoặc layout lại (`relayout`) →
`commit_hover` → `compute_text_frames` (khung chữ **chờ**, pha nhấp nháy) → **chốt bit** (`seal_invalidation`) → `paint` →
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
| `text_scroll_x` | **sau** `paint` (`commit_text_frames`, đúng độ lệch lần vẽ đã dùng) | độ lệch **hiệu lực** là `TextFrame::scroll` của khung chờ, so với khung đã vẽ lúc chốt bit | đã sửa: trước đây so state (cũ một khung) nên bit muộn một khung; giờ lần ghi sau vẽ vào thẳng mốc (`unpainted`) |
| Pha nhấp nháy con trỏ (`caret_visible`) | hẹn giờ nhấp nháy (sự kiện `Timer`), đồng bộ trong `compute_text_frames` (trước chốt bit) | so khung chờ với khung đã vẽ lúc chốt bit | đã sửa: trước đây **không có bit** (ghi ở "Chưa kiểm") |
| Theme, viewport, `scale_factor`, thế hệ chữ, focus cửa sổ | `rebuild` (theme), sự kiện `Resized`/`FocusChanged`, `observe_text_generation` (đầu `handle`) | chốt bit, so với môi trường của lần vẽ thành công | |
| Lệnh của canvas | painter, theo khoá đệm (`paint_key` của phần tử, `rect`, state, môi trường) | qua các nguồn trên | dữ liệu chia sẻ đổi mà `paint_key` giữ nguyên là lỗi của app (U-CANVAS) |
| Hình học (layout) | `rebuild`/`relayout` | không có bit riêng theo nút | chưa lan truyền (U-R3), xem "Chưa kiểm" |

Không có nguồn state nào khác được ghi giữa chốt bit và chốt mốc (`paint` chỉ đọc; `TabFrames` và khung chữ không phải
state).

## Test → yêu cầu

| Yêu cầu | Test |
|---|---|
| (a) Fuzz: bit sinh ra ⊇ bit tối thiểu suy từ oracle độc lập (khung trước/sau của đường vẽ toàn cây: hình học + lệnh vẽ theo nút; oracle không gọi hàm phân loại) | `invalidation_model::generated_bits_cover_the_minimal_bits_of_random_mutations`: 60 seed × 40 bước, **một** đột biến mỗi khung, 24 loại: màu, nền, viền, vô hiệu, rộng, cao, đệm, khoảng cách, chữ, `on_press`, khoá, thêm, xoá, đổi chỗ, loại; theme, `scale_factor`, viewport, font (đổi bản đo chữ của host: thế hệ chữ tăng, đo khác); hover, nhấn/nhả, focus (Tab), cuộn, focus cửa sổ; cộng hai loại không đổi (dựng lại cây y hệt, chỉ vẽ). Lần chạy ghi: 2.504 khung; mọi loại đột biến đều có khung có bit (assert). Chạy lại sau Codex u-r2-r1 (phép so theo thứ tự phát toàn cục): cùng 2.504 khung, xanh |
| Bit tối thiểu theo nút | đời mới ⇒ `STRUCTURE`; danh sách id con đổi ⇒ `STRUCTURE`; lệnh vẽ đổi mà hình học của nút và của cha không đổi ⇒ `PAINT` (trừ phụ thuộc khai báo: tổ tiên đổi `surface` và mang `PAINT`); hình học đổi ⇒ có nút mang `LAYOUT`/`STRUCTURE` (xem giới hạn) |
| (a') Bit **đủ** để dựng lại khung | mô phỏng đường tăng dần chỉ theo bit (giữ cây/hình học/lệnh vẽ cũ khi không có bit tương ứng) phải ra **đúng** khung đầy đủ, mỗi khung |
| (b) Bỏ bit thì lệch | mỗi khung, bỏ từng bit `PAINT`/`LAYOUT`/`STRUCTURE` của từng nút (tối đa 12 nút có bit mỗi khung) rồi mô phỏng lại. Lần chạy ghi: `PAINT` lệch 872/2.108 lần bỏ, `LAYOUT` 349/2.235, `STRUCTURE` 117/360; mỗi loại phải có ca lệch (assert). Ca không lệch là bit dư (siêu tập, cho phép): ví dụ `LAYOUT` khi nút cũng có `STRUCTURE`, hay `PAINT` khi hình học của nút đã đổi |
| Bit reset giữa các khung; khung không đổi có bit rỗng **chính xác** | fuzz (241 khung không đổi: 114 dựng lại cây y hệt, 127 chỉ vẽ; assert mọi nút `NONE` và bộ đếm 0), `invalidation_model::bits_of_a_frame_without_changes_are_empty_after_a_frame_with_changes` |
| Ca có kết quả kỳ vọng **tính tay** từ bảng QĐ-2 (không qua oracle) | `invalidation_model::hand_computed_bits_match_the_adr_table`, cây 13 widget, 18 bước, bit **từng nút** và bộ đếm: khung đầu `FRESH` ×13; chỉ vẽ: rỗng, 0 nút so; cây y hệt: rỗng, 13 nút so, 0 nút cấp; màu nhãn: `PAINT`; rộng nút: `LAYOUT`; chữ nhãn: `LAYOUT \| PAINT`; thêm nhãn: `STRUCTURE` trên panel + `FRESH` trên nhãn; xoá: `STRUCTURE` trên panel, `retired_nodes` = đúng `NodeId` của nhãn; theme, scale: `LAYOUT \| PAINT` ×13; viewport: `LAYOUT` ×13; font: `LAYOUT \| PAINT` ×13; cuộn: `LAYOUT \| PAINT` chỉ trên `ScrollView`; hover, Tab, mất focus cửa sổ, nhấn: `PAINT` chỉ trên nút; đổi loại: `FRESH` trên nút đó, cha không bit, 12 nút so, đời cũ ghi lại |
| Bộ đếm tất định, cây 10.001 widget; `node_allocs = 0` khi cây không đổi | `tests/invalidation_counts.rs` (API công khai): khung đầu (0 so, 10.001 cấp, `FRESH` ×10.001); cây không đổi ×3: 10.001 so, 0 bit, 0 cấp; màu một nhãn: `PAINT` 1; thêm hàng: `STRUCTURE` 5, `LAYOUT`/`PAINT` 4, 4 cấp; bỏ hàng: `STRUCTURE` 1, 4 đời kết thúc; đổi loại hàng: 9.997 so, 4 cấp, 4 đời kết thúc; khung chỉ vẽ: 0 so, 0 bit. `tests/retained.rs` (U-R1, không sửa) vẫn xanh |
| Bộ đếm khớp bit đã lưu | mỗi khung của fuzz: `bit_counts` = đếm lại từ bit của từng nút |
| (d) Thêm biến thể `ElementKind` / trường `StyleProps` mà không sửa `classify` thì đỏ | hợp đồng của U-R2a không đổi: destructuring đầy đủ trong `invalidation.rs`, `invalidation::tests::table_covers_every_field`, `components::tests::every_element_field_is_known_to_classify` (xanh, không sửa) |
| Đường dựng lại mới == đường cũ (oracle U-R1), giờ cả bộ đếm mới | `retained_model::rebuild_matches_the_clone_oracle_on_random_event_sequences` (không sửa; so cả `frame_stats`) |
| Vẽ lỗi không phải "đã vẽ" (Codex u-r2-r1 #1) | `invalidation_model::the_frame_after_a_failed_paint_is_marked_as_never_painted`: khung lỗi vẽ (canvas trả clip quá sâu) có hover trên nút; khung phục hồi (cùng state, cùng môi trường): `FRESH` ×4, bộ đếm (4, 4, 4); khung kế không đổi: bit rỗng (oracle, `exact_none`); con trỏ rời nút: chỉ nút `PAINT`. `every_frame_after_failed_paints_is_marked_until_one_succeeds`: ba khung lỗi liên tiếp đều `FRESH`, rồi khung thành công `FRESH`, khung kế rỗng. Trước khi sửa: khung phục hồi chỉ canvas có `PAINT`, nút hover và nhãn `NONE` (đã chạy, đỏ) |
| Nguồn vẽ của khung chữ thuộc **chính** khung vẽ nó (Codex u-r2-r1 #2) | `invalidation_model::text_frame_sources_mark_the_frame_that_paints_them`, mỗi khung qua oracle (`check`): gõ chuỗi dài hơn ô (độ lệch cuộn > 0): chỉ ô `PAINT`; khung kế: rỗng (`exact_none`; trước khi sửa: ô `PAINT` muộn một khung, đã chạy, đỏ); ô rộng hơn (độ lệch nhỏ lại, chữ giữ nguyên): ô `LAYOUT \| PAINT` ngay khung đó, khung kế rỗng; hai nhịp nháy: ô `PAINT` ở khung vẽ pha mới, khung kế rỗng |
| Mô phỏng so **thứ tự phát toàn cục** (Codex u-r2-r1 #3) | `invalidation_model::simulation_compares_the_global_paint_order`: khung y hệt: bằng; vòng focus (lệnh cuối, của nút) đưa lên đầu: lệch; **mọi** cặp lệnh liền nhau của hai chủ khác nhau đổi chỗ: lệch (≥ 5 cặp). Trước khi sửa (so theo nhóm lệnh của từng nút): "vòng focus lên trước" không bị bắt (đã chạy, đỏ). Fuzz và mọi ca tính tay dùng phép so mới |

### Oracle: độc lập tới đâu (giới hạn)

- Oracle **không** dùng hàm phân loại hay bit. Nhưng nó **dùng chung layout và paint** với đường thật (khung "đầy đủ" là
  chính khung `UiApp` vẽ; vết vẽ lấy bằng `paint_traced`, assert bằng danh sách đã gửi host). Thứ được kiểm là bit, không
  phải layout/paint: một lỗi chung của layout/paint làm hai khung cùng sai, và bit vẫn được so với khung sai đó. Layout có ca
  tính tay ở `tests/rebuild_layout.rs` (U-R1), paint có golden; ca bit tính tay ở trên không qua oracle.
- Kiểm `LAYOUT` là **toàn cây** ("hình học đổi ⇒ có nút mang `LAYOUT`/`STRUCTURE`"), không theo nút: bit là nông, chưa
  lan truyền (U-R3), nên nút dời chỗ vì cha, anh em hay con cháu đổi thì không có bit riêng; tập nút có thể gây ra một thay
  đổi hình học là cả cây. Phần theo nút do mô phỏng (b) và ca tính tay gánh. Mô phỏng cũng giữ/tính lại hình học **cả
  cây** (chưa có cache layout theo nút, U-L*).
- Cây thử chỉ có `column`, `row`, `stack`, `panel`, `scroll_view`, `label`, `button`. Ngoài fuzz: `text_input` (nhấp
  nháy con trỏ, khung chữ), `canvas` (bảng K1–K8), `modal` (khung nội dung theo `rect` con đầu), `tab_bar`, `list` (vòng focus
  hàng hoạt động). Phụ thuộc vẽ khai báo mà oracle cho qua đúng một: nền (`surface`) của tổ tiên.

## Mutation (10 + 7, đều bị giết)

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
mutation đã bị giết vẫn bị giết **theo lập luận**, chưa theo lần chạy.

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

`node_allocs = 0` khi cây không đổi: test tất định ở trên (10.001 widget). Bước áp cấp phát thêm hai `Vec` mỗi lần dựng lại
(tham chiếu phần tử của cây cũ và của cây mới theo thứ tự duyệt trước, chỉ khi có cây cũ để so), không cấp nút; số lần cấp
phát bộ nhớ thật không đo được (bộ cấp phát đếm cần `unsafe`, workspace `forbid`). Sau Codex u-r2-r1 #4, `ResolvedTree` không
còn giữ danh sách phần tử: đường layout lại do cuộn (`relayout`, không phân loại) không cấp phát thêm gì so với trước U-R2.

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

## Chưa kiểm / giới hạn

- **Bit chưa được dùng** để bỏ việc (U-R3); chưa có lan truyền (QĐ-3): con dời chỗ vì cha, anh em hay cuộn không có bit
  riêng; `surface` của tổ tiên chưa đánh dấu con cháu.
- Nguồn vẽ **chưa có bit**: phụ thuộc `rect` con đầu của `modal`, vòng focus hàng hoạt động của `list` khi hàng dời chỗ
  (quy tắc 4 của module, việc của U-R3). Fuzz không có các widget này. Khung chữ của ô nhập (độ lệch cuộn, nhấp nháy) đã
  có bit (Codex u-r2-r1 #2) nhưng chỉ có ca tính tay, chưa vào fuzz.
- Mô hình thứ tự phát (`paint_order`) chỉ mô tả các phần có trong cây thử (thân, thanh cuộn, vòng focus); widget có thứ
  tự riêng (`modal` phủ, canvas) chưa được mô hình.
- Số đo trên máy dùng chung tải cao (xem trên); chưa có máy yên để định lượng chi phí riêng của phân loại trong đường ống.
- Lượt so state ở khung chỉ vẽ (O(N)) chưa đo riêng.
- Các commit sửa theo Codex u-r2-r1: gate đầy đủ chỉ chạy ở commit cuối; từng commit trung gian chỉ được kiểm bằng
  `cargo clippy -p macon-ui --all-targets -- -D warnings` và các test `invalidation_model`, `retained_model`,
  `invalidation_counts` (xanh cả bốn).
