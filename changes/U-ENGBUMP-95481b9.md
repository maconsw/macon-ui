# U-ENGBUMP: nâng engine rev lên `95481b9`

`macon-engine` rev `22be48ba5928c17d74102eece00a1a1611d1ade3` → `95481b9b907fcef935f62d4dce65149d1da1c1ff` (`main` của engine, CI xanh,
ngày 2026-12-25, qua 14 commit). Đổi rev ở `Cargo.toml`; ở `Cargo.lock` chỉ đổi dòng `source` của engine. `deny.toml` giữ nguyên.

Lý do: giữ chuỗi phiên bản ghim bám engine.

## Ảnh hưởng tới macon-ui

- Không đổi mã trong `src/`, test hay ví dụ. Engine thêm `WindowConfig::{with_min_size, with_resizable, with_icon}`,
  `platform::SystemTheme`, `Context::system_theme` và `PlatformEvent::SystemThemeChanged` (experimental). Sự kiện mới đi
  thẳng tới `Ui::on_platform_event`; macon-ui không đưa `Context::system_theme` ra, nên app chưa đọc được chế độ lúc mở.
- Thay đổi mà app thấy được: xem `RELEASE_NOTES.md`. Engine cũng vẽ lượt hình không có cạnh dưới 1 px bằng pipeline rẻ hơn.

Chưa kiểm trên cửa sổ thật.
