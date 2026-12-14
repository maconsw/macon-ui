# U-LIST-MEASURE: `ListView` đo chữ thật

Phát hiện khi chụp trang gallery với phông thật (U-GAL1): `RowGeometry` của danh sách dùng số đo **danh nghĩa**
(`tabs::nominal`, 0,5 em mỗi ký tự) để đặt và cắt chữ huy hiệu, chữ chính + phụ và chữ cuối hàng (`trailing`), nên với
phông thật chữ cuối hàng bị cắt hoặc lệch khỏi mép phải (hàng hẹp, có huy hiệu). WP này thay số đo danh nghĩa bằng số đo
thật, nhớ theo khoá, và cắt chữ ở ranh giới grapheme.

Không đổi API công khai, `Cargo.toml`, `Cargo.lock`, `deny.toml`, `rust-toolchain.toml`, `.github`; không đổi rev engine;
không thêm phụ thuộc. Không làm ảnh gallery (PM cập nhật sau).

## Phạm vi

- `widgets/list.rs`: `RowTexts` (bộ nhớ đệm số đo), `measure_rows` (điền nó cho các hàng thấy được), `RowGeometry::compute`
  nhận số đo, `TextSlot` (gốc, vùng, `keep`: số byte được vẽ), `paint_entry` vẽ `chuỗi[..keep]`.
- `widgets/text_input.rs`: `CaretStops::fit` (tiền tố dài nhất vừa một bề rộng, cắt ở ranh giới của bảng).
- `paint.rs`: `PaintInput::row_texts` (`pub(crate)`), `visible` thành `pub(crate)` (cùng điều kiện "hàng thấy được").
- `app.rs`: `UiApp::row_texts` và `measure_list_rows` (gọi ngay trước khi vẽ).
- Test: `widgets/list.rs` (`mod tests`), `tests/list.rs`; golden `tests/golden/list/narrow_badge_trailing_light.txt`.

## Quyết định

1. **Một đường đo, không có đường thứ hai.** Painter và `UiCx` không lộ API đo chữ (paint không có host). Đường đo chữ thật
   đã có là của ô nhập văn bản (U8b): `with_caret_metrics` trong `app.rs` chọn `UiHost::caret_metrics` của host, không có thì
   `CachedMeasureCaret` (bản đo theo đoạn trên `UiHost::measure_text`, nhớ bề rộng đoạn trong `SegmentWidths`), rồi
   `CaretStops::measure` dựng bảng hoành độ tại **mọi ranh giới grapheme**. Danh sách dùng đúng đường đó, kể cả bộ nhớ đoạn
   `SegmentWidths` chung với ô nhập. `UiApp::redraw` gọi `measure_list_rows` ngay trước `compute_text_frames`/vẽ (cùng chỗ ô
   nhập đo), và vẽ chỉ **đọc** `RowTexts` qua `PaintInput`. `Context` của engine được ghim chỉ có `measure_text`, nên trên
   engine thật đường này là `CachedMeasureCaret` trên `Context::measure_text`.
2. **Khoá và bộ nhớ đệm.** `RowTexts` nhớ `CaretStops` theo (văn bản, kiểu chữ) trong một lần chuẩn bị có (scale, thế hệ chữ
   của UI): scale hay thế hệ chữ khác lần trước thì bỏ hết (thế hệ chữ của UI tăng khi `UiHost::text_generation` đổi, như ô
   nhập và canvas K6). Chuỗi đã có không bao giờ đo lại; đếm tất định ở `RowTexts::measured` (chỉ test). Chỉ hàng **thấy
   được** (`paint::visible`, cùng điều kiện paint dùng để vẽ) được chuẩn bị, nên hàng ngoài khung không tốn lần đo nào. Quá
   4.096 chuỗi thì chỉ giữ chuỗi của lần chuẩn bị hiện tại (như `SegmentWidths`).
3. **Hình học.** Thứ tự và quy tắc vùng như U-LIST (chữ cuối hàng trước, tối đa `TRAILING_SHARE` = 0,4 bề rộng hàng và
   không đè icon; rồi huy hiệu; rồi chữ chính), chỉ đổi nguồn số đo và thêm phép cắt:
   - mỗi đoạn chữ giữ **tiền tố dài nhất vừa** từ gốc (đã snap) tới mép phải vùng của nó, cắt ở **ranh giới grapheme**
     (`CaretStops::fit`); không grapheme nào vừa thì `keep = 0` và không vẽ (đường "không đủ chỗ" như cũ: vùng rộng 0 thì
     không vẽ). Vẫn cắt theo vùng như cũ (chặn phần nhô của glyph);
   - chữ chính + phụ vẫn là **một** `TextPrimitive` (span `caption` cho chữ phụ). Hai kiểu chữ nên đo riêng (chính và khoảng
     hở bằng `body`, phụ bằng `caption`) rồi cộng; chữ phụ bị cắt trước, không còn grapheme nào của nó thì bỏ luôn khoảng hở;
     chữ chính không vừa thì cắt chữ chính;
   - chữ cuối hàng bị cắt (vượt 0,4 hàng hay phần còn lại) thì vùng của nó co theo phần được giữ, vẫn sát mép phải. Gốc
     của nó snap **xuống** lưới pixel (trước đây làm tròn), nên chữ giữ lại luôn kết thúc trước mép phải; vùng có thể rộng hơn
     phần chữ dưới một pixel vật lý;
   - chiều cao dùng để căn giữa theo chiều dọc là chiều cao **một dòng** của kiểu chữ (1,25 × cỡ, như engine), bằng số đo
     danh nghĩa cũ với chuỗi một dòng.
4. **Gọi `paint` trực tiếp** (API công khai, không có host): không có `RowTexts`, hàng đo danh nghĩa (`FixedAdvanceMeasure`
   0,5 em qua cùng `MeasureCaret`/`CaretStops`), tức hành vi cũ cộng phép cắt ở ranh giới. `UiApp` luôn chuẩn bị đủ mọi hàng nó
   vẽ, nên nhánh này không chạy trong app.
5. **Tiếng Việt NFC và NFD.** Ranh giới là grapheme (UAX #29 của `text_index` engine), nên dấu tổ hợp của NFD không bao giờ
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
đổi thêm golden nào (golden đều ở scale 1 với pad/gap nguyên, nơi mép sau snap bằng mép chưa snap).

## Test

`widgets/list.rs` (`mod tests`):

- `random_real_font_rows_agree_with_the_reference_model`: **mô hình tham chiếu ngẫu nhiên với phông thật** (Be Vietnam Pro đi
  kèm repo ở `examples/gallery_render/fonts`, nạp bằng `TextSystem::with_font_data`, không cần phông hệ thống), 600 hàng (lượt
  r1; trước 400): chuỗi ghép ngẫu nhiên từ Latin, số, tiếng Việt NFC và NFD, emoji ghép (ZWJ, màu da, cờ), chữ rộng (CJK, toàn
  khổ), dấu cách, cộng ký tự ghép ở cuối chữ chính và đầu chữ phụ (r1 #1); bề rộng hàng 0..440 dp (một phần tư < 60 dp), gốc
  và bề rộng lẻ; scale 1 / 1,25 / 1,5 / 2 / 3; pad/gap mặc định và lẻ (r1 #2); có/không thụt, huy hiệu, chữ huy hiệu, chữ phụ,
  chữ cuối hàng. Bất biến: vùng không âm, không giao nhau (cả ô icon, cả theo pixel đã snap), nằm trong hàng; chữ giữ lại không
  tràn khỏi vùng và hàng; chỗ cắt bằng mô hình (tiền tố dài
  nhất vừa, đọc thẳng từ bảng bằng quét tuyến tính) và là ranh giới grapheme theo `text_index::is_grapheme_boundary` của
  engine; chữ cuối hàng sát mép phải, không quá 0,4 hàng, nguyên vẹn khi đủ chỗ, không bị chữ chính/huy hiệu đè, và khi vắng
  mặt thì đúng là không grapheme nào vừa; cùng số đo cho cùng hình học; **đo lại từ đầu** (phông mới, bộ nhớ đệm mới) cho đúng
  hình học cũ.
- `unchanged_rows_are_never_measured_again` (qua `Harness`, phông thật, 1.000 hàng trong `ScrollView` 200 dp): khung đầu chỉ đo
  chuỗi của hàng thấy được; vẽ lại 5 lần, di chuột, dựng lại cây với hàng ngoài khung đổi: **0 lần đo mới**; một hàng thấy
  được đổi chữ cuối hàng: **đúng 1**.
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

## Đột biến

Mỗi đột biến sửa một chỗ (bằng `sed`) trong bản sao của cây trên home1, chạy `cargo test -p macon-ui --lib --locked
widgets::list::tests` (M1, M7: thêm/hoặc `--test list` với test nêu trong bảng), rồi khôi phục tệp (`cmp` xác nhận sed đã
áp dụng và tệp đã khôi phục: in `RESTORED`). Kết quả mong đợi: đỏ. **Cả 7 đều bị bắt.**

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
- Cục bộ chỉ `cargo fmt --all`.

## Chưa kiểm / không chắc

- **Chưa nhìn ảnh thật**: không chạy GPU/cửa sổ; ảnh gallery do PM chụp lại. Bằng chứng là display list và số đo của
  `TextSystem` (cùng phông với gallery).
- **Cộng số đo theo đoạn**: `CachedMeasureCaret` đo theo đoạn (cắt ở khoảng trắng, ≤ 32 grapheme) rồi cộng, nên bề rộng của
  cả chuỗi có thể lệch số đo liền một khối vài phần trăm dp (kerning qua khoảng trắng); chữ chính và chữ phụ (hai kiểu chữ) cũng
  đo riêng rồi cộng. Đó là cùng sai số mà ô nhập đã chấp nhận ở U8b; vùng cắt vẫn chặn mọi phần nhô.
- **Engine thật có `caret_metrics` thì khác**: host có `UiHost::caret_metrics` (bố cục một khối) sẽ được dùng thay
  `CachedMeasureCaret`; `Context` của engine được ghim chưa có nên chưa kiểm trên engine thật.
- **Chuỗi nhiều dòng** (`\n` trong chữ của hàng): chiều cao căn giữa là một dòng (trước đây danh nghĩa nhiều dòng); hàng danh
  sách vốn là một dòng, không thêm xử lý.
- **Emoji**: phông của test không có emoji, nên emoji ghép được đo bằng glyph thay thế của phông; bất biến (không chia đôi
  grapheme) vẫn đúng, nhưng bề rộng emoji màu thật chưa kiểm.
- `tabs` vẫn dùng số đo danh nghĩa (`tabs::nominal`), ngoài phạm vi WP này.
