# U-TOKENS: chuẩn nhìn

Thay đổi API công khai: **chủ yếu cộng thêm, nhưng có HAI thay đổi hành vi** mà ứng dụng quan sát được (chữ ký không đổi nên biên dịch không báo gì): (1) `styles::blend_over` và `styles::contrast_ratio` (khi màu chữ có alpha) đổi kết quả, xem mục "Thay đổi hành vi: hợp alpha" bên dưới; (2) theme tối đổi `state_layers.hover`/`pressed` từ 0,08/0,12 xuống 0,03/0,04, xem "Hệ quả cho theme" ngay dưới đó. `ColorTokens::text_pairs()` và `all()` giữ nguyên chữ ký và nội dung.

`themes`:
- `ColorTokens` có thêm 6 trường: `surface_variant`, `success`, `warning`, `outline`, `selection`, `scrim` (`scrim` là token duy nhất có alpha).
- `ColorTokens::named()` (mọi token, danh sách mở rộng được), `role(ColorRole)`, `contrast_checks()`.
- `ColorRole` (`#[non_exhaustive]`), `ContrastCheck` (`#[non_exhaustive]`, có `new`, `ratio`, `passes`).
- `ControlTokens` (`#[non_exhaustive]`, có `new`, `target_sizes`) và trường `Theme.controls`.
- `Typography.mono: FontFamily` (mặc định `Monospace`), `Typography.mono_size` (14) và `Typography::mono_style()`.
- `border` đổi nghĩa: chỉ trang trí (dưới 3:1). Giá trị màu không đổi; viền có nghĩa dùng `outline`.

`styles`:
- `WCAG_AA_NON_TEXT` (3,0).
- `audit_text_contrast(&DisplayList, clear) -> Vec<ContrastIssue>` và `ContrastIssue` (`#[non_exhaustive]`, có `new`).

Lưu ý khi nâng cấp: struct literal của `ColorTokens`/`Theme`/`Typography` ngoài crate không dựng được (đã `#[non_exhaustive]`), nên không có gì vỡ.

Chỉnh so với bảng màu của kế hoạch: `success` sáng `#2E7D32` → `#2C7A30` (bản gốc chỉ 4,499:1 trên `surface_variant`). `tab_close_size` chọn 28 (khuyến nghị) thay vì 24.

## Thay đổi hành vi: hợp alpha

`styles::blend_over` (và `contrast_ratio` cho màu có alpha) trước đây trộn thẳng trên kênh sRGB; nay hợp trong không gian tuyến tính rồi đổi lại sRGB, khớp engine (engine đổi sRGB sang tuyến tính trước khi trộn alpha trên bề mặt sRGB). Màu đục (alpha = 1) và nền hoàn toàn trong suốt (alpha = 0) không đổi.

Ví dụ (đen α 0,5 trên trắng):

| | `blend_over` (kênh sRGB) | `contrast_ratio(đen α 0,5, trắng)` |
|---|---|---|
| Trước | 0,5 (≈ `#808080`) | ≈ 3,98 |
| Sau | ≈ 0,735 (≈ `#BBBBBB`, độ sáng tương đối 0,5) | ≈ 1,91 |

Màu ra sáng hơn và tương phản của chữ/nền có alpha thấp hơn so với số cũ. Mã gọi hàm này với alpha trong (0, 1) sẽ ra số khác (test đã đổi theo: kỳ vọng 0,5 thành ≈ 0,735).

Hướng nâng cấp: không cần đổi mã gọi; chỉ cần xem lại ngưỡng/giá trị kỳ vọng tự đặt (golden test, kiểm tương phản) nếu chúng dựa trên số cũ. Muốn giữ phép trộn kênh sRGB cũ phải tự tính; không còn hàm nào trong crate cho kết quả đó vì nó không khớp màu engine vẽ ra.

Hệ quả cho theme: theme tối giảm `state_layers.hover`/`pressed` từ 0,08/0,12 xuống 0,03/0,04. Lý do: với phép hợp tuyến tính đúng, lớp phủ 0,08/0,12 làm `text_secondary` chỉ còn 3,49:1 / 2,8:1 trên `surface` (dưới 4,5:1); 0,03/0,04 giữ ≥ 4,5:1 (test `text_on_state_layers_keeps_aa`). Ứng dụng đọc hai giá trị này sẽ thấy lớp hover/pressed của theme tối mờ hơn trước.

`audit_text_contrast` kiểm từng màu hiệu lực của đoạn chữ (cả `Span::color`), không chỉ `TextPrimitive::color`; mỗi màu vi phạm cho một `ContrastIssue` có `text` là phần chữ mang màu đó.

`audit_text_contrast` tính nền theo từng điểm thăm dò qua các lớp (viewport trong suốt ghép lên nền bên dưới tại đúng điểm đó) và bỏ qua viewport lồng trong viewport hoặc rỗng, như engine.

`audit_text_contrast` vẫn kiểm chữ bị clip một phần (điểm thăm dò dời vào phần giao với clip) thay vì bỏ cả đoạn.

`ColorRole::OnBackground` (cộng thêm): `on_background` và `on_surface` là hai trường độc lập nên cần hai vai trò; doc không còn nói chúng "luôn bằng nhau" (chỉ theme dựng sẵn đặt bằng nhau).

`audit_text_contrast` đo chữ trong viewport theo đúng thứ tự vẽ của engine (chữ vào texture viewport trước, texture ghép xuống sau): pixel có chữ và pixel không chữ cùng đi qua chuỗi lớp rồi mới so sánh. Chữ bán trong suốt trong viewport bán trong suốt vì vậy bị suy giảm hai lần (ví dụ chữ trắng α 0,25 trong viewport đen trong suốt trên nền đen ra 2,25:1, không phải 6:1).

`audit_text_contrast` dùng đúng quy tắc span của engine: `end` vượt chuỗi bị cắt, nhưng nếu còn span sai (rỗng, ngược, lệch ranh giới ký tự, chồng nhau, cỡ không hợp lệ) thì engine bỏ TOÀN BỘ span và audit cũng chỉ dùng `TextPrimitive::color`. Rect bo góc được xét đúng hình bo (`corner_radius` giới hạn như engine); viền và khử răng cưa ở cạnh bo vẫn không được mô hình hoá.

`audit_text_contrast` cũng mô phỏng thứ tự của engine khi chữ dài: engine cắt chuỗi theo ngân sách instance (một ký tự mỗi instance) TRƯỚC, rồi mới kiểm span trên chuỗi đã cắt. Audit làm cùng thứ tự (cắt, kiểm span, tính màu hiệu lực): span bắt đầu ở hoặc sau chỗ cắt bị bỏ riêng trước khi kiểm, nên một span sai nằm ở đó (ví dụ span rỗng ở cuối chuỗi đã cắt) không làm mất các span hợp lệ ở trước, dù trên chuỗi đầy đủ nó làm engine bỏ cả tập (test `audit_validates_spans_on_the_cut_text_like_the_engine`); cắt không làm một tập hợp lệ thành sai. `ContrastIssue::text` chỉ gồm phần được vẽ.

`audit_text_contrast` bỏ qua chữ có `style.size` NaN, vô cực hoặc ≤ 0 (engine không dàn và không vẽ chữ đó), và gộp màu hiệu lực bằng bảng băm (O(1) mỗi span; cả bước là O(n log n) vì span được sắp theo vị trí trước khi gộp). Giới hạn: ngân sách thật phụ thuộc cấu hình runtime (`ResourceBudget`, atlas, các primitive đã vẽ trước) mà audit không biết, nên dùng mặc định của engine ở rev đã ghim: `(1 << 30) / 64` = 16 777 216 ký tự mỗi đoạn. App đặt ngân sách nhỏ hơn hoặc vẽ chữ cực dài nên tự kiểm thêm.

`audit_text_contrast` là công cụ kiểm tra theo hướng bảo thủ nhưng không đầy đủ, không phải mô phỏng từng pixel của engine: không dựng lại bố cục hay raster, và kết quả rỗng không chứng minh mọi pixel chữ đạt tương phản. Mỗi đoạn chữ được thăm dò tối đa 3 điểm trên dòng đầu (`origin + (1, 1)` và hai điểm ở nửa và ở hết cận dưới chiều rộng dòng đầu = số ký tự trước chỗ ngắt dòng cứng × cỡ chữ nhỏ nhất × 0,25 em; nằm trong chữ thật nên không báo thừa); mỗi màu lấy tương phản xấu nhất qua các điểm, `ContrastIssue::bg` là nền tại điểm xấu nhất (test `audit_probes_along_the_first_line_and_reports_the_worst_backdrop`). Phần chữ xa hơn cận dưới, các dòng sau và chữ tự xuống dòng theo `max_width` (chỉ thăm dò điểm đầu) không được quét: nền đổi giữa đoạn chữ ở đó có thể bị bỏ sót.

`audit_text_contrast` quyết chữ bị clip có chạm clip hay không bằng hộp chữ ước lượng (cận trên từ cỡ chữ lớn nhất, số ký tự và số dòng; không đo font), không còn coi chữ kéo dài vô hạn sang phải/xuống dưới: chữ ngắn có gốc xa trước clip không còn bị báo. Engine đặt glyph tại `origin + glyph.x + slot.left` và `origin + glyph.y - slot.top`, nên hình glyph có thể nhô sang trái/lên trên gốc (bearing âm, dấu, ký tự cao): hộp ước lượng vì vậy được mở rộng về mọi phía thêm 1 em (cỡ chữ lớn nhất) và 1 dp làm tròn gốc, và chữ có gốc ngay sau mép clip không bị loại. Vì là cận trên nên chữ ở gần clip vẫn có thể bị báo thừa. Giới hạn: lề 1 em là ước lượng cho font thường gặp, không phải cận chứng minh được; font có glyph nhô xa hơn vẫn có thể bị bỏ sót. (Câu "không bị bỏ sót" ở phiên bản trước quá mạnh và đã được bỏ.)

Giới hạn đã công bố của `audit_text_contrast`:
- **Chỉ áp cho glyph đơn sắc (chữ thường).** Glyph màu (emoji, bitmap màu) được engine vẽ bằng màu lấy từ atlas và bỏ qua `TextPrimitive::color`/`Span::color` (chỉ dùng alpha; xem `text_color.wgsl` của engine). Audit không biết ký tự nào thành glyph màu nên vẫn tính theo màu của đoạn: kết quả cho các ký tự đó không được kiểm và không có giá trị. App có emoji tự kiểm riêng.
- **Chữ chồng chữ không được mô hình hoá**: chữ đã vẽ không được ghi vào lớp nền (kể cả trong viewport), nên chữ vẽ sau chỉ được đo trên rect, không phụ thuộc thứ tự vẽ của hai chữ chồng nhau.
- Hiệu năng: nền tại mỗi điểm thăm dò (tối đa 3) tính một lần mỗi đoạn chữ rồi dùng chung cho mọi màu span, nên chi phí là (số đoạn chữ × số rect đã vẽ trước, nhân tối đa 3) + O(n log n) theo số span (có bước sắp xếp); không có chỉ mục không gian cho danh sách rất nhiều rect. Phép đo thời gian nằm ở các test `bench_*` bị `#[ignore]`, không còn ngưỡng thời gian thực trong test mặc định.
