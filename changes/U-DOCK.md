# U-DOCK: khung bảng ghép được

## D0: mô hình `DockTree` (viết trước, merge sau)

`crates/macon-ui/src/dock_model.rs`, `pub(crate)`: **không đổi API công khai**, chưa có nơi dùng ngoài test
(`#![cfg_attr(not(test), allow(dead_code))]`, bỏ khi D1 nối widget). Không dependency mới, không `unsafe`. Chỉ phụ thuộc
`id::Key`; xếp tầng 1 trong `tools/check_boundaries.py`.

Cây lưu phẳng (hai bảng nhóm và chia, trỏ nhau bằng id). Mọi phép duyệt là vòng lặp. `insert` và `Move` sửa trên bản sao
rồi mới gán, nên lỗi (kể cả quá 32 tầng) không đổi cây; giá là một lần sao chép mọi khoá cho mỗi thao tác đó.

### Quy ước mà kế hoạch chưa nói

- `Group { index }` là vị trí của bảng trong nhóm **sau** thao tác.
- Bảng được thêm hay chuyển thì được chọn ở nhóm đích. Chuyển về đúng chỗ cũ trả `false` và không đổi lựa chọn.
- "Đúng chỗ cũ" của `Beside`/`Edge`: bảng đang một mình trong nhóm và đã ở đúng phía đó. Trả `false`, giữ tỉ lệ cũ (không
  đặt lại về 0,5 hay 0,25).
- `Resize` kẹp số hữu hạn vào `[0.05, 0.95]`, `NaN` và vô cực trả `Err`; `from_spec` thì trả `Err` cho tỉ lệ ngoài khoảng.
- Độ sâu đếm số nút từ gốc tới lá: cây một nhóm là 1 tầng.
- `Edge` trên cây rỗng tạo nhóm đầu tiên; `Group` và `Beside` trên cây rỗng trả `UnknownGroup`.
- Nhóm mới luôn nhận id mới, kể cả khi một bảng đang một mình được chuyển chỗ.

### Test

Test đơn vị trong crate (không phải `tests/dock_model.rs` như mục 7 của kế hoạch, vì API là `pub(crate)`):
`dock_model/tests.rs` (từng thao tác, lỗi, độ sâu, spec hỏng, spec sâu 200.000 tầng) và `dock_model/random_tests.rs`
(chuỗi ngẫu nhiên seed cố định so với mô hình đệ quy viết riêng: kết quả, lỗi, cấu trúc, tỉ lệ, tab chọn, id giữ nguyên và
không cấp lại).

### Còn phải làm và nghiệm thu

- D1 trở đi chưa làm. Chưa đo hiệu năng.
- `DockSpec` đệ quy (`Box`): `clone`, `==`, `Debug`, `drop` sinh tự động đệ quy theo độ sâu; chỉ `from_spec` chịu được
  spec sâu tuỳ ý. Khi mở công khai cần quyết có viết tay các phần này không.
- Kế hoạch `U-SPLIT` đặt `SplitAxis { Row, Column }` và đưa cỡ dp của mọi ô; `DockAxis { Horizontal, Vertical }` và
  `Resize { ratio }` ở đây theo `U-DOCK`. D1 phải ánh xạ (`Horizontal` = `Row`), hoặc đổi tên trước khi công khai.
- Bộ test chỉ chạy trên home1 (Linux); CI (các OS khác) chưa chạy.
