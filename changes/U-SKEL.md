# U-SKEL: khung kiểu và điểm nối

Chỉ **cộng thêm** API công khai (mọi mục là `Experimental:`); không có thay đổi phá vỡ. Gộp vào
`CHANGELOG.md` mục "Unreleased" ở mốc.

## Thêm mới

- `layouts`: `Length`, `Insets`, `Align`, `Justify`, `LayoutProps`, `LayoutNode`, `LayoutTree`, `LayoutInput`,
  `LayoutError`, `snap_to_pixel`, và `layout()` **giữ chỗ** (gốc = viewport, con xếp dọc theo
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
  `FiredTimer`. Thêm ngoài kế hoạch: `FakeHost::redraw_mode`, `FakeHost::pending_timers`, `Default`, `Debug`.
- `widgets`: chỉ có tài liệu "điểm nối" (quy tắc 5 chỗ sửa khi thêm widget). `dispatch` (riêng tư của crate)
  là khung rỗng có tài liệu cho U6.

## Hành vi cần biết

- `Callback` so sánh bằng địa chỉ: một `view()` dựng closure mới ở mỗi khung cho cây khác cây cũ.
- `FakeHost::advance` không tự đặt cờ vẽ lại khi hẹn `Redraw` đến hạn; hẹn đó trả về dưới dạng
  `FiredTimer::Redraw` để người gọi tự đưa `RedrawRequested` vào UI, giống engine thật.
- `layout()` giữ chỗ bỏ qua `justify`, trọng số của `Fill`, chiều cao `Fill` và `scroll_offset`.
