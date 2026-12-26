# U-RICH-TEXT: chữ nhiều kiểu, chọn và chép được (#156)

API công khai chỉ **cộng thêm**: `widgets::rich_text::{RichText, TextRun}`, `Element::rich_text`, `ElementKind::RichText` (tag
`rich_text`), `UiCx::{selected_text, select_all_text}`. Hợp đồng cho app (bảng thao tác, menu, giới hạn) ở `//!` của
`widgets::rich_text`; bảng sự kiện trong mã ở `//!` của `dispatch/rich_text.rs`.

## API

```rust
Element::rich_text(RichText::new([
    TextRun::new("Chạy "),
    TextRun::new("cargo test").code(),
    TextRun::new(" trước khi "),
    TextRun::new("push").bold(),
]))
```

- **`TextRun`**: `new`, `bold`, `weight`, `italic`, `code`, `color`; `From<&str>`, `From<String>`. Đoạn chỉ đổi thứ nó đặt, còn lại theo
  phần tử (`text_role`, `font_weight`, `font_style`, `text_color`).
- **`RichText`**: `new(runs)`, `text()`, `selectable(bool)` (mặc định `true`).
- **`UiCx::selected_text(&id)`, `select_all_text(&id)`** cho menu của app. Vùng chọn không phát thông điệp nào.

## Quyết định

- **Không generic theo `Msg`**: chữ không phát gì. Liên kết bấm được là việc khác và sẽ cần `Msg`.
- **App mở menu**, qua `Element::on_context_menu` và `Menu` có sẵn: thư viện không có chuỗi dịch, và app thường cần thêm mục của mình.
  Vùng chọn vì vậy phải sống qua nhấp phải, menu mở và focus dời; nhấp chuột ở chỗ khác cũng không bỏ nó, vì chọn một mục của menu chính
  là một cú nhấp như thế.
- **Focus được theo mặc định**: Ctrl+C cần một đích. `focusable(false)` bỏ điểm dừng Tab, chuột vẫn chọn được. Phím khác bị nuốt, như nút.
- **Một vùng chọn cho cả cửa sổ** (`UiRuntime::text_owner`): hai vùng chọn cùng sáng thì không biết Ctrl+C chép cái nào.
- **Chữ đổi**: giữ vùng chọn khi chữ tới hết vùng chọn không đổi. Câu trả lời đang được viết tiếp là trường hợp chính; chữ khác thì bỏ, vì
  vị trí byte không còn nghĩa.
- **Ctrl+C khi chưa chọn gì**: không đổi clipboard. Phím vẫn được dùng, không tới app.
- **Mã cùng cỡ chữ với phần tử**, không nền: mọi dòng cao như nhau, nên hit-test là một phép chia.
- **Dòng dựng ở layout** (`layouts/rich.rs`, giữ ở `LayoutNode::rich`): chiều cao, vẽ và hit-test cùng đọc một phép ngắt dòng. Đoạn văn
  không đổi (cùng chữ, cùng chỗ chia và kiểu) dùng lại số đo của khung trước mà không tách grapheme, nên câu trả lời dài đang được
  viết chỉ đo lại đoạn cuối, và một khung chỉ cuộn chỉ so chữ.
- **Từ theo UAX #29, nới ra trọn grapheme**: ranh giới từ có thể nằm giữa một chữ cái (tiếng Thái, Lào).
- **Phần đo con trỏ và ngắt dòng chuyển xuống `layouts/caret.rs`**: `layouts` không được phụ thuộc `widgets`. Không đổi hành vi;
  `widgets::text_input::MeasureCaret` vẫn ở đường dẫn cũ.
- **Ngắt dòng theo quy tắc của `TextArea`** (`Wrap::Word`), không theo engine: engine chỉ ngắt được chữ một họ phông.
- **`audit_targets` miễn cỡ tối thiểu cho `RichText`**: WCAG 2.5.8 miễn chữ trong dòng; một dòng chữ thấp hơn 24 dp là bình thường.

## Engine còn thiếu

`Span` không đặt được họ phông, và `Context` không cho biết đường cơ sở: maconsw/macon-engine#496. Vì vậy mỗi đoạn cùng kiểu trên một
dòng là một `TextPrimitive`, và mã có thể lệch vài phần dp theo chiều dọc so với chữ bên cạnh.

## Giới hạn đã biết

- Vùng chọn nằm trong một phần tử. Muốn chọn qua nhiều tin thì cần một vùng chọn chung, chưa làm.
- Kéo ra ngoài mép vùng cuộn không cuộn nó.
- Bàn phím chỉ chọn hết: chưa có Shift+mũi tên.
- Hàng của `VirtualList` đã cuộn khỏi khoảng dựng thì mất vùng chọn.
- Không liên kết, không chữ phải sang trái. Tab luôn rộng một nấc đầy.
- Kéo theo từ tìm ranh giới từ từ đầu đoạn văn (hàm của engine): tốn theo độ dài của một đoạn văn, không của cả chữ.
- Chưa thử trên cửa sổ thật.

## Kiểm

- `tests/rich_text.rs`: dàn, vẽ, chuột, phím, menu, `view` đổi, trạng thái.
- Test đơn vị ở `layouts/rich.rs`, `dispatch/rich_text.rs`, `widget_state/rich_text.rs`, `components/kinds/rich_text.rs`.
- Hàng `kind.rich_text.*`, `state.rich_text` trong bảng của `invalidation`.
- Ví dụ `examples/chat.rs`.
