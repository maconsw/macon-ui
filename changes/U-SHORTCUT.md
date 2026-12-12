# U-SHORTCUT: phím tắt

Thay đổi API công khai: **chỉ cộng thêm** (module mới `macon_ui::shortcuts`).

- `KeyChord` (trường riêng tư; chỉ dựng bằng `parse`) với `key`, `ctrl`, `shift`, `alt`, `logo`, `parse`, `matches`, `label`.
- `ChordKey { Named(NamedKey), Char(String) }` (`#[non_exhaustive]`; `Hash` cài tay vì `NamedKey` của engine chưa có `Hash`).
- `ChordParseError { Empty, UnknownKey, EmptySegment, DuplicateModifier, Duplicate }` (`#[non_exhaustive]`, cài `Display` và `Error`).
- `Shortcuts<Msg>` với `new`, `bind`, `iter`, `len`, `is_empty`, `Default` (không đòi `Msg: Default` hay `Clone`) và `lookup` (đòi `Msg: Clone`).

Chưa kiểm: `Ctrl+Shift+<số>` có thể được winit báo thành ký tự đã đổi theo Shift (ví dụ `"!"`), khi đó chord không khớp.

Hiện chỉ đọc được `F1`..`F12`; `F13`..`F24` sẽ thêm ở thay đổi riêng khi nâng phiên bản engine.

So khớp ký tự dùng `to_lowercase` của thư viện chuẩn ở cả hai phía, không phải case-folding đầy đủ của Unicode (std không có, và không thêm phụ thuộc). Hệ quả: `Ctrl+Σ` và `Ctrl+σ` là cùng một chord và khớp cả `"Σ"` lẫn `"σ"`, nhưng `Ctrl+ς` (sigma cuối từ) là chord riêng, chỉ khớp `"ς"`; tương tự `ı`, `ſ`, `µ` không khớp `i`, `s`, `μ`.
