# U-R1: arena nút `NodeId`, dựng lại "kiểm trước rồi áp", bỏ sao chép runtime

Theo ADR 0017 của macon-engine (bản `main`): QĐ-4 "Định danh" và "Rebuild có tính giao dịch không cần clone cả runtime",
mục 1.5 (hiện trạng macon-ui), bảng WP mục 7.2 (U-R1). Engine rev của macon-ui **không đổi** (`d27c7bf…`). Không đổi
`Cargo.toml`, `Cargo.lock`, `deny.toml`, `rust-toolchain.toml`, `.github`.

## Phạm vi

1. **Arena nút nội bộ** (`src/retained.rs`, `pub(crate)`, không lộ ra API công khai): `NodeId { index: u32, generation: u32 }`
   và `Arena<T>`. `UiRuntime` giữ state widget trong arena (`index: HashMap<WidgetId, NodeId>`, `nodes: Arena<Node>`,
   `order: Vec<NodeId>`) thay cho `HashMap<WidgetId, Entry>`. Ánh xạ `WidgetId -> NodeId` chỉ đổi ở bước áp của `reconcile`.
   Mỗi **đời** widget (xuất hiện, hoặc bị đặt lại do đổi loại / tổ tiên đổi loại) có một `NodeId` mới; đời kết thúc (gỡ,
   đặt lại) thì ô được thu hồi và **thế hệ của ô tăng ngay**, nên `NodeId` cũ không bao giờ tra được nữa, kể cả khi ô được
   dùng lại. Ô tới `u32::MAX` thì nghỉ hẳn (không quay vòng thế hệ). `WidgetId`, quy tắc 1-6 ở đầu `runtime.rs` và mọi API
   công khai của `UiRuntime` giữ nguyên (`Clone` vẫn có). Thế hệ đời `u64` có sẵn (`UiRuntime::life`, khoá của canvas) giữ
   nguyên giá trị và thứ tự cấp.
2. **Dựng lại "kiểm trước rồi áp"** (`UiApp::rebuild`): bỏ `self.runtime.clone()`. Thứ tự:
   - kiểm: `ResolvedTree::resolve` (gán id, trùng khoá → `UiError::Reconcile`), rồi `layouts::check_layout_input` (viewport
     hỏng → `UiError::Layout`; **cùng hàm** mà `layout` công khai dùng, nên hai nơi không lệch). Không đổi gì;
   - áp: `UiRuntime::apply` (không có kiểu lỗi), `build_frame` (layout, chỉ mục, chốt focus/capture/cuộn; giờ trả thẳng
     `(LayoutTree, InputIndex)`, không còn `Result`), `layout_resolved` (thân của `layout`, dùng lại id đã phân giải, không
     phân giải lại cây). Sau bước kiểm, không còn hàm nào trên đường dựng có `Result` trong chữ ký: dừng giữa chừng để lại
     trạng thái nửa vời là không biểu diễn được.
   - Thứ tự lỗi giữ như cũ (`Reconcile` trước `Layout`). Lỗi vẽ vẫn như cũ: xảy ra **sau** khi khung đã chốt (danh sách
     rỗng, `last_error = Paint`), không thuộc giao dịch.
   - `relayout` (chỉ cuộn đổi) cũng kiểm trước (viewport rồi cây) rồi gọi cùng `build_frame`.
3. **Khoá segment** (QĐ-4): `retained::widget_hash(&WidgetId) -> u64` tính **một lần mỗi đời nút** lúc cấp `NodeId` và giữ
   trong nút; `retained::segment_key(hash, SegmentRole) -> u64` trộn với vai trò (`Node`, `FocusRing`, `Scrollbar`) bằng
   hai bước `mix(mix(hash) ^ tag * K)` (`mix` = bộ trộn cuối splitmix64, song ánh): cùng nút, vai trò khác ⇒ khoá khác,
   luôn đúng. Hai cặp (băm, vai trò) khác nhau **có thể** trùng khoá, xác suất ~2^-64 mỗi cặp, không loại trừ; băm được
   trộn trước khi gặp vai trò nên không có đồng nhất thức đại số kiểu `h₂ = h₁ + C` (bản một bước `mix(hash + tag * C)`
   trước đây có: `(h, FocusRing)` và `(h + C, Node)` trùng khoá, Codex u-r1-r1). Engine coi khoá trùng trong một danh sách
   là lỗi cấu trúc và rơi về vẽ toàn khung (ADR 0017 QĐ-4/QĐ-7). **Chưa dùng ở đâu**: engine mà macon-ui ghim chưa có
   `Primitive::Segment`/`SegmentKey` (có trên `main` engine từ E-D1), và WP này không nâng engine rev; xử lý khoá trùng
   làm cùng lúc nối khoá vào engine. Hàm có test, gắn `#[allow(dead_code, reason = …)]`.
4. **Bộ đếm**: kiểu công khai mới `UiFrameStats` (Experimental, `#[non_exhaustive]`, `Copy`) đọc qua `UiApp::frame_stats()`:
   bộ đếm của lần `RedrawRequested` gần nhất (đặt lại đầu mỗi `RedrawRequested`): `view_calls`, `rebuilds` (dựng lại
   **thành công**), `nodes_reconciled`, `node_allocs` (số `NodeId` cấp mới = widget mới + widget bị đặt lại). Đây là phần
   nhỏ của `UiFrameStats` mà ADR mục 4 đề xuất; các trường còn lại (thời gian 4 pha, `frame_attempt_id`, `nodes_laid_out`…)
   thuộc U-STATS/R0, thêm sau không phá (`#[non_exhaustive]`).

## Quyết định

- **Thế hệ ô tăng lúc thu hồi**, không phải lúc dùng lại: `NodeId` cũ chết ngay khi đời kết thúc. Đặt lại (đổi loại) thu hồi
  rồi cấp lại (thường đúng ô đó, thế hệ + 1), nên cache gắn `NodeId` tự mất hiệu lực khi reset, đúng QĐ-4.
- **Gỡ trước, thêm sau** trong `apply` (như thuật toán cũ): ô của widget bị gỡ được dùng lại ngay trong cùng lần áp, nên số ô
  arena ≤ số widget sống cùng lúc lớn nhất từng có + số ô đã nghỉ (ô thu hồi ở thế hệ `u32::MAX` không vào danh sách
  trống, nên lần cấp sau có thể mở ô mới: `retained::tests::slot_at_max_generation_retires_instead_of_wrapping`).
- **Phát hiện widget bị gỡ bằng dấu `seen`** (số lần áp) thay cho `HashSet` của cả cây; cha bị đặt lại tra bằng chỉ số cha
  (`ResolvedTree::parents`) thay cho `WidgetId::parent()` (cấp phát một đường dẫn cho mỗi nút ở bản cũ). Bộ đệm tra cứu
  dùng lại giữa các lần áp.
- **Oracle đường cũ giữ trong mã test**: `UiApp::rebuild_by_clone` (`#[cfg(test)]`, bật bằng `with_legacy_rebuild`) là đường
  sao chép runtime cũ; trường cờ `legacy_rebuild` chỉ có khi `cfg(test)`. Mô hình `reconcile` cũ được chép nguyên vào
  `src/retained_model.rs` (`Legacy`).
- **Giới hạn của oracle đường cũ** (Codex u-r1-r1): `rebuild_by_clone` vẫn gọi `UiRuntime::reconcile` **mới** (arena) và
  dùng chung `build_frame`/`layout_resolved` với đường mới, nên phép so "mới == cũ" chỉ chứng minh thứ tự kiểm/áp và tính
  giao dịch (lỗi không đổi gì, khung thành công giống hệt bản sao chép), **không** phát hiện lỗi chung trong reconcile,
  layout hay chỉ mục. Hai phần đó có bằng chứng độc lập riêng: `reconcile` so với mô hình `Legacy` (bản chép thuật toán
  cũ, không dùng mã arena); bố cục so với **kết quả tính tay** ở `tests/rebuild_layout.rs` (5 ca chạy qua `UiApp` thật,
  test tích hợp nên luôn là đường mới: cột có padding + gap, hàng có padding + gap + `Fill` + căn giữa, cột chia `Fill`
  theo trọng số 1 : 3, `Stack` căn hai trục, `ScrollView` trước và sau cuộn 30 dp: rect, clip, `content_size`, độ lệch,
  dải và con trượt). Chỉ mục input và danh sách vẽ chưa có ca tính tay riêng cho đường mới ngoài các test có sẵn.
- `tests/bench_tree.rs` (baseline R0): **mã đo không sửa**: nó mô phỏng đường ống bằng API công khai (gồm bước clone) và
  vẫn đúng như một số đo của đường cũ. Chú thích của nó đã sửa tại chỗ (Codex u-r1-r1): bench đo đường dựng thủ công mô
  phỏng **bản trước U-R1** (baseline R0), không phải chi phí đường hiện tại; đường hiện tại đo bằng `tests/bench_rebuild.rs`.

## Test → yêu cầu

| Yêu cầu | Test |
|---|---|
| Test reconcile/U5/U6/U8b có sẵn xanh, **không sửa** | Toàn bộ `cargo test --workspace` (không file test có sẵn nào bị đổi; `git diff 68f3322 -- crates/macon-ui/tests` chỉ thêm `bench_rebuild.rs`, `retained.rs`; các module `tests` có sẵn trong `src/` không đổi) |
| Arena: thu hồi tăng thế hệ, `NodeId` cũ chết kể cả khi ô dùng lại, nghỉ ô ở `u32::MAX`, bộ kiểm bắt ô rò | `retained::tests::*` (7 test) |
| Mô hình tham chiếu ngẫu nhiên của `reconcile` (thêm/xoá/đổi thứ tự/đổi khoá/đổi loại/trùng khoá, xen focus/hover/capture/cuộn) so với thuật toán cũ: cùng báo cáo/lỗi, state, thế hệ đời, focus, hover, capture, thứ tự cây; bản đồ `NodeId` nhất quán (mỗi `NodeId` sống trỏ đúng một `WidgetId`, đời mới có `NodeId` chưa từng cấp, đời kết thúc không tra được, widget giữ đời giữ `NodeId`); `node_allocs` = mới + đặt lại; lỗi không đổi gì; không rò ô | `retained_model::reconcile_matches_the_reference_model_on_random_tree_sequences` (300 seed × 60 bước; lần chạy ghi: 10.582 reconcile thành công, 2.044 lỗi trùng khoá, 3.024 có đặt lại, 1.568 có gỡ, 1.102 cây không đổi) |
| `node_allocs = 0` khi cây không đổi (tất định) | `retained_model::unchanged_tree_allocates_no_nodes_and_keeps_every_node_id`, `retained_model::frame_stats_count_view_rebuild_and_node_allocations`, `tests/retained.rs::rebuilding_an_unchanged_10k_tree_allocates_no_nodes` (10.001 widget: khung đầu 10.001, cây không đổi 0, thêm hàng 4, bỏ hàng 0, đổi loại hàng 4) |
| Dùng lại ô với thế hệ cao hơn dưới vòng quay | `retained_model::churn_reuses_slots_with_higher_generations` |
| Đặt lại cấp `NodeId` mới cho cả cây con; khoá segment theo `WidgetId` + vai trò | `retained_model::reset_gives_the_whole_subtree_new_node_ids_and_segment_keys_follow_the_life`, `retained::tests::segment_keys_*`, `keyed_and_positional_segments_hash_differently` (30.000 khoá không trùng) |
| Khoá segment: không còn đồng nhất thức `h + C` / `h ^ C` giữa vai trò; tính chất va chạm | `retained::tests::hashes_offset_by_a_role_step_do_not_share_a_key`, `hashes_in_a_role_step_progression_do_not_collide` (đỏ với phép trộn một bước cũ: 666.666 khoá trùng trên 1.000.002), `a_million_random_hash_role_pairs_do_not_collide` (1.000.000 cặp ngẫu nhiên seed cố định, đếm cặp khác nhau trùng khoá: 0) |
| Dựng lại mới == đường cũ (sao chép) trên chuỗi sự kiện ngẫu nhiên (đổi cây, đổi cỡ hợp lệ/NaN/âm/quá lớn/0, Tab, con trỏ, nhấn, cuộn, khung; có canvas và canvas vẽ lỗi): runtime, layout, lỗi, số `view`, bộ đếm, chỉ mục input, danh sách vẽ, xin khung, hẹn giờ | `retained_model::rebuild_matches_the_clone_oracle_on_random_event_sequences` (60 seed × 60 bước; phủ đủ 3 loại lỗi) |
| Bố cục của đường mới đúng kết quả tính tay (không so với đường khác) | `tests/rebuild_layout.rs` (5 ca: cột padding + gap, hàng padding + gap + `Fill` + căn giữa, `Fill` 1 : 3, `Stack` căn hai trục, `ScrollView` trước/sau cuộn) |
| Tiêm lỗi từng bước: trùng khoá | `retained_model::duplicate_key_fails_before_anything_changes` |
| Tiêm lỗi: viewport hỏng (NaN, âm, quá lớn) trong khi cây mới **sẽ** gỡ/đặt lại/thêm widget nếu được áp | `retained_model::invalid_viewport_fails_before_reconcile_is_applied` |
| Cả hai lỗi: `Reconcile` thắng, không đổi gì | `retained_model::reconcile_error_wins_over_layout_error_and_changes_nothing` |
| Lỗi vẽ (sau khi chốt): runtime nhất quán, bằng oracle, khung sau vẽ lại | `retained_model::paint_error_after_commit_leaves_a_consistent_runtime` |
| Lỗi rồi phục hồi bằng oracle | `retained_model::a_failed_build_then_a_good_one_matches_the_clone_oracle` |

"Không đổi gì" được kiểm bằng ảnh chụp có thứ tự ổn định: mọi nút (id, loại, thế hệ đời, state), capture, focus, hover, ngăn
xếp modal, bộ đếm thế hệ, yêu cầu cuộn đang chờ, cờ layout lại, toàn bộ trạng thái canvas; cộng layout, chỉ mục input, bản đồ
`NodeId`, số `NodeId` đã cấp; và bộ đếm của khung lỗi (`view_calls = 1, rebuilds = 0, nodes_reconciled = 0, node_allocs = 0`).

## Mutation (8, đều bị giết)

Áp từng mutation bằng script (không commit), chạy `cargo test -p macon-ui --lib --test retained` trên home1:

| Mutation | Bị giết bởi (một phần) |
|---|---|
| M1 không tăng thế hệ khi thu hồi ô | `retained::tests::reused_slot_…`, mô hình `reconcile`, `churn_reuses_slots_…`, `reset_gives_…` |
| M2 ánh xạ cũ không xoá khi gỡ | mô hình `reconcile` (`check_nodes`), oracle `UiApp`, 4 test có sẵn của `runtime` |
| M3 áp `reconcile` trước khi kiểm viewport | `invalid_viewport_fails_before_reconcile_is_applied`, oracle `UiApp`, `a_failed_build_…`, test có sẵn `app::tests::a_failed_rebuild_leaves_runtime_state_and_capture_untouched` |
| M4 rò ô (ô thu hồi không vào danh sách trống) | `retained::tests::*` (3), mô hình `reconcile`, `churn_…`, oracle `UiApp` |
| M5 trùng khoá lọt bước kiểm | `duplicate_key_fails_…`, mô hình, oracle, 3 test có sẵn |
| M6 đổi loại không đặt lại (giữ `NodeId`) | mô hình, `reset_gives_…`, `frame_stats_…`, 4 test có sẵn của `runtime`, mô hình của `tabs` |
| M7 cha bị đặt lại không lan xuống con | mô hình, `reset_gives_…`, `frame_stats_…`, test có sẵn `parent_kind_change_resets_whole_subtree` |
| M8 nút được thấy không được đánh dấu (mọi nút coi như gỡ) | mô hình, 3 test tiêm lỗi, `frame_stats_…`, test có sẵn của `app`, `timer_model` |

## Số đo (home1, `--release`, `tests/bench_rebuild.rs`)

`handle(RedrawRequested)` của `UiApp` thật với `FakeHost` (đo chữ cố định, không GPU), cây 10.000 widget, 100 khung mỗi loại
sau 10 khung khởi động. `Flat`: một `Stack` 9.999 lá không khoá; `Keyed`: cột 2.500 hàng có khoá × 4 widget.
`rebuild_same`: thông điệp làm `dirty` nhưng cây không đổi; `rebuild_churn`: thêm/bỏ một hàng mỗi khung; `paint`: khung không
dựng lại. TRƯỚC = `68f3322` với cùng file bench; SAU = nhánh này. Chạy **xen kẽ** trong cùng một phiên home1 (28 lõi, máy dùng
chung: tải 8–13 trong lượt thứ hai), p50/p95 tính bằng ms.

Lượt A (3 vòng xen kẽ, máy yên hơn):

| | TRƯỚC p50 (3 vòng) | SAU p50 (3 vòng) | TRƯỚC p95 | SAU p95 |
|---|---|---|---|---|
| Flat `rebuild_same` | 21.53 / 21.30 / 20.99 | 17.49 / 15.90 / 15.80 | 22.5 / 22.2 / 24.0 | 18.6 / 18.7 / 16.3 |
| Flat `rebuild_churn` | 22.21 / 21.96 / 21.76 | 16.89 / 16.29 / 16.38 | 23.5 / 24.0 / 22.3 | 19.4 / 17.2 / 17.5 |
| Keyed `rebuild_same` | 35.30 / 34.55 / 33.77 | 23.42 / 22.93 / 22.90 | 40.3 / 37.8 / 34.6 | 24.8 / 24.6 / 23.5 |
| Keyed `rebuild_churn` | 35.45 / 34.06 / 34.14 | 23.29 / 22.95 / 23.24 | 37.6 / 36.5 / 38.2 | 24.5 / 23.8 / 27.0 |
| Flat `paint` | 2.27 / 2.39 / 2.33 | 3.27 / 3.21 / 3.09 | 2.5 / 2.5 / 2.4 | 3.6 / 3.3 / 3.3 |
| Keyed `paint` | 2.45 / 2.27 / 2.41 | 2.34 / 2.32 / 2.32 | 2.6 / 2.4 / 2.5 | 2.6 / 2.3 / 2.3 |

Lượt B (4 vòng xen kẽ, tải 8–13):

| | TRƯỚC p50 (4 vòng) | SAU p50 (4 vòng) |
|---|---|---|
| Flat `rebuild_same` | 23.64 / 24.05 / 21.35 / 28.03 | 24.24 / 18.26 / 16.58 / 17.79 |
| Keyed `rebuild_same` | 41.12 / 65.23 / 34.64 / 35.01 | 36.26 / 24.31 / 30.66 / 25.42 |
| Flat `paint` | 2.45 / 2.57 / 2.41 / 3.39 | 3.61 / 2.75 / 2.43 / 2.30 |
| Keyed `paint` | 2.56 / 2.41 / 2.47 / 2.49 | 3.85 / 2.63 / 2.41 / 2.50 |
| Flat tra `state` cho 10.001 nút | 0.67 / 0.93 / 0.67 / 0.79 | 0.95 / 0.78 / 0.74 / 0.64 |
| Keyed tra `state` cho 10.001 nút | 1.01 / 1.01 / 0.95 / 1.22 | 1.32 / 1.17 / 0.97 / 0.98 |

Đọc số:
- **Dựng lại**: nhanh hơn ở mọi vòng của lượt A (Flat ~ −24 %, Keyed ~ −33 % theo p50), cả khi cây không đổi lẫn khi đổi một
  hàng; lượt B nhiễu hơn nhưng cùng chiều (trừ vòng 1 của SAU khi tải cao). Ngân sách "không chậm hơn bản trước": đạt.
- **Cấp phát nút** khi cây không đổi: 0 (bộ đếm tất định, test). Bản trước sao chép toàn bộ runtime mỗi lần dựng (10.001 mục
  `HashMap` cùng `WidgetId` và `WidgetState` của chúng). Số **lần cấp phát bộ nhớ** thật không đo được (bộ cấp phát đếm cần
  `unsafe`, workspace `forbid`); bước kiểm vẫn cấp phát `WidgetId` cho cây mới như trước (gán id là O(N) theo QĐ-5).
- **Khung chỉ vẽ của Flat**: lượt A chậm hơn ~0.9 ms nhất quán (2.3 → 3.2 ms); lượt B **không** lặp lại (2.45/2.57/2.41/3.39
  so với 3.61/2.75/2.43/2.30). Phép tra `state` giờ qua hai bước (băm `WidgetId` → `NodeId`, rồi ô arena); đo riêng phép tra
  cho 10.001 nút không cho chênh vượt nhiễu. **Chưa kết luận** được có hồi quy ở khung chỉ vẽ hay không trên máy dùng chung
  này; cần đo lại trên máy yên (xem "Chưa kiểm").

Lệnh: `cargo test --release --locked -p macon-ui --test bench_rebuild -- --ignored --nocapture`.

## Chưa kiểm / giới hạn

- Khung chỉ vẽ của cây phẳng 10.000 nút: một lượt đo thấy +0.9 ms, lượt khác không; chưa có máy yên tĩnh để chốt.
- Bước kiểm vẫn gán id cho cả cây (cấp phát O(N) `WidgetId`, như trước); chỉ phần runtime hết bị sao chép. Giảm phần này cần
  memo cây (`Element::lazy`, U-R4) hoặc định danh không cấp phát, ngoài phạm vi.
- `InputIndex::build` vẫn tự phân giải id lần nữa (`resolve_elements`), như trước; layout thì đã dùng lại id của bước kiểm.
- `NodeId` chưa có người dùng ngoài runtime (chưa có cache layout/paint theo nút: U-L1, U-P1). Canvas vẫn giữ trạng thái theo
  `WidgetId` + thế hệ đời `u64` như trước.
- (Đã nối cho canvas ở ui#168, xem U-CANVAS.md; phần còn lại của câu này là lúc viết U-R1.) Khoá segment chưa nối vào `DisplayList`. Engine đang ghim đã có `Primitive::Segment` và `SegmentKey`; khi nối phải xử lý khoá trùng
  (cùng một mức thì engine vẽ toàn khung và đếm ở `FrameStats::duplicate_segment_keys`).
- `node_allocs` đếm `NodeId`, không đếm cấp phát heap; cấp phát heap thật đo ở [U-ALLOC](U-ALLOC.md).
- Số đo còn nợ của WP này theo dõi ở ui#41.
- Commit trung gian "Keep widget state in a node arena" và "Check rebuild errors before changing state" biên dịch được nhưng
  có cảnh báo `dead_code` cho các hàm chỉ test dùng tới khi commit test vào; cổng `-D warnings` được chạy trên đầu nhánh.
- Tràn `u32` của chỉ số ô: panic có thông điệp, chỉ khi có hơn 4 tỉ widget sống cùng lúc (không dựng được trong bộ nhớ).
