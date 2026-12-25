# CLAUDE.md

Hướng dẫn cho người và công cụ làm việc trong repo `macon-ui`.

## Ngôn ngữ

- Tiếng Anh: rustdoc (`///`, `//!`) của mục CÔNG KHAI, gồm `//!` của module công khai, và chuỗi `Display` của lỗi công khai.
- Tiếng Việt: comment thường (`//`) và rustdoc của mục không công khai (gồm module riêng tư, trừ mục được `pub use` ra ngoài).

## CODEMAP

- `docs/CODEMAP.md` (bản đọc cho người) và `docs/CODEMAP.json` (bản máy đọc, schema mô tả ở đầu `CODEMAP.md`) là bản đồ của crate `macon-ui`: module cấp cao, mục `pub`, đoạn đầu `//!` của từng tệp, số `#[test]` theo tệp và module, phương thức trong `impl` (tệp:dòng), nhãn `production`/`test-only`/`experimental`, widget (`widgets::*`), seam (trait như `UiHost` và nơi cài đặt), ví dụ, test tích hợp ghép theo tên hoặc import. Số liệu và giới hạn đã biết in ở đầu `CODEMAP.md`: đọc trước khi dựa vào bản đồ.
- Hai tệp do `tools/generate_codemap.py` sinh cùng lúc: KHÔNG sửa tay. Đổi module, widget, mục `pub`, phương thức trong `impl`, trait, `//!`, test hay ví dụ thì chạy `python tools/generate_codemap.py` rồi `python tools/generate_codemap.py --check`, và commit cả hai tệp. `--check` thoát 1 khi lệch và nêu module/widget lệch. `--check` xác nhận nội dung trên đĩa; dùng checkout sạch khi cần xác nhận hai tệp trong commit. Chạy một lượt ghi tại một thời điểm: hai lượt đồng thời có thể để cặp lệch.
- Dòng mô tả crate là đoạn đầu của `//!` ở `lib.rs`; "trách nhiệm" của module hay widget là đoạn đầu `//!` của tệp gốc. Thiếu thì bản đồ ghi "(chưa có tài liệu module)", không tự suy ra.
- `tools/rust_scan.py`, `tools/test_rust_scan.py`, `tools/test_use_model.py` chép nguyên văn từ `macon-engine`; `tools/generate_codemap.py` và `tools/test_generate_codemap.py` chép rồi điều chỉnh cho macon-ui. Dòng đầu mỗi tệp ghi SHA nguồn. Đồng bộ thủ công: đổi ở một bên phải đưa sang bên kia.
- `tools/check_boundaries.py` dùng cùng đồ thị module (`rust_scan.py`, chế độ bảo thủ) và thất bại khi có vòng giữa module cấp cao hoặc khi một cạnh không đi xuống tầng thấp hơn hẳn. Bảng tầng có một nguồn: `MODULE_LAYERS` trong tệp đó; module mới phải được xếp tầng. Không có danh sách ngoại lệ. Phần kiểm vòng chép từ `macon-engine`, đồng bộ thủ công. Phụ thuộc chỉ qua lời gọi phương thức `x.f()` thì bộ quét không thấy.
- Chuyển mã mà phải giữ API công khai: `python tools/api_surface.py <CODEMAP.json cũ> docs/CODEMAP.json` so tên (cục bộ; tệp của commit cũ chưa có khoá `crate_api` thì sinh lại từ cây của commit đó, xem đầu công cụ); `tools/rustdoc_surface.py target/doc/macon_ui` in API kèm chữ ký sau `cargo doc --no-deps`, lưu lại và `diff` hai bản.
- Test của công cụ: `python -m unittest discover -s tools -p "test_*.py"` (CI đã chạy lệnh này). Bộ test không so `docs/CODEMAP.*` đã commit với mã; CI chưa chạy `--check`.
