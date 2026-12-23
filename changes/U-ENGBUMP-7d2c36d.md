# U-ENGBUMP: nâng engine rev lên `7d2c36d`

`macon-engine` rev `fa40e3ea838f219db739e9a581d959b941dc7a85` → `7d2c36daa26ce21a5b9596ffd1d11307841960ff` (đầu
`main` của engine, CI xanh; 40 commit). Đổi rev ở `Cargo.toml` và dòng `source` ở `Cargo.lock` (engine không đổi
phụ thuộc giữa hai rev). Không đổi API công khai của macon-ui, không đổi golden.

## Ảnh hưởng tới macon-ui

- Không chỗ nào phải sửa mã. `Error` là `#[non_exhaustive]` và macon-ui không `match` biến thể `Device`, nên
  `Error::DeviceLost` mới đi qua nguyên vẹn.
- `keyboard::may_produce_text` vẫn coi Alt không kèm Ctrl là phím có thể sinh chữ; engine nay không phát chữ cho nó
  ngoài macOS. Đoán thừa vô hại (ô văn bản hết hạn ở sự kiện kế tiếp), chỉ ghi thêm vào chú thích.
- Lần nhả không có lần nhấn (phím giữ từ cửa sổ khác): bảng đường phím không có mục nên đã bị bỏ sẵn.

Thay đổi hành vi mà app thấy được: `RELEASE_NOTES.md`, mục "Changed". Nguồn: diff `docs/RELEASE_NOTES.md` và
`docs/SDK.md` của engine giữa hai rev. Chưa kiểm trên cửa sổ thật.
