# U-TABLE-WIDGET: widget trong ô của bảng (ui#96)

## API mới, **Experimental**, chỉ cộng thêm

| Nơi | Thêm |
|---|---|
| `widgets::table::TableRow` | `widget(self, column: usize, widget: Element<Msg>) -> Self` |

Hợp đồng đầy đủ ở mục "Widget trong ô" của `widgets::table`.

## Quyết định

1. **Phần tử thật, không phải loại ô mới.** `TableCell` không có tham số `Msg`; thêm nó sẽ phá API. Widget đi qua `TableRow<Msg>` và thành
   con của hàng, nên hit-test, focus, vẽ, bit vô hiệu và state dùng đường có sẵn.
2. Mỗi widget nằm trong một `row` khoá theo số cột. Layout cho `row` đó bề ngang, đệm và chiều căn của ô tiêu đề, nên nó thẳng với chữ
   khi kéo vạch, cuộn ngang và ở mọi scale. Toạ độ dọc tính từ đỉnh hàng: ở hàng 100.000, `f32` của cả danh sách không đủ chính xác.
3. **Tab chỉ vào hàng hoạt động.** Nếu mọi hàng đều là điểm dừng thì bảng dài thành bẫy Tab. Điều kiện được hỏi lúc bấm Tab, vì dời
   hàng hoạt động không dựng lại chỉ mục.
4. Hàng rời dải dựng khi widget của nó đang focus: danh sách nhận focus. Trước đây focus về rỗng.

## Hành vi đổi

- Phần tử bất kỳ đang focus bên trong một danh sách mà bị gỡ thì danh sách nhận focus. Trước phần này hàng không có con do API công khai
  dựng, nên không app nào gặp đường cũ.
- Danh sách ảo lồng trong hàng của danh sách ảo khác bị bỏ qua khi tính dải hàng.

## Giới hạn

- Hàng hoạt động ở ngoài dải dựng (đã lăn đi xa) thì Tab bỏ qua widget của nó.
- ↑/↓ khi focus đang ở widget trong ô không dời hàng hoạt động.
- Chưa có golden, chưa đo khung với widget ở mọi hàng, chưa thử trên cửa sổ thật.

Test: `tests/table_widgets.rs` (gồm hàng hoạt động sau khi sắp xếp, việc còn lại của ui#96), nửa số seed của
`the_invalidation_oracle_holds_on_a_table`, hàng `list.cells.slots` và `list.cells.widgets` ở bảng của `invalidation.rs`.
