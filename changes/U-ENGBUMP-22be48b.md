# U-ENGBUMP: nâng engine rev lên `22be48b`

`macon-engine` rev `89e66cf16485ef0db2d5cb61a1557bc99f7b8e02` → `22be48ba5928c17d74102eece00a1a1611d1ade3` (`main` của engine, CI xanh lúc chọn,
ngày 2026-12-25, qua 105 commit). Đổi rev ở `Cargo.toml`; ở `Cargo.lock` chỉ đổi dòng `source` của engine. `deny.toml` giữ nguyên.

Lý do: giữ chuỗi phiên bản ghim bám engine.

## Ảnh hưởng tới macon-ui

- Không đổi mã trong `src/`, test hay ví dụ. Engine thêm `geometry::EdgeInsets`, `Context::safe_area_insets` và
  `PlatformEvent::SafeAreaChanged` (experimental); macon-ui chưa dùng chúng để lùi bố cục.
- Thay đổi mà app thấy được: chuột rời cửa sổ không còn huỷ lần chạm đang giữ (Windows), Android và iOS nạp font hệ thống,
  vùng an toàn trên di động (xem `RELEASE_NOTES.md`).

Chưa kiểm trên cửa sổ thật.
