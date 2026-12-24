# U-ENGBUMP: nâng engine rev lên `ec27f47`

`macon-engine` rev `fe26f9dabd60f438a0e67c2ca42c7cf6f1278281` → `ec27f477a5231829a3f86b92512b07242a967676` (đầu `main` của
engine ngày 2026-12-24, qua 149 commit). Đổi rev ở `Cargo.toml`; ở `Cargo.lock` chỉ đổi dòng `source` của engine (phiên bản
và phụ thuộc của engine không đổi). `deny.toml` giữ nguyên.

Lý do: giữ chuỗi phiên bản ghim bám engine (`macon-sdk` và `macon-gallery` nâng tiếp sau khi mục này vào `main`).

## Ảnh hưởng tới macon-ui

- Không đổi mã trong `src/`, test hay ví dụ. API công khai mới của engine chỉ cộng thêm:
  `headless::InputScript::with_gpu_loss` (Experimental). Backdrop, khúc xạ và cảnh 3D còn ở trong engine, chưa công khai.
- Thay đổi mà app thấy được: xem `RELEASE_NOTES.md`.

Chưa kiểm trên cửa sổ thật.
