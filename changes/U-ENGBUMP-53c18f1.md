# U-ENGBUMP: nâng engine rev lên `53c18f1`

`macon-engine` rev `867aa8c17e6f864aad395b83bbdae6c62b208fe1` → `53c18f1268d98d86ad18f15967f5848abb349cb0`, để nhãn
`wrap` rộng đúng bằng chữ không rớt từ cuối ở scale lẻ (engine#234, macon-ui#68). Chỉ đổi rev ở `Cargo.toml` và dòng
`source` ở `Cargo.lock` (engine không đổi phụ thuộc). Không đổi API công khai của macon-ui, không cập nhật golden.

Test: `offscreen_wrap_label_that_hugs_its_text_stays_on_one_line` (`tests/engine_contract.rs`) rớt 33 ca ở rev cũ và
qua ở rev mới (lavapipe, font DejaVu).

## Thay đổi hành vi nhìn thấy được (từ engine)

Nguồn: diff `docs/RELEASE_NOTES.md` và `docs/SDK.md` của engine giữa hai rev. Ngoài mục đầu, macon-ui không có test
riêng cho các mục này.

- Giới hạn xuống dòng `max_width` được nới 1/16384 ở mọi scale; chữ RTL có `max_width` dịch phải chừng đó. Giá trị
  trên 1.000.000 dp coi như không giới hạn.
- U+001C..U+001E, U+0085, U+2029 nay ngắt dòng cả với chữ không span; `\n\r` là hai ngắt; chữ có span kết thúc bằng
  xuống dòng cao thêm một dòng.
- Cửa sổ: phím đang giữ lúc nhận focus không còn tới app dưới dạng phím nhấn; app gọi `Context::exit` thì không nhận
  thêm sự kiện; bốn sửa đổi khi GPU lỗi (không tự xin khung mãi, tự báo mất thiết bị một lần, lỗi timer GPU không bỏ
  khung, không `device.poll` để lấy mẫu).
