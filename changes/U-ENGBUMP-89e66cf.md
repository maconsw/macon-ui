# U-ENGBUMP: nâng engine rev lên `89e66cf`

`macon-engine` rev `d7ffe94f632c5bff7d3e68bef5f47321f3d0d72a` → `89e66cf16485ef0db2d5cb61a1557bc99f7b8e02` (`main` của engine, CI xanh lúc chọn,
ngày 2026-12-24, qua 61 commit). Đổi rev ở `Cargo.toml`; ở `Cargo.lock` chỉ đổi dòng `source` của engine. `deny.toml` giữ nguyên.

Lý do: giữ chuỗi phiên bản ghim bám engine.

## Ảnh hưởng tới macon-ui

- Không đổi mã trong `src/`, test hay ví dụ. Engine chỉ thêm `InputScript::with_texture_failure` (experimental).
- Thay đổi mà app thấy được: chạm và bút trên Windows thành sự kiện con trỏ, canh phải dòng RTL ngắn, hình mảnh hơn 1 px vẽ
  nhạt hơn, giãn nhịp thử lại khi bề mặt cửa sổ hỏng (xem `RELEASE_NOTES.md`).

**Lỗi đã biết (#136):** trên Windows, lần chạm bị huỷ (mất focus, Alt+Space, `show_menu`) tới dưới dạng `PointerLeft` rồi nhả nút;
macon-ui vẫn giữ capture nên có thể thành một lần bấm hoặc thả tab. Suy từ mã, chưa tái hiện.

Chưa kiểm trên cửa sổ thật.
