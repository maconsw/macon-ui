# U-ENGBUMP: nâng engine rev lên `e64c296` (tag `v0.1.0-beta.1`)

`macon-engine` rev `fe7ee82e5aabbc0e296fcc12cbb67a03801da4b2` → `e64c296a990fe1ea676c1ab3bd6dc151424f21d7`, đúng commit của
tag `v0.1.0-beta.1` (không phải `main`). Đổi rev ở `Cargo.toml`; ở `Cargo.lock` chỉ đổi dòng `source` của engine: giữa hai
rev, engine không đổi `Cargo.toml` hay `Cargo.lock`. `deny.toml` giữ nguyên.

Lý do: bước 13 của `docs/RELEASE_ALPHA_BETA.md` bên engine.

## Ảnh hưởng tới macon-ui

- Không đổi mã trong `src/`, test, golden hay ví dụ.
- `WindowConfig` có thêm một trường nội bộ (vẽ một phần cho cửa sổ, tắt). Kiểu này đã `#[non_exhaustive]` từ trước và
  macon-ui chỉ dựng nó bằng `new`, nên không phải sửa. Cửa sổ vẫn vẽ lại toàn bộ ở mỗi khung.
- Chữ: glyph ghép lồng nhau quá nhiều tầng và glyph của bảng VARC để trống, được đếm ở `Diagnostics::glyphs_unsupported`.
- Ngân sách GPU: texture viewport rảnh được thả trước khi bỏ nội dung, ở mọi mức MSAA.
- Web: vị trí của sự kiện cuộn lấy từ chính sự kiện của trình duyệt.
- Thay đổi mà app thấy được: xem `RELEASE_NOTES.md`.

Chưa kiểm trên cửa sổ thật.
