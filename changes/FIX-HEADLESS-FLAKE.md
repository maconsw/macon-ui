# FIX-HEADLESS-FLAKE: test `tests/app_headless.rs` chập chờn trên Windows CI

- Không đổi engine hay API: hạn `HeadlessConfig::duration` của engine (rev `ca8b31a`, cả rev cũ `1f6d193`) tính từ TRƯỚC khi nạp font hệ thống nên nạp font chậm quá 20 s (Windows CI) làm vòng lặp bắt đầu khi đã quá hạn (chỉ `Resized` được phát, `wake` sau đó trả `EventLoop("closed")` đúng hợp đồng); test bỏ `duration`, chỉ thoát qua `Woken` do luồng tạo trong callback của app gửi, kèm canh gác treo 300 s chỉ để báo lỗi.
