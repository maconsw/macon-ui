# U-VIRTUAL-LIST V1: danh sách ảo, hàng cao bằng nhau

Cài đặt V1 (`RowHeight::Fixed`) của `changes/U-VIRTUAL-LIST-design.md`. V2 (chiều cao hàng khác nhau) không làm ở
WP này; đã làm sau trong #158: `changes/U-VARIABLE-LIST.md`.

## Phép đo: quy tắc, đăng ký trước khi đo

Mục này được commit **trước** lần chạy đầu tiên và không đổi sau khi thấy số. Cách đo theo `changes/U-ARCH-HARDEN-measure.md`, rút gọn cho vừa ba giờ.

- **Công cụ**: `changes/U-VIRTUAL-LIST/measure.sh` (chạy) và `measure.py` (tính). **Bản**: A = `c5fa91e` (`main` trước WP), B = nhánh ở commit của lần đo. Mỗi bản một
  bản sao `git archive`, một target, biên dịch trước vòng đầu. Mỗi bench một tiến trình: `taskset -c 5 cargo test --release --locked -p macon-ui --test <tệp>
  -- --ignored --nocapture --test-threads=1 <bench>`.
- **Tải**: trước mỗi lần chạy chờ tải 1 phút < 0,30, tối đa 30 phút, hết hạn thì dừng. Sau mỗi lần nghỉ 1,2 lần thời gian chạy. Tải được ghi trước và sau mỗi lần.
- **Vòng sạch**: không mẫu tải nào ≥ 1,0, và hai lần chạy **cùng bản** chênh p50 ≤ 3 % ở các tình huống canh (phần 1: ↓ ở 10.000 hàng, vùng nhìn 280 dp; phần 2:
  `rebuild_same` Flat và Keyed, `list scroll`, `list rebuild_labels`). Giá trị của vòng là trung bình hai lần chạy cùng bản.
- **Phần 1, ngân sách** (`bench_virtual_list`; vòng = B1 B2; 10 vòng hay 40 phút): một lần nhấn ↓ (nhấn + nhả, một mẫu là tổng của một cặp) ở 10.000 hàng ≤ **4 ms**, khung
  đầu ở 10.000 hàng ≤ **5 ms**, ở vùng nhìn 280 và 800 dp. **Đạt** khi có ≥ 8 vòng sạch và p50 của **mọi** vòng sạch ≤ ngưỡng. **Không đạt** khi trung vị > ngưỡng. Còn lại: **chưa
  đủ dữ liệu**.
- **Phần 2, `ListView` và khung không có danh sách ảo** (`rebuild_frame_bench`, `bench_list_frames` với 100 mẫu; vòng = A1 B1 B2 A2; 14 vòng hay 80 phút), một lượt: **đạt** khi có
  ≥ 12 vòng sạch, trung vị chênh p50 (B so A) ≤ **+2 %** và khoảng ≥ 95 % của trung vị nằm trong ±2 điểm. Thiếu vòng hay không phân giải được: **chưa đủ dữ liệu**.
- Mọi vòng đủ lần chạy có trong log kèm theo. Không vòng nào bị bỏ sau khi đo, ngưỡng không nới, không chạy lại để lấy số đẹp hơn.

**Bổ sung sau lần chạy đầu** (quy tắc và ngưỡng không đổi): lần chạy đầu dừng ở lần đặt lại đầu tiên của "con lăn, 300 hàng", trước mọi số đo 10.000 hàng, vì bench đặt lại trạng thái
sai (nhả Home còn để lại một lần dựng `view` cho khung đo kế). Bench được sửa, test thường nay đi qua nhánh đó, và cả hai phần chạy lại từ đầu ở commit mới. Hai phần
được chạy bằng hai lệnh riêng (`measure.sh 1`, `measure.sh 2`) vì một lệnh nền có giới hạn hai giờ.

**Đo lại phần 2 sau Codex `uvlist-r1`** (quy tắc và ngưỡng không đổi): chỉ giới hạn thời gian đổi theo PM: đo tới khi có ≥ 12 vòng sạch, ngân sách 4 giờ,
bằng nhiều lần `measure.sh 2 <vòng> <phút>`; `measure.py` nối vòng của các log. Kế hoạch ghi trước khi đo: `changes/U-VIRTUAL-LIST-design.md`, mục 10.2.

**Sửa công cụ sau Codex trên main** (`7cdd0b9`; quy tắc và ngưỡng không đổi): `measure.py` đòi mọi lần chạy có đủ các ca bắt buộc theo quy tắc, không lấy tập ca của lần chạy
đầu làm chuẩn; log không có vòng đủ nào thì báo "0 vòng ... chưa đủ dữ liệu" thay vì lỗi; `measure.sh` giới hạn mỗi lần biên dịch 30 phút. Bảng tính lại từ `listview.log`, `ngan-sach.log` và
năm log `listview-r*.log` giống hệt bản cũ.

## Có gì

`Element::virtual_list(VirtualList::new(total, RowHeight::Fixed(h), key_of, row))`: app đưa số hàng và hai closure theo chỉ số; `UiApp` chỉ dựng các hàng quanh vùng nhìn.
Cách dùng, hợp đồng của closure và giới hạn nằm ở `//!` của `widgets::virtual_list`. Cơ chế theo phương án (A) của thiết kế:

1. Dựng lại: `UiApp` dự đoán dải hàng từ layout đang có và độ lệch cuộn hiện tại, dựng hàng, rồi mới kiểm và áp cây.
2. Chỉ cuộn: dải đang có còn phủ vùng nhìn thì chỉ layout lại. Thiếu hàng thì dựng trên bản sao của cây và áp trước layout. Không gọi `view`.
3. Sau layout và bước cuộn vào tầm nhìn, dải được tính lại. Còn thiếu thì áp và layout lần hai. Không có lần thứ ba.

Danh sách cao `total × h` không phụ thuộc con, nên thanh cuộn, con lăn và phân xử cuộn giữ nguyên. Bàn phím, hàng hoạt động và thông điệp dùng chung mã với `ListView`
(`RowSource`: hàng lấy từ chỉ mục, hoặc từ closure).

### Commit

| Commit | Nội dung |
|---|---|
| `8921d88` | Bước A: thiết kế khớp cây mã sau U-ARCH-HARDEN (mục 9 của thiết kế) |
| `028bf46` | Q9: sửa chú thích và ghi chú U-R2 |
| `edaa9a3` | Pha 1: `ListView` đọc hàng qua `RowSource`, không đổi hành vi |
| `2c743c3` | Pha 2, 3 và phần chính của pha 4: widget, layout, nối `UiApp`, 54 test, golden |
| `1a03875` | Pha 4: test bit invalidation |
| `95083d7` | Pha 5: mô hình ngẫu nhiên so với `ListView` |
| `16929c2` | Pha 6: bench |
| `578901f` | Layout không mang lưới hàng ở nút thường (xem Kết quả đo) |
| `3daf27c` … `84ae60e` | Vòng sửa sau Codex `uvlist-r1`: sàn hàng 1 dp, doc bộ đếm và E3, `mutate.py`, `measure.sh`, `measure.py` (thiết kế, mục 10) |
| `7cdd0b9` | `measure.py`, `measure.sh`: ca bắt buộc, log không có vòng đủ, hạn biên dịch |
| `8fc8847`, rồi hoàn nguyên | `Lives` nhận id của report thay vì sao chép: đo lại không đạt (mục "Sửa thử và đo lại `Flat paint`"); mã cuối của crate như `9664f3a` |
| còn lại | tài liệu, CODEMAP, công cụ đột biến và đo |

Pha 2 và pha 3 là **một** commit, khác kế hoạch: riêng pha 2 có mã chưa ai gọi, `clippy -D warnings` từ chối, và thêm `allow` tạm thì trái quy định không bản tạm.

## API công khai thêm

Mọi mục ghi `Experimental:`. Không tên hay chữ ký cũ nào đổi hoặc mất (`rustdoc_surface.py` ở hai bản: mọi dòng của `c5fa91e` còn nguyên, trừ khai báo của
`ElementKind`, `UiError`, `UiFrameStats` dài thêm; cả ba là `#[non_exhaustive]`; `Element` vẫn `Send`/`Sync` như trước).

| Nơi | Thêm |
|---|---|
| `components::Element` | `virtual_list` |
| `components::ElementKind` | biến thể `VirtualList` |
| `widgets::virtual_list` | `RowHeight` (`Fixed`), `VirtualRow` (`Header`, `Item`, `key`), `VirtualList` (`new`, `overscan`, `first_selected`, `index_of`), `VirtualListError` (`KeyMismatch`) |
| `widgets::list::ListHeader` | `new`, `collapsed`, `on_toggle` |
| `app::UiError` | biến thể `VirtualList`, `From<VirtualListError>` |
| `app::UiFrameStats` | `layout_passes`, `applies`, `row_calls`, `key_of_calls`, `virtual_key_scans` |

`ListHeader::{new, collapsed, on_toggle}` không có trong bảng API của thiết kế (§3.1). Phải thêm: Q2 cho app trả `VirtualRow::Header(ListHeader)`, mà kiểu đó chưa có hàm dựng công khai.
PM đã chấp nhận ba hàm này (`Experimental:`, 2026-12-17).

## Test

- `tests/virtual_list.rs`: 55 test có tên. `tests/virtual_list_model.rs`: 2. `tests/bench_virtual_list.rs`: 1 test thường, 1 bench. Trong crate: 13 test mới.
  (54 và 12 trước vòng sửa `uvlist-r1`; hai test thêm là ca biên của sàn chiều cao hàng, đỏ trước khi sửa: thiết kế, mục 10.1, #4.)
- **Đỏ trước**: pha 2: 10 trên 11 test đích đỏ ở assert (hàm rỗng); pha 3: 54 trên 54 test của `tests/virtual_list.rs` đỏ khi `UiApp` chưa dựng hàng. Ba test bit, mô hình ngẫu nhiên và
  test của bench viết **sau** khi mã đã chạy nên không có lượt đỏ riêng; khả năng bắt lỗi của chúng thấy ở bảng đột biến (V7, V10, V11, V25).
- **Mô hình ngẫu nhiên**: 160 hạt × 50 thao tác, `ListView` và `VirtualList` cùng dữ liệu (có nhóm thu mở). Sau mỗi thao tác so thông điệp, hàng hoạt động, focus, số nhấp, cuộn,
  widget với tới được, hộp hàng thấy được và danh sách vẽ. 51 ô phủ bắt buộc. Danh sách vẽ được so **trong cửa sổ**: khi `ScrollView` thò xuống dưới mép cửa sổ, `ListView` còn phát lệnh vẽ cho
  hàng không ai thấy, danh sách ảo thì không.
- **Golden mới, PM đã duyệt** (2026-12-17): `tests/golden/virtual_list/top_light.txt`, `top_dark.txt`, `row_9000_light.txt`.

## Đột biến

`changes/U-VIRTUAL-LIST/mutate.py` (29 đột biến: V1–V23 của thiết kế §5.4, V20 tách hai, thêm V24–V28), chạy trên home1 với mọi unit test, `virtual_list` và
`virtual_list_model`. **29 trên 29 bị bắt**, không cái nào hỏng biên dịch; chạy lại đủ 29 ở `578901f`, cùng kết quả.

Sau Codex `uvlist-r1`, `mutate.py` biên dịch và chạy test thành hai bước và chỉ tính "bị bắt" khi có tên test đỏ; quá thời gian hay tiến trình test chết là
`LỖI HẠ TẦNG`, không tính (thiết kế, mục 10.1, #1). Chạy lại đủ 29 bằng bản mới ở `84ae60e` (mã cuối): **29 trên 29 bị bắt, 0 sống, 0 không biên dịch,
0 lỗi hạ tầng**. Không đột biến nào mất test đỏ; bốn đột biến có thêm test đỏ: V4, V5 (+1: test tích hợp mới của sàn 1 dp), V22 (+1: unit test mới), V23
(+2: test tích hợp mới, và `first_selected_that_disagrees_with_the_rows_panics_in_debug`, test `should_panic` mà bản cũ không nhận tên). Danh sách đủ
test đỏ của lần chạy này: `mutations.txt`. Bảng dưới theo lần chạy này; cột cuối nêu tối đa hai test.

    python3 changes/U-VIRTUAL-LIST/mutate.py

| # | Đột biến | Số test đỏ | Ví dụ |
|---|---|---:|---|
| V1 | bỏ overscan: dải = hàng thấy được | 7 | `a_down_press_needs_no_correction_pass`, `a_huge_overscan_is_capped_at_64` |
| V2 | dự đoán bỏ phần độ lệch cuộn vừa đổi | 19 | `a_duplicate_key_found_while_scrolling_marks_the_layout_stale`, `a_duplicate_key_only_in_the_correction_range_keeps_the_first_apply` |
| V3 | bỏ lần áp thứ hai | 20 | `a_duplicate_key_only_in_the_correction_range_keeps_the_first_apply`, `a_list_below_other_content_is_covered_after_the_content_changes` |
| V4 | con của danh sách xếp từ hàng 0 | 32 | `a_down_press_needs_no_correction_pass`, `a_duplicate_key_only_in_the_correction_range_keeps_the_first_apply` |
| V5 | chiều cao danh sách = số hàng có node × chiều cao | 30 | `a_completed_click_chain_is_lost_when_its_row_leaves_and_returns`, `a_down_press_needs_no_correction_pass` |
| V6 | hộp của hàng hoạt động không có node = cả danh sách | 16 | `a_duplicate_key_only_in_the_correction_range_keeps_the_first_apply`, `a_total_beyond_max_dimension_is_clamped_and_end_reaches_the_last_reachable_row` |
| V7 | tin chỉ số cũ của hàng hoạt động, không so khoá | 4 | `deleting_or_moving_the_active_row_scans_key_of_but_never_calls_row`, `inserting_rows_above_keeps_the_active_item_by_key` |
| V8 | bỏ first_selected khi hàng hoạt động mất | 6 | `deleting_or_moving_the_active_row_scans_key_of_but_never_calls_row`, `deleting_the_active_row_falls_back_to_first_selected_then_the_first_row` |
| V9 | không chép disabled xuống hàng | 1 | `a_disabled_virtual_list_disables_every_materialized_row` |
| V10 | khung chỉ cuộn không dựng hàng trước layout | 4 | `a_duplicate_key_found_while_scrolling_marks_the_layout_stale`, `dragging_the_thumb_far_beyond_m_needs_no_correction` |
| V11 | khung chỉ cuộn áp mà không so với cây cũ | 1 | `materialization_bits_new_rows_fresh_list_structure_old_rows_retired` |
| V12 | trạng thái danh sách ảo sống qua đời node | 1 | `virtual_state_dies_with_the_list_life` |
| V13 | layout lại lỗi không bật layout_stale | 1 | `a_duplicate_key_found_while_scrolling_marks_the_layout_stale` |
| V14 | ↓ không dừng ở hàng cuối | 1 | `up_down_clamp_at_the_ends_and_home_end_jump` |
| V15 | gọi row cho mọi hàng mỗi lần dựng | 5 | `deleting_or_moving_the_active_row_scans_key_of_but_never_calls_row`, `random_reference_model_agrees_with_list_view` |
| V16 | phân loại bit bỏ qua số hàng | 5 | `classification_is_symmetric`, `classify_ignores_row_closures_and_marks_total_change_layout` |
| V17 | cuộn gọi view | 8 | `a_duplicate_key_found_while_scrolling_marks_the_layout_stale`, `a_wheel_notch_inside_the_overscan_keeps_the_rows` |
| V18 | lần áp thứ hai tính dải trước khi cuộn vào tầm nhìn | 16 | `a_duplicate_key_only_in_the_correction_range_keeps_the_first_apply`, `a_total_beyond_max_dimension_is_clamped_and_end_reaches_the_last_reachable_row` |
| V19 | chỉ layout lại khi độ lệch đổi, không khi có hàng mới | 7 | `a_list_below_other_content_is_covered_after_the_content_changes`, `deleting_rows_in_the_middle_keeps_the_active_key_with_and_without_index_of` |
| V20 | lần áp thứ hai lỗi không trả độ lệch cuộn | 1 | `a_duplicate_key_only_in_the_correction_range_keeps_the_first_apply` |
| V20b | lần áp thứ hai lỗi bật layout_stale | 1 | `a_duplicate_key_only_in_the_correction_range_keeps_the_first_apply` |
| V21 | tìm khoá bằng row thay key_of | 4 | `deleting_or_moving_the_active_row_scans_key_of_but_never_calls_row`, `left_on_an_item_jumps_to_its_header_and_toggles_it` |
| V22 | bỏ sàn chiều cao hàng | 3 | `heights_are_clamped_to_the_target_size_and_the_layout_limit`, `row_heights_below_min_target_or_not_finite_are_clamped_to_min_target` |
| V23 | nới dải bằng phép trừ, cộng thường | 61 | `a_click_does_not_scroll`, `a_completed_click_chain_is_lost_when_its_row_leaves_and_returns` |
| V24 | ScrollView lồng: chỉ tính độ lệch của vùng cuộn trong cùng | 1 | `nested_scroll_views_are_covered` |
| V25 | nhấn chuột ghi thứ tự con thay chỉ số hàng | 2 | `random_reference_model_agrees_with_list_view`, `the_random_scenarios_are_deterministic_and_cover_every_cell` |
| V26 | bỏ kiểm key_of khớp row | 1 | `a_key_of_that_disagrees_with_row_is_a_named_error` |
| V27 | tin index_of, không kiểm lại | 1 | `deleting_rows_in_the_middle_keeps_the_active_key_with_and_without_index_of` |
| V28 | bỏ kẹp số hàng theo giới hạn layout | 4 | `a_row_height_above_max_dimension_is_clamped`, `a_total_beyond_max_dimension_is_clamped_and_end_reaches_the_last_reachable_row` |

V14 chỉ bị unit test có sẵn của `ListView` bắt: ở danh sách ảo, chỉ số quá cuối không có khoá nên phím bị bỏ qua, kết quả giống hệt.

## Kết quả đo

Hai phần đo ở `e78a0e3`, 2026-12-17, dùng gần hết ba giờ cho phép. Log rút gọn (bỏ dòng của `cargo`): `ngan-sach.log`, `listview.log`; `measure.py <log>` tính lại
đúng các bảng dưới. Sau đó mã còn đổi một lần: `578901f`, xem cuối mục.

### Phần 1, ngân sách: đạt

10 vòng, 8 sạch (cần 8), 2 vòng loại vì hai lần chạy cùng bản lệch quá 3 %; tải 0,27–0,59. Nhiễu cùng bản của ↓ ở 10.000 hàng: 0,47 % (280 dp), 2,97 % (800 dp). p50 lớn nhất trong
các vòng sạch là 0,314 ms, ngưỡng 4 ms. Đơn vị ms; mỗi ô là trung vị của các vòng sạch.

| Tình huống | Hàng | 280 dp: p50 (nhỏ nhất … lớn nhất) / p95 / p99 | 800 dp: p50 (nhỏ nhất … lớn nhất) / p95 / p99 | Ngưỡng p50 | Kết luận |
|---|---:|---:|---:|---:|---|
| một lần nhấn ↓ | 10.000 | 0,175 (0,173 … 0,184) / 0,189 / 0,212 | 0,310 (0,303 … 0,314) / 0,323 / 0,359 | 4 | **đạt** |
| một lần nhấn ↓ | 300 | 0,178 (0,173 … 0,185) / 0,188 / 0,209 | 0,307 (0,305 … 0,314) / 0,331 / 0,366 |  |  |
| một lần nhấn ↓ | 100.000 | 0,176 (0,174 … 0,182) / 0,187 / 0,210 | 0,311 (0,304 … 0,317) / 0,325 / 0,348 |  |  |
| `ListView`: một lần nhấn ↓ | 300 | 1,736 (1,719 … 1,792) / 1,827 / 1,907 | 1,770 (1,749 … 1,782) / 1,862 / 2,008 |  |  |
| khung đầu | 10.000 | 0,122 (0,118 … 0,122) / 0,129 / 0,148 | 0,221 (0,211 … 0,223) / 0,228 / 0,255 | 5 | **đạt** |
| khung đầu | 100.000 | 0,126 (0,122 … 0,129) / 0,131 / 0,151 | 0,225 (0,217 … 0,230) / 0,232 / 0,269 |  |  |
| End từ đầu danh sách (hai lần áp) | 10.000 | 0,208 (0,207 … 0,213) / 0,223 / 0,251 | 0,420 (0,407 … 0,428) / 0,440 / 0,483 |  |  |
| con lăn một nấc | 10.000 | 0,093 (0,091 … 0,096) / 0,148 / 0,153 | 0,168 (0,166 … 0,169) / 0,250 / 0,259 |  |  |
| kéo con trượt tới 9/10 danh sách | 10.000 | 0,160 (0,158 … 0,163) / 0,168 / 0,190 | 0,298 (0,297 … 0,308) / 0,318 / 0,352 |  |  |
| xoá hàng hoạt động, không `index_of` (quét mọi khoá) | 10.000 | 1,019 (1,017 … 1,208) / 1,059 / 1,143 | 1,109 (1,108 … 1,297) / 1,196 / 1,297 |  |  |
| xoá hàng hoạt động, không `index_of` (quét mọi khoá) | 100.000 | 9,587 (9,582 … 11,551) / 10,205 / 12,078 | 9,674 (9,667 … 11,623) / 10,190 / 11,664 |  |  |

Thời gian của ↓ không tăng theo số hàng (300, 10.000, 100.000). Số hàng có node: 20 ở 280 dp, 38 ở 800 dp. Quét khoá ở 100.000 hàng tốn 9,6 ms, gần gấp đôi ước lượng ≈ 5 ms của
thiết kế: app có danh sách lớn mà hay xoá hàng nên đưa `index_of`.

### Phần 2, `ListView` và khung không có danh sách ảo: chưa đủ dữ liệu

8 vòng trong 80 phút, 6 sạch (cần 12), 2 nhiễm tải; tải 0,27–2,38. Không dòng nào được kết luận đạt hay không đạt. Số đo được, A = `c5fa91e`, B = `e78a0e3`:

| Tình huống | A p50 (ms) | B p50 (ms) | B so A (%) | Khoảng ≥ 95 % | Nhiễu cùng bản (%) |
|---|---:|---:|---:|---:|---:|
| Flat paint | 3,429 | 3,540 | +2,25 | +1,47 … +9,80 | 3,73 |
| Flat rebuild_same | 16,651 | 17,143 | +2,97 | +2,72 … +3,87 | 0,21 |
| Flat rebuild_churn | 17,380 | 17,500 | +0,70 | +0,42 … +1,31 | 0,66 |
| Keyed paint | 2,494 | 2,514 | +1,71 | −2,66 … +5,13 | 3,18 |
| Keyed rebuild_same | 23,722 | 24,063 | +1,46 | +1,04 … +1,81 | 0,16 |
| Keyed rebuild_churn | 23,867 | 24,214 | +1,58 | +1,09 … +2,04 | 0,15 |
| list unchanged | 3,234 | 3,088 | −4,54 | −5,05 … −3,77 | 0,52 |
| list scroll | 68,846 | 67,382 | −2,08 | −2,82 … −0,95 | 1,14 |
| list rebuild_labels | 81,097 | 80,250 | −1,00 | −2,75 … +1,42 | 0,69 |

### Chậm thấy được ở `Flat rebuild_same`, và bản sửa

Dù chưa đủ vòng, `Flat rebuild_same` chậm đều khoảng 3 % với nhiễu 0,2 %, nên được xem là thật. Nghi phạm: `layouts.rs` chép một `Option<RowGrid>` vào **mọi** nút, kể cả cây không có
danh sách ảo. `578901f` chuyển lưới hàng ra một bảng riêng chỉ có phần tử cho danh sách ảo; hành vi không đổi.

Chẩn đoán sau khi sửa (`chan-doan.log`; năm lượt A B C C B A, **không** phải phép đo theo quy tắc trên vì tải lên tới 1,6–7,3). Số là chênh của p50 **nhỏ nhất** trong mười lần chạy so với A;
trung vị ở tải này quá nhiễu để đọc:

| Tình huống | B = trước sửa | C = sau sửa |
|---|---:|---:|
| Flat paint | +3,9 % | +2,3 % |
| Flat rebuild_same | +2,9 % | +0,5 % |
| Flat rebuild_churn | +2,2 % | +0,4 % |
| Keyed paint | −0,1 % | −2,1 % |
| Keyed rebuild_same | +1,4 % | +0,2 % |
| Keyed rebuild_churn | +1,6 % | +0,7 % |

Số này ủng hộ bản sửa nhưng không thay được phần 2: ở mã cuối, kết luận về hồi quy `ListView` và khung thường vẫn là **chưa đủ dữ liệu**.

### Phần 2 đo lại trên mã cuối (sau Codex `uvlist-r1`): chưa đủ dữ liệu

A = `c5fa91e`, B = `211e7fc` (mã của crate như `84ae60e`), 2026-12-17, theo kế hoạch ghi trước ở thiết kế, mục 10.2; home1 dùng chung với một agent
khác. Hai lần `measure.sh 2`: lần một 06:21–08:07 UTC (`measure.sh 2 99 95`, dừng vì hết giờ trước B2 của vòng 8), lần hai 08:08–09:50 UTC
(`measure.sh 2 99 103`, dừng vì chờ tải quá 30 phút trong vòng 7, đúng quy tắc). Log rút gọn: `listview-r1a.log`, `listview-r1b.log`;
`measure.py listview-r1a.log listview-r1b.log` tính lại đúng bảng dưới (bỏ hai vòng dở cuối mỗi log).

**15 vòng đủ, 7 sạch (cần 12)**, 2 nhiễm tải (tải tới 2,73 và 3,45), 6 nhiễm chế độ (hai lần chạy cùng bản lệch > 3 % ở một ca canh; xét
lệch lớn nhất mỗi vòng: ba vòng ở bản A, ba ở bản B; lớn nhất 8,7 % ở `Flat rebuild_same` của A); tải 0,27–3,45. Dừng lúc 09:54, sớm 27 phút so với ngân sách 4 giờ: lần đo kế phải biên dịch
lại hai bản (~9 phút) và cần thêm 5 vòng sạch (mỗi vòng ≥ 4,5 phút, tỉ lệ sạch tới đó 7/15), nên không thể đạt 12 trong ngân sách. Theo quy tắc,
**mọi dòng là chưa đủ dữ liệu**; số dưới chỉ để đọc, không kết luận đạt hay không đạt.

| Tình huống | A p50 (ms) | B p50 (ms) | B so A (%) | Khoảng ≥ 95 % | Nhiễu cùng bản (%) | Mọi vòng (%) | Kết luận |
|---|---:|---:|---:|---:|---:|---:|---|
| Flat paint | 3,333 | 3,399 | +2,06 | −3,47 … +4,35 | 0,22 | +1,77 | chưa đủ dữ liệu |
| Flat rebuild_same | 16,624 | 16,712 | +0,45 | +0,17 … +0,79 | 0,16 | +0,45 | chưa đủ dữ liệu |
| Flat rebuild_churn | 17,200 | 17,133 | −0,39 | −1,97 … +0,26 | 0,42 | −0,69 | chưa đủ dữ liệu |
| Keyed paint | 2,502 | 2,432 | −4,58 | −5,19 … −1,23 | 4,64 | −4,58 | chưa đủ dữ liệu |
| Keyed rebuild_same | 23,743 | 23,850 | +0,22 | +0,09 … +0,69 | 0,18 | +0,33 | chưa đủ dữ liệu |
| Keyed rebuild_churn | 23,838 | 23,997 | +0,65 | +0,32 … +0,81 | 0,28 | +0,64 | chưa đủ dữ liệu |
| list unchanged | 3,232 | 3,140 | −2,81 | −3,01 … −2,63 | 0,27 | −2,95 | chưa đủ dữ liệu |
| list scroll | 69,151 | 68,377 | −1,12 | −4,78 … +0,12 | 0,36 | −1,26 | chưa đủ dữ liệu |
| list rebuild_labels | 81,159 | 81,193 | −0,78 | −3,90 … +1,21 | 0,52 | −0,47 | chưa đủ dữ liệu |

Đọc (không phải kết luận): `Flat rebuild_same`, ca chậm ~3 % ở `e78a0e3`, nay +0,45 % với khoảng +0,17 … +0,79, khớp chẩn đoán của `578901f`.
`Flat paint` có trung vị +2,06 %, trên ngưỡng +2 %, nhưng khoảng −3,47 … +4,35 không phân giải được; ở `e78a0e3` nó cũng là +2,25 % (khoảng
+1,47 … +9,80). Đây là ca cần xem nếu đo lại trên máy yên; chưa bisect.

### Phần 2 đo thêm (`uvlist-measure2`): chưa đủ dữ liệu

Theo kế hoạch ghi trước (thiết kế, cuối mục 10.2): A = `c5fa91e`, B = `043bcad` (mã của crate như `84ae60e`), 2026-12-17, ngân sách 3 giờ không kể
biên dịch; home1 dùng chung với một agent khác đang build và chạy cổng. Ba lần `measure.sh 2`, mỗi lần biên dịch lại hai bản:

| Log | Lệnh | Giờ đo (UTC) | Vòng đủ | Sạch | Nhiễm tải | Nhiễm chế độ | Tải (mẫu trước/sau mỗi lần chạy) | Dừng vì |
|---|---|---|---:|---:|---:|---:|---|---|
| `listview-r2a.log` | `measure.sh 2 10 95` | 10:07–11:38 | 8 | 3 | 4 | 1 | 0,27–3,30 | hết giờ trước B2 của vòng 8 |
| `listview-r2b.log` | `measure.sh 2 5 88` | 11:49–12:30 | 5 | 0 | 3 | 2 | 0,27–3,32 | đủ 5 vòng |
| `listview-r2c.log` | `measure.sh 2 99 46` | 12:39–13:22 | 4 | 0 | 0 | 4 | 0,27–0,69 (vòng dở bị bỏ: tới 2,94) | hết giờ trước B1 của vòng 4 |

`measure.py listview-r1a.log listview-r1b.log listview-r2a.log listview-r2b.log listview-r2c.log` tính lại đúng bảng dưới (bỏ vòng dở cuối của
`r1a`, `r1b`, `r2a`, `r2c`). **Gộp: 32 vòng đủ, 10 sạch (cần 12)**, 9 nhiễm tải, 13 nhiễm chế độ; tải 0,27–3,45. Ngân sách hết trước vòng sạch thứ 12,
nên theo quy tắc **mọi dòng là chưa đủ dữ liệu**; số dưới chỉ để đọc. Cả 13 vòng nhiễm chế độ (6 ở r1, 7 mới) có mọi mẫu tải
< 0,75, lệch 3–11 % ở cả A lẫn B: tải ngắn của agent kia mà trung bình 1 phút không thấy là giải thích có thể, chưa kiểm.

| Tình huống | A p50 (ms) | B p50 (ms) | B so A (%) | Khoảng ≥ 95 % | Nhiễu cùng bản (%) | Mọi vòng (%) | Kết luận |
|---|---:|---:|---:|---:|---:|---:|---|
| Flat paint | 3,333 | 3,399 | +1,96 | +1,33 … +4,10 | 0,22 | +1,78 | chưa đủ dữ liệu |
| Flat rebuild_same | 16,617 | 16,699 | +0,49 | +0,23 … +0,67 | 0,15 | +0,36 | chưa đủ dữ liệu |
| Flat rebuild_churn | 17,256 | 17,138 | −0,70 | −0,96 … +0,05 | 0,48 | −0,77 | chưa đủ dữ liệu |
| Keyed paint | 2,499 | 2,426 | −4,70 | −5,17 … −2,40 | 3,26 | −3,81 | chưa đủ dữ liệu |
| Keyed rebuild_same | 23,751 | 23,849 | +0,23 | +0,13 … +0,58 | 0,13 | +0,37 | chưa đủ dữ liệu |
| Keyed rebuild_churn | 23,854 | 23,996 | +0,58 | +0,37 … +0,80 | 0,27 | +0,59 | chưa đủ dữ liệu |
| list unchanged | 3,232 | 3,142 | −2,80 | −2,96 … −2,63 | 0,20 | −2,83 | chưa đủ dữ liệu |
| list scroll | 68,853 | 67,594 | −1,44 | −2,80 … −0,87 | 0,45 | −1,27 | chưa đủ dữ liệu |
| list rebuild_labels | 81,105 | 79,909 | −0,89 | −2,41 … +0,35 | 0,34 | −0,48 | chưa đủ dữ liệu |

Đọc (không phải kết luận): ngay cả khi đủ 12 vòng, hai dòng sẽ chưa phân giải nếu khoảng giữ độ rộng này: `Flat paint` (cận trên cách trung vị
2,14 điểm) và `Keyed paint` (2,30 điểm). Ở `Flat paint` cận dưới +1,33 > 0, và trung vị qua mọi vòng (+1,78) cùng hướng với r1 (+2,06) và
`e78a0e3` (+2,25): có thể có chậm thật khoảng 1–4 %, nhưng không đủ để nói vượt +2 %. Bisect `Flat paint` theo kế hoạch **không chạy**: điều kiện là
≥ 12 vòng sạch và còn ngân sách, cả hai không thỏa. Kịch bản đã soạn (năm bản A, `edaa9a3`, `2c743c3`, `578901f`, B) chưa chạy lần nào.

### Bisect `Flat paint` (`uvlist-bisect`): chưa phân giải theo quy tắc; chênh bắt đầu ở `2c743c3`

Chẩn đoán, không phải phép đo của phần 2 và không đổi kết luận nào ở trên. Kế hoạch và quy tắc ghi trước khi đo (`1790856`; thiết kế, cuối mục 10.2).
2026-12-17, 13:40–16:32 UTC, hai lần chạy, hết ngân sách 3 giờ. Năm bản: A = `c5fa91e`, P = `edaa9a3`, Q = `2c743c3`, R = `578901f`, B = `043bcad` (mã của
crate như `84ae60e`). Log rút gọn: `bisect-a.log`, `bisect-b.log`; hai lần chạy dùng đúng cùng năm tệp chạy (cùng sha256).

**Vòng** (cặp lượt `A P Q R B` + `B R Q P A`): 16 đủ, **8 sạch (cần 12)**, 0 nhiễm tải, 8 nhiễm chế độ; tải 0,27–0,62 (lượt dở cuối bị bỏ: tới 1,68). Không bước nào đủ điều kiện kết luận.
Cột phải là cách tính của kế hoạch cũ (từng lượt, chỉ loại theo tải: 33 lượt đủ, giữ cả 33), chỉ để đọc. p50 là trung vị, đơn vị ms; "bước" là chênh so với bản ngay trước.

| Bản | p50 (8 vòng sạch) | so A (%) | bước (%) | p50 (33 lượt) | so A (%) | bước (%) |
|---|---:|---:|---:|---:|---:|---:|
| A `c5fa91e` | 3,425 | | | 3,345 | | |
| P `edaa9a3` | 3,424 | +0,86 [−3,06 … +3,29] | +0,86 [−3,06 … +3,29] | 3,380 | +0,42 [−0,66 … +2,17] | +0,42 [−0,66 … +2,17] |
| Q `2c743c3` | 3,545 | +4,31 [+1,50 … +6,25] | +3,57 [+0,81 … +7,19] | 3,489 | +4,53 [+4,00 … +4,85] | **+3,94 [+3,01 … +4,79]** |
| R `578901f` | 3,432 | +0,55 [−1,60 … +7,36] | −3,00 [−6,01 … +2,90] | 3,434 | +2,60 [+1,13 … +3,25] | −1,61 [−3,90 … −1,18] |
| B `043bcad` | 3,444 | +1,85 [−2,46 … +5,05] | +0,37 [−4,98 … +3,53] | 3,405 | +2,25 [+1,47 … +2,87] | −0,76 [−1,22 … +2,53] |

**Vì sao khoảng rộng** (đọc sau khi thấy số, không có trong kế hoạch): p50 của một tiến trình rơi vào một trong hai chế độ cách nhau khoảng 4–6 %, ở cả năm bản và ở tải
thấp (A: khoảng hai phần ba số lần chạy ở 3,32–3,36, phần còn lại ở 3,41–3,54). Trong chế độ nhanh số rất chặt; tứ phân vị dưới của 33 lượt: A 3,332, P 3,324, Q 3,482,
R 3,429, B 3,398, tức so A −0,2, +4,5, +2,9, +2,0 %. Vì sao có hai chế độ: chưa kiểm (có thể do chỗ đặt bộ nhớ, đổi theo từng tiến trình).

**Cơ chế, đọc từ mã và mã máy** (`objdump` của năm tệp chạy, bỏ địa chỉ rồi so từng hàm):

- **`edaa9a3`**: không thấy chậm. Đường vẽ phẳng không đi qua `list_ring`.
- **`2c743c3`**: khi vẽ, mỗi nút gọi `layouts::effective_padding`, và hàm này gọi `kind_layout` chỉ để lấy `padding`. Commit thêm trường `grid: Option<RowGrid>` vào `KindLayout`
  và một nhánh tính `RowGrid::of` trong `kind_layout`. Ở A và P, trình biên dịch nhúng bản rút gọn của `kind_layout` (một bảng nhảy rồi đọc vài số) vào `effective_padding`;
  ở Q nó thôi làm vậy: mỗi nút gọi bản đầy đủ, cất bốn thanh ghi, lấy 56 byte ngăn xếp và ghi cả cấu trúc.
- **`578901f`** gỡ trường đó (mục trên, vì `Flat rebuild_same`) và `effective_padding` trở lại dạng của A. Q và R chỉ khác 9 hàm; trên đường vẽ chỉ có `paint_frames`,
  `effective_padding`, `kind_layout`. Phần chậm này **đã được sửa**.
- **Phần còn lại, khoảng +2 % ở B**: không chỉ ra được đoạn mã nào. Mã nguồn không thêm việc nào cho một nút nhãn hay nút bấm; cỡ của `Element` không đổi (304 byte);
  `button::paint`, `label::paint`, `paint_surface`, `Painter::*`, `UiRuntime::state` và hàm băm của nó có mã máy giống hệt A. `paint_frames` (754 lệnh, A 759) được phân thanh ghi khác, với
  nhiều lệnh chạm ngăn xếp hơn (301, A 277). Đó là giải thích có thể, chưa kiểm. `Keyed paint`, đi qua đúng các hàm này, lại **nhanh hơn** A (−3,00 %
  [−6,78 … −2,59] ở 33 lượt), nên đây không phải một chi phí cộng thêm cho mỗi nút. R và B không khác hàm nào trên đường vẽ mà chế độ nhanh vẫn lệch 0,9 %: riêng chỗ đặt mã đã gây
  chênh cỡ đó.

**Đề xuất, chưa làm** (PM quyết):

1. Không sửa mã vì phần +2 % còn lại: chưa có nguyên nhân để sửa.
2. (Đã thử sau đó và bỏ vì chậm hơn: mục kế.) Nếu muốn chặn cơ chế của `2c743c3` tái diễn: tách `kind_padding(kind, theme) -> Insets` khỏi `kind_layout`; `kind_layout` lấy `padding` từ nó và `effective_padding` gọi thẳng nó.
   Hành vi không đổi, và chi phí vẽ không còn phụ thuộc cỡ của `KindLayout`. Cũng bỏ được một lời gọi thừa: vẽ một `TextArea` hiện chuẩn hoá cả chữ của nó cho `layout_rows` (`normalized_multiline`) rồi bỏ kết quả; `main` cũng vậy. Không hứa lấy lại +2 %.

### Sửa thử và đo lại `Flat paint` (`uvlist-padfix`): không đạt, đã hoàn nguyên

Kế hoạch ghi trước khi đo: thiết kế, cuối mục 10.2. Log: `listview-r3a.log` (phép đo), `padfix-chan-doan.log` (chẩn đoán, home1 có tải 1,7–8). **Không bản sửa nào được giữ**: mã của crate ở
cuối nhánh giống hệt `9664f3a`, nên phép đo của bản sửa không phải số của mã cuối; với mã cuối, `Flat paint` vẫn là **chưa đủ dữ liệu** (+1,96 % [+1,33 … +4,10], 10 vòng sạch).

**`Flat paint` không vẽ danh sách nào**: cây `Flat` của `bench_rebuild` là một `Stack` 9.999 nhãn và nút. Một khung được chạy từng lệnh bằng `ptrace` (tất định, không phụ thuộc tải). So với A, B thêm:

| Nơi | Thêm ở B | Bằng chứng |
|---|---|---|
| `paint_frames`, mỗi nút | +6 lệnh, +12 lệnh chạm ngăn xếp (1.340.194 → 1.400.191; 350.082 → 470.092 mỗi khung) | phân thanh ghi khác; mã nguồn mỗi nút chỉ thêm biến thể `VirtualList` vào các `match` và `list_ring` nhận `runtime` |
| `malloc`, `realloc`, `memcpy` trong libc, mỗi nút | +87 lệnh (3.595.192 → 4.465.877 mỗi khung) | số lần cấp phát như nhau (10.003); đường đi trong `malloc` dài hơn |
| mỗi khung | `take_virtual_calls` và ba phép gán bộ đếm | `UiApp::redraw`; tổng phần `handle` và `route` +40 lệnh |
| `effective_padding`, `button::paint`, `label::paint`, `paint_surface`, `Painter::*`, `hash_one`, `text_frames`, `area_frames` | 0 | cùng số lệnh; `seal_frame_bits` và `UiRuntime::state` lệch dưới 0,1 % |

**Nguyên nhân: bố cục heap mà lần dựng để lại, không phải mã vẽ.**

- `apply_tree` (`2c743c3`) giải phóng `ReconcileReport` trước layout; A giữ nó tới hết `rebuild`. Bản thử H chỉ khác B ở chỗ giữ report sống tới hết `build_frame`. Hai bản khác 4 hàm (`route`, `build_frame`,
  `apply_tree`, `Lives::of`), không hàm nào vẽ, vậy mà `Flat paint` của H so với B là −2,59 % [−2,75 … −2,25] (40 cặp tiến trình).
- Mỗi khung chịu khoảng 790 lỗi trang, ở mọi bản. Đặt cố định ngưỡng `mmap` và `trim` của glibc thì lỗi trang gần như hết, p50 từ ~3,5 xuống ~2,5 ms, và thứ tự các bản đổi: B so A +5,87 %, H so A +5,88 %, M so A
  +1,46 %. Tức gần 30 % của `Flat paint` là chi phí bộ nhớ, và chênh vài phần trăm giữa hai bản đổi theo cách bộ cấp phát được cấu hình.
- Chưa kiểm: vì sao bố cục này chậm hơn bố cục kia (bộ đệm CPU, TLB hay đường đi trong `malloc`), và phần của riêng `paint_frames`. Gọi thẳng `paint()` thì B ngang A: +0,20 % [−0,55 … +0,65], 24 cặp.

**Hai bản sửa đã thử:**

1. `kind_padding` tách khỏi `kind_layout` (đề xuất ở mục trên): **bỏ, không commit**. `effective_padding` ở B vốn đã chạy đúng số lệnh như A. Tách ra thì nó được nhúng vào `paint_frames`: bớt 9 lệnh mỗi nút nhưng chậm hơn,
   `Flat paint` so B +1,66 % [+0,51 … +2,24]; gọi thẳng `paint()` so A: Flat +1,84 %, Keyed +3,24 %.
2. `Lives::of` nhận luôn các danh sách của report (`8fc8847`, bản M): bớt một lần sao chép mỗi id mới. Chẩn đoán cho −0,77 % so B [−1,68 … −0,56], nên được đo chính thức.

**Phép đo** (A = `c5fa91e`, B = `cc410c5`, mã của crate như `8fc8847`; `measure.sh 2 99 103`, 17:41–19:20 UTC, một lần chạy): 18 vòng đủ, **15 sạch (cần 12)**, 0 nhiễm tải, 3 nhiễm chế độ; tải 0,27–0,76;
một vòng dở cuối bị bỏ.

| Tình huống | A p50 (ms) | B p50 (ms) | B so A (%) | Khoảng ≥ 95 % | Nhiễu cùng bản (%) | Mọi vòng (%) | Kết luận |
|---|---:|---:|---:|---:|---:|---:|---|
| Flat paint | 3,341 | 3,458 | +2,64 | +0,83 … +3,95 | 0,88 | +2,75 | **không đạt** |
| Flat rebuild_same | 16,631 | 16,572 | −0,38 | −0,54 … −0,06 | 0,17 | −0,33 | đạt |
| Flat rebuild_churn | 17,263 | 17,476 | +0,70 | +0,18 … +1,47 | 0,48 | +0,66 | đạt |
| Keyed paint | 2,497 | 2,606 | +4,39 | +3,54 … +6,03 | 0,52 | +4,54 | **không đạt** |
| Keyed rebuild_same | 23,765 | 23,760 | +0,10 | −0,07 … +0,19 | 0,25 | +0,08 | đạt |
| Keyed rebuild_churn | 23,884 | 23,882 | −0,07 | −0,13 … +0,27 | 0,21 | −0,05 | đạt |
| list unchanged | 3,233 | 3,112 | −3,86 | −3,97 … −3,69 | 0,21 | −3,87 | đạt |
| list scroll | 68,388 | 67,711 | −0,84 | −1,41 … −0,56 | 0,51 | −0,97 | đạt |
| list rebuild_labels | 80,761 | 80,409 | −0,38 | −0,80 … −0,25 | 0,59 | −0,45 | đạt |

Bản sửa không hạ được `Flat paint`, và đẩy `Keyed paint` từ −4,70 % (mã `84ae60e`, 10 vòng sạch) lên +4,39 %, dù mã máy của các hàm vẽ ở B và M giống hệt nhau. Vì vậy nó được hoàn nguyên. Không đo thêm đợt nào: chọn bản
theo số của hai ca này là chọn một bố cục heap may mắn, không phải sửa mã vẽ.

### Kiểm lại ngân sách ở mã cuối

Phần 1 đo trước bản sửa layout. Hai lần chạy `bench_virtual_list` ở `578901f` (`kiem-lai.log`, cùng cách ghim lõi, tải 1 phút 0,28–0,56; chỉ để kiểm, không đủ vòng để tự nó là phép đo):
↓ ở 10.000 hàng p50 0,174 và 0,178 ms (280 dp), 0,303 và 0,302 ms (800 dp); khung đầu 0,114–0,115 và 0,211–0,212 ms. Khớp phần 1.

## Điều lệch so với thiết kế, và điều chưa kiểm

- Sàn chiều cao hàng là `controls.min_target` của theme nhưng không thấp hơn 1 dp (thêm sau Codex `uvlist-r1`; thiết kế, mục 10.1, #4): theme đặt
  `min_target` dương cực nhỏ không làm mọi hàng có node. Số hàng có node nhiều nhất `⌈H/sàn⌉ + 3 + 2·overscan`.
- Vùng nhìn chạm đúng mép một hàng thì hàng kế cũng được tính là thấy (dung sai một pixel). Ở vùng nhìn 280 dp, hàng 28 dp, dải đầu là 0–14, không phải 0–13.
- Khung đầu (chưa có layout) dựng hàng theo chiều cao **cửa sổ**, nên nhiều hơn vùng nhìn cần; khung dựng lại kế tiếp thu về.
- Nhả phím không xin khung (thiết kế §5.5 để ngỏ): một lần nhấn ↓ là đúng một khung.
- Chưa kiểm: cửa sổ thật, bộ gõ thật, GPU; phông chữ thật trong bench (đo chữ giả, như `bench_list_rows`); bộ nhớ.
- V2 (`Estimated`) không làm, chờ chủ dự án (Q6).
