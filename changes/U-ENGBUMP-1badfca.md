# U-ENGBUMP: nâng engine rev lên `1badfca`

`macon-engine` rev `05f8a6178fa10417fbafe0ab1be7b88ae13b77e2` → `1badfca7f4366d9372bc446cb5e4bfa21b766f86` (đầu `main` của
engine ngày 2026-12-23, qua 91 commit). Đổi rev ở `Cargo.toml` và dòng `source` ở `Cargo.lock`. Engine chỉ thêm `glam` làm
dev-dependency (không vào đồ thị của macon-ui) và `deny.toml` của engine không đổi, nên `deny.toml` ở đây giữ nguyên.

Lý do: cửa sổ tự phục hồi sau khi mất GPU (macon-engine #310).

## Ảnh hưởng tới macon-ui

- Biến thể mới `PlatformEvent::GpuRestored` và `GpuUnavailable(Error)`: `PlatformEvent` là `#[non_exhaustive]`, cả hai đi qua
  nhánh `_` của `UiApp` tới `Ui::on_platform_event` và đánh dấu dựng lại `view`. Không thêm API ở macon-ui.
- Sau `GpuRestored` mọi `TextureHandle` cũ là `Error::InvalidHandle`; texture do app sở hữu nên app tạo lại. Ví dụ `image` nạp
  lại ảnh (test `the_example_shows_errors_and_keeps_the_frame`), tài liệu `UiCx::create_texture` nêu quy tắc này.
- Đổi hành vi khác mà app thấy được: xem `RELEASE_NOTES.md`.

Chưa kiểm trên cửa sổ thật; chưa kiểm với mất GPU thật.
