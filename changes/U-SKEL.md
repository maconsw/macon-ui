# U-SKEL: khung kiểu và điểm nối

Chỉ **cộng thêm** API công khai (mọi mục là `Experimental:`); không có thay đổi phá vỡ. Gộp vào
`CHANGELOG.md` mục "Unreleased" ở mốc.

## Thêm mới

- `layouts`: `Length`, `Insets`, `Align`, `Justify`, `LayoutProps`, `LayoutNode`, `LayoutTree`, `LayoutInput`,
  `LayoutError`, `MAX_DIMENSION`, `snap_to_pixel`, và `layout()` **giữ chỗ** (gốc = viewport, con xếp dọc theo
  `Fixed`/`Hug`/`Fill`, có padding, gap, align, min/max, snap pixel, clip của `ScrollView`). U3 thay bằng
  thuật toán flex đầy đủ, giữ nguyên chữ ký.
- `components`: trường riêng `layout: LayoutProps` ở `Element` và builder `width`, `height`, `fill`,
  `padding`, `gap`, `align`, `justify`, `min_size`, `max_size`, `layout_props`. Thuộc tính layout tham gia
  `PartialEq`/`Clone`/`Debug` của `Element`.
- `callback`: `Callback<T, R>` (`Arc<dyn Fn + Send + Sync>`; `Clone`, `Debug`, `PartialEq` theo địa chỉ).
- `paint`: `PaintInput`, `PaintError`, `paint()` giữ chỗ (một hình chữ nhật nền). Ngoài kế hoạch gốc, thêm
  `PaintInput::new`, `with_focused`, `with_window_focused` (struct `#[non_exhaustive]` nên bên ngoài crate
  cần hàm dựng).
- `app`: trait `UiHost` cùng `impl UiHost for Context`, `impl TextMeasure for Context` và
  `impl TextMeasure for TextSystem`. `UiApp` do U5 thêm.
- `testing`: `dump_display_list`, `assert_golden` (`MACON_UI_UPDATE_GOLDEN=1` để ghi lại), `FakeHost`,
  `FiredTimer`. Thêm ngoài kế hoạch: `FakeHost::redraw_mode`, `FakeHost::pending_timers`, `FakeHost::pending_draw`,
  `FakeHost::take_draw`, `FakeHost::end_event`, `Default`, `Debug`.
- `widgets`: chỉ có tài liệu "điểm nối" (quy tắc 6 chỗ sửa khi thêm widget; hai chỗ ở `paint.rs`/`dispatch.rs` chỉ có từ U4/U6). `dispatch` (riêng tư của crate)
  là khung rỗng có tài liệu cho U6.

## Hành vi cần biết

- `Callback` so sánh bằng địa chỉ: một `view()` dựng closure mới ở mỗi khung cho cây khác cây cũ.
- `FakeHost::advance` không tự đặt cờ vẽ lại khi hẹn `Redraw` đến hạn; hẹn đó trả về dưới dạng
  `FiredTimer::Redraw` để người gọi tự đưa `RedrawRequested` vào UI, giống engine thật.
- `layout()` kẹp mọi chiều dài, padding và `gap` vào `[0, MAX_DIMENSION]` (10 triệu dp) và từ chối viewport
  lớn hơn trần đó bằng `LayoutError::InvalidViewport`, nên không bao giờ phát ra rect không hữu hạn.
- Rect của gốc cũng được snap vào pixel vật lý: viewport phân số có thể bị làm tròn. Padding lớn hơn rect
  cho vùng nội dung rỗng nằm trên cạnh rect. `LayoutNode::content_size` là bao hộp của rect thật của các
  con (kể cả `Fill`/`Stretch`), tính từ góc vùng nội dung.
- `UiHost` không phải trait kín: method thêm sau này phải có cài đặt mặc định để không phá `impl` bên ngoài.
- `dump_display_list` in thêm một dòng `span` cho từng span của chữ, màu NaN in `nan`, và hình clip lạ in
  `clip other(<Debug>)`.
- `layout()` giữ chỗ bỏ qua `justify`, trọng số của `Fill`, chiều cao `Fill` và `scroll_offset`.
- `FakeHost::draw` thay lệnh vẽ trước thay vì thêm vào lịch sử (như `Context::draw` của engine: gọi lần cuối
  thắng trong một sự kiện). Chỉ có `pending_draw()`/`take_draw()` cho danh sách sẽ được áp dụng; không còn
  `draws()`. Engine chỉ present trong `RedrawRequested` (ngoài đó `settle()` bỏ danh sách và hẹn một
  redraw), nên để mô phỏng present hãy gọi `FakeHost::end_event(&event)` sau mỗi sự kiện: trả list chỉ với
  `RedrawRequested`, ngược lại trả `None` và đặt cờ `take_redraw_request`. `take_draw()` là truy cập thô.
- `Element::fill()` chỉ có tác dụng đầy đủ theo chiều rộng; chiều cao `Fill` đang xử lý như `Hug` (đã ghi ở
  tài liệu của `fill()`).
- `components` chưa xử lý sự kiện: `dispatch` mới là khung rỗng, U6 điền.
