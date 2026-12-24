# U-TOUCH-CANCEL: lần chạm bị huỷ không thành cú bấm (ui#136)

Engine báo lần chạm bị hệ thống huỷ (Windows: mất focus, Alt+Space, `show_menu`) bằng `PointerLeft` **rồi** nhả nút chính, không có
`PointerMoved` ở giữa. macon-ui giữ capture qua `PointerLeft` nên lần nhả đó thành cú bấm hoặc thả tab.

## Hợp đồng

Con trỏ ở **ngoài** từ `PointerLeft` tới `PointerMoved` hoặc lần nhấn nút chính kế tiếp. Nhả nút chính lúc ở ngoài là huỷ:

| Đang giữ | Kết quả |
|---|---|
| nút, checkbox, switch, radio, hàng danh sách, mục menu/select, nền của popup | không phát gì |
| thanh tab (thân, ×, nút cuộn), tab đang kéo trong `dock` | không chọn, đóng, cuộn hay thả; hình xem trước biến mất |
| slider, vạch chia | giữ giá trị đã phát, thôi kéo; cỡ chưa phát của vạch (không `live`) bị bỏ, như khi mất focus cửa sổ |
| thanh cuộn, vùng chọn chữ | giữ nguyên chỗ đang có, thôi kéo |
| canvas có bộ nhận | `PointerLeft`, rồi `CaptureLost` **thay cho** lần nhả |

- Vị trí nhả không được áp: con trỏ vẫn ở ngoài, không hover. Chuỗi nhấp bị cắt, nên lần chạm kế đếm từ 1.
- `PointerLeft` vẫn không huỷ capture. Chuột kéo ra ngoài mà còn `PointerMoved`, hay đã quay lại, chạy như cũ.
- Nút giữa và nút phụ không đổi: engine chỉ huỷ nút chính.

## Mã

Một chỗ trong `dispatch`: cờ `InputState::outside`, nhánh nhả của `pointer_button` gọi `cancel_release`. Phần bỏ thao tác (`cancel_hold`)
dùng chung với mất focus cửa sổ. API mới: `PointerCapture::released_outside`.

## Test

`tests/cancelled_touch.rs`, và ca mới trong `tests/{tabs,dock_drag,scroll,text_input}.rs`; mỗi ca huỷ có đối chứng bằng chuột.
Ba chỗ khẳng định hành vi cũ đã đổi theo hợp đồng mới: hàng P10 của bảng trong `tests/tabs.rs`, mô hình `widgets/tabs/model_tests.rs`,
mô hình `tests/canvas_model.rs`.

## Giới hạn

- Chỉ sự kiện giả lập; chưa thử màn hình cảm ứng thật. Cần thử: chuột đậu trong cửa sổ rồi chạm bằng ngón đứng yên; nếu Windows báo
  chuột rời cửa sổ giữa lúc chạm và nhấc thì cú chạm bị mất, và chỗ sửa là engine.
- Nền tảng nào báo `PointerLeft` rồi nhả chuột ở ngoài mà không có `PointerMoved` ở giữa thì lần kéo đó cũng bị huỷ.
