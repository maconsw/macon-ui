# U8a: lõi soạn văn bản thuần

Chỉ **cộng thêm** API công khai (mọi mục là `Experimental:`). Không đổi API đang có, không đổi `Cargo.toml`/`Cargo.lock`.

## Module mới `macon_ui::text_edit`

- `TextEditState`: chuỗi một dòng, con trỏ, điểm neo vùng chọn, preedit của IME, giới hạn `max_len` theo grapheme.
  Mọi vị trí là chỉ số byte nằm trên ranh giới grapheme (UAX #29), dựa trên `engine::text_index`.
  - `new`, `with_max_len`, `max_len`, `text`, `caret`, `selection`, `selected_text`, `preedit`, `display`, `set_text`, `apply`.
- `EditCommand`: `Insert`, `Backspace`, `Delete`, `DeleteWordBackward`, `DeleteWordForward`, `Move { motion, select }`,
  `SelectAll`, `SetCaret { byte, select }`, `SetPreedit`, `ClearPreedit` (`#[non_exhaustive]`).
- `Motion`: `Left`, `Right`, `WordLeft`, `WordRight`, `Home`, `End` (`#[non_exhaustive]`).
- `Preedit` (`#[non_exhaustive]`, dựng bằng `Preedit::new`), `EditOutcome` (`#[non_exhaustive]`, `Default`).
- `command_for_key(&Key, Modifiers) -> Option<EditCommand>`: ánh xạ phím theo quy ước Windows (bảng trong rustdoc).

## Hành vi cần biết khi dùng (U8b)

- Lõi **một dòng**: `Insert`/`SetPreedit`/`new`/`set_text` loại ký tự điều khiển.
- `Insert` chốt preedit: huỷ preedit rồi chèn. Mọi lệnh khác (trừ `SetPreedit`) cũng huỷ preedit trước rồi mới chạy (không bị bỏ qua).
- `Insert` đặt con trỏ sau phần vừa chèn; nếu phần chèn ghép với chữ phía sau thành một grapheme (chèn `e` trước U+0301) thì con trỏ nằm sau grapheme đã ghép.
- Lọc ký tự điều khiển khỏi preedit cũng ánh xạ lại khoảng `cursor` về đúng ký tự IME đã chỉ.
- `SetPreedit` **không** sửa chuỗi chính, con trỏ hay vùng chọn: soạn bằng IME khi đang chọn chữ thì chữ đó vẫn còn trong
  `text()`/`selection()` suốt phiên soạn, chỉ bị thay khi IME chốt bằng `Insert`. Huỷ thuần tuý (`ClearPreedit`, `SetPreedit`
  rỗng) khôi phục nguyên trạng, kể cả chiều vùng chọn. Lệnh khác huỷ preedit **rồi thực thi** trên trạng thái đã khôi phục:
  `Move` đổi hoặc thu vùng chọn, `Backspace`/`Delete` xoá vùng chọn. `display()` vẽ preedit **thay cho vùng chọn**
  (khoảng trả về bắt đầu ở đầu vùng chọn, không còn luôn ở con trỏ); khi không chọn gì thì như trước (chèn tại con trỏ).
  Hệ quả cho U8b: lúc bắt đầu soạn `EditOutcome.text_changed` là `false` (trước đây `true` nếu đang có vùng chọn).
  Không đổi chữ ký API công khai; chỉ đổi hành vi của `SetPreedit` và `display()` như trên.
- Chữ rỗng tương đương `ClearPreedit`. Khoảng `cursor` không hợp lệ bị bỏ thành `None`.
- `max_len` đếm grapheme; `with_max_len` và `set_text` cắt chữ dài hơn; `Insert` bị cắt cho vừa.
- `set_text` với chuỗi trùng chuỗi hiện có là no-op (giữ caret, vùng chọn, preedit) để app phản chiếu `on_change` an toàn.
- `SetCaret` kẹp vị trí về ranh giới grapheme gần nhất phía trước, không panic.
- Ctrl+←/→ và Ctrl+Backspace/Delete bỏ qua khoảng trắng như Windows; dấu câu là một "từ" riêng theo UAX #29.
- `Shift+Delete` cho `None` (dành cho "cắt" của clipboard); Alt và phím logo luôn cho `None`.
