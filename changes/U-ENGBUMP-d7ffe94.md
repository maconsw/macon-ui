# U-ENGBUMP: nâng engine rev lên `d7ffe94`

`macon-engine` rev `0513b0e5810eb1ed7cf9b29b977c853417aee7ee` → `d7ffe94f632c5bff7d3e68bef5f47321f3d0d72a` (commit mới nhất trên
`main` của engine có CI xanh lúc chọn, ngày 2026-12-24, qua 30 commit). Đổi rev ở `Cargo.toml`; ở `Cargo.lock` chỉ đổi
dòng `source` của engine. `deny.toml` giữ nguyên.

Lý do: giữ chuỗi phiên bản ghim bám engine (`macon-sdk` và `macon-gallery` nâng tiếp sau khi mục này vào `main`).

## Ảnh hưởng tới macon-ui

- Không đổi mã trong `src/`, test hay ví dụ. Engine không thêm API công khai.
- Thay đổi mà app thấy được: nhịp thử lại của khung không vừa ngân sách giãn dần, và driver treo lúc thả GPU đã mất không còn
  làm đứng cửa sổ (xem `RELEASE_NOTES.md`).

Chưa kiểm trên cửa sổ thật.
