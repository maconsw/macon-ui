# U-APP-FONTS: ứng dụng nạp phông của mình

Theme đã nhận `FontFamily::Font(id)` ở `Typography::family` và `Typography::mono`, nhưng app dùng `Ui` không có cách lấy `FontId`.

## API mới, **Experimental**, chỉ cộng thêm

| Nơi | Thêm |
|---|---|
| `app::UiCx` | `load_font(Vec<u8>) -> Result<FontId, Error>`, `system_font(&str) -> Option<FontId>`, `set_generic(FontFamily, FontId) -> Result<(), Error>` |
| `app::UiHost` | ba hàm cùng tên; mặc định `Err(Error::Font(..))` hoặc `None`, nên host cũ vẫn biên dịch |
| `testing::FakeHost` | cài `load_font` và `set_generic` bằng một `TextSystem` thật không có phông của máy; `system_font` luôn `None` |

`impl UiHost for Context` chuyển thẳng tới ba hàm cùng tên của engine.

## Quyết định

1. **Không có sự kiện hay hàm khởi động riêng.** App nạp ở `Resized` đầu trong `on_platform_event`: sự kiện này tới trước khung đầu, và cũng là chỗ
   app đọc `system_theme`. Khung đầu đã vẽ bằng phông mới.
2. `load_font` và `set_generic` thành công thì đánh dấu dựng lại `view` và **xin khung**. Khác với các hàm texture: phông mới có thể đổi cả chữ đang
   hiện mà app không trỏ tới. Lỗi thì không đổi gì và không xin khung. `system_font` không đổi chữ nào nên không xin.
3. Bộ nhớ đo chữ và khoá canvas không phải sửa: engine tăng `text_generation` khi nạp phông hay gán họ, và `UiApp` đã theo dõi giá trị đó.

## Giới hạn

- Không gỡ được phông (engine không có API).
- Tệp TTC: mọi mặt chữ được nạp nhưng `FontId` là của mặt đầu; mặt thuộc họ khác không có id.
- Danh sách phông dự phòng (`FontConfig`) và họ phông của một phần đoạn chữ chưa đặt được từ UI.
- `FakeHost` không đo chữ bằng phông đã nạp.
- Chưa xem trên cửa sổ thật. Test chạy trên `FakeHost` và vòng `headless` thật của engine.

Test: `tests/app_fonts.rs`.
