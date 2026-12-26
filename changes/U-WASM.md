# U-WASM: thư viện dựng được cho `wasm32` (#162)

Trên `wasm32`, `engine::time::Instant` là `web_time::Instant`, không phải `std::time::Instant`; `testing::FakeHost` trộn hai
kiểu nên `cargo check --target wasm32-unknown-unknown` báo 3 lỗi kiểu ở `testing/host.rs`. `app/timer_model.rs` chỉ có trong test nên `cargo check` thư viện không
thấy; nó cũng trộn hai kiểu và sẽ lỗi khi dựng test cho `wasm32`.

- `testing/host.rs`, `testing/harness.rs`, `app/timer_model.rs` và một hàm phụ test trong `widgets/text_input.rs` dùng
  `engine::time::Instant`. Cùng cách sửa với phần mã của PR nháp #77.
- Native: hai kiểu là một, API công khai và hành vi không đổi.
- CI (job `check`, Linux) thêm `cargo check -p macon-ui --target wasm32-unknown-unknown --locked`.

Chưa làm: test và ví dụ chưa dựng cho `wasm32`; chưa chạy trong trình duyệt. Bước CI chỉ kiểm kiểu nên không bắt được
`std::time::Instant::now()` mới thêm mà không trộn kiểu.
