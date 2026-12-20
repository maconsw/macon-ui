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
  vùng; lượt r5: `avail_within`, `keep_within` cho clip hiệu lực), `paint_entry` vẽ `chuỗi[skip..keep]` theo hình học đã
  tính (`skip` = 0 trừ khi chỉ vẽ chữ phụ, lượt r6);
  lượt r5: `RowIndex` (các hàng thấy được của chỉ mục cho `measure_rows`), `TextHasher` (băm khoá chuỗi của `RowTexts`);
  lượt r6: `Measured` (bước kiểm hợp lệ **duy nhất** của số đo: `Good(w)` | `Bad`, thay `clean_width`), `fit_run` (xếp một
  đoạn theo "Bảng trạng thái", thay `fit_plain_by`), `TextSlot::skip` (phần vẽ `chuỗi[skip..keep]`: chữ phụ đứng một mình
  khi đoạn chữ chính `Bad`); lượt r7: `main_keep` xét số đo của chữ phụ trước, và chữ chính đứng một mình (không chữ phụ,
  chữ phụ `Bad` hay không vừa) luôn đo và cắt trên chính chuỗi chữ chính.
- `widgets/text_input.rs`: `CaretStops::fit` (tiền tố dài nhất vừa một bề rộng, cắt ở ranh giới của bảng; ứng viên của
  `cut`, gọi từ `fit_good` qua `s.fit(avail)`); `single_line` thành `pub(crate)` (lượt r3). `fit_within` (lượt r2, ứng
  viên `≤` hết chữ chính) từ r7 chỉ còn được gọi từ `fit` với `end = usize::MAX` (không giới hạn), nên được gộp vào `fit`
  ở r8 (Codex list-measure-r8 #3; `pub(crate)`, không đổi API công khai).
- `dispatch.rs` (lượt r3): `InputIndex::has_list_entries`, cờ "cây có hàng danh sách" ghi trong lượt dựng chỉ mục; lượt r5
  thay bằng `InputIndex::list_rows` (chỉ số node của các hàng **thấy được**) và `parent_slot` (cha, thứ tự trong các con).
- `paint.rs`: `PaintInput::row_texts` (`pub(crate)`), `visible` thành `pub(crate)` (cùng điều kiện "hàng thấy được").
- `app.rs`: `UiApp::row_texts` và `measure_list_rows` (gọi ngay trước khi vẽ; lượt r3: nguồn `HostRows`, bỏ qua khi cây không
  có hàng danh sách; lượt r5: lấy thẳng các hàng thấy được của chỉ mục, `pub(crate)` cho bench).
- `testing/harness.rs` (lượt r5, chỉ `cfg(test)`): `Harness::measure_list_rows` gọi đúng `UiApp::measure_list_rows` (bench).
- Test: `widgets/list.rs` (`mod tests`), `tests/list.rs`, `tests/list_text_clip.rs` (lượt r2); bench
  `tests/bench_list_frames.rs` (lượt r6, chỉ API công khai); golden `tests/golden/list/narrow_badge_trailing_light.txt`.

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
     tròn lên); chữ chính `[main_left, content_right]`; tiêu đề nhóm `[sau icon, right]`. Từ r5: huy hiệu không giữ grapheme
     nào thì không dành chỗ (`main_left` = `content_start`). Số đo hỏng: theo "Bảng trạng thái" (r6; nhánh r5 "bề rộng cả
     chuỗi không hữu hạn thì cắt và đặt `main_left` theo phần vẽ" bị bỏ);
   - **clip của tổ tiên** (r5, mục "Sửa theo Codex list-measure-r5" #2): vị trí các vùng không phụ thuộc clip; phần giữ của
     mỗi đoạn vừa clip **hiệu lực** (hàng ∩ vùng ∩ clip ngang của tổ tiên), nên clip của tổ tiên không cắt giữa grapheme đã
     giữ;
   - mỗi đoạn chữ giữ một **tiền tố đã xác nhận vừa** vùng của nó, cắt ở **ranh giới grapheme** (ứng viên từ
     `CaretStops::fit`, chốt bằng `cut`); bảo đảm chính xác (lượt r4, quyết định của PM) ở mục "Sửa theo Codex
     list-measure-r4": tiền tố **dài nhất** vừa khi bề rộng tiền tố của host đơn điệu, cực đại cục bộ với mọi host. Không
     tiền tố nào được xác nhận vừa thì `keep = 0` và không vẽ (đường "không đủ chỗ" như cũ: vùng rộng 0 thì không vẽ). Vẫn
     cắt theo vùng như cũ (chặn phần nhô của glyph);
   - **đo tiền tố như sẽ vẽ** (lượt r2, Codex list-measure-r2 #1; lượt r3 thay bằng quy tắc duy nhất): hợp đồng
     `CaretMetrics` cho phép host lấy vị trí con trỏ từ bố cục cả chuỗi, nên vị trí trong bảng của cả chuỗi không chắc bằng
     bề rộng của tiền tố đứng riêng (`AV`: bảng `[0, 6, 14]`, `A` riêng rộng 8). Từ r3: **mọi** bề rộng quyết định (giữ
     nguyên hay cắt, mép đặt theo bề rộng chữ) là số đo liền chuỗi của chính chuỗi sẽ vẽ; bảng chỉ đề xuất ứng viên, `cut`
     xác nhận nó (lùi khi vượt, tiến khi grapheme kế còn vừa; tối đa 8 lần đo ở **pha cục bộ** này: hết lượt thì `cut`
     chuyển sang tìm nhị phân `cut_bisect`, nên ngân sách đầy đủ mỗi đoạn chữ là 1 + 8 + `⌈log2(n + 1)⌉` lần đo, `n` grapheme:
     mục "Sửa theo Codex list-measure-r4" #1; Codex list-measure-r5 #4). Mọi số đo được nhớ theo (văn bản, kiểu chữ);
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
   kể cả tiền tố), giữ theo (chỉ số node, `rect`; từ r5 cả clip của tổ tiên), và `paint_entry` vẽ đúng hình học đó
   (`RowTexts::row`). Từ r5 `measure_rows` không duyệt cây: chỉ mục input ghi sẵn các hàng thấy được. Danh sách chuỗi
   cần đo vì thế do chính hình học quyết định (bỏ `for_each_text`, danh sách chuỗi riêng trước đây).
5. **Gọi `paint` trực tiếp** (API công khai, không có host): không có `RowTexts`, hình học tính khi vẽ với nguồn chỉ đọc
   (`Reading`): đo danh nghĩa (`FixedAdvanceMeasure` 0,5 em qua cùng `MeasureCaret`/`CaretStops`), tức hành vi cũ cộng phép
   cắt ở ranh giới. `UiApp` luôn tính sẵn mọi hàng nó vẽ, nên nhánh này không chạy trong app.
6. **Tiếng Việt NFC và NFD.** Ranh giới là grapheme (UAX #29 của `text_index` engine), nên dấu tổ hợp của NFD không bao giờ
   bị tách khỏi chữ gốc; số đo là của shaper (test: NFC và NFD cùng bề rộng với phông thật).

## Bảng trạng thái (số đo của từng đoạn; Codex list-measure-r6 #1, r7 #1)

Bất biến PM: số đo hỏng (NaN, ±vô cực, âm) của **một** đoạn chữ chỉ làm đoạn đó bị bỏ, không ảnh hưởng đoạn khác. Từ r7 phát
biểu mục tiêu: **với mọi hàng, display list (nội dung, vị trí, clip) của hàng có đoạn X `Bad` đúng bằng display list của
hàng không có đoạn X** (X ∈ {chữ chính, chữ phụ, huy hiệu, chữ cuối hàng, tiêu đề nhóm}; "không có" = chữ chính / tiêu đề
rỗng, chữ huy hiệu / chữ phụ / chữ cuối hàng `None`), và là thuộc tính của mô hình tiêm lỗi (mục "Sửa theo Codex
list-measure-r7"). Phạm vi thực hiện có giới hạn ở mục "Chưa kiểm / không chắc":

- **một bước kiểm hợp lệ**: số host trả chỉ đi vào hình học qua `Measured::of` (hữu hạn và `≥ 0` → `Good(w)`; NaN, ±vô cực,
  âm kể cả `-1e-7` → `Bad`; `-0.0` là `Good`), ở hai chỗ sinh số đo (`RowTexts::width` của nguồn có host, `Reading::run_width`
  của nguồn chỉ đọc), cả hai gọi đúng hàm đó. `RowMeasure::run_width` trả `Measured`; `cut`/`cut_bisect` chỉ hỏi
  `Measured::within(avail)` (`Bad` không bao giờ vừa); không nhánh nào đọc số đo thô (không còn `+∞` "hợp lệ nhưng không vừa");
- **số đo của mỗi đoạn**: số đo liền chuỗi của **cả chuỗi** của đoạn (cột 2); chữ chính được đo một mình khi chữ phụ bị bỏ. `fit_run` xếp một đoạn một kiểu chữ:
  `Bad` → `None` (đoạn bị bỏ; hàm tính chỗ không được gọi); `Good` vừa → giữ cả chuỗi; `Good` quá rộng → `cut` (tiền tố đo
  `Bad` là "không vừa");
- **thứ tự quyết định** `chữ cuối hàng → huy hiệu → chữ chính → chữ phụ`: đoạn sau chỉ đọc bề rộng **đã giữ** (luôn `Good`,
  hữu hạn) của các đoạn trước; đoạn `Bad` có bề rộng đã giữ 0 và **không** cộng khoảng hở. Riêng số đo của **chính** chữ phụ
  (cả chuỗi, không phụ thuộc đoạn nào) được xét trước đầu chữ chính (r7), vì nó quyết định có xét đầu `chính + "  "` hay
  chữ chính đứng một mình; khi đó mới biết số đo của chính chữ chính;
- **đoạn bị bỏ không góp vào chuỗi nào được đo hay cắt** (r7): các nhánh đã xét số đo hỏng xếp các đoạn còn lại như hàng không có
  đoạn bị bỏ; chữ chính đứng một mình luôn đo và cắt trên chính chuỗi chữ chính (`fit_plain`), không trên chuỗi ghép.

| Đoạn | Số đo của đoạn | `Good` vừa | `Good` quá rộng | `Bad` | Chỗ của các đoạn sau |
|---|---|---|---|---|---|
| Chữ cuối hàng | cả chuỗi (`caption`) | giữ; vùng `[xuống(right − w), right]` | cắt trong `min(w, 0,4 × hàng, right − content_start)`; vùng co theo phần vẽ; không tiền tố nào vừa: bỏ | bỏ | giữ: `content_right` = xuống(mép trái − gap); bỏ: `content_right` = `right` |
| Chữ huy hiệu | cả chuỗi (`caption`) | giữ; vùng `[content_start, min(main_left, content_right)]` | cắt trong `[content_start, min(lên(content_start + w + gap), content_right)]`; không tiền tố nào vừa: bỏ | bỏ (vùng rộng 0) | giữ ≥ 1 grapheme: `main_left` = lên(`content_start` + w + gap); bỏ: `main_left` = `content_start` |
| Chữ chính (không rỗng), có chữ phụ không rỗng và `Good` | đầu `chính + "  "` (`body`) | giữ chữ chính và khoảng hở; chữ phụ xếp trong `avail − w` | chữ phụ và khoảng hở bị bỏ; chữ chính đứng một mình (dòng không chữ phụ) | chữ chính **và khoảng hở** bị bỏ | chữ phụ: ngay sau đầu (`Good` vừa); **từ `main_left`**, đứng một mình trong cả `avail` (`Bad`); không có (`Good` quá rộng và chữ chính riêng `Good`); xếp lại từ `main_left` nếu chữ chính riêng `Bad` |
| Chữ chính, chữ phụ bị bỏ sau khi xét đầu | cả chữ chính (`body`), đo một mình | giữ | cắt | bỏ | nếu chữ phụ `Good`, xếp lại một mình trong cả `avail`; không giữ được grapheme nào thì không vẽ |
| Chữ chính, không chữ phụ (hay chữ phụ `Bad`) | cả chữ chính (`body`) | giữ | cắt ở ranh giới của chính chữ chính | bỏ | — |
| Chữ phụ | cả chữ phụ (`body` cỡ `caption`), xét **trước** đầu chữ chính | giữ | cắt; không grapheme nào vừa: bỏ | bỏ: như hàng không có chữ phụ | bỏ (hay không giữ gì): chữ chính đứng một mình, không khoảng hở, đo và cắt trên chính chuỗi chữ chính (r7; r8: cả khi đầu `Bad`) |
| Tiêu đề nhóm | cả chuỗi (`caption`) | giữ | cắt | bỏ | — |

**Thứ tự ưu tiên** (r8 #1; vòng 3 fix-listview-bad-head): xét chữ phụ trước đầu. Nếu chữ phụ bị bỏ vì `Bad`, không giữ được grapheme nào hoặc đầu không vừa, đo chữ chính một mình. Nếu số đo đó `Bad`, bất biến PM ưu tiên: bỏ chữ chính và xếp lại chữ phụ `Good` một mình trong cả `avail`. Nếu chữ chính `Good`, vẽ nó một mình như hàng không có chữ phụ. Đầu `Bad` và chữ phụ đứng một mình giữ được ≥ 1 grapheme thì bỏ đầu. Ví dụ còn 7 dp, `"a"` 6 dp, đầu `"a  "` NaN, chữ phụ `"b"` 10 dp: vẽ `"a"`. Trường hợp chữ phụ được giữ sau đầu `Good` không đo chữ chính riêng; xem giới hạn bên dưới.

Sau đó mỗi đoạn còn giữ được chốt theo clip **hiệu lực** của tổ tiên (r5 #2; vị trí không đổi). Chữ chính rỗng với chữ phụ
không rỗng (r7, đổi hành vi): **không có** chữ chính, như dòng `Bad` của chữ chính: chữ phụ từ `main_left`, không khoảng hở
(trước r7: đầu là riêng khoảng hở, khoảng hở vẽ trước chữ phụ). Đổi để "hàng không có chữ chính" là một hàng biểu diễn được
(`ListItem` luôn có chữ chính, rỗng là cách duy nhất để không có); không golden, ví dụ hay test nào có chữ chính rỗng kèm chữ
phụ. Đổi so với r5 (chỉ khi host trả số đo hỏng; host hiện có không trả): cả chuỗi `Bad` mà
tiền tố đo được thì đoạn bị **bỏ** (r5: cắt về tiền tố đó, huy hiệu dành chỗ theo phần vẽ); đầu chữ chính `Bad` thì chữ phụ
được vẽ từ `main_left` (r5: chữ phụ bị bỏ, chữ chính cắt theo số đo của riêng nó).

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

## Sửa theo Codex list-measure-r5

Không phát hiện nào CHẶN; ba "nên sửa" và một "nhỏ", đều đúng khi kiểm bằng mã. Test đỏ trước khi sửa (`lm-r5-red`, cây
`eac10a5` + test và bench mới): `cargo test -p macon-ui --test list_text_clip --locked -- a_bad_measurement an_ancestor_clip`
→ 2 đỏ: #1 `huy hiệu đo NaN (hàng 140 dp): các đoạn khác phải như khi không có nó` (display list thiếu đúng primitive `"a"` ở
`[28, 110]`, đúng phản ví dụ của Codex); #2 `ScrollView rộng 40: chữ "abcdefgh" (span []) tới 64, quá mép phải clip 40`.
#3: bench mới trên cùng cây (mục "Số đo", lượt r5): lượt đo hàng 27,04 % khung vẽ lại cây không có danh sách (> 10 %).

1. **Số đo hỏng của huy hiệu làm mất chữ chính** (`RowGeometry::compute`). Bất biến PM: số đo không hợp lệ (NaN, ±vô cực,
   âm) của **một** đoạn chữ chỉ làm đoạn đó bị bỏ (hay cắt về một tiền tố có số đo hợp lệ), không bao giờ dời hay bỏ đoạn
   khác. Sửa: `clean_width` coi số âm (kể cả −vô cực) là không hợp lệ như NaN (thành +vô cực: không vừa chỗ nào; trước đây âm
   thành 0, tức "vừa mọi chỗ"); huy hiệu **không giữ** grapheme nào thì không dành chỗ (`main_left` = `content_start`, vùng
   huy hiệu rộng 0); bề rộng cả chuỗi không hữu hạn mà vẫn giữ một tiền tố thì chỗ để cắt là tới `content_right` và
   `main_left` đặt theo phần vẽ (hữu hạn, đã đo). Rà mọi chỗ dùng `clean_width`/bề rộng cả chuỗi trong `compute`: tiêu đề nhóm
   và chữ chính chỉ ảnh hưởng chính chúng; chữ cuối hàng dời `content_right` theo **phần vẽ** (hữu hạn) và chỉ khi giữ được
   gì; chỉ huy hiệu dùng bề rộng cả chuỗi để đặt mép, nay chỉ khi hữu hạn và có giữ. Hệ quả nhỏ cho số đo hợp lệ: huy hiệu
   rỗng hay không vừa grapheme nào (hàng rất hẹp) nay nhường chỗ cho chữ chính (trước đây chữ chính cũng mất chỗ); chuỗi huy
   hiệu rỗng `""` nay như không có chữ huy hiệu. Test: `a_bad_measurement_of_one_run_drops_only_that_run` (`Harness`, host
   `Poison`: mỗi đoạn — huy hiệu, chữ chính và phụ, riêng chữ phụ, chữ cuối hàng — đo NaN, +vô cực, −vô cực, −1, −1e9; hàng 140
   và 60 dp; display list phải **đúng bằng** khung của cùng mục bỏ hẳn đoạn đó); mô hình ngẫu nhiên mới
   `random_rows_with_one_bad_run_keep_every_other_run_in_place` (800 ca, `KerningHost` và phông thật bọc trong `Poisoned`:
   hình học các đoạn khác bằng đúng hình học của mục bỏ đoạn đó); `a_badge_whose_whole_width_is_bad_reserves_only_its_drawn_prefix`
   (cả chuỗi `"XY"` NaN, `"X"` đo được: huy hiệu giữ `"X"`, chữ chính ở 38). Các host giả của mô hình tham chiếu cũ không
   sinh số đo không hữu hạn, nên bất biến này có mô hình ngẫu nhiên riêng (trên); mô hình tham chiếu cũ (trong crate) và
   `check_maximal` (tích hợp) nay tính độc lập chỗ của huy hiệu và đòi mép trái chữ chính đúng quy tắc mới.
2. **Clip ngang của tổ tiên** (`text_run`). **Chọn phương án A** (hợp đồng PM): clip của tổ tiên của hàng là
   `LayoutNode::clip`, đã có khi tính hình học (`measure_rows` đọc chính node layout mà `paint` vẽ), nên không cần đổi kiến
   trúc: `RowGeometry::compute` nhận `clip`; vị trí các vùng không đổi theo clip; phần giữ của mỗi đoạn chọn theo clip
   **hiệu lực** (`TextSlot::avail_within`: từ gốc chữ tới mép phải của vùng ∩ clip ngang; tiêu đề và chữ chính cắt thẳng
   trên chỗ đó, huy hiệu và chữ cuối hàng — vị trí phụ thuộc phần vẽ không clip — chốt lại tiền tố đã giữ, `keep_within`,
   không đo thêm khi clip không hẹp hơn vùng). Clip hiệu lực rỗng, hẹp hơn mọi tiền tố, hay **bắt đầu sau gốc chữ**
   (grapheme đầu sẽ bị cắt; không xảy ra với layout hiện có vì không có cuộn ngang) thì đoạn đó không được vẽ. Chiều dọc: clip
   vẫn cắt glyph (hàng cuộn dở), như mọi widget. Hình học đã tính khoá theo (`rect`, clip). Doc của `RowGeometry::compute`
   (câu "clip … bắt đầu đúng ở gốc chữ" nay đúng cho clip hiệu lực) và của `text_run` sửa theo. Test:
   `an_ancestor_clip_never_cuts_a_kept_grapheme` (`Harness`, danh sách 200 dp trong `ScrollView` 40 dp: còn đúng `"abcd"`,
   28 ≤ 32 < 35; `ScrollView` 12 dp: không vẽ chữ chính; bộ kiểm chung đòi mọi chữ vừa clip đã vẽ) và mô hình ngẫu nhiên
   `random_ancestor_clips_never_cut_a_kept_grapheme` (1.500 ca, `KerningHost`: vị trí không phụ thuộc clip, mỗi đoạn giữ đúng
   tiền tố dài nhất vừa clip hiệu lực, clip bắt đầu sau gốc chữ thì không giữ gì).
3. **Lượt duyệt cả cây mỗi khung khi có danh sách** (`measure_list_rows`). Đo trước (bench mới
   `bench_redraw_of_a_large_tree_with_a_long_list`, đường `Harness::render` thật): vượt ngân sách 10 % khi 5.000 nhãn nằm trong
   `ScrollView`. Lần sửa đầu (chỉ đi vào cây con có hàng, dùng `end` của chỉ mục) **không** đủ: 28,02 % (vẫn chạm cả 1.000 hàng
   của danh sách). Sửa: lượt dựng chỉ mục input (đã thăm mọi node ở mỗi lần dựng lại và layout lại, cùng layout với khung vẽ)
   ghi chỉ số node của các hàng **thấy được** (`paint::visible`, đúng điều kiện `paint` vẽ) và thứ tự của mỗi node trong các
   con của cha; `measure_rows` lấy thẳng từng hàng theo đường từ gốc (O(hàng thấy được × độ sâu)), không duyệt cây. Sau sửa:
   3,87 % (mục "Số đo"). Test: `every_painted_row_has_prepared_geometry_after_scrolling` (1.000 hàng, 12 lần cuộn và một lần
   dựng lại: mọi hàng `paint` vẽ có hình học đã tính cho đúng `rect` và clip, và chỉ chúng); các test cũ
   (`unchanged_rows_…`, `a_list_that_appears_…`, `removing_every_list_…`) qua.
4. **"Tối đa 8 lần đo mỗi đoạn chữ"** ("Quyết định" 3): sửa thành giới hạn của pha cục bộ và dẫn sang ngân sách đầy đủ
   1 + 8 + `⌈log2(n + 1)⌉` ở mục r4.

Ngân sách "hình học 1.000 hàng ≤ 1 ms p50": sau ba sửa trên, so xen kẽ cho thấy chậm hơn "trước" 1–10 % và có lượt vượt
1 ms; commit `c6089e5` đổi hàm băm của bảng số đo chuỗi (`TextHasher`) để lấy lại mức "trước" (mục "Số đo", lượt r5).

Không bác bỏ phát hiện nào. Golden: không đổi thêm (gate không ghi lại golden nào; so với `origin/main` chỉ
`narrow_badge_trailing_light.txt` đã duyệt).

## Sửa theo Codex list-measure-r6

Không phát hiện nào CHẶN; hai "nên sửa" và một "nhỏ", đều đúng khi kiểm bằng mã (#1 suy trực tiếp từ `main_keep` của
`cc9d7d0`: `head_width` NaN → `+∞`, nhánh `if head_width <= avail` bị bỏ qua, rồi chỉ tìm tiền tố trong `primary.len()`).
Test đỏ trước khi sửa (`lm-r6-red1`, cây `cc9d7d0` + test mới): `cargo test -p macon-ui --locked --lib --
random_faulty_hosts rows_that_appear_after_scrolling` → mô hình tiêm lỗi đỏ ở ca 1 (chữ chính `"ecbabaec"` + chữ phụ `"qr"`,
chỉ chữ chính Bad, hàng 298,3 dp: mã cũ vẽ `"ecbab"` — chữ chính cắt theo tiền tố đo được, chữ phụ mất — oracle đòi `"qr"`
từ `main_left`); `cargo test -p macon-ui --locked --test list_text_clip -- a_bad_head` → đỏ, display list có `"a"` trong
vùng chữ chính `[38, 110]` thay vì `"b"` (khẳng định đầu tiên đỏ là số chữ khác vùng chữ chính: test đếm sai 2, đúng là 3
gồm glyph icon; sửa trong cùng commit, không đổi kết luận). Test #3 qua trên mã cũ (mã cũ đúng ở chỗ đó); nó được viết để
bắt đột biến M1 "`paint_entry` bỏ `row_texts`" và bắt được (mục "Đột biến").

0. **Thiết kế lại phần chọn chữ của hàng** (yêu cầu PM: hai vòng r5, r6 cùng một lớp lỗi; không vá thêm một nhánh). Một bước
   kiểm hợp lệ (`Measured::of`), một số đo cho mỗi đoạn (`fit_run`, `main_keep`), thứ tự quyết định cố định; bảng trạng
   thái ở mục "Bảng trạng thái". Nhánh r5 cho huy hiệu có bề rộng cả chuỗi không hữu hạn (`whole.is_finite()`, dành chỗ theo
   phần vẽ) và `clean_width` (`+∞` làm số "hợp lệ nhưng không vừa") bị bỏ. Test cũ
   `a_badge_whose_whole_width_is_bad_reserves_only_its_drawn_prefix` đổi thành
   `a_badge_whose_whole_width_is_bad_is_dropped_even_when_a_prefix_measures` (huy hiệu `"XY"` NaN, `"X"` đo được: huy hiệu bị
   bỏ, chữ chính ở `content_start` 28 như hàng chỉ có icon; trước r6: giữ `"X"`, chữ chính ở 38). **Mô hình ngẫu nhiên tiêm
   lỗi** `random_faulty_hosts_draw_every_good_run_as_if_the_bad_runs_were_absent` (4.000 hàng, hạt cố định): host giả
   (`FaultHost`, phông giả cộng từng ký tự, bảng chữ rời nhau cho từng đoạn) trả số đo hỏng (NaN, ±vô cực, −1, −1e-7, −1e9)
   cho **một tập con ngẫu nhiên các chuỗi**: mỗi đoạn Bad với xác suất 1/3 (chuỗi cả đoạn và một tập con ngẫu nhiên các tiền
   tố, chọn theo băm của chuỗi), chữ chính Bad 2/6 và **chỉ đầu** `chính + "  "` Bad 1/6 (đúng phản ví dụ); bề rộng hàng (kể
   cả 0–89 dp), gốc hàng, scale (1; 1,25; 1,5; 2; 3), clip của tổ tiên (1/3 số ca), huy hiệu có/không chữ, tiêu đề nhóm (1/8)
   ngẫu nhiên. **Oracle độc lập** (`Oracle`, viết lại thẳng từ bảng trạng thái, không gọi `RowGeometry`, `Grid`, `TextSlot`,
   `cut` hay `fit_*`): mọi đoạn **vẽ ra** (mép trái, bề rộng vùng, tung độ gốc, chuỗi vẽ) và ô icon phải **đúng bằng** oracle,
   tức đoạn Bad biến mất và các đoạn Good đặt như khi không có nó. Có đếm từng tình huống (mỗi tình huống > 100 ca): chữ
   phụ vẽ khi chữ chính Bad, chữ chính vẽ khi huy hiệu / chữ phụ / chữ cuối hàng Bad, huy hiệu vẽ khi chữ chính Bad, chữ cuối
   hàng vẽ khi đoạn khác Bad, mỗi loại đoạn Bad. Mô hình r5 (`random_rows_with_one_bad_run_…`) và ca `Harness` r5 giữ nguyên
   và qua.
1. **Đầu chữ chính đo hỏng làm mất chữ phụ** (`main_keep`). Sửa theo mục 0: đầu `Bad` → chữ chính và khoảng hở bị bỏ, chữ
   phụ là đoạn một mình từ `main_left` (`TextSlot::skip` = byte đầu chữ phụ; `paint_entry` vẽ `chuỗi[skip..keep]` với span cỡ
   và màu chữ phụ phủ cả chuỗi). Test `Harness` `a_bad_head_drops_only_the_primary_text_and_keeps_the_secondary` (host
   `OnlyBad`: chỉ đúng `"a  "` đo NaN, +vô cực, −vô cực, −1, −1e-7; hàng 140 dp): vùng chữ chính có đúng một chữ `"b"`, gốc
   và clip bằng vùng chữ chính của khung không đầu độc (nơi vẽ `"a  b"`), cùng kiểu chữ, màu, span `0..1` cỡ và màu chữ phụ;
   icon, huy hiệu, chữ cuối hàng như khung không đầu độc.
2. **Bench dựng lại chỉ mục chưa đo** (`InputIndex::build`). Bench mới `tests/bench_list_frames.rs` (chỉ API công khai, chạy
   được trên `main`): cùng cây 6.004 node, ba tình huống, so `main` (chưa có `kids`/`ordinals`/`list_rows`, đo chữ danh nghĩa),
   r5 (`cc9d7d0`) và HEAD; số đo ở mục "Số đo", lượt r6. Kết luận: ngân sách "≤ +10 % so với `main`" **đạt** ở cả ba tình huống
   (trung vị p50 theo lượt, HEAD so với `main`: khung không đổi +1,0 %; khung có cuộn −3,6 % và −0,5 % ở hai phiên; dựng lại
   cây chỉ nhãn −4,5 % và −0,8 %), không nới, nên không tối ưu thêm (không đổi `kids`/`ordinals`). Giới hạn: một lượt của
   cùng một bản dao động 71–101 ms trên máy dùng chung, lớn hơn nhiều phần thêm của `kids`/`ordinals` (hai `Vec<usize>` theo
   số node), nên bench này chỉ cho thấy phần thêm **không vượt** ngân sách, không đo được độ lớn của riêng nó.
3. **Test "có hình học" không bắt việc vẽ bằng số đo danh nghĩa** (`every_painted_row_…`). Thêm
   `rows_that_appear_after_scrolling_are_drawn_with_the_host_widths`: host `WideMeasure` (1 em mỗi ký tự, gấp đôi số đo danh
   nghĩa), 12 lần cuộn và một lần dựng lại; với **mọi** hàng vẽ ra (đếm > 20 hàng vừa xuất hiện sau cuộn), chữ chính và chữ
   cuối hàng trong display list phải có đúng chuỗi, gốc và clip hiệu lực (giao các clip lồng nhau) của hình học tính bằng số
   đo của host (một `Meter` mới), và tiền đề: hình học danh nghĩa cho chuỗi hay vùng khác. Bắt M1 (`paint_entry` nhận `None`
   thay `input.row_texts`).

Thêm (từ đột biến): `a_cut_confirmed_by_an_exact_table_costs_three_widths`: với bảng đúng, một lần cắt tốn đúng 3 bề rộng
(cả chuỗi, xác nhận ứng viên, grapheme kế không vừa); bắt M14 (pha cục bộ không tiến), đột biến mà từ r4 không mô hình nào
bắt vì tìm nhị phân dự phòng vẫn ra đúng chỗ cắt (chỉ tốn thêm lần đo).

Không bác bỏ phát hiện nào. Golden: không đổi thêm (host của golden không trả số đo hỏng).

## Sửa theo Codex list-measure-r7

Không phát hiện nào CHẶN; hai "nên sửa" và một "nhỏ", cả ba đúng khi kiểm bằng mã (`af5b74b`). #1: ở `main_keep`, chữ phụ
đo `Bad` cho `k = 0` từ `fit_plain`, rồi nhánh cuối gọi `cut(m, (&text, body), avail, (candidate, primary.len()), None)` trên
**chuỗi ghép**; với `"a\u{600}"` + `"b"`, byte 3 không là ranh giới của `"a\u{600}  b"` nên chỉ còn `"a"`, trong khi hàng không
có chữ phụ đi `fit_plain(primary)` và giữ đủ `"a\u{600}"`. #2: `Harness::scroll_at` đi qua `send` (phát ngay
`RedrawRequested`), `Harness::post` gọi `drain_redraws`, rồi bench gọi thêm `render`: mỗi mẫu cuộn / dựng lại đo hai khung.
#3: `kept` vẽ `text.get(slot.skip..slot.keep)`.

Test đỏ trước khi sửa (`lm-r7-red1`, cây `af5b74b` + test mới + bench mới, `main_keep` cũ): `cargo test -p macon-ui --locked
--no-fail-fast --lib -- widgets::list::tests` → **6 đỏ** (27 qua): `a_bad_secondary_draws_the_row_exactly_as_without_it` (ca
của Codex: "chữ phụ đo NaN, hàng rộng 120", display list khác: chữ chính `"a"` thay vì `"a\u{600}"`),
`a_prepend_ending_the_primary_text_is_cut_on_the_drawn_string` ("rộng 50: cắt … tại byte 1: chữ phụ bị bỏ, như hàng không có
chữ phụ"), `random_faulty_hosts_…` (ca 10: chữ chính `"\u{200d}babc🇻🇳"`, chữ phụ `"\u{200d}spr"`), và ba
`random_*_rows_agree_with_the_reference_model` (vd. phông thật, ca 8: chữ chính kết thúc bằng U+0602, chữ phụ không vừa: "chữ
chính giữ 27 byte nhưng 29 byte (rộng 114,254) cũng vừa 126,4"). Lệnh dừng ở `&&` nên bench không chạy trên cây đỏ (bench
mới không phụ thuộc mã sửa; đột biến M37, M38 là bằng chứng của nó).

1. **Chữ phụ bị bỏ làm cắt chữ chính trên chuỗi ghép; kết thúc lớp lỗi "số đo hỏng của một đoạn ảnh hưởng đoạn khác"**
   (lặp ở r5, r6, r7). Gốc chung của ca r7: một đoạn đã bị
   bỏ (chữ phụ) vẫn góp vào **chuỗi được đo và cắt** (chuỗi ghép), dù không được vẽ. Bất biến được phát biểu lại thành một
   đẳng thức kiểm được (mục "Bảng trạng thái"): **display list của hàng có đoạn X `Bad` = display list của hàng không có
   X**, và mã đạt nó theo cấu trúc: mọi nhánh bỏ một đoạn đi vào **đúng** nhánh của hàng không có đoạn đó.
   - `main_keep` (commit `a7c90fc`): (a) số đo của **chính** chữ phụ được xét trước; `Bad` thì `main_text(primary, None)`,
     tức đúng nhánh "không chữ phụ"; (b) chữ phụ không vừa (đầu `Good`): `fit_plain(primary)`, cũng đúng nhánh đó; nhánh
     `cut` trên chuỗi ghép và `fit_within` của đầu bị bỏ; (c) chữ chính rỗng = không có chữ chính (như đầu `Bad`: chữ phụ từ
     `main_left`, không khoảng hở). (b) là sửa của ca Codex. (a) là ca thứ hai cùng lớp mà thuộc tính mới đòi: chỉ đầu
     `chính + "  "` `Bad` và chữ phụ `Bad` thì r6 không vẽ gì, còn hàng không có chữ phụ vẽ chữ chính (đo một mình, `Good`).
     (c) cần để "hàng không có chữ chính" biểu diễn được (đổi hành vi, mục "Bảng trạng thái"; trước r7 chữ chính rỗng vẽ
     khoảng hở trước chữ phụ).
   - Chi phí (commit `15b6d93`): bản đầu của sửa này tra thêm bề rộng chữ phụ ở mỗi hàng và đo cả chữ chính ở hàng bỏ chữ
     phụ, làm hình học 1.000 hàng vượt 1 ms (mục "Số đo", lượt r7). Sửa: số đo của chữ phụ lấy một lần rồi dùng lại khi
     xếp nó (`fit_good`), và bề rộng đầu `chính + "  "` được nhớ trên mục của **chính** chữ chính (`TextEntry::head`,
     `RowTexts::head`; nguồn chỉ đọc đọc mục đó, chưa có thì số danh nghĩa), nên không hàng nào cấp phát chuỗi đầu hay chuỗi
     ghép khi đo (r6 cấp phát chuỗi ghép ở mọi hàng có chữ phụ). Đo lạnh tốn hơn: 4.366 lần đo (3.709 bề rộng, 657 bảng) so
     với 3.782 (3.073, 709) của r6, vì chữ phụ nay luôn được đo riêng (để biết nó `Bad` trước khi đụng chữ chính) bên cạnh
     đầu `chính + "  "` (bảng ít hơn: chỗ cắt nay tìm trên chính chữ phụ hay chính chữ chính, không trên chuỗi ghép; chưa
     tách riêng phần đóng góp của từng nguyên nhân). Chỉ xảy ra một lần cho mỗi chuỗi mới
     (lần đo mới khi không đổi: 0).
   - **Mô hình tiêm lỗi** (`random_faulty_hosts_draw_every_good_run_as_if_the_bad_runs_were_absent`) thêm các chiều còn
     thiếu: (i) **thuộc tính r7 ở mọi hàng**: dựng display list thật của hàng (`paint_row`: `RowTexts::prepare_row` với host
     tiêm lỗi rồi `paint_entry`, nên so cả nội dung, gốc, clip, span, màu, ô icon) và so **bằng nhau** với display list của
     cùng hàng **bỏ hẳn** từng đoạn Bad (`without`, `bad_parts`: số đo của chính đoạn theo bảng) và bỏ mọi đoạn Bad; (ii)
     chuỗi: chữ chính và chữ phụ có ký tự ở **đầu và cuối** (mỗi đầu xác suất 1/2: Prepend U+0600, U+06DD, U+070F, U+110BD;
     ZWJ; dấu tổ hợp U+0301; emoji ZWJ 👩‍💻; cờ 🇻🇳; regional indicator lẻ), chữ chính có thể rỗng; oracle cắt ở ranh giới
     grapheme của chuỗi được vẽ (`text_index`), `Faults` phân đoạn theo ký tự ASCII đầu tiên (ký tự nối không thuộc bảng chữ
     nào; chỉ trang trí từ không rỗng để chuỗi hỏng luôn mang bảng chữ của đoạn mình); (iii) ca "chỉ đầu chữ chính Bad"
     2/6 (trước 1/6), 6.000 hàng (trước 4.000), hạt mới. Đếm tình huống (mỗi loại > 100 ca), thêm: display list như khi bỏ
     từng loại đoạn, chữ chính vẽ khi chỉ đầu Bad và chữ phụ Bad, chữ phụ vẽ khi chữ chính rỗng, chữ phụ bắt đầu bằng ký tự
     nối được vẽ; riêng "chữ chính kết thúc bằng Prepend vẽ nguyên khi chữ phụ Bad" (cần bốn điều kiện cùng lúc) ≥ 30 ca.
     Mô hình cũ r5 (`random_rows_with_one_bad_run_…`) giữ nguyên và qua.
   - Ca hồi quy xác định `a_bad_secondary_draws_the_row_exactly_as_without_it`: chữ chính `"a\u{600}"`, chữ phụ `"b"` đo NaN,
     +vô cực, −vô cực, −1, −1e-7, hàng 120 / 200 / 400 dp: display list bằng display list của hàng bỏ hẳn chữ phụ, và hàng đó
     vẽ nguyên `"a\u{600}"` (tiền đề).
   - Test đổi theo (cùng commit): `a_prepend_ending_the_primary_text_is_never_split_from_the_gap` (r1 #1, đòi chỗ cắt là ranh
     giới của chuỗi ghép ở mọi bề rộng) thành `…_is_cut_on_the_drawn_string`: chữ phụ còn vẽ thì ranh giới của chuỗi ghép
     (không bao giờ byte 3), chữ phụ bị bỏ thì đúng phần giữ của hàng không chữ phụ, và có bề rộng giữ nguyên `"a\u{600}"`.
     Mô hình tham chiếu trong crate (`reference_model`, `random_ancestor_clips_…`) kiểm chữ chính + phụ qua một hàm,
     `check_main`, theo chuỗi được vẽ (chữ phụ một mình khi `skip > 0`, chữ chính một mình khi `keep ≤` hết chữ chính, chuỗi
     ghép khi không); `tests/list_text_clip.rs` (`check_maximal`): chữ chính rỗng là chữ phụ một mình (span từ 0), ứng viên
     `≤` hết chữ chính là ranh giới của chính chữ chính. Lập luận UAX #29 của r1 (biên chữ chính không là ranh giới của chuỗi
     ghép) vẫn đúng, nhưng nay chỉ áp cho chỗ cắt **trong** chữ phụ; chữ chính đứng một mình được vẽ như một chuỗi riêng (không
     span, không khoảng hở), nên chỗ cắt của nó là ranh giới của chính nó.
2. **Bench đo hai khung mỗi mẫu** (`tests/bench_list_frames.rs`, commit `7d4f1fc`). Mỗi mẫu: thao tác đưa vào app **không**
   phát khung, ngoài phần đo giờ (cuộn: `send_before_redraw(Scroll)`; dựng lại: `app_mut().ticks += 1`, đánh dấu `view`), rồi
   đo đúng một `render`. Mỗi mẫu kiểm `redraw_count` tăng **đúng 1 kể từ trước thao tác** (thao tác tự vẽ hay khung xin thêm
   khung đều đỏ), `view_count` tăng 1 ở mẫu dựng lại và 0 ở hai mẫu kia, mẫu cuộn đổi độ lệch cuộn (`LayoutNode::scroll`). Test
   thường `samples_time_exactly_one_frame_each` chạy cùng cách lấy mẫu trên cây 304 node (14 mẫu) trong mọi lượt `cargo test`.
   Tình huống (iii) nay là "trạng thái app đổi rồi một khung" thay vì "thông điệp rồi khung" (`Harness` không có cách đưa
   thông điệp mà không vẽ; `update` của bench không làm gì nên phần khác chỉ là đưa thông điệp qua runtime). Số đo: mục "Số
   đo", lượt r7.
3. **Change note**: mục "Phạm vi" ghi `paint_entry` vẽ `chuỗi[skip..keep]`.

Golden: không đổi (so với `origin/main` chỉ `narrow_badge_trailing_light.txt` đã duyệt; gate không ghi lại golden nào).

## Sửa theo Codex list-measure-r8

Không phát hiện nào CHẶN; hai "nên sửa" và một "nhỏ", cả ba đúng khi kiểm bằng mã (`77b3767`). Không bác bỏ phát hiện nào.

1. **Đầu `Bad` + chữ phụ không giữ gì: cả hai đoạn biến mất** (`main_keep`, commit `db0e60e`). Nhánh đầu `Bad` xếp chữ phụ
   đứng một mình trong cả `avail` rồi trả `(0, 0)` khi `k == 0`, trong khi hàng không có chữ phụ đo chữ chính một mình và
   vẽ nó. Ca của Codex: còn 7 dp, `"a"` 6 dp, đầu `"a  "` NaN, `"b"` 10 dp: mã r7 không vẽ gì, hàng không chữ phụ vẽ `"a"`.
   Oracle của mô hình tiêm lỗi đi cùng nhánh nên không thấy. Sửa: chốt **thứ tự ưu tiên** trong "Bảng trạng thái" (chữ phụ
   bị bỏ vì bất kỳ lý do nào thì chữ chính được đo lại một mình); `main_keep` cho nhánh đầu `Bad` với `k == 0` rơi xuống
   đúng `fit_plain(primary)` như hàng không có chữ phụ (một `match` trên `head_width`, một đường ra chung). Test:
   - ca xác định `a_bad_head_with_a_secondary_that_keeps_nothing_draws_the_primary_alone` (host trả đúng ba số đo trên, hàng
     43 dp, huy hiệu chỉ icon: vùng chữ chính `[28, 35]`, `avail` 7): hình học `skip` 0, `keep` 1; display list (nội dung,
     vị trí, clip) **bằng** display list của hàng không có chữ phụ, và hàng đó vẽ `"a"`;
   - mô hình tiêm lỗi: oracle viết lại theo bảng (đầu Bad: chữ phụ đứng một mình giữ `k > 0` thì vẽ nó, không thì chữ chính
     đứng một mình); `bad_parts` theo cùng quy tắc: khi chữ phụ `Good`, chữ chính là đoạn `Bad` nếu đầu `Bad` **và** (cả chữ
     chính `Bad` hay chữ phụ được vẽ, tức hàng bỏ chữ chính theo oracle có vẽ chữ phụ). Tình huống mới "chữ chính vẽ một mình
     khi đầu Bad và chữ phụ không giữ gì": 6 ca với hạt cố định (cần chỗ hẹp, như clip của tổ tiên), ngưỡng ≥ 1;
   - đỏ trước sửa: chạy hai test trên mã sửa (`lm-r8-focus1`) và trên bản sao cây mã sửa cộng lại `return (0, 0)` cũ
     (lượt dò `lm-r8-mut1`; tên này sau đó bị dùng lại cho lượt đột biến 41 ca, chạy nối tiếp, không đồng thời): ở bản sao,
     ca xác định đỏ ("chữ chính `a` đứng một mình": `(0, 0)` ≠ `(0, 1)`), mô hình tiêm lỗi đỏ ở ca 406 (chữ chính
     `"eabeed"`, chữ phụ `"\u{70f}stsq\u{70f}"`, clip rộng 21: oracle vẽ `"e"`, mã không vẽ gì). Ở mã sửa, ca xác định qua;
     mô hình chỉ đỏ ở ngưỡng đếm cũ (≥ 30, có 6 ca), hạ thành ≥ 1. Đột biến M41.
2. **Bench: kết luận vượt phạm vi số đo** (mục "Số đo", lượt r7). Sửa văn bản, không đo thêm: ngân sách +10 % đạt theo thống
   kê tổng hợp **của phiên** `lm-r7-bench3`; `lm-r7-bench2` vượt; nguyên nhân chênh lệch giữa hai phiên chưa được xác lập;
   số từng vòng ở `pm/tmp/lm-r7/bench2.log`, `bench3.log`; nợ đo lại theo cặp trên máy có tải ổn định (issue do PM mở).
3. **Mục "Phạm vi" còn ghi `CaretStops::fit_within`.** Kiểm mã: từ r7, người gọi duy nhất của `fit_within` là chính `fit`
   với `end = usize::MAX` (`partition_point` trên `bytes` trả hết bảng, nên `min` không đổi gì); đường cắt gọi `s.fit(avail)`
   trong `fit_good`. `fit_within` là `pub(crate)`, không thuộc API công khai: gộp vào `fit` (commit `1c96fa9`, hành vi y
   hệt) và sửa mục "Phạm vi".

Hình học 1.000 hàng sau sửa: mục "Số đo", lượt r8. Golden: không đổi (so với `origin/main` chỉ
`narrow_badge_trailing_light.txt`; gate không ghi lại golden nào).

## Đột biến

Mỗi đột biến sửa một chỗ (bằng `sed`; r3, r5: Python) trong bản sao của cây trên home1, chạy test nêu dưới, rồi khôi phục tệp (`cmp` xác
nhận sed đã áp dụng và tệp đã khôi phục: in `RESTORED`). Kết quả mong đợi: đỏ. Gồm **7 ca của lượt đầu (M1–M7), M8 của lượt
r1, M9–M11 của lượt r2, M12–M16 của lượt r3, M17–M21 của lượt r4, M22–M29 của lượt r5, M30–M35 của lượt r6, M36–M40 của
lượt r7 và M41 của lượt r8**. Lượt r6 chạy lại **cả 35** trên mã r6 (M1–M29 viết lại theo mã mới, cùng ý), mục "Lượt r6"
dưới bảng: **cả 35 đều bị bắt** (M14 sau khi thêm một test, xem đó). Lượt r7 chạy lại **cả 40** trên mã r7 (mục "Lượt r7"),
lượt r8 **cả 41** trên mã r8 (mục "Lượt r8"). Bảng dưới là kết quả của lượt gốc từng ca.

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
- Lượt r5 (`lm-r5-mut1`, trên `c80f509`): bản sao cây (`git archive`, ngoài worktree) kèm một script Python: chạy nền
  (baseline: lib 385, `list` 52, `list_text_clip` 15 passed), rồi mỗi đột biến thay đúng chuỗi cũ (kiểm số lần xuất hiện),
  chạy `cargo test -p macon-ui --locked --no-fail-fast --lib --test list_text_clip --test list`, ghi các test đỏ, khôi phục
  tệp và so lại nội dung (`RESTORED`). Chạy lại **M17–M20** của r4 trên mã r5 (đều bị bắt: M17 bởi hai ca `a_prefix_that_fits_…`;
  M18 bởi `a_long_label_…`, `a_long_text_…`, `cut_keeps_…`; M19 bởi `removing_every_list_…`; M20 bởi `a_first_grapheme_…`,
  `a_prefix_that_fits_…_drawn`, `cut_keeps_…`, `random_ancestor_clips_…`) và **M22–M29** mới. M1–M16 và M21 không chạy lại
  (mã của chúng đã đổi qua các lượt; script cũ không còn).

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
| M22 (r5 #1) huy hiệu rỗng vẫn dành chỗ (`if keep > 0` → luôn đúng) | 7 test: `a_bad_measurement_of_one_run_…`, `random_rows_with_one_bad_run_…`, `random_rows_have_disjoint_regions_…`, ba `random_*_rows_agree_with_the_reference_model`, `random_rows_on_four_hosts_…` |
| M23 (r5 #1) số âm đi qua (`w < 0.0` → `w == f32::NEG_INFINITY`) | `a_bad_measurement_of_one_run_…`, `random_rows_with_one_bad_run_…` |
| M24 (r5 #1) dành chỗ theo bề rộng cả chuỗi kể cả khi không hữu hạn | `a_badge_whose_whole_width_is_bad_reserves_only_its_drawn_prefix` (thêm ở r5 để bắt đúng nhánh này: hai test kia đầu độc mọi tiền tố nên huy hiệu không giữ gì) |
| M25 (r5 #2) bỏ qua clip của tổ tiên (`avail_within` = `avail`) | `an_ancestor_clip_never_cuts_a_kept_grapheme`, `random_ancestor_clips_never_cut_a_kept_grapheme` |
| M26 (r5 #2) cho phép clip bắt đầu sau gốc chữ | `random_ancestor_clips_…` (ca `Harness` không có cuộn ngang nên không tạo được clip như vậy) |
| M27 (r5 #2) huy hiệu, chữ cuối hàng không chốt lại theo clip (`keep_within(…, None)`) | `random_ancestor_clips_…` |
| M28 (r5 #3) thứ tự con lệch một (`kids[p] - 1` → `kids[p]`) | 14 test (cả `every_painted_row_has_prepared_geometry_after_scrolling`, `unchanged_rows_…`, các mô hình của `tests/list_text_clip.rs`) |
| M29 (r5 #3) hàng sau node 60 không được ghi | `every_painted_row_has_prepared_geometry_after_scrolling`, `removing_every_list_…`, `random_rows_on_four_hosts_…`, `random_rows_with_a_kerning_host_…` |

**Lượt r6** (`lm-r6-mut1`, rồi `lm-r6-mut2` cho M14; cây `bde79aa`, rồi `9342a5f`, bản sao ngoài worktree, script Python
như r5: thay đúng chuỗi cũ, kiểm số lần xuất hiện, chạy `cargo test -p macon-ui --locked --no-fail-fast --lib --test
list_text_clip --test list`, khôi phục và so lại nội dung: mọi ca `RESTORED`). Nền: lib 387, `list` 52, `list_text_clip` 16
passed (`lm-r6-mut2`: lib 388). M1–M29 viết lại trên mã r6 (cùng ý; M12, M13, M15 dùng `CaretStops::width`/`x_at` làm số
quyết định; M23 = `Measured::of` nhận số âm; M24 = huy hiệu Bad vẫn dành khoảng hở). Mới:

| Đột biến (r6) | Bị bắt bởi (đỏ) |
|---|---|
| M30 chữ chính Bad mà vẫn vẽ khoảng hở trước chữ phụ (`skip` = hết chữ chính) | `a_bad_head_drops_only_…`, `random_faulty_hosts_…` |
| M31 đọc số đo thô: cả chuỗi Bad thành `+∞` (cắt về tiền tố, như r5) | `random_faulty_hosts_…`, `a_badge_whose_whole_width_is_bad_is_dropped_…` |
| M32 huy hiệu Bad đẩy chữ chính tới `content_right` | 9 test (cả `random_faulty_hosts_…`, `a_bad_measurement_of_one_run_…`, `random_rows_with_one_bad_run_…`) |
| M33 bỏ kiểm Bad ở chữ phụ (chữ phụ Bad coi như vừa) | `random_faulty_hosts_…`, `a_bad_measurement_of_one_run_…`, `random_rows_with_one_bad_run_…` |
| M34 đầu chữ chính Bad bỏ luôn chữ phụ (hành vi r5) | `a_bad_head_drops_only_…`, `random_faulty_hosts_…` |
| M35 số âm rất nhỏ (`-1e-7`) là Good | `a_bad_head_drops_only_…`, `random_faulty_hosts_…` |

M1–M29 trên mã r6 (số test đỏ): M1 11 (gồm `rows_that_appear_after_scrolling_…`, `a_bad_head_…`), M2 5, M3 17, M4 2, M5 6, M6
6, M7 14, M8 10, M9 12, M10 7, M11 5, M12 9, M13 12, **M14 0 ở `lm-r6-mut1`** (từ r4, pha cục bộ không tiến thì `cut_bisect`
vẫn ra đúng tiền tố dài nhất: chỉ tốn thêm lần đo, không mô hình nào thấy), nay 1 (`a_cut_confirmed_by_an_exact_table_costs_
three_widths`, `lm-r6-mut2`), M15 4, M16 16, M17 2, M18 3, M19 1, M20 4, M21 12, M22 6, M23 4, M24 9, M25 3, M26 2, M27 2, M28
16, M29 5 (gồm `rows_that_appear_after_scrolling_…`). Mô hình tiêm lỗi mới bắt 21/35 (M3, M6–M9, M11, M12, M15, M21–M27,
M30–M35).

**Lượt r7** (`lm-r7-mut1`, cây `cfdb053`, bản sao ngoài worktree, cùng script như r6; lệnh mỗi đột biến: `cargo test -p
macon-ui --locked --no-fail-fast --lib --test list_text_clip --test list --test bench_list_frames`; mọi ca `RESTORED`): **cả
40 đều bị bắt** (M20 sau khi sửa đột biến, dưới). Nền:
lib 389, `bench_list_frames` 1 (1 ignored), `list` 52, `list_text_clip` 16 passed. Chạy lại **cả 35** cũ trên mã r7 (cùng ý;
M15 = bề rộng đầu lấy từ bảng thay `RowMeasure::head_width`, M33 = chữ phụ `Bad` coi như rộng 0, M34 viết theo `fit_good`)
cộng 5 mới:

| Đột biến (r7) | Bị bắt bởi (đỏ) |
|---|---|
| M36 #1: chữ phụ bị bỏ (không vừa) vẫn cắt chữ chính trên chuỗi ghép (mã r6) | 6 test: `a_prepend_ending_the_primary_text_is_cut_on_the_drawn_string`, `random_faulty_hosts_…`, ba `random_*_rows_agree_with_the_reference_model`, `random_rows_on_four_hosts_…` |
| M37 #2: mẫu cuộn đưa sự kiện qua `send` (đo cả khung của sự kiện, như r6) | `samples_time_exactly_one_frame_each` (`redraw_count`) |
| M38 #2: mẫu dựng lại vẽ thêm một khung trước khung được đo | `samples_time_exactly_one_frame_each` (`redraw_count`) |
| M39 #1: xét chữ phụ sau đầu (thứ tự r6: đầu `Bad` + chữ phụ `Bad` không vẽ gì) | `random_faulty_hosts_…` (chỉ mô hình tiêm lỗi: cần hai số đo hỏng cùng lúc) |
| M40 #1: chữ chính rỗng vẫn vẽ khoảng hở trước chữ phụ | `random_faulty_hosts_…`, `random_rows_on_four_hosts_…` |

M1–M35 trên mã r7 (số test đỏ): M1 11, M2 5, M3 17, M4 2, M5 6, M6 6, M7 15, M8 10, M9 12, M10 7, M11 5, M12 10, M13 13, M14
1, M15 4, M16 16, M17 2, M18 3, M19 1, M20 4 (lượt `lm-r7-mut1` của M20 **không biên dịch** được, E0308: đột biến còn trả `Some(Run)` như r6 trong khi
`fit_good` trả `Run`; sửa đột biến và chạy lại riêng ở `lm-r7-mut2`: `a_first_grapheme_…`, `a_prefix_that_fits_after_a_
wider_one_is_drawn`, `cut_keeps_…`, `random_ancestor_clips_…`), M21 9, M22 6, M23 5, M24 9, M25 3, M26 2, M27 2, M28 16, M29 5, M30 6,
M31 2, M32 9, M33 4 (gồm `a_bad_secondary_draws_the_row_exactly_as_without_it`), M34 7, M35 3 (gồm ca hồi quy mới). Mô hình
tiêm lỗi bắt 25/40 (M2, M3, M6–M9, M11, M12, M15, M21–M27, M30–M36, M39, M40); M37, M38 là đột biến của bench, ngoài phạm vi
mô hình.

**Lượt r8** (`lm-r8-mut1`, cây `0d5c628` qua `git archive`, ngoài worktree; script r7 chuyển sang mã r8, chế độ `check` xác
nhận cục bộ cả 41 chuỗi cũ xuất hiện đúng số lần; cùng lệnh mỗi đột biến như r7; mọi ca `RESTORED`, không ca nào `SKIP`): **cả
41 đều bị bắt**. Nền: lib 390, `bench_list_frames` 1 (1 ignored), `list` 52, `list_text_clip` 16 passed. Viết lại theo mã r8
(cùng ý): M30 (khoảng hở vẽ trước chữ phụ, trong nhánh `None` của `match`), M34 (đầu `Bad` bỏ chữ phụ: xoá phần xếp chữ phụ,
rơi xuống `fit_plain(primary)` như r5), M36 (ứng viên `≤` hết chữ chính tính thẳng từ `bytes()`/`xs()` của bảng đầu, vì
`fit_within` đã gộp vào `fit`). Mới:

| Đột biến (r8) | Bị bắt bởi (đỏ) |
|---|---|
| M41 #1: đầu `Bad`, chữ phụ đứng một mình không giữ gì → `(0, 0)` (mã r7) | `a_bad_head_with_a_secondary_that_keeps_nothing_draws_the_primary_alone`, `random_faulty_hosts_…` |

M1–M40 trên mã r8 (số test đỏ): M1 11, M2 5, M3 17, M4 2, M5 6, M6 6, M7 16, M8 10, M9 13, M10 7, M11 5, M12 10, M13 14, M14
1, M15 4, M16 16, M17 2, M18 3, M19 1, M20 4, M21 9, M22 6, M23 5, M24 9, M25 3, M26 2, M27 2, M28 16, M29 5, M30 6, M31 2,
M32 9, M33 4, M34 7, M35 3, M36 6, M37 1, M38 1, M39 1, M40 2. Log: `pm/tmp/lm-r8/mut1.log` (thư mục PM, ngoài repo).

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

**Lượt sửa Codex list-measure-r5 #3** (`bench_redraw_of_a_large_tree_with_a_long_list`, mới; `cargo test --release -p
macon-ui --lib --locked -- --ignored --nocapture bench_redraw_of_a_large_tree_with`). Đường đo: `Harness::render` (gọi
`UiApp::redraw` thật) của một cây **không đổi**: danh sách 1.000 hàng (huy hiệu, chữ chính, phụ, cuối hàng) trong một
`ScrollView` 240 × 200 dp (8 hàng thấy được), sau nó 5.000 nhãn, hoặc thẳng trong cột (cây "cột", 6.004 node) hoặc trong một
`ScrollView` cao 40 dp (cây "`ScrollView`", 6.005 node); "không có danh sách" là **cùng cây, cùng số node** với 1.000 hàng
thay bằng 1.000 nhãn (không `ListEntry`, nên `measure_list_rows` trả ngay). 400 vòng xen kẽ, p50/p95/p99. **Ngân sách**: lượt thêm do danh
sách, tức đúng `UiApp::measure_list_rows` (gọi qua `Harness::measure_list_rows`, cùng hàm `redraw` gọi), đo riêng trên cây có
danh sách đã vẽ, ≤ 10 % p50 của khung vẽ lại cây không có danh sách. Cột "vẽ lại có/không" là cả khung, gồm cả vẽ 8 hàng
danh sách (nền, icon, chữ, khác với 8 nhãn), nên không phải số của ngân sách; ghi để đối chiếu.

Trước sửa (`lm-r5-red`, một lượt): cột: lượt đo hàng 5,34 %; `ScrollView`: 27,04 % (> 10 %). Lần sửa đầu (`lm-r5-fix1`,
chỉ bỏ qua cây con không có hàng): `ScrollView` 28,02 %, không đạt; sửa lại (ghi hàng thấy được lúc dựng chỉ mục). Xen kẽ
trong **cùng một** phiên home1 (`lm-r5-ba`, load average 9,6–13,6), "trước" = `eac10a5` + bench (`lm-r5-bb`), "sau" = `c80f509`:

| Lượt | Cây | Lượt đo hàng p50 / p95 / p99, trước → sau | % khung không danh sách p50, trước → sau | Vẽ lại có / không danh sách p50 (sau) |
|---|---|---:|---:|---:|
| 1 | cột | 74,6 / 115,0 / 127,1 → 14,0 / 38,9 / 43,3 µs | 4,30 → **0,64 %** | 2,161 / 2,199 ms |
| 1 | `ScrollView` | 47,5 / 49,3 / 68,6 → 6,4 / 7,0 / 23,6 µs | 27,70 → **3,77 %** | 192,5 / 169,1 µs |
| 2 | cột | 94,5 / 129,8 / 139,0 → 9,3 / 34,0 / 45,3 µs | 4,64 → **0,52 %** | 1,761 / 1,792 ms |
| 2 | `ScrollView` | 47,8 / 53,8 / 77,9 → 7,3 / 7,9 / 21,3 µs | 27,61 → **3,77 %** | 220,9 / 194,6 µs |
| 3 | cột | 78,7 / 134,9 / 153,6 → 14,3 / 40,1 / 57,2 µs | 4,42 → **0,61 %** | 2,268 / 2,339 ms |
| 3 | `ScrollView` | 47,9 / 50,5 / 68,0 → 6,5 / 7,6 / 9,5 µs | 27,53 → **3,65 %** | 201,3 / 177,0 µs |

- Trên HEAD cuối (`c6089e5`, sau gate `lm-r5-gate1`, một lượt): cột 34,0 / 40,0 / 47,3 µs = **1,31 %**; `ScrollView` 7,4 /
  9,9 / 14,5 µs = **3,91 %** (khung không danh sách p50 189,9 µs; vẽ lại có / không danh sách 218,2 / 189,9 µs).
- Ngân sách ≤ 10 %: **đạt** ở mọi lượt (≤ 3,91 %, `ScrollView` là ca xấu nhất), không nới. Kết luận chỉ cho đúng đường trên
  (khung không đổi, chỉ mục input không dựng lại); khung có dựng lại (cuộn, đổi dữ liệu) dựng chỉ mục O(số node) như trước
  r5, và nay ghi thêm hai `Vec` (hàng thấy được, thứ tự con) trong lượt đó: chưa đo riêng (r6: đo chặn trên, mục dưới).
- Cả khung vẽ lại với `ScrollView`: +13,5–13,8 % so với cây không danh sách (trước sửa: +36,7–37,4 %); phần còn lại là vẽ 8
  hàng danh sách (nhiều primitive hơn 8 nhãn) và không thuộc lượt đo hàng.

**Lượt sửa Codex list-measure-r5, hình học 1.000 hàng** (`bench_row_geometry_of_1000_unchanged_rows`, clip `None`; "trước"
= `eac10a5`, "sau" = `c80f509`, "sau + băm" = `c6089e5`; các cây build `--release` trong thư mục và `target` riêng, chạy xen
kẽ trong cùng phiên home1). Cột là p50 "một khung" (chuẩn bị + tra khi vẽ), con số của ngân sách ≤ 1 ms.

| Phiên (load average) | Lượt | Trước | Sau | Sau + băm |
|---|---|---:|---:|---:|
| `lm-r5-ba` (9,6–13,6) | 1 / 2 / 3 | 996 / 979 / 976 µs | 1.786 / 1.009 / 1.109 ms | — |
| `lm-r5-fx2` (7,8–8,9) | 1 / 2 / 3 / 4 / 5 | 839 / 884 / 848 / 874 / 848 µs | 906 / 971 / 883 / 885 / 907 µs | 1.080 / 854 / 841 / 863 / 883 µs |
| `lm-r5-fx3` (7,9–8,7), thứ tự đổi mỗi lượt | 1 … 8 | — | 889 / 873 / 1.044 / 917 / 882 / 922 / 912 / 877 µs | 843 / 841 / 966 / 914 / 840 / 844 / 855 / 836 µs |
| `lm-r5-gate1`, ngay sau gate (build cả workspace) | 1 | — | — | **1.142 ms** |
| `lm-r5-fx4` (7,8–9,5), thứ tự đổi mỗi lượt | 1 … 6 | 845 / 873 / 850 / 837 / 843 / 846 µs | — | 882 / 840 / 835 / 854 / 853 / 853 µs |

- Ở phiên tải nặng (`lm-r5-ba`) cả "trước" đã sát 1 ms (976–996 µs) và "sau" vượt ở cả ba lượt; ở phiên nhẹ hơn "sau" chậm
  hơn "trước" 1–10 % (với clip `None` phần thêm là so khoá `(rect, clip)` khi tra, phần tử `rows` lớn hơn, và chữ chính có
  thêm chỗ khi huy hiệu không giữ gì) và vẫn vượt 1 ms ở một lượt (`lm-r5-fx3` lượt 3: 1.044 µs).
- Không nới ngân sách: commit `c6089e5` băm khoá chuỗi của `RowTexts` bằng hàm băm kiểu Fx (`TextHasher`, không thêm phụ
  thuộc) thay SipHash. "Sau + băm" nhanh hơn "sau" ở **8/8** cặp của `lm-r5-fx3` (−0,3 % tới −8,5 %, trung vị ≈ −5 %), gần
  mức "trước"; p50 836–966 µs, mọi lượt < 1 ms. Lượt 1 của `lm-r5-fx2` (1.080 µs, lần đo lạnh 96 ms cũng cao) là lượt duy
  nhất của "sau + băm" vượt 1 ms trong các phiên so xen kẽ. Lượt chạy một mình ngay sau gate (`lm-r5-gate1`) cho 1.142 µs (p95
  1.530 µs, hình học riêng 1.007 µs: cả lần đo lạnh 105 ms cũng cao), không có "trước" cùng lúc để so; chạy lại riêng ngay sau
  đó (`lm-r5-fx4`), HEAD 835–882 µs ngang "trước" 837–873 µs, mọi lượt < 1 ms. Khoảng dư vẫn mỏng (3–16 %) trên máy dùng
  chung; phiên tải nặng như `lm-r5-ba` chưa chạy lại với "sau + băm".
- Lần đo mới khi 1.000 hàng không đổi: **0** ở mọi lượt, mọi cây. Đo lạnh 3.782 lần đo, như r4.

**Lượt sửa Codex list-measure-r6 #2** (`tests/bench_list_frames.rs`, mới; `cargo test --release -p macon-ui --locked --test
bench_list_frames --no-run` ở từng cây, rồi chạy thẳng binary `--ignored --nocapture bench_list_frames`). Ba cây build
`--release` trong thư mục và `target` riêng (mỗi tệp `touch` trước khi build vì `git archive` đặt mtime cũ): `main`
(`origin/main` = gốc của nhánh, cộng tệp bench), r5 (`cc9d7d0` cộng tệp bench), HEAD. Cùng cây 6.004 node: `ScrollView`
240 × 200 dp chứa 1.000 hàng danh sách (huy hiệu, chữ chính, phụ, cuối hàng), rồi 5.000 nhãn; cây "chỉ nhãn" thay danh sách
bằng 1.000 nhãn (cùng số node); phông thật; 30 khung khởi động, 400 khung đo mỗi tình huống, ba tình huống xen kẽ trong một
tiến trình. Thứ tự ba bản đổi mỗi vòng. Mỗi ô là **trung vị qua các lượt** của p50 / p95 / p99 mỗi lượt (ms); "min p50" là
p50 thấp nhất qua các lượt.

| Phiên (load average) | Tình huống | `main` p50 / p95 / p99 (min p50) | r5 | HEAD | HEAD so với `main` (p50) |
|---|---|---:|---:|---:|---:|
| `lm-r6-bench1`, 6 vòng (7,0 → 3,8) | (i) khung không đổi | 3,20 / 3,74 / 3,85 (3,07) | 3,55 / 3,93 / 4,04 (3,22) | 3,23 / 3,79 / 3,90 (3,12) | **+1,0 %** (min +1,6 %) |
| | (ii) cuộn (chỉ mục dựng lại) | 78,69 / 104,34 / 106,16 (71,74) | 88,00 / 104,02 / 105,73 (71,95) | 75,83 / 102,44 / 104,05 (70,72) | **−3,6 %** (min −1,4 %) |
| | (iii) dựng lại cây chỉ nhãn | 92,95 / 123,51 / 125,24 (84,23) | 103,28 / 122,74 / 124,13 (83,66) | 88,74 / 121,05 / 123,64 (82,80) | **−4,5 %** (min −1,7 %) |
| `lm-r6-bench2`, 8 vòng, `taskset -c 5` (9,95 → 3,2) | (ii) cuộn | 77,74 / 101,76 / 105,84 (74,24) | 77,08 / 101,76 / 107,91 (74,56) | 77,36 / 87,62 / 99,11 (70,90) | **−0,5 %** (min −4,5 %) |
| | (iii) dựng lại cây chỉ nhãn | 91,27 / 121,38 / 124,39 (86,82) | 91,05 / 120,74 / 127,31 (86,69) | 90,58 / 102,04 / 113,04 (82,96) | **−0,8 %** (min −4,4 %) |

- Ngân sách ≤ +10 % ở **mỗi** tình huống: đạt, không nới; không tối ưu thêm. Phiên 2 mất dòng (i): script lọc `^bench` mà
  dòng in đầu tiên của test dính sau tiêu đề `test bench_list_frames ...` của libtest (phiên 1 không bị; không chạy lại),
  nên (i) chỉ có phiên 1.
- Nhiễu: cùng một bản, p50 một lượt dao động hai mức (≈ 71–76 và ≈ 100 ms ở (ii); ≈ 83–90 và ≈ 119 ms ở (iii)) ở cả ba
  bản, ghim một lõi (phiên 2) giảm nhưng không hết. Các hiệu âm (HEAD "nhanh hơn" `main`) là nhiễu: HEAD làm nhiều việc
  hơn ở mọi tình huống. Khung có cuộn và khung dựng lại tốn ≈ 75–90 ms chủ yếu cho layout/đối chiếu 6.004 node, nên phần
  thêm của chỉ mục (ghi `kids`, `ordinals`, `list_rows` cho mỗi node) nằm dưới mức nhiễu; bench này không tách riêng được
  nó (chỉ cho chặn trên).
- Hình học 1.000 hàng (`bench_row_geometry_of_1000_unchanged_rows`, phiên `lm-r6-bench1`, xen kẽ r5 / HEAD, 4 vòng), p50
  "một khung": r5 829 / 832 / 856 / 834 µs, HEAD 861 / 867 / 840 / 853 µs (**< 1 ms** ở mọi lượt, +0–4 %); lần đo lạnh
  3.782 lần đo ở cả hai (bảng trạng thái không thêm lần đo nào với host thật).

**Lượt sửa Codex list-measure-r7 #2** (`tests/bench_list_frames.rs` mới: **đúng một khung mỗi mẫu**, kiểm bằng
`redraw_count`). Hai cây build `--release` trong thư mục và `target` riêng (mọi tệp `touch` sau `git archive`): `main` =
`origin/main` (`f8bc856`) cộng tệp bench mới, HEAD = `cfdb053`. Trước khi đo, ở mỗi cây chạy
`samples_time_exactly_one_frame_each` (`--release`): qua ở cả hai. Cùng cây 6.004 node như r6, 30 khung khởi động, 400 mẫu
mỗi tình huống, ghim `taskset -c 5`, thứ tự hai cây đổi mỗi vòng. Mỗi ô là **trung vị qua các vòng** của p50 / p95 / p99
mỗi vòng (ms); "min p50" là p50 thấp nhất.

| Phiên (load average) | Tình huống | `main` p50 / p95 / p99 (min p50) | HEAD p50 / p95 / p99 (min p50) | HEAD so với `main`, p50 / p95 / p99 |
|---|---|---:|---:|---:|
| `lm-r7-bench3`, 12 vòng (8,6 → 1,0 → 7,4) | (i) khung không đổi | 2,968 / 3,124 / 3,512 (2,954) | 3,087 / 3,321 / 3,701 (3,066) | **+4,0 / +6,3 / +5,4 %** |
| | (ii) cuộn | 68,18 / 73,83 / 81,47 (67,50) | 68,44 / 76,38 / 82,53 (67,62) | **+0,4 / +3,4 / +1,3 %** |
| | (iii) dựng lại cây chỉ nhãn | 80,68 / 86,38 / 94,89 (79,98) | 80,89 / 89,06 / 95,78 (79,59) | **+0,3 / +3,1 / +0,9 %** |
| `lm-r7-bench2`, 8 vòng (11,0 → 5,7) | (i) khung không đổi | 3,012 / 3,223 / 3,505 (2,957) | 3,275 / 3,800 / 3,981 (3,071) | +8,8 / +17,9 / +13,6 % |
| | (ii) cuộn | 69,20 / 75,92 / 84,45 (67,61) | 77,18 / 99,23 / 100,91 (68,41) | +11,5 / +30,7 / +19,5 % |
| | (iii) dựng lại cây chỉ nhãn | 82,00 / 89,31 / 95,90 (80,09) | 91,91 / 119,14 / 121,69 (80,89) | +12,1 / +33,4 / +26,9 % |

- **Kết luận có điều kiện** (Codex list-measure-r8 #2): ngân sách ≤ +10 % ở **mỗi** tình huống, p50 / p95 / p99, **đạt
  theo thống kê tổng hợp của phiên `lm-r7-bench3`** (máy yên hơn: load average 8,6 → 1,0 → 7,4), không nới. Phiên
  `lm-r7-bench2` (cùng mã, cùng script, máy tải nặng: load average 11,0 → 5,7) **vượt**: p95 (ii) +30,7 %, (iii) +33,4 %,
  so với +3,4 % và +3,1 % ở `lm-r7-bench3`. **Nguyên nhân** chênh lệch giữa hai phiên **chưa được xác lập**: tải máy là
  một giả thuyết, chưa được chứng minh; không kết luận "đạt" không điều kiện. Số từng vòng (p50 / p95 / p99 và load
  average mỗi vòng) lưu ở `pm/tmp/lm-r7/bench2.log` và `pm/tmp/lm-r7/bench3.log` (thư mục PM trên máy dev, **ngoài**
  repo). **Nợ**: đo lại theo cặp (xen kẽ `main` / HEAD) trên máy có tải ổn định; theo dõi bằng issue macon-ui do PM mở.
- Quan sát (không phải kết luận nguyên nhân): ở `lm-r7-bench2`, p50 mỗi vòng có hai mức (≈ 68 và ≈ 94–99 ms ở (ii); ≈ 80
  và ≈ 103–116 ms ở (iii)) ở **cả hai** cây, và HEAD rơi vào mức cao ở 4/8 vòng, `main` ở 2/8 (vòng 8 của `main`: 86,2 /
  103,1 ms). Ở hai vòng mà cả hai cây cùng ở mức thấp (6, 7) HEAD so với `main` p50: (i) +4,0 / +3,4 %, (ii) +1,0 / +1,2 %,
  (iii) +1,2 / +0,1 %. Vì thế đã đo lại ở phiên riêng (`lm-r7-bench3`, chỉ bench khung, 12 vòng, ghi load average mỗi
  vòng) thay vì tối ưu. Ngay trong `lm-r7-bench3`, vòng 1–6, HEAD so với `main` p50: (i) +3,2–4,4 %, (ii) 0,0–0,7 %, (iii)
  −0,8 – +0,3 %; vòng 7–12 dao động −22 – +16 % theo cả hai chiều (máy lại có tải).
- Phiên đầu `lm-r7-bench1` (trên `cc2c853`, trước commit `15b6d93`; load average 6,8 → 12,3): ba vòng đầu (i) +6 %, (ii)
  +1–3 %, (iii) +0–3 %; thay bằng hai phiên trên vì mã đổi.
- (i) là toàn bộ chi phí của WP này trên khung không đổi (`main` chưa có số đo thật): ≈ +0,12 ms, gồm lượt đo hàng và tra
  hình học của hàng thấy được. Bench không tách riêng phần của r7.

**Lượt sửa Codex list-measure-r7, hình học 1.000 hàng** (`bench_row_geometry_of_1000_unchanged_rows`; r6 = `af5b74b`,
HEAD; xen kẽ 4 vòng, `taskset -c 5`). Cột là p50 "một khung" (chuẩn bị + tra khi vẽ), con số của ngân sách ≤ 1 ms.

| Phiên (load average) | Bản | Vòng 1 / 2 / 3 / 4 | Đo lạnh (lần đo) |
|---|---|---:|---:|
| `lm-r7-bench1` (tới 12,3; 10,8 lúc xong) | r6 | 958 / 894 / 982 / 890 µs | 3.782 |
| | `cc2c853` (sửa #1, chưa tối ưu) | **1.112 / 1.067 / 1.065 / 1.050 µs** | 4.366 |
| `lm-r7-bench2` (6,1 → 5,7) | r6 | 1.032 / 996 / 995 / 991 µs | 3.782 |
| | HEAD `cfdb053` | **912 / 895 / 894 / 896 µs** | 4.366 |

- Bản đầu của sửa #1 **vượt** 1 ms ở cả 4 vòng (+8–19 % so với vòng r6 kề nó): mỗi hàng tra thêm bề rộng của chữ phụ, và
  hàng bỏ chữ phụ đo thêm cả chữ chính. Không nới: commit `15b6d93` (mục "Sửa theo Codex list-measure-r7" #1) đưa HEAD về
  894–912 µs, **nhanh hơn r6 cùng phiên** (991–1.032 µs, vượt 1 ms ở vòng 1) vì không còn cấp phát chuỗi ghép mỗi hàng.
  p95 HEAD 955–1.008 µs.
- Lần đo mới khi 1.000 hàng không đổi: **0** ở mọi vòng, mọi cây.

**Lượt sửa Codex list-measure-r8, hình học 1.000 hàng** (`bench_row_geometry_of_1000_unchanged_rows`; không đổi mã đo).
Phiên `lm-r8-bench1` (HEAD `0d5c628`, 4 lượt liền, không ghim lõi; load average 6,2 → 10,6): p50 "một khung" 984 / 987 / 992
/ 982 µs, p95 998–1.019 µs. Vì cao hơn số r7 ở phiên khác (894–912 µs), đo lại **theo cặp** ở phiên `lm-r8-bench2` (r7 =
`77b3767`, r8 = `0d5c628`, hai cây `git archive` với `target` riêng, mọi tệp `touch` trước khi build; 6 vòng xen kẽ, thứ tự
đổi mỗi vòng, `taskset -c 5`; load average 10,4 → 9,1):

| Vòng | 1 | 2 | 3 | 4 | 5 | 6 | Trung vị |
|---|---:|---:|---:|---:|---:|---:|---:|
| r7, p50 "một khung" (µs) | 976 | 832 | 834 | 811 | 914 | 851 | 843 |
| r8, p50 "một khung" (µs) | 937 | 830 | 808 | 831 | 905 | 843 | 837 |

- p50 **< 1 ms** ở mọi vòng của cả hai phiên; r8 so với r7 cùng phiên: trung vị −0,7 % (r7 842,5 µs), từng vòng −4,0 – +2,5 %. Sửa #1 chỉ đổi
  nhánh đầu `Bad` (host thật không trả số đo hỏng), sửa #3 bỏ một `partition_point` thừa; không thấy chênh lệch vượt nhiễu.
- p95 ở `lm-r8-bench2` là 1,52–1,53 ms ở **cả hai** cây (ghim một lõi trên máy tải 9–10); ngân sách là p50, nên không kết luận
  gì về p95 từ phiên này. Đo lạnh 4.366 lần đo ở mọi lượt (như r7); lần đo mới khi 1.000 hàng không đổi: **0**. Log:
  `pm/tmp/lm-r8/bench1.log`, `bench2.log` (thư mục PM, ngoài repo).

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
- **Lượt Codex list-measure-r5**: test đỏ trước khi sửa (`lm-r5-red`, mục "Sửa theo Codex list-measure-r5"). Sau sửa
  (`lm-r5-fix1`, `lm-r5-fix2`): `cargo test -p macon-ui --locked --test list_text_clip` và `cargo test -p macon-ui --locked
  --lib -- list::` qua, kèm bench (mục "Số đo"); `lm-r5-fix3`: `cargo test -p macon-ui --locked --no-fail-fast` (lọc bằng
  `grep` ở home1, nên chỉ để dò; kết quả chính thức là gate dưới). Commit trung gian `a6eb36c` (`lm-r5-c1`) và `7373aad`
  (`lm-r5-c2`), mỗi commit `git archive` ra thư mục riêng: `cargo fmt --check && cargo clippy -p macon-ui --all-targets
  --locked -- -D warnings && cargo test -p macon-ui --locked --lib -- list:: && cargo test -p macon-ui --locked --test
  list_text_clip`, đều `REMOTE_EXIT=0` (c1: 26 + 14 passed; c2: 27 + 15 passed). Đột biến (`lm-r5-mut1`) và bench
  (`lm-r5-ba`, cây "trước" `lm-r5-bb`; `lm-r5-fx2`, `lm-r5-fx3`, `lm-r5-fx4`): như hai mục trên. Gate (`lm-r5-gate1`, trên
  `c6089e5`, **không** `--skip`, `REMOTE_EXIT=0`): `cargo fmt --check && cargo clippy --workspace --all-targets --locked -- -D
  warnings && RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked && python3 tools/check_boundaries.py --root .
  && cargo build --examples --locked && cargo test --workspace --locked`, rồi hai bench. Kết quả: fmt, clippy, doc sạch; "Ranh
  giới kiến trúc: OK"; 46 dòng `test result: ok`, 0 failed (lib 385 passed, `tests/list.rs` 52 passed,
  `tests/list_text_clip.rs` 15 passed; 4 test `offscreen_` của `engine_contract` chạy và qua); so với `origin/main` chỉ golden
  `narrow_badge_trailing_light.txt` khác.
- **Lượt Codex list-measure-r6**: test đỏ trước khi sửa (`lm-r6-red1`, mục "Sửa theo Codex list-measure-r6"). Commit trung gian,
  mỗi commit `git archive` ra thư mục riêng với `target` riêng: `404da0d` (`lm-r6-commits`) và `0afb7be` (`lm-r6-commits2`;
  lượt đầu dùng chung `target` với `404da0d` nên cargo coi cây sau là "fresh" và không build lại — bỏ kết quả đó, chạy lại
  có `touch`): `cargo fmt --check && cargo clippy -p macon-ui --all-targets --locked -- -D warnings && cargo test -p macon-ui
  --locked --no-fail-fast --lib --test list --test list_text_clip`, đều `REMOTE_EXIT=0` (404da0d: 386 / 52 / 15; 0afb7be: 387 /
  52 / 16 passed). Đột biến (`lm-r6-mut1`, `lm-r6-mut2`) và bench (`lm-r6-bench1`, `lm-r6-bench2`): hai mục trên. Gate
  (`lm-r6-gate1`, trên `9342a5f` + note, **không** `--skip`, không lọc, `REMOTE_EXIT=0`): `cargo fmt --check && cargo clippy
  --workspace --all-targets --locked -- -D warnings && RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked &&
  python3 tools/check_boundaries.py --root . && cargo build --examples --locked && cargo test --workspace --locked`. Kết quả:
  fmt, clippy, doc sạch; "Ranh giới kiến trúc: OK"; 46 dòng `test result: ok`, 0 failed (lib 388 passed, `tests/list.rs` 52,
  `tests/list_text_clip.rs` 16, `tests/bench_list_frames.rs` 1 ignored; 4 test `offscreen_` của `engine_contract` chạy và
  qua); so với `origin/main` chỉ golden `narrow_badge_trailing_light.txt` khác.
- **Lượt Codex list-measure-r7**: test đỏ trước khi sửa (`lm-r7-red1`, mục "Sửa theo Codex list-measure-r7"). Sau sửa
  (`lm-r7-green1`, bản đầu của sửa #1, trước khi sửa hai test cũ; lệnh như `lm-r7-green2`): 2 đỏ, đều do đổi "chữ chính rỗng = không có chữ chính"
  (`random_ancestor_clips_…`: "chữ chính rộng 56 > chỗ 46" khi `skip = 2`; `list_text_clip` `random_rows_on_four_hosts_…`:
  chữ chính `"fi\u{600}(12)"` không là tiền tố của `"  fi\u{600}(12)"`): hai test đo theo chuỗi ghép cũ, sửa bằng `check_main`
  và `Segment` của chữ chính rỗng (cùng commit `a7c90fc`). `lm-r7-green2` (sau sửa đó): `cargo clippy -p macon-ui
  --all-targets --locked -- -D warnings && cargo test -p macon-ui --locked --no-fail-fast --lib --test list_text_clip --test
  list --test bench_list_frames`; `lm-r7-green3` (mã của `15b6d93`): `cargo fmt --check && ` + cùng lệnh; đều
  `REMOTE_EXIT=0` (lib 389, `list_text_clip` 16, `list` 52, `bench_list_frames` 1 passed + 1 ignored). Bench (`lm-r7-bench1`, `lm-r7-bench2`, `lm-r7-bench3`) và đột biến (`lm-r7-mut1`, `lm-r7-mut2`): hai
  mục trên. Gate (`lm-r7-gate1`, trên `cfdb053` + note, **không** `--skip`, không lọc, `REMOTE_EXIT=0`): `cargo fmt --check
  && cargo clippy --workspace --all-targets --locked -- -D warnings && RUSTDOCFLAGS="-D warnings" cargo doc --workspace
  --no-deps --locked && python3 tools/check_boundaries.py --root . && cargo build --examples --locked && cargo test
  --workspace --locked && python3 -m unittest discover -s tools -p test_*.py && python3 tools/generate_codemap.py --check`.
  Kết quả: fmt, clippy, doc sạch (0 dòng `warning`/`error`); "Ranh giới kiến trúc: OK"; 46 dòng `test result: ok`, 0 failed
  (lib 389 passed, `tests/list.rs` 52, `tests/list_text_clip.rs` 16, `tests/bench_list_frames.rs` 1 passed + 1 ignored; 4
  test `offscreen_` của `engine_contract` chạy và qua); unittest công cụ "Ran 208 tests … OK"; "CODEMAP: khớp mã". So với
  `origin/main` chỉ golden `narrow_badge_trailing_light.txt` khác.
- **Lượt Codex list-measure-r8**: dò (`lm-r8-focus1` trên mã sửa, `lm-r8-mut1` trên bản sao có đột biến M41): `cargo test -p
  macon-ui --lib --locked -- widgets::list::tests::a_bad_head widgets::list::tests::random_faulty_hosts
  widgets::list::tests::a_bad_secondary` (kết quả ở mục "Sửa theo Codex list-measure-r8" #1). Đột biến (`lm-r8-mut1`, lần thứ
  hai, `python3 mut.py`) và bench (`lm-r8-bench1`, `lm-r8-bench2`): hai mục trên. Gate (`lm-r8-gate1`, trên `0d5c628`,
  **không** `--skip`, không lọc, `REMOTE_EXIT=0`): `cargo fmt --check && cargo clippy --workspace --all-targets --locked -- -D
  warnings && RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked && python3 tools/check_boundaries.py --root
  . && cargo build --examples --locked && cargo test --workspace --locked && python3 -m unittest discover -s tools -p
  test_*.py && python3 tools/generate_codemap.py --check`. Kết quả: fmt, clippy, doc sạch (0 dòng `warning`/`error`); "Ranh
  giới kiến trúc: OK"; 46 dòng `test result: ok`, 0 failed (lib 390 passed, `tests/list.rs` 52, `tests/list_text_clip.rs`
  16, `tests/bench_list_frames.rs` 1 passed + 1 ignored; 4 test `offscreen_` của `engine_contract` chạy và qua); unittest
  công cụ "Ran 208 tests … OK"; "CODEMAP: khớp mã". So với `origin/main` chỉ golden `narrow_badge_trailing_light.txt` khác.
- Cục bộ chỉ `cargo fmt --all` và `python tools/generate_codemap.py [--check]`.

## Chưa kiểm / không chắc

- **Giới hạn đã biết — đầu `Good`, chữ chính một mình `Bad`, chữ phụ được giữ sau đầu**: PM đã xác nhận ngày 2026-12-20 thu hẹp bất biến và giữ ngoại lệ này vì phát hiện cần thêm một lần đo mỗi hàng có chữ phụ, vượt ngân sách `2*shown+1`. Chỉ phát hiện chữ chính riêng `Bad` khi nhánh đã đo nó; `room = head + secondary` là ngoại lệ có chủ ý. Các mức chỗ trong test `a_good_head_with_a_bad_primary_draws_like_no_primary` thuộc bất biến vì chữ phụ bị bỏ sau khi xét đầu; mô hình tiêm lỗi ngẫu nhiên không sinh trường hợp này vì chữ chính `Bad` luôn kèm đầu `Bad`. Nhánh chữ phụ bị bỏ đã xử lý nhờ số đo chữ chính một mình vốn cần thiết.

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
- **Clip bắt đầu sau gốc chữ** (r5 #2): đoạn đó bỏ hẳn (không vẽ phần còn lại). Layout hiện có không cuộn ngang nên không
  xảy ra; chỉ mô hình ngẫu nhiên trong crate kiểm nhánh này. Chiều dọc clip vẫn cắt glyph như mọi widget.
- **Số đo âm** (r5 #1): mọi số âm, kể cả âm rất nhỏ do làm tròn (ví dụ `-1e-7`), nay là không hợp lệ (đoạn đó bị bỏ). Host
  hiện có không trả số âm; `-0.0` vẫn hợp lệ (`-0.0 < 0.0` sai), `-1e-7` thì không.
- **Chỉ mục và layout đồng bộ** (r5 #3): `measure_rows` tin chỉ số node và thứ tự con của chỉ mục input khớp layout của
  khung (chỉ mục dựng lại cùng layout). Đường đi không về gốc, con không tồn tại hay node không phải hàng thấy được thì hàng
  đó bị bỏ qua và `paint` tính hình học bằng nguồn chỉ đọc. `every_painted_row_…` kiểm sau cuộn và dựng lại; chưa có test
  riêng cho đổi cỡ cửa sổ hay đổi theme.
- **Số đo trên máy dùng chung**: bench một tiến trình, nhiễu lớn giữa các phiên (mục "Số đo"). Ngân sách hình học 1.000
  hàng ≤ 1 ms còn dư mỏng: ở phiên tải nặng, cả mã trước r5 đã 976–996 µs; "sau + băm" chỉ đo ở phiên load ~8.
- **Đột biến cũ**: lượt r6 chạy lại cả 35 trên mã r6, nhưng M1–M29 là bản **viết lại** theo mã mới (script cũ của M1–M16
  không còn); cùng ý, không chắc cùng từng ký tự với bản gốc.
- **Số đo hỏng chỉ ở một phần tiền tố của đoạn Good** (r6): mô hình tiêm lỗi chỉ làm hỏng chuỗi của các đoạn **Bad** (cả
  chuỗi và một tập con tiền tố) và riêng đầu chữ chính; đoạn Good có mọi tiền tố đo được. Đoạn Good mà một tiền tố đo `Bad`
  được `cut` coi là "không vừa" ở tiền tố đó (bảo đảm của `cut` vẫn là cực đại cục bộ, như host không đơn điệu); không có
  oracle riêng cho trường hợp này.
- **Chữ chính đo được một mình nhưng đầu `chính + "  "` đo hỏng** (r6, r7): khi chữ phụ `Good`, chữ chính bị bỏ (số đo
  của đoạn là số đo của đầu), dù `chính` đứng riêng vừa. Từ r7, khi chữ phụ `Bad` thì không có đầu: chữ chính đo một mình
  và được vẽ (như hàng không có chữ phụ). Vì vậy quyết định của chữ chính phụ thuộc số đo **của chính** chữ phụ (cả chuỗi,
  không phụ thuộc vị trí), điều r6 đã tránh; bất biến "hàng có đoạn Bad = hàng không có đoạn đó" đòi đúng điều này. Từ r8,
  đầu `Bad` mà chữ phụ đứng một mình không giữ gì thì chữ chính `Good` cũng đo một mình (thứ tự ưu tiên, mục "Bảng trạng thái").
- **Bench khung (r7)**: đạt ≤ +10 % theo thống kê tổng hợp **của phiên** `lm-r7-bench3`; phiên `lm-r7-bench2` (load
  average 11) **vượt** (p50 từng vòng nhảy giữa hai mức ở cả hai cây; mục "Số đo", lượt r7). Nguyên nhân chênh lệch giữa
  hai phiên **chưa được xác lập** (Codex list-measure-r8 #2); nợ đo lại theo cặp trên máy có tải ổn định (issue macon-ui do
  PM mở). Bench khung không tách riêng phần của r7: `main` chưa có số đo thật, nên (i) +4 % là chi phí của cả WP trên khung
  không đổi. Chưa có cách giữ máy home1 yên khi đo.
- **Chuỗi trong mô hình tiêm lỗi** (r7): ký tự nối ở đầu/cuối là danh sách cố định 9 mục (4 Prepend, ZWJ, U+0301, 👩‍💻, 🇻🇳,
  một regional indicator lẻ); Prepend ở **giữa** từ, SpacingMark (vd. U+093F) và chuỗi Hangul chưa sinh. Phông của test không
  có emoji: emoji đo bằng glyph thay thế.
