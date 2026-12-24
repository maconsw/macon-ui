# U-CANVAS-TEXT: đo chữ trong painter của `Canvas`

Cho macon-sdk #42. Painter chỉ nhận `CanvasPaint` nên không biết bề rộng chữ sắp vẽ, không căn giữa hay căn phải được. Việc
này chỉ **cộng thêm** một phương thức `Experimental`; không đổi `Cargo.toml`, `Cargo.lock`, `deny.toml`, `.github`, golden.

## API

`CanvasPaint::text_size(&self, text: &str, style: &TextStyle) -> Size`: bề rộng và chiều cao (dp) của `text` theo `style`.

- **Cùng số đo với nhãn**: trong `UiApp`, lời gọi tới thẳng `UiHost::measure_text` của host, đúng bản đo layout dùng cho
  nhãn. `style.max_width` có tác dụng (chữ xuống dòng). Không snap vào pixel vật lý, như số đo thô của nhãn.
- **Số đo sai** đi qua cùng hàm `layout_types::sane` mà layout dùng cho nhãn: NaN, ±∞ và số âm thành 0, số quá lớn bị kẹp về
  `MAX_DIMENSION`.
- **Chỉ đo khi painter chạy**: khung dùng lại lệnh vẽ cũ không đo gì. Không có bộ nhớ đệm riêng: mỗi lời gọi là một lần đo.
  Font đổi thì thế hệ chữ đổi và painter chạy lại (K6).
- **Gọi `paint::paint` trực tiếp** (không có host): số đo danh nghĩa, `FixedAdvanceMeasure` mặc định, như hàng danh sách.
  Khoá bộ nhớ đệm của canvas (`CacheKey::nominal_text`) ghi nguồn đo: `paint::paint` trên layout và runtime của một `UiApp`
  đang chạy dùng chung bộ nhớ đệm với nó, mà thế hệ chữ không phân biệt hai nguồn. Xen kẽ hai nguồn thì painter chạy lại
  mỗi lần đổi nguồn.

## Quyết định

1. **Trả `Size`**, không chỉ bề rộng: `UiHost::measure_text` đã cho cả hai trong một lần đo, và căn giữa theo chiều dọc cần
   chiều cao. Không có đường cơ sở hay vị trí từng ký tự: host không cho chúng qua `TextMeasure`.
2. **Phương thức trên `CanvasPaint`**, không phải painter hai tham số: chữ ký `Fn(&CanvasPaint) -> DisplayList` giữ nguyên.
   `CanvasPaint` là `#[non_exhaustive]` nên app (kể cả test của app) vốn không tự dựng được nó; thêm trường riêng
   `pub(crate)` không làm hỏng mã nào về mặt này.
3. **Trường là `&dyn Fn`**, bọc `RefCell` quanh `&mut dyn TextMeasure` cho một lượt vẽ: painter chỉ có `&CanvasPaint` còn
   `TextMeasure::measure` cần `&mut`. `CanvasPaint` vẫn `Copy`, `Clone`, `Debug` và hiệp biến theo lifetime.
4. **Bản đo là tham số của lượt vẽ** (`paint::paint_measured`), không nằm trong `PaintInput`: `PaintInput` là kiểu công khai, và
   trường như vậy làm nó mất `Send`/`Sync`.

## Điều đổi mà app có thể thấy

`CanvasPaint` trước đây tự có `Send`, `Sync`, `UnwindSafe` và `RefUnwindSafe`; nay **không** có cả bốn, vì trường `&dyn Fn`
không mang chúng.

- `Send`/`Sync`: painter đưa cả `&CanvasPaint` sang luồng khác sẽ không biên dịch; đưa từng trường (`rect`, `theme`...) thì
  vẫn được. Giữ hai trait này đòi `UiHost: Send`, một thay đổi phá vỡ lớn hơn.
- `UnwindSafe`/`RefUnwindSafe`: painter dùng `CanvasPaint` bên trong `std::panic::catch_unwind` sẽ không biên dịch; đưa từng
  trường, hoặc bọc closure bằng `AssertUnwindSafe`.

Không chỗ nào trong repo này làm hai việc đó.

## Ví dụ

`custom_header`: dấu `×` của nút đóng được căn giữa bằng số đo thay cho độ lệch đoán sẵn (`y - 7.0`). `canvas_grid` không đổi:
lưới của nó cố ý dùng ô cỡ cố định.

## Test

`tests/canvas_text.rs`; bốn test đầu đỏ (bằng khẳng định) khi `text_size` còn là khung rỗng trả `0 × 0`:

- `the_painter_measures_text_like_a_label`: bằng `LayoutNode::measured` của nhãn cùng chữ, với bản đo khác hẳn bản danh nghĩa;
  `max_width` tới host.
- `an_invalid_measurement_is_cleaned_like_the_one_of_a_label`: NaN, âm, ±∞, `f32::MAX`, so với chính nhãn.
- `nothing_is_measured_for_the_painter_while_it_does_not_run`: khung dựng lại cùng `paint_key` không đo; đổi `paint_key` đo lại
  đúng một lần.
- `paint_without_a_host_measures_nominally`.
- `a_nominal_paint_and_a_host_paint_never_share_a_cached_list`: `app_mut()` đổi `paint_key`, `paint::paint` trên layout và
  runtime của `UiApp`, rồi `RedrawRequested`: khung thật đo bằng host; và chiều ngược lại. Đỏ khi khoá chưa có nguồn đo.
- `a_new_text_generation_gives_the_painter_the_new_measurement`: bản đo và thế hệ chữ đổi giữa chừng, `paint_key` giữ nguyên:
  painter đo lại đúng một lần và nhận số mới, bằng số của nhãn (hành vi đã có, test khoá lại).

Chưa kiểm: cửa sổ thật (vị trí dấu `×` của `custom_header`) và font thật (test dùng bản đo giả; `Context` thật đi qua cùng
`UiHost::measure_text`).
