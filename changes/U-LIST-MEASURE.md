# U-LIST-MEASURE: `ListView` đo chữ thật

Phát hiện khi chụp trang gallery với phông thật (U-GAL1): `RowGeometry` của danh sách dùng số đo **danh nghĩa**
(`tabs::nominal`, 0,5 em mỗi ký tự) để đặt và cắt chữ huy hiệu, chữ chính + phụ và chữ cuối hàng (`trailing`), nên với
phông thật chữ cuối hàng bị cắt hoặc lệch khỏi mép phải (hàng hẹp, có huy hiệu). WP này thay số đo danh nghĩa bằng số đo
thật, nhớ theo khoá, và cắt chữ ở ranh giới grapheme.

Không đổi API công khai, `Cargo.toml`, `Cargo.lock`, `deny.toml`, `rust-toolchain.toml`, `.github`; không đổi rev engine;
không thêm phụ thuộc. Không làm ảnh gallery (PM cập nhật sau).

## Phạm vi

- `widgets/list.rs`: `RowTexts` (bộ nhớ đệm số đo và hình học của các hàng thấy được), `measure_rows` (tính hình học của các
  hàng thấy được, đo mọi chuỗi nó cần), `RowHost` (lượt r3: hai phép đo của host, bề rộng liền chuỗi và bảng vị trí con
  trỏ), `RowMeasure` (nguồn số đo: `Measuring` có host, `Reading` chỉ đọc), `cut` (lượt r3: chốt chỗ cắt bằng số đo liền chuỗi; lượt r4: pha dự phòng `cut_bisect`),
  `RowGeometry::compute` (mô hình mép duy nhất), `TextSlot` (vùng, tung độ gốc, `keep`: số byte được vẽ; gốc chữ là mép trái
  vùng), `paint_entry` vẽ `chuỗi[..keep]` theo hình học đã tính.
- `widgets/text_input.rs`: `CaretStops::fit` và `fit_within` (tiền tố dài nhất vừa một bề rộng, cắt ở ranh giới của bảng);
  `single_line` thành `pub(crate)` (lượt r3).
- `dispatch.rs` (lượt r3): `InputIndex::has_list_entries`, cờ "cây có hàng danh sách" ghi trong lượt dựng chỉ mục.
- `paint.rs`: `PaintInput::row_texts` (`pub(crate)`), `visible` thành `pub(crate)` (cùng điều kiện "hàng thấy được").
- `app.rs`: `UiApp::row_texts` và `measure_list_rows` (gọi ngay trước khi vẽ; lượt r3: nguồn `HostRows`, bỏ qua khi cây không
  có hàng danh sách).
- Test: `widgets/list.rs` (`mod tests`), `tests/list.rs`, `tests/list_text_clip.rs` (lượt r2); golden
  `tests/golden/list/narrow_badge_trailing_light.txt`.

## Quyết định

1. **Một đường đo, không có đường thứ hai** (lượt r3 tách hai vai trò, xem "Quy tắc duy nhất" ở mục "Sửa theo Codex
   list-measure-r3": số quyết định là `UiHost::measure_text` của chính chuỗi sẽ vẽ; đường dưới đây chỉ còn **đề xuất** chỗ
   cắt). Painter và `UiCx` không lộ API đo chữ (paint không có host). Đường đo chữ thật
   đã có là của ô nhập văn bản (U8b): `with_caret_metrics` trong `app.rs` chọn `UiHost::caret_metrics` của host, không có thì
   `CachedMeasureCaret` (bản đo theo đoạn trên `UiHost::measure_text`, nhớ bề rộng đoạn trong `SegmentWidths`), rồi
   `CaretStops::measure` dựng bảng hoành độ tại **mọi ranh giới grapheme**. Danh sách dùng đúng đường đó, kể cả bộ nhớ đoạn
   `SegmentWidths` chung với ô nhập. `UiApp::redraw` gọi `measure_list_rows` ngay trước `compute_text_frames`/vẽ (cùng chỗ ô
   nhập đo), và vẽ chỉ **đọc** `RowTexts` qua `PaintInput` (từ lượt r2: đọc hình học đã tính của hàng). `Context` của engine được ghim chỉ có `measure_text`, nên trên
   engine thật đường này là `CachedMeasureCaret` trên `Context::measure_text`.
2. **Khoá và bộ nhớ đệm.** `RowTexts` nhớ `CaretStops` theo (văn bản, kiểu chữ) trong một lần chuẩn bị có (scale, thế hệ chữ
   của UI): scale hay thế hệ chữ khác lần trước thì bỏ hết (thế hệ chữ của UI tăng khi `UiHost::text_generation` đổi, như ô
   nhập và canvas K6). Chuỗi đã có không bao giờ đo lại; đếm tất định ở `RowTexts::measured` (chỉ test). Chỉ hàng **thấy
   được** (`paint::visible`, cùng điều kiện paint dùng để vẽ) được chuẩn bị, nên hàng ngoài khung không tốn lần đo nào.
   **Giới hạn số mục** (lượt r2 sửa cách ghi, Codex list-measure-r2 #3): quá 4.096 **chuỗi** thì chỉ giữ chuỗi của lần
   chuẩn bị hiện tại (như `SegmentWidths`); tức là giới hạn số mục **sau khi dọn** (≤ max(4.096, số chuỗi của các hàng thấy
   được)), không phải giới hạn bộ nhớ: mỗi mục giữ một bản sao chuỗi và hai bảng theo số grapheme, nên chuỗi dài tốn nhiều
   hơn mà không tăng số mục. Chuỗi bị dọn (hàng đã ra khỏi khung) được **đo lại** nếu hàng của nó thấy được lại. Chọn giữ
   giới hạn theo số mục (không theo byte) vì chuỗi của hàng danh sách ngắn và giới hạn này giống `SegmentWidths` của ô nhập;
   giới hạn theo byte cần đếm byte của chuỗi và bảng ở mỗi lần thêm/dọn, không đổi được trường hợp xấu nhất (các hàng
   thấy được luôn được giữ).
3. **Hình học.** Thứ tự và quy tắc vùng như U-LIST (chữ cuối hàng trước, tối đa `TRAILING_SHARE` = 0,4 bề rộng hàng và
   không đè icon; rồi huy hiệu; rồi chữ chính), chỉ đổi nguồn số đo và thêm phép cắt:
   - **mô hình mép duy nhất** (lượt r2, Codex list-measure-r2 #2; doc của `RowGeometry::compute`): mọi mép trái và phải của
     vùng chữ nằm trên lưới pixel của scale, và **gốc chữ là mép trái vùng** (`TextSlot::origin`, không còn trường gốc
     riêng), nên chỗ cho chữ đúng bằng bề rộng vùng và clip bắt đầu đúng ở gốc chữ. `right` = mép phải hàng − pad (làm tròn
     xuống); `content_start` = sau icon đã snap + gap, hay sau phần thụt vào (làm tròn lên); chữ cuối hàng
     `[xuống(right − bề rộng vẽ), right]`; `content_right` = mép trái chữ cuối hàng − gap (làm tròn xuống); chữ huy hiệu
     `[content_start, min(main_left, content_right)]` với `main_left` = `content_start` + bề rộng chữ huy hiệu + gap (làm
     tròn lên); chữ chính `[main_left, content_right]`; tiêu đề nhóm `[sau icon, right]`;
   - mỗi đoạn chữ giữ một **tiền tố đã xác nhận vừa** vùng của nó, cắt ở **ranh giới grapheme** (ứng viên từ
     `CaretStops::fit`, chốt bằng `cut`); bảo đảm chính xác (lượt r4, quyết định của PM) ở mục "Sửa theo Codex
     list-measure-r4": tiền tố **dài nhất** vừa khi bề rộng tiền tố của host đơn điệu, cực đại cục bộ với mọi host. Không
     tiền tố nào được xác nhận vừa thì `keep = 0` và không vẽ (đường "không đủ chỗ" như cũ: vùng rộng 0 thì không vẽ). Vẫn
     cắt theo vùng như cũ (chặn phần nhô của glyph);
   - **đo tiền tố như sẽ vẽ** (lượt r2, Codex list-measure-r2 #1; lượt r3 thay bằng quy tắc duy nhất): hợp đồng
     `CaretMetrics` cho phép host lấy vị trí con trỏ từ bố cục cả chuỗi, nên vị trí trong bảng của cả chuỗi không chắc bằng
     bề rộng của tiền tố đứng riêng (`AV`: bảng `[0, 6, 14]`, `A` riêng rộng 8). Từ r3: **mọi** bề rộng quyết định (giữ
     nguyên hay cắt, mép đặt theo bề rộng chữ) là số đo liền chuỗi của chính chuỗi sẽ vẽ; bảng chỉ đề xuất ứng viên, `cut`
     xác nhận nó (lùi khi vượt, tiến khi grapheme kế còn vừa; tối đa 8 lần đo mỗi đoạn chữ). Mọi số đo được nhớ theo (văn
     bản, kiểu chữ);
   - chữ chính + phụ vẫn là **một** `TextPrimitive` (span chỉ đổi cỡ thành cỡ `caption` cho chữ phụ). Primitive có hai đoạn
     dàn riêng (engine shape hai đoạn khác cỡ thành hai lượt nối tiếp; host chỉ đo được một kiểu chữ mỗi lần): **đầu**
     `chính + khoảng hở` (`body`, từ lượt r2 đo là **một** chuỗi) và chữ phụ (`body` với cỡ `caption`); bề rộng phần vẽ là
     tổng bề rộng liền chuỗi của hai đoạn **của chính phần vẽ** (r3). Chữ phụ bị cắt trước, không còn grapheme nào của nó
     thì bỏ luôn khoảng hở; đầu không vừa thì cắt chữ chính;
   - chữ cuối hàng bị cắt (vượt 0,4 hàng hay phần còn lại) thì vùng của nó co theo phần được giữ, vẫn sát mép phải. Gốc
     của nó snap **xuống** lưới pixel (trước đây làm tròn), nên chữ giữ lại luôn kết thúc trước mép phải; vùng có thể rộng hơn
     phần chữ dưới một pixel vật lý;
   - chiều cao dùng để căn giữa theo chiều dọc là chiều cao **một dòng** của kiểu chữ (1,25 × cỡ, như engine), bằng số đo
     danh nghĩa cũ với chuỗi một dòng.
4. **Hình học tính một lần** (lượt r2): đo phần vẽ cần host, mà vẽ không có host, nên `UiApp` tính `RowGeometry` của mỗi
   hàng thấy được ngay trước khi vẽ (`measure_rows` → `RowTexts::prepare_row`, nguồn `Measuring`: đo mọi chuỗi hình học hỏi,
   kể cả tiền tố), giữ theo (chỉ số node, `rect`), và `paint_entry` vẽ đúng hình học đó (`RowTexts::row`). Danh sách chuỗi
   cần đo vì thế do chính hình học quyết định (bỏ `for_each_text`, danh sách chuỗi riêng trước đây).
5. **Gọi `paint` trực tiếp** (API công khai, không có host): không có `RowTexts`, hình học tính khi vẽ với nguồn chỉ đọc
   (`Reading`): đo danh nghĩa (`FixedAdvanceMeasure` 0,5 em qua cùng `MeasureCaret`/`CaretStops`), tức hành vi cũ cộng phép
   cắt ở ranh giới. `UiApp` luôn tính sẵn mọi hàng nó vẽ, nên nhánh này không chạy trong app.
6. **Tiếng Việt NFC và NFD.** Ranh giới là grapheme (UAX #29 của `text_index` engine), nên dấu tổ hợp của NFD không bao giờ
   bị tách khỏi chữ gốc; số đo là của shaper (test: NFC và NFD cùng bề rộng với phông thật).

## Golden đổi (chủ dự án đã duyệt 2026-12-14)

Chỉ golden của U-LIST, và chỉ một tệp:

| Golden | Dòng đổi | Lý do |
|---|---|---|
| `tests/golden/list/narrow_badge_trailing_light.txt` | 4 dòng `text ... "đang build rất lâu"` → `"đang build"` (vị trí, cỡ, màu, vùng cắt không đổi) | Chữ huy hiệu dài trong vùng 62 dp giờ được cắt ở ranh giới grapheme cuối cùng vừa vùng (đo giả 6 dp/ký tự: 10 ký tự = 60 dp) thay vì vẽ cả chuỗi rồi để vùng cắt ngang glyph thứ 11. Đây là hành vi yêu cầu (2) của WP. |

Không đổi: `sidebar_light`, `sidebar_dark`, `sidebar_focused_light`, `sidebar_focused_dark` (mọi chữ vừa vùng; với đo giả 0,5
em, số đo thật qua `CachedMeasureCaret` bằng đúng số đo danh nghĩa cũ, kể cả khoảng hở). Không golden nào của WP khác đổi:
lượt gate đầu chạy `cargo test --workspace --locked -- --skip offscreen_` (bỏ các test `offscreen_`); lượt sửa Codex
list-measure-r1 chạy `cargo test --workspace --locked` **không** bỏ test nào (xem "Lệnh đã chạy"). Các sửa của lượt r1 không
đổi thêm golden nào (golden đều ở scale 1 với pad/gap nguyên, nơi mép sau snap bằng mép chưa snap). Các sửa của lượt r2
cũng không đổi golden nào (cùng lý do; đo giả cộng được nên tiền tố đo riêng bằng vị trí trong bảng): `tests/list.rs` (có
`assert_golden`) và cả `cargo test --workspace --locked` qua mà không ghi lại golden.

## Test

`widgets/list.rs` (`mod tests`):

- `random_real_font_rows_agree_with_the_reference_model`: **mô hình tham chiếu ngẫu nhiên với phông thật** (Be Vietnam Pro đi
  kèm repo ở `examples/gallery_render/fonts`, nạp bằng `TextSystem::with_font_data`, không cần phông hệ thống), 600 hàng (lượt
  r1; trước 400): chuỗi ghép ngẫu nhiên từ Latin, số, tiếng Việt NFC và NFD, emoji ghép (ZWJ, màu da, cờ), chữ rộng (CJK, toàn
  khổ), dấu cách, cộng ký tự ghép ở cuối chữ chính và đầu chữ phụ (r1 #1); bề rộng hàng 0..440 dp (một phần tư < 60 dp), gốc
  và bề rộng lẻ; scale 1 / 1,25 / 1,5 / 2 / 3; pad/gap mặc định và lẻ (r1 #2); có/không thụt, huy hiệu, chữ huy hiệu, chữ phụ,
  chữ cuối hàng. Bất biến: vùng không âm, không giao nhau (cả ô icon, cả theo pixel đã snap), nằm trong hàng; (r2) mép vùng
  chữ trên lưới pixel và gốc chữ là mép trái vùng; chữ giữ lại, đo **mới** (`MeasureCaret`, không qua `RowTexts`) trên chính
  chuỗi và kiểu chữ của phần vẽ, vừa chỗ và không tràn khỏi vùng và hàng; chỗ cắt là ranh giới grapheme theo
  `text_index::is_grapheme_boundary` của engine và **dài nhất** (ứng viên kế tiếp không vừa; r2 thay mô hình "đọc thẳng từ
  bảng", vì bảng nay chỉ cho ứng viên); chữ cuối hàng sát mép phải (đã làm tròn xuống), không quá 0,4 hàng, nguyên vẹn khi đủ
  chỗ, không bị chữ chính/huy hiệu đè, và khi vắng mặt thì đúng là không grapheme nào vừa; cùng số đo cho cùng hình học;
  **đo lại từ đầu** (phông mới, bộ nhớ đệm mới) cho đúng hình học cũ. Lượt r2 thêm theme pad 8,25.
- `unchanged_rows_are_never_measured_again` (qua `Harness`, phông thật, 1.000 hàng trong `ScrollView` 200 dp): khung đầu chỉ đo
  chuỗi của hàng thấy được (r2: đúng `2 × số hàng + 1`: đầu `chính + khoảng hở` và chữ cuối hàng của mỗi hàng, chữ phụ chung;
  trước r2 là `2 × số hàng + 2` vì chính và khoảng hở đo riêng); vẽ lại 5 lần, di chuột, dựng lại cây với hàng ngoài khung
  đổi: **0 lần đo mới**; một hàng thấy được đổi chữ cuối hàng: **đúng 1**.
- `a_new_text_generation_or_scale_measures_the_rows_again` (`UiApp` + `FakeHost`): đổi bản đo (thế hệ chữ tăng) hay scale thì
  mọi chuỗi thấy được đo lại đúng một lần, rồi lại 0.
- `vietnamese_nfc_and_nfd_measure_the_same_with_a_real_font`: NFC và NFD cùng bề rộng (< 0,5 dp), khớp số đo cả chuỗi của
  engine (< 1 dp), chỗ cắt ở mọi bề rộng 40..400 là ranh giới grapheme.
- `fit_cuts_only_at_grapheme_boundaries`: `CaretStops::fit` với grapheme NFD 3 ký tự, bề rộng âm, NaN.
- Ba test hình học cũ (`a_long_badge_text_...`, `narrow_rows_cut_...`, `random_rows_have_disjoint_regions_...`) chạy qua đường
  của `UiApp` với đo giả, thêm kiểm `keep`.

`tests/list.rs`:

- `a_narrow_row_places_and_cuts_text_by_the_real_font`: **hàng hẹp (140 dp) + trailing với phông thật** qua `Harness`
  (`UiApp`): "(0)" nguyên vẹn và kết thúc sát mép phải theo bề rộng thật của nó (khác số đo danh nghĩa > 0,5 dp); chữ huy hiệu
  bị cắt ở ranh giới grapheme, không chạm chữ cuối hàng, và (r1 #3) tiền tố đã vẽ vừa **clip của chính nó** (duyệt display
  list giữ clip: `clipped_texts`); chữ chính không còn chỗ thì không vẽ.

`tests/list_text_clip.rs` (lượt r2): **mô hình tham chiếu độc lập trên display list đã vẽ**, chỉ dùng API công khai (`Harness`,
`CaretMetrics`, display list). Dựng danh sách qua `UiApp`, duyệt display list giữ clip, và với **mỗi `TextPrimitive`** đo lại
**chính chuỗi và span của nó** (không dùng bảng đã dùng để cắt): gốc chữ trùng mép trái clip (vùng chữ của hàng; glyph icon:
không trước mép trái); gốc + bề rộng đo lại ≤ mép phải clip (sai số 0,001 dp); mọi vùng clip (ô icon, vùng chữ) không chung
pixel nào theo pixel đã snap. Hai host: `Kerning` (host giả có kerning theo cặp, vị trí con trỏ trong cả chuỗi khác bề rộng của
tiền tố đứng riêng: `AV` = `[0, 6, 14]`, `A` riêng 8; đo lại primitive theo từng đoạn một cỡ chữ của span) và phông thật (đo lại
bằng `TextSystem::layout_text(text, style, spans)`, bố cục có span mà engine vẽ).

- `a_kerned_prefix_wider_than_its_caret_position_is_cut_further`: phản ví dụ của Codex, chữ chính `AV` trong 7 dp (không vẽ
  `A`) và chữ phụ `AV` sau `x␣␣` (lùi về `x`, không vẽ `x␣␣A` 29 dp trong 28 dp).
- `a_kerned_trailing_prefix_wider_than_its_share_is_not_drawn`: chữ cuối hàng `AV`, phần 0,4 hàng = 7,2 dp: không vẽ `A`.
- `odd_padding_starts_every_text_at_its_clip_left_edge`: pad 8,25 / 8,6 / 0,1 × scale 1 / 1,25 / 1,5 / 2 / 3; mục không huy
  hiệu, huy hiệu chỉ icon, huy hiệu có chữ, hàng hẹp, nhóm có tiêu đề; kiểm cả hai mép clip.
- `random_rows_with_a_kerning_host_fit_their_drawn_clips`: 6 theme (pad/gap 8/4, 8,25/4, 8,6/0,1, 0,1/1,3, 7,3/0,7,
  9,4/2,45) × 5 scale × 16 danh sách ngẫu nhiên (bề rộng 0..440, lề trái lẻ, nhóm có/không tiêu đề, huy hiệu, chữ phụ, chữ
  cuối hàng, mục chọn; mảnh chữ có cặp kerning, tiếng Việt NFC/NFD, emoji, Prepend, dấu tổ hợp). Glyph icon chỉ kiểm ở ca xác
  định (ô icon cỡ cố định bị cắt theo hàng khi hàng hẹp hơn nó, từ U-LIST).
- `random_rows_with_a_real_font_fit_their_drawn_clips`: cùng mô hình, 6 theme × 5 scale × 6 danh sách, phông thật.
- `the_kerning_host_differs_between_the_whole_string_and_a_prefix`: tiền đề của host giả.

Lượt r3 (`tests/list_text_clip.rs`): `Kerning` nay cài cả `measure_text` (cùng mô hình với `CaretMetrics` của nó); thêm host
`Spacey` (chỉ `measure_text`: 6 dp/ký tự, mỗi cặp `" A"` thêm 2 dp, nên bảng theo đoạn của `UiApp` cho `" A"` rộng 12 còn
chuỗi liền rộng 14); `render` nhận `Host::{Kerning, Spacey, RealFont}`; mảnh chữ thêm `fi`, `" A"`, `"x A"`.

- `a_first_grapheme_that_fits_alone_is_drawn_even_when_the_table_says_no` (r3 #1): `fi` thân 14 dp trong vùng 7 dp: display
  list có `"f"` trong clip rộng 7 dp; cùng ca với chữ cuối hàng (pad 2, hàng 15,5 dp, phần 6,2 dp: `"f"` rộng 6).
- `a_kept_text_is_measured_as_one_run_not_by_segments` (r3 #2): chữ cuối hàng `" A"` ở hàng 40 dp có clip `[18, 32]` (không
  phải `[20, 32]`); chữ chính `" A"` trong vùng 13 dp chỉ còn `" "`.
- `random_rows_on_three_hosts_fit_and_keep_every_grapheme_that_fits`: 3 host × 6 theme × 5 scale (10/10/4 danh sách). Trên
  chính primitive đã vẽ, đo liền chuỗi theo host (`Kerning`: từng đoạn span dàn riêng; `Spacey`: như vậy; phông thật:
  `layout_text` với span): vừa clip (`Check`) **và tối đại** (`check_maximal`): với chữ chính, chữ huy hiệu và tiêu đề nhóm
  (vùng của chúng đúng bằng chỗ dành cho chữ), primitive thêm một grapheme của chuỗi gốc (chữ chính: ranh giới của chuỗi
  ghép, bỏ phần chỉ có khoảng hở) không vừa clip. Hàng được nhận ra theo tung độ, đoạn chữ theo màu (bỏ hàng đang chọn);
  chữ cuối hàng có vùng co theo phần vẽ nên tối đại của nó kiểm ở mô hình trong crate.
- `the_spacey_host_widens_a_space_before_a`: tiền đề của host giả.

Lượt r4 (`tests/list_text_clip.rs`): `check_maximal` viết lại (Codex list-measure-r4 #2b): duyệt **mọi hàng** (ghép với `rect`
của hàng trong layout, `render_rows`), tính vùng của chữ chính, chữ huy hiệu và tiêu đề nhóm theo **mô hình mép** (đối chiếu
với clip đã vẽ khi có chữ, sai số 0,001 dp), kể cả khi hàng **không phát** chữ đó; rồi mọi ranh giới được phép dài hơn phần
đã vẽ (chuỗi > 64 ranh giới: 64 ranh giới lấy mẫu với hạt cố định, luôn gồm ranh giới kế tiếp) đo liền chuỗi không vừa vùng.
Host không đơn điệu (`Wobbly`) chỉ được kiểm phần được cam kết: ranh giới kế tiếp không vừa. Thêm host `Wobbly` (`A` 2 dp,
`B` 4, `C` 10, ký tự khác 0,5 em; chuỗi kết thúc bằng `A` thêm 6 dp: `A`, `AB`, `ABC` = 8, 6, 16; bảng con trỏ là cực đại
dồn của bề rộng tiền tố), test tiền đề `the_wobbly_host_narrows_when_a_grapheme_follows_a_final_a`, và:

- `a_long_label_whose_table_drifts_far_keeps_the_longest_prefix` (r4 #1): `Spacey`, chữ chính `" A"` × 100 và × 1.000 trong
  vùng 420 dp: display list có đúng 30 cặp;
- `a_prefix_that_fits_after_a_wider_one_is_drawn` (r4 #2): `Wobbly`, chữ chính và tiêu đề nhóm `ABC` trong vùng 7 dp: vẽ `AB`;
- `random_rows_on_four_hosts_...` (đổi tên từ `..._three_hosts_...`): thêm `Wobbly` (10 danh sách mỗi theme × scale).

Lượt r3 (`widgets/list.rs`, `mod tests`): mô hình tham chiếu trong crate thành `reference_model` chạy trên ba host
(`random_real_font_...`, `random_kerning_rows_agree_with_the_reference_model`, `random_spacey_rows_agree_with_the_reference_model`),
đo tham chiếu **liền chuỗi** (`TextMeasure::measure` của chính host, trước r3 là cuối bảng theo đoạn); `Meter` chạy trên
`RowHost`; `vietnamese_...` đòi bề rộng đúng bằng số đo cả chuỗi của engine và không dựng bảng cho chữ vừa;
`a_list_that_appears_after_a_rebuild_is_measured_and_drawn` (cờ của #3 theo đúng cây mỗi lần dựng lại); bench
`bench_redraw_of_a_large_tree_without_lists`.

## Sửa theo Codex list-measure-r1

Cả bốn phát hiện đều đúng khi kiểm bằng mã; mỗi sửa có test đỏ trước (chạy trên home1 với mã chưa sửa).

1. **Cắt giữa grapheme của chuỗi ghép** (`main_keep`). Ranh giới của chữ chính đứng riêng không chắc là ranh giới của chuỗi
   ghép: `"a\u{600}"` + `"  b"`: U+0600 (Prepend) kết cụm với dấu cách đầu của khoảng hở, nên `keep = 3` nằm giữa cụm. Sửa:
   mọi nhánh cắt của `main_keep` đi qua **một** hàm, `main_boundary_floor`, lùi về ranh giới grapheme lớn nhất `≤ keep` của
   chính chuỗi ghép (`text_input::grapheme_around`, tách cục bộ). Chỉ biên chữ chính/khoảng hở có thể đổi (UAX #29 quyết định
   một chỗ ngắt bằng ngữ cảnh trước và một ký tự sau; khoảng hở bắt đầu bằng dấu cách). Test đỏ trước:
   `a_prepend_ending_the_primary_text_is_never_split_from_the_gap` ("rộng 50: cắt `a\u{600}  b` tại byte 3"). Mô hình ngẫu
   nhiên phông thật thêm ký tự ghép (U+0600..0605, U+06DD, U+070F, ZWJ, regional indicator lẻ, dấu tổ hợp) ở cuối chữ chính
   và đầu chữ phụ; mô hình chuỗi ghép viết lại **độc lập**: ứng viên là mọi ranh giới vừa chỗ của chữ chính và chữ phụ, chỉ
   giữ ứng viên là ranh giới grapheme của chuỗi ghép theo `text_index::is_grapheme_boundary` (cả chuỗi), lấy lớn nhất.
2. **Chữ cuối hàng (và chữ sau icon) giao icon đã snap** (`RowGeometry::compute`). Ví dụ của Codex đúng: pad 8,6, gap 0,1,
   icon 16, scale 1: icon `[9, 25)`, giới hạn `34,8 − 24,7` cho chữ cuối hàng bắt đầu ở 24. Cùng gốc: vùng chữ huy hiệu/chữ
   chính (và tiêu đề nhóm) bắt đầu ở `8,6 + 16 + 0,1 = 24,7`, trong icon. Sửa: `after_icon(x)` = mép phải **thật** của icon
   (đã snap, không nhỏ hơn mép chưa snap) + gap, làm tròn **lên** lưới pixel; chữ sau icon bắt đầu ở đó, và chữ cuối hàng
   không bắt đầu trước nó (giới hạn bề rộng tính từ nó; gốc `snap_down(right − width)` kẹp `≥` nó cho sai số làm tròn). Không
   có huy hiệu: phần thụt vào làm tròn lên. Test đỏ trước: `odd_padding_never_lets_text_zones_overlap_the_snapped_icon` (quét
   hàng 30..80 dp bước 0,1, mục và tiêu đề nhóm; "vùng badge `x: 24.7` bắt đầu trong icon `[9, 25)`"); mô hình ngẫu nhiên
   phông thật thêm pad/gap lẻ (8,6/0,1; 7,3/0,7; 5,5/1,3; 9,4/2,45), gốc và bề rộng hàng lẻ, năm scale (1; 1,25; 1,5; 2; 3),
   mục không huy hiệu, và bất biến "các vùng (cả ô icon) không giao nhau theo pixel đã snap" (`assert_disjoint_in_pixels`).
3. **Test phông thật bỏ clip** (`tests/list.rs`). Đúng: `flat` bỏ nhóm clip và test chỉ so với `trailing_x`, trong khi vùng
   huy hiệu kết thúc ở `left − gap`. Test nay giữ clip (`clipped_texts`) và kiểm tiền tố đã vẽ `≤` mép phải clip của chính huy
   hiệu (sai số 0,01 dp), và clip đó `≤ trailing_x`. Đột biến M8 dưới đây xác nhận test cũ qua còn test mới bắt.
4. **Change note** (mục này và "Golden đổi"): ghi đúng bộ lọc của lượt gate đầu, lượt này chạy không bỏ test; golden chờ chủ
   dự án xác nhận.

Thêm một sửa nhỏ do mô hình mở rộng lộ ra: vùng chữ **rộng 0** (hàng hết chỗ, vùng có thể nằm ngoài hàng) vẫn "giữ" một
grapheme rộng 0 (ZWJ đứng riêng) vì gốc snap xuống nằm trước mép trái vùng làm `avail` dương. Không vẽ ra gì (vùng cắt rỗng)
nhưng trái nghĩa `keep = 0: không đủ chỗ`. Sửa: `TextSlot::avail` trả NaN cho vùng rộng 0. Test đỏ trước:
`a_zero_width_zone_keeps_no_text_even_a_zero_width_grapheme` ("chữ chính giữ chữ trong vùng rộng 0 … keep: 3").

## Sửa theo Codex list-measure-r2

Đây là vòng thứ ba của cùng một lớp lỗi (biên/làm tròn pixel của vùng chữ so với clip), nên không vá từng chỗ: hình học hàng
viết lại thành **một mô hình mép** dùng chung cho bố cục, đo và vẽ ("Quyết định" 3–4), và được kiểm bằng **mô hình tham
chiếu độc lập trên chính display list đã vẽ** (`tests/list_text_clip.rs`). Cả bốn phát hiện đúng khi kiểm bằng mã:

1. **Cắt theo vị trí trong chuỗi gốc, vẽ tiền tố đã cắt** (`main_keep`, `paint_entry`). Đúng theo hợp đồng `CaretMetrics` (vị
   trí con trỏ có thể lấy từ bố cục cả chuỗi). Sửa: tiền tố bị cắt được đo lại trên chính chuỗi và kiểu chữ sẽ vẽ, lùi từng
   grapheme khi vượt (`settle`, tối đa 8 lần, rồi không vẽ); với chuỗi ghép, phần vẽ là tổng hai đoạn của primitive (đầu
   `chính + khoảng hở` đo là một chuỗi, và tiền tố của chữ phụ), lùi qua khoảng hở thì bỏ khoảng hở (`main_prev`). Vì đo cần
   host mà vẽ không có host, hình học tính **một lần** lúc chuẩn bị khung và vẽ đúng nó. Test đỏ trước (trên `f3b757d`):
   `a_kerned_prefix_wider_than_its_caret_position_is_cut_further` ("chữ "A" tới 16, quá mép phải clip 15"),
   `a_kerned_trailing_prefix_wider_than_its_share_is_not_drawn` ("chữ "A" tới 18, quá mép phải clip 16"),
   `random_rows_with_a_kerning_host_fit_their_drawn_clips`.
2. **Gốc chữ snap, clip chưa snap** (`slot`, `text_run`). Đúng: mục không huy hiệu dùng `cursor` chưa snap (8,25) làm mép trái
   vùng còn gốc là `snap(8,25) = 8`; cùng gốc ở chữ chính sau chữ huy hiệu có bề rộng lẻ (ca ngẫu nhiên, theme mặc định: gốc
   104, clip 103,75). Sửa: `TextSlot` không còn trường gốc; gốc **là** mép trái vùng, mọi mép vùng chữ trên lưới pixel, chỗ
   cho chữ là bề rộng vùng. Test đỏ trước: `odd_padding_starts_every_text_at_its_clip_left_edge` ("pad 8.25, scale 1: gốc
   chữ "Mục không huy hiệ" ở 8 khác mép trái clip 8.25"), cả hai test ngẫu nhiên của `tests/list_text_clip.rs` (phông thật:
   "gốc chữ "To NguyễnViệt" ở 153 khác mép trái clip 153.296").
3. **Chú thích giới hạn bộ nhớ** (`RowTexts::finish`, "Quyết định" 2): ghi lại là giới hạn **số mục sau khi dọn** và việc đo
   lại sau khi mục bị dọn; giữ giới hạn theo số mục (lý do ở "Quyết định" 2).
4. **Mục "Đột biến"** ghi "Cả 7" mà bảng có M1..M8: sửa bên dưới.

Phụ: `CaretStops::fit_within` (ứng viên `≤` hết chữ chính trên bảng của đầu); bỏ `CaretStops::xs` (chỉ test cũ dùng);
`for_each_text` và `main_boundary_floor` không còn (hình học tự quyết định chuỗi cần đo; mọi ứng viên của bảng đầu đã là ranh
giới của chuỗi ghép).

## Sửa theo Codex list-measure-r3

Cả ba phát hiện đúng khi kiểm bằng mã và test đỏ trước khi sửa (trên `f4b3417`, `cargo test -p macon-ui --locked --test
list_text_clip`: 3/10 đỏ): #1 `left: [] right: ["f"]`; #2 `chữ " A" tới 34, quá mép phải clip 32 (x 20, rộng 12)`, đúng số
của Codex; mô hình ba host: `Spacey: chữ "x A" tới 357, quá mép phải clip 355`.

Đây là vòng thứ tư của cùng một lớp lỗi (quyết định cắt/giữ chữ dựa trên bảng con trỏ của một chuỗi **khác** chuỗi sẽ vẽ:
r1 chuỗi ghép, r2 tiền tố đo theo chuỗi gốc, r3 bảng của cả chuỗi và bảng theo đoạn), nên sửa bằng **một quy tắc duy nhất**
(`RowHost`, doc của `RowGeometry::compute`):

> Bề rộng của thứ sẽ vẽ = số đo **liền chuỗi** của chính chuỗi (đoạn span) của primitive sẽ vẽ: `UiHost::measure_text` của
> chính chuỗi đó (một dòng), nhớ theo (chuỗi, kiểu chữ: cỡ, họ phông; đoạn span là một kiểu chữ riêng) trong `RowTexts`.
> Bảng vị trí con trỏ (`CaretMetrics` hay bản theo đoạn) chỉ **đề xuất** điểm cắt khởi đầu; `cut` xác nhận: vượt thì lùi
> một grapheme và đo lại, grapheme kế còn vừa thì tiến; tối đa `CUT_MEASURES` = 8 lần đo mỗi đoạn chữ (lý do ở doc của
> hằng: bảng chỉ lệch do tương tác cục bộ, thường một grapheme; giới hạn chặn chi phí với host mà bảng lệch xa; hết lượt
> khi lùi thì không vẽ gì, khi tiến thì giữ phần đã xác nhận).

| Nhánh | Trước r3 | Từ r3 (số đo liền chuỗi của phần sẽ vẽ) |
|---|---|---|
| Giữ nguyên một chuỗi (chữ chính không phụ, chữ huy hiệu, tiêu đề, chữ cuối hàng) | cuối bảng của chuỗi (`CachedMeasureCaret`: tổng các đoạn) | `measure_text(chuỗi)`; không dựng bảng |
| Cắt một chuỗi | ứng viên `fit` của bảng; `settle` chỉ lùi, dừng ở `keep = 0` | ứng viên `fit` của bảng, chốt bằng `cut` (lùi **và tiến**) trên `measure_text(tiền tố)` |
| Chữ chính + phụ, giữ nguyên | cuối bảng của đầu + cuối bảng của chữ phụ | `measure_text(đầu)` + `measure_text(chữ phụ)` (hai đoạn của primitive) |
| Chữ phụ bị cắt | bảng chữ phụ, `settle` trên tổng | `measure_text(đầu)` + `fit_plain(chữ phụ, phần còn lại)` |
| Chỉ còn chữ chính | bảng của đầu, `settle` + `main_prev` | ứng viên từ bảng của đầu, `cut` trên chuỗi ghép với ranh giới `≤` hết chữ chính |
| Mép phải vùng huy hiệu (`main_left`) | cuối bảng của chữ huy hiệu | `measure_text(chữ huy hiệu)` |
| Mép trái chữ cuối hàng | cuối bảng (giữ nguyên) / tiền tố đo (cắt) | `measure_text` của phần vẽ, cả khi giữ nguyên |

1. **Bỏ chữ dù tiền tố vừa** (`fit_plain_by`, `settle`). Đúng: `fi` bảng `[0, 7.5, 14.5]`, ứng viên 0, `settle` dừng ngay.
   Sửa: `cut` tiến từ ứng viên khi grapheme kế (đo liền chuỗi) còn vừa. Ca `Harness` với host `Kerning` (có `measure_text`)
   thấy `"f"` trong vùng 7 dp.
2. **Nhánh giữ nguyên dùng bảng theo đoạn** (`fit_plain_by`, `main_keep`, chữ cuối hàng). Đúng: `CachedMeasureCaret` cắt
   đoạn sau khoảng trắng và cộng, primitive dàn liền. Sửa: mọi nhánh theo quy tắc trên (`HostRows` trong `app.rs`:
   `text_width` = `host.measure_text(chuỗi, single_line(kiểu))`, `caret_stops` = `with_caret_metrics` như ô nhập).
3. **Lượt duyệt thêm mỗi khung** (`measure_list_rows`). Đúng: bench cũ chỉ gọi `prepare_row`. Đo (mục "Số đo"): lượt duyệt
   là 3,5–6,1 % một khung vẽ lại cây 10.001 nhãn không có `ListEntry` và 16–28 % khi các nhãn trong `ScrollView`, vượt 2 %,
   nên thêm cờ `InputIndex::has_list_entries` ghi ngay trong lượt dựng chỉ mục (đã duyệt mọi phần tử ở mỗi lần dựng lại và
   layout lại; không duyệt thêm), và `measure_list_rows` bỏ qua khi cờ tắt. Phạm vi `bench_row_geometry_...` ghi rõ: chỉ
   chuẩn bị + tra hình học của 1.000 hàng, không gồm lượt duyệt cây (bench mới `bench_redraw_of_a_large_tree_without_lists`
   đo phần đó).

Không bác bỏ phát hiện nào. Không golden nào đổi: chỉ `narrow_badge_trailing_light.txt` (đã duyệt) khác `main`; đo giả của
golden cộng được nên bề rộng liền chuỗi bằng cuối bảng.

## Sửa theo Codex list-measure-r4

Bốn phát hiện đều đúng khi kiểm bằng mã và test đỏ trước khi sửa (`lm-r4-red2`, trên `53ff702` + test mới, `cargo test -p
macon-ui --locked --no-fail-fast -q --lib --test list_text_clip -- a_long a_prefix_that_fits cut_keeps removing_every
random_rows_on_four the_wobbly`): 7 đỏ. #1 `100 cặp trong 420 dp: giữ 60 byte` (`left: (0, 0.0)`, cả qua `UiApp`: display
list rỗng), đúng số của Codex; #2 `giữ AB; đã đo [3, 1]` (`left: (0, 0.0)`), qua `UiApp` `left: []`; mô hình ngẫu nhiên
`ca 0: 1504 grapheme, đơn điệu true: giữ 364 nhưng tiền tố 365 chưa đo hay vừa` (pha cục bộ hết lượt khi đang tiến); #3
`không còn hàng nào: chuỗi cũ được dọn` (`left: 4400`). Lượt đỏ đầu (`lm-r4-red1`) lỗi biên dịch của test, sửa rồi chạy lại.
Lần chạy đỏ cũng lộ một lỗi của chính mô hình mới (vùng lệch clip 1 dp do lấy mép hàng từ lề trái chưa snap), sửa bằng cách
lấy `rect` hàng từ layout.

1. **Bỏ trắng nhãn dài khi bảng lệch tích luỹ** (`cut`). Sửa: `cut` có hai pha. Pha **cục bộ** như r3 (tối đa
   `CUT_MEASURES` = 8 lần đo: lùi khi vượt, tiến khi grapheme kế còn vừa) chỉ **kết thúc** khi phần giữ khác rỗng và
   grapheme kế đã đo là vượt (hay hết chuỗi). Còn lại (hết lượt khi lùi hay khi tiến, hay chỉ còn phần rỗng) thì sang pha
   **dự phòng** `cut_bisect`: tìm nhị phân trên mọi ranh giới grapheme `≤ limit`, từ phần đã xác nhận vừa tới mốc sau ranh
   giới cuối; bất biến `lo` vừa, `hi` đã đo là vượt (hay mốc), tối đa `⌈log2(n + 1)⌉` lần đo (`n` grapheme). **Ngân sách số
   lần đo bề rộng**: mỗi đoạn chữ ≤ 1 (cả chuỗi) + 8 + `⌈log2(n + 1)⌉` (200 grapheme: 17; 2.000 grapheme: 20); mỗi hàng có
   tối đa 5 đoạn chữ phải cắt (chữ cuối hàng và lần chốt lại trên vùng đã snap, chữ huy hiệu, chữ phụ, chữ chính) nên ≤ 5
   lần ngân sách đó, cộng một bảng con trỏ mỗi chuỗi bị cắt. Mọi số đo được nhớ: hàng không đổi không đo lại.
2. **Dừng ở tiền tố kế tiếp** (`cut`, `check_maximal`). Theo quyết định phạm vi của PM:
   - **bảo đảm** (doc của `cut`), với mọi host: phần giữ là ranh giới grapheme `≤ limit` mà bề rộng liền chuỗi **đã đo**
     vừa (không vượt clip); là **cực đại cục bộ** (hết chuỗi, hay tiền tố dài hơn một grapheme đã đo và vượt); là tiền tố
     **dài nhất trong các tiền tố đã đo** mà vừa (không bỏ trắng khi có tiền tố vừa trong giới hạn tìm kiếm = các tiền tố
     hai pha đo); số lần đo trong ngân sách trên. Host có bề rộng tiền tố **đơn điệu** (phông thật, `Kerning`, `Spacey`):
     cực đại cục bộ là tiền tố **dài nhất** vừa. Host **không** đơn điệu: chỉ ba bảo đảm đầu; một tiền tố vừa nằm ngoài các
     điểm tìm nhị phân đo có thể không được tìm thấy (ví dụ `A`, `AB`, `ABC`, `ABCD` rộng 8, 9, 6, 20, bảng cực đại dồn
     `[0, 8, 9, 9, 20]`, vùng 7 dp: pha cục bộ dừng ở phần rỗng, tìm nhị phân đo `AB` rồi `A`, đều vượt, nên không vẽ dù
     `ABC` vừa);
   - ca của Codex (`ABC`, bảng `[0, 6, 8, 16]`, bề rộng 8, 6, 16, vùng 7 dp): pha cục bộ dừng ở phần rỗng, nên tìm nhị phân
     chạy, đo `AB` (6) rồi `ABC` (16): giữ `AB`;
   - test: `a_prefix_that_fits_after_a_wider_one_is_still_found` (trong crate, đúng bảng của Codex) và qua `UiApp`
     (`Wobbly`); mô hình `cut_keeps_a_confirmed_prefix_within_its_budget_on_scripted_hosts` (3.000 ca: chuỗi 1..1.600
     grapheme, host có kịch bản đơn điệu hay không, bảng nhân 0,5..2 cộng nhiễu; đòi đúng bốn bảo đảm, và tiền tố dài nhất
     với host đơn điệu, duyệt hết); `check_maximal` mới ở `tests/list_text_clip.rs` (mục "Test", lượt r4); mô hình trong
     crate (`check_cut`) nay đòi **mọi** ranh giới dài hơn không vừa (ba host đơn điệu), kể cả chữ cuối hàng không được vẽ.
3. **`finish` không chạy khi cây hết hàng danh sách** (`measure_list_rows`). Sửa: nhánh không có hàng gọi `texts.finish()`
   trước khi trả. Test `removing_every_list_trims_an_oversized_row_text_cache` (1.100 hàng × 4 chuỗi riêng = 4.400 mục > 4.096,
   rồi gỡ danh sách ở cùng scale và thế hệ chữ): 0 mục ngay khung sau. Cách ghi giới hạn ở "Quyết định" 2 không đổi.
4. **Chú thích `PaintInput::row_texts`** (và trường `UiApp::row_texts`): ghi đúng hai vai trò (bề rộng quyết định từ
   `UiHost::measure_text` của chính chuỗi sẽ vẽ; `CaretMetrics` chỉ đề xuất chỗ cắt). `app.rs` ~499 (`HostRows::text_width`)
   là bằng chứng của Codex, chú thích ở đó đã đúng nên không đổi.

Không bác bỏ phát hiện nào. Không golden nào đổi (so với `origin/main` chỉ `narrow_badge_trailing_light.txt` đã duyệt): các
host của golden đơn điệu và pha cục bộ của chúng kết thúc ở lần đo đầu, nên phần giữ như cũ.

## Đột biến

Mỗi đột biến sửa một chỗ (bằng `sed`) trong bản sao của cây trên home1, chạy test nêu dưới, rồi khôi phục tệp (`cmp` xác
nhận sed đã áp dụng và tệp đã khôi phục: in `RESTORED`). Kết quả mong đợi: đỏ. Gồm **7 ca của lượt đầu (M1–M7), M8 của lượt
r1, M9–M11 của lượt r2, M12–M16 của lượt r3 và M17–M21 của lượt r4**; mỗi ca chạy trên mã của lượt đó (M1–M16 không chạy lại
trên mã r4). Kết quả từng ca ở bảng: **cả 21 đều bị bắt**.

- Lượt đầu (M1–M7): `cargo test -p macon-ui --lib --locked widgets::list::tests` (M1, M7: thêm/hoặc `--test list`).
- Lượt r1 (M8): `--test list`.
- Lượt r2 (M9–M11, trên cây của `dfce61d`; ba dòng bị đột biến giữ nguyên ở `a1fc65f`; M10, M11 chạy lại với
  `--no-fail-fast` để thấy đủ các tệp test):
  `cargo test --no-fail-fast -p macon-ui --locked --lib --test list_text_clip --test list`.
- Lượt r3 (M12–M16): mỗi đột biến là một bản sao riêng của cây sửa (thư mục và `target` riêng, sửa bằng Python cục bộ, có
  kiểm chuỗi cũ xuất hiện đúng số lần), chạy trên home1 `cargo test -p macon-ui --locked -q --lib list::` rồi
  `cargo test -p macon-ui --locked -q --test list_text_clip --test list`.
- Lượt r4 (M17–M20, `lm-r4-mut1`; M21, `lm-r4-mut2`): trên home1, cùng một cây, `sed -i` rồi `grep -c` xác nhận chỗ đổi có
  mặt (M18: 2, gồm một `return (0, 0.0);` có sẵn), `cargo test -p macon-ui --locked --no-fail-fast -q --lib --test list_text_clip --test list` (M21: `--test
  list_text_clip` cùng bản `tests/list_text_clip.rs` của `53ff702` chép tạm thành một tệp test thứ hai, xoá ngay sau lượt
  chạy), rồi chép lại tệp gốc và `cmp` (`RESTORED`).

| Đột biến | Bị bắt bởi (đỏ) |
|---|---|
| M1 quay lại số đo danh nghĩa (`line` bỏ qua `RowTexts`) | `random_real_font_rows_agree_with_the_reference_model` ("chữ chính cắt khác mô hình": 38 ≠ 40); tích hợp `a_narrow_row_places_and_cuts_text_by_the_real_font`: "chữ cuối hàng kết thúc ở 132.648, mép phải 132" (đúng lỗi của gallery: trailing tràn mép phải với phông thật) |
| M2 cắt giữa grapheme (`grapheme_boundaries` bước theo ký tự) | `fit_cuts_only_at_grapheme_boundaries`, `random_real_font_rows_...` ("huy hiệu cắt `0123WWW🇻🇳e\u{302}\u{301}` giữa một grapheme (byte 11)") |
| M3 chữ cuối hàng bị đè (`content_right = right`) | 4 test: `a_long_badge_text_and_a_trailing_text_do_not_overlap`, `narrow_rows_cut_...`, `random_rows_have_disjoint_regions_...`, `random_real_font_rows_...` (vùng main giao vùng trailing) |
| M4 không cache (luôn đo lại khi tra bảng) | `unchanged_rows_are_never_measured_again`, `a_new_text_generation_or_scale_measures_the_rows_again` |
| M5 bề rộng vùng âm (bỏ `.max(0.0)`) | 3 test: `a_long_badge_text_...`, `random_rows_...`, `random_real_font_rows_...` ("vùng ... có kích thước âm") |
| M6 bỏ giới hạn `TRAILING_SHARE` của chữ cuối hàng | `random_rows_have_disjoint_regions_...`, `random_real_font_rows_...` |
| M7 vẽ cả chuỗi, bỏ qua `keep` | golden `narrow_badge_trailing_light`, tích hợp `a_narrow_row_places_and_cuts_text_by_the_real_font` |
| M8 (r1) huy hiệu vượt clip của nó: `stops.fit(slot.avail() + gap)` | tích hợp `a_narrow_row_places_and_cuts_text_by_the_real_font`: "chữ huy hiệu `"đang build "` (tới 112.668) vượt clip của nó … (mép phải 109)"; khẳng định cũ `end ≤ trailing_x` (113) vẫn qua |
| M9 (r2) dùng toạ độ của chuỗi gốc: `settle` nhận ứng viên không cần đo (`if true \|\| w <= avail`) | 3 test của `tests/list_text_clip.rs`: `a_kerned_prefix_...`, `a_kerned_trailing_prefix_...`, `random_rows_with_a_kerning_host_...`. Test trong crate và `tests/list.rs` qua (host theo đoạn và đo giả cho tiền tố đúng bằng vị trí trong bảng): chỉ host có kerning lộ ra lỗi này |
| M10 (r2) gốc chữ lệch mép trái clip: `TextSlot::origin` làm tròn `x` về dp nguyên | `random_real_font_rows_agree_...` (gốc chữ là mép trái vùng), `odd_padding_starts_every_text_at_its_clip_left_edge`, `random_rows_with_a_kerning_host_...`, `random_rows_with_a_real_font_...` |
| M11 (r2) mép trái chưa snap khi không có huy hiệu: `grid.up(indent)` → `indent` | `random_real_font_rows_agree_...` ("mép vùng … không nằm trên lưới pixel"). `tests/list_text_clip.rs` qua: gốc vẫn trùng clip theo cấu trúc, và gốc hàng trong app nằm trên lưới |
| M12 (r3) **bảng quyết định giữ nguyên**: `whole` = cuối bảng thay vì `width` | `random_spacey_rows_...` ("chữ cuối hàng tràn khỏi vùng … tới 273"), `vietnamese_...`, `a_kept_text_is_measured_as_one_run_...` ("tới 34, quá mép phải clip 32"), `random_rows_on_three_hosts_...` (`Spacey`) |
| M13 (r3) **bảng quyết định chỗ cắt**: trong `cut`, `w` = vị trí trong bảng (`x_at`) thay vì đo tiền tố | `random_kerning_rows_...`, `random_spacey_rows_...`, 6 test của `tests/list_text_clip.rs` (cả `a_first_grapheme_...`, `a_kerned_prefix_...`, `random_rows_with_a_kerning_host_...`) |
| M14 (r3) không tiến (vòng tiến của `cut` không chạy) | `a_first_grapheme_that_fits_alone_is_drawn_...` (`left: [] right: ["f"]`). Hai mô hình ngẫu nhiên có kerning **không** bắt: kerning dương (`fi`) đúng ở biên vùng hiếm gặp; ca xác định giữ lỗi này |
| M15 (r3) bề rộng đầu chữ chính từ bảng (`head_width` = cuối bảng) | `random_spacey_rows_...` ("chữ chính rộng 158 > chỗ 156"), `random_rows_on_three_hosts_...` (`Spacey`, primitive có span tới 222,67 > 221,67) |
| M16 (r3) luôn bỏ qua lượt duyệt (`if true`) | `unchanged_rows_...`, `a_new_text_generation_...`, `a_list_that_appears_after_a_rebuild_...`, tích hợp `a_narrow_row_places_and_cuts_text_by_the_real_font` ("kết thúc ở 132.648, mép phải 132") |
| M17 (r4) **dừng ở tiền tố kế tiếp**: không tìm nhị phân khi pha cục bộ dừng ở phần rỗng (`if settled && keep > 0` → `if settled`, tức hành vi r3) | `a_prefix_that_fits_after_a_wider_one_is_still_found` (crate), `a_prefix_that_fits_after_a_wider_one_is_drawn` (`Wobbly` qua `UiApp`). Hai mô hình ngẫu nhiên **không** bắt: với hành vi r3 phần rỗng vẫn là cực đại cục bộ và dài nhất trong các tiền tố đã đo; ca xác định giữ lỗi này |
| M18 (r4) hết lượt khi lùi thì bỏ trắng (`return cut_bisect(…, (0, 0.0))` → `return (0, 0.0)`, hành vi r3) | `a_long_text_whose_table_drifts_far_...` (crate), `cut_keeps_a_confirmed_prefix_...`, `a_long_label_whose_table_drifts_far_...` (`Spacey` qua `UiApp`) |
| M19 (r4) bỏ `finish` ở nhánh không có hàng | `removing_every_list_trims_an_oversized_row_text_cache` |
| M20 (r4) bỏ trắng khi bảng không đề xuất gì (`fit_plain_by`: `if candidate == 0 { return (avail, 0, 0.0); }`) | `cut_keeps_a_confirmed_prefix_...`, `a_first_grapheme_that_fits_alone_...`, `a_prefix_that_fits_after_a_wider_one_is_drawn` |
| M21 (r4) bỏ trắng khi chỉ grapheme đầu vừa (pha cục bộ kết thúc ở grapheme đầu thì trả `(0, 0)`) | `check_maximal` mới, ở đúng đoạn **không phát chữ**: `random_rows_on_four_hosts_...` ("chữ chính giữ 0 byte của … trong vùng 9 dp nhưng \"đ\" (rộng 7) cũng vừa"), cùng 3 ca xác định. Bản `check_maximal` cũ (chỉ primitive đã vẽ) cũng đỏ, nhưng gián tiếp: ở chữ phụ bị bỏ trắng của một primitive còn vẽ ("`\u{301}WAVEWWW  (` cũng vừa") |

## Số đo (home1)

Máy dùng chung (số có nhiễu), `--release`, một lượt mỗi phép. Bench mới `bench_row_geometry_of_1000_unchanged_rows`
(`cargo test --release -p macon-ui --lib -- --ignored --nocapture bench_row_geometry`): 1.000 hàng có huy hiệu, chữ chính tiếng
Việt, chữ phụ, chữ cuối hàng; bề rộng 120..400 dp; 300 vòng. Bench được thêm ở commit riêng **trước** khi đổi mã
(`f986e59`) để có số "trước".

| Phép đo | Trước (danh nghĩa, `f986e59`) | Sau (phông thật, đã đo, không đổi) |
|---|---:|---:|
| Hình học 1.000 hàng / khung, p50 | 382 µs | **442 µs** (riêng hình học) |
| Chuẩn bị (tra bảng 4.000 chuỗi, 0 lần đo) + hình học, p50 / p95 | — | **738 µs** / 992 µs (lượt khác: 839 / 1.428 µs) |
| Lần đo mới khi 1.000 hàng không đổi (đếm tất định) | — | **0** |
| Đo lạnh 1.000 hàng lần đầu (2.003 chuỗi, Be Vietnam Pro) | — | 74–79 ms |

- **Ngân sách** "hình học 1.000 hàng đã đo và không đổi ≤ 1 ms p50": đạt (442 µs riêng hình học; 738 µs kể cả tra bảng). Đây là
  trường hợp xấu nhất (1.000 hàng cùng thấy được); trong app chỉ hàng thấy được được chuẩn bị và vẽ.
- **Đo lạnh** chỉ xảy ra cho hàng thấy được (một thanh bên ~10–30 hàng: ~1 ms), không phải 1.000 hàng.
- `bench_list_rows` (cũ, đo giả, cả khung) trước → sau: 300 hàng: khung ép vẽ p50 21,8 → 26,7 µs, một lần nhấn ↓ p50 3,58 →
  3,16 ms; 10.000 hàng: khung ép vẽ p50 259 → 371 µs, nhấn ↓ p50 134 → 117 ms (nhiễu của máy dùng chung lớn hơn chênh lệch;
  phần thêm của khung ép vẽ là lượt duyệt cây tìm hàng thấy được của `measure_list_rows`).

**Lượt sửa Codex list-measure-r1** (cùng bench; "trước" = `905cf82`, "sau" = `b926e7a`; hai cây build và chạy xen kẽ trong
**cùng một** phiên home1 để cùng nhiễu):

| Lượt | Hình học p50, trước → sau | Chuẩn bị + hình học p50, trước → sau | p95 sau |
|---|---:|---:|---:|
| 1 | 428 → 478 µs | 703 → 779 µs | 997 µs |
| 2 | 430 → 430 µs | 707 → 692 µs | 767 µs |
| 3 | 408 → 417 µs | 671 → 670 µs | 740 µs |

Lần đo mới khi không đổi: 0 (cả hai). Ngân sách ≤ 1 ms p50 vẫn đạt, không nới. Bản đầu của sửa #1 (cấp phát chuỗi ghép và
tách grapheme ở **mọi** hàng) đã vượt: hình học 506 → 807 / 843 µs, chuẩn bị + hình học 828 → 1.137 / 1.173 µs (hai lượt cùng
phiên). Sửa: chỉ biên của chữ chính có thể không là ranh giới của chuỗi ghép (lập luận UAX #29 ở `main_boundary_floor`), nên
chỉ kiểm chỗ đó, và chỉ khi có chữ phụ (commit `b926e7a`); mô hình ngẫu nhiên vẫn kiểm kết quả trên cả chuỗi ghép.

**Lượt sửa Codex list-measure-r2** ("trước" = `f3b757d`, "sau" = `a1fc65f`; hai cây build `--release` rồi chạy xen kẽ 4 lượt
trong **cùng một** phiên home1). Từ r2, hình học được tính **một lần** lúc chuẩn bị khung (nguồn có host, mọi chuỗi đã nhớ)
và vẽ chỉ tra hình học đã tính, nên việc của một khung là "chuẩn bị (= hình học) + tra khi vẽ", so với "chuẩn bị (tra bảng) +
hình học" trước đây. Cột "hình học riêng" của "sau" là `RowGeometry::compute` với nguồn chỉ đọc (như phép "hình học" trước
r2), chỉ để đối chiếu: trong app nó không chạy thêm lần nào.

| Lượt | Một khung p50, trước → sau | p95 sau | Chuẩn bị (= hình học, nguồn có host) sau | Tra khi vẽ sau | Hình học riêng, trước → sau |
|---|---:|---:|---:|---:|---:|
| 1 | 692 → 663 µs | 675 µs | 610 µs | 53 µs | 429 → 571 µs |
| 2 | 670 → 669 µs | 701 µs | 617 µs | 53 µs | 418 → 579 µs |
| 3 | 668 → 660 µs | 685 µs | 607 µs | 53 µs | 415 → 573 µs |
| 4 | 668 → 653 µs | 689 µs | 601 µs | 52 µs | 418 → 564 µs |

- Lần đo mới khi 1.000 hàng không đổi: **0** (cả hai). Ngân sách "hình học 1.000 hàng ≤ 1 ms p50" đạt, không nới: một khung
  653–669 µs (trước 668–692 µs).
- **Lùi-đo-lại tốn thêm**: đo lạnh 1.000 hàng đo 2.556 chuỗi thay vì 2.003 (+553 tiền tố bị cắt, mỗi tiền tố đo một lần rồi
  nhớ), 56,6–58,6 ms so với 54,5–56,2 ms; phép hình học riêng chậm hơn 36 % (tra thêm bảng của tiền tố bị cắt và cấp phát
  chuỗi ghép ở hàng có chữ phụ). Với bench này (phông thật, host theo đoạn) không lần lùi nào xảy ra: tiền tố đo riêng bằng
  đúng vị trí trong bảng; chỉ host có kerning qua con trỏ mới lùi.
- Bản đầu của r2 (tra bảng riêng cho bề rộng và cho phép cắt của mỗi đoạn) đã sát/vượt ngân sách trên máy ồn: một khung 857 →
  989 µs (lượt khác 1,77 ms), hình học riêng 535 → 878 µs. Commit `a1fc65f` gộp lại: mỗi đoạn chữ không bị cắt chỉ tra bảng
  một lần.

**Lượt sửa Codex list-measure-r3** ("trước" = `f4b3417`, "sau" = cây của `81d94ae`; hai cây build `--release` trong thư mục
và `target` riêng, chạy xen kẽ 4 lượt trong **cùng một** phiên home1). Phạm vi của bench này: chỉ chuẩn bị (hình học với
nguồn có host) + tra hình học khi vẽ của 1.000 hàng, **không** gồm lượt duyệt cây tìm hàng của `measure_list_rows`.

| Lượt | Một khung p50, trước → sau | p95 sau | Chuẩn bị sau | Tra khi vẽ sau | Hình học riêng, trước → sau |
|---|---:|---:|---:|---:|---:|
| 1 | 676 → 811 µs | 863 µs | 757 µs | 52 µs | 586 → 713 µs |
| 2 | 665 → 810 µs | 875 µs | 755 µs | 53 µs | 581 → 714 µs |
| 3 | 673 → 825 µs | 895 µs | 771 µs | 54 µs | 584 → 726 µs |
| 4 | 661 → 793 µs | 863 µs | 739 µs | 52 µs | 576 → 698 µs |

- Ngân sách "hình học 1.000 hàng ≤ 1 ms p50": đạt, không nới (793–825 µs; +20 % so với r2: mỗi đoạn chữ bị cắt tra thêm bề
  rộng của cả chuỗi và của tiền tố kế tiếp). Lần đo mới khi 1.000 hàng không đổi: **0** (đếm tất định `RowTexts::measured`).
- Đo lạnh 1.000 hàng: 3.771 lần đo (3.062 bề rộng liền chuỗi, 709 bảng vị trí con trỏ **chỉ cho chuỗi bị cắt**), 85,7–89,2 ms,
  so với 2.556 chuỗi, 57,0–60,5 ms trước. Chuỗi vừa chỗ chỉ tốn một lần đo bề rộng (không bảng); lần đo xác nhận chỉ có ở chuỗi
  không vừa, và được nhớ. `unchanged_rows_are_never_measured_again` vẫn đúng `2 × số hàng + 1` ở khung đầu, 0 khi không đổi,
  đúng 1 khi một chữ cuối hàng đổi.

`bench_redraw_of_a_large_tree_without_lists` (r3 #3; cây 10.001 widget: 10.000 nhãn trong một cột, không `ListEntry`; 200
vòng; một khung vẽ lại cây không đổi và riêng lượt duyệt, xen kẽ trong cùng tiến trình). Phiên 1 (chưa có cờ): vẽ lại p50
2,66 ms, lượt duyệt 131,5 µs (4,94 %); trong `ScrollView`: 345,7 µs, lượt duyệt 54,9 µs (15,88 %). Phiên 2, xen kẽ 4 lượt
"trước cờ" (`81d94ae` + bench) và "sau cờ" (`4f2eee3`):

| Lượt | Cột: vẽ lại p50 trước → sau | Cột: lượt duyệt (trước, % vẽ lại) | `ScrollView`: vẽ lại p50 trước → sau | `ScrollView`: lượt duyệt (trước, %) |
|---|---:|---:|---:|---:|
| 1 | 3,93 → 3,86 ms | 236 µs (6,0 %) | 603 → 289 µs | 109 µs (18,1 %) |
| 2 | 4,03 → 3,81 ms | 247 µs (6,1 %) | 352 → 281 µs | 66 µs (18,9 %) |
| 3 | 4,12 → 9,81 ms | 250 µs (6,1 %) | 478 → 818 µs | 116 µs (24,4 %) |
| 4 | 9,68 → 9,53 ms | 341 µs (3,5 %) | 689 → 305 µs | 191 µs (27,7 %) |

Máy dùng chung ồn từ lượt 3 (khung cột 9,5–9,8 ms ở cả hai cây). Lượt duyệt vượt 2 % ở mọi lượt, nên có cờ; với cột không
cuộn, chênh lệch (~0,25 ms) nhỏ hơn nhiễu, với `ScrollView` khung vẽ lại giảm rõ ở 3/4 lượt (281–305 µs so với 352–689 µs).

**Lượt sửa Codex list-measure-r4** (`bench_row_geometry_of_1000_unchanged_rows`; "trước" = `53ff702`, "sau" = cây của
`f7ad2df`; hai cây build `--release` trong thư mục và `target` riêng, chạy xen kẽ trong **cùng một** phiên home1). Phiên 2
(`lm-r4-bench2`, load average 8,5–10 trong lúc chạy), 6 lượt:

| Lượt | Một khung p50, trước → sau | p95 sau | Chuẩn bị sau | Tra khi vẽ sau | Hình học riêng, trước → sau |
|---|---:|---:|---:|---:|---:|
| 1 | 838 → 865 µs | 1.060 µs | 809 µs | 52 µs | 730 → 770 µs |
| 2 | 812 → 841 µs | 933 µs | 789 µs | 52 µs | 714 → 735 µs |
| 3 | 824 → 856 µs | 928 µs | 803 µs | 53 µs | 725 → 743 µs |
| 4 | 817 → 840 µs | 1.052 µs | 786 µs | 53 µs | 705 → 748 µs |
| 5 | 830 → 873 µs | 954 µs | 819 µs | 55 µs | 724 → 764 µs |
| 6 | 866 → 886 µs | 951 µs | 829 µs | 55 µs | 762 → 773 µs |

- Ngân sách "hình học 1.000 hàng ≤ 1 ms p50": đạt, không nới (840–886 µs; +2–5 % so với "trước" cùng phiên). Phiên 1
  (`lm-r4-bench1`, 4 lượt, máy ồn hơn): "sau" 1.069 / 883 / 848 / 878 µs, "trước" 893 / 1.000 / 778 / 813 µs: lượt 1 của
  "sau" (1,07 ms) và lượt 2 của "trước" (1,00 ms) chạm/vượt 1 ms, cùng lúc máy ồn; phiên 2 chạy lại để có số ổn định hơn.
- Lần đo mới khi 1.000 hàng không đổi: **0** (cả hai). Đo lạnh: 3.782 lần đo (3.073 bề rộng) so với 3.771 (3.062): 11 bề
  rộng thêm là các điểm tìm nhị phân của đoạn chữ không còn grapheme nào vừa (pha dự phòng chạy khi pha cục bộ dừng ở phần
  rỗng; với phông thật đơn điệu nó chỉ xác nhận lại là rỗng). Phần thêm mỗi khung (đã nhớ) là tách ranh giới grapheme và vài
  lần tra bảng của các đoạn đó.

## Lệnh đã chạy (home1, qua `remote-check.sh`)

- Gate (lần cuối, `REMOTE_EXIT=0`): `cargo fmt --check && cargo clippy --workspace --all-targets --locked -- -D warnings &&
  RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked && python3 tools/check_boundaries.py --root . && cargo
  build --examples --locked && cargo test --workspace --locked -- --skip offscreen_ && cargo test --release -p macon-ui --lib
  --locked -- --ignored --nocapture bench_row_geometry`. Kết quả: fmt, clippy, doc sạch; "Ranh giới kiến trúc: OK"; mọi
  `test result: ok` (lib 334 passed, `tests/list.rs` 52 passed, 0 failed ở mọi tệp); bench như trên.
- Hai lần gate trước đỏ và đã sửa: (1) clippy `unusual_byte_groupings` (hạt PRNG) và import thừa trong `tests/list.rs`; (2) hai
  test mới sai giả định: mô hình kiểm cả ô icon ở hàng rộng 3 dp (icon cỡ cố định đặt ở đầu hàng là hành vi có sẵn của U-LIST,
  vẽ cắt theo hàng; nay chỉ kiểm ô icon khi hàng ≥ 64 dp như test cũ, vùng chữ kiểm ở mọi bề rộng), và số hàng thấy được là 9
  chứ không phải 8 (test nay đếm hàng thấy được từ layout và đòi đúng `2 × số hàng + 2` chuỗi).
- Bench "trước": `cargo test --release -p macon-ui --lib --locked -- --ignored --nocapture bench_row_geometry && cargo test
  --release -p macon-ui --test list --locked -- --ignored --nocapture bench_list_rows` ở `f986e59`.
- Đột biến: như mục "Đột biến" (một lần chạy, kèm `bench_list_rows` sau).
- **Lượt Codex list-measure-r1** (`REMOTE_EXIT=0`, trên `b926e7a`, **không** `--skip`): `cargo fmt --check && cargo clippy
  --workspace --all-targets --locked -- -D warnings && RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked &&
  python3 tools/check_boundaries.py --root . && cargo build --examples --locked && cargo test --workspace --locked`. Kết quả:
  fmt, clippy, doc sạch; "Ranh giới kiến trúc: OK"; 41 dòng `test result: ok`, 0 failed (lib 358 passed, `tests/list.rs` 52
  passed; 4 test `offscreen_` của `engine_contract` chạy và qua). Test đỏ trước khi sửa: `cargo test -p macon-ui --lib --locked -- a_prepend_ending odd_padding random_real_font` (3
  đỏ) và `-- a_zero_width_zone` (đỏ). Mỗi commit trung gian (`669e12b`, `5e1e000`, `a37887e`) kiểm riêng: `cargo fmt --check &&
  cargo clippy -p macon-ui --all-targets --locked -- -D warnings && cargo test -p macon-ui --lib --locked -- widgets::list &&
  cargo test -p macon-ui --test list --locked`, đều `REMOTE_EXIT=0`. Bench: như "Số đo".
- **Lượt Codex list-measure-r2** (`REMOTE_EXIT=0`, trên `a1fc65f`, **không** `--skip`): cùng gate như r1 (`cargo fmt --check
  && cargo clippy --workspace --all-targets --locked -- -D warnings && RUSTDOCFLAGS="-D warnings" cargo doc --workspace
  --no-deps --locked && python3 tools/check_boundaries.py --root . && cargo build --examples --locked && cargo test --workspace
  --locked`). Kết quả: fmt, clippy, doc sạch; "Ranh giới kiến trúc: OK"; 42 dòng `test result: ok`, 0 failed (lib 358 passed,
  `tests/list.rs` 52 passed, `tests/list_text_clip.rs` 6 passed; 4 test `offscreen_` chạy và qua); không golden nào đổi.
  Test đỏ trước khi sửa (trên `f3b757d` + `tests/list_text_clip.rs`): `cargo test -p macon-ui --test list_text_clip --locked`
  (5/6 đỏ, thông báo ở mục "Sửa theo Codex list-measure-r2"). Commit trung gian kiểm bằng `cargo fmt --check && cargo clippy -p
  macon-ui --all-targets --locked -- -D warnings && cargo test -p macon-ui --lib --locked && cargo test -p macon-ui --test list
  --locked && cargo test -p macon-ui --test list_text_clip --locked`, `REMOTE_EXIT=0`. Đột biến và bench: như hai mục trên.
- **Lượt Codex list-measure-r3**: test đỏ trước khi sửa (`lm-r3-red1`, cây `f4b3417` + test mới): `cargo test -p macon-ui
  --locked --test list_text_clip` → 3 đỏ (thông báo ở mục "Sửa theo Codex list-measure-r3"), `REMOTE_EXIT=0` của lệnh
  `tail`. Commit trung gian `81d94ae` (`lm-r3-c1`) và `4f2eee3` (`lm-r3-c2`): `cargo fmt --check && cargo clippy -p macon-ui
  --all-targets --locked -- -D warnings && cargo test -p macon-ui --lib --locked && cargo test -p macon-ui --test list
  --locked && cargo test -p macon-ui --test list_text_clip --locked`, `REMOTE_EXIT=0`. Bench (`lm-r3-bench1`, `lm-r3-bench2`)
  và đột biến (`lm-r3-mut1`): như hai mục trên. Gate (`lm-r3-gate2`, trên `4f2eee3`, **không** `--skip`, `REMOTE_EXIT=0`): `cargo fmt --check && cargo clippy --workspace
  --all-targets --locked -- -D warnings && RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked && python3
  tools/check_boundaries.py --root . && cargo build --examples --locked && cargo test --workspace --locked`. Kết quả: fmt,
  clippy, doc sạch; "Ranh giới kiến trúc: OK"; 42 dòng `test result: ok`, 0 failed (lib 361 passed, `tests/list.rs` 52
  passed, `tests/list_text_clip.rs` 10 passed; 4 test `offscreen_` của `engine_contract` chạy và qua); không golden nào đổi
  thêm. Lượt gate đầu (`lm-r3-gate1`) bị dừng tay vì lệnh `RUSTDOCFLAGS` bị escape sai, không có kết quả.
- **Lượt Codex list-measure-r4**: test đỏ trước khi sửa (`lm-r4-red2`, mục "Sửa theo Codex list-measure-r4"). Sau sửa
  (`lm-r4-fix2`): `cargo test -p macon-ui --locked --no-fail-fast -q --lib --test list_text_clip --test list` → lib 365, `list`
  52, `list_text_clip` 13 passed, `REMOTE_EXIT=0`. Commit trung gian `26568a5`, `3a33b41`, `9f25889` (mỗi commit `git archive`
  ra thư mục riêng): `cargo fmt --check && cargo clippy -p macon-ui --all-targets --locked -- -D warnings && cargo test -p
  macon-ui --locked -q --lib && cargo test -p macon-ui --locked -q --test list --test list_text_clip`, đều `REMOTE_EXIT=0`.
  Đột biến (`lm-r4-mut1`, `lm-r4-mut2`) và bench (`lm-r4-bench1`, `lm-r4-bench2`): như hai mục trên. Gate (`lm-r4-gate1`, trên
  `f7ad2df`, **không** `--skip`, `REMOTE_EXIT=0`): `cargo fmt --check && cargo clippy --workspace --all-targets --locked -- -D
  warnings && RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked && python3 tools/check_boundaries.py --root .
  && cargo build --examples --locked && cargo test --workspace --locked`. Kết quả: fmt, clippy, doc sạch; "Ranh giới kiến trúc:
  OK"; 42 dòng `test result: ok`, 0 failed (lib 365 passed, `tests/list.rs` 52 passed, `tests/list_text_clip.rs` 13 passed; 4
  test `offscreen_` của `engine_contract` chạy và qua); so với `origin/main` chỉ golden `narrow_badge_trailing_light.txt` khác.
- Cục bộ chỉ `cargo fmt --all`.

## Chưa kiểm / không chắc

- **Chưa nhìn ảnh thật**: không chạy GPU/cửa sổ; ảnh gallery do PM chụp lại. Bằng chứng là display list và số đo của
  `TextSystem` (cùng phông với gallery).
- **Cộng số đo theo đoạn** (đã sửa ở r3): bề rộng quyết định là số đo liền chuỗi của chính chuỗi sẽ vẽ; bảng theo đoạn chỉ
  đề xuất chỗ cắt. Còn lại: chữ chính và chữ phụ (hai kiểu chữ của một primitive) đo riêng từng đoạn rồi cộng (mục dưới).
- **Host có bề rộng tiền tố không đơn điệu** (r4): chỉ được bảo đảm cực đại cục bộ và "dài nhất trong các tiền tố đã đo"
  (mục "Sửa theo Codex list-measure-r4" #2, có phản ví dụ). Chưa có bằng chứng phông thật nào như vậy: mô hình phông thật
  (Be Vietnam Pro, kể cả NFD, emoji thay thế) nay đòi **mọi** ranh giới dài hơn không vừa và qua, nhưng chỉ trên chuỗi của
  mô hình ngẫu nhiên. (Mục cũ "giới hạn 8 lần đo, hết lượt khi tiến thì giữ phần ngắn hơn" không còn: hết lượt thì tìm nhị
  phân; có test riêng: `cut_keeps_a_confirmed_prefix_...`, `a_long_..._drifts_far_...`.)
- **Bề rộng có khoảng trắng cuối**: đầu `chính + khoảng hở` đo liền chuỗi bằng `measure_text`; với phông thật engine tính cả
  khoảng trắng cuối (`random_rows_on_four_hosts_...` đo lại bằng `layout_text` có span và không thấy tràn). Host mà
  `measure_text` bỏ khoảng trắng cuối dòng sẽ đặt chữ phụ thiếu bề rộng khoảng hở; chưa có host như vậy để kiểm.
- **Engine thật có `caret_metrics` thì khác**: host có `UiHost::caret_metrics` (bố cục một khối) sẽ được dùng thay
  `CachedMeasureCaret`; `Context` của engine được ghim chưa có nên chưa kiểm trên engine thật. Từ r3, vị trí con trỏ của host
  chỉ đề xuất chỗ cắt (mọi bề rộng quyết định từ `measure_text`), nên host như vậy chỉ đổi số lần đo; kiểm bằng host giả
  `Kerning` (cả `CaretMetrics` và `measure_text`).
- **Kerning qua chỗ đổi cỡ của span** (r2): `CaretMetrics`/`measure_text` chỉ đo một kiểu chữ, nên primitive chữ chính + phụ
  được đo theo từng đoạn một cỡ rồi cộng; tương tác shaping giữa hai đoạn (dấu cách cuối khoảng hở và ký tự đầu chữ phụ)
  không đo được qua hợp đồng này. Với phông thật, mô hình tham chiếu đo lại bằng **bố cục có span của engine**
  (`layout_text`) và không thấy chữ nào vượt clip quá 0,001 dp (6 theme × 5 scale × 6 danh sách); host khác chưa kiểm.
- **Glyph đặt ở pixel khi vẽ**: số đo và mô hình tham chiếu ở dp (bố cục scale 1); engine làm tròn vị trí bút từng glyph
  theo pixel khi vẽ, nên mép phải thật của glyph cuối ở scale ≠ 1 có thể lệch phần pixel. Chưa kiểm bằng ảnh.
- **Ô icon ở hàng hẹp hơn icon**: glyph icon cỡ cố định bị cắt theo hàng (từ U-LIST, không đổi); mô hình ngẫu nhiên không
  kiểm mép phải glyph icon (chỉ ở ca xác định), nhưng vẫn kiểm vùng clip của ô icon không giao vùng nào. Gốc hàng lẻ (không
  có trong app, layout snap rect) với pad 0,1 làm ô icon snap lệch ra ngoài hàng dưới nửa pixel, nên mô hình trong crate
  không dùng pad 0,1 (pad 0,1 kiểm qua app ở `tests/list_text_clip.rs`).
- **Chuỗi nhiều dòng** (`\n` trong chữ của hàng): chiều cao căn giữa là một dòng (trước đây danh nghĩa nhiều dòng); hàng danh
  sách vốn là một dòng, không thêm xử lý.
- **Emoji**: phông của test không có emoji, nên emoji ghép được đo bằng glyph thay thế của phông; bất biến (không chia đôi
  grapheme) vẫn đúng, nhưng bề rộng emoji màu thật chưa kiểm.
- `tabs` vẫn dùng số đo danh nghĩa (`tabs::nominal`), ngoài phạm vi WP này.
