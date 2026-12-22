# U-ENGBUMP: nâng engine rev lên `fa40e3e`

`macon-engine` rev `53c18f1268d98d86ad18f15967f5848abb349cb0` → `fa40e3ea838f219db739e9a581d959b941dc7a85` (đầu nhánh
`integrate/reviewed-batch` của engine), để có `WindowFrame`, `WindowCommand` và `PlatformEvent::MaximizedChanged` cho
thanh tiêu đề tự vẽ. Chỉ đổi rev ở `Cargo.toml` và dòng `source` ở `Cargo.lock` (engine không đổi phụ thuộc giữa hai
rev). Rev này phải là tổ tiên của `main` engine trước khi nhánh UI được merge.

## Ảnh hưởng tới macon-ui

- `MaximizedChanged`: `UiApp` chuyển tới `Ui::on_platform_event` qua nhánh `_` có sẵn; test ở `tests/custom_header.rs`.
- `ClipShape` không còn `Copy`: không chỗ nào trong crate chép cả hình, không phải sửa.
- `Error::Device`: không đổi ở đợt này.

Thay đổi hành vi mà app thấy được: `RELEASE_NOTES.md`, mục "Changed". Nguồn: diff `docs/RELEASE_NOTES.md` và
`docs/SDK.md` của engine giữa hai rev.
