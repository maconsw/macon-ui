# U-TEXT-MASK: `TextInput` che chữ, cho mật khẩu (ui#123)

## API mới, tất cả **Experimental**, chỉ cộng thêm

| Nơi | Thêm |
|---|---|
| `widgets::text_input::TextInput` | `masked(self, bool)` |
| `text_edit::TextEditState` | `with_masked(self, bool)`, `is_masked()` |

## Quyết định

1. **Một `•` (U+2022) cho mỗi grapheme.** Khung đã vẽ, bảng vị trí con trỏ, hit-test và các lần sửa giữa hai khung đều dựng trên một
   bản **đã che** của state (`TextEditState::shown`). Vị trí nhấn về chuỗi thật theo số grapheme. Chữ thật không vào khung nên không có
   trong display list, bản dump của `testing`, hay phép đo chữ.
2. **Clipboard**: chép và cắt không làm gì; cắt cũng không xoá. Dán như thường.
3. **Không lộ ranh giới từ**: Ctrl+←/→ và Ctrl+Backspace/Delete coi cả chuỗi là một từ. `TextInput` chưa có nhấp đúp chọn từ; nhấp đúp
   chỉ đặt con trỏ, có test giữ điều đó cho ô che.
4. **`Debug`** của `TextInput` che in `<masked>` thay `value`. `Debug` của `TextEditState` che không in chữ, preedit, con trỏ hay vùng
   chọn (vị trí byte cho biết độ dài byte của từng ký tự).
5. **IME tắt khi ô che có focus** (`UiHost::set_ime_allowed(false)`), vì cửa sổ ứng viên của hệ điều hành hiện chữ thật. Rời ô hay hiện
   chữ thì bật lại; nếu đúng sự kiện đó vừa ngắt một phiên soạn thì bật ở sự kiện kế, để phiên cũ thật sự bị bỏ. Host vẫn gửi preedit
   thì preedit được che theo grapheme, chốt thì vào chuỗi thật như thường. Ô đang focus chuyển sang che giữa lúc soạn thì chữ dở được
   chốt vào ô, như khi mất focus. Hệ quả: không gõ được mật khẩu bằng IME của hệ điều hành.
6. **Không có hoàn tác** trong ô che: lịch sử sẽ giữ chữ đã xoá. Bật hay tắt che cũng xoá lịch sử.
7. Bật rồi tắt `masked` (nút "hiện mật khẩu") giữ con trỏ và vùng chọn.

## Chữ thật còn ở đâu

`on_change`, `TextInput::value`, `TextEditState::text` và `selected_text` (app cần chúng), sự kiện nhập của engine
(`PlatformEvent::TextInput`), và bộ nhớ của tiến trình: chuỗi không được xoá trắng khi bỏ. Số grapheme thấy được trên màn hình.

## Đã kiểm

- `tests/text_mask.rs` (12 test): chuỗi có dấu tổ hợp, emoji ZWJ và khoảng trắng; nhấp hai phía mọi ranh giới, kéo chọn, nhấn trước khung
  kế, hai đường vẽ, clipboard, `Debug` của `Element`, `WidgetState`, `UiRuntime`, `Harness`, preedit, thứ tự bật tắt IME.
- Bảng `invalidation`: đổi `masked` là `PAINT`; hai mật khẩu cùng số grapheme không vẽ lại.

## Giới hạn

- Chưa thử trên cửa sổ thật, chưa thử IME thật. `•` cần có trong phông của máy.
- `TextArea` không có chế độ che.
