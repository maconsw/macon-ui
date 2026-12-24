# U-ENGBUMP: nâng engine rev lên `0513b0e`

`macon-engine` rev `ec27f477a5231829a3f86b92512b07242a967676` → `0513b0e5810eb1ed7cf9b29b977c853417aee7ee` (commit mới nhất trên
`main` của engine có CI xanh lúc chọn, ngày 2026-12-24, qua 53 commit). Đổi rev ở `Cargo.toml`; ở `Cargo.lock` chỉ đổi
dòng `source` của engine. `deny.toml` giữ nguyên.

Lý do: giữ chuỗi phiên bản ghim bám engine (`macon-sdk` và `macon-gallery` nâng tiếp sau khi mục này vào `main`).

## Ảnh hưởng tới macon-ui

- Không đổi mã trong `src/`, test hay ví dụ. Engine không thêm API công khai. Các pass hiệu ứng lớp còn ở trong engine.
- Thay đổi mà app thấy được: lần chạy headless nay tự phục hồi sau khi mất GPU (xem `RELEASE_NOTES.md`).

Chưa kiểm trên cửa sổ thật.
