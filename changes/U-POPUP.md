# U-POPUP: lớp phủ neo (`Popup`), `Menu`, `Select`

Issue #121. Chỉ **cộng thêm** API công khai (mọi mục `Experimental:`). Không đổi `Cargo.*`, `deny.toml`, `.github`.
Tệp này là thiết kế; phần đã làm và kết quả kiểm ghi ở `changes/U-MENU.md`.

## Ý chính

`Popup` là một **tầng phủ như `Modal`**, khác ở ba điểm: không scrim, nội dung đặt cạnh một neo, khung bo `radius.medium`.
Trong `dispatch`, `ElementKind::Popup` cho ra đúng `Behavior::Modal`. Vì vậy phạm vi focus, ngăn xếp trả focus
(`settle_overlays`), hit-test, Esc (bước 1.6), cắt phím đang giữ và huỷ capture là **cùng một mã**; các bảng ở `U-OVERLAY.md`
áp nguyên cho popup. Không có ngăn xếp thứ hai.

App giữ trạng thái mở/đóng (như `Modal`, `Checkbox`): popup có trong `view` là đang mở.

## API tối thiểu

| Nơi | Thêm |
|---|---|
| `widgets::popup` | `Anchor { Widget(Key), Point(Point) }` (`#[non_exhaustive]`); `Popup<Msg>`: `new(anchor, content)`, `on_dismiss`, `initial_focus`, `match_width` |
| `widgets::menu` | `MenuItem<Msg>`: `new(key, label, on_select)`, `enabled`, `selected`; `Menu<Msg>`: `new(anchor, on_dismiss)`, `item`, `separator`, `match_width` |
| `widgets::select` | `Select<Msg>`: `new(key, on_open, on_dismiss)`, `option(MenuItem)`, `placeholder`, `disabled`; `button()` và `menu()` trả `Element` |
| `Element` | `popup(Popup)`, `menu(Menu)` |
| `ElementKind` | biến thể `Popup { .. }` |
| `ListEntry` | biến thể `Menu(MenuItem)`, `Separator(Key)` |

Popup đặt làm con **cuối** của `Stack` gốc, như `Modal`:

```text
stack [ form (có nút "file"), menu neo vào "file" khi app đang mở nó ]
```

## Đặt chỗ

- Vùng cho phép là rect của nút `popup` (đầy `Stack` cha; với `Stack` gốc là cửa sổ). Nội dung không bao giờ lớn hơn vùng này.
- Dưới neo, mép trái trùng mép trái neo, cách `spacing.xs` (neo điểm: không cách). Không đủ chỗ dưới thì **lật** lên trên. Cả
  hai phía không đủ thì giữ phía dưới rồi **kẹp**, có thể đè lên neo. Chiều ngang chỉ kẹp.
- Rect của neo là rect **đã cuộn** của chính lần layout đó, nên popup không trễ một khung.
- `Anchor::Widget(key)` khớp widget có khoá đó đứng **trước** popup trong cây; nhiều khớp thì lấy khớp **sau cùng** (tầng vẽ
  trên cùng: neo trong modal thắng neo trùng khoá ở nền). Khoá nên là duy nhất.
- `match_width(true)`: nội dung không hẹp hơn neo (Select).

## Bảng hành vi

| Tình huống | Hành vi |
|---|---|
| Nhấp ngoài | nhấn **rồi nhả** ngoài nội dung phát `on_dismiss`. Cú nhấp bị nuốt, không tới widget bên dưới; nhấp lại nút mở vì thế chỉ đóng, không đóng rồi mở lại |
| Nhấp chỗ trống trong nội dung | không gì |
| Esc | widget đang focus dùng trước nếu nó giữ Esc; không thì `on_dismiss` của tầng trên cùng. Luôn bị nuốt |
| Tab / Shift+Tab | vòng trong popup. Menu là một điểm dừng nên Tab không đi đâu; không đóng menu |
| Focus khi mở | `initial_focus`, không có thì widget focus được đầu tiên |
| Focus khi đóng | về widget giữ focus trước khi mở, nếu nó còn focus được (bảng vòng đời ở `U-OVERLAY.md`) |
| Con lăn ngoài nội dung | vùng cuộn bên dưới không nhận, nên neo không trôi do người dùng cuộn |
| App cuộn, đổi cỡ cửa sổ, neo dời | chỗ đặt tính lại ở mỗi lần layout; popup không tự đóng |
| Neo bị cuộn khuất hay ra ngoài cửa sổ | vẫn đặt theo rect của neo rồi kẹp: popup nằm sát mép cửa sổ |
| Neo **biến mất** (không còn trong cây, đứng sau popup, điểm không hữu hạn) | popup vào **giữa** vùng cho phép. Không tự phát `on_dismiss`: app vừa bỏ neo thì bỏ luôn popup |
| Cửa sổ mất focus | popup còn mở |
| Popup trong modal | `stack [nền, modal, popup]`: popup là tầng trên cùng, đóng thì focus về widget trong modal |
| Lồng nhau | tầng sau cùng trong cây ở trên. Nhấp ngoài và Esc đóng **một** tầng mỗi lần |
| `.disabled(true)` | như modal: vẫn chặn, không phát `on_dismiss` |

## Menu và Select

- Menu là popup chứa `ScrollView` chứa một node `list`; mỗi mục là một `list_entry`. Dùng lại phím, lần lặp, nhấp, hover, mục
  hoạt động, vòng focus và cuộn-vào-khung của `list`. ↑/↓ và Home/End **bỏ qua** mục vô hiệu và dòng ngăn, không quay vòng.
  Enter và Space phát `on_select`. Esc do popup lo.
- Để bỏ qua hàng, `InputIndex::rows` không trả hàng vô hiệu, trừ khi cả danh sách vô hiệu (khi đó giữ như cũ). `ListView` hiện
  không có cách tạo hàng vô hiệu lẻ nên không đổi hành vi. Dòng ngăn là một hàng luôn vô hiệu.
- Menu cao hơn cửa sổ: nội dung bị giới hạn bằng cửa sổ và `ScrollView` cuộn. Mở ra thì mục `selected` đầu tiên là mục hoạt động
  và được cuộn vào khung.
- Chọn một mục chỉ phát `on_select` của nó; app đóng menu trong `update` của thông điệp đó. Không phát kèm `on_dismiss`: hai
  thông điệp cho một thao tác buộc app phải lo thứ tự.
- `Select::button()` là `Button` hiện nhãn của mục đang `selected` (không có thì `placeholder`) và dấu ▾; `menu()` là menu neo
  vào khoá của nút, `match_width(true)`.

## Lựa chọn đã bỏ

1. **`Placement::Anchored` trên `Modal`.** `Placement` là `Copy`; neo theo `Key` làm mất `Copy`. Thêm trường vào biến thể
   `ElementKind::Modal` thì hỏng mã đang dựng biến thể đó. Cả hai phá API; biến thể mới thì không.
2. **Khai popup ngay cạnh nút, vẽ hoãn lại.** Gọn hơn cho app, nhưng popup ra ngoài luồng layout, clip, cuộn và thứ tự vẽ. Hiện
   thứ tự vẽ, hit-test và chỉ số node đều là thứ tự duyệt trước; `paint`, `can_reveal` và oracle vẽ dựa vào đó. Đặt ở `Stack`
   gốc cho cùng kết quả (trên cùng, không bị cha của neo cắt) mà không đổi bất biến nào. Có thể thêm sau mà không phá API.
3. **Đóng ngay lúc nhấn.** Giống menu hệ điều hành hơn, nhưng cần đường con trỏ riêng, và lần nhả sau đó rơi vào nền.
4. **Tự phát `on_dismiss` khi neo mất.** Thông điệp sinh từ layout tạo vòng `view` → `update` mà người dùng không gây ra.
5. **Neo bằng `WidgetId`.** App ghép nhiều hàm `view` thường không biết đường dẫn đầy đủ. `Anchor` là `#[non_exhaustive]` nên
   thêm được.
6. **Menu bằng cột `Button`.** Cần thêm điều hướng mũi tên giữa các nút; `list` đã có sẵn.

## Phần còn lại của #121

Chuột phải cho phần tử thường đã có: `changes/U-CONTEXT-MENU.md`. Gõ chữ để nhảy tới mục và ↓ trên nút Select: `changes/U-MENU.md`.
Tooltip: `changes/U-CONTEXT-MENU.md`.
Ngoài phạm vi của #121: menu con, phím tắt hiện ở mép phải mục.
