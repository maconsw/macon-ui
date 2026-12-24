# U-FORMS: các widget biểu mẫu (`Switch`, `ProgressBar`, `RadioGroup`, `Slider`)

Issue #122. Chỉ **cộng thêm** API công khai (mọi mục `Experimental:`), không đổi chữ ký có sẵn, không token theme mới. Mọi widget
theo mẫu `Checkbox` (`U-CHECKBOX.md`): app giữ giá trị, widget không có trường nào trong `WidgetState`. Hợp đồng cho app và bảng
màu ở `//!` của từng module trong `widgets`.

## API

| Nơi | Thêm |
|---|---|
| `widgets::switch` | `Switch` (`new`, `label`, `is_on`) |
| `widgets::progress` | `ProgressBar` (`new`, `value`) |
| `widgets::radio` | `RadioGroup` (`new`, `options`, `selected`); `RadioSpec`, `Radio` (dữ liệu của `ElementKind`, trường riêng) |
| `widgets::slider` | `Slider` (`new`, `range`, `step`, `value`, `min`, `max`) |
| `components::Element` | `switch`, `progress_bar`, `radio_group`, `slider` |
| `components::ElementKind` | biến thể `Switch` (tag `switch`), `ProgressBar` (tag `progress_bar`), `RadioGroup` (tag `radio_group`), `Radio` (tag `radio`), `Slider` (tag `slider`) |

`ElementKind` là `#[non_exhaustive]`, nên thêm biến thể không phá `match` của app.

## Quyết định

### `Switch`

1. **Space đảo, Enter không làm gì**, cùng hành vi với `Checkbox`, nên dùng chung `Behavior::Checkbox` thay vì thêm một biến thể
   giống hệt.
2. Màu của rãnh, lớp trạng thái và cách vẽ nhãn dùng chung hàm với `widgets::checkbox` (golden của `Checkbox` không đổi).
3. Núm khi tắt là `text_secondary`, không phải `outline` như viền: test tương phản cho 2,82:1 ở theme tối khi hover với `outline`.
4. Không hoạt hình: núm nhảy ngay sang bên kia.

### `ProgressBar`

1. **Giá trị được làm sạch lúc dựng**, không phải lúc vẽ: kẹp vào `0.0..=1.0`, `NaN` thành `0.0`. `NaN` để lại trong mô tả thì khác
   chính nó, nên khung nào cũng bị coi là đổi.
2. **Chỉ dạng xác định**, không hoạt hình.
3. Hai đầu mút nói thật: lớn hơn 0 thì có ít nhất một chấm, nhỏ hơn 1 thì còn hở ít nhất một pixel. Vì vậy giá trị rất nhỏ (dưới tỉ lệ
   cao/rộng, 5 % ở cỡ mặc định) hiện như nhau.
4. Không có nhãn hay số phần trăm: app đặt `Element::label` bên cạnh.

### `RadioGroup`

1. **Nhóm là một node focus được, mỗi mục là một con** không focus được, như `ListView`. Hover, nhấn, vùng bấm và `audit_targets` của
   từng mục nhờ vậy dùng đúng đường của mọi widget; không có hình học thứ hai để giữ khớp.
2. **Một điểm Tab; mũi tên vừa chuyển vừa chọn, quay vòng; Space chọn mục hiện tại** (mẫu radio group của WAI-ARIA). Enter, Home, End
   không làm gì.
3. **Mục hiện tại tính từ `selected`**, không giữ riêng ở runtime: chưa chọn gì thì là mục đầu. Vì vậy vòng focus không bao giờ ở một
   mục khác mục đang chọn. Ngoại lệ chỉ cho input: mục vừa phát được nhớ tới lần `view` kế (xem `Slider`, quyết định 3).
4. `on_select` nhận **chỉ số**, và chỉ phát khi mục khác mục đang chọn. Chỉ số ngoài dãy là chưa chọn.
5. Mũi tên trong vùng cuộn xin cuộn tới đúng mục vừa chọn (`ScrollIntent::ScrollIntoView`), chỉ khi nhóm thật sự nằm trong vùng cuộn, để
   nơi khác không phải layout lại.

### `Slider`

1. **`on_change` phát trong lúc kéo**, mỗi giá trị mới một lần; lần nhả chỉ phát nếu chính vị trí nhả đổi giá trị. App giữ giá trị và núm
   vẽ theo giá trị của app, nên phát lúc nhả sẽ cần một giá trị tạm trong `WidgetState` (như cỡ tạm của `split_pane`), và app không hiện
   được con số đang kéo. Cái giá: việc nặng thì app phải tự hoãn.
2. **Nhấn trên núm không đổi giá trị**, kể cả khi nhấn lệch tâm hay giá trị của app lệch bước; nhấn trên rãnh thì núm nhảy tới con trỏ
   và phát ngay.
3. **Runtime chỉ giữ lần kéo** (`dispatch/slider.rs`) và giá trị vừa phát tới lần `view` kế (`dispatch/sent.rs`), không giữ giá trị nào để
   vẽ. Thao tác tới trước lần `view` đó tính từ giá trị vừa phát, như phím của `split_pane`: không thì quay về giá trị cũ bị coi là không
   đổi gì và app kẹt ở giá trị giữa. Áp cây mới thì quên, nên app từ chối là giá trị của app lại có hiệu lực. Mất focus cửa sổ, bị vô
   hiệu, bị modal che hay bị cuộn khuất hẳn thì thôi kéo và **giữ** giá trị đã phát sau cùng, không trả về giá trị cũ.
4. **`max` luôn chọn được**, kể cả khi khoảng không chia hết cho bước. Bước tính từ `min`. Giá trị app đưa vào không bị làm tròn; phím từ một
   giá trị lệch bước đi tới nấc kề. Sai số khi so với nấc tăng theo độ lớn của khoảng; bước nhỏ hơn mức `f64` phân biệt được ở đó là
   không có bước.
5. PageUp/PageDown đi 10 % khoảng (làm tròn theo bước, ít nhất một bước); không có bước thì mũi tên đi 1 %.
6. Khoảng không hữu hạn thì `range` không có tác dụng; `min > max` thì đổi chỗ; `NaN` là `min`. Không panic.
7. `InputNode` có thêm `content` (vùng nội dung của layout) để vẽ và input dùng chung một phép tính vị trí núm (`widgets::slider::travel`).

## Giới hạn đã biết

- `Switch`: nhãn một dòng; bề rộng `Fixed` hẹp hơn nhãn thì nhãn tràn.
- `RadioGroup`: chỉ xếp dọc; chưa vô hiệu được riêng một mục; `color` và `text_role` đặt trên nhóm không tới các mục. Tab vào một nhóm
  cao hơn vùng cuộn đưa **đầu nhóm** vào tầm nhìn, không phải mục đang chọn.
- `Slider`: chỉ nằm ngang, một núm, không vạch chia, không nhãn giá trị. Trên nền `Primary`, phần đã tô cùng màu với rãnh: chỉ núm cho
  biết giá trị.
- `Slider`: con lăn và phím bổ trợ không đổi giá trị.
- Trên nền `Primary`, lớp trạng thái cùng màu với rãnh đang bật nên hover và nhấn không thấy được ở đó, như `Checkbox`.
- Chưa công bố cho trình đọc màn hình (macon-ui chưa có trợ năng).
- Chưa thử trên cửa sổ thật.

## Kiểm

- `tests/switch.rs`, `tests/progress.rs`, `tests/radio.rs`, `tests/slider.rs` (phần dùng chung ở `tests/controls/mod.rs`), golden `tests/golden/{switch,progress,radio,slider}/`,
  hàng `kind.{switch,progress_bar,radio_group,radio,slider}.*` trong bảng của `invalidation`, và mỗi widget trong cây ngẫu nhiên của
  `paint/alloc_oracle.rs`.
- Mỗi widget: test chạy trước trên một khung rỗng (đúng API, chưa có layout, vẽ, input) để thấy đỏ vì thiếu hành vi, rồi mới viết
  phần thật.
- Ví dụ `examples/form.rs`, cảnh `switch-states`, `progress-values`, `radio-states` và `slider-states` của `gallery_render`.
