# U-ENGBUMP: nâng engine rev lên `fe26f9d`

`macon-engine` rev `ba7ef8d45d7333370d1147d413e9c951c4a50f02` → `fe26f9dabd60f438a0e67c2ca42c7cf6f1278281` (đầu `main` của
engine ngày 2026-12-23, CI xanh, qua 80 commit). Đổi rev ở `Cargo.toml`; ở `Cargo.lock` đổi dòng `source` và phiên bản
của engine (`0.1.0-alpha.1` → `0.1.0-beta.1`, mốc đang chuẩn bị, chưa phát hành); `arboard` chuyển sang `windows-sys`
0.61.2 (trước 0.52.0), giống lock của engine. `deny.toml` giữ nguyên.

Lý do: giữ chuỗi phiên bản ghim bám engine (`macon-sdk` và `macon-gallery` nâng tiếp sau khi mục này vào `main`).

## Ảnh hưởng tới macon-ui

- Không đổi mã trong `src/`, test hay ví dụ. API công khai mới của engine chỉ cộng thêm: ba trường của `ResourceStats`
  (đã `#[non_exhaustive]`) và điểm vào Android `platform::android` (chỉ biên dịch cho Android, macon-ui chưa dùng).
  Hiệu ứng lớp và render target độ sâu còn ở trong engine, chưa công khai.
- Thay đổi mà app thấy được: xem `RELEASE_NOTES.md`.

Chưa kiểm trên cửa sổ thật.
