//! Các widget cụ thể và "điểm nối" để thêm widget mới ít xung đột nhất khi nhiều WP chạy song song.
//!
//! # Quy tắc điểm nối
//! Mỗi widget mới nằm trong **một tệp riêng** `src/widgets/<tên>.rs`, gồm: struct mô tả (builder), khối
//! `impl<Msg> Element<Msg> { pub fn <tên>(..) }` (inherent impl đặt được ở module khác trong cùng crate)
//! cùng các hàm `measure`, `paint`, `event` của widget đó.
//!
//! Ngoài tệp đó, mỗi WP widget chỉ sửa **đúng 6 chỗ**, mỗi chỗ là thêm ở cuối:
//! 1. một biến thể ở cuối [`ElementKind`](crate::components::ElementKind);
//! 2. một nhánh trong `ElementKind::tag()` (`components.rs`);
//! 3. một nhánh trong hàm `intrinsic_size` (`layouts.rs`);
//! 4. một nhánh trong `match` đặt clip của hàm `layout` (`layouts.rs`);
//! 5. một nhánh trong `match` của `paint.rs`;
//! 6. một nhánh trong `match` của `dispatch.rs`.
//!
//! Chỗ 5 chỉ áp dụng khi `paint.rs` đã có `match` trên `ElementKind` (hiện chưa: `paint` còn giữ chỗ, U4
//! thêm). Chỗ 6 là hàm `behavior_of` của `dispatch.rs` (U6): nhánh trả `Behavior` của widget (nút: phát
//! thông điệp khi nhấp hoặc Enter/Space); widget cần phím hoặc con trỏ riêng thêm biến thể `Behavior` và
//! nhánh ở `handles_key`/`key_action`. Cộng thêm một dòng `pub mod <tên>;` ở
//! cuối tệp này. Các `match` ở trên cố ý **không có nhánh `_`** để thiếu nhánh là lỗi biên dịch.
//!
//! Ghi chú thay đổi API vào `changes/<WP>.md` (mỗi WP một tệp), mọi mục `pub` có `///` bắt đầu bằng
//! `Experimental:`, không thêm dependency, không `unsafe`.
//!
//! Hiện chưa có widget nào ở đây: `Label`, `Button`, `Panel`... là các biến thể sẵn có của
//! `ElementKind` (U4 chuyển phần vẽ của chúng vào `panel.rs`, `label.rs`, `button.rs`).
