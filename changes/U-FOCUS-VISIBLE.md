# U-FOCUS-VISIBLE: vòng focus chỉ hiện khi dùng bàn phím (#150), tắt cho một phần tử (#148), không bị cắt ở mép vùng cuộn (#151)

API công khai chỉ **cộng thêm**: `ControlTokens::focus_ring_always`, `Element::focus_ring`, `InteractionProps::focus_ring_hidden`,
`PaintInput::{focus_visible, with_focus_visible}`. Hành vi mặc định **đổi**: sau một cú nhấp hay chạm, vòng không còn hiện. Hợp đồng cho
app ở `///` của `Element::focusable` (mục "Focus ring"); quy tắc trong mã ở `//!` của `dispatch.rs`, mục "Vòng focus".

## Khi nào vòng hiện (#150)

Hai dữ kiện ở `UiRuntime`: cách nhập gần nhất (con trỏ hay bàn phím; chưa có gì thì coi như bàn phím) và
`WidgetState::focus_visible` của widget đang focus.

| Đường | Vòng |
|---|---|
| Tab, Shift+Tab, hợp phím thoát focus | hiện |
| Mũi tên, Home/End, PageUp/PageDown (không kèm Ctrl/Alt/Logo) khi focus đứng yên, kể cả sau cú nhấp | hiện |
| Phím mà widget dùng: Enter/Space trên nút, chữ nhảy tới mục menu, phím dời tab của `Dock` | hiện |
| Gõ chữ, phím tắt, Esc, phím bổ trợ, phím khoá | không đổi |
| Phím mà widget giữ cho mình bằng `key_capture` (terminal) | không đổi |
| Nhấn nút con trỏ bất kỳ (chuột hay chạm), kể cả khi focus không đổi | tắt ngay lúc nhấn |
| Rê, con lăn | không đổi (trừ rê trên mục menu) |
| `UiCx::focus*`, modal hay menu mở, focus trả về khi đóng | theo lần nhập gần nhất |
| Focus đặt trước mọi input (app đặt lúc khởi động, modal mở ở khung đầu) | hiện tới lần nhấn nút con trỏ đầu tiên (#159) |
| Cửa sổ mất rồi có lại focus | như trước khi mất |
| Rê tới một mục chọn được của menu đang focus | tắt; mục đó thành mục hoạt động |
| `TextInput`, `TextArea` | luôn hiện khi focus |

- **Trước input đầu tiên thì vòng hiện** (#159, giữ nguyên hành vi). Chưa biết người dùng dùng gì, và hai cách sai không ngang nhau: thừa
  vòng chỉ là một viền mất ở cú nhấp đầu; thiếu vòng thì Enter hay Space có thể kích hoạt một nút không có dấu gì (WCAG 2.4.7). Rê, lăn và
  cửa sổ nhận focus không tắt nó. App không muốn vòng lúc khởi động thì đừng đặt focus lúc đó.
- **Ô nhập luôn hiện vòng**: con trỏ nhấp nháy có lúc tắt và viền ô không đổi khi focus, nên không có vòng thì có lúc không biết chữ sẽ vào
  ô nào. Đây cũng là quy ước của `:focus-visible` trên web và của Windows.
- **Rê trong menu dời mục hoạt động**: nếu chỉ tắt vòng thì Enter chọn một mục khác mục đang sáng. Chỉ tính khi con trỏ thật sự dời và không
  giữ nút, nên menu mở dưới con trỏ đứng yên không đổi gì. `ListView`, `VirtualList` không theo quy tắc này.
- **Phím ↓ đầu tiên của menu mở bằng chuột tới mục đầu**: mục đó đã hoạt động mà chưa có dấu gì, nên phím chỉ làm vòng hiện ở nó. Không áp
  dụng khi mục hoạt động có nền chọn (`Select` đã có giá trị), khi đã rê hay bấm phím dời mục, khi menu mở bằng phím, hay khi theme luôn vẽ
  vòng. Dữ kiện ở `UiRuntime::row_untouched`. Các phím khác không đổi.
- **Nhấn chuột ở chỗ trống cũng tắt vòng**: focus vẫn ở widget cũ. Bấm phím điều hướng thì vòng hiện lại ở đó.
- **Đường lui**: `theme.controls.focus_ring_always = true` vẽ vòng cho mọi widget đang focus, như trước.
- **`focus_ring_width = 0` tắt hẳn vòng**, cả ở ô nhập. Trước đây 0 thành 2 dp. Theme có sẵn đặt 2, nên theme không đặt trường này không
  đổi. Âm hay không hữu hạn vẫn thành 2 dp.
- Gọi thẳng `paint` với `with_focused` vẫn vẽ vòng: `PaintInput::focus_visible` mặc định `true`.

## Tắt cho một phần tử (#148)

`Element::focus_ring(false)` chỉ tắt vòng; focus và phím giữ nguyên. Thắng cả `focus_ring_always`, không lan xuống con, dùng được cho danh
sách và nhóm chọn một. App phải tự cho thấy focus ở đâu (WCAG 2.4.7): canvas đọc `CanvasPaint::focused`. Đổi cờ này đánh dấu `PAINT`.

## Mép vùng cuộn (#151)

Vòng nằm ngoài widget 2 dp, nên widget sát mép vùng cuộn bị clip cắt mất cạnh. Cách chọn: **lùi cạnh thiếu chỗ vào trong**, không dời layout.

- Một cạnh lùi về mép clip khi vòng vượt mép mà cạnh của chính widget thì chưa. Các cạnh khác giữ nguyên.
- Cạnh của widget đã cuộn khuất thì để hở, như trước. Widget khuất hẳn thì không có vòng (trước đây còn một vạch khi nó khuất vừa đúng mép).
- Vòng dừng trước dải thanh cuộn của mọi tổ tiên có con trượt, và của chính widget khi cạnh đó phải lùi. Cạnh đã cuộn khuất (vd. trong
  `scroll_row` nằm trong `scroll_view`) vẫn để hở: khi đó vùng clip của vòng dừng ở dải thanh cuộn, vòng không khép lại trước nó.
- Vòng đã lùi bo góc theo widget. Trên nút hay nền `Primary` (cùng màu với vòng) có thêm một vạch `on_primary` sát mép trong.
- Áp dụng cho mọi nguồn clip: `scroll_view`, `scroll_row`, lồng nhau, phần tử trong ô của `split_pane` và `dock`. Vòng của danh sách vốn nằm trong
  hàng nên không đổi.

Không chọn lớp vòng vẽ ngoài clip: vòng đó đè lên vùng bên cạnh và phải tự biết khi nào widget đã cuộn khuất.

## Golden đổi

Mỗi tệp chỉ mất đúng dòng vẽ vòng (ở menu kèm dòng `clip` của nó); dòng được xoá bằng tay rồi test so lại, không ghi lại bằng
`MACON_UI_UPDATE_GOLDEN`.

- `golden/dock/preview_{edge,middle,side}_light.txt`: focus ở thanh tab do nhấn chuột để kéo tab.
- `golden/menu/{light,dark}.txt`: con trỏ rê trên mục đầu, nên vòng ở mục đang chọn nhường nền hover.

## Giới hạn đã biết

- Menu mở bằng chuột mà chưa rê: mục đầu đã là mục hoạt động nhưng không thấy, và Enter ngay lúc đó chọn nó.
- Con trỏ rời menu sau khi rê: mục rê cuối cùng vẫn là mục hoạt động dù không còn sáng.
- Widget sát mép **cửa sổ** (không có vùng clip nào) vẫn bị cửa sổ cắt vòng, như trước.
- Phần tử vẽ nền gần màu `focus_ring` bằng cách riêng (canvas) thì vòng lùi vào có thể khó thấy: dùng `focus_ring(false)` và tự vẽ.
- Chỉ thử bằng sự kiện giả, chưa thử trên cửa sổ thật, màn hình chạm hay IME thật. Chưa đo thời gian vẽ.

## Kiểm

- `tests/focus_visible.rs`: từng dòng của bảng trên, theme, `focus_ring(false)`, phím ↓ đầu tiên của menu (`Select`: `tests/menu.rs`).
- `tests/focus_ring_clip.rs`: mười loại widget ở bốn tỉ lệ, từng cạnh, lề nhỏ hơn độ dày vòng, thanh cuộn dọc và ngang, cuộn khuất một phần và
  khuất hẳn, nhóm chọn một, vùng cuộn lồng nhau, `split_pane`, nền `Primary`.
- Mô hình ngẫu nhiên của `tests/list.rs` có thêm dữ kiện "vòng hiện hay không".
- Hàng `state.focus_visible` và `interaction.focus_ring_hidden` trong bảng của `invalidation`.
