# U-DOCK: khung bảng ghép được

Chỉ **cộng thêm** API công khai (mọi mục `Experimental:`), không đổi chữ ký có sẵn. Hợp đồng đầy đủ cho app ở `//!` của
`widgets::dock`.

## D0: mô hình `DockTree`

`crates/macon-ui/src/dock_model.rs`; D1 mở công khai qua `widgets::dock`. Không dependency mới, không `unsafe`. Chỉ phụ
thuộc `id::Key`; xếp tầng 1 trong `tools/check_boundaries.py`.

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

Test đơn vị trong crate (không phải `tests/dock_model.rs` như mục 7 của kế hoạch, vì chúng đọc nút và nhóm, là `pub(crate)`):
`dock_model/tests.rs` (từng thao tác, lỗi, độ sâu, spec hỏng, spec sâu 200.000 tầng) và `dock_model/random_tests.rs`
(chuỗi ngẫu nhiên seed cố định so với mô hình đệ quy viết riêng: kết quả, lỗi, cấu trúc, tỉ lệ, tab chọn, id giữ nguyên và
không cấp lại).

## D1: widget `Dock` (vẽ, layout, kéo vạch, bàn phím)

### API (Experimental; đã quyết khi review #89, thay chủ dự án theo lời dặn ngày 2026-12-23)

| Nơi | Thêm |
|---|---|
| `widgets::dock` | `Dock` (`new`, `min_group`, `empty`), `DockTab` (`new`, `status`, `closable`), `DockParts` (đục), `dock_tabs_key`, `dock_panel_key` |
| `widgets::dock`, từ D0 | `DockTree` (`new`, `insert`, `apply`, `group_of`, `to_spec`, `from_spec`), `DockAction`, `DockTarget`, `DockSide`, `SplitAxis` (của `widgets::split`, re-export), `DockSpec`, `DockError` (`Display`, `Error`), `GroupId`, `SplitId` |
| `components::Element` | `dock` |
| `components::ElementKind` | biến thể `Dock` (tag `dock`) |

`DockAction`, `DockTarget` và `DockError` là `#[non_exhaustive]`. `DockSpec::Split::axis` là `SplitAxis`: định nghĩa ở
`layout_types` (module lá), đường dẫn công khai `widgets::split::SplitAxis` giữ nguyên.

### Khác với kế hoạch

- `Dock::new` nhận **hai** closure, `tab` và `content`, thay cho một closure trả `DockPanel { title, .., content }`: kế hoạch đòi
  nội dung chỉ được dựng cho bảng đang chọn trong khi tiêu đề cần cho mọi bảng, một closure không làm được cả hai.
- Dock nhỏ hơn tổng `min`: hai ô của một chia lấy phần theo tỉ lệ **cỡ nhỏ nhất** của chúng, không theo tỉ lệ đã lưu. Như vậy
  vạch không nhảy khi cửa sổ đi qua ngưỡng vừa đủ chỗ.
- `min_group` của một ô chia là tổng các nhóm bên trong nó (cộng vạch).
- Vạch là `ElementKind::Splitter` có sẵn, không có loại mới.

### Quyết định

1. Mọi con của node `dock` là con trực tiếp, theo thứ tự cây (ô đầu, vạch, ô sau). Nội dung bảng nhận khoá
   `macon.dock.panel.<khoá>`, **thay** khoá mà phần tử của app đã có.
2. Kéo vạch dùng lại máy trạng thái của `dispatch::split`. Cỡ tạm của dock là **tỉ lệ** (một số), nằm ở state của chính vạch.
   Khung lúc kéo và khung sau khi app trả tỉ lệ về là cùng một phép tính, nên không có gì xê dịch lúc nhả.
3. Chỗ vạch làm tròn vào lưới 1/64 dp (`DockFrame::first`), để mép chung của hai ô là đúng một số `f32` ở scale 125/150 %.
4. Vạch ở mép hay không còn chỗ thì không phát: tỉ lệ app giữ không bị ghi đè vì cửa sổ nhỏ.

### Test

`tests/dock.rs` (cấu trúc, layout, input, vẽ), test đơn vị của `layouts/dock.rs`, hàng `kind.dock.*` ở bảng của
`invalidation.rs`. Golden mới: `tests/golden/dock/{three_groups_light,three_groups_dark,scale_1_25,dragging_light,empty_light}.txt`.
Test "chuyển nhóm giữ state" kiểm focus, vị trí con trỏ chữ và độ lệch cuộn; chưa kiểm đời canvas. Kế hoạch nhắc "hoàn tác của ô
nhập", nhưng macon-ui chưa có hoàn tác (xem U-MULTILINE-EDITOR).

## Còn phải làm và nghiệm thu

- **D2 (kéo tab) chưa làm.** Nó cần trạng thái "đang kéo" trong `TabPresses`, năm vùng thả và lớp xem trước trong `paint`.
- Chưa đo hiệu năng (mục 6 của kế hoạch: 16 nhóm × 10 tab, so với `Row`/`Column`, ngưỡng p50 ≤ +10 %).
- Bảng ở tab không được chọn mất state của widget (kế hoạch Q4). Bảng bị đóng khi đang giữ focus thì focus về rỗng.
- Hình con trỏ đổi cỡ: chờ engine, như `SplitPane`.
- `DockSpec` đệ quy (`Box`): `clone`, `==`, `Debug`, `drop` sinh tự động đệ quy theo độ sâu; chỉ `from_spec` chịu được
  spec sâu tuỳ ý. Nay đã công khai mà chưa viết tay các phần này; cây hợp lệ sâu tối đa 32 tầng nên `to_spec` không chạm tới.
- Chưa chạy ví dụ `dock` trên cửa sổ thật. Bộ test chỉ chạy trên home1 (Linux); CI (các OS khác) chưa chạy.
