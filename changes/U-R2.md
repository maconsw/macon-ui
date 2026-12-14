# U-R2: gọi `classify` trong dựng lại, bit invalidation cho từng nút

Theo ADR 0017 của macon-engine (bản `main`): QĐ-2 (phân loại thuộc tính → bit), QĐ-5 (A) (diff sau `view`, không đổi `Ui`),
bảng WP mục 7.2 (U-R2). Dựng trên U-R1 (arena `NodeId`) và U-R2a (`invalidation.rs`). Engine rev **không đổi**. Không đổi
`Cargo.toml`, `Cargo.lock`, `deny.toml`, `rust-toolchain.toml`, `.github`.

**Không đổi hành vi ngoài**: bit được sinh, lưu và đếm, nhưng **chưa pha nào dùng bit để bỏ việc**. `UiApp` vẫn layout và
vẽ cả cây mỗi khung (U-R3 mới có cờ bẩn và lan truyền). Không file test hay golden có sẵn nào bị sửa.

## Phạm vi

1. **Khung bit.** Mỗi `RedrawRequested` mở một khung bit mới (`UiRuntime::begin_frame_bits`, O(1): nút lưu số khung của bit
   của nó, khác khung hiện tại thì bit coi như rỗng). Bit của một nút trong khung là hợp của:
   - **lúc dựng lại**, ở bước áp `reconcile` (`UiRuntime::apply`): nút **giữ đời** nhận `classify(phần tử cũ, phần tử mới)`;
     nút **mới** hay bị **đặt lại** nhận `FRESH = STRUCTURE | LAYOUT | PAINT` (quy tắc 5: coi như thêm, và nút mới mang
     `LAYOUT | PAINT`); `STRUCTURE` trên cha khi dãy khoá con đổi là của `classify` (U-R2a). Đời kết thúc (gỡ, hoặc đời cũ
     của nút bị đặt lại) được **ghi lại** theo `NodeId` (`retired_nodes`, trong khung) và đếm (`nodes_removed`);
   - **ngay trước khi vẽ** (`UiRuntime::seal_frame_bits`, gọi từ `UiApp::seal_invalidation`): `WidgetState` so với state
     **đã vẽ ở khung trước** (`classify_state`; nút giữ bản chụp `painted`, chỉ chép lại khi khác); thay đổi môi trường so
     với khung vẽ trước (`classify_env`: theme của cây đã dựng, viewport, `scale_factor`, thế hệ chữ) cho **mọi** nút; focus
     của **cửa sổ** đổi thì nút đang focus nhận `PAINT` (vòng focus chỉ vẽ khi cửa sổ có focus; ADR giao việc này cho U-R3,
     làm ở đây vì rẻ và oracle cần).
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
- Bit **môi trường lần đầu** (chưa có khung vẽ trước): hợp mọi `EnvChange`; mọi nút khi đó đã là `FRESH`.

## Test → yêu cầu

| Yêu cầu | Test |
|---|---|
| (a) Fuzz: bit sinh ra ⊇ bit tối thiểu suy từ oracle độc lập (khung trước/sau của đường vẽ toàn cây: hình học + lệnh vẽ theo nút; oracle không gọi hàm phân loại) | `invalidation_model::generated_bits_cover_the_minimal_bits_of_random_mutations`: 60 seed × 40 bước, **một** đột biến mỗi khung, 24 loại: màu, nền, viền, vô hiệu, rộng, cao, đệm, khoảng cách, chữ, `on_press`, khoá, thêm, xoá, đổi chỗ, loại; theme, `scale_factor`, viewport, font (đổi bản đo chữ của host: thế hệ chữ tăng, đo khác); hover, nhấn/nhả, focus (Tab), cuộn, focus cửa sổ; cộng hai loại không đổi (dựng lại cây y hệt, chỉ vẽ). Lần chạy ghi: 2.504 khung; mọi loại đột biến đều có khung có bit (assert) |
| Bit tối thiểu theo nút | đời mới ⇒ `STRUCTURE`; danh sách id con đổi ⇒ `STRUCTURE`; lệnh vẽ đổi mà hình học của nút và của cha không đổi ⇒ `PAINT` (trừ phụ thuộc khai báo: tổ tiên đổi `surface` và mang `PAINT`); hình học đổi ⇒ có nút mang `LAYOUT`/`STRUCTURE` (xem giới hạn) |
| (a') Bit **đủ** để dựng lại khung | mô phỏng đường tăng dần chỉ theo bit (giữ cây/hình học/lệnh vẽ cũ khi không có bit tương ứng) phải ra **đúng** khung đầy đủ, mỗi khung |
| (b) Bỏ bit thì lệch | mỗi khung, bỏ từng bit `PAINT`/`LAYOUT`/`STRUCTURE` của từng nút (tối đa 12 nút có bit mỗi khung) rồi mô phỏng lại. Lần chạy ghi: `PAINT` lệch 872/2.108 lần bỏ, `LAYOUT` 349/2.235, `STRUCTURE` 117/360; mỗi loại phải có ca lệch (assert). Ca không lệch là bit dư (siêu tập, cho phép): ví dụ `LAYOUT` khi nút cũng có `STRUCTURE`, hay `PAINT` khi hình học của nút đã đổi |
| Bit reset giữa các khung; khung không đổi có bit rỗng **chính xác** | fuzz (241 khung không đổi: 114 dựng lại cây y hệt, 127 chỉ vẽ; assert mọi nút `NONE` và bộ đếm 0), `invalidation_model::bits_of_a_frame_without_changes_are_empty_after_a_frame_with_changes` |
| Ca có kết quả kỳ vọng **tính tay** từ bảng QĐ-2 (không qua oracle) | `invalidation_model::hand_computed_bits_match_the_adr_table`, cây 13 widget, 18 bước, bit **từng nút** và bộ đếm: khung đầu `FRESH` ×13; chỉ vẽ: rỗng, 0 nút so; cây y hệt: rỗng, 13 nút so, 0 nút cấp; màu nhãn: `PAINT`; rộng nút: `LAYOUT`; chữ nhãn: `LAYOUT \| PAINT`; thêm nhãn: `STRUCTURE` trên panel + `FRESH` trên nhãn; xoá: `STRUCTURE` trên panel, `retired_nodes` = đúng `NodeId` của nhãn; theme, scale: `LAYOUT \| PAINT` ×13; viewport: `LAYOUT` ×13; font: `LAYOUT \| PAINT` ×13; cuộn: `LAYOUT \| PAINT` chỉ trên `ScrollView`; hover, Tab, mất focus cửa sổ, nhấn: `PAINT` chỉ trên nút; đổi loại: `FRESH` trên nút đó, cha không bit, 12 nút so, đời cũ ghi lại |
| Bộ đếm tất định, cây 10.001 widget; `node_allocs = 0` khi cây không đổi | `tests/invalidation_counts.rs` (API công khai): khung đầu (0 so, 10.001 cấp, `FRESH` ×10.001); cây không đổi ×3: 10.001 so, 0 bit, 0 cấp; màu một nhãn: `PAINT` 1; thêm hàng: `STRUCTURE` 5, `LAYOUT`/`PAINT` 4, 4 cấp; bỏ hàng: `STRUCTURE` 1, 4 đời kết thúc; đổi loại hàng: 9.997 so, 4 cấp, 4 đời kết thúc; khung chỉ vẽ: 0 so, 0 bit. `tests/retained.rs` (U-R1, không sửa) vẫn xanh |
| Bộ đếm khớp bit đã lưu | mỗi khung của fuzz: `bit_counts` = đếm lại từ bit của từng nút |
| (d) Thêm biến thể `ElementKind` / trường `StyleProps` mà không sửa `classify` thì đỏ | hợp đồng của U-R2a không đổi: destructuring đầy đủ trong `invalidation.rs`, `invalidation::tests::table_covers_every_field`, `components::tests::every_element_field_is_known_to_classify` (xanh, không sửa) |
| Đường dựng lại mới == đường cũ (oracle U-R1), giờ cả bộ đếm mới | `retained_model::rebuild_matches_the_clone_oracle_on_random_event_sequences` (không sửa; so cả `frame_stats`) |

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

## Mutation (10, đều bị giết)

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
(danh sách phần tử của cây mới trong `ResolvedTree`, danh sách phần tử của cây cũ), không cấp nút; số lần cấp phát bộ nhớ thật
không đo được (bộ cấp phát đếm cần `unsafe`, workspace `forbid`).

Lệnh: `cargo test --release --locked -p macon-ui --test bench_rebuild -- --ignored --nocapture` trong từng bản, xen kẽ.

## Chưa kiểm / giới hạn

- **Bit chưa được dùng** để bỏ việc (U-R3); chưa có lan truyền (QĐ-3): con dời chỗ vì cha, anh em hay cuộn không có bit
  riêng; `surface` của tổ tiên chưa đánh dấu con cháu.
- Nguồn vẽ **chưa có bit**: pha nhấp nháy con trỏ và khung chữ của ô nhập (`TextFrames`), phụ thuộc `rect` con đầu của
  `modal`, vòng focus hàng hoạt động của `list` khi hàng dời chỗ (quy tắc 4 của module, việc của U-R3). Fuzz không có các
  widget này.
- Số đo trên máy dùng chung tải cao (xem trên); chưa có máy yên để định lượng chi phí riêng của phân loại trong đường ống.
- Lượt so state ở khung chỉ vẽ (O(N)) chưa đo riêng.
