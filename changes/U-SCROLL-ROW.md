# U-SCROLL-ROW: cuộn ngang (ui#96, phần còn lại của ui#87)

## API mới, tất cả **Experimental**, chỉ cộng thêm

| Nơi | Thêm |
|---|---|
| `components::Element` | `scroll_row(children)` |
| `components::ElementKind` | biến thể `ScrollRow` (tag `scroll_row`) |
| `layouts::ScrollInfo` | trường `axis: SplitAxis` (kiểu đã `#[non_exhaustive]`) |

## Quyết định

1. **Mỗi vùng cuộn một trục, một độ lệch.** Cuộn hai trục là `scroll_view` nằm trong `scroll_row`. Nhờ vậy `scroll_offset`, bộ phân xử, lần
   kéo thanh cuộn, `apply_request`/`can_reveal` và danh sách ảo giữ nguyên hợp đồng, chỉ đọc thêm trục.
2. **Bảng không cần API riêng:** `Element::scroll_row(vec![Element::table(..)])`. Tiêu đề nằm ngoài vùng cuộn dọc và trong vùng cuộn ngang,
   nên đi cùng các ô mà không cuộn dọc. Luật layout làm được việc đó: con `Fill` của `scroll_row` không hẹp hơn bề rộng tự nhiên.
3. Một sự kiện cuộn có cả `x` và `y` cuộn được một vùng ngang và một vùng dọc. `x` dương là về đầu, theo winit.
4. Shift cùng con lăn chỉ có `y` là cuộn ngang khi trên đường leo có `scroll_row` đang tràn; tới mép cũng không đổi thành cuộn dọc.
5. Thanh cuộn của vùng bên trong đứng ở mép vùng nhìn của vùng cuộn theo trục kia, nên thanh dọc của bảng rộng luôn thấy được.
6. Đưa vào tầm nhìn theo chiều ngang: đích rộng hơn vùng nhìn thì chỉ cuộn tới khi nó phủ kín. Dời hàng hoạt động bằng ↑/↓ không kéo
   bảng về cột đầu.

## Hành vi đổi

- Vạch của `split_pane` (kể cả tiêu đề bảng) bị kéo hay cuộn ra khỏi vùng nhìn **giữ** lần kéo. Trước đây nó mất capture và cỡ cũ hiện
  lại. Widget khác vẫn mất capture như cũ (U-SCROLL-KEYS).
- Chữ của hàng danh sách trong `scroll_row` bị cắt giữa chữ ở mép trái vùng nhìn. Ngoài `scroll_row` hợp đồng cũ giữ nguyên: chữ cái đầu
  bị cắt thì cả đoạn không vẽ.

## Giới hạn

- Cột `fill` khi thiếu chỗ thì ở `min`: kéo vạch của nó làm hẹp cột kề và cả bảng, vạch không theo con trỏ.
- `TabBar` cuộn `x` theo chiều **ngược** với `scroll_row` (`TabBar::wheel` cộng `x` dương thành cuộn sang phải). Có từ trước, chưa sửa.
- Chưa đo khung cuộn ngang: mép cột đổi nên hình học của các hàng đang thấy được tính lại ở mỗi khung.
- Chưa có golden, chưa thử touchpad và cửa sổ thật.

Test: `tests/scroll_row.rs`, mục ui#96 của `tests/table_columns.rs`, và `the_invalidation_oracle_holds_on_a_table` (nửa số seed cuộn ngang).
