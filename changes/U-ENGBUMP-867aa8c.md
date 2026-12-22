# U-ENGBUMP: nâng engine rev lên `867aa8c`

`macon-engine` rev `25188870f689910163b5bf024448ed8a1afc0610` → `867aa8c17e6f864aad395b83bbdae6c62b208fe1`
(`origin/main` của engine lúc nâng). Chỉ đổi một dòng ở `Cargo.toml` và dòng `source` ở `Cargo.lock`. Không sửa mã,
không đổi API công khai của macon-ui, không cập nhật golden.

`cargo update -p macon-engine` còn đổi một cạnh ngoài engine (`arboard` → `windows-sys` từ `0.52.0` sang `0.61.2`), giống
lần nâng ở `U-ENGBUMP.md`. Cạnh đó được giữ như cũ; gate chạy với `--locked`.

## Thay đổi hành vi nhìn thấy được (từ engine)

Nguồn: diff `docs/RELEASE_NOTES.md`, `docs/SDK.md` và shader của engine giữa hai rev. macon-ui không có test riêng cho
các mục này.

- Hình chữ nhật tô đặc: độ phủ tính từ tâm pixel, không nội suy từ đỉnh (engine #131). Byte ảnh ở mép hoặc góc bo có thể
  khác bản trước, rõ nhất trên D3D (WARP).
- Cửa sổ, lỗi GPU lúc khởi tạo (engine PR #217): `platform::run`, và do đó `macon_ui::app::run`, trả `Error::Budget` hoặc
  `Error::Device` thay vì chỉ in ra stderr rồi chạy tiếp với bộ vẽ hỏng.
- Cửa sổ, bề mặt chưa cấu hình được (vd. rộng hơn 8192 px vật lý): không còn panic trong wgpu; mỗi khung báo
  `GpuError` hoặc `ResourceExhausted`.
- Cửa sổ, khung vừa hết bộ nhớ GPU vừa lỗi validation (engine PR #218): báo `FrameOutcome::ResourceExhausted`, trước đây
  là `GpuError`. App xử lý hết bộ nhớ ở nhánh `GpuError` phải chuyển nhánh.
- Cửa sổ, sau khung lỗi: bộ vẽ bỏ texture viewport và atlas glyph rồi tạo lại ở khung sau.
- `OffscreenRenderer::render`: mất device hoặc lỗi GPU giữa lần vẽ trả `Error` thay vì panic hoặc trả ảnh (engine #128,
  #202). Sau khi mất device, mọi lần gọi trả `Error::Device`.
