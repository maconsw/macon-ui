# U-TEXT-UNDO: hoàn tác và làm lại trong `TextInput`, `TextArea` (ui#123)

## API mới, tất cả **Experimental**, chỉ cộng thêm

| Nơi | Thêm |
|---|---|
| `text_edit::EditCommand` | `Undo`, `Redo`, `Paste(String)` |
| `text_edit` | hằng `UNDO_MAX_STEPS` (256), `UNDO_MAX_BYTES` (2 MiB), `UNDO_GROUP_BYTES` (4096) |
| `text_edit::command_for_key` | `Ctrl+Z` → `Undo`; `Ctrl+Y`, `Ctrl+Shift+Z` → `Redo` (trước cho `None`) |

`TextEditState ==` không so lịch sử hoàn tác.

## Quyết định

1. **Một bước là một phép thay** (`removed` tại `start` thành `inserted`) kèm con trỏ và vùng chọn trước đó, con trỏ sau đó. Không chép
   cả chuỗi mỗi bước. Mã ở `text_edit/history.rs`.
2. **Gộp**: gõ liền nhau, xoá lùi liền nhau, xoá tới liền nhau. **Ngắt**: dời con trỏ hay đổi vùng chọn, đổi loại thao tác (gõ, xoá lùi,
   xoá tới), dán, IME chốt chữ, xoá vùng chọn (kể cả cắt), xoá từ, và chính một lần hoàn tác hay làm lại. Không ngắt theo thời gian hay
   theo từ. Bước gộp dài tối đa 4096 byte rồi sang bước mới.
3. **Hai trần**, tính chung cả hoàn tác và làm lại: quá thì bỏ bước cũ nhất. Một bước lớn hơn 2 MiB không giữ được; mọi bước trước nó
   cũng bị bỏ, vì không thể nhảy qua nó.
4. **Ô có điều khiển**: app trả lại đúng chuỗi của `on_change` thì lịch sử còn. App đặt `value` khác (đặt mới, sửa chữ, hay từ chối lần
   sửa) thì lịch sử bị **xoá** cả hai phía. Bước cũ là phép thay tại vị trí của chuỗi không còn nữa; áp lên chuỗi mới sẽ hỏng chữ của app.
   Hệ quả: ô mà app luôn đổi chữ (vd. viết hoa) thì không hoàn tác được.
5. Hoàn tác và làm lại phát `on_change` như gõ.
6. **IME**: chữ chốt là một bước riêng. Đang có preedit thì `Undo`/`Redo` không làm gì, preedit và lịch sử còn nguyên. winit phát preedit
   rỗng rồi mới chốt chữ, nên lõi nhớ "preedit vừa kết thúc" cho đúng một lệnh kế tiếp.
7. Hạ `max_len` hay `max_bytes` thì xoá lịch sử, nên hoàn tác không vượt `max_len`. Với `max_bytes`, giá trị của app vốn được dài hơn
   trần, và hoàn tác về chuỗi đó thì được.
8. Ô luôn nhận ba hợp phím, kể cả khi hết bước. App muốn dùng chúng thì xử lý ở `Ui::on_key`, vốn chạy trước ô.

## Đã kiểm

- `tests/text_undo.rs` (20 test): lõi, 400 dãy lệnh ngẫu nhiên đi hết hai chiều, hai trần, cả hai ô qua `Harness`.
- Chín đột biến (bỏ phím, dán như gõ, `set_text` giữ lịch sử, hoàn tác huỷ preedit, bỏ vùng sửa cho nhấn chuột trước khung kế, bỏ cờ IME,
  giữ bước làm lại, không ngắt khi dời con trỏ, hạ trần giữ lịch sử): mỗi cái làm đỏ ít nhất một test.

## Giới hạn

- Lịch sử mất khi ô bị gỡ hay đổi loại (cùng đời với state của ô).
- Chưa có nút hay API cho app gọi hoàn tác từ ngoài ô (menu Sửa).
- IME chỉ kiểm bằng sự kiện giả lập; chưa thử trên cửa sổ thật.
