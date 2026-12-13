# U-R2a: hợp đồng Invalidation

Chỉ **cộng thêm** API công khai (module `macon_ui::invalidation`, ADR 0017 QĐ-1, QĐ-2, QĐ-3 phần quy tắc, QĐ-6).
**Không đổi hành vi** `UiApp`, runtime, layout hay vẽ: chưa có mã nào gọi hàm phân loại ngoài test. U-R2 gọi
`classify` trong rebuild, U-R3 gọi `classify_state` và `classify_env` trong setter state và dựng cờ bẩn.

## API công khai

- `Invalidation` (`Copy`, 1 byte, `Hash`, `Default` = rỗng): hằng `NONE`, `PAINT`, `COMPOSITE`, `LAYOUT`, `STRUCTURE`;
  `const fn` `union`, `contains`, `intersects`, `is_empty`; `BitOr`, `BitOrAssign`. `Debug` in tên bit (`PAINT | LAYOUT`).
  Nghĩa của từng bit và quy tắc lan truyền ở rustdoc module. `COMPOSITE` **chưa có nguồn sinh** (giữ chỗ cho E-C4).

## Nội bộ crate (`pub(crate)`)

- `classify(old, new) -> Invalidation`: so nông, một node. `match`/destructuring đầy đủ, không có `_` hay `..`.
- `classify_state(old, new) -> Invalidation`: cho `WidgetState`.
- `EnvChange` và `classify_env(change)`: các hàng "toàn cây" của bảng QĐ-2 (theme, viewport, scale, thế hệ chữ).
  Thêm so với danh sách của ADR 7.2 để mỗi hàng của bảng có chỗ đặt mã và test; nhỏ, bỏ được nếu U-R3 chọn hình dạng khác.
- Cả bốn mang `#[allow(dead_code)]` có lý do (chưa có người gọi ngoài test cho tới U-R2/U-R3); gỡ khi có người gọi.

## Cách ép hợp đồng (H1)

Thêm biến thể `ElementKind`, hoặc trường vào `StyleProps`, `LayoutProps`, `WidgetState`, `Element`, hoặc biến thể
`EnvChange` mà chưa phân loại thì **không biên dịch được**:

- `ElementKind`: `match` đầy đủ trong `kind_facts`; mỗi trường của từng biến thể được destructure đủ.
- `StyleProps`, `LayoutProps`, `InteractionProps`, `WidgetState`: destructuring đầy đủ trong `classify_style`,
  `classify_layout`, `classify_interaction`, `classify_state`.
- `Element` có trường riêng, không destructure được từ `invalidation.rs`, nên `classify` đi qua accessor; người gác
  là test `components::tests::every_element_field_is_known_to_classify` (destructure đủ bảy trường; thêm trường thì
  test không biên dịch). Đây là phần **duy nhất** mã nằm ngoài `invalidation.rs` và `lib.rs` (một test, không đổi
  hành vi).
- Phía test: `table_covers_every_field` dựng danh sách thuộc tính bằng destructuring đầy đủ rồi đòi mỗi thuộc tính có
  ít nhất một hàng; hàng không khớp thuộc tính nào cũng bị đỏ.

## Quyết định và điểm lệch so với ADR (cần PM/chủ dự án xem)

- **`key` khác → không bit** (hàng "—" của bảng). `classify` có tiền điều kiện "cùng `WidgetId`": `key` là một phần
  của id (và gốc bỏ qua khoá). Test ghi lại hành vi này; người gọi (U-R2) phải ghép cặp theo id trước.
- **`scale_factor` → `LAYOUT | PAINT`** (PM đã chốt; bảng QĐ-2 của ADR 0017 hiện ghi `LAYOUT`). Đổi scale đổi cả hình
  học pixel lẫn lệnh vẽ (phép snap theo pixel nằm ở pha vẽ; hàng K4 của bảng kích hoạt canvas đòi painter chạy lại),
  và bit không tự suy ra bit. Nguyên tắc: bit sinh ra ⊇ bit tối thiểu (siêu tập an toàn): dư bit chỉ tốn hiệu năng,
  thiếu bit là lỗi đúng-sai. Mã, rustdoc và test đều theo `LAYOUT | PAINT`. **Dòng `scale_factor` trong bảng QĐ-2 của
  ADR 0017 cần đổi thành `LAYOUT | PAINT`; PM làm ở PR engine riêng (không sửa trong PR này).**
- **`padding` đặt tường minh** (`Element::padding`, kể cả `Insets::ZERO`) so với không đặt → `LAYOUT`: cờ này thay
  padding mặc định của `Panel`/`Button` trong layout; bảng ADR chưa có hàng này.
- **`tag` khác → đúng `STRUCTURE`**, không xét thuộc tính khác (state và cây con cũ bị bỏ).
- **Thêm/bớt/đổi thứ tự con** nhận biết bằng dãy khoá con (`None` cho con không khoá), cùng độ dài, so theo thứ tự.
  Chèn/xoá con không khoá luôn đổi độ dài. Thay nội dung con không khoá tại cùng chỉ số là thay đổi của chính con
  (id theo vị trí, quy tắc 3), không phải của cha.
- **`Button.on_press`** chỉ so `Some`/`None`; không so giá trị `Msg`, nên `classify` không đòi `Msg: PartialEq`.
- `f32` so bằng `PartialEq`: `NaN` luôn cho bit (dư bit, không bao giờ thiếu bit); có test.

## Gộp với U6: `WidgetState.focused` và `InteractionProps`

U6 thêm `WidgetState::focused` và trường `Element::interaction` (`InteractionProps`: `focusable`, `key_capture`,
`cursor`), nên sau khi gộp `main` (có U-R2a) vào nhánh U6 mã không biên dịch (literal và pattern `WidgetState` đủ
trường trong test của `invalidation.rs`; người gác `Element` thiếu `interaction`). Đúng như H1 định: không thêm `..`,
mà phân loại từng trường (nguyên tắc bit sinh ra ⊇ bit tối thiểu, đối chiếu với mã `layout`/`paint` thật):

- **`WidgetState.focused` → `PAINT`.** `layout` không đọc focus; `paint` đọc nó (qua `PaintInput::focused`, cùng giá trị
  với `WidgetState::focused`) để phát vòng focus, vẽ sau cùng ngoài thứ tự cây. Không có style nào đổi hình học theo
  focus, nên không cần `LAYOUT`. Vòng focus là segment riêng (H4), lan truyền sang node cũ/node mới theo quy tắc 4.
  Khớp hàng `WidgetState.focused` của ADR 0017 QĐ-2.
- **`InteractionProps.*` → không bit.** `layout` và `paint` không đọc trường nào: `key_capture` chỉ dùng khi định tuyến
  phím, hình `cursor` đi thẳng tới `UiHost::set_cursor`; hệ quả nhìn thấy được đi qua state (`focusable` đổi làm focus
  bị bỏ/chuyển lúc chốt khung → `WidgetState.focused`; `cursor` có/không làm node thành/thôi là đích hover →
  `WidgetState.hovered`), cả hai đã cho `PAINT` qua `classify_state`. Khớp hàng `InteractionProps.*` → `NONE` của ADR.
  Vẫn destructure đủ (`classify_interaction`) để trường mới phải được quyết.
- Focus của **cửa sổ** (`window_focused`) cũng đổi vòng focus nhưng không nằm trong `WidgetState`: U-R3 phải coi nó là
  phụ thuộc vẽ của node đang focus (đã ghi ở rustdoc module).

Test: hàng `interaction.focusable`, `interaction.key_capture`, `interaction.cursor` (kể cả hàng đổi tương tác cùng một
thuộc tính vẽ → chỉ `PAINT`) và `state.focused` (bật/tắt, cùng hover/press, cùng cuộn → `LAYOUT | PAINT`);
`table_covers_every_field` đòi đủ hàng cho mọi trường mới. Không cần đổi ADR cho hai trường này.

## Chưa có trong mã nên chưa có hàng test

Hàng của bảng QĐ-2 nhưng nguồn chưa tồn tại ở nhánh này: `scroll_offset` có giới hạn và thanh cuộn (U7), canvas và
`paint_key` (U-CANVAS). WP thêm chúng phải thêm hàng vào bảng ở `invalidation.rs` và nhánh vào hàm phân loại;
destructuring đầy đủ bắt buộc điều đó với trường mới của `WidgetState`, `StyleProps`, `LayoutProps`,
`InteractionProps` và biến thể mới của `ElementKind`.

## Chi phí

`classify` không cấp phát (dựa vào mã; không đo được vì `unsafe_code = "forbid"`). Đo trên máy build dùng chung
(Xeon E5-2660 v4, `--release`, ba lần chạy): p50 khoảng 23 đến 45 ns mỗi node ở cỡ 100 đến 10.000 node (cả cây 10.000 node khoảng 0,23 đến 0,45 ms).
Xu hướng theo cỡ cây tuỳ hình dạng: cây hàng `khong_doi` tăng khoảng 12 đến 25% từ 100 lên 1.000 node ở cả ba lần chạy,
cây phẳng không đơn điệu; không khẳng định chi phí mỗi node không đổi theo cỡ cây. `classify` chậm hơn `==` cả cây
khoảng 1,4 đến 1,7 lần nhưng cho biết loại thay đổi. Chi tiết và cách tái lập: `docs/research/ui-invalidation.md`.

## Chưa kiểm

- Số lần cấp phát của `classify` (xem trên).
- Số đo trên máy dev không tải; số đo trong đường ống thật (cần U-R2).
- Quy tắc lan truyền (QĐ-3) mới là hợp đồng bằng chữ ở rustdoc, chưa có mã hay test: thuộc U-R3 và các WP layout.
