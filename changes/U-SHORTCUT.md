# U-SHORTCUT: phím tắt

Thay đổi API công khai: **chỉ cộng thêm** (module mới `macon_ui::shortcuts`).

- `KeyChord { key, ctrl, shift, alt, logo }` với `parse`, `matches`, `label`.
- `ChordKey { Named(NamedKey), Char(String) }` (`#[non_exhaustive]`; `Hash` cài tay vì `NamedKey` của engine chưa có `Hash`).
- `ChordParseError { Empty, UnknownKey, Duplicate }` (`#[non_exhaustive]`, cài `Display` và `Error`).
- `Shortcuts<Msg>` với `new`, `bind`, `lookup`, `iter`, cùng `len`, `is_empty`, `Default` (không đòi `Msg: Default`).

Chưa kiểm: `Ctrl+Shift+<số>` có thể được winit báo thành ký tự đã đổi theo Shift (ví dụ `"!"`), khi đó chord không khớp.
