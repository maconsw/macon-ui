# U-SPLIT: ô chia kéo được (`SplitPane`)

Chỉ **cộng thêm** API công khai (mọi mục `Experimental:`), không đổi chữ ký có sẵn. Hợp đồng đầy đủ cho app ở `//!` của
`widgets::split`; máy trạng thái kéo ở `//!` của `dispatch::split`.

## API

| Nơi | Thêm |
|---|---|
| `widgets::split` | `SplitPane` (`row`, `column`, `live`), `Pane` (`fixed`, `fill`, `min`), `SplitAxis`, `SplitSpec`, `splitter_key` |
| `components::Element` | `split_pane` |
| `components::ElementKind` | biến thể `SplitPane`, `Splitter` (tag `split_pane`, `splitter`) |
| `themes::ControlTokens` | trường `splitter_size` = 8; `ControlTokens::new` giữ 12 tham số, gán trường sau khi dựng |

Hành vi đổi:

- `testing::audit_targets`: vạch chỉ cần 8 dp (hằng số) theo bề dày. Ngoại lệ của dự án, không phải tuyên bố đạt WCAG 2.5.8.
- `CanvasEvent::Resized`: giao cả sau khung chỉ layout lại, và không giao khi scale và số pixel vật lý không đổi.

## Quyết định

1. **App giữ cỡ.** Runtime chỉ giữ cỡ tạm (`WidgetState::split_sizes`) khi đang kéo và từ lúc phát tới lần dựng lại kế tiếp.
2. **Một cách chia đã hợp lệ thì giữ nguyên từng bit** (`layouts::split::pane_extents`): cỡ báo cho app rồi trả lại không làm ô
   nào xê dịch. Vạch không dời thì cũng không tính lại ô kề.
3. `LayoutNode::split` giữ phép chia chưa snap của khung (`SplitFrame`). Nó có thêm cờ `held`: hai sự kiện tới trước một khung
   (huỷ kéo rồi nhấn lại) thì khung đang hiện còn theo cỡ tạm đã bỏ, phải tính lại từ cỡ của app.
4. Vô hiệu, modal, mất capture: lần kéo bị bỏ ở khung chốt thay đổi đó, và cỡ cũ hiện lại ở **khung kế** (thêm một lần layout lại).
5. Hình con trỏ là `CursorIcon::Pointer` cho cả hai trục tới khi engine có hình đổi cỡ (`dispatch::split::cursor_for`).

## Chưa làm

- Hình con trỏ đổi cỡ cột và hàng: chờ engine.
- Cột kéo được trong `VirtualList`. Bảng tự dựng (`examples/split.rs`) thôi thẳng cột khi vùng chứa hẹp hơn tổng các cột.
