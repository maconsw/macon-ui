# U-SYSTHEME: đọc theme hệ thống lúc mở (ui#142)

Engine ghim (`95481b9`) có `Context::system_theme()` nhưng macon-ui chỉ chuyển sự kiện đổi, nên app chạy bằng
`app::run` không biết chế độ lúc mở. Chỉ cộng thêm API (`Experimental:`):

- `UiHost::system_theme()`, mặc định `None` (H7); `impl UiHost for Context` chuyển giá trị của engine.
- `UiCx::system_theme()`; app đọc ở `Resized` đầu tiên.
- `testing::FakeHost::set_system_theme`; `FakeHost::begin_event` cũng đặt giá trị theo `SystemThemeChanged`, như engine.

macon-ui không tự đổi `Theme`. `Harness` chưa có cách đặt giá trị trước `Resized` đầu tiên của nó: test theme lúc mở
dùng `UiApp::handle` với `FakeHost`.

Test: `tests/system_theme.rs` (một test chạy trên `headless` thật để kiểm nối `Context`). Chưa kiểm trên cửa sổ thật.
