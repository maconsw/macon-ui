# U-ENGBUMP: nâng engine rev lên `05f8a61`

`macon-engine` rev `7d2c36daa26ce21a5b9596ffd1d11307841960ff` → `05f8a6178fa10417fbafe0ab1be7b88ae13b77e2` (đầu `main` của
engine ngày 2026-12-23). Đổi rev ở `Cargo.toml` và dòng `source` ở `Cargo.lock`; engine không đổi phụ thuộc giữa hai rev
(`Cargo.lock` và `deny.toml` của engine giống nhau), nên `deny.toml` ở đây giữ nguyên.

Lý do: `Primitive::Image` (macon-engine #251) và các lời gọi texture trên `Context` (WP-T3 t3g) cho U-IMAGE 1b và 2.

## Ảnh hưởng tới macon-ui

- `Primitive` và `PlatformEvent` là `#[non_exhaustive]`: biến thể mới `Image`, `TextureStatus` không làm hỏng `match` nào.
  `TextureStatus` đi qua nhánh `_` của `UiApp` tới `Ui::on_platform_event`.
- Trên `wasm32`, `Context` không còn `Send`, `Sync`. macon-ui không đòi hai trait đó.

Chưa kiểm trên cửa sổ thật.
