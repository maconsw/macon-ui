# U-ENGBUMP: nâng engine rev lên `fe7ee82`

`macon-engine` rev `95481b9b907fcef935f62d4dce65149d1da1c1ff` → `fe7ee82e5aabbc0e296fcc12cbb67a03801da4b2` (`main` của engine,
CI xanh, ngày 2026-12-25). Đổi rev ở `Cargo.toml`; ở `Cargo.lock` chỉ đổi dòng `source` của engine. `deny.toml` giữ nguyên.

Lý do: giữ chuỗi phiên bản ghim bám engine.

## Ảnh hưởng tới macon-ui

- Không đổi mã trong `src/`, test hay ví dụ. API công khai mới của engine chỉ cộng thêm: `text::TextAlign`,
  `TextStyle::{align, with_align}` (experimental). Mặc định `Start` giữ cách dàn cũ.
- `testing::audit_text_contrast` ước lượng hộp chữ từ gốc và `testing::dump_display_list` không in `align`: cả hai chưa
  biết canh lề. Widget của macon-ui không đặt `align`; chỉ chữ do app tự vẽ bị ảnh hưởng. Việc dạy hai công cụ này là
  việc riêng.
- Thay đổi mà app thấy được: xem `RELEASE_NOTES.md`.

Chưa kiểm trên cửa sổ thật.
