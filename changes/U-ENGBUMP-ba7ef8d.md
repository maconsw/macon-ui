# U-ENGBUMP: nâng engine rev lên `ba7ef8d`

`macon-engine` rev `1badfca7f4366d9372bc446cb5e4bfa21b766f86` → `ba7ef8d45d7333370d1147d413e9c951c4a50f02` (đầu `main` của
engine ngày 2026-12-23, qua 81 commit). Đổi rev ở `Cargo.toml` và dòng `source` ở `Cargo.lock`. Engine chỉ thêm `gltf` làm
dev-dependency (không vào đồ thị của macon-ui), nên `deny.toml` ở đây giữ nguyên.

Lý do: con trỏ đổi cỡ cột/hàng (macon-engine #317), cần cho issue #93.

## Ảnh hưởng tới macon-ui

- `ClipShape::RoundedRect` mới: audit tương phản (`styles.rs`) trước đây giữ nguyên clip khi gặp hình lạ, nên rect trong clip
  bo góc bị coi là phủ ra ngoài. Nay thu về hình chữ nhật bao (test `audit_narrows_a_rounded_clip_to_its_bounds`). Phần bị
  cắt ở bốn góc vẫn coi là có tô. `testing::dump` in hình này qua nhánh `other(..)`.
- `TextStyle`, `Span`, `GlyphReport`, `TextStats` thành `#[non_exhaustive]`: macon-ui không còn literal nào (đã đổi ở PR #97).
- Thay đổi mà app thấy được: xem `RELEASE_NOTES.md`.

Chưa kiểm trên cửa sổ thật.
