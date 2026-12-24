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

## D2: kéo thả tab (ui#96)

Không có mục công khai mới: dock phát `DockAction::Move`, lệnh đã có từ D0. **App đang nhận `DockAction` sẽ nhận thêm `Move` từ
người dùng**; app nào chỉ xử lý một phần các lệnh thì kiểm lại nhánh còn lại.

1. Lần kéo nối tiếp lần nhấn sẵn có của thanh tab (`TabPresses`), nên mọi lý do huỷ lần nhấn cũng huỷ lần kéo. Dưới 6 dp vẫn là cú nhấp.
2. Vùng thả và thứ tự ưu tiên ở bảng đầu `dispatch/dock.rs`. Mép ngoài phía trên chỉ dày 6 dp vì thanh tab nằm ở đó.
3. Hình xem trước là `WidgetState::drop_preview` của node `dock`: chỉ bit `PAINT`, vẽ sau mọi hậu duệ của dock, không gọi `view`.
4. Esc khi đang kéo được xét **trước** `Ui::on_key`, ngoại lệ duy nhất của quy tắc "app thấy phím trước". Các lần lặp của phím đó cũng bị
   nuốt tới khi nhả (`Keyboard::mute`).
5. Bàn phím: Ctrl+Shift+←/→ và Alt+Shift+mũi tên trên thanh tab đang focus. Đã duyệt theo ủy quyền ngày 2026-12-24; app chặn được ở `on_key`.
   Ctrl+Alt+Shift+mũi tên (ui#120): `Edge` ở phía đó. Trước đây không widget nào dùng hợp này; phím thoát focus (Ctrl+Shift+F6 hoặc của app) vẫn
   được xét trước. Bảng duy nhất của dock thì không phát gì.
6. Tự cuộn (ui#120): giữ tab trong 24 dp ở một đầu dải tab (hay trên nút cuộn cạnh đó) của thanh đang tràn thì dải cuộn 8 dp mỗi 16 ms
   (khoảng 500 dp/s), cả khi con trỏ đứng yên. Một hẹn giờ nội bộ, chỉ `dispatch::dock::follow` (cuối mỗi sự kiện) hẹn và huỷ theo một
   điều kiện, nên tới mép, rời vùng, con trỏ rời cửa sổ, bỏ lần kéo hay mất thanh đều hết hẹn và hết vẽ. Mỗi bước chỉ layout và vẽ lại,
   không gọi `view`. Dải 6 dp của mép trên dock vẫn là `Edge`, không cuộn.
7. Hình xem trước cũng do `follow` đặt, từ độ lệch cuộn hiện hành và layout mới: con lăn, tự cuộn, app dựng lại hay đổi cỡ cửa sổ khi con trỏ
   đứng yên đều đổi hình. Con trỏ rời cửa sổ thì hình mất, quay vào thì hiện lại.
8. Tab đang được kéo mà cuộn khuất khỏi thanh của chính nó thì lần kéo còn. Trước đây khung kế huỷ nó, kể cả khi cuộn bằng con lăn. Lần nhấn
   chưa quá ngưỡng, và thanh tab ngoài dock, giữ quy tắc cũ.
9. Dời bảng cuối của nhóm có thanh tab đang focus (chuột hay phím) thì focus theo bảng sang thanh mới (ui#120). Id nhóm mới do app cấp nên
   dock nhớ bảng, và `build_frame` kế tiếp tìm thanh chứa nó, chỉ khi thanh cũ đã mất và chưa ai giữ focus; `UiCx::focus` của app thắng.
   App từ chối hay áp lệnh muộn hơn lần dựng kế thì yêu cầu hết hạn (áp muộn: focus về rỗng).

Giới hạn: tốc độ tự cuộn cố định; dock nằm trong `ScrollView` thì chỉ thanh tab tự cuộn, vùng cuộn bên ngoài thì không;
môi trường desktop có thể giữ Ctrl+Alt+Shift+mũi tên (vd. đổi workspace) nên app không thấy; trên Windows, bố cục phím có AltGr
thì Alt **phải** không tính là Ctrl+Alt, nên phải dùng Alt trái; app từ chối `Move` do phím sang nhóm khác thì focus vẫn đã sang đó.
Chưa có golden, chưa thử trên cửa sổ thật.

Test: `tests/dock_drag.rs`; hàng `state.drop_preview` ở bảng của `invalidation.rs`.

## Còn phải làm và nghiệm thu

- Chưa đo hiệu năng (mục 6 của kế hoạch: 16 nhóm × 10 tab, so với `Row`/`Column`, ngưỡng p50 ≤ +10 %).
- Bảng ở tab không được chọn mất state của widget (kế hoạch Q4). Bảng bị đóng khi đang giữ focus thì focus về rỗng.
- Hình con trỏ đổi cỡ: chờ engine, như `SplitPane`.
- `DockSpec` đệ quy (`Box`): `clone`, `==`, `Debug`, `drop` sinh tự động đệ quy theo độ sâu; chỉ `from_spec` chịu được
  spec sâu tuỳ ý. Nay đã công khai mà chưa viết tay các phần này; cây hợp lệ sâu tối đa 32 tầng nên `to_spec` không chạm tới.
- Chưa chạy ví dụ `dock` trên cửa sổ thật. Bộ test chỉ chạy trên home1 (Linux); CI (các OS khác) chưa chạy.
